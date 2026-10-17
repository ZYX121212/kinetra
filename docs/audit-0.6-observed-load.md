# V0.6 observed model loading and upgrade qualification

## Selection authority

`load_initial_observed` and `upgrade_observed` now admit an observed deployment
operation under an exclusive coordinator lease. Supplied deadlines bound
admission and health; neither is used as a predicted completion timestamp.
The runner checks the deployment deadline after load, before validation and
after validation. Once the deadline expires, later validation does not begin
and readiness is not published. Native work already entered cannot be preempted.

The manager samples a cutover check after readiness, rechecks health and lease,
releases the exact coordinator lease, then samples and checks cutover again.
Only then is a committed receipt constructed and the candidate selected. On
upgrade, the old active runner becomes the one warm rollback runner. Failed
upgrades preserve selection; the existing old active model is never removed
merely because its candidate failed. Occupied rollback, wrong identity, invalid
health/deadline time and resource conflict cannot enter backend loading.

Storage remains bounded: at most active plus rollback, or active plus candidate.
The observed attempt is fixed metadata, not another backend or an unbounded queue.
All synchronous native work remains on the deployment side, not the actuator
control path. The native clock must be trusted and nonblocking.

## Failure, cleanup and clock recovery

An observed candidate failure starts one compensating cleanup while the original
coordinator entry is still held. Cleanup may finish after the original lease;
the rejected receipt preserves actual completion and cannot authorize selection.
Successful cleanup preserves the original failure category. Failed cleanup
retains the candidate and records its cleanup failure for causal reconstruction.

A bad clock retains the candidate, original correlation/execution, admission,
failure category and coordinator-release state. No invented completion receipt
is emitted. `complete_failed_load_observed` can only clean or defer cleanup and
record rejection: it cannot restart validation or resume promotion. Compensation
interrupted after backend unload uses the previously retained backend result,
so recovery does not unload a second time. Local active-health failure reporting
remains available while ordinary operations are fenced behind the pending record.

If the coordinator was already released, or another owner has since acquired
it, new backend cleanup is deferred. The load receipt records
`CandidateCleanupIncomplete`, leaves selection unchanged and retains ownership
for a separately admitted cleanup attempt. An already-entered cleanup result
can still be finalized without another backend call. Neither path releases
another owner's lease. An interrupted `Loading`/`Validating` candidate is marked
failed before a freshly admitted cleanup, avoiding a permanently uncleanable
retained lifecycle.

Post-release cutover rejection uses the cleanup-incomplete category: the receipt
preserves timestamps, original lease and pending ownership, but does not encode
every subreason or invalid clock sample as a separate Episode event. Full
per-stage fault-event recording remains future integration work. Finalization
after clock recovery records recovery time, not an invented timestamp for an
earlier backend return. A lost process cannot resume backend ownership from a
historical file.

## Evidence and compatibility

The existing observed receipt constructors preserve equal samples while all
admission leases remain positive. No schema bytes, enum values, envelope
versions, dependencies or public Agent/control messages changed. Sealed and
streamed deployment histories already carry these action/failure categories.
The deployment schema SHA-256 remains
`7c3fb104d5883931b57560c97c99da9db6a85d54b571957731c7339adef1d86a`.

Twelve new tests cover actual cutover selection, warm rollback, all deadline
stage boundaries, cleanup and primary failures, clock errors at every sampled
load/cutover boundary, non-promoting recovery, interrupted compensation,
post-release deferral, reassigned coordinator ownership, fresh cleanup of an
interrupted lifecycle, equal samples, health/identity/resource preconditions,
failed-upgrade health handling, background file recovery and real native ONNX
loading. Existing file-recording coverage now begins its observed failure case
with the observed initial-load API. The successful recording integration uses
observed load/upgrade and the existing deterministic selected-slot unload APIs.
The new native case qualifies loading/cutover; backend drop ends that test and
is not presented as recorded observed shutdown.

Final sequential qualification passes **761 workspace tests**, including all
five native ONNX-dependent cases and all 34 process-supervision cases. The
qualified dylib SHA-256 remains
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API docs, the runtime compile-fail doctest, pinned DTO
generation, 11-crate architecture metadata and offline dependency checks pass.
The excluded MuJoCo worker passes `DOCS_RS=1` Clippy; this is compile-only, not
native simulator or physical hardware qualification. Logs are retained under
`/tmp/kinetra-observed-load.SrCbkO/`. No test failed in this final full run.

## Scope and next integration

Observed selected-model unload, observed rollback selection, executable model
bootstrap, native process isolation/preemption, physical hardware validation,
multi-model resource scheduling and the rest of the Physical AI vision remain
open. This is not a completed production hardware runtime or a release-version
promotion.

The Rust skill triggered a size review: the deployment file now exceeds 2,000
lines and the runner exceeds 1,000. Both still implement the existing local
lifecycle owner rather than transport, storage or hardware rules; observed
phases have private helpers and shared domain validation. A structural split
requires architecture approval and has not been silently introduced. No new
production module boundary, crate, dependency, unsafe Rust, global mutable state,
unbounded queue or control-path wait was added.
