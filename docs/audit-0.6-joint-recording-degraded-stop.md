# Stop automatically when joint recording degrades

Date: 2026-09-11

Before this change an incomplete automatic journal rejected successful receipts,
but callers still had to request cancellation or wait for an existing deadline.
`JointExecution::supervise` now passes a typed recording-degradation interruption
to its watchdog whenever capture has failed. On that supervision cadence the
watchdog samples owner time, latches `RecordingDegraded { detected_at }`, and
submits or joins the existing independently authorized Stop. There is no wait,
new allocation, synthesized permit or extra cancellation dependency.

This does not create a background loop: the trusted owner must continue calling
supervision independently of completion and observation traffic. The timestamp
is when supervision observed degradation, not a reconstructed recording-failure
time. The journal independently retains its first capture error.

Previously latched watchdog causes remain immutable. If the same supervision
call also detects lease expiry, a completion deadline, holding expiry or owner
failure, the existing safety precedence wins. Once degradation is latched, a
later cancellation cannot replace it, lease renewal is rejected, and repeated
supervision cannot issue another Stop. An on-time physical comparison that has
not yet settled supervision cannot hide known recording failure as task success.
Already settled physical completion remains settled: failure to append its final
record still rejects a recorded success receipt but does not restart actuation.

Behavioral tests exhaust the recorder while the joint moves, then supervise
without requesting cancellation. They verify the actual Stop ACK and stationary
outcome, immutable cause across later cancellation, rejected renewal and no
repeated command. Delayed supervision at holding expiry retains the holding
fault instead of relabelling it as a recording fault. A separate test verifies
that journal exhaustion after physical settlement never submits another Stop.

Formatting, workspace all-target compilation, warnings-as-errors Clippy and
12-crate architecture metadata validation passed. Workspace all-target tests:
1,045 passed in 28 groups, zero failed or ignored. Both native library variables
selected qualified ONNX Runtime 1.23.2, with zero native skips. All 39 supervised
process tests passed. Log: `/tmp/kinetra-recording-degraded-qualified.log`.

This is a local change within the approved joint module with no dependency,
crate, directory or protocol change. The shared simulator fixture remains a
large test-only file; no production module boundary was expanded. Complete fault
and cancellation event encoding, durable export, fault replay, worker integration
and actual hardware qualification remain unfinished. Frozen event storage is not
silently presented as a complete failure episode.
