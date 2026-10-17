# Proposal: 0.2.1 bounded multi-intent skill plans

Status: **approved and implemented on 2026-09-02**

Proposal date: 2026-09-02

This proposal is the architecture gate for the next semantic-runtime slice. It
does not authorize a new crate, a behavior-tree engine, a general workflow
runtime, parallel physical execution, resource scheduling, transport, or an
async executor.

## Problem

V0.2.0 proves one skill invocation producing one typed intent and entering the
trusted physical execution path. A useful embodied skill often contains more
than one physical effect, for example:

```text
approach object -> align -> grasp -> move -> release
```

Representing that sequence as unrelated invocations loses the parent objective,
partial-completion evidence, cancellation ownership, and the reason a recovery
action was selected. Returning `Vec<Intent>` from `Skill` would be worse: it
would be unbounded, would not reserve stable child identities, and would leave
failure and cancellation semantics undefined.

The next slice must answer six questions before adding a batch API:

1. Which parent invocation owns each child execution?
2. When may the next child begin after the previous child terminates?
3. What exactly does progress mean when physical effects are not equally sized?
4. Who may cancel the parent, and when is cancellation physically complete?
5. How is recovery represented without pretending that physical effects roll
   back transactionally?
6. What keeps the parent run live across child executions, and what happens
   when its lease or deadline expires?

## External validation

The design was checked against primary and project-authoritative sources on
2026-09-02:

