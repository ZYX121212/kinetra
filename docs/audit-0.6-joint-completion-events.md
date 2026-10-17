# Preserve accepted joint owner completions in causal events

Date: 2026-09-12

Accepted joint owner failures and supersessions previously froze normal recording
with only a generic `FaultPath` marker. The in-memory flight retained the actual
result, but its detached event prefix omitted the action, failure reason and
occurrence time. This increment adds that evidence without treating it as a
verified physical outcome.

`JointCompletionReceived` carries the typed owner completion and the validated
routing reception timestamp. ACK retains its device, execution, intent, action,
physical dispatch and acknowledgement identities/times. Failure retains its
action, detection time and one of Transport, Timeout, Clock, Expired or Rejected.
Supersession retains its action and occurrence time. Event construction checks
occurrence <= reception <= recording in one clock domain, and binds embedded
ACK execution identity to the outer event. This event is for accepted completions;
rejected raw handoffs remain in the separate fixed diagnostic slot.

The existing private protocol is now exactly 1.10. Tag 50 carries an explicit
completion oneof; missing variants, unknown/unspecified failure codes, malformed
identities and missing or inconsistent timestamps are rejected. The pinned
protoc 35.1 generator produced the DTOs; the exact schema digest was updated.
Older private-protocol versions remain rejected at the header boundary.

The bounded joint journal appends an accepted failure or supersession before
freezing normal capture with `FaultPath`. Earlier capture failure is never
overwritten, and exhaustion cannot overwrite older evidence. Normal ACKs retain
the existing atomic dispatch/ACK pair. No new queue, allocation or device access
was added to recording. The next supervision cadence still requests the reserved
Stop according to existing cause precedence.

Replay requires a typed joint proposal, exact consumed command and required Stop
reservation. Failure/supersession must identify that command and occur no earlier
than its permit use (or recorded arrival Stop admission). Failure can legitimately
arrive after the dispatch deadline. The new `JointCompletionEnded` phase preserves
a validated prefix, has no verification conclusion or terminal receipt, and
rejects continuation until recovery replay is implemented. ACK uses the existing
dispatch deadline and causal-identity checks before reaching `Acknowledged`.
Neither ACK, supersession nor failure establishes a verified physical Stop.

Behavioral tests cover all seven wire outcomes, actual protobuf byte roundtrips,
missing/unknown/invalid data, foreign clocks and ACK execution mismatch; replay
rejects wrong action identity, pre-admission occurrence, late physical dispatch,
duplicate completion and fabricated success after a failed command. Simulation
covers injected transport failure/supersession and a real queued command rejected
by the simulated owner at its exclusive dispatch deadline. The journal retains
the exact result, replay stops at the failure prefix and supervision submits the
independent Stop.

Module review: event.rs remains the centralized typed event/validation contract;
evidence.rs remains its protocol mapping. Their existing size falls under the
DTO/schema-mapping exception. replay.rs remains an existing large offline causal
state machine; this change adds one phase helper and reuses existing checks,
without introducing an adapter or another ownership boundary. Recording remains
272 lines. No dependency, crate or module boundary changed.

Complete cancellation/fault Stop histories, timeout-cause encoding, durable joint
fault export and worker integration remain unfinished. A journal that had already
failed cannot append this event; the flight still retains its accepted completion.
Physical hardware and excluded native simulators were not qualified. This change
does not establish hard real-time scheduling or certified hardware safety.

Validation: formatting, all-target workspace compilation, warnings-as-errors
Clippy and 12-crate architecture metadata checks passed. Protoc 35.1 regeneration
matched every committed DTO byte-for-byte, and the schema digest matched.
Workspace all-target tests passed: 1,053 tests in 28 groups, zero failed or
ignored, including all 39 supervised-process tests. Both native-library variables
selected the qualified ONNX Runtime 1.23.2 library; zero native skip notices. Log:
`/tmp/kinetra-joint-completion-events-qualified.log`.
