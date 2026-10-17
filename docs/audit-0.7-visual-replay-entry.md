# Actual offline visual replay entry point — 2026-10-03

The preceding goal turn added complete independent visual trust-file persistence
and qualification. This is concrete progress toward the original 27-section
vision. This checkpoint connects that SDK to the existing Agent offline artifact
tool, while the separate main CLI dependency proposal remains pending.

## Runnable existing boundary

Run the existing example with:

    cargo run -p kinetra-agent --example episode_archive -- --visual <episode.pb> --trust <reviewed-trust.pb>

The argument shape is checked before file I/O. A separately reviewed configuration
is opened and validated before the episode path is opened. This allows malformed
config to fail with its actual cause even when the episode path is absent. The
existing immutable SDK reader/profile handles bounded three-stream decode and
production joint replay. Domain rules are not copied into the application.
The compiled limits remain 4,096 physical/World events, 64 calibration transitions,
64 World entities and the existing optional journal receipt horizon. Each byte
and domain bound remains enforced by protocol/runtime.

Only a Completed or Terminal causal phase can print an outcome. Task termination
and physical verification remain separate; a measured safe Stop on failure does
not print task completion. Diagnostic output states
scope=world-calibration-physical model_deployment=not_evaluated. This precisely
preserves the SDK's current qualification boundary; it does not claim raw
sensor/model rerun or optional deployment attribution. A checksum or structural
decode alone is never presented as physical success. Contextual application
errors retain nested typed causes and identify configuration open/validation,
episode open/reading or joint replay. Failure prints no success output.

The tool has no device, transport, model load or actuator action. Existing physical,
stream, joint and recovery modes remain intact. Changes stay in the already
approved example and native integration test file. No CLI dependency, crate,
module, directory, format, schema or library API is added. The example remains
within offline artifact input/diagnostic adaptation; helpers shorten its entry
function and keep domain logic in the SDK. New ordinary test fixtures/helpers
remain in the existing test file.

## Actual process evidence

Qualifiers explicitly build the current example and pass its exact path through
KINETRA_VISUAL_REPLAY_EXAMPLE. All native save/sync/close/reopen scenarios then
launch the actual process on their saved episode and independent config. The
harness verifies its exit status and exact replay phase, verification conclusion,
termination and scope against production SDK replay. Completed and Terminal
cases both execute; the binary cannot be replaced by a simulated function result.
The new actual-entry test covers missing/bad/trailing arguments, malformed config
before missing episode processing, independently valid wrong generation/owner/
calibration profile, corrupted archive, and a structurally valid source archive
whose actual later complete frame was removed and whose producer count was
substituted. That resealed archive still cannot explain the recorded source-change
Stop, and joint replay rejects it without printing an outcome.

The first source-truncation draft removed the final commit and was correctly
rejected as Incomplete during fixture construction in the initial Linux full run.
Its retained log is /tmp/kinetra-visual-entry-qualified-linux-test.log. The valid
negative fixture instead uses actual native SceneUpdated evidence and removes the
entire later frame, leaving a complete earlier source prefix. No constructor or
validation predicate was relaxed. Initial Clippy failures were test borrowing/
function-size findings; helpers were extracted without changing approved modules.
Focused current-source qualification passed all 25 native visual Agent tests and
26 actual successful command invocations, including both Completed and Terminal,
plus the actual rejection matrix. Evidence is in
/tmp/kinetra-visual-example-current-native.log.

## Preserving final drain evidence after OS exit

The first final Linux suite passed the visual process matrix but failed
development_diagnostics_are_drained_and_truncated_at_exact_limits: a successful
reaped child reported inbound sequence 2 rather than its expected drain sequence 3.
The log is /tmp/kinetra-visual-entry-final-linux-test.log. Inspection found that
await_shutdown_worker returned immediately on try_wait success after an empty
reader poll, even if the final validated frame had not yet crossed the reader's
bounded channel. Process exit does not establish receipt of protocol evidence.

