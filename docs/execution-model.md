# Execution model

## Canonical path

```text
Agent or operator
      |
      v
Skill invocation
      |
      v
Typed intent proposal
      |
      +---- state snapshot, identity, capability, deadline
      v
Authority and intent-safety decision
      |
      +---- allow / clamp / reject
      v
Execution permit
      |
      v
Policy and controller
      |
      v
Command-safety decision
      |
      +---- allow / clamp / reject / interrupt
      v
Device dispatch
      |
      v
Acknowledgement and physical observation
      |
      v
Outcome verification
      |
      v
Execution receipt and episode events
```

## Semantic roles

- A **skill invocation** requests a named high-level capability.
- A **skill** may coordinate a sequence of intents but cannot command a device.
- An **intent** describes a desired physical outcome, not motor implementation.
- An **authority decision** determines whether the caller and current operating
  mode may request that effect.
- An **intent-safety decision** evaluates semantic and state-dependent limits.
- A **permit** binds the accepted intent to identity, snapshot, deadline, scope,
  use count, and orphan behavior.
- A **policy** proposes an action under that permit.
- A **command-safety decision** bounds the final device command.
- A **receipt** distinguishes requested, permitted, dispatched, acknowledged,
  observed, verified, failed, interrupted, and cancelled outcomes.

## V0.1 planar motion contract

The first vertical slice targets a planar mobile robot. Spatial values use SI
units and always carry a `FrameId`; Kinetra never assumes an unnamed `map`,
`odom`, or body frame and never performs an implicit frame transform.

`MotionIntent::MoveTo` describes arrival at a framed target pose. It contains no
motor, wheel, torque, or velocity command. A policy may produce a framed
`MotionAction::ApplyVelocity`, but that value remains a candidate with no device
authority until command safety accepts it.

NaN and infinite motion values are rejected at construction. Planar heading is
canonicalized by requiring the inclusive range `[-pi, pi]`. Later manipulation,
legged-locomotion, drone, and humanoid contracts will use domain-specific types
rather than extending planar motion into an ambiguous universal command.

## V0.1 rule-based move-to policy

`MoveToPolicy` is a bounded proportional controller used to validate the runtime
chain before introducing learned policies. It requires a fresh planar pose in
the same frame as the approved target, computes the shortest heading error, and
transforms world-frame position error into a candidate body-frame velocity.

`Stop` remains available without fresh state. Every other policy evaluation
fails when state is stale, state time is incomparable, or target and state frames
do not match. Non-finite arithmetic fails instead of emitting a candidate.

Every successful evaluation returns `PolicyOutput<MotionAction>` containing:

```text
ActionId
PolicyId
produced_at
StateSourceId
StateVersion
candidate action
```

This output still has no physical authority. The candidate action must pass the
distinct command-safety stage; intent approval and policy output cannot replace
that final decision.

## V0.1 safety-to-device boundary

`CommandSafetyDecision::Allow` and `Clamp` can be consumed into a
`SafetyApprovedAction`; `Reject` and `Interrupt` produce `CommandBlocked` and do
not expose an action. Safety approval alone is not dispatchable. An
`ExecutionPermit` binds the accepted intent and command approval to:

- `ExecutionId`, `IntentId`, `PrincipalId`, and `AuthorityId`;
- one `CapabilityId` and target `DeviceId`;
- the intent-safety state source/version and command-safety state lineage;
- a half-open validity interval and finite non-zero use count;
- a declared orphan behavior.

An `AuthorityDecision::Reject` cannot produce `AuthorityGrant`, and permit scope
is derived from the accepted grant rather than repeated as caller-supplied IDs.
Permit validity cannot extend beyond authority validity. Permit issuance cannot
precede either authority or intent safety. Command safety cannot precede
issuance, permit use cannot precede command safety, state ownership cannot change,
and command state version cannot regress. Expired and exhausted permits fail
closed without exposing a `PermittedAction`. Before touching the HAL, that token
must validate the concrete dispatch instant against permit use and the exclusive
permit deadline, producing a `DispatchableAction`. The motion-device HAL accepts
only this dispatch-time-bound type. `ExecutionPermit`, `SafetyApprovedAction`,
`PermittedAction`, and `DispatchableAction` are deliberately non-cloneable
authority-bearing values; immutable receipt evidence remains copyable.

The initial `SimMobileBase` implements this HAL with explicit map and body frames
and a caller-controlled simulation clock. It rejects permits scoped to another
device. A dispatch cannot precede permit use or occur at or after permit expiry,
time cannot move backwards or cross clock domains, and invalid integration never
commits partial state. Dispatch and
acknowledgement timestamps remain distinct even when the deterministic simulator
uses the same instant for both. Observation returns coherent pose, velocity, and
observation time. The same contracts are reserved for future real-device
adapters.

