# Retain independent primary and reserved-Stop preparation evidence

Date: 2026-09-11.

`PreparedJointExecution::evidence` now exposes immutable preparation evidence
without consuming either unique dispatch token. The record retains the revalidated
Skill request, accepted authority evaluation, exact state, preparation timestamp,
safety configuration, verifier, Stop budget, primary command and reserved Stop.
Each command includes its own consumed permit-use evidence and dispatch cutoff.
The Stop remains visibly preauthorized before any later submission.

`JointExecution::preparation` preserves the same record after primary admission.
The request is read from that record rather than duplicated in the prepared and
running facades. Normal arrival or cancellation does not rewrite it. The active
flights still independently retain submission time, completions and verification.
A reserved command is not represented as a submitted command or physical write.
The retained record carries no actuator handle or reusable authorization token.

The behavioral test uses actual Skill preparation, safety/policy evaluation and
SimJoint execution. It recomputes the policy candidate from retained state and
configuration, checks all exposed context and both distinct single-use permits,
then exercises both normal-arrival and cancellation Stop submission. The Stop
flight must preserve exactly the independently reserved command evidence. The
original state and preparation time remain unchanged.

This supplies the evidence needed by a future automatic recorder without
fabricating authority at arrival time. Automatic event emission and replay of the
complete preauthorized two-command path remain open. No new dependency, protocol
schema, crate or dynamic control-path storage was added. The protocol fingerprint
comment was corrected to the already active version 1.7; bytes did not change.
Physical hardware remains unqualified.

Qualification: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, and 1022 tests in 28 groups passed.
There were no failed/ignored tests or native skip diagnostics. Both native-library
variables selected qualified ONNX Runtime 1.23.2. All 39 supervised-process tests
passed. Log: `/tmp/kinetra-joint-preparation-evidence-tests.log`.
