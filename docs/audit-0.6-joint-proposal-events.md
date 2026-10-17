# Preserve typed joint Skill intent in the existing event protocol

Date: 2026-09-11.

`JointIntentProposed` now retains the complete core `IntentProposal<JointIntent>`
in the existing execution-event envelope. Invocation, execution, intent, Skill
revision, principal, session, capability evidence, proposal time and deadline stay
bound to the explicit angle target. Envelope construction checks the proposal's
execution identity and uses proposal time as the event's evidence time.

Private protocol 1.6 adds oneof tag 46. The target scalar is explicitly optional
on the wire and required by the domain decoder: an omitted field cannot silently
become a zero-angle intent. Nonfinite targets and malformed semantic identity or
timing are rejected through the existing SkillContext/proposal constructors.
Negative, zero and positive targets roundtrip through actual Protobuf bytes.
The exact-match live header rejects peers lacking this event version; the control
schema fingerprint and pinned generated DTOs were updated and verified.

Generic causal replay reuses the same identity/capability/deadline validation for
joint and motion proposals, retaining the typed joint target in semantic context.
It rejects invocation, Skill, intent or capability substitution against prior
events. Observation phases also reject mixing a joint proposal with non-joint
observations, or a motion proposal with joint observations. This binds the domain
of feedback without claiming full physical-outcome reconstruction.

Tests cover signed/explicit-zero roundtrips, seven invalid wire mutations,
semantic identity substitution and observation-domain substitution. Prefix and
phase tests are intentionally scoped: they do not reconstruct joint policy output,
finite dispatch windows, automatic Stop or final target verification. Automatic
event emission, typed joint command evidence and complete outcome replay remain
open, as does physical hardware qualification. The new wire type is execution
evidence, not a public Agent actuator command.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, pinned DTO regeneration and 1016 tests in
28 groups. Both native-library variables selected the qualified ONNX Runtime
1.23.2 dylib; no `skipped:` diagnostics occur in the uncaptured log
`/tmp/kinetra-joint-proposal-events-tests.log`. All 39 supervised-process cases
passed. Excluded native workspaces and physical hardware were not qualified.
