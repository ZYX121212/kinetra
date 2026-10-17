# Accepted arrival Stop: original decision time

A legitimate execution decided to stop at 100 ms, entered device admission at
105 ms and retained its original 120 ms deadline. It completed a real simulator
Stop with ACK and fresh stationary feedback. Before this change, causal replay
recomputed the budget from entry and rejected that history with
`JointTimingContract`. The regression was run failing before implementation.

The watchdog now retains its immutable arrival decision sample independently
of the accepted flight's owner-entry sample. Automatic capture emits
`JointArrivalStopAdmitted`, carrying exact primary/Stop identities, decision,
entry and the original clipped completion deadline. Core construction requires
distinct actions, decision no later than entry, entry strictly before deadline
and recording no earlier than entry. Neither timestamp proves physical dispatch,
ACK, stopping or task success by itself.

Replay validates arrival against actual comparison/reception evidence and
trusted commissioned feedback at the original decision time. It recomputes the
original budget there, clipped by primary, holding and lease bounds, then checks
entry against that unchanged deadline before installing the accepted Stop.
ACK and new stationary target feedback remain required. Later cancellation
adopts the same Stop, original entry and deadline without retry or extension.
The cancellation disposition recognizes the new admitted event.

Legacy `JointArrivalStopSubmitted` remains structurally readable. Causal
qualification requires its deadline to be identical throughout the possible
selection interval from explicit comparison to recorded entry. Matching
endpoints prove that invariant because the configured deadline is monotone
and clipped by fixed bounds. Replay validates fresh arrival at entry
conservatively; it does not expose an inferred original selection timestamp.
An unclipped delayed entry cannot qualify after decision evidence is removed.
A holding-clipped legacy history with an invariant deadline remains qualified.

Coverage includes the previously failing delayed admission, sealed archive
roundtrip, delayed capture, altered decision/deadline rejection, legacy
information downgrade, holding-clipped sub-millisecond entry delay and later
cancellation with measured target stopping. Existing arrival/fault/refusal
histories and actual bounded file-recorder fixtures remain under regression.
These are simulator/clock-script qualifications, not physical hardware tests.

Private peer version is 1.27; Protobuf tag 58 carries admitted decision/entry
facts. Pinned DTO generation and exact schema digest are updated. Tag 49,
sealed archive v2 and stream v3 formats remain unchanged. No dependency,
crate/module boundary, allocation, blocking work or extra device-clock read
was added to control paths. The original decision sample is retained once.

Complete recording-degradation histories, physical hardware, storage power-cut
behavior and the excluded native simulator remain unfinished or unqualified.

## Qualification

Final workspace verification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,139 tests across
  30 result groups, zero failures, zero ignored tests and no skip notices.
  The joint archive and supervised execution suites each passed 39 tests.
- `python3 tools/check_architecture_metadata.py`: 12 crate declarations passed.
- Pinned `libprotoc 35.1` generation verified all committed DTOs byte-for-byte.

Native ONNX tests used the qualified macOS ARM64 ONNX Runtime 1.23.2 library
at `tmp/qualified-onnx-1.23.2/libonnxruntime.1.23.2.dylib`, supplied through
both `KINETRA_ONNXRUNTIME_LIBRARY` and `ORT_DYLIB_PATH`. The full test log is
`/tmp/kinetra-arrival-admission-time.log`. This verification does not extend
qualification to physical hardware or the excluded native simulator.
