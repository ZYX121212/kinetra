"""Observe native cross-UID delivery in a private Linux SHM namespace."""

import argparse
import json
import os
from pathlib import Path
import re
import signal
import sys
import tempfile

from observe_live_reader import bounded_log
from observe_orphans import require_empty, run_cleanup, snapshot
from run_pair import PairFailure, run_pair

CASES = (
    ("shm_enabled", "", ""),
    ("subscriber_copy", "--copy", ""),
    ("publisher_copy", "", "--copy"),
    ("explicit_copy", "--copy", "--copy"),
)

CREDENTIAL_DIRECTIONS = (
    ("same_root", 0, 0),
    ("root_publisher", 0, 65534),
    ("root_subscriber", 65534, 0),
    ("different_unprivileged", 65534, 65533),
    ("same_unprivileged", 65534, 65534),
)


def reported_transport_state(text, role):
    """Require one actual native peer report, never infer it from CLI flags."""
    values = re.findall(r"^native_transport role=" + re.escape(role)
                        + r" negotiated_shm=(true|false)$", text, re.MULTILINE)
    if len(values) != 1:
        raise PairFailure(f"expected one {role} native transport report")
    return values[0] == "true"


def observe_credential_directions(binary, logs):
    """Retain directional delivery failures and independently clean private SHM."""
    evidence = dict(result="failed", cases=[], supplementary_groups=[])
    try:
        require_empty(snapshot("/dev/shm"), "baseline")
        for name, publisher_uid, subscriber_uid in CREDENTIAL_DIRECTIONS:
            case = dict(name=name, publisher_uid=publisher_uid,
                        publisher_gid=publisher_uid, subscriber_uid=subscriber_uid,
                        subscriber_gid=subscriber_uid, configured_shm=True)
            evidence["cases"].append(case)
            sub, pub = logs / f"{name}.sub.log", logs / f"{name}.pub.log"
            case["statuses"] = run_pair(
                binary, "", "", sub, pub,
                publisher_user=publisher_uid, publisher_group=publisher_uid,
                subscriber_user=subscriber_uid, subscriber_group=subscriber_uid)
            sub_text, pub_text = bounded_log(sub), bounded_log(pub)
            case["subscriber_negotiated_shm"] = reported_transport_state(sub_text, "subscriber")
            case["publisher_negotiated_shm"] = reported_transport_state(pub_text, "publisher")
            case["copied_receipt"] = "is_shm=false bytes_match=true outcome=Copied" in sub_text
            case["borrowed_receipt"] = "is_shm=true bytes_match=true outcome=Borrowed" in sub_text
            case["delivery_succeeded"] = delivery_succeeded(
                case["statuses"], case["copied_receipt"], case["borrowed_receipt"])
            case["after_pair"] = snapshot("/dev/shm")
            run_cleanup(binary, logs / f"{name}.cleanup.log")
            require_empty(snapshot("/dev/shm"), f"{name} root cleanup")
            case["root_cleanup_empty"] = True
            print(f"credential direction={name} statuses={case['statuses']} "
                  f"publisher_shm={case['publisher_negotiated_shm']} "
                  f"subscriber_shm={case['subscriber_negotiated_shm']} "
                  f"delivery={case['delivery_succeeded']}", flush=True)
        evidence["delivery_passed"] = all(c["delivery_succeeded"] for c in evidence["cases"])
        evidence["result"] = "credential_directions_observed"
        return evidence
    except (OSError, ValueError, PairFailure) as error:
        evidence["error"] = str(error)
        raise
    finally:
        (logs / "observations.json").write_text(json.dumps(evidence, indent=2))

COPY_SAFETY_CASES = (
    ("matching", "", "", (0, 0), ("is_shm=false bytes_match=true outcome=Copied",)),
    *[(name, "--expect-rejection", flag, (0, 0),
       (reason, "payload_inspected=false reader_retained=false"))
      for name, flag, reason in (
          ("namespace", "--tamper-namespace", "validation_rejected=NamespaceMismatch"),
          ("runtime_generation", "--tamper-runtime-generation", "validation_rejected=RuntimeGenerationMismatch"),
          ("pool_generation", "--tamper-pool-generation", "validation_rejected=PoolGenerationMismatch"),
          ("expired", "--expired-reference", "validation_rejected=Expired"),
          ("foreign_clock", "--foreign-clock", "validation_rejected=InvalidCheckTime(ClockDomainMismatch"),
      )],
    *[(name, "--expect-length-rejection", flag, (0, 0),
       ("payload_rejected=LengthMismatch", "payload_inspected=false payload_copied=false reader_released=true"))
      for name, flag in (("truncated", "--truncate-payload"), ("oversized", "--oversize-payload"))],
    ("digest", "--expect-digest-mismatch", "--tamper-payload", (0, 0),
     ("digest_mismatch=true payload_inspected=true", "reason: DigestMismatch")),
    ("publisher_loss", "--expect-fallback", "--drop-payload", (0, 0),
     ("fallback=true reason=PublisherLost",)),
    ("publisher_abort", "", "--abort", (0, 134), ("is_shm=false bytes_match=true outcome=Copied",)),
    ("reader_abort", "--abort", "", (134, 0), ("is_shm=false bytes_match=true outcome=Copied",)),
)


def delivery_succeeded(statuses, copied, borrowed):
    """Require both process statuses and exactly one matching-payload receipt."""
    return tuple(statuses) == (0, 0) and copied != borrowed


def safety_case_succeeded(statuses, expected_statuses, text, markers):
    """Status and all stage markers are mandatory, without contradictory success."""
    expects_copy = any("outcome=Copied" in marker for marker in markers)
    return (tuple(statuses) == expected_statuses
            and all(marker in text for marker in markers)
            and "outcome=Borrowed" not in text
            and (expects_copy or "outcome=Copied" not in text))


