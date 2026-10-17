#!/bin/sh
# Reproducible two-process qualification matrix for the Zenoh candidate.
#
# This script is intentionally outside the portable Cargo workspace. It builds
# the candidate once, runs bounded publisher/subscriber pairs, and checks the
# subscriber evidence emitted by each scenario. Logs are retained in a fresh
# temporary directory for review.

set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BINARY="$SCRIPT_DIR/target/debug/kinetra-zenoh-qualification"
case "$#" in
    0) build_fixture=true ;;
    2)
        if [ "$1" != "--prebuilt-binary" ] || [ ! -x "$2" ]; then
            printf '%s\n' "usage: qualify.sh [--prebuilt-binary EXECUTABLE]" >&2
            exit 2
        fi
        BINARY=$2
        build_fixture=false
        ;;
    *)
        printf '%s\n' "usage: qualify.sh [--prebuilt-binary EXECUTABLE]" >&2
        exit 2
        ;;
esac
LOG_DIR=$(mktemp -d /tmp/kinetra-zenoh-qualification.XXXXXX)

if [ "$build_fixture" = true ]; then
    printf '%s\n' "building Zenoh qualification fixture"
    cargo build --quiet --locked --manifest-path "$SCRIPT_DIR/Cargo.toml"
else
    # Runtime-only qualification must name its separately built artifact.
    printf '%s\n' "using prebuilt Zenoh qualification fixture binary=$BINARY"
fi

run_case() {
    name=$1
    subscriber_flags=$2
    publisher_flags=$3
    expected=$4
    expected_subscriber_status=$5
    expected_publisher_status=$6
    subscriber_log="$LOG_DIR/$name.subscriber.log"
    publisher_log="$LOG_DIR/$name.publisher.log"

    printf '%s\n' "case=$name"
    if ! statuses=$(python3 "$SCRIPT_DIR/run_pair.py" -- "$BINARY" \
        "$subscriber_log" "$publisher_log" "$subscriber_flags" "$publisher_flags"); then
        printf '%s\n' "FAIL case=$name pair did not complete logs=$LOG_DIR"
        cat "$subscriber_log" "$publisher_log"
        return 1
    fi
    read -r subscriber_status publisher_status <<EOF
$statuses
EOF

    if [ "$subscriber_status" -ne "$expected_subscriber_status" ] ||
       [ "$publisher_status" -ne "$expected_publisher_status" ]; then
        printf '%s\n' "FAIL case=$name subscriber_status=$subscriber_status expected_subscriber_status=$expected_subscriber_status publisher_status=$publisher_status expected_publisher_status=$expected_publisher_status"
        cat "$subscriber_log"
        cat "$publisher_log"
        return 1
    fi

    if ! grep -Fq "$expected" "$subscriber_log"; then
        printf '%s\n' "FAIL case=$name expected=$expected"
        cat "$subscriber_log"
        cat "$publisher_log"
        return 1
    fi
    case "$name" in
        payload_length_*)
            if ! grep -Fq "payload_inspected=false payload_copied=false reader_released=true" "$subscriber_log"; then
                printf '%s\n' "FAIL case=$name length rejection lacks bounded-copy/reader evidence"
                cat "$subscriber_log"
                return 1
            fi
            ;;
        *rejection*)
            if ! grep -Fq "payload_inspected=false reader_retained=false" "$subscriber_log"; then
                printf '%s\n' "FAIL case=$name identity rejection lacks pre-payload/reader evidence"
                cat "$subscriber_log"
                return 1
            fi
            ;;
    esac
    printf '%s\n' "PASS case=$name subscriber_status=$subscriber_status publisher_status=$publisher_status"
}

run_case shm_borrowed "" "" "outcome=Borrowed" 0 0
run_case copy_fallback "--copy" "--copy" "outcome=Copied" 0 0
run_case publisher_loss_shm "--expect-fallback" "--drop-payload" "reason=PublisherLost" 0 0
run_case publisher_loss_copy "--copy --expect-fallback" "--copy --drop-payload" "reason=PublisherLost" 0 0
run_case namespace_rejection "--expect-rejection" "--tamper-namespace" "NamespaceMismatch" 0 0
run_case namespace_rejection_copy "--copy --expect-rejection" "--copy --tamper-namespace" "NamespaceMismatch" 0 0
run_case runtime_generation_rejection_shm "--expect-rejection" "--tamper-runtime-generation" "RuntimeGenerationMismatch" 0 0
run_case runtime_generation_rejection_copy "--copy --expect-rejection" "--copy --tamper-runtime-generation" "RuntimeGenerationMismatch" 0 0
run_case pool_generation_rejection_shm "--expect-rejection" "--tamper-pool-generation" "PoolGenerationMismatch" 0 0
run_case pool_generation_rejection_copy "--copy --expect-rejection" "--copy --tamper-pool-generation" "PoolGenerationMismatch" 0 0
run_case expired_rejection_shm "--expect-rejection" "--expired-reference" "validation_rejected=Expired" 0 0
run_case expired_rejection_copy "--copy --expect-rejection" "--copy --expired-reference" "validation_rejected=Expired" 0 0
run_case foreign_clock_rejection_shm "--expect-rejection" "--foreign-clock" "validation_rejected=InvalidCheckTime(ClockDomainMismatch" 0 0
run_case foreign_clock_rejection_copy "--copy --expect-rejection" "--copy --foreign-clock" "validation_rejected=InvalidCheckTime(ClockDomainMismatch" 0 0
run_case digest_mismatch_shm "--expect-digest-mismatch" "--tamper-payload" "reason: DigestMismatch" 0 0
run_case digest_mismatch_copy "--copy --expect-digest-mismatch" "--copy --tamper-payload" "reason: DigestMismatch" 0 0
run_case payload_length_truncated_shm "--expect-length-rejection" "--truncate-payload" "payload_rejected=LengthMismatch" 0 0
run_case payload_length_truncated_copy "--copy --expect-length-rejection" "--copy --truncate-payload" "payload_rejected=LengthMismatch" 0 0
run_case payload_length_oversized_shm "--expect-length-rejection" "--oversize-payload" "payload_rejected=LengthMismatch" 0 0
run_case payload_length_oversized_copy "--copy --expect-length-rejection" "--copy --oversize-payload" "payload_rejected=LengthMismatch" 0 0
run_case publisher_abort "" "--abort" "outcome=Borrowed" 0 134
run_case reader_abort "--abort" "" "outcome=Borrowed" 134 0

printf '%s\n' "qualification matrix PASS logs=$LOG_DIR"
