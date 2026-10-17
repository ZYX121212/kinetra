# Replay normal arrival through the independently reserved Stop

Date: 2026-09-11.

`JointArrivalStopSubmitted` distinguishes actual bounded owner submission from
prior reservation. It records primary/Stop action identities, sampled submission
time and the exclusive completion deadline fixed by live supervision. The
execution facade exposes this historical payload only after an accepted normal
arrival Stop; primary Stop, unused reservation and cancellation/fault Stop do not
produce it. Later failure does not erase an earlier accepted submission.

Private protocol 1.9 adds tag 49. The codec requires distinct action identities,
complete timestamps and a nonempty same-clock completion window. It does not
interpret submission as dispatch or an ACK. Pinned protoc 35.1 DTOs and the schema
fingerprint were regenerated.

Configured joint replay accepts this transition only after the primary ACK and
observation. The current command must match the complete primary permit-use record
bound to the reserved Stop. Independently configured verification checks coherent,
fresh feedback, source/version and target tolerance, allowing the joint still to
be moving at the target. No current failure, fallback or prior Stop admission may
exist. The completion window must fit proposal, recorded session and reserved
Stop expiry. Transition uses the already consumed Stop permit; it issues no new
authority or permit use.

Subsequent write must occur no earlier than Stop submission and within its
reserved dispatch window. The Stop needs its own exact ACK and fresh observation.
Outcome recomputation checks the original target and stationary tolerance and
rejects verification at or beyond the fixed completion deadline.

Public replay tests exercise the full semantic/authorization/primary/arrival/Stop/
verification event stream and seven invalid variants. Protocol tests cover
roundtrip and five invalid submissions. The live SimJoint preparation test checks
that normal arrival exposes the real Stop flight times/identities while
cancellation does not pretend to be arrival.

Remaining: automatic event emission, complete fault/cancellation two-flight replay,
and independent reconstruction of the holding deadline and Stop-budget cap from
recorded setup. This transition validates the supplied completion window against
available causal bounds; it does not yet establish those additional limits from
an episode alone. Tests of constructed event streams are not hardware qualification.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, pinned DTO regeneration and 1027 tests in
28 groups. Both native-library variables selected qualified ONNX Runtime 1.23.2;
there were no failures, ignored tests or native skip diagnostics. All 39
supervised-process tests passed. Log:
`/tmp/kinetra-joint-arrival-stop-replay-tests.log`.
