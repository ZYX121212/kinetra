# V0.7 visual World publication and source replay, 2026-10-03

Status: historical protocol 1.36 publication checkpoint, qualified on macOS/Linux.
The subsequent 1.37 implementation now includes native visual Agent simulation,
owner-local calibration checks and joined measured-motion replay; see
[audit-0.7-native-visual-motion.md](audit-0.7-native-visual-motion.md).
The original full vision remains unfinished.

## Boundary preserved

The existing single-field World model publication remains strict and unchanged.
The new visual path requires exactly two original image/calibration role fields.
`VisualProjectionEvidence` recomputes pixel-to-metric projection and checks the
complete component region, class, confidence, acquisition/version and validity.
The ONNX decoder now emits that shared core evidence, retaining preparation,
calibration and processing time independently of model completion.

A metadata-only `VisualModelStatePayload` bridge lets runtime compare output to
its actual bound payload without depending on ONNX or accessing bulk/model/device
handles. `VisualPublicationProfile` is independent trusted owner configuration:
model descriptor/artifact, task entity/producer, field roles, camera/preparer and
exact calibration. It is not inferred from the event log. The model owner remains
responsible for supplying its validated descriptor and actual native result;
metadata and artifact digests do not authenticate a producer or prove inference.

`WorldVisualPublication` retains the complete two-role request, original inference
execution identity, frozen artifact digest, projection, scene and publication
instant. Acquisition is not renamed or renewed. Stale/changed geometry, source,
role, calibration or trusted profile is rejected before catalog visibility.

## Atomic recording and replay

`publish_visual_frame_with_full_recording` consumes an already available result.
It never invokes/waits for inference or reads image/tensor bytes. Visual witness,
full entity entry and frame commit are recorded as one loss-free three-event
batch before a single catalog revision change. Identity, source/payload join,
version, time, whole frame and journal checks precede mutation. Capacity failure
preserves catalog, history, sequence and loss counters.

Generic source replay checks visual witness -> matching one-entity frame ->
matching commit ordering, retained record/revision/time and original source
execution. `replay_visual_world_catalog` additionally recomputes numerical
projection against an independently supplied trusted profile and requires every
committed frame in that visual history to have a visual witness. Missing witness,
partial publication or substituted interpretation is not silently downgraded.
This proves bounded metadata/projection consistency, not retained-image model
re-execution, physical success or authentication.

Frames remain incremental. Rejected detection does not silently delete or renew
old entities. Explicit disappearance/invalidation and owner-local stop behavior
are still required in the next execution stage.

## Wire and compatibility

Private control event tag 66 adds `WorldVisualPublicationBound`. Fixed schema
covers complete external image/tensor namespace/runtime/pool/slot generations,
source/version/acquisition/expiry/frame/digest/schema/shape/length, preparation,
rectification configuration, independent calibration, bounded pixel detection,
metric record and original model request/completion/publication. No sensor or
full probability-map bytes enter an Episode event.

Shared exact-match frame minor is 36; old live peers reject. All four committed
DTOs were generated using pinned libprotoc 35.1/prost-build 0.14.4. Control SHA:
`a1b75785abde7dd77f0d925cb7f3f2e9abf927502a8c7a710151a917abb88372`.
Agent/deployment/Episode schema hashes and independent stream 4/archive 2 remain
unchanged. Legacy read-only stream 3 rejects visual evidence even when a valid
new stream is relabeled and resealed as old. Current stream recovery preserves
all three source events as an unfinished source prefix, not a successful motion
Episode. World source archives now structurally retain visual witnesses.

## Implementation review and targeted behavior

All six approved visual module boundaries now exist. Core vision remains a single
domain-contract module (1,173 lines including original tests); concentrated typed
contracts account for its growth, rather than introducing another unapproved
boundary. Runtime catalog and existing World replay remain in their established
modules; independent visual replay and wire conversion use approved modules.
No crate, production dependency, transport, unsafe code or physical-device action
was introduced.

The complete inline visual witness expands the fixed event union. A documented
Clippy expectation keeps Copy evidence in preallocated journals and avoids boxing
allocation during recording. The wire test checks an event occupies less than
4,096 bytes on the qualified targets. Large offline test arrays were moved to
bounded heap fixtures. This is a memory/ownership choice, not a real-time claim;
configured recorder slot memory reflects the current event type automatically.
Other initial Clippy failures were fixed by borrowed conversion/helper parameters,
proper statement formatting and separating visual source checks; their logs are
retained under `/tmp/kinetra-visual-publication-clippy-*.log`.

Actual native learned-image output now publishes a complete source frame, retains
exact request/projection, and reconstructs the same catalog using trusted visual
replay. Two new native tests cover that route and seven atomic rejection cases:
insufficient journal capacity, wrong producer/preparer/roles, duplicate IDs,
exclusive expiry and publication before processing. A renumbered frame-only
history remains valid generic metadata but is explicitly rejected as visual proof.

Five new protocol tests cover complete byte roundtrip, missing/oversized shapes,
wrong widths/roles/digests, source/preparation alias/geometry changes, pixel-metric
substitution, renewed validity, exclusive deadline, the strict old one-field
boundary, complete source prefix and resealed legacy refusal. These protocol
fixtures are metadata fixtures; actual framed Agent execution is still pending.

## Remaining full acceptance

Implement the consuming visual owner/proposal evidence, current-calibration checks
at admission/command/final verification, recorded disappearance/invalidation,
framed Agent -> Skill -> Authority -> both Safety layers -> SimMobileBase -> Stop
-> Receipt, then save/reopen/joint replay with full source evidence. Retained
sensor/model payload replay and actual model rerun need distinct bounded ownership
and acceptance. Real camera acquisition/correction/calibration, physical bench
safety, production IPC, SDK/deployment and the original full vision remain open.


## Final current-source qualification

macOS fmt/check/Clippy with warnings denied/workspace all-target tests pass.
Linux locked/offline workspace check/all-target tests pass. Each platform has
**1,498 tests / 35 groups**, zero failed/ignored, native ONNX enabled. The final
Linux image cohort executes all eleven native tests without skip. DTO generation
is byte-identical with pinned protoc 35.1; metadata checks pass for all 12 crates.
The Linux inventory binds 508 unchanged source/artifact/training inputs.

- `/tmp/kinetra-visual-publication-final-{fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-visual-publication-linux-{check,test,build,native-vision,native}.log`
- `/tmp/kinetra-visual-publication-linux-source-manifest.json`
- `/tmp/kinetra-visual-publication-linux-native-evidence`

The final Linux actual-clock native request completes in 1,428,333 ns; an expired
retry performs zero new bulk reads. The 32-image full segmentation cohort takes
111,043 microseconds including fixture setup/verification. These are observations,
not timing guarantees. Existing coordinate bootstrap remains 48 events,
Verified/stationary/Clean/reaped; it does not qualify visual physical motion.

Both final qualification drivers terminated successfully. Exact owned container
`ae6277e4859dc6416202093e2914b8e75df3108044f85f1d2bfa2986155bdbeb`
was stopped, removed and independently confirmed absent. Earlier compile/Clippy
failures and the initial generator invocation that could not compile before its
new module/DTOs existed are retained separately. All four DTOs were then generated
using the existing pinned compiler driver and verified by a fresh rebuilt driver.
Only the complete final runs qualify this checkpoint.

The original goal remains active. Overall engineering estimate stays about 60%;
it is not computed from tests or the six-module count. The approved source/wire
foundation does not replace consuming owner/action/Stop/Receipt and joint replay,
real-camera calibration, real-device safety or production integration acceptance.
