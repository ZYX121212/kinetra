# Public ONNX historical visual reproduction

Date: 2026-10-03. The full original vision remains active. This checkpoint moves
complete model reproduction from a native fixture's manual composition into the
existing reviewed ONNX adapter. It is preparation for an offline entry point,
not an implemented user-facing native rerun command or visual worker service.

## Adapter behavior

OnnxVisionBackend<OnnxVisionRecording>::replay_recorded takes the exact original
publication, an independently reviewed VisualPublicationProfile and original
retained probabilities. It first validates that profile, restores the original
two-role typed request, compares the complete loaded descriptor and immutable
retained request, and checks retention does not follow historical completion.
These checks precede inference. Unloaded state rejects; loaded but unvalidated
state continues to fail the existing inference health/known-answer gate.

The existing backend verifies original image/tensor bytes and preprocessing,
artifact digest/schema, CPU target, health and cancellation. The adapter runs
actual native inference with the original retention/request context and compares
all 4,096 float32 bit patterns, then runs the frozen extractor and calibrated
projection at original completion/processing timestamps. The entire interpreted
evidence must equal the original projection; matching only a point is insufficient.

Only after these checks does the adapter return private-field
OnnxVisionReplayEvidence with original publication, retention timestamp and all
actual native probabilities. Named OnnxVisionReplayError variants preserve nested
profile, request reconstruction, time, native, output, output-binding and decoder
causes. Explicit request/projection mismatch remains a typed error. There is no
successful partial evidence result or arbitrary string/boolean completion flag.

Caller obligations remain explicit: independently joint-replay physical/World/
calibration evidence, validate selected capture/output associations and raw-output
hash, configure/load/validate the reviewed backend and own its unload lifetime.
The adapter cannot authenticate producer metadata or establish physical outcome.
Historical timestamps reconstruct the old interpretation; they do not measure
this rerun's latency, renew input freshness, prove current model eligibility,
issue a resource lease or authorize a new publication/device action. Exact output
comparison applies to the frozen CPU task, not universal cross-backend tolerance.
Everything here runs outside actuator control, including bounded clones and
extractor allocation. No native session or device handle leaves the adapter.

## Actual behavioral evidence

All 26 existing native saved/reopened episode/raw joins now call the public
adapter rather than manually duplicating inference and projection orchestration.
The retained original probability digest is joined to the exact selected output
record before comparison. Actual returned native probabilities are then used by
the existing SDK output-file reopen/full-bit comparison; no fixture output is
substituted for an actual rerun. The adapter's returned publication and decoded
capture time are also checked, then its backend is explicitly unloaded.

Every case additionally rejects:

- Wrong independent preparation profile even when backend is unloaded, preserving
  the profile cause and proving preflight precedence.
- Unloaded descriptor and loaded-but-not-known-answer-validated model.
- A coherently reversed original field order against the retained exact request.
- One changed valid probability pixel, preserving RerunMismatch as its source.
- Coherently changed completion before the retained capture time.
- Coherently changed component area with the exact same point/confidence and all
  original raw output bits. This reaches ProjectionMismatch after actual native
  inference and proves complete evidence comparison rather than coordinate checks.

Required marker, exactly 26 times in each final native Agent log:

    native_visual_replay_adapter=true exact_request=true known_answer_required=true all_output_bits=true complete_projection=true named_rejections=true

These are actual CPU inference and simulated historical episodes. They do not
claim camera-domain performance, current-clock control deadlines or physical safety.

## Architecture and verification scope

Only three existing inputs change: ONNX vision implementation/root exports and
existing native Agent tests. ONNX still depends inward on core only; no Agent,
protocol, runtime, transport or device production edge is introduced. Agent's
public adapter remains backend-free. The existing vision module grows from 775
to 925 lines; review retains its single fixed CPU task/validation/reproduction
responsibility. No new crate/module tree, schema, live message, dependency or
Clippy suppression is introduced. The main CLI→Agent dependency and executable
visual worker integration proposals remain pending; this implementation does not
infer their approval or add native execution to the existing Agent archive example.

Final qualification evidence is recorded below after all handles finish. The
original full vision and unimplemented user-facing rerun/service/hardware scope
are not redefined around this adapter.

## Final frozen-source qualification

Mac passes exact archive example build, fmt check, workspace/all-targets check,
Clippy with denied warnings, workspace/all-targets tests, pinned DTO generation
check and architecture metadata. Linux locked/offline full workspace check/tests,
worker/supervisor build and native qualification pass in the pinned image with
read-only source/registry/native mounts, no network, private IPC and no hardware/
privilege/port grant. Each platform passes **1,575 distinct tests / 37 groups /
zero ignored**. Existing native tests gained the public adapter checks; no duplicate
count was added. Separate final native Agent runs each pass all 26 tests and
confirm 26 complete public adapter matrices. Linux also passes 12 native vision
tests and the existing 47-event Verified/stationary/Clean/reaped motion bootstrap.
No unrelated process stress loop was repeated or claimed.

All 510 independent input hashes match between platforms and the current rehash.
Exactly three existing implementation files change. Owned container
`ac3a4bee101e742cd1ad52d94867e32fe4a4dc2d87f9b7aed6f71b21e69935cd`
was stopped, removed and independently confirmed absent. All driver/native handles
are terminal. Evidence:

- `/tmp/kinetra-replay-adapter-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-replay-adapter-qualified-{mac,linux}-native-agent.log`
- `/tmp/kinetra-replay-adapter-qualified-linux-{example-build,check,test,build,native-vision,native}.log`
- `/tmp/kinetra-replay-adapter-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-replay-adapter-qualified-verification.json`

An initial compile caught incorrect names for the independently configured entity
and producer fields; these were corrected before focused/final native runs. No
failed attempt is reported as qualification. No error/acceptance predicate was
relaxed in response. Engineering estimate remains approximately 62%; the full
vision and all pending integration/physical/reliability requirements stay open.
