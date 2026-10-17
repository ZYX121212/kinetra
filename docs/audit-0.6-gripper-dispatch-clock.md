# Gripper dispatch-boundary clock qualification

Date: 2026-09-07.

## Problem and change

The gripper execution path previously authorized dispatch against a timestamp
supplied before policy, safety, permit use and evidence recording. Unlike the
motion HAL, the gripper HAL could not report the actual dispatch-boundary time.
A live adapter could therefore be called after permit expiry while carrying an
older, apparently valid dispatch timestamp.

`GripperDevice::dispatch_timestamp` now requires an explicit adapter clock
implementation. Both normal dispatch and controlled-stop fallback sample it
only after recording permit use. Foreign clocks, backwards samples and clock
errors terminate before `dispatch`; no failed sample is clamped or relabeled.
A coherent sample is passed to `authorize_dispatch`, which enforces the
exclusive permit deadline. Dispatch evidence and acknowledgement matching use
that exact sample. Clock failures retain the last recorded permit-use instant;
expiry failures retain the observed expiry instant. A failed fallback is not
reported as physical stop success.

This is a source-breaking trait addition for external gripper implementers.
The in-tree deterministic simulator explicitly returns the requested virtual
instant. It does not claim a wall-clock reading. No crate, dependency direction,
module tree, protocol representation, or new event type is introduced.

The existing gripper orchestration file remains large, but this change stays
within its existing dispatch responsibility. Structural decomposition is left
for a separately approved proposal rather than mixed into the safety fix.

## Behavioral evidence

The runtime tests cover normal commands and cancellation stops against:

- samples before permit use and before the requested dispatch boundary;
- a foreign clock domain and an unavailable clock;
- exact permit expiry and one instant after expiry;
- a valid sample later than the supplied planned dispatch time.

Rejected cases assert zero device dispatch calls, the exact failure stage,
reason and causal timestamp, and terminal causal replay. Accepted cases assert
one device call, actual dispatch time, physical-observation verification and
completed or cancellation replay. Existing gripper tests retain intent
rejection, command interruption, reserve fallback, session/resource expiry,
and cancellation of an in-flight action.

## Qualification boundary

This is a necessary live-device boundary, not a real hardware driver or a
hard-real-time qualification. All device execution tests here use simulation
or deterministic test adapters. Sampling immediately before a call does not
make its subsequent bus transfer atomic. A live adapter must enforce bounded
handoff, device-side timeout/watchdog semantics and honest feedback.

The later [stage clock qualification](audit-0.6-gripper-stage-clock.md) adds
optional actual-time policy/safety/permit entry sampling; the original API
retains caller-supplied timing.
The later [acquisition clock qualification](audit-0.6-gripper-acquisition-clock.md)
adds optional actual-time observation and retained completion. Live gripper
scheduling requires further qualification. Transport failure, host death and
physical stopping require hardware evidence; a software terminal receipt alone
does not prove the actuator has stopped.

## Observation evidence follow-up (2026-09-08)

The fixed-time gripper observation path now validates the source timestamp
before recording `GripperObserved`: it must share the acknowledgement clock
and fall within the inclusive acknowledgement-to-recording interval. A stale,
foreign-clock, or future observation produces `ObservationInvalid` terminal
evidence without inserting an invalid observation or relabeling its timestamp.
This closes a runtime/replay mismatch: previously a pre-ACK observation could
advance the runtime while making its own history unreplayable.

Cancellation-stop qualification also exposed rejection of a legitimate failed
fallback observation by causal replay. Replay now accepts that later failure
only while fallback is active and its dispatch has been acknowledged. The
terminal remains a failure, not successful cancellation or verified stopping.
The existing terminal-time validation still prevents backdating this failure.

The regression matrix covers ordinary and cancellation-stop dispatch with
source times before ACK, exactly at ACK, inside the interval, exactly at record
time, after record time, and in a foreign clock. It checks exact terminal reason,
absence of invalid observation events, one dispatch, and causal replay. A
separate replay test rejects that fallback failure before ACK, after observation,
and without active fallback. This initial follow-up did not implement observation
clock sampling or retained acquisition completion; those were subsequently added
in the [acquisition clock qualification](audit-0.6-gripper-acquisition-clock.md).

Final follow-up qualification passed formatting, workspace all-target checking,
warnings-denied Clippy, and all 912 tests across 28 groups (none ignored), with
the previously qualified ONNX Runtime 1.23.2 library explicitly supplied.
Architecture metadata passed for 12 crates. The all-workspace lint gate also
required a behavior-preserving `let ... else` simplification in the existing
joint simulator. Test output is retained locally at
`/tmp/kinetra-gripper-observation-final-tests.log`. The excluded native MuJoCo
suite and physical hardware were not exercised by this follow-up.

## Repository checks

The final implementation passed `cargo fmt --all -- --check`,
`cargo check --workspace --all-targets`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace --all-targets` on this host. The architecture metadata
checker passed for 11 crates, including the excluded native workspace metadata.
The separate MuJoCo native test suite was not run; it has no gripper HAL
implementation. No real-device test was available.
