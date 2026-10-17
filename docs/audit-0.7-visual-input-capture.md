# Persisted visual input retention time

Date: 2026-10-03. The original full vision goal remains active. This checkpoint
closes a concrete accepted-publication replay gap: retained input files formerly
required the consumer to supply the historical retention timestamp independently
of the files and episode. It does not implement a production input journal.

## Evidence boundary

The existing protocol visual evidence module now exports VisualInputCaptureArchive,
VisualInputCaptureError and MAX_VISUAL_INPUT_CAPTURE_BYTES (512). The independently
versioned VisualInputCapture Protobuf message stores outer runtime/generation/
physical episode/execution identity, the complete canonical publication SHA-256
and original input-retention timestamp. No image or tensor bytes, arbitrary paths,
authority, device handle or mutable state enter the message.

Publication hashing covers the complete existing typed witness, including original
request and field order, image and prepared tensor references/digests, model and
inference identities, calibration, output interpretation, selection and completion/
publication times. It is not a hash of only convenient coordinates or raw image
bytes. The new record remains untrusted metadata: a coherent digest cannot prove
authenticity, historical clock accuracy, physical outcome or actual model execution.

Construction requires the publication to occur in selected physical evidence.
validate_episode checks all four outer identities before matching the complete
publication digest, then validates retention time. validate_publication rejects
substitution before comparing times. Retention must be at or after original model
request and preparation, and at or before original native completion, all in the
same domain. The existing typed publication already requires input freshness
through publication; no deadline is extended. Camera acquisition time remains the
unchanged observed_at in the original input metadata. captured_at describes byte
retention, not a new sensor observation or proof of physical camera acquisition.

Decode validates a bounded canonical integrity-checked sealed Protobuf envelope,
version, nonzero identities, complete digest and typed timestamp. Selected-episode/
profile/source/physical checks remain explicit subsequent obligations; structural
read does not validate a retention interval against an absent publication.
Reads consume at most 513 bytes before bounds rejection. Write/flush preserves
original errors; caller owns exclusive file creation, sync/close and partial-file
cleanup. Encoding and archive matching allocate bounded metadata outside control.

## Actual native archive/raw join

All 26 existing native visual episode consumers now export original immutable
OnnxVisionRecording.captured_at into a new capture file, sync and close it, reopen
it, validate exact physical identity/publication and use its decoded timestamp to
restore original digest-named image/tensor files. Consumers no longer supply the
fixture retention timestamp directly to the reopen adapter. Their independently
configured SDK joint replay still runs first. The unchanged actual native rerun
compares all 4,096 output bit patterns and complete projection against the original
publication, while preserving original request field order/source/version/time/TTL.

Each capture join rejects a foreign physical runtime, coherently reordered
publication fields, pre-request retention, post-completion retention and a foreign
clock. Only fixture-owned files are created or removed. These remain controlled
synthetic-image/simulation episodes with actual CPU inference, not camera-domain
or production-worker qualification.

Three new protocol behavior tests cover historical time/publication substitution,
version/missing fields/identities/digest, corrupted integrity, unknown envelope and
body fields, duplicate body version with a recomputed SHA, bounded endless input,
writer/flush/reader causes and canonical streaming roundtrip.

Required marker, 26 times in each final native Agent log:

    native_visual_input_capture=true saved_closed_reopened=true historical_time_preserved=true identity_publication_time_rejected=true

## Architecture review and qualification

Six existing implementation inputs change: episode.proto, generated episode DTO,
protocol root exports/schema SHA, existing vision evidence codec/tests and existing
Agent native visual tests. No dependency, crate, module tree, device, runtime policy
or live control version change is made. The message is a separate version-1 offline
format, not an extension that fabricates timestamps for old records. The pinned
schema SHA and all generated DTO checks are updated together.

The vision evidence module grows from 866 to 1,106 lines, triggering a boundary
review under Rust coding rules. It still owns typed visual wire conversion and
bounded offline evidence formats; the new format reuses existing canonical
publication conversion and core time comparisons. It introduces no runtime
orchestration, file service, sensor storage or outward dependency. No new split or
module tree is justified/created as a workaround for the pending worker proposal.
The existing protocol test file remains within the same behavior-fixture boundary.
No Clippy suppression or unsafe Rust is added.

Final Mac gates pass: exact archive example build, fmt check, workspace/all-targets
check, Clippy with denied warnings, workspace/all-targets tests, pinned libprotoc
35.1 generation and architecture metadata. Linux full locked/offline workspace
check/test/build and native suites pass in the pinned image with read-only source,
registry and native mounts, no network, private IPC and no hardware/privilege/ports.
Each platform passes **1,575 distinct tests / 37 groups / zero ignored**. Both
separate final native Agent runs pass all 26 tests and prove 26 capture/raw/native
joins. Linux also passes 12 native vision tests and the existing 47-event motion
bootstrap with Verified/stationary/Clean/reaped; this is not a visual worker.

All 510 independently inventoried source hashes match between platforms and the
rehash after both drivers finish. Exact owned container
`840c17c6a7c91459c0f25e377868dfa64984d380a46263a9fba1937d0cc0a20a`
was stopped, removed and independently confirmed absent. Evidence:

- `/tmp/kinetra-input-capture-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-input-capture-qualified-{mac,linux}-native-agent.log`
- `/tmp/kinetra-input-capture-qualified-linux-{example-build,check,test,build,native-vision,native}.log`
- `/tmp/kinetra-input-capture-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-input-capture-qualified-verification.json`

An initial generator rebuild could not compile before the new DTO existed; the
previously built generator regenerated it with the pinned compiler, then the final
fresh rebuild verified every committed DTO. Local Clippy found documentation and
fixture declaration-order issues; both were repaired before final qualification.
Failed drafts are not counted as passed gates.

## Remaining full vision

This records retention evidence for accepted publications exported after an episode.
It does not durably journal every capture before inference, retain unpublished or
failed inference inputs, qualify storage-worker pressure, authenticate timestamps,
or add input-capture checking/native rerun to the user-facing command. Existing
old raw files without a capture record still require explicitly supplied historical
metadata; none is synthesized. Production visual worker integration, multi-model
retention, real camera/field calibration, physical safety and the complete original
scope remain open. Engineering estimate remains approximately 62%; test counts
are not the progress percentage. Pending architecture/dependency proposals and
historical independent process failures are not closed by this checkpoint.
