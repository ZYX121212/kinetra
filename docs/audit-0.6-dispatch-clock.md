# V0.6 adapter-sampled dispatch boundary

## Scope and contract

The prior motion runtime checked permit expiry against a dispatch timestamp
supplied before policy evaluation, command safety and permit-use recording.
That is suitable for deterministic simulation, but does not observe time spent
in those operations. A still-valid precomputed instant could conceal an expired
permit at the actual device-call boundary.

`MotionDevice::dispatch_timestamp(not_before)` is now required, with no default
implementation that could silently treat a live adapter as a simulator. It is a
bounded, non-actuating clock operation. Live adapters must sample their execution
clock, without sleeping until the lower bound, clamping a sample, changing its
clock domain, allocating, or performing device/network I/O. Deterministic planar
and MuJoCo adapters explicitly return their scheduled virtual instant; wrapper
adapters delegate. All repository implementations have been updated. This is a
source-breaking HAL trait extension, not a wire/schema or released-version change.

Both trusted dispatch paths (ordinary and physical fallback) sample once, after
successful `PermitUsed` recording and before consuming the non-cloneable token
through `authorize_dispatch`. The sample must follow the requested dispatch lower
bound and local evidence floor, in the same clock domain. Exclusive permit expiry
is checked at the sample; the permit already lies within its authority and optional
resource-lease interval. Model-selected actions, model-to-rule fallback, physical
stop fallback, cancellation and supervisor stops all reach these paths. There is
no parallel policy or authorization implementation and no model/device handle sharing.

Successful dispatch evidence and acknowledgement validation use exactly the sample,
not the original lower bound. An ACK substituting the original scheduled time is
rejected. Device failures retain the sampled boundary and do not invent successful
dispatch evidence. The control loop inherits actual ACK/record time as its local
floor without advancing the supervisor tick or extending its cadence deadline.

Clock sampling failure, a foreign clock or an early sample terminates execution
without calling `dispatch`. Ordinary clock failure maps to existing
`Dispatch/DeviceFailed`; fallback maps to `Dispatch/FallbackUnavailable`. No new
untrusted occurrence timestamp is recorded: the terminal receipt is anchored at
the last recorded causal boundary (`PermitUsed`), not claimed as an observed
wall-clock failure time. The existing terminal schema does not distinguish clock
fault subtypes. Consumed permit uses are never refunded, and the execution cannot
retry a partially recorded command after clock recovery. Recording failure before
permit-use commitment prevents clock sampling and device dispatch entirely.

## Validation

Nine added behavioral tests cover both ordinary and reserved-stop dispatch, exact
sample/ACK/event binding through final verification and replay, the exclusive
expiry boundary and its last valid predecessor, early/foreign/failed clocks,
non-refunded use and terminal retry rejection, recorder exhaustion, device failure,
substituted ACK timestamps, supervisor cadence after a long pre-dispatch interval,
and learned/rule/physical-fallback model branches. Tests use deterministic clock
fixtures; they do not qualify a live sensor, real actuator, timing bound or native
MuJoCo execution. The focused runtime library suite passes 363 tests.

Final sequential qualification passes **829 workspace tests across 26 groups**,
including the native ONNX-dependent cases and all 37 supervised process tests.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0 compilation,
warning-denied API documentation, the runtime compile-fail doctest, byte-for-byte
protocol regeneration with protoc 35.1, 11-crate architecture metadata, and offline
dependency checks all pass. The excluded MuJoCo worker passes `DOCS_RS=1` Clippy;
this is compile-only, not native simulator qualification. Initial compilation,
lint and fixture-expectation failures were resolved before this final gate run.

The full test run explicitly used ONNX Runtime 1.23.2 for macOS arm64 at
`/tmp/kinetra-observed-clock.zPJjLx/qualified/onnxruntime/capi/libonnxruntime.1.23.2.dylib`,
whose SHA-256 was rechecked as
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Logs: `/tmp/kinetra-dispatch-clock.VEtaN9/`.

## Remaining work and structural review

This change observes the dispatch-call boundary, not every stage. Policy, command
safety and permit-use times are still supplied by the caller. Sensor freshness,
model health, session validity and policy deadlines are not thereby re-evaluated
at the later sample. Sampling also cannot make the subsequent handoff atomic:
live HAL acceptance/actuation needs a reviewed bounded handoff, device-local
expiry enforcement and hardware safety. No hard-real-time guarantee is asserted.

The executable remains a rule-driven deterministic simulation; native inference
uses a separate host clock. A coherent live adapter and scheduler, observed stage
evaluation and actual model-policy composition remain required. The tests also
preserve an existing conservative behavior: request-time state-view lineage cannot
be used as a later rule-policy view, so that model fallback selects a controlled
stop on lineage mismatch. Building a newly validated selection-time view is future
work; weakening lineage checks is not a clock-integration solution.

Follow-up: the [selection-state audit](audit-0.6-model-selection-state.md) now
implements that validated rule view and the corresponding replay semantics.

The Rust skill prompted review of the 1,603-line orchestrator and 740-line fallback
implementation. They retain their existing execution-state-machine responsibilities;
one shared private sampling helper is used at the two existing dispatch sites.
The 630-line model test file retains its shared model fixtures. No architectural
directory, crate, dependency, wire shape, unsafe block or global state was added.
The new 294-line test file remains under the existing orchestration test boundary.