## V0.1 verification and receipt

`MotionVerifier` compares the declared target with device-owned observation
evidence only after acknowledgement. Success requires position, heading, planar
speed, and yaw speed all to satisfy explicit finite non-negative tolerances. This
prevents a robot merely passing through a target pose at speed from being marked
complete. A coherent tolerance failure is `OutcomeMismatch`; invalid device,
frame, clock, ordering, or arithmetic evidence fails closed instead.

A terminal `ExecutionReceipt` preserves immutable permit, intent-safety,
command-safety, action, dispatch, acknowledgement, observation, and verification
evidence. Its constructor re-proves identifier equality and the causal order
`permit use <= dispatch <= acknowledgement <= observation <= verification <=
receipt`. Failed, interrupted, and cancelled executions instead produce an
`ExecutionTerminalReceipt`; they are never represented as successful receipts.
Failure evidence names the exact execution stage and stable reason, interruption
preserves the safety finding and orphan behavior, and cancellation preserves its
lifecycle cause. Receipt recording time cannot predate the authoritative
terminal outcome.

## V0.1 runtime orchestration

`MotionExecutionOrchestrator` is the first concrete owner of the trusted motion
path. It owns the non-cloneable `ExecutionPermit`, policy, safety rules,
verifier, fixed-capacity recorder, event-ID cursor, and the legal execution
phase:

```text
Ready
  -> Active
  -> AwaitingObservation
  -> Active | AwaitingVerification
  -> Completed

Any admitted phase -> Terminal
Any critical recorder failure -> RecordingFailed
```

`begin` checks request/authority identity and scope before recording anything,
then records request, authority, intent safety, permit issuance, and an owning
session lease. A heartbeat may strictly extend a still-live half-open lease;
late heartbeats cannot revive it. A process worker retains heartbeat receipt
and lease expiry in its monotonic control clock while recording the separate
simulation-clock instant at which the actuator owner applied or handled the
event. Cross-clock dispatch fails closed unless the supervisor checked the
source-clock lease for that exact execution cycle; the clocks are never
offset-estimated or directly compared. Each `dispatch` also receives an exclusive
policy soft deadline inside the active permit interval. It is deliberately
earlier than hard permit expiry so a miss leaves a valid reserved-fallback
window. `dispatch` checks the lease and deadline, runs policy, records command
safety, consumes exactly one finite permit use, and is one of the trusted
orchestrator operations that may call the `MotionDevice` dispatch contract.
`observe` is deliberately separate so the local scheduler controls
when physical feedback is sampled without blocking on AI, network, or telemetry.
A non-stop observation returns to `Active`; an observed stop moves to
`AwaitingVerification`. `verify` forms the receipt before recording verified or
mismatched completion.

Expected domain failures become typed non-success receipts and halt further
dispatch. Caller-contract and infrastructure errors remain explicit Rust errors.
Event recording also enforces non-decreasing episode time, not merely per-event
time. Sequence or event-ID exhaustion enters `RecordingFailed`, clears all
dispatchable authority, and may be observable only through the local error
because the recorder can no longer prove it retained a terminal event.

The orchestrator accepts a trusted HAL reference for a cycle but never exposes
one through its public state. It does not own a simulation engine, vendor SDK,
clock thread, or async runtime. The caller drives the synchronous watchdog check
from its local scheduler. At the exact exclusive lease deadline, the watchdog
records expiry and uses the permit's reserved final use to dispatch
`ControlledStop`. Command-safety interruption and permit-reserve exhaustion use
the same path. Policy deadline miss and a trusted emergency-stop latch input
also use this path without invoking normal policy output. The emergency input
is immutable evidence with no software clear operation; reset remains owned by
the hardware or supervisory system that owns the physical latch. Fallback
completion is not claimed until a stopped physical observation is verified;
mismatch becomes `FallbackFailed`. V0.1 does not yet
implement hold-position, safe-stand, torque-off, or operator-takeover executors,
and records `FallbackUnavailable` instead of pretending they ran.

`MotionSupervisor` is the deterministic cadence contract around those local
checks. It stores only the last successful healthy tick and the inclusive latest
on-time instant for the next tick. The actuator-owning loop supplies the current
timestamp, current snapshot, optional trusted E-stop latch, preallocated
fallback identity/timing, and HAL reference. The supervisor neither sleeps nor
spawns work. Every tick evaluates triggers in fixed order:

```text
Emergency-stop latch
        -> session watchdog expiry
        -> supervisor cadence overrun
        -> healthy cadence advance
```

