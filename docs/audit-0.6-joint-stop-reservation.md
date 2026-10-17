# Record independent joint Stop reservation before dispatch

Date: 2026-09-11.

`JointStopReserved` records a primary action identity and the independently
preauthorized Stop command. `JointPreparationEvidence::stop_reservation` produces
this payload from actual preparation evidence without consuming another token.
Reservation does not report queue admission, device writing or physical success.

Private protocol 1.8 adds tag 48. Encoding reuses the existing typed command
representation; decoding requires a complete Stop, a distinct primary identity,
valid finite command evidence and the matching execution envelope. Velocity,
including zero velocity, cannot masquerade as a Stop reservation. Pinned protoc
35.1 generated DTOs and the schema fingerprint were updated.

Causal replay retains the original accepted authority evaluation and accepts one
reservation after the primary command record, before dispatch. Primary and Stop
must match subject, scope, state evidence, command evaluation, resource binding,
issue time and consumption time; Stop must use one permit use and a distinct
action identity. Its expiry must cover primary permit expiry and the armed
session deadline without exceeding accepted authority. Its dispatch cutoff must
retain the complete Stop permit window. The retained association
uses the full primary permit-use record, not just its action ID.

A joint velocity command cannot proceed to dispatch without this exact retained
reservation. Existing primary Stop executions need no second Stop. The reservation
cannot be repeated or rebound. This does not yet activate or settle the reserved
Stop in replay: the explicit later-submission transition, complete two-flight
fault/arrival replay, and automatic recorder remain open.

Tests cover real preparation-to-payload conversion, Protobuf roundtrip and invalid
missing/same-action/wrong-execution reservations, typed Stop enforcement, wrong
primary binding, duplication, missing reserve and successful guarded dispatch.
No dependency or device handle was added. Physical hardware remains unqualified.

Final verification passed: formatting, workspace all-target check, Clippy with
warnings denied, 12-crate architecture metadata, pinned DTO regeneration and
1023 tests in 28 groups. Both native-library variables selected qualified ONNX
Runtime 1.23.2; no native skip diagnostics occurred. All 39 supervised-process
tests passed. Final log:
`/tmp/kinetra-joint-stop-reservation-qualified-tests.log`.

An earlier full run failed `unreached_target_retains_terminal_evidence_across_the_process_boundary`:
worker exit code 2 caused an unexpected EOF after partial motion evidence. The
isolated reproduction and subsequent full run passed without changing timeouts
or production logic. Root cause remains unestablished; successful reruns do not
resolve this intermittent process failure. Preserve the initial log at
`/tmp/kinetra-joint-stop-reservation-tests.log` for follow-up diagnostics.
