# Three-stream visual archive checkpoint — 2026-10-03

The existing protocol archive boundary now joins physical motion, independently
recorded World frames and owner calibration history in one persisted envelope.
The full original vision remains active; this completes the software three-stream
archive contract, not camera/hardware qualification or every production consumer.

## Format and identity contract

VisualEpisodeArchive contains the existing WorldEpisodeArchive and an independent
CalibrationSourceArchive. The new version-1 VisualLinkedArchive DTO is corruption-
sealed separately from its members. Existing physical, World, calibration and
legacy formats are unchanged; private control remains 1.39. Only the episode
schema and generated episode DTO changed, with the reviewed schema digest updated.
No dependencies, crates or module tree changed.

Construction requires exact runtime and generation agreement across all three
members and distinct physical/World/calibration Episodes. It requires a physical
visual-publication witness rather than treating any World proposal as visual
evidence. Source execution identities, event counts, original clocks/time and full
acceptance history remain independent. Decode takes trusted calibration owner
configuration separately from the serialized claims. Matching generation labels
and checksums establish structural consistency, not source authentication.

The complete bundle has a fixed byte bound. Decode checks configured physical,
World and calibration capacities, outer bound/canonical seal, nested member sizes,
body version/canonical encoding, then all member contracts before returning any
archive. Oversized nested lengths are rejected before nested DTO allocation.
read_from rejects invalid capacity before I/O and reads at most the byte bound plus
one overflow probe. write_to encodes, writes and flushes outside control. It does
not promise atomic publication or power-loss durability; callers own file and
directory synchronization/publication. No raw sensor bytes or device handles are
added to general state or control paths.

Structural decode does not assert physical success. Native consumers now save,
sync, close and independently reopen a single three-stream file, then invoke
replay_world_with_visual_sources with trusted interpretation and motion profiles.
This preserves both the independent World/calibration checks and the measured
physical Stop/outcome contract. The old two-stream archive cannot be decoded as
the new format or silently supply missing calibration acceptance.

The large existing archive module was assessed: additions retain its bounded
offline-envelope responsibility, while runtime owns causal replay and core owns
calibration rules. No new architectural boundary or implementation outside the
approved existing modules was introduced.

## Behavioral evidence

All existing actual native Agent scenarios now use the single file through public
archive APIs before joint replay, including success, withdrawal, exclusive expiry,
World changes, recording pressure and future acceptance. One new native test
rejects cross-runtime and cross-generation calibration members, collision with
either existing Episode, missing visual publication, wrong independently configured
decode owner, legacy two-stream input and an explicit write failure. Correct decode
preserves runtime/generation equality and source events exactly.

One new protocol test rejects oversized nested lengths for both member kinds,
unknown version, resealed noncanonical duplicate version, wrong wire kind, corrupt
checksum and invalid capacity before a failing read. It preserves typed read I/O
failure for a valid configuration. Synthetic envelope tests do not establish a
physical outcome; native tests independently exercise actual simulation feedback
and the production joint replay API.

## Remaining original scope

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied, full
tests, pinned DTO generation and architecture metadata pass. Linux locked/offline
full check, tests and build pass. Each platform passes 1,548 tests across 37 groups,
zero ignored, with native ONNX enabled. Linux separately passes 20 native visual
Agent tests and 11 native vision tests. Independent native bootstrap/archive has
47 events, Verified outcome, stationary simulation feedback, Clean exit and a
reaped child. Generation verifies all DTOs byte-for-byte with libprotoc 35.1;
metadata validates 12 portable/excluded-native crates.

All 510 source/schema/model/training inputs independently match the final Linux
manifest. Exactly six files changed from the preceding joint replay checkpoint:
episode schema/archive/generated DTO/exports, protocol tests and native Agent
fixtures. Logs are retained under /tmp/kinetra-visual-archive-qualified-*. The exact
owned qualification container was stopped, removed and independently confirmed
absent.

The archive and joint replay APIs are available and exercised by native saved-
motion consumers. CLI/SDK and other production entry points still need explicit
trusted-profile/owner routing for these artifacts. Raw image retention and model
rerun, actual camera and field calibration, hardware safety, production transport,
deployment/SDK and all other original vision requirements remain active. Prior
intermittent terminal Profile refusal, native cleanup and handshake-timeout causes
remain open. No process stress repetitions were added for this offline envelope
change. Evidence remains software/simulation, not certified hardware safety or hard
real-time proof. Overall engineering estimate remains approximately 62%; full goal
active.
