# Safety model

## Layered authority

No single safety layer is sufficient. Kinetra separates concerns so that a
failure in one layer does not silently grant physical authority.

```text
Semantic and authority guard
              |
Intent constraints and arbitration
              |
Policy / controller
              |
Final command guard and watchdog
              |
Driver and servo protections
              |
Safety PLC / MCU / hardware E-stop / mechanical limits
```

## Intent safety

Intent safety evaluates caller authority, capability availability, operating
mode, workspace, human and object context, energy state, and semantic limits. It
can allow, clamp, or reject a proposal.

The typed decision is `IntentSafetyDecision<I>`:

```text
Allow  -> original intent may proceed
Clamp  -> adjusted intent may proceed, with a SafetyFinding
Reject -> no intent may proceed, with a SafetyFinding
```

There is deliberately no `Interrupt` variant because no physical execution has
started at this stage.

## Command safety

Command safety evaluates the concrete output immediately before device dispatch.
It includes joint, velocity, acceleration, torque, workspace, thermal, stale
state, deadline, watchdog, and emergency-stop rules. It can also interrupt an
active execution when its assumptions stop being valid.

The distinct typed decision is `CommandSafetyDecision<A>`:

```text
Allow     -> original candidate action may be dispatched
Clamp     -> adjusted action may be dispatched, with a SafetyFinding
Reject    -> candidate action must not be dispatched
Interrupt -> active execution enters its declared bounded fallback
```

Intent approval cannot be passed to a device as command approval because the two
stages use different Rust types.

## Decision evidence

Every outcome carries `SafetyEvaluation`, which identifies evaluation time,
state owner, and state version. Every clamp, reject, or interrupt also carries a
`SafetyFinding` with the responsible `SafetyRuleId` and stable reason category.
An allow decision remains observable even when no rule intervenes.

## Fail-closed behavior

- Missing or stale required state cannot produce a new physical permit.
- A rejected authority decision cannot produce an authority grant or permit.
- Permit validity cannot outlive its authority grant.
- Expired permits cannot be reused.
- A permit that was valid when consumed cannot authorize a later HAL call at or
  after its exclusive expiry; only a dispatch-time-validated token reaches the
  device adapter.
- Exhausted finite-use permits cannot be reused.
- Non-stop actions cannot consume the permit's final use; it is reserved for
  the bounded controlled-stop path.
- A rejected intent cannot produce permit evidence.
- Only a dispatch-time-bound action scoped to the receiving device reaches its
  HAL.
- A lost session triggers the declared orphan behavior.
- A heartbeat received at or after the exclusive lease deadline cannot revive
  the execution.
- A policy timeout invokes its bounded fallback before hard permit expiry; the
  soft deadline preserves a non-empty reserved-stop window.
- A local supervisor tick may arrive at its inclusive cadence boundary, but a
  later tick records a supervisor deadline failure and invokes bounded fallback.
- Local trigger priority is deterministic: emergency-stop latch, then expired
  session watchdog, then supervisor cadence overrun.
- The actuator-owning loop has no idle operation: every healthy tick performs
  the dispatch, observation, or verification required by its current phase.
- Invalid phase or timing input does not advance healthy supervisor cadence;
  repeated caller errors cannot keep a moving execution alive. Actual safety
  triggers are still evaluated first and preempt the invalid operation.
- Trusted safety evidence is monotonic across caller errors. Cadence rollback
  never rolls back a newly recorded E-stop or its local causal-time anchor.
- Cancellation cannot abandon possible physical motion. It terminates
  no active execution directly: it dispatches or adopts a stop and waits for
  physical observation and verification. “This execution sent no command” is
  not accepted as evidence that the device is stationary.
- Cancellation never redispatches an already accepted ordinary stop and never
  overrides an emergency, watchdog, deadline, or safety fallback already in
  recovery.
- An accepted fallback stop is dispatched once. Recovery observes and verifies
  it without reusing the permit; a recovery cadence miss becomes terminal
  supervisor-deadline evidence.
