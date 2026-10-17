# Architectural invariants

These invariants are stronger than implementation preferences. A change that
violates one requires an explicit architecture decision and revision of this
document before code is merged.

## Authority

- Agents, models, and skills cannot acquire device handles.
- An actuator has exactly one authoritative writer.
- All physical effects originate from an accepted execution permit.
- A permit is scoped, expiring, bounded in use, and causally linked to a state
  snapshot and safety decision.
- A runtime never admits an execution whose declared orphan behavior it cannot
  physically implement. Unsupported behaviors fail before permit issuance and
  are never silently approximated by another command.
- HAL dispatch requires a non-cloneable token bound to an actual instant inside
  the permit's half-open validity window; authorization at an earlier stage is
  insufficient.
- The final permit use is unavailable to ordinary non-stop actions and remains
  reserved for the bounded stop path.

## Execution

- The canonical order is Skill Invocation -> Intent -> Authority -> Intent
  Safety -> Policy -> Command Safety -> Device -> Verification -> Receipt.
- Policy output never reaches an actuator without command-level validation.
- Losing an agent, model, process, session, or network has a declared orphan and
  fallback policy.
- Deadline expiration is a runtime event, not merely a log message.
- A local supervisor cadence miss enters bounded fallback; trigger priority is
  emergency stop, session watchdog expiry, then cadence overrun.
- A policy fallback deadline precedes hard permit expiry so deadline handling
  does not destroy the authority required for bounded stop.
- An expired session cannot be revived by a late heartbeat; its controlled-stop
  outcome must be physically observed and verified.
- Session-heartbeat receipt and expiry remain in their source monotonic clock;
  application and physical handling remain in the execution clock. A
  cross-clock control cycle requires a fresh watchdog clearance for that exact
  cycle and never compares clock offsets.
- Runtime observation of an emergency-stop latch exposes no agent-accessible
  clear path and does not weaken lower-level hardware authority.
- The trusted orchestrator owns the non-cloneable permit and rejects method
  calls that do not match its current execution phase.
- The local control-loop object exclusively owns its motion HAL; every healthy
  tick performs the phase-required dispatch, observation, or verification.
- Control-loop construction inherits the latest orchestration evidence time;
  the first tick or heartbeat cannot be backdated before admission.
- Supervisor cadence and execution evidence use one explicit clock domain;
  mixed-clock control-loop construction fails before normal operation.
- Supervisor cadence commits only with the required successful control
  operation; invalid operations cannot simulate liveness, while actual safety
  triggers retain preemption priority.
- Cadence rollback never rolls back trusted safety evidence or the latest local
  event time; subsequent cycles cannot be backdated before a partial commit.
- Cancellation is a high-priority control-loop operation, not permission to
  abandon an actuator: possible motion must enter verified stop recovery.
- An ordinary stop already accepted by the HAL may be adopted for cancellation
  without a second dispatch or permit use; an existing stronger fallback keeps
  its original terminal authority.
- Once fallback reaches the HAL, recovery never redispatches that stop or
  consumes another permit use; a missed recovery cadence terminates explicitly.
- Critical local recording exhaustion revokes dispatchable runtime authority;
  execution cannot continue with an unauditable event suffix.

## State

- Every decision-relevant value has time, source, version, and validity.
- State ownership follows a single-writer rule.
- Bulk payloads are bounded and referenced rather than copied through general
  state APIs.
- Readers can distinguish absent, stale, invalid, and healthy state.

## Observability

- Every externally visible action has a causal identifier and timestamp.
- Safety decisions identify the rule and input snapshot that produced them.
- Dispatch, acknowledgement, physical observation, and verified completion are
  distinct states.
- Acknowledgement evidence is bound to the exact preceding dispatch instant;
  matching execution/action/device identifiers and internal ACK time ordering
  are not sufficient on their own.
- A terminal receipt caused by rejection, interruption, a runtime trigger, or
  cancellation preserves that cause's exact occurrence time. Cancellation
  cannot appear without cause evidence, and a later direct failure cannot be
  backdated before the evidence that precedes it.
- Episode sequence gaps, overwritten evidence, duplicate event IDs, and causal
  scope contradictions are explicit replay failures.
- Monotonic recorder timestamps cannot conceal regressed authoritative evidence
  timestamps; replay validates both timelines independently.
- Replay rejects dispatch evidence that precedes permit use or reaches the
  permit's exclusive expiry boundary.
- Replay reconstructs the issued permit contract and finite-use counter;
  authority, scope, validity, intent/command safety lineage, and remaining uses
  cannot be substituted between issuance and dispatch.
- Ordinary policy output and command safety refer to the same state owner and
  version; coherently replacing both later safety and permit-use events does not
  conceal a policy-lineage contradiction.
- Replay validates recorded causality; it never implies deterministic physical
  re-execution.
- Replay preserves the stage and boundary semantics of policy and supervisor
  deadline failures rather than collapsing them into a generic timeout.
- Important failures and recoveries are recordable without relying on an AI or
  remote telemetry service.
- A model candidate cannot become active until backend loading, immutable
  validation, fresh health, and exclusive lifecycle-resource admission all
  succeed. Rejection preserves the selected revision.
- Local model deployment retains at most one active and one distinct warm
  rollback revision. Every committed or rejected lifecycle mutation has a
  causal timestamped receipt, and post-admission failures retain the exact
  deployment lease evidence.
- A restored model must have fresh health at rollback cutover. Restoring an
  older runner never resets the deployment clock, and read-only runner views
  cannot mutate lifecycle state or bypass deployment admission.

## Portability

- Simulation and hardware share domain contracts.
- Core APIs contain no ROS 2, Zenoh, MuJoCo, ONNX, TensorRT, or vendor types.
- Polyglot adapters are supported without weakening the trusted Rust boundary.
