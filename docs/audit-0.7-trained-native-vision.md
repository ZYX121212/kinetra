# V0.7 trained RGB model and native CPU qualification

Status: third approved visual module implemented; complete visual execution and
replay remain in progress. This checkpoint supersedes the 1,475-test input-only
checkpoint, without changing its historical evidence.

## Frozen original assets and reproduction

The original per-pixel red-marker classifier is trained using class-balanced
binary cross-entropy, 2,000 full-batch gradient steps and seed 703064. The four
learned float32 parameters are `[13.482406616210938, -12.614581108093262,
-11.278745651245117, -3.2945189476013184]`. A 1-by-1 Conv followed by Sigmoid
accepts RGB float32 `[1,3,64,64]` and produces `[1,1,64,64]` probabilities.
IR 10/opset 13; 312-byte artifact SHA-256:
`8410d7cc985a95e8bedbcaac41c9ba786e3f11660805f0d6871918139a7e0aba`.

All 64 training and 32 independently seeded validation images, binary masks,
region labels, package versions, algorithm, losses, hashes and license are
retained under `crates/kinetra-onnx/resources/visual_landmark_v1`. The manifest
SHA-256 is `e95bb7125676df7df55ec8cee501341b0eb754b745d70d4fd3d0750caf30b0ec`.
All image digests are unique and the training/validation sets are disjoint.
An independent isolated Python 3.14.5 rerun with pinned packages reproduced all
197 files byte for byte; evidence is `/tmp/kinetra-visual-model-reproduction.json`.
No Rust production dependency was added. Assets use MIT OR Apache-2.0.

At frozen pixel threshold 0.8 all 131,072 held-out pixels match their masks on
actual native CPU inference. Minimum held-out IoU is 1.0 against gate 0.98.
This qualifies only the synthetic color-marker profile. It does not establish
real-camera accuracy, calibrated confidence, arbitrary detection/tracking,
candidate acceptance, physical projection accuracy or action safety. Absent,
multiple and border-truncated images are segmentation fixtures, not accepted tasks.

## Native boundary and timing

`onnx/src/vision.rs` provides a separate fixed-schema CPU Session. Loading checks
artifact digest on the same bounded bytes passed into native loading, exact
names/type/shape, model/backend/target identity and byte budgets. Loaded models
cannot serve input until full known-image probability validation succeeds.
Failed revalidation clears readiness. Actual reads verify original/prepared
digests and every normalized RGB-to-NCHW value. Native output must be finite
and within `[0,1]`; this backend rejects the motion inference interface.

The cancellation latch is checked before bulk reads, around native work and
before accepting output. Actual pre-execution cancellation produces zero reads;
unload/reload isolates old handles. This proves latched rejection, not a bound
on in-flight native interruption. Health generation follows the existing managed
backend generation contract; cancellation Session epochs are separate objects.

The managed runner uses an actual monotonic clock for load, validation, request
entry and completion. In the final Linux cohort a known-image request completed
in 946,375 ns within its 20 ms deadline. Retrying after that deadline returned
typed `DeadlineMissed` with zero additional bulk reads. The entire 32-image
cohort took 63,531 microseconds including fixture preparation and verification.
These are single observed measurements, not worst-case, real-camera timing or
hard-real-time qualification. File loading, inference and preparation belong on
the model worker, never an actuator-owning control path.

## Completed qualification and retained evidence

macOS fmt/check/Clippy with warnings denied/workspace all-target tests all pass.
Linux locked/offline workspace check/tests pass. Each platform reports **1,483
tests / 33 groups**, zero failed/ignored, native ONNX enabled. The Linux native
image cohort runs six tests without a skipped-native diagnostic. Pinned protoc
35.1 regenerates byte-identical DTOs; all 12 crate architecture declarations pass.

- `/tmp/kinetra-visual-native-observed-final-{fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-visual-native-observed-linux-{check,test,build,native-vision,native}.log`
- `/tmp/kinetra-visual-native-observed-linux-source-manifest.json`: 503 unchanged inputs.
- `/tmp/kinetra-visual-native-observed-linux-native-evidence`: fresh coordinate-bootstrap archive.

The coordinate bootstrap still reports 48 events, Verified target 0.25, observed
0.255, stationary, Clean and reaped. It is an existing arithmetic coordinate
regression, not visual World execution. The final and intermediate owned Linux
containers were stopped, removed and independently confirmed absent. Earlier
Clippy failures and the superseded 1,482-test checkpoint are retained; final
qualification follows the helper/storage fixes and actual-clock test.

## Remaining approved work and full vision

Bounded connected components, typed pixel/projection evidence, two-field visual
World publication, framed Agent/Skill/two-Safety/SimMobileBase receipt, joint
archive and causal replay remain to implement. Real camera acquisition and
physical calibration/safety still need independent acceptance. Production IPC,
SDKs, deployment and the full original vision remain unfinished; the goal stays
active. No physical camera or actuator was opened by this qualification.
