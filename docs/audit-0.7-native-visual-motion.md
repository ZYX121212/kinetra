# V0.7 native visual Agent motion, 2026-10-03

Status: approved implementation checkpoint, qualified on macOS and Linux. The original full product goal
remains active; this is not physical camera or robot production acceptance.

## Implemented execution boundary

The trusted World owner now binds one complete `WorldVisualPublication` against
an independently supplied `VisualPublicationProfile` and the configured control
frame. The old single-field publication remains strict; bindings are immutable
and mutually exclusive. Selection, source publication instant and original
inference execution identity are retained before the consuming Skill prefix.

The owner retains the selected calibration and a separate accepted current
snapshot. Trusted composition can replace that snapshot or explicitly report
absence through `accept_visual_calibration`; this method is not an Agent route.
It does not renew the World record or acquire authority. Each visual task must
use the visual binding entry point rather than the optional generic World path.
Agent production dependencies still contain only core, protocol and runtime.
The approved ONNX dependency was added using `cargo add` as a test-only dependency
and its machine-readable dependency declaration was updated.

`VisualMotionCheck` records exact selected/current calibration, decision time,
source/version/frames/geometry/validity and boundary/action identity. It denies
missing calibration, any exact snapshot change, exclusive expiry, mismatched
clock or a decision before acquisition. This check runs beside the existing
World check at admission, policy selection, actual command handoff and final
verification. No boundary queries or waits for AI, image bytes or another service.

Denied admission cannot activate a permit. Denial after movement triggers the
existing measured controlled Stop and cannot become arrival success. An active
fault Stop, cancellation and degraded-recording Stop do not require fresh World
or calibration. Visual execution reserves two additional ordinary-cycle slots;
verification reserves its extra checks before consuming the existing emergency
Stop allowance. The public small World projection type remains unchanged.

## Replay and wire

Trusted replay explicitly selects `with_visual_publication(profile)`. It checks
the original witness/profile/selection and requires each visual calibration
check immediately after its matching World check, with identical boundary and
actual time. Selected calibration must equal the original publication; decision
is recomputed. Missing, duplicated, substituted or unpaired checks cannot lead
to movement or a successful physical receipt. Denied checks are sticky and Stop
settlement retains the ordinary authority/permit/safety/outcome machine.

Joined replay validates the complete visual source history, matches the exact
original witness and original inference execution identity, and advances accepted
World commits only as their publication instants become visible. The source
cursor now recognizes already validated visual witnesses. Original image/tensor
references stay metadata, rather than entering a general-purpose state snapshot.

Private control protocol 1.37 adds event tag 67 `VisualMotionChecked`. It records
both calibration snapshots, stage/action, actual check time and a validated
computed decision. All four DTOs are regenerated using pinned libprotoc 35.1 /
prost-build 0.14.4. Control schema SHA-256:
`619e8e51b727c61fd49a71eb48c81526e5146f609e727f82cdd438ea108a788c`.
Exact-match live minor changes; Agent/deployment/Episode schema hashes and
independent archive/stream versions remain unchanged. Read-only legacy stream 3
rejects both new visual publication and calibration checks, including correctly
resealed streams with a forged legacy version.

## Meaningful acceptance cases

The native Agent integration test actually loads and validates the frozen
trained RGB model, reads and hash-checks the held-out RGB image and prepared
float32 tensor, runs CPU ONNX segmentation, decodes the unique complete marker,
projects its centroid through the explicit trusted planar calibration, and
atomically publishes the visual witness/full World frame. The model is unloaded
before public Agent messages and device-owner control begin.

Actual bounded Agent discovery, World read, invocation and receipt frames then
exercise authority, both Safety stages, a finite permit and one simulated device
writer. The positive run physically advances the simulated base 0.25 m, records
moving feedback, dispatches Stop, measures stationary feedback and verifies
arrival. Separate cases cover missing calibration before admission, its loss
after movement, exclusive expiry after movement, and version change racing final
verification. A sixth case exhausts the ordinary visual journal reserve: it
issues no movement command, retains a measured Stop despite absent calibration,
records degradation without event loss and returns failure.

Each case writes a joint source/execution archive to a uniquely owned file,
synchronizes it, closes and independently reopens it, and replays both members
against independently supplied limits before emitting the measured Agent receipt.
Tests remove only their own temporary files. Omission of the publication, all
calibration checks or any individual boundary check is rejected; substituted
trusted profiles are rejected. Wire cases independently cover allowed/missing/
changed/expired decisions for all three stages, clock errors, decision forgery,
current stream recovery and resealed legacy rejection.

