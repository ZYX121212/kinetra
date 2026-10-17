# Owner calibration recording checkpoint — 2026-10-03

The approved existing core vision and runtime owner boundaries now connect live
calibration acceptance to its independent bounded source journal. The complete
original vision remains the active objective; production replay's independent
calibration join is still unfinished.

## Record before apply in the actual owner

VisualCalibrationSource configures an independently trusted owner, nonzero source
episode/execution identities and 1–64 preallocated event slots. Its core acceptance
history retains at most 64 transitions. Source storage is separate from motion
storage and cannot evict old evidence. Its public views expose only immutable
metadata/history and borrowed events, never a device, bulk image or authority.
Source binding allocates during setup before visual publication or admission.

The former void Option setter now requires a typed owner acceptance or explicit
invalidation and original recording time, returning a named error. Core
validate_next performs the same bounded validation as push without mutation.
The sole runtime owner validates history, recording time and event construction,
atomically appends a non-overwriting event batch, then appends the same acceptance
to history. The final push's documented invariant follows from prior validation
and exclusive ownership; no intervening operation mutates history. Rejected owner,
revision, clock/time, capacity or event construction consumes no sequence and
applies no calibration change. No allocation, I/O or external wait occurs in updates.

Visual model binding no longer silently accepts the calibration inside its model
publication. It requires matching independently recorded acceptance at the original
publication time. Admission, command and final checks select the source timeline
at their exact decision time, including a distinct dispatch-time handoff check.
Future accepted transitions cannot change earlier checks. An update at or before
an already bound publication or recorded visual decision is rejected, preventing
late claims from retrospectively replacing their source history. Incomparable
query clocks fail closed as unavailable calibration.

Source recording/history exhaustion latches failure. Before admission it rejects
activation; during motion or final assessment it uses the existing recording-
degraded controlled Stop and measured terminal failure. It does not fabricate an
unrecorded withdrawal or consume independent motion Stop storage. An active fallback
can settle without restored calibration. Invalid caller metadata remains a typed
rejection and does not itself overwrite history or poison the capacity latch.

The source journal records immutable owner/revision/configuration or invalidation,
original time and causal identifiers. It is in-memory bounded recording; durable
source file writes remain offline through the separate protocol archive. Trusted
owner configuration is not cryptographic authentication or physical calibration
accuracy proof. No protocol schema/version, dependency, crate or module tree changed.
The existing large owner module was assessed: these additions coordinate accepted
metadata and fail-safe motion within its existing responsibility; persistence and
wire conversion stay in protocol, and calibration rules remain in core.

## Behavioral evidence

One new runtime unit test covers non-mutating preflight, wrong owner, recording
clock regression, recording before acceptance, corrected retry, capacity exhaustion,
unchanged history/sequence/loss counters and source identity/capacity limits.
Four new native Agent tests cover source exhaustion before movement, after actual
simulated movement, at final assessment, and future withdrawal after completion.
The latter rejects same-time and past-time late claims before preserving prior
decisions. Existing native fixtures now record their original acceptance and all
explicit withdrawals/configuration changes through the actual owner API, and
reject an attempted retroactive change at the bound publication time.

Every native sealed-motion replay helper separately saves, syncs, closes and
reopens the actual owner calibration source file against independent owner config.
It compares each actual VisualMotionChecked current claim with the decoded source
timeline at that check's original time. This is test evidence; the production
replay API still does not enforce this independent calibration join. It already
enforces the existing independent World source and physical outcome contracts.
The final-change fixture originally assigned acceptance the same instant as the
preceding command check, despite updating afterward; independent comparison caught
the ambiguity. Its acceptance now occurs strictly after that check and before
final assessment. No production predicate was relaxed to pass it.

## Remaining scope

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied, full
tests, pinned DTO generation and architecture metadata pass. Linux locked/offline
full check, tests and build pass. Each platform passes 1,543 tests in 37 groups,
zero ignored; native ONNX is enabled. Linux separately passes all 16 native visual
Agent tests and 11 native vision tests. Independent native bootstrap/archive
produces 47 events, Verified outcome, stationary simulation feedback, Clean exit
and a reaped child. Generation verifies all DTOs byte-for-byte with libprotoc 35.1;
metadata validates 12 crates across portable and excluded native workspaces.

All 510 source/schema/model/training inputs independently match the final Linux
manifest. Exactly five files changed from the preceding archive checkpoint: core
vision, runtime owner/orchestration/exports, and the native Agent test fixture.
Logs are retained under /tmp/kinetra-calibration-owner-qualified-*. The exact owned
qualification container was stopped, removed and independently confirmed absent.

Next work must enforce calibration-source joins in production motion replay and
provide the combined physical/World/calibration archive contract, including exact
runtime generation and independent owner identity. Checks must reject missing,
substituted or inconsistent calibration history before trusting an outcome. The
runtime source currently carries episode/execution identities; outer archive
runtime/generation comes from the trusted composition owner and is not yet joined
to physical execution by production replay.

Raw image retention/rerun, actual camera and field calibration, physical hardware
safety, production communications, SDK/deployment and all remaining original
requirements are still active. Prior intermittent terminal Profile refusal,
native cleanup and handshake timeout causes remain open. This turn does not add
process stress repetitions or claim those failures are resolved. Qualification is
software and simulation, not certified hardware safety or hard real-time proof.
The overall engineering estimate remains approximately 62%, not test-count progress.
