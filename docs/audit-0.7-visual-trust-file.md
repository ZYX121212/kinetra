# Independent visual replay configuration file — 2026-10-03

The previous turn completed SDK joint replay and repaired delayed transport
pressure replacing an already dispatched local Stop. This is concrete progress
within the original full 27-section goal. This checkpoint adds independently
reviewed configuration persistence without changing CLI dependencies.

## Complete standalone configuration

The independently versioned VisualReplayTrust Protobuf message lives in the
existing offline episode schema. It is separate from every episode archive and
has no control or public Agent message kind. Version 1 includes expected runtime,
generation, calibration owner, control frame, minimum confidence, four explicitly
present physical verification tolerances, complete ModelDescriptor, all optional
CPU/memory/execution resource registrations, visual entity/producers/field roles
and exact PlanarImageCalibration. Model identity/revision/artifact/backend/policy,
input/output bounds, contract revision, inference latency, CPU/memory/target,
resource generations/units and fallback are preserved. Calibration includes its
original source/version/time interval, frames, dimensions, rectification digest,
region and homography; time is never refreshed. No bulk sensor payload is stored.

The existing protocol vision adapter exposes VisualReplayTrustData and named
codec errors. It checks the fixed 8 KiB input bound before DTO decoding and reads
at most 8 KiB plus one oversize probe. Canonical re-encoding rejects unknown and
duplicate fields, unsupported versions and wrong wire forms. Missing numeric
limits do not silently become zero. Core constructors revalidate nested model,
resource, calibration and confidence contracts. Unrepresentable u128-nanosecond
model latency is rejected before writing the u64 wire field. I/O errors retain
Error::source; write_all/flush claims neither atomicity nor durability.

Protocol decoding alone supplies data, not trust or a validated physical profile.
The Agent SDK's immutable VisualEpisodeTrust constructs its identity-bound reader
and replay profile only after required identities/resource IDs/artifact digest,
distinct image/calibration roles, calibration/control frame agreement and typed
MotionVerificationConfig limits are validated. Nonfinite/negative tolerances fail;
explicit zero tolerances remain valid. Configuration validation occurs before
archive reading; neither values nor expected identity are recovered from the
archive being validated. Bytes do not authenticate their source. The composition
owner must supply them from an independently reviewed location.

The public SDK offers new/decode/read_from/write_to and immutable reader/profile
access. It owns no device, socket, authentication, model backend or execution
capability. Its errors preserve named codec/verifier sources. No dependency,
crate, directory or module boundary changed; private control remains unchanged.
The offline schema SHA is updated and committed DTOs regenerated using the
reviewed pinned compiler. The protocol vision adapter remains 664 lines; the
SDK frame adapter's 1,147 lines were reviewed against the Rust skill size signal.
Its responsibility remains bounded input/configuration adaptation to existing
core/runtime validation. Domain replay/safety does not move into the adapter,
and no unapproved module split is performed merely to meet a line count.

## Behavioral evidence

Four protocol tests independently cover complete model/resource/calibration/time
preservation, explicit zero presence, every omitted limit, unsupported versions,
invalid confidence/revision/thread count/latency/resource units/digest/matrix,
missing model/calibration, unknown/duplicate/wrong-wire/truncated bytes, exact
bounded read consumption and read/write/flush failures. They also reject a domain
latency too large for the wire representation. One nonnative SDK test rejects
invalid finite ranges, owner/producer identities, duplicate roles, mismatched
frame and oversized files with retained nested errors.

A new native test decodes separately supplied valid configuration and verifies
actual native motion; independently valid foreign generation/owner/calibration
configuration cannot validate the same artifact. All existing native saved-motion
consumers now create_new/write/sync/close/reopen a separate trusted config before
reading their saved three-stream episode. Reviewed fixture configuration remains
independent of the archive; the exact same runtime joint validator handles
success, expiry, changed sources, withdrawal and recorded Stop. Checksums or
structural reads are never used as a physical success claim. Raw sensor/model
rerun and optional deployment attribution retain separate contracts.

## Final qualification and remaining goal

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied,
tests, pinned DTO generation and metadata pass. Linux locked/offline full check,
tests and build pass. Each platform passes 1,558 distinct tests in 37 groups,
zero ignored, with native ONNX enabled. Linux separately passes 24 visual Agent
and 11 native vision tests. Independent bootstrap/archive again reports 47 events,
Verified, stationary simulation feedback, Clean exit and a reaped child.

Generation verifies all committed DTOs byte-for-byte with libprotoc 35.1; metadata
validates 12 crates. All 510 source/schema/model/training inputs independently
match /tmp/kinetra-visual-trust-qualified-linux-source-manifest.json. Exactly eight
source files changed from the preceding Stop checkpoint: three Agent files and
protocol offline schema, generated episode DTO, exports/schema SHA, vision codec
and existing vision tests. Other generated DTOs and all dependencies are unchanged.
Logs remain under /tmp/kinetra-visual-trust-qualified-*.
The exact owned Linux container
192547f6cb8bfc64927aa4f20db83abb94ec7f6ad5aa149695e84bdd7f661887 was
stopped, removed and independently confirmed absent. No new process stress loops
were run for these codec changes; the preceding ten-round process result remains
historical evidence on its source rather than new stress qualification.
Main CLI routing remains proposed in proposal-0.7-cli-visual-archive.md with no
CLI-to-Agent dependency change applied. Host-clock supervisor replay remains a
separate dependency proposal. Raw sensor retention/rerun, physical camera/field
calibration, hardware and certified safety acceptance, communications/deployment,
and the rest of the original vision remain unfinished. Prior independent
reliability findings are not erased. Evidence remains software/native inference
and simulation. Overall engineering estimate remains approximately 62%; the full
persistent goal stays active.
