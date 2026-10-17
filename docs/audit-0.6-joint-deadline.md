# Explicit joint-flight completion deadlines

Date: 2026-09-08. Extends the approved
[asynchronous joint command flight](audit-0.6-joint-flight.md).

Flight submission now requires a same-clock, strictly future completion
deadline. It is separate from permit expiry: permit expiry governs physical
handoff, while this deadline governs receiving completion and verifying the
physical outcome. A receipt may report a previously completed outcome later.

`check_deadline` is a constant-work local supervision operation. At the exclusive
boundary it latches the first deadline, actual detection time and interrupted
phase. Missing ACK traffic cannot prevent detection if the execution owner calls
the method on its bounded cadence. Late ACK reception and late observation
also detect expiry. Backdated/foreign supervision clocks cannot relabel time.

A timeout never fabricates a device failure or ACK. The flight continues to
accept its one exact late owner completion for causal evidence, but remains
TimedOut and cannot produce success. Duplicate/foreign completions stay rejected.
The independently reserved Stop uses its own token, ACK, deadline and fresh
observation; its successful physical receipt cannot erase the original timeout.

Four new simulator tests cover no-traffic expiry at the exact boundary, retained
late ACK and immutable first detection, automatic detection on late ACK receipt,
verification before/at the deadline, reporting completed outcomes afterward,
invalid submission deadlines and supervision clocks, and a separate verified
Stop after the original timeout. Existing flight tests now explicitly configure
their completion deadline rather than silently waiting without a bound.

The owner must still call supervision on cadence, route the returned timeout
to the reserved Stop path and record both outcomes. This component does not yet
implement that full session owner, a physical holding-time watchdog, joint event
replay or certified hardware stopping. The distinction between a completion
deadline and a physical handoff/holding bound must survive that assembly.

Validation passed: formatting, workspace all-target compilation, Clippy with
warnings denied, 12-crate architecture metadata, and 964 workspace tests in 28
groups with no ignored tests. All 39 supervised-process cases passed. Log:
`/tmp/kinetra-joint-deadline-tests.log`. Native ONNX used the existing qualified
1.23.2 library; no excluded MuJoCo or physical hardware qualification is claimed.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
