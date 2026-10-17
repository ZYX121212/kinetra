# Preserve typed joint command and dispatch-window evidence

Date: 2026-09-11.

`JointCommandEvidence` retains the exact signed velocity or explicit Stop,
immutable permit-use evidence, and exclusive physical-dispatch deadline. Its
constructor rejects foreign clocks, empty windows, and deadlines beyond permit
expiry. This is copyable evidence, not a dispatch token or proof of a write.

`JointCommandFlight` now retains this record directly after successful bounded
submission. Its deadline is the minimum of the trusted admission cutoff and
permit expiry. The device receives that same cutoff; later failures do not change
the original record. Submission time, physical acknowledgement and verification
remain separate evidence. No queues, dependencies or device handles were added.

`JointCommandPrepared` binds the record to the execution-event envelope. Private
protocol 1.7 adds tag 47 and an explicit velocity/Stop oneof: zero velocity remains
distinct from Stop, and a missing action is invalid. The decoder validates finite
velocity, required permit evidence and deadline, clock/order containment, and
outer execution identity. The schema fingerprint and pinned protoc 35.1 DTOs
were regenerated; byte-for-byte regeneration checks passed.

Behavior tests roundtrip Stop, zero and signed velocity through Protobuf bytes,
reject seven malformed wire cases, and reject invalid domain windows. A simulated
owner test uses a shorter permit than the session/holding window and confirms
that the retained cutoff is exact, an attempted write at expiry fails, no motion
occurs, and the original command evidence survives the failure.

Automatic event emission and complete joint causal/outcome replay remain open.
The subsequent [causal replay update](audit-0.6-joint-command-replay.md) accepts
this event with strict permit-use and dispatch-window checks. It does not infer
a verified joint outcome. These records alone do
not recompute command safety or establish a physical braking envelope. Physical
hardware and excluded native workspaces remain unqualified.

Qualification: workspace all-target formatting/check/Clippy (warnings denied),
12-crate architecture metadata, pinned DTO verification, and 1018 tests in 28
groups passed, with zero failures or ignored tests. Both native-library variables
selected qualified ONNX Runtime 1.23.2; the log contains no `skipped:` diagnostics.
All 39 supervised-process cases passed. Log:
`/tmp/kinetra-joint-command-events-tests.log`.
