# V0.4.3 cross-process bulk transport qualification record

Date: 2026-09-04

Status: **qualification phase approved; candidate implementation not selected**

This record turns the approved V0.4.3 proposal into a bounded qualification
plan. It does not add a transport dependency, change the V1 control/evidence
wire schema, or claim that a shared-memory implementation is production-ready.

## Qualification target

The target is an adapter that carries the existing V0.4.2 semantic contract
between processes without weakening the trusted actuator path:

```text
BulkDataDescriptor + namespace + process generation
        -> bounded map/copy outcome
        -> schema and digest validation
        -> replayable receipt
```

The adapter must remain below the domain boundary. Neither a Zenoh object nor an
iceoryx object may appear in `kinetra-core`, in an agent-facing API, or in a
device/actuator command.

## Required qualification cases

Each candidate must provide deterministic evidence for the following cases:

1. fixed pool exhaustion and bounded allocation failure;
2. publisher-only writes and immutable reader views;
3. namespace mismatch and process-generation mismatch before mapping;
4. stale slot generation and expired descriptor rejection;
5. descriptor kind/schema/shape/length/digest substitution rejection;
6. reader lease release, reader crash, publisher crash, and orphan cleanup;
7. permission denial and unsupported-platform behavior as typed outcomes;
8. explicit bounded copy fallback outside the shared-memory domain;
9. no allocation, blocking wait, or payload copy on the actuator-owning path;
10. receiver stall and invalidated-buffer recovery are bounded and typed;
11. publication, mapping, validation, expiry, fallback, and release replay.

## Current evidence

The candidate-neutral portion is now executable in `kinetra-core`: transport
references reject namespace, runtime-generation, and pool-generation
substitution before freshness checks, and transport receipts verify digest
lineage, validity windows, and explicit fallback outcomes. Cleanup-unavailable
and cleanup-failed are distinct typed fallback reasons. `kinetra-runtime` now
also contains a fixed-capacity, supervisor-owned metadata registry: publisher
loss is recorded without touching payload bytes, reader leases defer cleanup
until the last release, and failed or unavailable cleanup remains a bounded,
retryable state. A separate `mark_reader_lost` operation records reader crash
or lease-timeout evidence only when an adapter/supervisor supplies the
ownership proof; the registry never guesses from elapsed time. The V0.4.2
runtime pool remains in-process; neither the registry nor the pool has been
presented as a cross-process mapping implementation.

Publisher-loss transitions are transactional: the registry validates the
observation time for every matching publication before changing any entry. A
mixed-clock or regressed timestamp therefore leaves the complete generation in
its prior `Published` state and can be retried without reconciling a partial
transition. Cleanup adapters can inspect the last recorded observation and
iterate the bounded candidate batch without allocation.

The candidate-neutral qualification fixture in
`crates/kinetra-runtime/tests/bulk_transport_qualification.rs` now exercises
the borrowed path, explicit bounded copy path, identity rejection before a
reader lease, publisher-loss cleanup deferral, reader lease-timeout evidence,
and expiry rejection. These are contract tests only: the fixture does not
emulate OS permissions, process crashes, or shared-memory mapping.

The remaining cases require a selected platform adapter and are intentionally
still pending. In particular, no current test claims OS permission behavior,
orphan cleanup, stale-reader reclamation, or actuator-path timing bounds.

The first candidate smoke is now recorded in the
[Zenoh macOS smoke evidence](evidence-0.4.3-zenoh-macos-smoke.md): Zenoh
`1.10.0` compiled out of workspace, delivered a 4096-byte SHM payload between
two local processes, and delivered the same payload through an explicit
non-SHM subscriber fallback. The fixture also observed successful payload
validation when the publisher aborted after delivery and a clean publisher
exit when the reader aborted after receipt. This is only a candidate smoke
PASS; it does not qualify Kinetra identity binding, permissions, orphan
cleanup, lease timeout, receiver stall, or timing behavior.

The same fixture now has an intentional no-payload failure mode. A publisher
started with `--drop-payload` exits after publishing only the reference; a
subscriber started with `--expect-fallback` reaches its bounded receive
deadline, records publisher loss and reader lease-timeout evidence in the
bounded registry, records `CleanupUnavailable`, and emits a replayable typed
fallback receipt without inspecting payload bytes. This is failure-path
evidence, not a claim that macOS cleanup is available.

An identity-substitution mode (`--tamper-namespace` with
`--expect-rejection`) also proves that the real subscriber rejects a namespace
mismatch before reader retention or payload inspection. The resulting typed
`NamespaceMismatch` evidence is independent of whether the payload is SHM or a
copy fallback.

The transport fallback taxonomy now includes `DigestMismatch`. With
`--tamper-payload` and `--expect-digest-mismatch`, the fixture replaces one
payload byte while leaving the descriptor digest unchanged. Both SHM and copy
paths emit a replayable digest-mismatch fallback instead of a success receipt.

