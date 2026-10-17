# Normal-arrival Stop admission refusal

Motion arrival does not prove final stopping. Previously the watchdog could
refuse the reserved arrival Stop without selecting a cause, and a later
cancellation could relabel that earlier attempt as a fault Stop. Such histories
had to freeze as `FaultPath` instead of preserving a complete failure outcome.

The watchdog now latches `ArrivalStopAdmissionRejected` on actual owner refusal,
retaining the reserved action identity and original arrival supervision time.
This is independent of validated admission entry and the first valid post-return
clock sample. Later cancellation, holding expiry, primary timeout or session
expiry cannot replace it or resubmit the consumed token. `StopRejected` never
means an accepted Stop, physical dispatch, ACK or stopping proof.

The bounded recorder emits `JointArrivalStopAdmissionRejected` followed by a
failed terminal in one atomic two-event batch. The event retains exact primary
and Stop identities, arrival selection, actual entry, original clipped deadline
and post-return observation. Core validation requires selection before entry,
entry before the exclusive completion deadline, observation after entry and a
comparable recording envelope. Refusal observation may occur after the intended
deadline; no accepted flight is retroactively created or timed out.

The terminal remains `FallbackFailed` at `Supervisor`, occurring at the valid
post-return sample with no physical conclusion. Missing or incoherent post-return
time freezes complete capture, while the fixed snapshot retains the first
refusal cause and attempt. No fabricated refusal timestamp or success receipt
is produced. A complete failed stream may seal outside control.

Replay requires the exact independently reserved Stop, the primary motion ACK
and actual reception, explicit observation-check time, trusted feedback lineage
and fresh arrival comparison within commissioned position tolerance. It reuses
the same arrival verification contract as accepted arrival Stop, without
installing a flight. The original deadline is computed from arrival selection
plus Stop budget, clipped by primary, holding and session bounds. A delayed
submission entry cannot extend it. Identity changes, decision before the actual
comparison, altered deadlines, legacy observation downgrade and fault-origin
relabeling are rejected. A completion for refused Stop cannot manufacture success.

Coverage includes ordinary refusal, delayed entry, a holding-clipped deadline
with refusal observation after expiry, missing post-return clock, later
cancellation/expiry, sealed archive roundtrip and delayed capture. The actual
bounded file worker seals and reopens the failure history. These fixtures use
simulation and scripted owner-clock/refusal behavior; they do not qualify
physical hardware or actual device bus rejection.

Private live peer version is 1.26. Protobuf tag 57 carries the new event; pinned
DTO generation and the exact control-schema digest are updated. Existing tag 56
fault-refusal evidence is unchanged. Sealed archive v2 and stream v3 formats are
unchanged. No dependency, crate/module boundary, allocation or blocking control
work was added. The existing single post-return clock read on refusal is reused.

The existing accepted-arrival event still omits the original supervision time.
Its legacy qualification computes the budget from submission entry, so a drift
between decision and entry remains an open accepted-Stop timing path. This
refusal change carries those times separately and does not claim to fix that
accepted-Stop case.

Complete recording-degradation histories, physical hardware, storage power-cut
behavior and the excluded native simulator remain unfinished or unqualified.
This runtime continues to complement independent hardware protection and safety.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,135 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 36 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Final-source test output:
`/tmp/kinetra-arrival-stop-refusal.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified committed DTOs byte-for-byte. These checks do not qualify
physical hardware, storage power-cut behavior or the excluded native simulator.
