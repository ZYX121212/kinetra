# Public SDK output recording and replay-first binding — 2026-10-03

The preceding checkpoint persisted full native probabilities and protocol-level
association, but composition lived in the native harness. This checkpoint exposes
bounded producer metadata recording and replay-first output binding through the
existing public Agent artifact SDK, without importing native inference or devices.

## Producer metadata contract

`VisualOutputRecorder` freezes independent visual configuration and preallocates
1..=64 optional publication/digest slots outside control. `record` first validates
the existing core publication/profile contract, then performs at most 64 identity
comparisons and an in-place slot copy, with no allocation, I/O or native execution.
The original typed publication keeps request IDs, original lineage/time/TTL and
completion evidence; raw input/output payloads remain separate model-worker data.
The identical publication/digest repeat is idempotent. Conflicting publication or
digest for the same inference/execution identity latches loss and returns a named
Conflict. Capacity exhaustion also latches loss. No later seal can present the
retained prefix as a complete recording. Invalid independent-profile input leaves
previously valid metadata intact. Constructor capacity checks precede allocation.

After complete physical evidence exists, `seal` requires a nonempty loss-free
recording, exact coverage of each physical visual publication, and exact membership
of every retained entry in the selected episode. Missing output, extra/foreign
publication or prior loss yields an error with no partially returned set. It builds
at most 64 existing protocol metadata records outside control; no disk/model is
executed. `VisualEpisodeOutputSet` is private immutable storage with borrowed
iteration and count. This completeness scope is accepted physical publications,
not every failed/unpublished inference or raw disk durability.

## Replay-first public consumer

`VisualEpisodeReader::read_output` first runs its existing identity-bound joint
World/calibration/physical replay under independent immutable configuration. Only
then can the output metadata reader be touched. The existing bounded protocol
reader checks canonical integrity and then exact episode/publication association.
`VisualEpisodeOutputBinding` keeps physical replay and output metadata as separate
scope: its output digest still needs raw hash validation and actual model rerun.
It exposes no backend/device/actuator/transport capability or renewed freshness.
The new SDK Output error preserves the full metadata and original I/O cause chain.
A recorded safe Stop remains a terminated task even after perception rerun.

## Actual integration and negative evidence

The native producer now creates a one-slot public recorder and records actual
publication/output digest before control begins. After save/sync/close/reopen of
physical/source/calibration archives, the recorder seals against newly selected
physical evidence and supplies the existing output metadata writer. The consumer
now invokes the public SDK replay-first reader on the freshly reopened output
file, then the existing ONNX raw-output reader and actual native bit comparison.
Complete raw input lookup, native known-answer gate and full projection comparison
remain unchanged. All 26 native Agent tests and 26 file/native joins pass in
`/tmp/kinetra-sdk-output-current-native.log` before the final helper extraction.

Each actual sealed scenario now additionally tests foreign runtime/generation/
calibration owner and changed independent preparer profile, requiring zero output
reader position before rejection. Correctly sealed but foreign output metadata
fails exact episode binding after joint replay. Corrupted metadata preserves the
nested Output error; an actual failing reader preserves metadata and original I/O
sources after valid joint replay.

Producer tests cover zero/over-64 rejection, valid inclusive maximum allocation,
empty refusal, idempotent repeat, invalid-profile atomicity, conflicting digest
loss, unique-inference capacity loss, missing output and extra valid publication
absent from the selected episode. Loss stays latched even when the original
physical archive contains only the retained prefix. Successfully sealed output
set iteration/count is checked. These tests execute against actual native saved
Completed and Terminal scenarios, never a synthetic physical success claim.

Required markers in final native qualification:

    native_sdk_output_binding=true identity_profile_before_io=true nested_output_error=true
    native_output_recorder=true bounded=true duplicate_idempotent=true conflict_capacity_latch_loss=true missing_output_rejected=true

## Architecture and limitations

Only existing Agent frame/root/native test files change. The public adapter keeps
its existing inward core/protocol/runtime dependencies; no ONNX production edge,
crate, module, schema, live message or directory is added. Constructor allocation,
sealing, disk and native work stay outside control; no synchronous model/network
wait enters actuator execution. The frame module already owns public message and
offline artifact adaptation. This addition is a bounded metadata adapter that
reuses core validation/protocol association/runtime replay, with no copied physical
or model business rule. Its size was reviewed; no unapproved module split is made.
An oversized test helper was factored into an ordinary fixture function in the
same existing test file, without suppressing Clippy. Full focused workspace Clippy
passes in `/tmp/kinetra-sdk-output-frozen-clippy.log`.

This makes producer/consumer hooks concrete public library code. It does not yet
wire visual inference and storage into the executable worker's production service,
record every input/capture time/unpublished inference, provide multi-model disk
retention/eviction or a user-facing native rerun command, or qualify real cameras/
hardware. Separate CLI and host replay dependency proposals remain pending.
The original full vision goal remains active.


## Final frozen-source qualification

Final macOS gates all pass: exact current archive example build, format check,
workspace all-target check, Clippy with denied warnings, workspace all-target
tests, pinned protocol generation and architecture metadata. Linux uses pinned
image, read-only source/registry/native mounts, locked/offline Cargo, no network,
private IPC and no device/privilege/port grant. Each full suite passes **1,572
distinct tests / 37 groups / zero ignored**; existing native tests gained meaningful
new SDK/recording checks rather than adding a duplicate test count.

Linux additionally passes 26 native Agent tests with **26 actual SDK binding,
producer recorder and full-output native joins**, all 12 native vision tests and
47-event Verified/stationary/Clean/reaped bootstrap. No unrelated process stress
repetitions are added for unchanged process code. Evidence prefixes:

- `/tmp/kinetra-sdk-output-recording-qualified-mac-driver.log`
- `/tmp/kinetra-sdk-output-recording-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-sdk-output-recording-qualified-linux-driver.log`
- `/tmp/kinetra-sdk-output-recording-qualified-linux-{check,test,native-agent,native-vision,native}.log`
- `/tmp/kinetra-sdk-output-recording-qualified-{mac,linux}-source-manifest.json`

All 510 independently inventoried input hashes match; current sources are rehashed
after both drivers finish. Three existing source files change from the preceding
checkpoint. Exact owned container `337d589c298f547d93ae0ed6dc711c3f73f1cbcf39cd6af765ca4b092d0d847d` was
stopped, removed and independently confirmed absent. Source remains unchanged.
The original full vision goal remains active at approximately 62% engineering
coverage; public recording hooks are not a substitute for the still-unimplemented
production visual worker/storage service, input journal or physical-device scope.