The reproducible candidate fixture is now checked into
`tools/qualification/zenoh/` as a nested workspace. Its build is independent
of the portable root workspace and its two-process smoke passes both the SHM
borrowed outcome and explicit copy fallback. This strengthens candidate
evidence but does not qualify permissions, orphan cleanup, stale-reader
reclamation, or actuator-path timing. A provider-lifetime defect found during
the smoke was corrected: the application-owned `ShmProvider` is retained until
the bounded publication hand-off completes, matching Zenoh's own SHM fixture
contract.

The current success, fallback, identity-rejection, digest-rejection, and abort
cases are executable as one retained-log matrix through
`tools/qualification/zenoh/qualify.sh`. The runner treats intentional process
abort as an expected non-zero result while requiring the peer's typed evidence
to be present, so a green matrix cannot hide a missing receipt or an early
failure.

## Platform matrix

| Platform | Required result | Current status |
|---|---|---|
| Linux | permissions, cleanup, and bounded map/unmap fixture | **HOLD**: actual arm64 container SHM/copy/rejection/crash 22-case matrix passes; cross-UID permissions and orphan reclamation remain open |
| macOS | permissions and cleanup fixture; unsupported semantics are explicit | **HOLD**: SHM/copy/crash smoke passes, but upstream orphan cleanup is a non-Linux no-op |
| Windows (future) | only after Linux/macOS contract is stable | out of current scope |

## Candidate posture

Zenoh SHM is the first candidate to qualify because its documented design
includes Rust APIs, immutable/mutable shared buffers, macOS support, and an
explicit copy fallback. iceoryx2 remains a comparison candidate; classic
iceoryx is not a default because its documented platform matrix has a macOS
access-rights caveat. These observations are selection inputs, not approval to
add either dependency.

