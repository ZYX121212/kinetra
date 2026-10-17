# V0.7 bounded candidate extraction and calibrated records

Status: fourth approved visual module implemented and qualified on macOS/Linux.
Complete visual World execution,
recording and causal replay remain unfinished.

## Implemented contracts and acceptance

`core/src/vision.rs` now declares `LandmarkPixelDetection`: validated inclusive
integer pixel bounds, nonzero bounded area, finite contained centroid and mean
probability. This is metadata, not proof that a particular image produced it.
The file remains one domain-contract responsibility at 871 lines including tests;
no extra module or crate boundary was introduced.

The approved `onnx/src/vision_postprocess.rs` uses a frozen red-marker profile:
foreground threshold float32 0.8, four-connected components, area 9 through 1,024
inclusive and float64 mean threshold 0.9. Every image-edge contact rejects.
Even a tiny or diagonally touching second component rejects; no candidate ranking
selects a convenient component. The mean is not calibrated detection accuracy.
Float32 0.9 is slightly below the float64 mean threshold and correctly rejects;
its next larger representable value accepts. This precision boundary is tested.

Mask and 4,096-entry queue are allocated once on the model worker. Each of 4,096
probabilities is classified once, foreground pixels are enqueued/expanded at
most once with four bounded neighbor checks, and scan work is fixed. The entire
foreground image exercises maximum queue occupancy without overflow. No previous
mask/detection is reused after no-marker or ambiguous input. Work bounds do not
constitute hard-real-time timing proof.

The decoder freezes model/revision, trusted task entity/producer, full source
roles and the exact calibration snapshot. It rejects substitution rather than
trusting a changed calibration supplied by a model. The component centroid and
entire bounding region must be inside the applicable calibrated plane region.
The centroid is unweighted; projection produces metric point geometry with zero
heading and no inferred orientation. Trusted entity identity is task-configured,
not arbitrary target tracking.

Output retains the exact two-role bound request, original model completion and
separate observed processing time. Entity observation/version come from camera
acquisition. Expiry is the original shortest tensor/image/calibration deadline;
processing cannot renew freshness. Rewind, foreign clock, expired inputs,
calibration/model/role changes and partially uncalibrated components reject.
No World publication, actuator access or action permission is added here.

## Behavioral evidence

Actual frozen native CPU inference runs all 32 validation images through the
new decoder: 9 single complete markers accept, 7 absent images, 8 multi-marker
images and 8 truncated images reject with named errors. The known image centroid
(40,35) maps to (0.25 m, approximately 0 m) in the configured map frame, with
original acquisition time 10, entity version from image and expiry 80 (tensor
expiry), not calibration expiry 90. Metric comparisons use 1e-12 numerical
comparison tolerance; no physical accuracy claim follows from this fixture.

Actual-clock managed inference also decodes using observed postprocessing time
and verifies unchanged completion/acquisition/deadline. Native tests cover
trusted model/calibration/preparer-role changes and a region containing the
centroid but excluding component bounds. Five independent non-native behavioral
tests cover empty/ambiguous images, area and confidence boundaries, all borders,
diagonal/row-wrap/checkerboard connectivity, full queue occupancy, unweighted
L-shaped centroid, failure reset and malformed domain summaries.

Initial new test expectations incorrectly assumed calibration rather than
shortest tensor expiry, exact zero after floating-point projection, a different
fixture profile ordering and float32 0.9 at a float64 acceptance boundary. Those
expectations were corrected to retained contracts/assets; production checks were
not relaxed. Intermediate failures are retained in
`/tmp/kinetra-visual-extraction-focused-test*.log`. Test-helper Clippy failures
were corrected by borrowing large values and separating verification helpers;
no new lint allowance was introduced.

## Remaining full goal

Next approved work is typed visual publication evidence, checked two-field World
publication, protocol/DTO versioning, owner-local calibration checks, framed
Agent-to-Skill-to-two-Safety-to-SimMobileBase execution, receipts and joint causal
replay. Existing one-field World publication must remain strict. Rejected input
does not silently clear or renew an old scene; explicit recorded invalidation
and task stop behavior still need implementation at the World boundary.

Real camera acquisition, physical correction/calibration, real-device safety,
production IPC, SDKs and deployment remain acceptance requirements. No camera
or physical actuator was opened; no production dependency changed. V0.7 approval
persists and the original goal remains active.

## Final source-qualified checkpoint

macOS fmt/check/Clippy with warnings denied/workspace all-target tests pass.
Linux locked/offline check and workspace all-target tests pass. Each platform
reports **1,491 tests / 34 groups**, zero failed/ignored; native ONNX is enabled.
The final Linux image cohort actually runs nine tests with no native skip.
DTO regeneration is byte-identical using pinned protoc 35.1 and architecture
metadata checks pass for all 12 crates. The Linux inventory binds 505 unchanged
source/artifact/training inputs. Both complete qualification drivers terminated
successfully before this audit was finalized.

Evidence:

- `/tmp/kinetra-visual-extraction-final-{fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-visual-extraction-linux-{check,test,build,native-vision,native}.log`
- `/tmp/kinetra-visual-extraction-linux-source-manifest.json`
- `/tmp/kinetra-visual-extraction-linux-native-evidence`

The final actual-clock Linux known-image inference completed in 1,446,166 ns
inside the configured 20 ms request deadline. Observed-clock postprocessing
retains acquisition/completion/deadline; expired retry adds zero bulk reads.
The 32-image segmentation cohort took 114,183 microseconds including fixture
setup/verification. These individual observations are not latency guarantees.
The existing coordinate bootstrap still reports 48 events, Verified, observed
0.255 m for target 0.25 m, stationary, Clean and reaped. It remains a coordinate
regression, not an end-to-end visual motion claim.

Exact owned Linux container
`e0cea76a0f5ec6189d37562b5fa2ab8565ce0d542b2a874a4edd4da6044995be`
was stopped/removed and independently inspected as absent. No source changes
occurred during qualification. No protocol or dependency graph change is part
of this stage; approved wire/publication/replay work remains ahead.
