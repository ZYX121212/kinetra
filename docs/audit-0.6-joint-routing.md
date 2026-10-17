# Bounded joint completion routing and retained acquisition

Date: 2026-09-08. Continues the approved single-joint execution slice after
[command flights](audit-0.6-joint-flight.md) and
[completion deadlines](audit-0.6-joint-deadline.md).

`JointCompletionRouter` binds one device and accepts references to one ordinary
flight and an optional independently submitted Stop flight. It validates the
device, exact permit subject/scope, distinct action IDs and Stop kind before
consuming the shared owner queue. One call polls at most one completion and
samples at most two owner clocks; retrying retained evidence samples one clock
without polling. It allocates no storage and adds no control-thread loop/wait.

The router samples before polling and after acquisition, retaining the exact
completion and original poll-start boundary before the second sample. Clock
failure, regression, unknown action and flight-level rejection therefore cannot
silently lose a consumed completion or replace it with the next queue item.
Successful routing returns the raw completion, original poll boundary, actual
acceptance time and resulting flight phase for recording. A delayed retry can
retain a real ACK while the flight remains TimedOut.

The caller can explicitly take rejected raw evidence for fault recording and
handling. This permits a reserved Stop ACK behind malformed evidence to be read
after the owner takes responsibility for the fault. The transfer does not mark
the completion accepted or reset the router's clock floor. It must never be used
as an implicit discard-and-continue policy.

Eight new deterministic simulator tests instrument queue polls and clock calls.
They cover one-at-a-time suppression/Stop routing, empty polls, pre-poll clock
failure, post-poll failure/regression/foreign clocks, retry without another read,
unknown/duplicate completion retention and explicit fault transfer, wrong-device
or wrong-kind flight sets, duplicate action identities and deadline expiry during
clock recovery. Existing runtime validation remains responsible for exact ACK
identity, phase and chronology.

This router is a component of the local execution owner, not a background
dispatcher or session supervisor. The owner must still tick deadlines without
completion traffic, issue/route independent stops, supervise command holding
time, and record typed joint events for replay. Skill/authority assembly,
physical owner qualification and public protocol exposure remain open.

Validation passed: formatting, workspace all-target compilation, Clippy with
warnings denied, 12-crate architecture metadata and 972 workspace tests in 28
groups with no ignored tests. All 39 supervised-process tests passed. Log:
`/tmp/kinetra-joint-routing-tests.log`. Native ONNX used the existing qualified
1.23.2 library. This run does not qualify excluded MuJoCo or physical hardware.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
