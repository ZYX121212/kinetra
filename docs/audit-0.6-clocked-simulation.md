# V0.6 clock-paced simulation and native model/control qualification

## Implemented adapter contract

`kinetra-sim::ClockedSimMobileBase<C>` implements the existing `MotionDevice`
contract inside the existing mobile-base adapter boundary. It owns a caller-supplied
bounded, nonblocking clock and a fixed-size planar simulator. Construction takes
one clock sample; every observation advances the simulation to a fresh sample.
There is no predicted observation step, timestamp relabeling, thread, wait,
allocation, catch-up loop, native model handle or mutable global in this adapter.

The same clock origin and identity can be used by the model task, supervisor,
observed execution stages and device. A deterministic injected clock remains
useful for tests. `SimMobileBase` and existing fixed-clock worker adapters keep
their explicit virtual-time behavior; the new API does not change their semantics.

Dispatch-clock sampling validates its actual sample against both the last sampled
time and the requested lower bound. It does not advance the device or clamp time
to a requested future timestamp. Dispatch consumes exactly one matching sample;
another sampling attempt or observation invalidates the previous sample, even if
time has not changed. No second clock read occurs during dispatch: the runtime's
permit check, dispatch event and device ACK remain bound to the same instant.
This sequencing check supplements rather than replaces the runtime's permit gate.

Clock errors, cross-domain values and regressions are typed failures. Rejected
dispatch and failed integration do not partially commit simulator state. The
sample high-water mark remains advanced even if integration fails, so recovery
cannot backdate time. Health retains the last committed simulation update; merely
reading health does not fabricate a new sample. `Cell` storage needs no borrow
panic or lock and does not make the owner shareable between concurrent writers.

## Native composition evidence

Two worker qualification tests use the real native model task and one host
`Instant` origin/monotonic clock ID for the following chain:

```text
sampled device state -> Skill -> Intent -> Authority -> intent safety
 -> finite resource-backed permit -> bounded native-model request
 -> observed model/rule selection -> command safety -> sampled device dispatch
 -> sampled observation -> emergency stop -> stopped observation -> verification
 -> causal replay joined with sealed native deployment history
```

The learned case selects the ONNX-produced velocity candidate, checks that the
command is clamped, verifies actual elapsed-time movement, and completes a
verified emergency stop. Lifecycle replay covers the native task's actual load
and unload receipts, with matching episode and runtime-generation provenance.
The local-abandonment case executes the rule without consuming the native result,
stops, and only then retires the exact late response. It does not fabricate native
cancellation or route that result to a second action.

The available-result fixture waits only during qualification startup, before
constructing a control loop or issuing any motion. The separate `drive_control`
helper receives an already available receipt (or none), owns the sole device,
and contains no backend, queue wait, sleep or model-task reference. Shutdown and
late-result collection occur after that helper returns. This does **not** qualify
a continuously running periodic scheduler or claim that waiting during active
control is permitted. The abandonment fixture intentionally declines selection;
it does not prove that the native backend was blocked at that instant.

## Qualification

Eight deterministic adapter tests cover actual sampled integration and stop,
exact single-use dispatch samples, no clock read during actuation, unclamped lower
bounds, clock faults, high-water marks, invalidation by observation, atomic failure,
and constructor errors. Two native composition tests cover learned selection and
local abandonment through verified stop and lifecycle replay. The focused adapter
suite passes 17 tests; both native composition tests pass with the qualified library.

The native library is ONNX Runtime 1.23.2, SHA-256 rechecked as
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
The artifact remains `motion_delta_v1.onnx` with the pinned deployment digest.
Native tests explicitly skip when `KINETRA_ONNXRUNTIME_LIBRARY` is absent;
qualification runs must set it rather than counting skips as native evidence.
Full workspace qualification passes 872 tests across 26 test groups (10 new
tests), with the qualified native library explicitly supplied. Formatting,
all-target workspace check, warning-denying Clippy, Rust 1.85.0 all-target check,
warning-denying rustdoc, and the runtime compile-fail doctest pass. Protocol DTO
generation matches byte-for-byte with libprotoc 35.1, all 11 architecture metadata
declarations validate, and offline cargo-deny checks pass. The excluded MuJoCo
worker passes all-target Clippy with `DOCS_RS=1`; this is compilation coverage,
not a native MuJoCo run. The sequential gate command exits successfully.
Logs: `/tmp/kinetra-clocked-sim.ckQcty/`.

## Remaining scope and Rust review

The default worker still runs deterministic rule-driven motion. It must next
select a coherent execution mode at startup, transfer the bounded model client
to its control owner, submit and collect requests at bounded scheduled ticks,
retire late results, and continue supervisor service regardless of model progress.
That integration must cover repeated cycles, normal completion, cancellation,
recording pressure, peer loss and deadline failure in the actual executable.
It must not reuse the qualification-startup wait in an active controller.

This is a simple planar integrator using constant-command integration at observed
boundaries, not a dynamics-accurate MuJoCo or hardware test. Decision timestamps
are still stage-entry times; final verification/admission are not newly converted
to observed APIs. Sampling and acceptance are not atomic; complete action-validity
handoff, health eligibility and hardware safety remain necessary. No hard-real-time,
latency bound, training/perception loop or full vision completion is claimed.

The Rust skill prompted review of the 665-line mobile-base file: it remains one
adapter boundary and includes the existing deterministic tests. New clocked tests
and worker composition fixtures are ordinary files inside existing test boundaries.
There are no new crates, architectural directories, dependencies or unsafe blocks.
