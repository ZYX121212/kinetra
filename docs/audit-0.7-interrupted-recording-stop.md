# Interrupted recording Stop profile checkpoint — 2026-10-03

The previous goal turn made concrete progress on preserving delayed observations
through sealed and incremental archives. This turn continues the original full
27-section Physical AI objective; no completion or narrower success is claimed.

## Verified missing profile

A deterministic test starts the actual motion owner, dispatches and acknowledges
one normal command, then injects RecordingDegraded before the normal observation
returns. The owner performs a permitted controlled Stop, records a stationary
observation, verifies it and produces the exact failed RecordingDegraded receipt.
The actual events and terminal traverse the existing wire codecs. Independent
CausalReplay accepts the physical cause/Stop history. Before the repair the exact
parent predicate rejects it with typed Profile; the retained failing test output
is /tmp/kinetra-recording-partial-before.log.

The parent recording-failure profile formerly required every normal cycle to
contain all six evidence events. It now also accepts an interrupted final normal
cycle with exactly the five policy, command safety, permit use, dispatch and ACK
events. Its original observation may be absent, while its exact state source,
nondecreasing version, pre-deadline policy time, identity/resource/permit joins,
exclusive permit validity and consumed use must still match. Only prefix lengths
of complete six-event cycles plus zero or five events are permitted.

A shared private interrupted-prefix helper is reused from the already qualified
watchdog profile. The deadline failure profile retains its original full-cycle
requirement. RecordingDegraded's named cause, exact terminal, fresh fallback action,
ControlledStop scope, command safety, permit accounting, device/dispatch/ACK,
stationary observation, FallbackVerified and all execution-clock time joins remain
mandatory. Renewal histories still reject watchdog expiry on this path. No unknown
or incomplete failure profile is accepted.

The documented public validate_recording_failure_motion_evidence API exposes the
same complete predicate used by the parent receipt accumulator, taking trusted
request identities/target and at most 64 retained events. It returns a boxed,
explicitly untrusted rejection diagnostic on failure. This is offline/parent-side
validation outside control, with no I/O, clock access, actuator/device handle or
new authority. Failure-cause extraction borrows the large event payload. No new
crate, module boundary, dependency, global state, unsafe Rust, device command or
wire/schema version is introduced. The existing large validation file remains
within its complete-profile responsibility; no unrelated restructuring is done.

## Behavioral evidence and scope

The new actual-owner test has separate monotonic source and simulation execution
clocks. It passes after the fix. Removing any event and resequencing the remainder
still fails, including normal ACK, either command's permit use, fallback device
observation, verification and terminal. Independently forging the remaining-use
count of either the unfinished normal command or the Stop fails. Normal and Stop
uses are never merged or refunded. The existing full-cycle recording, deadline,
watchdog and cancellation tests remain in the full suite.

This establishes an independently reproducible parent-profile defect and its
repair. It does not prove that the earlier macOS clamped trace had precisely this
prefix: that failed run retained only four tail payloads in its printed diagnosis.
The original Profile refusal is therefore not causally closed solely by this
regression or later passing repetitions. The process failure assertion added in
the prior checkpoint retains the full bounded 64-event prefix for another failure.

## Current-source qualification

macOS fmt, full workspace/all-targets check, Clippy with warnings denied, tests,
pinned generation and metadata passed. Linux locked/offline full check and tests
passed. Each platform passed 1,528 distinct tests / 37 groups, zero ignored, with
native ONNX enabled. Generation verifies all committed DTOs byte-for-byte and
architecture metadata validates 12 crates. Linux additionally passed 20 repetitions
of its 39-test process suite, 12 native visual Agent tests and 11 native vision
tests. Independent native bootstrap/archive reported 47 events, Verified,
stationary simulation feedback, Clean exit and a reaped child.

A 510-input source/schema/model/training manifest matches the immutable current
source independently. The exact owned Linux qualification container was stopped,
removed and independently confirmed absent. Full gate logs remain under
/tmp/kinetra-recording-partial-qualified-*; source changed only in process.rs,
process/validation.rs and worker motion_tests.rs compared to the prior checkpoint.

The first macOS stress group passed round 0 and failed round 1 with HandshakeTimeout
at Supervisor::spawn in control_owner_early_error_fails_the_generation_instead_of_remaining_ready;
38 of 39 tests passed in that round, including clamped and unreached termination.
Original failure log: /tmp/kinetra-recording-partial-mac-stress-1.log. The loop stopped
at the failure. No timeout threshold or test behavior was relaxed. A separate
bounded recheck starts after the full macOS suite exits, with logs under
/tmp/kinetra-recording-partial-mac-stress-recheck-*. This is a changed concurrency
condition, not proof that scheduling caused the timeout or that it is repaired.
The recheck passed all 20 repetitions of the 39-test suite. The original timeout
remains an unresolved reliability finding despite that passing recheck.

## Original remaining objective

Engineering estimate stays approximately 62%, not a percentage derived from tests.
Independent calibration acceptance history, raw image retention and rerun,
actual camera/field calibration, physical device/safety acceptance, production
communications, SDK/deployment and the rest of the original vision remain open.
Earlier intermittent terminal refusal and native cleanup causes are not erased.
Current qualification is software/simulation evidence and makes no certified
physical-safety or hard real-time claim. Goal active.
