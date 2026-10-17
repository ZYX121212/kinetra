# Generate joint preparation events from trusted evidence

Date: 2026-09-11

`JointPreparationEvidence::events` produces a fixed thirteen-event iterator from
actual Skill preparation: invocation, capability evaluation, typed joint intent,
request, accepted authority, intent safety, primary permit, armed watchdog,
policy candidate, independent command safety, consumed permit, checked primary
command, and the independently reserved Stop. It preserves original timestamps,
identities, state lineage, permit validity and safety findings. It neither
allocates storage nor accesses a device. Policy identity is supplied by the
trusted owner that configured the implementation; this API does not authenticate
that caller-supplied identity.

The iterator does not assert submission, a physical write, observation or task
success. The owner supplies event IDs, recording timestamps and episode sequences.
The atomic recorder can append the preconstructed batch without partial history.
Consumption of only part of an iterator is not itself an atomic append.

## Preissued authority

A legitimate accepted grant can precede request admission. Replay previously
rejected that retained original evaluation time as a backwards event. It now
allows deferred accepted-authority evidence only through the existing phase and
scope checks, and verifies its half-open validity against the recorded request.
The execution time high-water mark is not lowered. Expired grants, foreign scope,
and subsequent safety events predating admission remain rejected. Rejected
authority events do not receive this deferred-time exception.

## Behavioral evidence

Real joint preparation is converted to a thirteen-event batch both immediately
and after a ten-millisecond admission delay using the original zero-time grant.
The batch replays as a pending `PermitUsed` prefix, never a completed task.

A separate test drives the actual simulated joint through moving arrival,
independent Stop, both device ACKs, fresh feedback and settled task receipt. Its
automatically generated preparation prefix joins the collected transitions into
21 events. Replay under independent verifier, holding and Stop-budget settings
reaches `Completed`. The later events in this test are still collected by test
helpers; this is not a claim of automatic full execution recording.

Formatting, workspace all-target check, warnings-as-errors Clippy and the 12-crate
architecture metadata check passed. Workspace all-target tests: 1,036 passed in
28 groups, zero failed or ignored. Both ONNX native-library variables selected
the qualified 1.23.2 library; no native tests reported skips. Log:
`/tmp/kinetra-preparation-events-qualified-tests.log`.

No protocol, crate, dependency or module boundary changed. Remaining work includes
automatic capture at dispatch/completion, feedback, heartbeat, cancellation and
fault transitions; preserving all intermediate renewals; and recording failure
handling that does not impede the independently reserved physical Stop.