Primary references: [Zenoh SHM RFC](https://github.com/eclipse-zenoh/roadmap/blob/main/rfcs/ALL/SHM.md),
[iceoryx repository](https://github.com/eclipse-iceoryx/iceoryx), and
[iceoryx2 repository](https://github.com/eclipse-iceoryx/iceoryx2).

## Exit gate

The phase can produce an implementation proposal only when one candidate has
passed the full case matrix on every supported platform, with typed failure and
replay evidence. The next proposal must then explicitly name the dependency,
adapter crate, wire/schema changes (if any), and a rollback path. Until that
approval, V0.4.2's in-process pool remains the only supported bulk-data
transport.


## Process exit status qualification

The candidate matrix now checks each child's exact expected exit status before
accepting receipt keywords. Two regression fixtures reject success text followed
by process failure; the actual nine-case matrix passed all status and evidence
checks on 2026-10-02. See
[the process-status audit](audit-0.4.3-zenoh-process-status.md). Production adapter
selection and the remaining platform qualification cases are still open.


## Runtime and pool generation rejection

The actual publisher/subscriber candidate now preserves both generation fields
through its metadata codec and rejects foreign values before application payload
inspection or reader retention, in SHM and explicit copy paths. Namespace
rejection is also covered in both paths. The complete 14-case matrix, including
exact status and rejection-marker checks, passed on 2026-10-02. See
[the generation-binding audit](audit-0.4.3-zenoh-generation-binding.md).
Actual restart, stale segment reclamation and production mapping remain open.

## Pair observation deadline and cleanup

The candidate matrix now runs each pair through a directly owned process helper
with a 35-second observation deadline, followed by finite TERM/KILL cleanup and
reaping waits. Timeout or interruption is always a failed case, even when child
logs already contain success text. Nine regression tests and the actual 14-case
macOS matrix passed on 2026-10-02. See
[the pair-deadline audit](audit-0.4.3-zenoh-pair-deadline.md) for process ownership,
retained logs and kernel/filesystem timing limitations. This bounds the test
harness's observation waits; production SHM cleanup and control-path timing
qualification remain open.

## Receiver metadata and payload capacity

The candidate receiver now checks its 192-byte metadata collection limit,
4096-byte descriptor capacity and exact received payload length before copying
application bytes. Four actual malformed-payload cases (truncated/oversized,
SHM-enabled/explicit copy) reject length mismatches and release the reader
lease. The expanded 18-case macOS matrix, five candidate Rust tests, nine Python
regressions and 1343 workspace tests passed on 2026-10-02. See
[the payload-bounds audit](audit-0.4.3-zenoh-payload-bounds.md). Transport-internal
allocation limits and provider exhaustion remain unqualified.

## Independent receiver clock

The candidate no longer derives its check clock or timestamp from received
metadata. An independently configured fixture time rejects expired and foreign
clock references before payload inspection or reader retention, in SHM-enabled
and explicit copy configurations. The 22-case actual macOS matrix, six candidate
Rust tests, nine Python regressions and 1343 root tests passed on 2026-10-02. See
[the receiver-clock audit](audit-0.4.3-zenoh-receiver-clock.md). The deterministic
fixture timeline does not qualify real sensor acquisition or clock synchronization.

## Actual Linux candidate execution

The current candidate was compiled offline and executed in isolated Linux arm64
containers. All six Rust candidate tests, eleven Python harness regressions and
the actual 22-case process matrix passed. The runtime used a read-only, hashed
prebuilt binary via the explicit `--prebuilt-binary` harness option. See
[the Linux candidate audit](audit-0.4.3-zenoh-linux-candidate.md) for exact images,
artifact lineage and retained logs. Three `.zenoh` objects were still present
immediately after the final abort case; this observation does not qualify orphan
reclamation. Linux remains HOLD for production selection.

## Linux orphan follow-up

An isolated, initially empty IPC namespace now has a reproducible observation
fixture for normal shutdown, publisher/reader abort, a two-second quiet window,
and subsequent startup. Old object identities disappear on subsequent startup,
but even clean pair exit leaves three new objects. The completed observation
correctly returns a failed cleanup qualification rather than accepting successful
payload receipts as cleanup evidence. See
[the orphan observation audit](audit-0.4.3-zenoh-orphan-observation.md). Fourteen
Python harness/observation regressions passed on macOS and Linux; production
cleanup qualification remains HOLD.

## Isolated explicit post-reap cleanup

The candidate's separate `cleanup --isolated-shm` process now permits the
observer to exercise the vendor's explicit Linux scan after all pair children
are reaped. In one isolated same-UID arm64 run, normal shutdown and both crash
recovery flows each went from three residual objects to zero. Sixteen Python
regressions and seven candidate Rust tests passed, including hung scan rejection;
macOS explicitly rejects this cleanup mode. See
[the explicit cleanup audit](audit-0.4.3-zenoh-explicit-cleanup.md). This improves
Linux recovery evidence but leaves live-reader protection, cross-UID permissions,
production cleanup work bounds and macOS reclamation unqualified. Production
selection remains HOLD.

## Live reader during explicit Linux cleanup

In an isolated same-UID Linux arm64 run, the subscriber retained a SHM view
before its first payload copy while the publisher exited. An independently owned
scan removed two unreferenced objects and retained four exact identities,
including the payload segment. The reader then verified original bytes/digest
and emitted a Borrowed receipt; post-reader cleanup left zero objects. See
[the live reader audit](audit-0.4.3-zenoh-live-reader.md). Eighteen Python
regressions and eight candidate Rust tests passed on macOS/Linux. Concurrent
recycling, cross-UID permissions and production cleanup qualification remain open.

## Cross-UID residual access and cleanup

An isolated Linux permission probe with UID/GID 65534, no supplemental groups
and no effective capabilities received EACCES on all six read/read-write opens
of three root-owned residual segments. The native unprivileged scan returned
zero but reclaimed none; a root scan reclaimed all three. See
[the cross-UID audit](audit-0.4.3-zenoh-cross-uid.md) for exact identities and
limits. Twenty-one Python regressions passed on macOS/Linux. End-to-end foreign
subscriber mapping/copy behavior and authenticated production transport remain
unqualified; direct permission denial does not close the production gate.

### Cross-UID native transport observation — 2026-10-02

The [cross-UID transport audit](audit-0.4.3-zenoh-cross-uid-transport.md)
records two Linux arm64 root-publisher/UID-65534-subscriber runs. SHM enabled
produced subscriber/publisher statuses **1/0**, `LengthMismatch`, and no valid
receipt; explicit copy produced **0/0** and matching-payload `Copied`. The final
observer properly exits 1 for failed delivery even though observation and root
cleanup completed. Automatic cross-UID copy fallback remains unproven; POSIX
permissions do not authenticate the copy transport. All 25 Python tests passed
on macOS and Linux, the namespace was emptied, and the owned container was
removed. Production selection remains **HOLD**.

The subsequent asymmetric-mode matrix in the same cross-UID audit established
that disabling SHM on either peer explicitly produces a matching `Copied`
receipt (0/0), while both-enabled still fails (1/0). Disabling only the receiver
left two root SHM objects; disabling the sender left none in this run. Four
cases and their cleanup snapshots are retained; the overall observer correctly
exits 1. All 26 Python tests passed on macOS and Linux. This qualifies observed
copy negotiation for these fixtures, not permission-error fallback or remote
authentication, and does not select a production adapter.

The cross-UID publisher-copy profile also passed twelve native domain/fault
cases: matching payload, namespace/runtime/pool generation rejection,
expiration/foreign-clock rejection, truncated/oversized payloads, digest
mismatch, missing payload and publisher/reader abort. Checks retain exact
statuses and stage markers. Reader abort left two native objects despite the
publisher's copy setting; root cleanup subsequently emptied the namespace.
Thus normal copy completion does not establish crash reclamation. All 28 Python
tests passed on macOS and Linux. See the copy-profile follow-up in the same
cross-UID transport audit for logs, actual fallback uncertainty and limits.

Same-UID cleanup was subsequently qualified with
`observe_cross_uid.py BINARY --isolated-shm --copy-safety --subscriber-cleanup`.
All twelve copy-profile domain/fault cases passed; the UID-65534 cleanup child
reclaimed the reader-abort's two UID-65534 objects without any root retry,
with recorded snapshots proving 2 -> 0. All 30 Python tests passed on macOS and
Linux. The observer/publisher still run as root, and native cleanup is
namespace-wide; production ownership/isolation and non-control-path cleanup
remain separate obligations. The cross-UID audit retains the full evidence.
