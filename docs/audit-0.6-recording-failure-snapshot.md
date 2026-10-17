# Joint capture failure in detached fault evidence

A fixed `JointFaultSnapshot` retained accepted primary/Stop evidence after event
capture froze, but a caller copying that snapshot before releasing its execution
lost the journal's typed capture failure. A physical cause such as holding expiry
can correctly take precedence over recording degradation; that cause alone cannot
explain why the event history is incomplete.

The snapshot now carries `recording_failure()`, independently of its immutable
watchdog cause. Initial capture samples the journal's known failure. When a later
append latches the first failure, it also updates the existing fixed snapshot.
This includes failure in the same supervision transition, after the snapshot was
initially retained. Subsequent errors cannot replace the original failure.
Previously copied snapshots remain immutable values and do not change retroactively.

The regression failed before the latch update: a cancellation submitted Stop and
retained its snapshot, then its bounded sink rejected capture with `Full`; the
snapshot still reported `None`. After the fix it immediately reports the original
typed sink failure. Tests follow accepted ACK and fresh measured stopping, repeated
supervision, cancellation and execution release. Exhausted event storage retains
its original recorder failure even when holding expiry takes priority. Worker
integration covers both a closed sink and a rejected handoff; normal, fully
recorded physical faults retain `None` rather than inventing recording degradation.

No timestamp is invented for this diagnostic, and no new event, wire field,
dependency, module, allocation or device-clock read is introduced. The additional
field is fixed storage. A snapshot is auxiliary fault evidence, not a replacement
for omitted transitions. Frozen histories still cannot be sealed or qualified as
complete replayable episodes, and physical stopping still requires actual ACK and
fresh verification. Complete recording-degradation histories, physical hardware,
power-cut durability and the excluded native simulator remain unqualified.

## Qualification

Workspace format, all-target compilation and Clippy with warnings denied passed.
The full all-target workspace test run passed 1,139 tests across 30 result groups,
with zero failures, zero ignored tests and no skip notices. After consolidating
the regression's initial assertions into its existing helper for the function
size lint, the final simulator library tests passed all 109 cases again.
Architecture metadata validation passed for all 12 crate declarations.

The native ONNX tests used qualified macOS ARM64 ONNX Runtime 1.23.2 through
both `KINETRA_ONNXRUNTIME_LIBRARY` and `ORT_DYLIB_PATH`, pointing to
`tmp/qualified-onnx-1.23.2/libonnxruntime.1.23.2.dylib`.
Logs: `/tmp/kinetra-recording-failure-snapshot-final.log` and
`/tmp/kinetra-recording-failure-snapshot-sim-final.log`. The failing-then-passing
regression logs are `/tmp/kinetra-recording-failure-snapshot-red.log` and
`/tmp/kinetra-recording-failure-snapshot-green.log`.