A deterministic test primes the actual ParentReader decoder through two frames,
uses an already successfully reaped inert child, and releases an exact correlated
Requested drain only after the monitor's first empty poll. A one-slot test-only
signal controls this delivery; it has no global state and is absent in production.
The old shutdown loop fails with inbound 2 versus 3 in
/tmp/kinetra-shutdown-drain-before-valid.log. An initial fixture using a nonexistent
macOS /bin/true path is not defect evidence; the valid fixture uses an inert shell
that exits successfully. The fixture's own child, socket, reader thread and test
root are cleaned before the behavioral assertion.

The shutdown loop now keeps receiving the final frame within the existing
shutdown deadline when OS exit was observed before a valid drain. It retains the
same exact correlation/reason and heartbeat ordering checks, bounded eight-slot
reader and original timeout. Successful exit without valid drain at the deadline
is ProtocolFailure with the actual successful exit status preserved, never
fabricated drain evidence. Already received valid drain and ordinary child
classification remain unchanged. One additional negative test proves this
missing-drain behavior. Both focused tests and full Clippy pass; logs are
/tmp/kinetra-shutdown-drain-after.log,
/tmp/kinetra-shutdown-drain-missing-after.log and
/tmp/kinetra-shutdown-drain-clippy.log. The parent monitor is outside control;
actuation, scheduling, deadline values and physical causal validation do not change.
This proves and repairs the demonstrated shutdown-evidence race. It does not
causally close unrelated historical cleanup, handshake or physical Profile cases.

## Final qualification and remaining goal

Final macOS example build, fmt, workspace/all-targets check, Clippy with warnings
denied, tests, pinned DTO generation and architecture metadata pass. Linux
locked/offline example build, full check/tests, worker/supervisor build, native
visual Agent/vision checks and independent native bootstrap pass. Each platform
passes 1,561 distinct tests / 37 groups, zero ignored, with native ONNX enabled.
Linux separately passes all 25 visual Agent tests, 26 actual successful replay
entry invocations plus the rejection matrix, and 11 vision tests. Independent
bootstrap remains 47 events, Verified, stationary, Clean and reaped.

Both platforms additionally pass ten repetitions of the 39-test process suite
(390 repeated executions per platform), separately counted from distinct tests.
Logs use /tmp/kinetra-visual-entry-drain-qualified-*. Generation verifies all DTOs
byte-for-byte and metadata validates 12 crates. All 510 source/schema/model/training
inputs independently match the final Linux manifest. Four existing source files
changed relative to the prior trust-file checkpoint: offline example, native
visual test, parent supervisor and its existing monitor test module. No schema,
format, dependency or module boundary changed. The exact owned container
48639de22efc92c6338d34584d9cf3769c6d9fd163c8e192e39639427405a5b3 was
stopped, removed and independently confirmed absent.

A separate targeted actual native test exported a durable reviewed demo pair to
output/visual-replay-demo-2026-10-03.pb and
output/visual-replay-demo-trust-2026-10-03.pb. A temporary capture wrapper calls the
actual reviewed replay binary, copies the independently saved files only after
success and writes/syncs new files without replacement. This export is separate
from full qualification, whose test executable path directly names the example.
The source stays frozen. Its JSON receipt preserves original SHA-256 values and
actual command output. The saved pair was then replayed again directly with both
native-runtime environment variables removed: 34 physical / 3 World / 1 calibration
events, Completed, Verified, no task termination. Both saved file hashes were
independently rechecked. This is a native-trained-RGB/simulation demo, not a
physical camera, raw image retention or optional deployment attribution claim.
The export/recheck logs are /tmp/kinetra-visual-demo-export.log and
/tmp/kinetra-visual-demo-offline-replay.log.
Main kinetra replay-visual remains proposed in proposal-0.7-cli-visual-archive.md,
with no Agent dependency change applied. The existing example is a concrete SDK
consumer, not completion of the main CLI proposal. Host-clock supervisor replay
is a separate dependency proposal. Raw retention/rerun, real camera/field
calibration, physical hardware/safety acceptance, production communications and
deployment, and all remaining original scope remain open. No historical
independent reliability findings are erased; evidence is software/native inference
and simulation. The approximately 62% engineering estimate and full goal remain
active.


Replay the retained demo from this repository:

    cargo run -p kinetra-agent --example episode_archive -- --visual output/visual-replay-demo-2026-10-03.pb --trust output/visual-replay-demo-trust-2026-10-03.pb
