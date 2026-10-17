# V0.5 gripper vertical-slice foundation audit

Status: **core contract, deterministic simulator, two-stage safety, typed outcome verification, resource-aware local execution orchestration, replay evidence, reviewed private wire evidence, and portable supervised worker execution implemented**  
Audit date: 2026-09-05

This slice proves the domain contracts are not motion-only. The portable
deterministic worker now owns a gripper device in its control thread and the
parent supervisor validates the complete typed evidence stream. This remains a
qualification adapter, not a production hardware driver.

## Implemented

| Requirement | Evidence | Result |
|---|---|---|
| Semantic gripper intent | `GripperIntent::{Open, CloseToWidth, Hold}` | Proven |
| Typed bounded units | `GripperWidth`, `GripperForce`, `GripperVelocity` | Proven |
| Device boundary | `GripperDevice` dispatches only `DispatchableAction<GripperAction>` | Proven |
| Provenance-rich observation | `GripperObservation` implements `DeviceObservation` | Proven |
| Deterministic simulation | `SimGripper` advances only on explicit simulation time | Proven |
| Intent safety | Freshness, width, and force bounds produce typed allow/clamp/reject | Proven |
| Command safety | Freshness interruption and final width/force/velocity clamping | Proven |
| Stale fallback rule | `Stop` remains command-safe when feedback is stale | Proven |
| Outcome verification | Width/force/velocity bounds produce a typed, replayable conclusion | Proven |
| Execution orchestration | Authority → permit → policy → command safety → device → ack → observation → receipt | Proven locally |
| Causal replay | Gripper observation events replay through the existing execution state machine | Proven locally |
| Semantic Skill edge | `GripperSkill` proposes typed intents and `GripperSkillBridge` derives device scope | Proven locally |
| Controlled-stop fallback | Stale command interruption and permit reserve enter a verified `Stop` path | Proven locally |
| Lifecycle cancellation | Active execution cancellation enters the same verified `Stop` path | Proven locally |
| Session watchdog | Lease arming, half-open expiry, controlled stop, and replay evidence | Proven locally |
| Resource lease loss | Permit-bound lease expiry, explicit `ResourceLeaseExpired`, bounded fallback attempt, terminal receipt, and replay evidence | Proven locally |
| Private gripper evidence schema | Version `1.1` Protobuf observation, verification metrics, mismatch detail, and receipt with strict causal decode | Proven |
| Private gripper invocation schema | Version `1.1` typed Open/CloseToWidth/Hold request with bounded duration and fail-closed decode | Proven |
| Gripper wire fail-closed boundary | Parent supervisor accepts only the typed gripper transaction and rejects mixed motion/gripper evidence | Proven |
| Portable gripper actuator owner | One worker control thread owns `SimGripper`, permit, policy, safety, observation, and receipt | Proven |
| Supervised gripper invocation | `WorkerSession::start_gripper` / `invoke_gripper` retain a bounded, causally validated receipt | Proven |
| Gripper cancellation | Parent cancellation is observed by the worker and verified through controlled-stop evidence | Proven |
| Semantic CLI and replay surface | `kinetra skills`, named `run` routes, `demo-gripper`, and `replay demo-gripper` expose capability discovery, verified execution, and retained Episode timeline evidence | Proven |

## Remaining gripper gate

The local orchestrator and portable worker now have the same bounded
controlled-stop fallback shape as the motion path, including lifecycle
cancellation and session lease renewal. The remaining production gates are a
real hardware adapter, resource-registry arbitration across process ownership
(the worker-local actuator reservation is now proven), and native MuJoCo
gripper mapping; these belong behind adapters and do not change the core or
private protocol contracts.

## Control-owner evidence storage follow-up (2026-09-08)

The worker previously discarded the event buffer passed into `ActiveGripper::start`
and allocated another boxed buffer during completion. It now retains the original
fixed-capacity allocation and transfers it exactly once into successful or
non-success outcomes. Terminal copying clears unused slots and preserves every
retained event; it has bounded work and performs no new heap allocation.

A worker-owner regression test drives both verified completion and cancellation
through dispatch, observation and verification. It checks the original buffer
address through startup and terminal transfer, exact event contents, cleared
unused slots, complete causal replay and refusal to advance after settlement.
This proves reuse of terminal evidence storage, not that all worker admission,
protocol serialization or runtime setup is allocation-free. The deterministic
gripper fixture at that checkpoint initialized width from the requested intent;
that storage test did not establish movement or live scheduling. The subsequent
[movement and budget qualification](audit-0.6-gripper-movement-budget.md) replaces
the initial-width shortcut and proves movement and deadline-stop recovery.

Formatting, workspace all-target checking, warnings-denied Clippy, all 924 tests
across 28 groups (zero ignored), and 12-crate architecture metadata passed.
The workspace run used the previously qualified ONNX Runtime 1.23.2 library;
output is retained at `/tmp/kinetra-gripper-storage-tests.log`. The excluded
native MuJoCo suite and physical hardware were not exercised.
