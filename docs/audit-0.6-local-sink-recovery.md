# Complete local joint histories after failed event handoff

An external event sink can refuse or close while the preallocated local recorder
still retains every transition. Default streaming froze both sources at the
first failure. Consequently recording-degradation supervision could physically
stop the joint, but its complete local causal history was unavailable.

`JointExecution::start_streamed_retaining_local` explicitly selects retention
after sink `Full` or `Closed`. It uses the same preallocated event buffer and
bounded append operations. A failed sink is never retried. Preparation and sink
identity failures still prohibit primary admission. Default starts keep their
existing freeze behavior. No control-path allocation, device-clock read, I/O wait,
thread join, crate or dependency was added.

The first handoff failure still prohibits task-success receipts, ordinary event
export and failed-stream sealing. A separate immutable local-capture failure
latches any missing transition, rejected raw completion, timestamp/construction
error, capacity exhaustion or unsupported fault. Such histories cannot pass
`export_degraded_capture`, even if the independent Stop later physically verifies.
Local recording advances its time frontier when an event is retained, before
external handoff; failed delivery cannot erase that chronology.

The allocating export runs outside control and returns `JointDegradedCapture`:
complete locally retained events together with the original typed handoff failure.
It requires a successfully retained non-success terminal. The caller must keep
that failure metadata with the events. Existing archive bytes preserve control
facts and causal outcomes, but do not serialize the new Rust wrapper's precise
handoff error. This API neither seals the failed original stream nor proves
storage durability. Process loss before copying local memory remains unqualified.

The later explicit `export_degraded_capture_at` API closes local admission and
serializes the original handoff facts in private protocol 1.28; see
[the offline report audit](audit-0.6-handoff-report.md). The zero-argument export
described here still returns the original wrapper without adding a report.

Recording-degradation supervision now emits its existing domain event and records
verified Stop plus `Failed(Recording, RecordingDegraded)` at the actual detection
time. Replay requires trusted joint timing, a pending primary/arrival flight and
no earlier selected fault. Session, primary, holding and arrival-Stop deadlines
must all remain live at detection. Exact Stop binding then reuses the existing
reserved admission, actual ACK reception, fresh commissioned feedback and terminal
contracts. An already admitted arrival Stop keeps its original entry, deadline
and target verification goal; degradation never authorizes another Stop or budget
extension. Higher-priority faults retain their original cause instead.

Coverage runs actual simulator execution and bounded sink faults through:

- Full/Closed handoff, measured stationary Stop and local archive byte roundtrip;
- holding expiry taking precedence over recording loss;
- separate Stop ACK and observation timeouts without stopping claims;
- accepted arrival Stop adoption at 99 ms with its original 100 ms deadline;
- actual refused Stop with original 50/70 ms admission budget and 53 ms observation;
- preparation/identity rejection before any primary command;
- local overflow after sink failure, blocking complete export despite verified Stop;
- deleted/repeated fault origin, later fault time, extended adopted deadline and
  forged terminal occurrence, all structurally valid but rejected by causal replay.

The recording module's size was reviewed: its added retention policy, export DTO
and failure latch govern the same existing bounded capture lifecycle. No new
module or ownership boundary was introduced. Existing normal, fault, refusal and
file-worker histories remain under regression. Wire schema, private peer version
1.27, archive v2 and stream v3 are unchanged; this reuses `RecordingDegraded`.

Physical hardware, power-cut storage behavior and the excluded native simulator
remain unqualified. Histories with genuinely missing local events cannot be made
complete by this mode and remain explicitly rejected.

## Qualification

Final workspace verification passed:

- `cargo fmt --all -- --check`;
- `cargo check --workspace --all-targets`;
- `cargo clippy --workspace --all-targets -- -D warnings`;
- `cargo test --workspace --all-targets -- --nocapture`: 1,145 tests across
  30 result groups, zero failures, zero ignored tests and no skip notices;
  the joint archive suite passed 45 tests, including six added regressions;
- `python3 tools/check_architecture_metadata.py`: 12 crate declarations passed;
- pinned `libprotoc 35.1` generation checked all committed DTOs byte-for-byte.

Native ONNX tests used qualified macOS ARM64 ONNX Runtime 1.23.2 through
both `KINETRA_ONNXRUNTIME_LIBRARY` and `ORT_DYLIB_PATH`, pointing to
`tmp/qualified-onnx-1.23.2/libonnxruntime.1.23.2.dylib`.
Full log: `/tmp/kinetra-retained-sink-final.log`. Targeted archive log:
`/tmp/kinetra-retained-sink-archive.log`.
