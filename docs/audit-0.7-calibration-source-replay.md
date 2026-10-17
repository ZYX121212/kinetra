# Independent calibration-linked replay checkpoint — 2026-10-03

The existing runtime replay boundary now offers production validation of physical
motion, independent World frames and independent owner calibration acceptance.
The original full vision remains active. This does not yet provide a single
combined archive or outer runtime/generation join.

## Source validation and decision-time joins

CalibrationSourceHistory validates a borrowed source slice against independently
configured owner identity and producer count before returning any usable history.
It rejects empty, lossy, oversized or count-mismatched input; zero/repeated event
identity; mixed source episode/execution; noncontiguous sequence; other payloads;
recording clock/time regression; and invalid owner/revision/acceptance progression.
The immutable core history stores at most 64 transitions without eviction. No
transport, inference, device or actuator is accessed.

replay_world_with_visual_sources requires independent visual interpretation config
and first validates the existing World-source and physical motion contracts. It
then checks each bound visual publication and each visual motion decision against
the calibration history at its original instant. Original calibration identity,
producer, version, matrix, validity and configuration remain exact. Explicit
withdrawal explains a denied decision; absent acceptance history cannot prove even
a claimed absence. A selected source transition must already have been recorded
at that instant, not merely claim an earlier acceptance time. Future records do
not rewrite earlier decisions. Typed errors retain underlying domain/time/World
errors through the standard error source chain.

The actual owner now applies the same recording-time availability rule when
selecting calibration. This closes a discrepancy where acceptance could claim an
old instant but be journaled after the publication it purported to explain. Such
a late source record remains retained, but cannot bind that earlier native model
publication or admit movement through it. Owner phase and motion journal remain
unchanged on rejection.

The older replay_world_with_source API remains a World-history replay contract;
its documentation explicitly directs independent calibration consumers to the new
API. Legacy snapshot replay is not upgraded into proof of owner acceptance. The
new API is opt-in, and current native saved-motion consumers now use it. Production
archive entry points still need the combined source envelope and generation join.

No dependencies, schema/minor version, crate or module tree changed. The existing
large replay module was assessed: these additions join source evidence within its
existing causal validation responsibility. Calibration domain rules stay in core,
and persistence/wire conversion stay in protocol. Source validation is bounded to
64 records; decisions remain within the existing bounded World replay horizon.
Producer count consistency and checksums are not source authentication.

## Behavioral evidence

All existing actual native Agent scenarios now save/reopen owner calibration
source files and invoke the production joint replay API. They cover success,
withdrawal, expiry, changed final configuration, World changes, recording pressure
and future transitions without discarding the physical Stop/outcome requirements.
Three new native tests add structural and semantic rejection evidence: wrong owner,
empty/count-mismatched source, duplicate identity, bad sequence/payload, valid but
substituted calibration, explicit withdrawal contradicting a bound publication,
unknown acceptance at publication, and source recording after publication.

The truncation test removes an actual recorded withdrawal. Keeping the producer
count rejects source construction; substituting the count produces an otherwise
valid source but joint replay rejects its contradiction with the actual denial and
Stop. The late-recording owner test proves an original-time acceptance journaled
after native publication cannot bind that publication; the source record remains
intact and no motion event is produced. No predicate is relaxed for these tests.

## Remaining full goal

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied, full
tests, pinned DTO generation and architecture metadata pass. Linux locked/offline
full check, tests and build pass. Each platform passes 1,546 tests in 37 groups,
zero ignored, with native ONNX enabled. Linux separately passes 19 native visual
Agent tests and 11 native vision tests. Independent native bootstrap/archive has
47 events, Verified outcome, stationary simulation feedback, Clean exit and a
reaped child. Generation verifies all DTOs byte-for-byte with libprotoc 35.1;
architecture metadata validates 12 portable/excluded-native crates.

All 510 source/schema/model/training inputs independently match the final Linux
manifest. Exactly five files changed from the preceding owner recording checkpoint:
runtime owner, replay/exports and native Agent fixtures. Logs are retained under
/tmp/kinetra-calibration-replay-qualified-*. The exact owned qualification container
was stopped, removed and independently confirmed absent.

Next work must combine physical, World and calibration source archives with exact
outer runtime/generation identity and independent trusted owner configuration,
then route appropriate production archive consumers through the joint validator.
The existing separate source archives can be persisted and reopened but do not
yet impose that combined contract. Raw sensor retention/rerun, actual camera and
field calibration, hardware safety, production communications, SDK/deployment and
all remaining original vision requirements remain active.

No process stress repetitions were added. Prior intermittent terminal Profile,
native cleanup and handshake-timeout causes remain open. Current evidence is
software and simulation, not certified hardware safety or hard real-time proof.
The overall engineering estimate remains approximately 62%, not a test-derived
percentage; the full persistent goal remains active.