- The V0.1 motion runtime admits only `ControlledStop` as an orphan behavior.
  Hold-position, safe-stand, torque-off, and operator-takeover contracts are
  rejected before authority recording and permit issuance until an adapter can
  execute and verify their distinct physical semantics.
- An emergency-stop latch is not cleared by an agent or ordinary skill.
- Recorder or telemetry failure must not block the control loop; critical local
  evidence uses a bounded, failure-aware path.
- Overwritten local evidence is reported as loss, and causal replay refuses to
  treat that retained suffix as a complete execution history.
- Delayed recording cannot make backdated execution evidence valid; replay
  independently rejects authoritative evidence time that regresses or changes
  clock domain.
- Replay accounts for every finite permit use and rejects a counter that does
  not decrement exactly once. Permit-use evidence must retain the authority,
  device/capability scope, orphan behavior, validity, and intent/command safety
  lineage established by earlier events.
- For ordinary policy actions, command safety cannot silently switch to a
  different state owner or version after policy output.
- A device acknowledgement must refer to the exact dispatch instant recorded by
  the trusted runtime. An otherwise valid ACK for an earlier or later send is
  rejected during replay.
- Non-success terminal evidence cannot rewrite when its cause occurred. Replay
  requires exact occurrence-time equality for recorded rejection, interruption,
  deadline, watchdog, emergency-stop, and cancellation causes; it rejects an
  uncaused cancellation and any direct failure backdated before prior evidence.
- Event sequence or identifier exhaustion moves orchestration into a dedicated
  non-dispatchable recording-failure phase.

## V0.1 concrete motion rules

The first fixed, bounded motion pipeline implements:

- state freshness before any non-stop intent or candidate action;
- rectangular workspace clamping for framed `MoveTo` intents;
- absolute X, Y, and yaw velocity clamping for framed candidate actions;
- rejection when a target or candidate velocity uses the wrong frame.

A stale non-stop intent is rejected. A stale non-stop candidate action produces
`Interrupt`, which requires the active execution to enter its bounded fallback.
An incomparable clock produces `InvalidStateTime` rather than being treated as
fresh or stale.

`Stop` is the deliberate exception: it remains permitted when state is stale or
its clock cannot be compared. Loss of state must never disable the bounded stop
path.

The concrete V0.1 fallback executor implements `ControlledStop`. It uses the
same command-safety, permit, HAL, observation, verification, and replay
contracts as an ordinary stop. Unsupported orphan behaviors fail explicitly as
unavailable rather than being represented as completed physical work.

The same executor owns cancellation safety. Typed cancellation evidence records
whether a new controlled stop was dispatched, an existing ordinary stop was
adopted, or a stronger fallback was already active. Replay validates that the
claimed disposition was legal in the reconstructed phase and, for adoption,
that the stop action identity matches prior dispatch evidence.

The runtime can mirror a trusted emergency-stop latch into this evidence chain,
but exposes no clear operation. Hardware E-stop circuits, drive shutdown, and
their reset procedure remain independently authoritative; the software stop is
additional bounded behavior, not a substitute.

`MotionSupervisor` supplies the local cadence and priority contract but owns no
background thread, clock source, device, or scheduler. Deployment code remains
responsible for invoking it from the actuator-owning loop at a measured cadence.
This separation keeps platform scheduling policy outside the domain contract
without making missed scheduling invisible.

`MotionControlLoop` consumes the HAL handle and does not expose mutable device
access, providing one explicit Rust ownership boundary for actuator writes. It
still does not prove process scheduling latency or hardware functional safety;
the deployment owns thread policy and the certified lower layers remain
authoritative.

Motion success is also fail-closed. Reaching a target position while still
moving is not verified completion; position, heading, planar speed, and yaw speed
must all satisfy their declared bounds using causally ordered device evidence.

## Scope of claims

Kinetra architecture and Rust memory safety do not constitute functional-safety
certification. Hardware emergency stops, certified controllers, safety PLCs,
drive protections, mechanical limits, operating procedures, and applicable
standards remain authoritative at their respective layers.