## Architecture review

No new crate, production dependency, transport, actuator implementation, unsafe
code or directory boundary was introduced. Visual-specific replay helpers use
the already approved `runtime/replay/world_projection.rs` module (209 lines).
Existing World orchestration (1,353 lines) and World replay (1,099 lines) were
reviewed as the same existing execution/causal ownership boundary; the added
small orchestration helpers avoid a new unapproved module. Core vision (1,263
lines) remains concentrated typed domain contracts; the new Agent test (1,198
lines) is a complete integration fixture, an allowed size exception. Test helper
borrowing was adjusted for the larger independently configured replay contract;
production lint requirements were not relaxed.

## Limits and remaining full-goal work

The RGB model is trained on repository-owned synthetic images. Control timestamps
in this new Agent integration fixture are simulated; separate existing native
worker tests use observed monotonic loading/inference/completion deadlines. These
results establish an actual native image-to-simulated-action spine, not real camera
accuracy, camera motion/occlusion robustness, hardware timing or certified safety.

Replay checks consistency and measured recorded outcomes. It does not authenticate
an inference producer or independently rerun a model from retained image bytes.
The current accepted calibration is retained at each decision boundary; a separate
complete calibration acceptance/invalidation source history is not yet archived.
The later [owner-source history checkpoint](audit-0.7-visual-owner-source-history.md)
now accepts explicitly recorded owner scene updates after a visual publication.
Explicit disappearance/invalidation frame histories remain open.

Physical camera capture/correction, frozen real-domain samples, measured field
calibration and safe device bench acceptance remain open. Image retention/re-read
ownership, explicit disappearance/invalidation source history, production IPC
selection and current artifact requalification, SDK/deployment/operations and
the remaining original vision are also open. Earlier transport HOLD decisions
and the pending host-replay dependency proposal remain unchanged.

## Final qualification

macOS required `fmt --check`, workspace all-target `check`, Clippy with warnings
as errors and all-target tests passed. Fresh generator rebuild verified all four
committed DTOs byte-for-byte; the architecture checker passed for all 12 crates.
Linux locked/offline workspace all-target check/tests passed with the actual
native ONNX library enabled. Each platform passed **1,506 tests / 36 groups**,
zero failed or ignored. Log words “skipped” occur only in two test names that
reject skipped protocol transitions/sequences, not native skips.

Linux separately ran all six native visual Agent scenarios and all 11 native
image tests with visible execution output and no native skip. Its observed-clock
native image completion was 1,694,209 ns within the configured 20 ms deadline;
the late request performed zero additional bulk reads. The 32-image held-out
mask cohort matched 131,072 pixels in 107,759 microseconds including fixture
setup/verification; this is not a per-inference or hard-real-time guarantee.

The existing native coordinate bootstrap regression also returned `Verified`,
48 events, target x=0.25 m, observed x=0.255 m, stationary=true, Clean exit and
reaped=true. This regression remains a coordinate deployment test, separate
from the six new native visual Agent simulation scenarios.

Evidence logs: `/tmp/kinetra-visual-motion-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-visual-motion-focused.log`,
`/tmp/kinetra-visual-motion-linux-{check,test,build,native-agent,native-vision,native}.log`.
The locked Linux image was
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`;
native library SHA-256 was
`648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.
The final source inventory retained 509 inputs, unchanged before/after qualification
and independently rechecked afterward:
`/tmp/kinetra-visual-motion-linux-source-manifest.json`.
Coordinate regression members were copied before cleanup to
`/tmp/kinetra-visual-motion-linux-native-evidence`.

Both final qualification driver processes returned zero. The exact owned container
`c8169bc67473a6ef78eaf1af3f575285cd108329942a2bbd9e9fe79396b824b7`
was stopped, removed and independently confirmed absent. Every earlier targeted
check/test process from this checkpoint is terminal; initial fixture/compiler/
lint diagnostics were resolved before these final gates. No claim relies on the
historical 1.36 qualification after the source changed.

Overall full-vision engineering progress is approximately **62%**, a judgment
against the complete vision rather than a percentage derived from test counts.
The goal remains active; no physical camera/actuator action, SDK installation,
production deployment, commit or PR was performed.