Ticking exactly at the cadence boundary is healthy; a later tick records
`DeadlineExceeded { stage: Supervisor }` and enters verified controlled stop.
The watchdog remains half-open, so its exact lease deadline is already expired.
These deliberately different boundary rules are preserved and checked by
causal replay.

`MotionControlLoop<D>` is the first concrete actuator-owning composition. Its
constructor consumes the admitted orchestrator, supervisor, and `D: MotionDevice`;
it exposes no mutable device reference while the loop exists.
Each synchronous cycle runs the supervisor first, then requires exactly one
operation matching the runtime phase:

```text
Active                -> Dispatch
AwaitingObservation   -> Observe
AwaitingVerification  -> Verify
Any controllable phase -> Cancel (high-priority lifecycle operation)
```

There is deliberately no `Idle` operation. After a non-stop observation the
device may still be executing its last velocity, so an apparently healthy idle
tick would not be a safe substitute for the next policy/observation step. Loop
timestamps also prove `previous local event <= tick <= operation`, preventing a
new cycle from being backdated before the prior device acknowledgement.
The initial `previous local event` is inherited from the orchestrator's latest
admission evidence rather than starting empty, so the first tick or heartbeat
cannot be inserted before permit issuance or watchdog arming.
Construction also requires the supervisor and execution evidence to share one
clock domain. A supervisor armed earlier in that same clock remains valid—its
original deadline may correctly force fallback—but unrelated clock epochs fail
before the control loop begins operating the HAL. This execution clock contract
does not collapse an independently sampled session-watchdog clock: a
`MotionSupervisorTick` carries both the execution time and its source-clock
watchdog check time.

Healthy cadence advancement is transactional with the required phase operation.
The supervisor evaluates real safety triggers first, so E-stop, watchdog, and
deadline fallback still preempt malformed caller input. If no trigger fires,
phase mismatch, causal-time failure, or operation orchestration error restores
the previous cadence deadline. Repeated invalid operations therefore cannot
feed the supervisor while leaving a moving actuator unobserved.
Rollback applies only to cadence. If supervisor evaluation already mirrored new
trusted safety evidence, such as an E-stop latch during fallback recovery, the
evidence and local-time anchor remain committed. A later cycle cannot be
backdated before that partial but authoritative event.

Cancellation does not mean “stop tracking the execution.” The orchestrator
selects one of three evidence-bearing dispositions. `ControlledStop` is always
used from `Active`, even before that execution has dispatched an action: absence
of an execution-local command is not proof that the actuator is physically
stationary. `AdoptedStop` changes the terminal meaning of an ordinary stop
already accepted by the HAL and verifies it without redispatch or permit reuse.
`AlreadyStopping` records the secondary request while preserving the stronger
fallback and its original terminal reason. A cancelled terminal receipt is
formed only after the required physical stop is observed and verified.

After a supervisor or orchestration trigger dispatches fallback, the supervisor
enters fallback recovery. On-time cycles acquire and verify the already-issued
stop instead of redispatching it or trying to consume the reserved permit twice.
A newly observed E-stop latch is still recorded during recovery without
restarting fallback. If recovery itself misses cadence, the runtime records a
new `Supervisor` deadline and terminates without claiming a verified safe
outcome. The success receipt remains retained by the orchestrator after normal
completion; non-success receipts remain separately typed.

Watchdog and emergency-stop triggers remain valid while an execution is active,
awaiting observation, or awaiting verification. A trigger preempts the earlier
pending result; only the newly dispatched fallback observation may determine
the terminal outcome. Once that fallback has reached the HAL, later recovery
ticks do not dispatch it again.

## V0.1 bounded episode recording

`BoundedEventRecorder` owns fixed-capacity, preallocated storage for one
`EpisodeId`. Recording assigns a monotonic `EventSequence` and does not grow the
buffer or wait for remote telemetry. When capacity is exhausted, the oldest
event is overwritten and `EventLoss` exposes the number dropped, saturation,
and first retained sequence. Invalid evidence does not consume a sequence, and
numeric sequence exhaustion is explicit rather than wrapping.

`ExecutionEventPayload` is typed per stage: request, authority, intent safety,
permit issuance and use, watchdog arming/heartbeat/expiry, policy output,
policy or supervisor deadline miss, emergency-stop latch, cancellation request and
disposition, command safety, fallback start, dispatch, acknowledgement, observation,
verification, fallback verification,
and non-success terminal receipt.
Each event repeats the episode and execution identity needed for indexing while
its constructor validates embedded execution identity and authoritative time.

