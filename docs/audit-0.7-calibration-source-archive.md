# Independent calibration source archive checkpoint — 2026-10-03

The approved existing protocol archive boundary now persists and reconstructs the
bounded calibration acceptance history independently of a task's terminal record.
The full original vision remains active. This checkpoint completes offline source
storage, not actual owner emission or its independent join to physical replay.

## Contract and ownership

CalibrationSourceArchive has its own version-1 DTO and source runtime/generation,
episode and execution identities. Construction requires an independently supplied
trusted owner and the producer's declared event count. Only calibration acceptance
events are admitted. Every event must have nonzero causal identities, match the
source episode/execution, have contiguous sequence and unique event identity, and
preserve recording clock and time order. The validated core history checks owner,
revision, acceptance time, producer identity and calibration version progression.
Withdrawal and later recovery preserve the answer at an earlier query time.

The archive permits at most 64 transitions, rejects exhaustion without eviction,
and retains original calibration validity. It carries no image payload, actuator
handle, permit or authority. Public APIs are documented with typed errors.
Core/runtime dependencies, crate graph and directory structure are unchanged.
The existing archive module is large; these additions stay in its established
bounded envelope and offline I/O responsibility rather than creating a new
unapproved module or mixing device/control ownership into protocol code.

Decode checks total byte and record bounds before nested event decoding. Both the
outer envelope and nested messages must be canonical. SHA-256 detects corruption;
it is not source authentication. Count consistency detects loss relative to the
declared producer count, not malicious resealing with a substituted count. Header
identity must match the actual events. The caller's trusted owner remains separate
from identity claims inside the archive.

write_to writes and flushes offline; it does not promise atomic publication or
power-loss durability. read_from consumes at most the archive byte bound plus one
overflow probe and rejects invalid capacity before reading. Both preserve typed
I/O failure. These operations must run outside control paths. Current source
generation is recorded but is not yet joined to a physical execution generation.

## Behavioral evidence and final qualification

Four new tests cover accepted/withdrawn/recovered history, exact metadata, past-time
queries, independently trusted owner rejection, missing/count-mismatched records,
wrong payload, capacity exhaustion, and resealed sequence/version/header tampering.
The positive test creates an exclusive private test directory and file, writes,
syncs the file, closes it and independently reopens it before reconstructing the
history. It removes only its own file/directory. I/O tests cover an infinite reader,
invalid capacity before I/O and explicit read/write failures. These synthetic
records do not prove live owner emission or crash-safe filesystem publication.

macOS fmt, workspace/all-targets check, Clippy with warnings denied, full tests,
pinned DTO generation and architecture metadata pass. Linux locked/offline full
check, tests and build pass. Each platform passes 1,538 tests across 37 groups,
zero ignored. Pinned libprotoc 35.1 verifies all DTOs byte-for-byte; 12 crates pass
the architecture metadata check. Only the episode DTO changed in this checkpoint;
private control remains 1.39.

Linux separately passes 12 native visual Agent tests and 11 native vision tests.
The independent native bootstrap/archive produces 47 events, Verified outcome,
stationary simulation feedback, Clean exit and a reaped child. These native checks
exercise the existing snapshot contract, not use of the new calibration archive.
All 510 source/schema/model/training inputs independently match the qualification
manifest. Exactly five protocol files changed from the preceding checkpoint.
Logs are retained under /tmp/kinetra-calibration-source-qualified-*; the exact
owned Linux container was stopped, removed and independently confirmed absent.
No additional process stress repetitions were run for this offline archive change.
Prior intermittent Profile refusal, native cleanup and handshake-timeout findings
remain causally open.

## Remaining work

The runtime setter still needs atomic record-before-apply owner acceptance and
explicit invalidation. Recording failure must prevent an unrecorded state change
while preserving Stop availability. WorldSourceArchive remains world-only; motion
replay still needs an independent decision-time join against this calibration
history, including owner/generation and original validity checks. Raw image
retention/rerun, camera and field calibration, hardware safety, production
communications and SDK/deployment remain in the original scope. The overall
engineering estimate remains approximately 62%, not a percentage derived from
tests. Qualification is software/simulation; the full persistent goal is active.
