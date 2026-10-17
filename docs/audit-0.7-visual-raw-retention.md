# Fixed visual raw retention and actual native rerun — 2026-10-03

This checkpoint implements the missing fixed image/tensor retention adapter in
V0.7's approved vision payload boundary. It adds no crate, directory, module,
format, transport, dependency or device access. The original full vision goal
remains active, and the main CLI dependency proposal remains separate.

## Fixed offline boundary

`OnnxVisionRecording` captures the original bound request together with exactly
12,288 RGB8 bytes and 49,152 little-endian normalized NCHW tensor bytes. Capture
checks original request time/deadline and payload validity before allocation or
bulk access. The existing payload verifier checks exact reported lengths, image
and tensor SHA-256, channel order and normalization. Its original early rejection
of a corrupt image before tensor access is unchanged.

The caller chooses two raw streams. `write_to` writes and flushes both; it has no
atomic-write or durability claim and may leave partial files after failure. The
caller owns creation, sync, closing and cleanup. `read_from` checks original time
and metadata first, then reads fixed lengths with one extra oversize probe each.
It never derives paths from untrusted handles or reads an unbounded stream. The
complete hash and preprocessing check must pass before a retained reader exists.
Named errors preserve exact stream kind and nested I/O/time/payload causes.

Each retained reader owns 61,440 bytes; reload verification temporarily uses
another fixed 61,440 bytes of scratch. Allocation, file I/O and model rerun belong
outside control and async executor threads. It implements the existing image
reader contract and exposes no model/device/actuator handle. Reads require exact
original references, including namespace, runtime/pool generation, descriptor,
slot/version/time/source, digest and frame. Wrong destination size or substituted
reference fails before modifying destination storage. Debug output contains causal
IDs, historical capture time and lengths, never raw bytes.

The two files contain raw schema bytes only. Complete original typed request,
preparation, calibration and capture time remain separate caller-supplied
metadata. The adapter verifies bytes against that metadata; it cannot authenticate
metadata, prove it belongs to a particular episode, or renew present freshness.
The retained request is immutable and has the original inference/execution IDs,
state lineage, original deadlines and reference TTL. Historical rerun uses the
original time; reloading wall-clock time does not make observations current.

This deliberately does not yet provide a producer-managed sidecar manifest,
standalone persisted request codec, per-episode payload index, or user-facing
archive-to-model rerun command. The existing Agent replay tool still validates
World/calibration/physical evidence without loading a model. Optional deployment
attribution, real sensor timing and physical camera accuracy remain separate.

## Behavioral evidence

Four additional unit tests cover exact bytes and complete request preservation,
namespace/runtime/pool substitution, unchanged destination on rejected reads,
exclusive payload expiry, exclusive request deadline, rewind/foreign clocks with
zero live/offline reads, changed image or tensor, both short and oversized streams,
an endless input that is rejected before tensor access, valid hashes over wrong
preprocessing, and image/tensor write or flush failure with original error causes.
Existing image-first digest tests continue to assert a single reader access.

The new native integration test uses the reviewed frozen RGB classifier and actual
native CPU backend. It performs the original inference, captures checked bytes,
creates two fresh owned files, writes/flushes/syncs/closes them, unloads and drops
the original backend and in-memory recording, then reopens both files. A new
backend independently loads the frozen model and runs full known-image validation
before inference from the retained reader. All 4,096 f32 outputs equal the
original native outputs. The complete request and original capture time are equal.
A stale rerun is rejected; changing a reopened image byte rejects reload before
any rerun. The test removes only its two owned files.

The focused macOS run passes with the marker:

    native_visual_raw_files=true saved_closed_reopened=true rerun_pixels=4096 original_metadata=true corruption_rejected=true stale_rejected=true

Its evidence is `/tmp/kinetra-raw-retention-native.log`. This is actual file/native
rerun evidence with supplied original typed metadata, not full episode payload
association or physical-device re-execution.

## Review and initial verification

The visual retention implementation changes three existing source files:
ONNX payload adapter, ONNX root re-exports and the existing native vision test file.
The qualification-driven cancellation review additionally changes existing move
cancellation documentation and the cross-process cancellation test (five total).
The payload file has roughly 550 production lines and the rest behavioral tests;
its responsibility remains fixed visual input validation/read adaptation. The
native test file is already a single integration-test boundary. File-size review
does not introduce an unapproved module split or an outward dependency.

The initial full Clippy run found a large by-value test helper argument. It was
changed to a borrowed payload without suppressing warnings. Its retained log is
`/tmp/kinetra-raw-retention-qualified-final-clippy.log`. The initial Linux suite
and native Agent matrix passed, but its later native-vision run was deliberately
interrupted while aligning the source with that Clippy repair. That interruption
is not a product failure or a completed final qualification. Its exact owned
container was stopped, removed and independently confirmed absent. Final checks
use a fresh frozen source and separate final log prefix.


## Qualification-driven cancellation race review

