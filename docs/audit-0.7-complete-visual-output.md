# Complete visual probability retention and episode-bound rerun — 2026-10-03

The preceding checkpoint compared complete archived projections after reopening
raw inputs. That did not retain every native model output value. This checkpoint
persists all 4,096 probabilities and their explicit association to the selected
physical episode and original visual publication, then compares every original
f32 bit pattern against actual native rerun.

## Fixed raw output contract

`OnnxVisionProbabilities` now computes SHA-256 over its exact 16,384 row-major
little-endian f32 bytes, writes/flushes those raw schema bytes using fixed scratch,
and reloads exactly that length plus one oversize probe. Reload rejects short or
extra data, wrong expected digest, NaN/infinity and out-of-range values. No output
is returned before all checks pass. Named errors retain read/write/flush causes.
`verify_exact` compares all f32 bit patterns and returns a named mismatch even for
a changed finite pixel or different signed zero. This is explicitly exact rerun
qualification for the reviewed fixed CPU task, not numerical equivalence across
arbitrary backends or physical-camera accuracy.

These methods perform fixed work/storage outside control. Files contain only the
existing raw tensor schema, with no device capability, model session, authority,
paths, JSON or new serialization format. The caller chooses files, syncs/closes
and owns partial-file cleanup; the API does not claim atomicity or authenticity.

## Existing offline Protobuf association

`VisualModelOutputArchive` is a private immutable metadata object in the approved
protocol visual module. Its new offline Protobuf message is carried in the same
existing `SealedArchive` envelope, bounded to 8 KiB including the seal. It stores
runtime, generation, physical episode/execution IDs, the full original visual
publication (including separate inference/execution identity, model/revision/
artifact, input references/lineage and completion time), and raw output SHA-256.
No probabilities are copied into state snapshots or protocol metadata.

Construction requires that exact publication to occur in the selected physical
archive. `validate_episode` rechecks every outer identity and full publication
against the newly selected archive. Decode does not silently accept that binding
as trust: the consumer must validate it against independently selected evidence,
perform existing profile/World/calibration/physical joint replay, and then check
raw probabilities and actual native rerun. An output digest is recorded producer
metadata, not an authenticated model outcome. A self-consistent finite but altered
map still fails exact comparison with actual native output.

Metadata decoding bounds input before Protobuf allocation, requires version 1,
canonical body and envelope bytes, complete typed publication/digest and valid
identities, and verifies the existing envelope SHA-256. Read takes at most 8 KiB
plus one byte. Named errors distinguish bounds, format/domain, episode identity,
missing publication and I/O, preserving nested causes. Write flushes; caller owns
sync and atomicity. The independently reviewed replay trust file is unchanged.
The offline episode schema digest and generated DTO are updated with pinned
protoc 35.1. No live message, control protocol minor or dependency graph changes.

## Actual native producer and consumer

The native visual producer retains a copy of the actual CPU output before its
original result is decoded and before the original backend is unloaded for
control. This fixed output stays outside robot/World snapshots. After the physical
scenario seals/saves/reopens and joint-replays its episode, the harness creates
metadata bound to that actual archive and original publication. It writes/flushes/
syncs/closes metadata and all probabilities, then opens fresh readers for both.
The saved metadata is checked against the reopened physical archive; complete
probabilities are read against the saved expected digest and compared bit-for-bit
with the separate backend's actual rerun from reopened raw inputs. The existing
complete projection comparison still runs afterward. Only owned output files
are removed. Successful and stopped tasks both execute; perception rerun cannot
turn a physical task termination into completion.

The focused native run passes all 26 Agent tests and 26 complete-output file joins
in `/tmp/kinetra-output-native-focused.log`, with:

    native_visual_complete_output=true saved_closed_reopened=true episode_bound=true rerun_bit_exact_pixels=4096

Actual-archive negatives reject a foreign runtime or generation, an otherwise
valid reordered publication absent from that archive, and corrupted sealed output
metadata. Three new ONNX unit tests verify bit-exact serialization, finite changed
pixels and signed zero mismatch, truncated/oversized/corrupt/coherently invalid
output, endless-reader bounds and original write/flush sources. Two new protocol
behavioral tests verify canonical integrity, version, required publication/digest,
zero identity, incomplete field table, unknown envelope fields, 8 KiB plus one
read bound and original reader/writer/flush errors. Existing physical validators,
profile substitution and raw-input negative tests stay active.

## Review and remaining scope

All edits stay in existing approved ONNX visual and protocol visual/schema/test
files plus the existing native Agent test. There are no new crates, modules,
repository directories, dependencies or real device actions. The protocol visual
file remains under 900 production lines and keeps bounded visual DTO/storage
adaptation together; ONNX vision remains the fixed native task/output contract
with behavioral tests. File-size review does not introduce a structural split.
An initial test draft referenced Prost directly from Agent, which has no such
dependency. It was replaced by actual archive-level negative tests and protocol-
owned wire mutation tests; no dependency was added. Initial draft syntax/test
item-order findings were repaired without lint suppression. Full focused Clippy
and unit/protocol/native tests passed before final frozen qualification.

This closes fixed native probability persistence, explicit episode/publication
binding and actual bit-exact file rerun comparison. It does not close capture-time
input journaling, all-input multi-model retention/eviction, a production recorder
service, user-facing model rerun, physical sensor/hardware qualification or full
original vision scope. CLI and host replay dependency proposals remain separate.


## Final frozen-source qualification

All final macOS gates pass: current archive example build, format check, workspace
all-target check, Clippy with denied warnings, workspace all-target tests, pinned
protocol generation and architecture metadata. Linux uses the pinned image,
read-only source/registry/native mounts, locked/offline Cargo, no network, private
IPC and no device/privilege/port grant. Both full suites pass **1,572 distinct tests
/ 37 groups / zero ignored**. Linux additionally passes **26 native Agent tests
and 26 complete-output file joins**, 12 native vision tests, and independent
47-event Verified/stationary/Clean/reaped native bootstrap. No unrelated process
stress runs are repeated or reported as new evidence.

Final evidence:

- `/tmp/kinetra-complete-visual-output-qualified-mac-driver.log`
- `/tmp/kinetra-complete-visual-output-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-complete-visual-output-qualified-linux-driver.log`
- `/tmp/kinetra-complete-visual-output-qualified-linux-{check,test,native-agent,native-vision,native}.log`
- `/tmp/kinetra-complete-visual-output-qualified-{mac,linux}-source-manifest.json`

Independent source manifests match all 510 inputs; current source is rehashed
after both drivers finish. Eight existing source inputs differ from the preceding
checkpoint (ONNX vision/root, Agent native test, protocol offline schema/generated
DTO/root/visual codec/test). Exact owned container `5e36f0b34f981c4167521603124b989424d7d09583d680d48b11e31366f6eeb4`
is stopped, removed and independently confirmed absent. Source remains unchanged.
Original full vision goal stays active at approximately 62% engineering coverage;
complete software raw output evidence is not substituted for the remaining
production recorder, input journal, multi-model, command or physical-device scope.
