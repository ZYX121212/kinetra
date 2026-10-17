# World-bound motion through Skill, safety and replay

Status: explicitly approved by the project owner on 2026-10-02; implementation in progress.
Date: 2026-10-02.

## Concrete problem and intended behavior

An Agent can read a versioned World entity through the existing bounded public
state protocol. Today it can invoke only coordinate-based `MotionMoveTo` or a
gripper operation. Converting the entity to a `PlanarPose` removes its scene
revision, source, version, confidence, geometry and exclusive validity.
`WorldEntityCatalog::validate_selection` can reject substituted/stale evidence,
but the motion executor does not retain or reevaluate it. World publication
records compact provenance without geometry; those events cannot reconstruct
a navigation decision.

The new behavior is a distinct discoverable `world_move_to` Skill: choose a
point Landmark from a World read, submit that exact selection, and preserve it
through Intent, authority, intent safety, command safety, outcome and replay.
The first local simulation fixture must reject a changed or expired selection
before any new movement command and use the existing bounded stop/verification
path if already active. It must not report success without observed arrival.
Coordinate `move_to` remains available with its existing explicit semantics.
This navigation slice does not implement grasping, collision avoidance or the
actual camera adapter; those remain original product requirements.

## Current sources reviewed

- `crates/kinetra-core/src/world.rs`: typed entity geometry, provenance and scene revision.
- `crates/kinetra-core/src/motion.rs`: Stop / coordinate MoveTo intent.
- `crates/kinetra-runtime/src/world_entities.rs`: bounded catalog, immutable selection revalidation and model-bound publication.
- `crates/kinetra-runtime/src/semantic/motion.rs`: coordinate invocation/proposal bridge.
- `crates/kinetra-runtime/src/semantic/agent.rs`: local bounded admission and typed retained request.
- `crates/kinetra-runtime/src/orchestration/contract.rs`: motion request contains no World dependency.
- `crates/kinetra-runtime/src/orchestration.rs`: semantic prefix and trusted admission.
- `crates/kinetra-runtime/src/orchestration/supervisor.rs`: bounded watchdog/fallback cadence.
- `crates/kinetra-core/src/event.rs`: current World publication omits geometry.
- `crates/kinetra-runtime/src/replay.rs`: semantic and command causal state machine.
- `crates/kinetra-protocol/proto/kinetra/agent/v1/agent.proto`: World reads and coordinate-only motion arguments.
- `crates/kinetra-protocol/src/episode_stream.rs`: strict stream version 3 and bounded records.

## Boundary decision and target structure

No new crate or dependency is proposed. Existing dependency metadata remains
unchanged. Three narrowly scoped modules are proposed because there are actual
API/ownership/test boundaries, rather than one module per conceptual noun:

| Proposed module | Responsibility | Dependencies / caller |
| --- | --- | --- |
| `runtime/src/semantic/world_motion.rs` | World invocation, distinct skill metadata and bridge retaining exact selection | Core contracts and existing capability registry; local Agent calls it |
| `runtime/src/orchestration/world_motion.rs` | Owner-local World precondition evaluation, command gating and bounded failure settlement | Existing runtime motion executor; never sensor/model/transport APIs |
| `runtime/src/replay/world_motion.rs` | Replay validation of selection, local revision checks and geometry-to-intent causality | Existing replay machine; no device, inference or transport |

Declare these through existing module parents and expose only the required
public contracts. Keep current coordinate/gripper/joint responsibilities where
they are; do not move large files or introduce a generic workflow engine.
Core domain types are added within existing `world.rs` / `motion.rs` / `event.rs`.
Protocol conversion is extended in existing Agent/control/episode modules.
Simulation fixtures are added to existing integration-test locations.

## Immutable domain evidence

`WorldEntitySelection` owns exactly one complete `WorldEntityRecord` plus the
scene revision returned by the read. Private fields and typed accessors preserve
that association. Construction validates internal values/timing, but cannot
prove that an untrusted Agent's copy came from the catalog. Runtime always
compares it with owner-retained current evidence.

A distinct typed World motion intent retains this selection; it is never
converted into an ordinary unbound intent as a public escape route. Point pose
is derived inside the trusted bridge from the exact selected geometry. First
profile accepts only Point + Landmark, with a configured finite confidence
threshold and exact registered control frame. Box, Human, Object, Unknown,
foreign frame and inadequate confidence return named errors. No implicit
transform, map projection, heading substitution or target coordinate supplied
by the caller is permitted. An authority grant remains independently required.

The new request keeps selection evidence after the Skill prefix. Execution,
intent, invocation, session, principal, capability and device scope retain their
existing trusted derivation; the Agent receives only invocation/receipt handles.
Its deadline cannot exceed selection or capability validity. State observation,
payload deadlines and acquisition time are never refreshed by invocation.

## Owner-local World projection and command ordering

The control path must not lock or synchronously query a perception service.
The composition owner supplies a bounded immutable local projection containing
current scene revision and the exact selected entity, or explicit absence.
The owner is responsible for consuming already available accepted publications
before evaluating a normal command; it never waits for a new publication.

For the first single-process simulation composition, this projection is obtained
from the existing local catalog owned by the same composition and passed by
value at each decision. It contains no bulk bytes or full scene clone. Cross-
process propagation, subscription queues and scene synchronization are separate
adapter work and must not be implied by this fixture.

Evaluation order:

1. Existing session/capability/resource/authority admission remains in force.
2. Before permit activation, check exact scene revision, complete record equality,
   observation-clock validity, confidence/class/geometry and control-frame match.
3. Before each non-stop command, recheck the retained selection against the
   current owner-local projection and decision instant; then apply existing
   policy output and command-safety gates. Record the check before dispatch.