After the Clippy helper repair, the macOS full checks passed. The independent
Linux full run then failed the pre-existing public move cancellation test with
`cancelled invocation unexpectedly verified`. Its actual retained log is
`/tmp/kinetra-raw-retention-final-linux-test.log`. The exact owned container was
stopped, removed and independently confirmed absent; this failed run is not
reported as a final pass.

The public handle uses a one-slot queue. `cancel()` acceptance establishes that
this caller enqueued a request, not that the worker applied it before completion.
The monitor first receives the worker's invocation ID, then binds and sends any
queued cancellation. The deterministic worker may finish before the parent gets
scheduled; a fully validated successful receipt can legally win this race. The
existing gripper cancellation test already distinguishes these exact outcomes.
No evidence in this failure demonstrates an ignored cancellation applied before
completion or a physical Stop failure.

The move test now checks both legal outcomes with separate strict requirements.
Verified completion must retain exact runtime/generation/execution identity, the
original target, a stationary verified observation, no cancellation/fallback
claim, and save/read causal archive replay. Termination must retain the exact
caller-requested cancellation, cancellation fallback, full terminal evidence,
causal replay and save/read archive replay. Another device's result, timeout,
failed outcome or fabricated cancellation still fails. Duplicate cancellation
is still rejected. Shutdown/cleanup now occurs before outcome assertions.
The move handle documentation explicitly explains the same queue-acceptance
boundary already documented by the gripper handle. No production behavior,
monitor predicate, deadline, physical verification or safety rule changed.

The existing `executable_host_owner_records_controlled_cancellation_with_model_still_running`
behavioral test still forces a cancellation interruption into the actual active
owner, requires dispatched movement, then measured stationary terminal outcome
and strict causal replay. It proves applied cancellation independently of the
scheduler-dependent public request race. Existing parent negative validators
remain active. Final qualification adds ten repetitions of the changed public
race per platform, separately counted from distinct tests. It does not claim a
deterministic ordering of unrelated OS scheduling or closure of historical
handshake/Profile/cleanup findings.


A subsequent review reported the expanded cancellation test at 101/100 lines.
Its outcome assertions were extracted into an ordinary helper in the same
existing test file, without suppressing the lint or creating a module. Full
focused workspace Clippy passed (`/tmp/kinetra-raw-retention-helper-clippy.log`),
and the focused actual process test passed with a recorded Cancelled outcome
(`/tmp/kinetra-raw-retention-race-focused.log`). The intermediate Linux run passed
its full suite, then was intentionally stopped during build to align its frozen
source with this helper extraction; its exact owned container was removed and
confirmed absent. Only the separate `kinetra-raw-retention-evidence-qualified`
logs and final matching source manifest establish the final checkpoint.


## Final frozen-source qualification

All final macOS gates pass: current Agent example build, format check, workspace
all-target check, Clippy with warnings denied, workspace all-target tests,
protocol generation check and architecture metadata check. Final macOS/Linux
full suites each pass **1,566 distinct tests / 37 groups / zero ignored**. Linux
uses a pinned image, read-only source/registry/native-library mounts, offline
locked Cargo, no network, private IPC and no device/privilege/port grant.

Linux also passes **25 actual native visual Agent tests**, including saved-file
Completed/Terminal command runs and the rejection matrix, and **12 actual native
vision tests**, including the raw-file close/reopen/rerun marker. The independent
native worker bootstrap again preserves Verified/stationary/Clean/reaped evidence.
Ten targeted public move cancellation race repetitions pass on each platform;
these 20 repeated executions are separate from the distinct test totals. No
unrelated process stress matrix was repeated or reported as new evidence.

Final logs:

- `/tmp/kinetra-raw-retention-evidence-qualified-mac-driver.log`
- `/tmp/kinetra-raw-retention-evidence-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-raw-retention-evidence-qualified-linux-driver.log`
- `/tmp/kinetra-raw-retention-evidence-qualified-linux-{check,test,native-agent,native-vision,native}.log`
- `/tmp/kinetra-raw-retention-evidence-qualified-{mac,linux}-cancel-repeat-{0..9}.log`

Both independently collected source manifests match all 510 input hashes, and
current source is independently rehashed again after both drivers finish. Five
existing source inputs differ from the preceding checkpoint; no dependency or
module boundary changed. The exact final owned container
`34c54c90fe0d2d34cb4626fe1a4deda4065ac7ddbb8a23d0f07fc5197dc190e4`
was stopped, removed and independently confirmed absent.

This closes fixed raw image/tensor retention and actual native rerun with
caller-supplied original typed metadata. It does not close episode association,
request metadata persistence/indexing, user-facing model rerun, physical sensor/
hardware qualification, deployment scope or unrelated historical reliability
findings. Main CLI and host replay dependency proposals remain pending. The
original full vision goal remains active at approximately 62% engineering
coverage; no test-count percentage or completion claim is substituted for it.