def observe_copy_safety(binary, logs, subscriber_cleanup=False):
    evidence = dict(result="failed", subscriber_uid=65534, subscriber_gid=65534,
                    subscriber_supplementary_groups=[], profile="publisher_copy", cases=[],
                    cleanup_uid=65534 if subscriber_cleanup else 0)
    try:
        require_empty(snapshot("/dev/shm"), "baseline")
        for name, sub_flags, pub_flags, expected, markers in COPY_SAFETY_CASES:
            publisher_flags = "--copy " + pub_flags
            case = dict(name=name, subscriber_flags=sub_flags, publisher_flags=publisher_flags,
                        expected_statuses=expected, required_markers=markers)
            evidence["cases"].append(case)
            sub, pub = logs / f"{name}.sub.log", logs / f"{name}.pub.log"
            case["statuses"] = run_pair(binary, sub_flags, publisher_flags, sub, pub,
                                        subscriber_user=65534, subscriber_group=65534)
            case["passed"] = safety_case_succeeded(case["statuses"], expected, bounded_log(sub), markers)
            case["after_pair"] = snapshot("/dev/shm")
            credentials = dict(user=65534, group=65534) if subscriber_cleanup else {}
            run_cleanup(binary, logs / f"{name}.cleanup.log", **credentials)
            case["after_cleanup"] = snapshot("/dev/shm")
            require_empty(case["after_cleanup"], f"{name} UID-{evidence['cleanup_uid']} cleanup")
            case["subscriber_cleanup_empty" if subscriber_cleanup else "root_cleanup_empty"] = True
            print(f"copy safety case={name} passed={case['passed']} statuses={case['statuses']}", flush=True)
        evidence["checks_passed"] = all(case["passed"] for case in evidence["cases"])
        evidence["result"] = "cross_uid_copy_safety_observed"
        return evidence
    except (OSError, ValueError, PairFailure) as error:
        evidence["error"] = str(error)
        raise
    finally:
        (logs / "observations.json").write_text(json.dumps(evidence, indent=2))


def observe(binary, logs):
    evidence = dict(result="failed", subscriber_uid=65534, subscriber_gid=65534,
                    subscriber_supplementary_groups=[], cases=[])
    try:
        require_empty(snapshot("/dev/shm"), "baseline")
        for name, subscriber_flags, publisher_flags in CASES:
            case = dict(name=name, subscriber_flags=subscriber_flags,
                        publisher_flags=publisher_flags)
            evidence["cases"].append(case)
            sub, pub = logs / f"{name}.sub.log", logs / f"{name}.pub.log"
            case["statuses"] = run_pair(
                binary, subscriber_flags, publisher_flags, sub, pub,
                subscriber_user=65534, subscriber_group=65534)
            text = bounded_log(sub)
            case["copied_receipt"] = "is_shm=false bytes_match=true outcome=Copied" in text
            case["borrowed_receipt"] = "is_shm=true bytes_match=true outcome=Borrowed" in text
            case["delivery_succeeded"] = delivery_succeeded(
                case["statuses"], case["copied_receipt"], case["borrowed_receipt"])
            case["after_pair"] = snapshot("/dev/shm")
            # Observe every mode, retaining nonzero statuses rather than declaring
            # successful delivery from text alone.
            run_cleanup(binary, logs / f"{name}.cleanup.log")
            require_empty(snapshot("/dev/shm"), f"{name} root cleanup")
            case["root_cleanup_empty"] = True
        evidence["delivery_passed"] = all(case["delivery_succeeded"] for case in evidence["cases"])
        evidence["result"] = "cross_uid_transport_observed"
        return evidence
    except (OSError, ValueError, PairFailure) as error:
        evidence["error"] = str(error)
        raise
    finally:
        (logs / "observations.json").write_text(json.dumps(evidence, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--isolated-shm", action="store_true", required=True)
    parser.add_argument("--copy-safety", action="store_true",
                        help="qualify domain rejection and failure outcomes with publisher SHM disabled")
    parser.add_argument("--subscriber-cleanup", action="store_true",
                        help="run copy-safety cleanup as UID/GID 65534 without root fallback")
    parser.add_argument("--credential-directions", action="store_true",
                        help="observe both publisher/subscriber credential directions with native diagnostics")
    args = parser.parse_args()
    if args.credential_directions and (args.copy_safety or args.subscriber_cleanup):
        parser.error("--credential-directions cannot be combined with copy-safety options")
    if args.credential_directions and not os.environ.get("RUST_LOG"):
        parser.error("--credential-directions requires RUST_LOG native diagnostics")
    if args.subscriber_cleanup and not args.copy_safety:
        parser.error("--subscriber-cleanup requires --copy-safety")
    if sys.platform != "linux" or os.geteuid() != 0:
        parser.error("requires a root Linux container with private IPC")
    logs = Path(tempfile.mkdtemp(prefix="kinetra-zenoh-cross-uid-"))
    print(f"cross-UID observation logs={logs}", flush=True)

    def interrupted(signum, _frame):
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise PairFailure(f"cross-UID observation interrupted signal={signum}")

    signal.signal(signal.SIGINT, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        if args.credential_directions:
            evidence = observe_credential_directions(args.binary, logs)
        elif args.copy_safety:
            evidence = observe_copy_safety(args.binary, logs, args.subscriber_cleanup)
        else:
            evidence = observe(args.binary, logs)
        print(json.dumps(evidence))
    except (OSError, ValueError, PairFailure) as error:
        print(f"cross-UID observation failed: {error}", file=sys.stderr)
        return 1
    return 0 if evidence["checks_passed" if args.copy_safety else "delivery_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
