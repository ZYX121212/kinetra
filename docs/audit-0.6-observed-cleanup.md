# V0.6 observed candidate cleanup and clock recovery

## Backend result ownership

The inference runner previously consumed the adapter's unload result before
validating completion time. A clock fault could therefore cause a subsequent
retry to invoke backend unload again even when the earlier call had succeeded.
The runner now retains exactly one backend result until a coherent lifecycle
completion is established. A new unload call during this state finalizes the
saved result without calling the backend again. A coherently recorded backend
failure transitions to `Failed`; only a later attempt then retries backend work.
Repeated clock faults preserve both successful and failed results. Readiness
stays closed throughout recovery.

## Managed observed cleanup

`retry_candidate_cleanup_observed` admits one candidate cleanup under a positive,
exclusive coordinator lease ending at the caller's deadline. It samples actual
completion and constructs admission evidence with that observed finalization
time, rather than using the deadline as an expected completion time. Completion
at or beyond lease expiry is rejected. Even an already unloaded candidate stays
owned until a fresh admitted attempt commits; that ownership-only finalization
does not unload the backend twice.

A completion-clock fault retains one bounded attempt containing the original
correlation, execution, selection and lease. No receipt with invented completion
is emitted. `complete_candidate_cleanup_observed` recovers that same attempt;
it does not allocate a new operation identity or silently retry backend work.
Its finalization time is the recovery observation, not a claim about when the
earlier backend call physically returned. Expired or reassigned leases cannot
authorize commit or release another owner's lease. Recovery rejection retains
the candidate and permits a later fresh admission.

Ordinary model operations are fenced while the cleanup observation is unresolved
so a later receipt cannot reorder the causal stream. Local active-model health
failure notification remains available and closes readiness immediately. These
APIs are synchronous deployment-worker operations; they do not run on or block
the actuator control path. The supplied clock must be trusted and nonblocking.

## Equal clock observations and persistence

Actual clock samples may be equal. New observed constructors for deployment
admission evidence and receipts preserve equal timestamps without adding an
invented nanosecond, waiting for a tick, or permitting a zero-duration resource
lease. The existing deterministic constructors still reject empty windows.
All identity, revision, admission and commit-coverage checks remain shared.

The wire decoder accepts these observed receipts; sealed journal and incremental
stream replay preserve their exact times and pending-candidate history. Protobuf
schema bytes and existing envelope versions are unchanged. Older readers that
require strictly positive receipt intervals reject equal-time artifacts: this
is not a claim of binary forward compatibility. The validated schema digest
remains `7c3fb104d5883931b57560c97c99da9db6a85d54b571957731c7339adef1d86a`.

Clock faults are returned as typed errors. The final receipt describes the
coherent operation interval and final outcome; it does not encode every invalid
intermediate clock sample. A process lost before finalization leaves an unsealed
recording and cannot be transparently resumed from that file. Durable recording
of each clock fault as a separate Episode event remains future integration work.

## Qualification

Eight new tests cover late completion, equality at exclusive expiry, same-result
recovery, repeated and foreign-clock faults, original failure preservation,
exact causal identity, same-clock fences, coordinator reassignment/conflict,
active-health failure during recovery, observed zero-duration receipt decoding,
and background file recovery through a one-receipt memory ring. Both successful
and failed backend results are checked with backend invocation/drop counters.
Strict deterministic constructors and invalid zero-length admission remain
covered alongside the observed constructors.

The sequential final qualification passes **749 workspace tests**, including all
four native ONNX-dependent cases and all 34 process-supervision cases. The
qualified dylib SHA-256 remains
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API docs, the runtime compile-fail doctest, pinned DTO
generation, 11-crate architecture metadata and offline dependency checks pass.
The excluded MuJoCo worker passes `DOCS_RS=1` Clippy; this is compile-only and
does not qualify native simulation or physical hardware. Logs are retained at
`/tmp/kinetra-observed-cleanup.2NlJef/`. No failed test occurred in this final run.

## Remaining product work

This closes observed *candidate cleanup*, not observed initial loading,
upgrade/cutover, selected-model unload, worker model bootstrap, process restart,
native backend preemption, or physical hardware qualification. A synchronous
backend can still run beyond its lease; the runtime records that overrun and
withholds commit, but cannot terminate native work in-process. The full Physical
AI vision and its hardware/integration requirements remain active.

The Rust skill's size review kept these changes inside existing lifecycle
contracts and the single deployment owner. The deployment file exceeds 1,500
lines and the runner approaches 1,000; a future structural split still requires
architecture approval. No new production module, crate, dependency, unbounded
queue, global mutable state, or unsafe Rust was introduced.