4. Scene mismatch, absent/replaced entity, expiry or incoherent evidence prevents
   a new movement command. After activation, execute the existing controlled-
   stop settlement path; Stop itself must remain possible without fresh World.
5. Verified success requires current selection at final outcome assessment plus
   the existing observed-pose/settled-motion verification. Invalidation that
   races final arrival cannot be silently reported as successful World motion.

Scene revision is deliberately exact, including unrelated accepted changes.
This is conservative: such updates invalidate active World motion. No automatic
replan, retry, refresh, new authority or switch to coordinate motion occurs.
A future relaxed selection policy requires its own explicit contract.

All work is bounded by configured catalog capacity or one selected record.
No new heap growth, network, inference, blocking channel or service call is
allowed on the control decision/dispatch path. This local check does not prove
collision freedom, prevent changes after dispatch, establish clock synchronization,
or replace hardware limits and emergency stops.

## Episode and replay contract

Add bounded evidence for the exact selection and its point-derived target,
associated with existing execution/intent/invocation identities. Record each
precondition evaluation with current scene revision, current selected entity or
explicit absence, evaluated time and typed decision/reason. Complete selected
entity geometry is small domain evidence, not copied sensor payload.

The recorder must reserve/validate each required evidence batch before the
corresponding irreversible dispatch. Capacity exhaustion must not leave a
movement command without its World check; critical loss follows the existing
fail-closed recording path. No new event silently substitutes missing evidence.

Replay validates selection identity, exact target derivation and frame, expiry,
clock, revision, check ordering and failure/stop/verification settlement.
A movement command without a fresh matching check, altered geometry with the
same provenance, extended validity, altered scene revision or a false Verified
outcome must be rejected. Replay establishes consistency of recorded owner
observations, not authenticity or the whole unrecorded physical scene.

New wire fields/event variants require a reviewed protocol revision and updated
canonical encoding fixtures. Existing numeric tags must never be reused. Strict
archive/stream readers must reject unsupported versions rather than interpret
World evidence as ordinary motion. Define and test an explicit legacy read-only
policy before changing the current strict stream version 3; no silent rewrite
or synthesized World check for old records.

## Public Agent protocol

Add a distinct bounded invocation oneof containing scene revision and exactly
one complete WorldEntity selection. Reuse validated entity/geometry conversion
rules from World reads. Enforce identifier width, finite numbers, clock windows,
class/confidence bounds and request/body size before semantic admission.
Malformed, repeated, stale-session and unsupported-version inputs must not
consume authority or create a partially admitted invocation.

Discovery exposes the distinct World skill and its supported profile; remote
Agent code receives no device ID, permit, catalog mutator or actuator handle.
Keep socket/authentication outside `kinetra-agent`. Negotiate or reject the new
protocol feature explicitly; a peer lacking it cannot receive coordinate-motion
semantics as a fallback for a World request.

## Implementation sequence and acceptance gates

1. Domain selection + World intent, immutable binding and typed errors; public
   API documentation and positive/negative behavioral tests.
2. Semantic skill/bridge + local Agent request retaining evidence; exact identity
   and deadline constraints, no coordinate escape from World requests.
3. Owner-local projection and checks at admission, each command and verification;
   controlled-stop behavior remains independent of World availability.
4. Recorder/wire/replay evidence and version policy; capacity/ordering/substitution
   tests are required before publishing a successful execution interface.
5. End-to-end simulated integration: model-bound World publication -> framed
   session read -> framed World invocation -> Skill -> authority -> intent safety
   -> policy -> command safety -> sole simulated device -> observation -> receipt
   -> serialized Episode -> causal replay. The model result may initially be the
   existing synthetic perception fixture, explicitly labeled; completion of the
   actual native camera/model demonstration remains a separate original gate.

Acceptance cases include valid observed arrival, rejection before any movement
for mismatched revision/source/version/geometry/frame/clock, exclusive expiry
at admission and after queuing, invalidation between commands and at final
verification, absence, lower confidence/class mismatch, recorder exhaustion,
Agent disconnect and independent watchdog fallback. Fault cases must assert
actual simulated dispatch count/outcome and replay rejection, not only an error
string. A native camera detector and physical drive are not created or commanded
under this proposal.

Run required workspace/all-targets format/check/Clippy/tests and metadata checks.
Run Linux affected packages and the full supervised simulation regression for
changes reaching owner composition. Record fixture scope; no hard-real-time or
physical hardware qualification claim follows from these runs.

## Approval scope

Approval authorizes the three modules and the coordinated core/runtime/Agent/
protocol/replay/simulation changes above, without new dependencies or crates.
It does not authorize physical torque, deployment/publication, a new transport,
or the pending supervised host replay dependency proposal. Until approved,
retain this as a reviewable plan; do not create its modules or change semantics.


Approval record: the project owner replied “认可，按方案实施” after the
World-bound motion approval request. This authorizes this proposal only; the
supervised host replay dependency proposal remains pending.

## Implementation dependency review: the real framed simulation fixture

The original no-new-dependency estimate above is superseded only for the approved
end-to-end test composition. `kinetra-agent` uses the existing workspace
`kinetra-sim` as a **dev-dependency**, added with `cargo add`, to exercise its actual
`SimMobileBase` behind the public frame/service/retained-request handoff. The
machine-readable allowed-test dependency declaration is updated in the same
review and checked against Cargo metadata. Production dependency direction and
ownership are unchanged: Agent production code depends on core, protocol and
runtime contracts and implements no device or actuator. No new crate, external
package, native vendor/transport dependency, module tree or product boundary is
introduced. This replaces a mock-only composition with the existing actual
simulation adapter required by the approved acceptance chain.
