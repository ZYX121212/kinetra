# V0.7 visual input and calibration contracts — 2026-10-02

## Authorized scope and current outcome

The owner explicitly confirmed “视觉模块完成了架构认可。” in this chat.
`proposal-0.7-native-visual-landmark.md` records approval of its six modules and
coordinated changes. This checkpoint implements the first two modules:
`kinetra-core/src/vision.rs` and `kinetra-onnx/src/vision_payload.rs`, with narrow
public exports. No crate, dependency, lockfile, transport or protocol version
changed. The pending host-replay proposal remains outside that approval.

This is verified visual-input infrastructure, not a completed perception model,
learned image detection, World-to-device visual execution or physical camera test.
No training weights, native image Session or detector have been introduced yet.
The full original goal remains active, with an approximate 60% engineering estimate.

## Domain evidence and projection

The fixed first profile accepts packed RGB8 `[64,64,3]` and separate normalized
float32 NCHW `[1,3,64,64]` references. Image bytes do not enter state snapshots.
Generation-bound storage identities, digests, source, version, original acquisition,
exclusive expiry and camera frame remain attached to each reference.

Preparation retains the original acquisition/version/frame, a distinct tensor
producer and completion time; it may shorten expiry but cannot renew it. Image
and tensor may not alias the same namespace/runtime/pool/slot generation. The
first profile performs no crop, resize or other pixel-coordinate transformation.

Validated calibration retains non-zero independent ID/source/version, camera and
metric target frames, the 64-by-64 dimensions, applicable pixel region, acquisition
and expiry, rectification configuration and the exact nine matrix coefficients.
Uncorrected distortion and missing configuration digests are rejected. Ideal
pinhole geometry is an explicit configured mode, not an implicit assumption.
These declared digests are not authentication or proof of physical calibration.

Projection normalizes the homogeneous matrix by its largest absolute coefficient,
rejects non-finite/singular/poorly conditioned matrices, validates original image
and calibration freshness, camera frame and exact rectification configuration,
then checks region and homogeneous horizon. Its fixed relative `1e-12` numerical
threshold does not imply a physical metric-accuracy tolerance. Projection produces
a finite metric point with zero heading; no object orientation is inferred.

Nine domain tests cover metric results and matrix scaling, pixel/region bounds,
both exclusive deadlines and clock mismatch, frame/rectification substitution,
degenerate calibration and horizon, original preparation provenance and forbidden
renewal/aliasing, and malformed/uncorrected image evidence.

## Actual preparation byte verification

The ONNX payload binds exactly two distinct configured state roles: original
image and independent calibration. Complete state field lineage must match the
retained image/calibration, including trusted producer identities. A separately
configured preparer source is preserved rather than renamed to the camera source.
The model payload deadline is the shorter tensor/calibration deadline; tensor
expiry is already bounded by the original image deadline.

The immutable captured binding stays unchanged. At a later read instant, its
original fields are rechecked for freshness; time cannot precede capture or
preparation. Wrong destination sizes or stale inputs reject before any reader call.
The adapter-owned reader receives only references and bounded caller scratch.

Actual reads check exact reported lengths and both SHA-256 digests. A bounded
12,288-element check recomputes RGB8 -> NCHW unit float32 in little-endian encoding
and compares every prepared value with original image bytes. Even a tensor with
a coherent descriptor digest is rejected if normalization/channel order differs.
NaN and out-of-range fabricated values cannot pass that byte relation. Only a
successful result authorizes downstream inference; failed scratch is unusable.
These reads and preprocessing checks belong on a model worker, not control paths.

Five adapter tests execute actual byte reads, valid normalization and role-order
independence, coherent but incorrect/NaN/oversized values, stale/rewound/wrong-size
rejection before reads, image digest/reader-length failure before the second read,
and configured producer/calibration-version substitution.

## Corrected failures and final qualification

An initial implementation incorrectly called the captured-view equality validator
at a later read instant. Four new adapter tests failed with `ViewTimeMismatch`.
It now evaluates the unchanged original fields at read time without rewriting
the request binding. Clippy also caught a missing must-use annotation, exact
float assertion and truncating casts; all were corrected without relaxing lints.
The initial failed logs remain under `/tmp/kinetra-visual-input-initial-*` and
`/tmp/kinetra-visual-input-focused-*`.

A subsequent Linux run was explicitly cancelled during an extra supervised
repetition before the final fixture correction; its interruption/failure log is
retained in `/tmp/kinetra-visual-input-pre-final-linux-*`. It is not final passing
qualification. No running process was restarted solely because observation timed
out; owned handles were terminal and containers absent before the final run.

Final source passes:

- macOS required workspace/all-targets fmt, check, Clippy `-D warnings`, tests;
- Linux locked/offline workspace/all-targets check and tests;
- **1,475 tests / 32 groups on each platform**, zero failed/ignored, native ONNX
  enabled for existing motion/state tests; this count does not imply native image
  inference was exercised;
- byte-identical DTO generation with pinned protoc 35.1 and 12-crate metadata;
- existing native-bootstrap coordinate regression: 48 events, Verified,
  stationary, Clean, reaped, target 0.25 m and observed 0.255 m. It remains the
  coordinate/rule-policy regression, not visual World motion.

Evidence:
`/tmp/kinetra-visual-input-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-visual-input-linux-{check,test,build,native}.log`,
`/tmp/kinetra-visual-input-linux-source-manifest.json` and
`/tmp/kinetra-visual-input-linux-native-evidence`.
The Linux manifest binds 302 unchanged current source inputs and pinned native
library/image. All three exact owned Linux qualification containers, including
failed/cancelled runs, were stopped/removed and independently inspected absent.

The core module is about 800 lines, including roughly 350 lines of behavioral
tests; the ONNX module about 547 lines, including roughly 270 test-fixture lines.
Both retain a single reviewed contract/input-verification responsibility and
inward dependencies. No unsafe Rust, actuator handle or control-path blocking
integration was introduced.

## Remaining full V0.7 gates

Next: train and freeze the original RGB marker classifier/images, implement the
reviewed native visual Session and bounded candidate extraction, then carry real
inference with independent calibrated projection through recorded World publication,
actual Agent frames, two-stage safety, simulated observation/receipt, wire encoding
and causal replay. The other four approved modules remain unimplemented.

Real camera capture/correction/calibration, domain quality, real-device safety,
production IPC, full SDK/deployment and the rest of the original vision remain
mandatory and unverified. Synthetic images and these contracts cannot replace
those gates. No real camera or actuator was opened or commanded.
