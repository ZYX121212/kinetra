# 0.6 native joint failure/runtime composition audit

Two additional worker integration tests exercise failure after an actual positive
native WRITE on the same nonblocking Unix kernel stream used by the full Skill
spine. The deterministic peer consumes the 16-byte primary command, then either
closes its response channel or supplies a status with corrupt CRC. Neither fixture
opens a serial port or physically commands a drive.

## Preserved effects and denied Stop

The native owner retains exact primary action identity, known 16-byte reported
prefix, last verified local anchor and original EOF/CRC first cause. No ACK is
created. A later actual sample dates the typed Transport failure, which is retained,
published through the fixed completion lane and routed into the original runtime
flight. Submission, native effect, protocol acceptance and measured outcome remain
separate evidence; a failed transaction cannot erase its known write prefix.

Independent runtime supervision selects fallback after the original completion
failure. The closed native admission path refuses the separately prepared Stop;
the journal retains its exact admission attempt without inventing a Stop flight,
ACK or stationary receipt. Successful task receipt remains unavailable. The
runtime recording and causal replay retain the original failed completion and
unverified physical stopping; no FallbackVerified event or successful conclusion
appears. No independent hardware-watchdog stop is assumed or synthesized.

After accepted custody settles, owner progression closes. Its first fault remains
unchanged. The peer's still-open receive side finds no further WRITE, READ or retry
bytes, verifying isolation without an implicit Stop or resend. Existing success
and cancellation composition tests continue alongside these failure paths.

## Scope and qualification

This strengthens the approved worker test composition using existing public
hardware/core/runtime interfaces and the previously reviewed worker-only hardware
dev dependency. No production entrypoint, dependency, crate, unsafe code, reset,
reconnect or physical qualification is added. The integration test remains one
coherent kernel-stream fixture near 500 lines; test setup, successful settlement
and failure-replay assertions are separate helpers within the existing test file.

These tests establish software failure propagation and replay, not USB serial
latency, acquisition timing, real cable/power loss behavior or certified stopping.
Production serial startup/lifecycle and actual-drive acceptance remain open.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. All-target workspace
tests passed with both native ONNX variables selecting qualified 1.23.2:
1,294 passing tests across 31 groups, zero failures/ignored/native skips; hardware
library 145, native joint composition 4, read-only Unix probe 7, supervised process
integration 39 (8.95 s). Full output:
`/tmp/kinetra-joint-native-failure-final.log`.
