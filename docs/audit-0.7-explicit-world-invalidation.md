# V0.7 explicit World disappearance and bounded identity history, 2026-10-03

Status: implementation checkpoint in the approved visual execution architecture.
Final current-source qualification is recorded below after all required gates.
The previous goal turn made progress by qualifying accepted owner scene updates;
this turn implements explicit absence rather than silently deleting old evidence.
The original full product objective stays active.

## Implemented semantics

`WorldEntityInvalidation` is a fixed domain contract containing the exact previous
record/scene, next contiguous scene revision, typed reason and actual accepted
absence time. Reasons are `PerceptionLost`, `SourceUnavailable` and `OwnerRevoked`.
Constructor validation rejects reserved identities, skipped/overflowed revisions,
wrong clocks and acceptance before acquisition. Expired entities may be explicitly
invalidated; invalidation never renews their original freshness or erases movement.
This is the trusted owner's decision, not automatic detector-driven authority.

`invalidate_with_full_recording` checks the current exact visible selection,
finite history, IDs, chronology and sequence, records one complete atomic event,
then changes accepted visibility. Recording failure preserves the previous visible
record, revision, history/sequence and loss counters. It neither allocates nor
reads image bytes, invokes inference, waits for a service or accesses a device.
Catalog construction preallocates one absence-time entry alongside each fixed slot.

An absent identity retains its last complete record/source/version in the same
bounded slot. `get`, view lookup/iteration, length and public World projection hide
it. `retained_identity_count` makes the historical capacity visible separately.
A new identity cannot silently evict a retained absent one. Reappearance needs the
same source, strictly newer version and acquisition at or after accepted absence.
Single-record, complete-frame and model publication share these replacement checks.
Successful replacement clears the absence flag only after validation. Rejected
old/late/foreign observations preserve absence. Empty perception frames remain
invalid and do not imply a scene reset or deletion.

Even empty views check absence acceptance time: a view cannot claim future absence
at an earlier instant or use another clock. A hidden expired record does not make
an otherwise valid empty scene stale. Both borrowing iterator entry points exclude
hidden records, so public Agent reads cannot leak a still-retained old target.

The fixed identity horizon deliberately fails when historical capacity is full;
it does not offer an unreviewed silent forgetting/reset policy. An eventual reset
or source-ownership transfer needs explicit separate semantics.

## Source replay and physical execution

Complete source replay validates invalidation only outside a pending frame/visual
publication. Its previous selection must match the reconstructed visible catalog
and revision exactly; acceptance follows the last publication. It retains historical
ownership just like live publication. Invalidations are counted independently of
complete frames; a source revision advances for either kind of atomic change.
Partial/interleaved frames, substituted previous records, repeated absence and
late/old/foreign reappearance are rejected.

The decision-time source cursor applies absence only when its acceptance instant
has become visible. Joined replay compares the actual absent catalog/revision to
every recorded World check. Source archives allow an atomic invalidation tail and
retain the complete old record and reason, while still requiring coherent IDs,
sequences, clocks, bounds and a producer event count. This is structural storage;
only independently configured replay checks the exact causal predecessor/history.
A standalone invalidation event does not establish a successful physical task.

Actual trained native RGB inference is followed by the public Agent invocation,
existing authority/two Safety stages and a sole simulated device owner. Accepted
absence before admission activates no permit or dispatch. Accepted absence after
0.25 m of recorded movement makes the next World check fail, dispatches a measured
stationary Stop, and returns failure after joint archive save/sync/fresh reopening
and independently configured source/physical replay. Prior effects remain recorded.
Calibration checks and Stop independence from fresh World/calibration are preserved.

A separate actual native no-marker image is hash checked, inferred and decoded as
`NoCandidate`. It changes neither the previous target/version/expiry nor its scene
or source journal. The trusted owner then explicitly records perception loss; that
absence is reconstructed from the source. A negative inference does not automatically
publish, renew or silently delete a target. Native negative-image references use a
new slot generation. These test inputs remain frozen synthetic data and their control
timestamps are simulated, separate from observed-clock worker deadline tests.

## Protocol and architecture

Private control protocol 1.38 adds event tag 68 `WorldEntityInvalidated`, with exact
old selection, next revision, typed reason code and accepted timestamp. Invalid wire
reason, missing fields, impossible revision and time are rejected. All four DTOs
are regenerated with pinned libprotoc 35.1/prost-build 0.14.4. Control schema SHA:
`e4c16ba2df0a4662d5500fc0cc3c5cd97c078c92099a1afc22e375e38f9ff735`.
Agent/deployment/Episode schema hashes and independent archive/stream versions stay
unchanged. Exact-match live minor changes; read-only legacy stream 3 rejects new
absence evidence even when relabeled and correctly resealed as old.

