# Calibration acceptance event checkpoint — 2026-10-03

The prior goal turn established the bounded independent acceptance domain contract.
This turn advances its recordable representation within the approved existing
core vision/event and protocol boundaries. The original complete 27-section vision
remains the active objective; independent runtime acceptance history is not yet
claimed complete.

## Typed event and exact wire contract

CalibrationAcceptanceRecorded is a domain execution event carrying the immutable
owner acceptance or explicit invalidation. The ordinary event envelope preserves
event, episode, execution and sequence identifiers and recording time; evidence
time is the original acceptance time. Nested metadata retains independent owner
source/revision, the original acceptance clock/time, and either the full validated
calibration configuration or a named invalidation reason. No sensor bytes, device
handle or authority are introduced.

Private control protocol 1.39 assigns unused event tag 69. The new Protobuf oneof
requires exactly one typed change. Existing calibration conversion preserves its
identity, producer, version, original validity, frames, image schema, correction
configuration, region and full matrix. Decode validates both the calibration and
acceptance domain constructor. Missing change/owner/revision/time, zero or unknown
invalidation reason, invalid geometry or acceptance at the exclusive expiry fail.
The new event does not turn receipt metadata into owner authentication or physical
calibration accuracy proof. Core/protocol dependencies and package metadata remain
unchanged. Four DTOs were regenerated with pinned libprotoc 35.1 and subsequently
verified byte-for-byte; only the control DTO changed in the final source inventory.
The reviewed control schema SHA-256 was updated with the minor-version change.

Current sealed version-2 envelopes and version-4 incremental streams preserve the
new event. Sealed version 1 explicitly rejects it, and read-only version-3 stream
recovery rejects it even when checksums are recomputed under a forged old version.
Strict live header matching rejects the preceding private minor. No legacy
acceptance, inference or physical state is fabricated during old-record recovery.

## Behavioral evidence and qualification

Two new protocol tests roundtrip exact accepted configuration, original time and
all three invalidation reasons and reject seven malformed/substituted claims.
One new archive test reopens the exact synthetic event and refuses a resealed
legacy label. The existing forged-legacy incremental test now also includes this
calibration event, proving current-prefix recovery and old-version rejection.
These are structural transport/envelope tests, not actual owner emission or causal
physical replay evidence.

Current macOS fmt, workspace/all-targets check, Clippy with warnings denied, tests,
pinned generation and architecture metadata passed. Linux locked/offline full
check/tests passed. Each platform passed 1,534 distinct tests in 37 groups, zero
ignored, with native ONNX enabled. Metadata validates 12 crates. Linux separately
passed 12 native visual Agent and 11 native vision tests. Independent native
bootstrap/archive produced 47 events, Verified, stationary simulation feedback,
Clean exit and a reaped child. These native checks exercise existing motion/source
behavior; they do not prove runtime use of the new acceptance event.

The final 510-input source/schema/model/training manifest independently matches
current source. Full logs are retained at /tmp/kinetra-calibration-event-qualified-*.
The exact owned Linux qualification container was stopped, removed and independently
confirmed absent. No extra stress repetition group was run for this representation
change. Prior intermittent Profile, native cleanup and handshake-timeout findings
remain open; preceding repetition evidence is historical.

## Remaining acceptance integration and full goal

The runtime accept_visual_calibration setter still does not emit these transitions
or atomically record them before changing current acceptance. The World-only source
archive does not yet admit calibration transitions, and independent replay does
not yet bind motion check.current snapshots to an accepted owner timeline. Actual
native admission/command/final checks therefore still qualify the previous snapshot
contract. The next work must record initial acceptance and explicit invalidation,
retain a trusted independent source envelope and reject missing, substituted,
late or rolled-back acceptance on actual motion replay. Recording failure must
preserve Stop availability without applying an unrecorded calibration update.

Raw image retention/rerun, camera and field calibration, physical-device safety,
production communications, SDK/deployment and the remaining original vision remain
incomplete. The engineering estimate stays approximately 62%, not a test-count
percentage. Current qualification is software/simulation and makes no certified
physical-safety or hard-real-time claim. Full goal active.
