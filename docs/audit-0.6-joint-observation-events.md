# Typed joint observation evidence in the existing Episode protocol

Date: 2026-09-11.

The existing `ExecutionEventPayload` now includes `JointObserved` carrying a
complete compact `JointState`: device, acquisition time, signed angle, signed
angular velocity, signed electrical current, state source, version and exclusive
validity. Event evidence time remains acquisition time rather than recording time.
Current is not converted to torque, and no actuator command is introduced.

The fixed-capacity recorder retains this payload using its existing envelope and
sequence/loss contract. Generic causal replay accepts the observation only in its
acknowledged phase, for the bound device and no earlier than acknowledgement.
Deferred observation evidence keeps the same timestamp treatment as existing
motion/gripper observations. This generic phase check does not recompute joint
policy, target, stopping or safety conclusions; full joint replay remains open.

Private protocol 1.5 adds control oneof tag 45 and validates the decoded state via
the existing finite joint quantity and state-validity constructors. Invalid numeric
values, malformed source IDs, missing timestamps and empty validity are rejected.
The exact-match frame header rejects 1.4 live peers before body acceptance, so
peers unable to retain joint evidence cannot silently accept new execution data.
The control schema fingerprint was recomputed for the reviewed schema bytes.

The pinned macOS ARM protoc 35.1 archive was downloaded and verified against the
repository SHA-256 manifest (`193289af0470c6a1aada357d4fba0bbf8d78bfaac8b5e42ca30af2ef75583de2`).
Generated DTOs were regenerated mechanically and verified byte-for-byte using
the repository's pinned generator; they were not hand-edited.

Behavioral coverage includes actual Protobuf byte roundtrip of signed quantities
and lineage, seven malformed payload mutations, old live-peer rejection and
bounded recorded observations fed into the generic replay observation phase with
wrong-device/pre-ACK mutations. The phase test intentionally does not claim a
complete joint event history. Automatic stage emission, typed joint intent/action
evidence, success/cancellation/failure history reconstruction and physical hardware
qualification remain incomplete.

Final qualification passed: formatting, workspace all-target check, Clippy with
warnings denied, 12-crate architecture metadata, pinned DTO regeneration and
1013 tests in 28 groups. The initial legacy-peer test used incorrect little-endian
mutation bytes; it was corrected to the existing big-endian header contract before
the final full run. Both native-library variables selected the qualified ONNX
Runtime 1.23.2 dylib; no `skipped:` diagnostics occur in the uncaptured final log
`/tmp/kinetra-joint-observation-events-final-tests.log`. All 39 supervised-process
cases passed. Excluded native workspaces and physical hardware were not qualified.