- [ROS 2 Actions design](https://design.ros2.org/articles/actions.html) separates
  accepted, executing, and canceling states from succeeded, aborted, and
  canceled terminal states. A cancellation request only means that cancellation
  was accepted; terminal cancellation arrives after cleanup completes. Kinetra
  adopts that semantic distinction without adopting ROS services, topics,
  action servers, or transport machinery.
- [BehaviorTree.CPP asynchronous action guidance](https://www.behaviortree.dev/docs/guides/asynchronous_nodes/)
  requires long-running actions to yield, report running state, and implement
  halt behavior. Its
  [sequence semantics](https://behaviortree.dev/docs/nodes-library/SequenceNode/)
  also distinguish restarting from remembering completed children. Kinetra
  needs explicit progress and halt evidence, but it does not need a generic tree
  interpreter or tickable user callbacks in the trusted runtime.
- [Open-RMF task sequence](https://github.com/open-rmf/rmf_task) models a task as
  ordered phases and permits phase-specific behavior when cancellation or
  interruption occurs. This supports making current-child state part of the
  cancellation contract rather than applying one undifferentiated parent flag.
- The original [Sagas paper](https://doi.org/10.1145/38713.38742) models
  long-lived work as committed steps plus explicit compensating steps after
  partial execution. The analogy is limited but useful: a compensating physical
  action is new forward execution, not erasure of an earlier effect. It can fail
  and must be recorded independently.
- Tokio's
  [hierarchical cancellation token](https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html)
  demonstrates useful one-way propagation: parent cancellation reaches
  children, while canceling a child does not cancel the parent token. Kinetra
  adopts only the directionality. It will not add Tokio, shared cancellation
  handles, or async work to the control path.

These comparisons lead to a narrower Kinetra contract: ordered, bounded,
evidence-driven physical coordination above existing child executions. The
runtime does not become a general computation graph, remote action protocol, or
workflow platform.

## Decision

Add a bounded **ordered skill plan** and a synchronous **skill-plan
coordinator** inside the existing semantic modules.

The `0.2.1` coordinator admits at most one active physical child execution at a
time. Parallel children and DAG dependencies are rejected, not silently
serialized. Kinetra cannot claim safe parallel physical admission before the
Resource milestone defines conflicts, reservations, priorities, and ownership.

The complete parent chain becomes:

```text
Skill invocation
    -> bounded typed plan
    -> trusted plan binding
    -> child 0 semantic admission and physical receipt
    -> safe-handoff decision
    -> child 1 ...
    -> exact parent progress and terminal receipt
```

Every child still traverses the existing invariant:

```text
Intent -> Authority -> Intent Safety -> Policy
       -> Command Safety -> Permit -> Device -> Verification -> Receipt
```

The coordinator owns no device handle, permit, policy, clock, thread, network
client, async task, or arbitrary callback. It returns the next typed child
proposal and consumes trusted child-settlement evidence.

## Identity model

One planned skill run has:

- one `InvocationId` for the external skill invocation;
- one root `ExecutionId` for the parent run and its parent event stream;
- one `SkillId` and `SkillRevision`;
- one owning `PrincipalId` and `SessionId`;
- one parent deadline;
- one renewable, half-open parent `SkillRunLease`;
- a deterministic `PlanStepIndex` for each primary step;
- a distinct `ExecutionId` and `IntentId` for every possible primary or
  recovery child execution.

The root execution never grants device authority. Child execution identities
are the only identities that may enter authority, safety, permits, and HAL
dispatch.

Child identities are reserved by trusted plan binding after a valid bounded plan
exists. Skills do not allocate or choose execution IDs. Binding rejects reuse of
the root ID, duplicate child execution IDs, duplicate child intent IDs, missing
recovery identities, excess reservations, and count mismatches without partial
mutation.

V0.2.0 remains source-compatible: its single child may continue to use the same
`ExecutionId` as the root. The multi-intent API requires distinct root and child
IDs so parent and physical evidence cannot be confused.

## Core planning contracts

The exact Rust names may be refined during implementation, but these boundaries
are normative.

### Planned skill

`Skill` remains the stable single-intent trait. Multi-intent behavior uses a
separate trait rather than changing the associated return type of existing
implementations:

```rust,ignore
pub trait PlannedSkill {
    type Invocation;
    type Intent;
    type Error;

    fn descriptor(&self) -> &SkillDescriptor;

    fn plan(
        &self,
        invocation: &Self::Invocation,
        context: SkillPlanningContext<'_>,
    ) -> Result<SkillPlan<Self::Intent>, Self::Error>;
}
```

`SkillPlanningContext<'_>` contains immutable parent identity, deadline, a
validated plan-step limit, and a bounded borrowed view of capability
availability. It contains no runtime, device, policy, permit, queue, allocator,
transport, or service locator.

Availability visible during planning is advisory evidence for selecting typed
steps. The borrowed availability view is bounded, sorted deterministically by
`CapabilityId`, duplicate-free, and sampled against one coherent clock. It is
not cached authority. The selected capability is reevaluated and must be fresh
immediately before each child proposal is admitted.

### Bounded plan construction

`SkillPlan<I>` owns fixed-capacity storage allocated from a validated
`SkillPlanLimit`. Plan construction writes into preallocated
`Box<[Option<PlanStep<I>>]>` slots and never grows a `Vec`.

A valid `0.2.1` multi-intent plan contains at least two primary steps. The
single-intent trait remains the appropriate contract for one step.

```rust,ignore
pub struct PlanStep<I> {
    capability_id: CapabilityId,
    intent: I,
    recovery: RecoveryDirective<I>,
}

pub enum RecoveryDirective<I> {
    Abort,
    Recover {
        capability_id: CapabilityId,
        intent: I,
    },
}
```

The configured limit counts every executable child, including recovery
children. One optional recovery child per primary child is sufficient for
`0.2.1`; nested recovery and recovery-of-recovery are rejected.

Every selected primary and recovery capability must appear in the immutable
`SkillDescriptor` requirements. Plan construction rejects zero capacity,
fewer than two primaries, overflow, undeclared capabilities, a recovery attached
to another recovery, and a deadline already reached.

The plan is ordered. It exposes immutable iteration by `PlanStepIndex`; it does
not expose a mutable slice, unbounded iterator source, dependency graph, or
runtime callback.

## Binding and child activation

Trusted binding combines an immutable plan with a bounded reservation set:

```rust,ignore
pub struct ChildIdentityReservation {
    step: PlanStepIndex,
    role: ChildRole,
    execution_id: ExecutionId,
    intent_id: IntentId,
}

pub enum ChildRole {
    Primary,
    Recovery,
}
```

The coordinator activates only the next legal child. Activation requires:

1. the exact bound child identity;
2. fresh matching `CapabilityAvailability` evaluated after the previous child
   settled and before the parent deadline;
3. the parent skill identity, revision, principal, session, and invocation;
4. no pending parent cancellation;
5. trusted safe-handoff evidence from the preceding child when one exists.

Activation produces the existing `IntentProposal<I>`. It does not produce a
permit or call a device. The existing bridge and child orchestrator remain the
only route into physical execution.

Capability evidence is reevaluated for recovery children as well. A recovery
intent never inherits stale availability merely because it was planned earlier.
The parent's ownership and live lease establish only who owns the plan. They do
not grant authority to any child capability. Every primary and recovery child
is independently evaluated by the existing authority and safety path when it
is activated.

## Parent lifetime: lease and deadline

A multi-step parent may outlive any one child session lease, so it has a
separate runtime `SkillRunLease`. This proposal does not move or broaden the
existing motion-child `SessionLease` contract.

`SkillRunLease` is:

- owned by the exact root execution, invocation, principal, and session;
- half-open: valid at `now < expires_at` and expired at
  `now >= expires_at`;
- renewable only by the owning live session with a strictly later expiry;
- bounded by the immutable parent deadline; renewal cannot extend the
  deadline;
- recorded with authoritative issue and expiry times so replay can validate
  activation and cancellation decisions.

Every child activation requires both a live parent lease and an unreached
parent deadline. Lease expiry or deadline arrival closes admission before any
new child can start. If a child is active, the coordinator enters
`Cancelling`, emits exactly one cancellation cause through the existing child
path, and waits for trusted physical settlement. If no child is active, the
parent terminates immediately with the exact partial ledger and a typed
`LeaseExpired` or `DeadlineReached` outcome.

Safety, emergency-stop, and actuator-owner interruption remain stronger child
causes. Parent expiry must not dispatch a second fallback when the active child
is already following a stronger cancellation path; it reuses the existing
priority and single-dispatch semantics. A cancellation request is authenticated
against the live parent lease. Lease expiry itself is an authoritative runtime
cause and does not depend on a client request.

## Safe handoff between children

A terminal child receipt alone does not prove that starting another physical
effect is safe. For example, dispatch failure may be ambiguous, and an outcome
mismatch may leave the device moving.

The coordinator therefore consumes a runtime-produced `ChildSettlement`, not a
caller-provided boolean:

```rust,ignore
pub enum ChildSettlement {
    VerifiedSuccess(VerifiedChildHandoff),
    VerifiedSafeFailure(VerifiedSafeFailureHandoff),
    FailedBeforePhysicalEffect(PreDispatchFailureHandoff),
    VerifiedFallback(VerifiedChildHandoff),
    PhysicalStateUncertain(ExecutionTerminalReceipt),
}
```

Constructors for safe handoff variants are not public outside the trusted
runtime. The initial motion adapter may produce them only when replayable
evidence proves one of these conditions:

- verified successful motion completed in its declared settled state;
- a goal or outcome failure nevertheless ended in a capability-specific,
  verified state from which the declared next action is safe;
- failure occurred before permit use and device dispatch, including the case
  where a permit was issued but replay proves it was never used for dispatch;
- cancellation/interruption fallback was dispatched, observed, and verified in
  the declared safe state.

`VerifiedSafeFailureHandoff` is capability-specific evidence, not a generic
"device is safe" assertion. The motion adapter, for example, must state and
verify the settled motion condition needed by the proposed recovery. Merely
receiving a child `Failed` receipt cannot construct it.

An uncertain settlement immediately prevents all future primary and recovery
children. The parent enters `NeedsIntervention`; it never guesses that the
device stopped and never starts a generic recovery intent from unknown physical
state.

## Failure and recovery semantics

Physical plans are not transactions. Completed child effects remain historical
facts and are never rewritten as if they did not happen.

On primary child failure:

- a verified safe failure with `Abort` terminates the parent after recording
  the exact partial ledger;
- a verified safe failure with `Recover` may activate its separately bound
  recovery child only after safe handoff and fresh capability evaluation;
- successful recovery yields a parent outcome of `FailedRecovered`, not
  `Succeeded`;
- a safely settled recovery failure yields `RecoveryFailed`;
- uncertain primary or recovery settlement always yields
  `NeedsIntervention`, regardless of `Abort`, `Recover`, or a pending
  cancellation;
- no later primary child begins after a recovery in `0.2.1`.

This first slice does not retry a failed child. Automatic retry could duplicate
physical effects and requires explicit idempotency or effect-deduplication
contracts that do not yet exist.

Recovery is forward physical execution through authority and both safety
stages. It is never an in-memory compensation callback and never bypasses the
child execution path.

## Parent state transitions

The coordinator implements the following closed transition table. Terminal
phases have no outgoing transitions.

| From | Evidence or cause | To | Consequence |
| --- | --- | --- | --- |
| `Ready` | activate next legal primary | `Executing` | bind exactly one active child |
| `Executing` | verified primary success, more primaries remain | `Ready` | increment completed-primary count once |
| `Executing` | verified final-primary success | `Succeeded` | seal exact receipt |
| `Executing` | safe primary failure + `Abort` | `Failed` | no future activation |
| `Executing` | safe primary failure + `Recover` | `RecoveryPending` | close primary and await fresh recovery admission |
| `RecoveryPending` | recovery passes fresh admission | `Recovering` | bind exactly its declared recovery child |
| `Executing` | uncertain settlement | `NeedsIntervention` | no future activation |
| `Ready` | accepted owner cancellation | `Cancelled` | no active child; seal exact receipt |
| `Executing` or `Recovering` | accepted owner cancellation, parent lease expiry, or deadline arrival | `Cancelling` | propagate once; do not activate another child |
| `RecoveryPending` | accepted owner cancellation, parent lease expiry, or deadline arrival | matching terminal | no active child; seal exact receipt |
| `Ready` | parent lease expiry | `LeaseExpired` | seal exact receipt |
| `Ready` | parent deadline arrival | `DeadlineReached` | seal exact receipt |
| `Cancelling(Requested)` | verified safe child cancellation settlement | `Cancelled` | seal exact receipt |
| `Cancelling(LeaseExpired)` | verified safe child cancellation settlement | `LeaseExpired` | seal exact receipt |
| `Cancelling(DeadlineReached)` | verified safe child cancellation settlement | `DeadlineReached` | seal exact receipt |
| `Cancelling` | uncertain child settlement | `NeedsIntervention` | never claim cancellation completed |
| `Recovering` | verified recovery success | `FailedRecovered` | preserve original failure and recovery evidence |
| `Recovering` | safely settled recovery failure | `RecoveryFailed` | no future activation |
| `Recovering` | uncertain settlement | `NeedsIntervention` | no future activation |

If cancellation, lease expiry, or deadline arrival races with an uncertain
child outcome, uncertainty wins and the parent ends `NeedsIntervention`.
Cancellation is terminal only after the active child's safe physical settlement
is proven.

## Parent cancellation authority

Cancellation is an authenticated request, not a shared token and not an
immediate terminal result.

`SkillPlanCancellationRequest` binds:

- root `ExecutionId` and `InvocationId`;
- requesting `PrincipalId` and `SessionId`;
- a typed `CancellationReason`;
- authoritative request time.

In `0.2.1`, only the exact owning principal and live owning session, acting
under the live parent `SkillRunLease`, may request ordinary parent
cancellation. Cross-principal operator takeover and delegated administrative
cancellation require a later authority contract; they are not approximated
with a boolean privilege flag.

Client-requested cancellation also requires
`CancellationSupport::Supported` in the selected skill descriptor. Runtime
lease expiry, deadline arrival, emergency stop, and safety interruption remain
authoritative even when client cancellation is unsupported.

Propagation rules are one-way and deterministic:

1. Parent cancellation prevents every not-yet-started primary or recovery
   child from starting.
2. If a child is active, the coordinator emits one child cancellation request
   through the existing child cancellation path.
3. The parent remains `Cancelling` until that child reaches a physically valid
   terminal settlement; the terminal parent outcome preserves whether the
   cause was a request, lease expiry, or deadline arrival.
4. If no child is active, the parent may terminate immediately with the exact
   completed-child ledger.
5. Canceling or failing one child does not fabricate a parent cancellation
   request. It is handled by the step's declared failure policy.
6. Completed child effects are not automatically compensated on cancellation.

Cancellation during a recovery child follows the same rule: cancel the active
recovery through its trusted physical path and wait for settlement. If
settlement is uncertain, `NeedsIntervention` takes precedence and the parent is
never reported as successfully cancelled.

## Progress and partial completion

Progress is an exact versioned ledger, not a percentage guessed from step
count. Physical steps may differ arbitrarily in duration and importance.

```rust,ignore
pub struct SkillRunProgress {
    root_execution_id: ExecutionId,
    invocation_id: InvocationId,
    version: SkillProgressVersion,
    observed_at: Timestamp,
    total_primary_steps: PlanStepCount,
    completed_primary_steps: PlanStepCount,
    current_primary_step: Option<PlanStepIndex>,
    failed_primary_step: Option<PlanStepIndex>,
    phase: SkillRunPhase,
}

pub enum SkillRunPhase {
    Ready,
    Executing { step: PlanStepIndex, child: ExecutionId },
    RecoveryPending { failed_step: PlanStepIndex },
    Recovering {
        failed_step: PlanStepIndex,
        child: ExecutionId,
    },
    Cancelling {
        active_child: Option<ExecutionId>,
        cause: ParentStopCause,
    },
    Succeeded,
    Failed,
    FailedRecovered,
    RecoveryFailed,
    Cancelled,
    LeaseExpired,
    DeadlineReached,
    NeedsIntervention,
}

pub enum ParentStopCause {
    Requested(CancellationReason),
    LeaseExpired,
    DeadlineReached,
}
```

Progress versions increase exactly once per authoritative transition. The
snapshot carries observation time and is replay-derived; repeated polling does
not create a new version. `completed_primary_steps` counts only primaries with
verified successful completion. An active, failed, cancelled, recovered, or
uncertain primary never inflates it; the current and failed indices are carried
separately.

The final `SkillRunReceipt` contains a bounded ordered child ledger. Every entry
carries its reserved identity, `ChildRole`, owning `PlanStepIndex`, and one of:

- `NotStarted`;
- `Active` while represented in nonterminal progress;
- `Succeeded`;
- `Failed`;
- `Cancelled`;
- `Uncertain`.

Recovery is a child role, not a special child success status. A recovery child
that completes its declared outcome is `ChildRole::Recovery` plus `Succeeded`;
the parent outcome records `FailedRecovered`.

The receipt also carries the parent outcome and exact terminal time. A failure
after two of five primary steps is reported as two completed, one failed, and
two not started. It is not rounded to a percentage and is not called rollback.

## Event and replay model

The existing `ExecutionEventPayload` remains `Copy`. A boxed plan is therefore
recorded as bounded stepwise evidence rather than embedded as one heap-owning
payload:

```text
SkillPlanProposed(root, counts, deadline)
    -> SkillPlanStepBound(root, index, exact typed primary, exact typed recovery?) * N
    -> SkillPlanSealed(root)
    -> SkillChildActivated(root, index, role, child execution)
    -> child semantic and physical event stream
    -> SkillChildSettled(root, index, role, settlement)
    -> SkillProgressed(root, version, phase, exact counts)
    -> ...
    -> SkillRunTerminal(root, outcome, exact counts)
```

Parent events use the root `ExecutionId`. Child physical events use the child
`ExecutionId`. Mapping events make the relationship explicit; matching numeric
order is never inferred.

Identity-only mapping is insufficient: it would allow a retained child stream
to substitute a different typed intent while preserving the expected IDs. For
the initial motion domain, each step-binding event therefore carries Copy
evidence equivalent to:

```rust,ignore
pub struct BoundMotionChildEvidence {
    execution_id: ExecutionId,
    intent_id: IntentId,
    capability_id: CapabilityId,
    intent: MotionIntent,
}

pub struct BoundMotionPlanStepEvidence {
    root_execution_id: ExecutionId,
    step: PlanStepIndex,
    primary: BoundMotionChildEvidence,
    recovery: Option<BoundMotionChildEvidence>,
}
```

The parent replay compares the child's recorded
`IntentProposal<MotionIntent>` against the exact bound intent, capability,
execution ID, intent ID, principal, session, skill revision, invocation, and
deadline evidence. A changed target pose is therefore a replay failure, not a
valid child with familiar IDs. Future intent domains add their own
domain-specific Copy binding evidence; they do not weaken the event payload to
heap ownership or erase the typed intent.

A new bounded `SkillCausalReplay` reconstructs the root plus its declared child
streams. It validates:

- step indices are contiguous and deterministic;
- every declared child identity is unique and mapped once;
- the plan is sealed before activation;
- at most one child is active;
- primary activation order is exact;
- recovery is activated only for its declared failed primary;
- capability, proposal, principal, session, skill, and invocation evidence
  match the bound child, including the exact typed intent;
- parent lease issue, renewal, expiry, and deadline evidence authorize every
  activation time;
- no next child follows uncertain settlement or pending cancellation;
- progress versions and counts match reconstructed child outcomes;
- cancellation ownership, propagation, and occurrence times match;
- parent terminal outcome and partial ledger match all child evidence;
- retained event loss makes replay fail explicitly.

Replay validates recorded execution; it does not re-run the skill planner.
Deterministic planner replay remains a later feature and would require captured
invocation input plus every versioned dependency used during planning.

## Adversarial evidence model

The parent coordinator and replay fail closed against malformed, reordered,
duplicated, or selectively retained evidence. Tests must demonstrate rejection
of at least these attacks:

- substituting a different primary or recovery intent, capability, child
  execution ID, or intent ID after plan sealing;
- reusing an identity across the root, two primaries, or a primary and its
  recovery;
- activating an undeclared recovery or attaching recovery evidence to the wrong
  failed primary;
- incrementing completed-primary count for activation, polling, failure,
  cancellation, recovery, or an uncertain outcome;
- fabricating safe handoff from an ordinary terminal receipt, or claiming
  pre-dispatch failure when permit-use or dispatch evidence exists;
- requesting cancellation as the wrong principal, session, invocation, or root,
  or after the owning lease is no longer live;
- declaring `Cancelled`, `LeaseExpired`, or `DeadlineReached` while an active
  child has not produced trusted safe settlement;
- activating any primary or recovery after cancellation admission closed, the
  parent deadline arrived, the lease expired, or physical state became
  uncertain;
- omitting a retained binding, activation, settlement, progress, cancellation,
  lease, deadline, or terminal event needed to prove the reconstructed result.

Detection never repairs or guesses missing physical facts. The replay returns a
typed causal error, and live coordination prevents additional child activation
whenever the authoritative state cannot be established.

## Runtime coordinator boundary

The synchronous coordinator is configuration/control-plane orchestration above
the actuator owner. It may:

- own fixed-capacity plan and child-ledger storage;
- return the next typed child proposal;
- accept trusted child settlement;
- derive progress, cancellation propagation, recovery selection, and the parent
  receipt;
- record bounded causal evidence.

It may not:

- own or call a device;
- issue or retain child permits;
- run policy or safety rules itself;
- execute user callbacks;
- start a thread, task, timer, network request, or remote service;
- wait synchronously for a child to finish;
- admit more than one child concurrently.

Deployment code continues to drive child execution and feed its trusted outcome
back to the coordinator. The actuator-owning process remains the only writer.

## Crate and module impact

If approved, implementation stays inside the existing four-crate graph:

- `kinetra-core`: add bounded plan, step, recovery, progress, and parent receipt
  domain contracts under the existing `semantic` module;
- `kinetra-runtime`: add plan binding, parent `SkillRunLease`, fixed-capacity
  coordinator, trusted motion-child settlement adapter, parent event recording,
  and bounded replay under existing semantic/replay boundaries;
- `kinetra-sim`: add ordered success, partial failure, cancellation, recovery,
  and uncertain-settlement integration proofs using `SimMobileBase`;
- `kinetra-cli`: optional inspection output only; no planning or coordination
  rules.

No new crate, external dependency, feature flag, async runtime, transport,
dynamic loader, macro framework, or dependency-direction change is proposed.

Implementation should split the current 689-line core `semantic/skill.rs` before
adding plan contracts. Tests may move to a dedicated test submodule without
changing public API. The existing runtime `replay.rs` is already above the
1,000-line review threshold; new parent replay logic must live in a focused
submodule rather than enlarging that file further.

## Rejected alternatives

- **`Vec<Intent>` or `Vec<IntentProposal>`:** unbounded, identity-poor, and
  silent about failure, cancellation, and partial completion.
- **General DAG or parallel children now:** resource conflicts and concurrent
  physical authority are undefined before the Resource milestone.
- **Behavior-tree interpreter in core:** duplicates an established ecosystem
  and turns Kinetra into a general execution framework.
- **ROS Action server clone:** Goal/feedback/result semantics are useful, but
  topics, services, namespaces, QoS, discovery, and transport remain adapters.
- **Tokio cancellation tokens:** introduce shared async handles and cancellation
  races without supplying physical stop or verification semantics.
- **Parent cancellation means immediately cancelled:** could leave an active
  child moving after the parent claims termination.
- **Percentage progress:** falsely assumes equally weighted physical steps.
- **Automatic retry:** may duplicate non-idempotent physical effects.
- **Generic rollback:** physical state is not transactionally reversible.
- **Recovery callback:** could bypass authority, safety, recording, and HAL
  ownership.
- **Continue after uncertain child state:** risks issuing a new effect while the
  previous effect may still be active.

## Implementation sequence

The approved implementation should land in bounded reviewable slices:

1. Split the existing semantic skill module, then add core plan limit, ordered
   step, recovery, builder, binding identities, and invariant tests.
2. Add fixed-capacity coordinator for the all-success sequence and exact
   progress.
3. Add parent `SkillRunLease`, deadline admission closure, renewal evidence,
   and deterministic stop-cause precedence.
4. Add trusted child-settlement adapter and fail-closed uncertain-state
   behavior.
5. Add owner-authorized parent cancellation propagated through existing child
   cancellation and physical verification.
6. Add one explicit recovery child with parent `FailedRecovered` semantics.
7. Add exact typed plan-binding events, focused `SkillCausalReplay`, adversarial
   tamper tests, and simulator integration without growing the existing replay
   file.
8. Finish documentation, migration notes, full Rust gates, and the `0.2.1`
   audit.

Each slice must preserve passing V0.1 and V0.2.0 behavior. A partially
implemented coordinator is not called `0.2.1` complete.

## Acceptance criteria

V0.2.1 is complete only when all of the following are demonstrated:

1. Plan construction is preallocated and bounded, rejects fewer than two
   primary steps, overflow, undeclared capabilities, and invalid recovery
   nesting.
2. Planning availability is bounded, deterministically ordered,
   duplicate-free, clock-coherent, and advisory only.
3. Trusted binding rejects root/child ID reuse, duplicate execution or intent
   IDs, count mismatch, and missing/excess recovery reservations atomically.
4. Exact typed primary and recovery intent plus capability evidence is sealed
   before activation; replay rejects any later substitution even when all IDs
   are unchanged.
5. A planned skill produces only typed intents and receives no runtime, permit,
   policy, device, allocator, network, queue, or service handle.
6. The coordinator activates children in exact order with at most one active
   child and reevaluates fresh capability, authority, intent-safety, policy,
   command-safety, and permit evidence independently for every activation.
7. A renewable half-open parent lease and immutable deadline gate every child
   activation. Expiry blocks future children, preserves its typed terminal
   cause, and cannot produce a second fallback when a stronger child stop is
   already active.
8. Safe handoff can be constructed only from replayable success,
   capability-specific safe failure, proven pre-dispatch failure, or verified
   fallback evidence. No child follows an uncertain physical settlement; the
   parent ends as `NeedsIntervention` with future children `NotStarted`.
9. Partial completion produces an exact bounded role-plus-status ledger and
   versioned progress. Only verified successful primaries increment completion;
   polling, recovery, cancellation, failure, and uncertainty do not.
10. Parent cancellation rejects the wrong invocation, root execution,
    principal, session, unsupported descriptor, stale session or parent lease,
    and backdated request without affecting the active plan.
11. Accepted cancellation starts no future child, propagates once to the active
    child, and does not become terminal until safe physical settlement. An
    uncertain settlement always yields `NeedsIntervention`, never `Cancelled`.
12. Recovery is an independently identified child attached to exactly one
    primary and passes capability, authority, both safety stages, permit, HAL,
    verification, and receipt; its success leaves the parent
    `FailedRecovered`, never `Succeeded`.
13. No automatic retry or generic rollback occurs after a child failure.
14. Parent replay rejects substituted typed intents, capabilities, child
    mappings, activation order, settlement, progress version/count,
    cancellation ownership/time, lease/deadline timing, recovery relationship,
    terminal outcome, partial ledger, and required retained-event loss.
15. Simulation proves at least: two-step success, safe goal failure, failure
    before physical effect, failure after dispatch with uncertain state,
    cancellation during an active moving child, lease expiry, deadline arrival,
    successful recovery, failed recovery, and recovery uncertainty.
16. Registry, planner, coordinator, progress, cancellation, lease, and replay
    service paths remain local, synchronous, bounded, and dependency-free.
17. All public contracts are documented and behavior-tested; formatting,
    workspace checks, Clippy with warnings denied, all tests, and rustdoc with
    warnings denied pass.

## Approved scope

Approval authorized the bounded ordered-plan contracts and existing-module
changes described above. It does not authorize parallel child execution, a DAG,
generic behavior trees, workflow scripting, a scheduler, resource arbitration,
transport, remote actions, model execution, a new crate, or a dependency graph
change.