No crate, production/test dependency, adapter/transport, module/directory boundary
or unsafe code was added. All changes remain inside existing approved core World,
metadata/event, runtime catalog/replay and protocol conversion boundaries. The new
runtime integration test is permitted test coverage, not a new architecture layer.
Core World (1,006 lines) remains typed contracts; runtime catalog (2,407 lines with
existing tests) remains one accepted-state owner. Repeated single-record publication
logic now reuses validated frame replacement. The new runtime fixture is 305 lines;
the 1,506-line native Agent fixture was reviewed under the integration-fixture size
exception. A narrowly documented `clippy::too_many_lines` expectation on the exhaustive
static event-kind mapping preserves one-to-one enum exhaustiveness; no control or
business-function lint was disabled to avoid implementation work.

## Remaining full-vision requirements

Absence is a trusted accepted-state decision, not authentication of a negative
model output, an upstream delivery guarantee or automatic physical safety certification.
This source witness retains the last positive visual publication and explicit absence;
it does not yet archive the negative worker's complete input/output history or
independently rerun retained image bytes. Separate calibration acceptance/invalidation
history, retained-image ownership/rerun, real camera correction/field calibration,
frozen real-domain accuracy and physical bench acceptance remain open.
Production IPC selection/current-artifact requalification, SDK/deployment/operations,
model/hardware ecosystem and the remaining original vision remain open. Earlier
transport HOLD decisions and pending host-replay dependency review are unchanged.

## Process-profile time correction and retained pressure findings

The first Linux full run rejected the ordinary supervised simulator result with
`VerifiedEvidenceRejected(Stream)`. Forty parallel process-suite repetitions on
instrumented tests reproduced the cause twice: a stationary observation acquired
at 1.70 s was recorded after a lease renewal applied at 1.95 s. The general runtime
replayer already accepts deferred motion observations and validates their exact
causal ACK. The process profile had incorrectly required adjacent evidence times
to increase, although acquisition and recording are distinct.

The profile now checks monotonically increasing **recording** time and preserves
an evidence-time high-water mark. Only typed motion observations may predate that
mark; their profile still requires the matching device, action and acknowledgement
and observation acquisition at or after that ACK. Subsequent control decisions
cannot move the high-water mark backward. Sequence, identity uniqueness, 64-event
bound, watchdog source history, authority, permit, verification and receipt joins
remain mandatory. No acquisition timestamp is rewritten or refreshed.

A deterministic behavioral regression inserts a renewal before the captured
stationary stop observation in the existing sealed deadline trace. The complete
failure/stop evidence remains valid, while moving acquisition before the ACK is
rejected. The supervised fixture now preserves bounded retained-event diagnostics
when verification fails; temporary library printing was removed.

The same pre-fix stress experiment also observed one native bootstrap cleanup
`ProtocolFailure` and one interrupted clamped-motion terminal stream. Another
40-repeat experiment stopped on recorder loss in the unreached-target fixture;
a concurrent macOS full run observed recorder loss in the clamped-target fixture.
These are unresolved process/recording pressure findings, **not** evidence that
physical stop or production supervision is qualified. The time correction does
not claim to repair these independent failures. Preserve the failed logs and
qualify a reserved recording/terminal budget and native cleanup separately.

## Current-source qualification

Current-source macOS `fmt --check`, full workspace/all-targets check, Clippy with
warnings denied, tests, pinned protocol regeneration and metadata checks passed.
Linux locked/offline full workspace/all-targets check and tests passed with native
ONNX enabled. Each platform passed **1,521 tests in 37 groups, zero ignored**.
Four generated DTO files match the pinned compiler output; metadata validates all
12 crates. Linux separately passed 12 native visual Agent tests and 11 native
vision tests, with actual native execution rather than a skipped library guard.

The independent Linux native bootstrap/archive regression produced 48 events,
`Verified`, stationary simulation feedback, `Clean` exit and a reaped child.
The qualification manifest covers 510 source/schema/model/training inputs and
an independent post-run hash check confirmed the current source matches exactly.
The owned qualification container was stopped, removed and independently confirmed
absent. All diagnostic and qualification driver handles reached terminal status.
No physical camera or actuator was operated.

Evidence logs are `/tmp/kinetra-invalidation-qualified-final-*.log` and
`/tmp/kinetra-invalidation-qualified-linux-*.log`; the inventory is
`/tmp/kinetra-invalidation-qualified-linux-source-manifest.json`. Earlier failed
runs remain under the `invalidation-linux`, `invalidation-stress2-linux`,
`invalidation-all-stress-linux` and `invalidation-diagnostic-final` prefixes.
A passing full run does not close the separately retained pressure/cleanup
findings above. Overall engineering estimate remains approximately **62%**;
the full original vision and the persistent goal remain active.

## Follow-up recording reserve checkpoint

The local-history/transport-window budget distinction is now corrected and its
complete RecordingDegraded Stop chain is accepted by the qualified parent profile.
Current tests are 1,523 / 37 groups per platform, with unchanged protocol shape.
The macOS terminal refusal and native cleanup findings are not causally closed;
see `audit-0.7-local-recording-reserve.md` for final evidence and retained limits.