`CausalReplay` first validates the complete episode stream, including episode
identity, contiguous ordering from sequence zero, unique event IDs, monotonic
recording time, and absence of recorder loss. It then reconstructs one selected
execution while allowing other executions to be interleaved. Recorder time and
evidence time are distinct: a late record cannot hide policy, safety, permit,
dispatch, observation, or terminal evidence that actually regressed or crossed
clock domains. The state machine rechecks principal, capability, device, intent,
action, and authority identity. It reconstructs the permit issued for the
execution, including scope, orphan behavior, validity, intent-safety lineage,
and remaining finite uses. Every `PermitUsed` must reproduce that immutable
contract, match the immediately preceding command-safety evidence, decrement the
counter by exactly one, and remain inside the half-open validity interval.

For a supervised process generation lost before terminal evidence, the parent
retains only the bounded prefix whose batch ACK was successfully emitted.
`CausalReplay::replay_interrupted_by_worker_loss` validates the same sequence,
identity, clock, and state-machine rules over that prefix, then returns
`EvidenceInterruptedByWorkerLoss`. A valid prefix therefore remains useful
evidence without being mistaken for an `ExecutionTerminalReceipt` or a known
physical outcome.

An OS termination or wait error is itself uncertainty, not proof that the
worker stopped. The public session may return an interim
`SupervisionIndeterminate` receipt, but the private monitor keeps the only
`Child` handle and continues bounded-rate observation and reaping. Generation
cleanup and final diagnostic counts occur only after an exit status has been
collected.

The process supervisor exposes cancellation as a deliberately narrow
capability. `WorkerSession::start_move` returns a `PendingMove`; its result may
be awaited on one caller thread while another holds a cloned
`MoveCancellationHandle`. Calling `cancel` performs only a bounded non-blocking
enqueue and succeeds at most once across the clone set. The handle contains no
socket, child, device, policy, permit, or actuator reference. After the worker
accepts the invocation, the private monitor binds the signal to the exact
worker-created `InvocationId` and is the only writer of the cancellation frame.

The parent has one permanent blocking frame decoder. It forwards only complete
validated frames through a fixed eight-slot queue, allowing the monitor to
multiplex a one-millisecond cancellation poll with worker-heartbeat deadlines
without corrupting a partial framed read. Queue-full retry is bounded-rate and
reader shutdown is joined before final ownership cleanup. A successful move
returns `SupervisedInvocationOutcome::Verified`; a causally complete
cancellation returns `SupervisedInvocationOutcome::Terminated` with its typed
terminal receipt. The latter is not reported as a transport failure: the parent
validates cancellation, fallback, terminal ordering and ACKs the exact retained
boundary before exposing it. A late duplicate cancellation for the already
settled invocation cannot mutate its immutable terminal evidence; a different
identity fails closed.

Policy output and ordinary command safety must also name the same state owner
and version. Replay then validates dispatch time against permit use and expiry,
and requires the device acknowledgement's embedded dispatch time to equal that
exact preceding dispatch event. Internal ACK ordering alone is insufficient.
Replay also validates legal stage transitions and exact rejection-to-terminal
correspondence. For an explicit rejection, interruption, deadline, watchdog,
emergency-stop, or cancellation cause, the terminal receipt must preserve the
cause's exact authoritative occurrence time; recorder time cannot replace it.
An otherwise legal direct failure must occur at or after the immediately
preceding evidence. A cancellation receipt without a recorded cancellation or
equivalent pending cause is invalid. A failure encountered later while carrying
out fallback is instead ordered after that later fallback evidence, while the
original cause remains separately retained. Replay refuses to produce a summary
from known-incomplete history.

## Failure semantics

The runtime fails closed when a required state, decision, permit, deadline, or
verification is missing or invalid. Failure does not always mean emergency stop;
each capability declares its safest bounded fallback, such as hold, safe stand,
controlled stop, torque-off, or operator takeover.

Declaring a fallback is not sufficient: the concrete runtime must prove it can
execute that physical contract before admission. The V0.1 motion orchestrator
supports only `ControlledStop`; all other `OrphanBehavior` values return a typed
admission error before authority evidence, permit issuance, or any physical
authority is created. They are not approximated with a stop command because
hold, safe stand, torque-off, and operator takeover have distinct device and
authorization semantics.

The V0.1 failure suite covers:

- unsafe or unauthorized intent;
- stale control state;
- policy deadline miss;
- local supervisor cadence overrun;
- invalid policy command;
- agent or session loss;
- emergency-stop latch;
- device rejection or missing acknowledgement;
- mismatch between commanded and observed outcome.

## Replay meaning

V0.1 replay validates and reconstructs the causal event stream and recorded
safety outcomes. It does not rerun policies, command hardware, or claim
deterministic physical re-execution. Later releases may add deterministic policy
replay when clocks, state inputs, model versions, and nondeterministic sources
can be captured or controlled.
