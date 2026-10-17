# Current process reliability and unresolved failure ledger

Date: 2026-10-03. Full vision goal remains active. This is a current-source
reliability observation, not a claim that historical intermittent failures have
been causally fixed or that the whole runtime is production qualified.

## Current evidence

After the output command checkpoint, the complete macOS supervised_sim suite
was run in 20 consecutive rounds. Every round passes all 39 distinct process
tests, zero failed/ignored, with the fixed native ONNX library enabled. This is
**780 repeated test executions**, not 780 additional requirements or new distinct
tests. The loop stops at the first failure. All rounds reached terminal success.
No live process handle or observation timeout was treated as completion.

Logs are `/tmp/kinetra-reliability-current-mac-stress-{0..19}.log`. The independent
receipt `/tmp/kinetra-reliability-current-mac-receipt.json` records each log's SHA,
round count, native-bootstrap presence and all 510 frozen source input hashes.
The current worktree matches the source qualified by the preceding output-command
checkpoint; no production Rust, test, configuration or timeout was changed during
this investigation. No new Linux process stress was performed or claimed.
The preceding Mac/Linux full 1,572-test / 37-group qualifications remain separate.

This run checks process startup/discovery, accepted and rejected invocations,
pressure/terminal evidence, parent loss, cancellation races, malformed peers,
watchdog/deadline termination, native startup/unload and shutdown/reaping behavior
through the existing actual process suite. Passing repetitions cannot prove every
scheduler interleaving or explain a failure that was not captured this time.

## Mechanisms with direct behavioral proof

| Mechanism | Evidence and present conclusion |
|---|---|
| Ordinary delayed observation rejected by offline envelope | `audit-0.7-deferred-observation-archive.md` documents sealed/stream round trips, preserved acquisition time, strict high-water checks and legacy refusal. The structural limitation is fixed; the old failed native run lacked a complete source archive, so its exact trace was not reproduced. |
| Delayed pressure replacing an already dispatched recording Stop | `audit-0.7-sdk-visual-profile.md` preserves a full failure trace and deterministic original-code failure with two Stop markers. Current actual simulation/host owners keep the original Stop; strict physical replay and parent checks pass. This demonstrated mechanism is fixed. |
| Child exit overtaking final shutdown-frame handoff | `audit-0.7-visual-replay-entry.md` documents an actual bounded reader/child regression with an injected empty poll, original-code failure, final drain acceptance and missing-drain refusal. This demonstrated race is fixed without changing shutdown deadlines. |

These conclusions apply to the reproduced mechanisms. They are not aliases for
all older observations that happened to return the same broad error category.

## Historical observations that remain unresolved

| Observation | Preserved evidence | What prevents closure |
|---|---|---|
| Terminal Profile refusal with only four tail events | Early process stress captures referenced by the recording-reserve and SDK-profile audits | A tail cannot identify the complete triggering prefix or prove duplicate fallback. Current assertions retain up to all 64 events for the next failure, but a passing round does not recover missing historical data. |
| Native bootstrap shutdown returned ProtocolFailure instead of Clean | `/tmp/kinetra-invalidation-all-stress-linux-17.log` | Original output lacks enough ordered parent/reader/child state to join this failure to the later proven shutdown-frame race. Current clean native exit does not supply that missing causal proof. |
| Control-owner error test failed before readiness with HandshakeTimeout | `/tmp/kinetra-recording-partial-mac-stress-1.log` | The failure occurred at spawn/readiness before the intended control-error assertion. The log does not establish whether startup/transport delay or another cause exhausted the budget. The current normal fixture still uses its original two-second handshake budget; it has not been enlarged to hide this observation. |

Future reproduction must preserve the complete bounded evidence and named primary
error before recovery assertions, correlate the exact invocation/generation,
and distinguish startup timeout, physical-profile rejection and shutdown protocol
classification. Failed output stays separate from passing qualification. A
candidate repair needs an actual deterministic failing case or equally direct
cause evidence, followed by the required full checks; neither broader acceptance
nor increased timeouts is justified merely by these historical logs.

## Product scope

No new dependency, crate/module/directory, protocol, actuator command or deployment
is introduced. The pending visual worker integration architecture proposal remains
pending. Camera/calibration/hardware qualification, actual visual process wiring,
input journals, retention/rerun and the rest of the original vision remain open.
This ledger consolidates current evidence so those work streams do not inherit a
false claim that all prior process failures have been closed.
