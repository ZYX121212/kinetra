# Roadmap

The roadmap preserves the complete AI-native runtime vision while validating one
vertical execution path before expanding horizontally.

## 0.0.x — Architecture

- Freeze product boundary, invariants, non-goals, and dependency direction.
- Create the minimal workspace and continuous Rust quality gates.
- Define the canonical execution and safety models.

## 0.1.x — From intent to safe action

- Core IDs, timestamps, health, lifecycle, errors, and causal metadata.
- Typed motion intent and candidate action.
- Versioned state snapshot with stale-state detection.
- Intent and command safety decisions: allow, clamp, reject, interrupt.
- Rule-based policy, simulated device, verification, and execution receipt.
- Bounded event recording and causal replay.
- Failure-model tests for timeout, stale state, session loss, unsafe commands,
  emergency stop, and observed-outcome mismatch.

Implemented so far: typed motion/state/time contracts, two-stage safety,
rule-based move-to policy, safety-approved HAL dispatch, deterministic planar
simulation, scoped and expiring finite-use execution permits, acknowledgement,
typed allow/reject authority evidence, observation, motion verification, and
verified and non-success terminal execution receipts. A fixed-capacity recorder
now preserves typed episode evidence with explicit overwrite accounting, and a
causal replay state machine rejects incomplete, corrupt, illegally ordered, or
scope-inconsistent histories. Integration tests now run `state -> intent safety
-> permit -> policy -> command safety -> permitted device dispatch ->
observation -> verification -> receipt`, record the real stages, and replay all
18 events. The same path now runs through a runtime-owned motion orchestrator
rather than hand-written stage wiring. It owns the non-cloneable permit, enforces
legal method phases and monotonic event time, stops dispatch when critical local
recording fails, and maps authority, intent, policy, command, permit, device,
acknowledgement, observation, verification, interruption, and cancellation
outcomes to typed evidence. A half-open session lease, renewable heartbeat,
synchronous watchdog check, reserved permit use, actual controlled-stop
dispatch, fallback verification, and corresponding causal replay are now part of
that path. Policy soft deadlines trigger before hard permit expiry, and an
immutable emergency-stop latch input enters the same verified fallback. A real
simulated mobile base proves that motion stops after both session expiry and an
emergency latch. A deterministic local motion supervisor now defines a maximum
tick interval, exact boundary semantics, and fixed E-stop/watchdog/cadence
priority. Simulation proves that a supervisor overrun also stops real simulated
motion, while causal replay preserves the distinct supervisor failure stage.
A synchronous actuator-owning control loop now composes supervisor, orchestrator,
and HAL ownership; it enforces phase-matched dispatch/observe/verify operations,
loop-level causal time, retained completion receipts, and single-dispatch
fallback recovery. Simulated motion proves the loop stops, observes, verifies,
and replays a supervisor overrun without consuming fallback twice. The loop now
inherits its initial causal-time anchor from admission evidence, preventing a
backdated first tick from extending cadence, and rejects mixed-clock supervisor
configuration before normal operation. Healthy
cadence advancement is now transactional with its phase operation, preventing
repeated invalid cycles from feeding the supervisor while preserving safety
trigger preemption. Partial safety evidence remains a monotonic time anchor even
when cadence rolls back after caller error. Cancellation now uses that
actuator-owning path: every
active execution dispatches or adopts
a physical stop, preserves stronger fallback priority, and records a
replay-validated disposition. The runtime does not infer physical quiescence
from the absence of an execution-local command. Simulation proves
that cancelling real commanded motion produces and verifies a stationary device
before the cancelled receipt. The HAL now accepts only a non-cloneable
`DispatchableAction` whose concrete dispatch instant has been proven to follow
permit use and precede the exclusive permit deadline. Ordinary and fallback
paths fail before the adapter at expiry, and causal replay rejects forged late
dispatch evidence. Replay now also validates each selected execution's
authoritative evidence timeline independently from recorder time, so delayed
recording cannot conceal a backdated policy or later stage. Replay now also
reconstructs finite permit accounting and rejects substituted authority, scope,
validity, state lineage, policy/command state, or remaining-use evidence. Device
acknowledgements are now replay-bound to the exact preceding dispatch instant.
Non-success receipts are now replay-bound to authoritative cause time as well:
explicit rejection, interruption, trigger, and cancellation outcomes cannot
shift their occurrence time, uncaused cancellation is rejected, and direct
failures cannot be backdated before preceding evidence.
Fallback capability is now checked before admission: V0.1 issues permits only
for `ControlledStop` and returns a typed, side-effect-free error for every
orphan behavior it cannot physically execute. Unsupported behaviors are not
silently mapped onto a stop command.

The V0.1 functional scope is complete and has a runnable CLI proof. See the
[V0.1 completion audit](audit-0.1.md) for requirement evidence and the separate
repository release-readiness gaps.

## 0.2.x — Skills and capabilities

Architecture gate: [0.2 skill and capability spine](proposal-0.2-skills-capabilities.md)
(approved and implemented for the single-intent `0.2.0` slice).

- Completed: bounded skill and capability registries with deterministic local discovery.
- Completed: timestamped availability derived from health, lifecycle, operating mode,
  configuration, and evidence freshness.
- Completed: one typed skill invocation to one immutable intent proposal, existing
  trusted execution, receipt, and causal replay.
- Completed `0.2.1`: [bounded ordered multi-intent plans](proposal-0.2.1-bounded-skill-plans.md)
  with exact parent/child identity, independent child admission, verified safe handoff,
  versioned progress, parent lease/deadline closure, owner cancellation, one explicit
  recovery, typed causal replay, and a two-child physical simulation proof. See the
  [V0.2.1 completion audit](audit-0.2.1.md).
- Completed: approved
  [V0.2.1 semantic module hardening](proposal-0.2.1-semantic-module-hardening.md)
  preserves the public contract while separating construction, lifetime,
  settlement, coordination, and replay responsibilities and strengthening the
  explicit failure-path evidence matrix.
- Deferred to `0.4.x`: serialized discovery schema belongs to the
  agent-facing edge SDK and process-boundary contract. V0.2.x remains a pure
  domain/runtime milestone rather than freezing a transport representation
  before that boundary exists.

## 0.3.x — Simulation and learned policy

Architecture gate: [V0.3 managed model, learned policy, and simulation](proposal-0.3-managed-model-policy-and-simulation.md)
(approved on 2026-09-02).

- Completed `0.3.0`: managed model identity, immutable artifact metadata,
  lifecycle/readiness evidence, bounded inference receipts, one CPU ONNX policy,
  deterministic fallback, command-safety revalidation, and SimMobileBase proof.
  See the [V0.3.0 completion audit](audit-0.3.0.md).
- Stopped at the approved `0.3.1` dependency gate: the reviewed Rust wrappers
  do not convert MuJoCo's process-fatal `mj_step` path into a recoverable device
  error. No adapter or dependency was added. See the
  [V0.3.1 MuJoCo dependency-gate audit](audit-0.3.1-mujoco-dependency-gate.md).
- Reconsider MuJoCo only after the `0.4.x` supervisor and bounded local process
  boundary can contain a native simulator crash; this requires a separate
  proposal.

## 0.4.x — Process and language boundaries

Approved and completed architecture gate:
[V0.4 supervised process boundary](proposal-0.4-supervised-process-boundary.md)
(approved on 2026-09-02).

- `0.4.0` technical acceptance complete: fixed-header/versioned typed local IPC,
  fresh process/clock identities, a dependency-minimal supervisor executable,
  a mandatory parent-anchored canonical capability-manifest discovery barrier
  before readiness, a deterministic execution worker and runnable supervised
  demo, bounded evidence reserves, and explicit process-loss uncertainty.
  `MIT OR Apache-2.0` project licensing and the dependency-license gate are now
  part of the accepted milestone.
- `0.4.1` separate architecture checkpoint:
  [binary-only process-isolated MuJoCo execution worker](proposal-0.4.1-process-isolated-mujoco-worker.md)
  and cross-worker trusted-path parity. The proposal was approved on 2026-09-03.
  Its candidate implementation and native containment gates pass, but release
  is GO for the native qualification candidate under an approved, time-bounded
  exception for exactly `RUSTSEC-2024-0436` (review/remove by 2026-12-31).
  The candidate remains excluded from the portable root workspace. See the
  [V0.4.1 audit](audit-0.4.1-mujoco-worker.md) and [decision record](decision-0.4.1-paste-advisory-exception.md).
- A binding replacement review records why `mujoco-rs 6.0.0` remains the
  qualified candidate and why lower-level alternatives require a new full
  native qualification. See the [MuJoCo binding review](research-0.4.2-mujoco-rust-bindings.md).
- `0.4.2` bounded bulk-data contract implementation is approved and complete:
  core owns validated descriptors/model references, while runtime owns a
  fixed-capacity in-process pool with generation checks, SHA-256 lineage, and
  exclusive validity windows. Cross-process transport remains out of scope.
  See the [V0.4.2 proposal](proposal-0.4.2-bounded-bulk-data-handles.md) and
  [implementation audit](audit-0.4.2-bulk-data.md).
- Future cross-process transport options are documented separately; Zenoh SHM
  is a candidate adapter, while classic iceoryx has an explicit macOS platform
  caveat. See the [bulk-data transport review](research-0.4.2-bulk-transport-options.md).
- Later `0.4.x`: shared-memory and cross-process bulk-data transport after a
  separate ownership and cleanup architecture gate. The approved [V0.4.3
  proposal](proposal-0.4.3-cross-process-bulk-transport.md) authorizes only the
  qualification phase; its [qualification record](qualification-0.4.3-cross-process-bulk-transport.md)
  defines the evidence gate. The first [Zenoh macOS smoke
  record](evidence-0.4.3-zenoh-macos-smoke.md) passes basic SHM and copy
  fallback only. The portable qualification code now includes a bounded
  supervisor-side metadata registry for publisher loss, reader leases, and
  cleanup retry state; it does not authorize a dependency or production
  transport implementation.
- Versioned serialized discovery schema in agent-facing edge SDKs.
- Concrete platform ownership of control threads, monotonic clock reads,
  wake-up, priority, and affinity around the synchronous runtime contract.
- Supervisor, watchdog, crash recovery, and health-gated lifecycle.
- The process-isolated MuJoCo worker is limited to the explicitly approved
  `0.4.1` checkpoint; approval of `0.4.0` alone did not authorize it.
- Python SDK and C/C++ adapter strategy.

## 0.5.x — Semantic runtime and agent edge

The remaining-vision design is captured in the [V0.5/V0.6 completion
proposal](proposal-0.5-remaining-vision.md). Implementation should first pass
its semantic-state and non-motion parity gates before adding remote adapters.

- Agent-facing capability/state/skill edge with a versioned canonical manifest.
  A bounded local edge now exposes semantic capability snapshots and Motion /
  Gripper invocation receipts without device handles. The private worker edge
  now publishes and parent-verifies the same bounded capability/skill manifest
  over the versioned wire. `AgentSession` now binds principal/session identity
  and enforces a half-open lease for every new semantic invocation; public
  remote transport and authentication remain open. The separate public Agent
  schema now also validates session open/acceptance, heartbeat renewal, and
  typed Motion/Gripper invocation envelopes. Public admission rejections,
  progress, and terminal receipt wire projections are now strict and
  identity-bound; request-body correlation is bound to the fixed frame header;
  the local
  adapter wires those projections and exposes idempotent disconnect revocation
  with bounded active-invocation evidence. The single-evidence local facade
  also rejects
  multi-capability skills until a bounded evidence-set contract is added.
  The new `kinetra-agent` adapter now bridges decoded requests through explicit
  finite skill routes and a capability-evidence source. It also revokes a
  disconnected session idempotently and returns bounded active invocation
evidence; trusted cancellation/fallback and physical settlement remain
separate runtime work. A reusable public-Agent frame codec now uses the
  existing fixed identity/sequence/body-bound contract, and the local
  `LocalAgentService` dispatches capability requests, heartbeats, and typed
  invocations while polling correlated progress/receipts. Its rejection-aware
  entry point emits typed admission rejection envelopes only for deterministic
  failures; internal evidence errors remain local failures. Network transport
  and authentication remain separate; `AgentIngressGuard` adds bounded,
  generation-scoped session-open nonce replay rejection before admission.
  The local edge now also exposes read-only `RobotKinematics` / `GripperState` /
  `WorldScene` projections with lease-checked read times, bounded world
  entities, and exact robot/gripper field provenance; its source remains local
  and transport-neutral. See the
  [Agent state-edge audit](audit-0.5-agent-state-edge.md). The same bounded
  projections now have public `StateRequest` / `StateResponse` Protobuf bodies,
  deterministic `StateRejected` responses, fixed frame kinds, and
  correlation-preserving local dispatch. Heterogeneous field catalogs, bulk
  references, remote transport, and authentication remain separate adapter
  work.
- Bounded `RobotState`/`WorldState` views and a core-owned exact state-lineage
  contract for model and policy inputs.
- The bounded state-field store and fixed-field `RobotStateView` /
  `WorldStateView` are implemented and audited in the
  [V0.5 state-store audit](audit-0.5-state-store.md); one-field motion
  model/policy lineage binding, validated `StateViewBinding<8>` policy
  contexts, `ModelStateInput<8>` / `BoundModelStateInput` heterogeneous model
  metadata-payload envelopes, a ready/health/deadline-gated heterogeneous
  model runner, plus transport-neutral bounded model request/result evidence,
  and
  metadata-only `StatePublished` Episode evidence are now
  proven. A bounded semantic `WorldEntityCatalog` with all-fresh scene views
  and atomic perception-frame commits plus metadata-only publication evidence
  is also proven; heterogeneous model
  broader backend execution/output schemas remain open; the first ONNX tensor
  payload contract and fixed-shape state backend are proven in the adapter
  layer, and dedicated Protobuf framing plus bounded Episode event encoding
  and causal replay for the metadata envelope are now proven.
- The first bounded resource registry is implemented and audited in the
  [V0.5 resource-registry audit](audit-0.5-resource-registry.md); lease binding
  to execution permits and replay validation are proven locally; frozen
  cross-process serialization of resource-bound evidence is now proven in
  private protocol `1.2`; portable motion and gripper workers now acquire
  exclusive actuator leases before permit issuance. Managed motion and
  heterogeneous model inference now fail closed unless an explicitly declared
  role-indexed CPU-thread, RAM/VRAM-byte, and compute/accelerator leases match
  resource generation, execution, capacity, request liveness, and full
  deadline coverage. The local arbiter admits the configured roles atomically,
  successful motion receipts retain the complete set, and protocol `1.2`
  preserves quantities above 4 GiB. A local two-slot deployment owner now
  proves exclusive lifecycle admission, ready-before-cutover upgrade, explicit
  unload, failure-preserving selection, bounded receipts, and warm rollback.
  Sealed journals now persist and reconstruct local deployment receipts with
  checksum, source-count, resource, and causal validation.
  Offline physical replay now cross-checks selected motion-model revisions
  against quiescent deployment intervals and exact Episode identity.
  Durable heterogeneous receipts, cross-process arbitration, fair priority
  ordering, fleet rollout, and parallel physical admission remain gated.
- A second non-motion vertical slice (gripper) proving the contracts generalize.
- Gripper foundation now exists: typed intents/actions/observations, a
  deterministic simulated gripper, independent intent/command safety with
  stale-stop behavior, typed outcome verification, and a local
  authority-to-receipt execution orchestrator with causal replay. Its
  controlled-stop fallback is verified locally for stale commands, permit
  reserve, lifecycle cancellation (including in-flight actions), session
  watchdog expiry, and permit-bound resource lease expiry. The public Agent
  schema/frame now carries typed Gripper invocations across a process
  boundary; the portable actuator-worker and parent supervisor now execute and
  validate Gripper control with bounded cancellation;
  the semantic `GripperSkill` → `Intent` bridge is now covered locally, and
  private protocol `1.2` carries gripper observations and verification
  receipts with strict causal decoding;
  the CLI now also lists the capability-limited semantic surface and prints a
  retained gripper Episode timeline for replay inspection; see the
  [gripper foundation audit](audit-0.5-gripper-foundation.md).
- After those gates: ROS 2 bridge for state/events and skills/actions, Zenoh
  transport for remote deployments, and shared-memory adapters for bulk data.

## 0.6.x — Resources, hardware, and deployment

- Deterministic finite-resource registry, ownership, leases, and admission
  (portable foundation, atomic fixed-array bundles, owner-safe atomic release,
  and permit binding implemented; cross-process arbitration remains gated).
- Complete model resource accounting beyond the local atomic CPU, memory,
  execution-role bundle, and two-slot lifecycle manager: durable heterogeneous
  receipts, cross-process arbitration, fair priority, fleet rollout, and
  recovery policy.
- Local deployment journal persistence and selection replay are implemented;
  single-model physical Episode correlation is implemented as an offline API;
  incremental deployment records now recover verified prefixes after abrupt
  process exit without claiming complete evidence. A bounded single-execution
  Episode archive can now embed an identity-matched single-model journal, and
  the supervisor explicitly exports retained physical evidence after shutdown.
  Offline inspection performs physical and optional deployment-linked replay.
  Default model-policy wiring, multi-model/child bundles, physical crash
  streaming, and deployment-state restart remain open. The inference runner's
  [observed-clock APIs](audit-0.6-observed-model-clock.md) now sample actual
  backend completion and reject queue expiry. Managed inference now uses those
  clocks, and [deployment overrun evidence](audit-0.6-deployment-clock-evidence.md)
  can retain late failure without granting a successful commit. Failed-candidate
  ownership now has [bounded cleanup retries](audit-0.6-candidate-cleanup.md) and
  replayable cleanup obligations, without blocking active-model shutdown.
  [Observed cleanup](audit-0.6-observed-cleanup.md) now retains backend results
  across clock faults and records exact finalization under the original lease.
  [Observed initial loading and upgrade](audit-0.6-observed-load.md) now enforce
  stage deadlines and post-release cutover checks, retaining failed candidates
  and causal rejection across clock recovery. [Observed selected-model unload
  and rollback](audit-0.6-observed-selection.md) now retain exact operation and
  backend results across clock faults, reject expired selection commits and
  recheck rollback health at cutover. The complete observed deployment lifecycle
  survives bounded recording; native ONNX load/unload is clock-qualified.
  [Explicit executable model bootstrap](audit-0.6-worker-model-bootstrap.md) now
  loads/validates before discovery and seals observed shutdown after control
  exits, with supervisor-owned bounded launch arguments and no-overwrite logs.
  This qualifies optional residency only. The [actuator-owning model control
  boundary](audit-0.6-model-control.md) now accepts an already available result
  or abandons pending selection for rule fallback, preserving supervision,
  command safety and exact provenance without any backend wait. The
  [single-flight model task](audit-0.6-model-task.md) now owns native lifecycle
  and inference on a dedicated thread, with a bounded typed handoff and explicit
  response retirement. Real ONNX request/result exchange is tested, but the
  shipped motion demo does not submit model requests. Executable scheduling and
  model-policy integration remain open. See the
  [observed acquisition audit](audit-0.6-observed-observation.md) for bounded
  read-result retention across clock faults and deferred-evidence replay against
  exact request/ACK predecessors. Actual record time no longer has to be predicted
  before acquisition; source timestamps are not relabeled. The
  [dispatch clock gate](audit-0.6-dispatch-clock.md) now samples the adapter after
  permit-use recording and checks ordinary, learned and fallback dispatch at
  that instant, with exact ACK/replay binding and fail-closed clock errors.
  [Observed policy/safety/permit stages](audit-0.6-observed-stages.md) now share
  the fixed execution path, recheck expiry between stages and sample supervisor
  stops without extending cadence. A [clock-paced simulation adapter](audit-0.6-clocked-simulation.md)
  now shares host time with native inference in an end-to-end component test,
  including command clamping, emergency stop verification and deployment replay.
  The [control-owner handoff](audit-0.6-control-handoff.md) transfers the unique
  model endpoint to the actual control thread and skips overdue host releases
  without catch-up loops; critical command work is bounded per cycle. Native
  joining remains outside control. The [host motion owner](audit-0.6-host-worker.md)
  now uses actual clock-paced admission and phase operations with nonblocking
  native selection, late retirement and finite recording reserve. Direct
  execution-owner qualification is distinct from supervised end-to-end support:
  the [parent replay boundary](proposal-0.6-host-replay-boundary.md) still needs
  approval and implementation before the supervisor exposes this mode.
  [Selection-time rule state](audit-0.6-model-selection-state.md)
  now preserves source observation metadata while allowing fresh same-owner state
  to advance during inference. Rejected/abandoned model results no longer force
  a stop solely because their request view was read earlier; learned outputs
  still require the exact request version. See the
  [archive audit](audit-0.6-episode-archive.md). Deadline and workspace-clamp
  command probes now preserve complete stop evidence across private protocol
  `1.3` and replay offline; other terminal shapes still require qualification.
  See the [failure-path audit](audit-0.6-terminal-evidence.md). A
  separate [admission qualification](audit-0.6-admission-evidence.md) now records
  and validates pre-permit session expiry under private protocol `1.4`, including
  session binding and distinct clock evidence. A
  bounded platform recorder now implements nonblocking receipt handoff,
  loss-latched overflow handling, and separately polled file completion.
  Opt-in `ModelDeploymentManager::new_recorded` now automatically hands off
  emitted receipts through a core-owned sink contract. Cross-layer tests execute
  load/upgrade/rollback/unload and reopen exact history despite a one-entry
  manager ring. Recording errors remain separate from committed model outcomes;
  finalization requires empty slots and closes subsequent deployment admission.
- Python/C ABI agent edge adapters.
- Real hardware adapters, hardware-specific safety contracts, and repeatable
  hardware acceptance tests. The first [real-device integration proposal](proposal-0.6-real-device.md)
  now records the missing hardware identity, proposed adapter ownership boundary,
  and software/hardware acceptance gates. Its adapter boundary was approved on
  2026-09-07; the initial hardware crate implements a final gripper handoff guard
  with physical limits, expiry checks, feedback freshness and uncertain-write
  latching. A vendor driver and physical acceptance remain pending hardware identity. The
  [first hardware selection review](research-0.6-first-hardware-selection.md)
  recommends a single XL330 joint fixture. A
  [read-only DYNAMIXEL codec and Unix commissioning probe](audit-0.6-dynamixel-readonly.md)
  now pass protocol and kernel-serial tests; actual joint actuation requires the
  approved [single-joint execution proposal](proposal-0.6-single-joint.md) and physical
  acceptance. Its [joint policy and safety foundation](audit-0.6-joint-safety.md)
  now implements bounded signed velocity candidates, independent two-stage
  checks and acquisition-age travel lookahead. Its [measured verification and
  receipt foundation](audit-0.6-joint-verification.md) now distinguishes arrival
  while moving from independently acknowledged and freshly observed stopping.
  [Asynchronous joint flights](audit-0.6-joint-flight.md) now track unique token
  submission, exact ACK/failure/suppression, evolving feedback and explicit Stop
  receipts. [Explicit flight deadlines](audit-0.6-joint-deadline.md) now latch
  missing/late completion and prohibit late success while retaining real ACKs.
  [Bounded completion routing](audit-0.6-joint-routing.md) joins ordinary and
  reserved Stop flights and retains polled evidence across clock/routing faults.
  The [joint session watchdog](audit-0.6-joint-watchdog.md) now automatically
  submits one preauthorized Stop on lease expiry, completion deadline or owner
  failure and retains the original cause through measured stopping.
  [Session-bound joint cancellation](audit-0.6-joint-cancellation.md) now uses
  that same Stop path, preserves first-cause precedence and rejects resurrection.
  [Completed joint supervision](audit-0.6-joint-settlement.md) now remains settled
  across later lease expiry and cancellation without a new physical Stop.
  [Joint arrival composition](audit-0.6-joint-arrival.md) exercises the real
  policy and both safety decisions through finite permits, separate Stop ACK and
  measured target proof in both directions, including delayed-stop mismatch.
  [Nonrenewable command holding supervision](audit-0.6-joint-holding.md) now
  requests an independent Stop at the primary safety horizon even after session
  renewal or absent ACK traffic; physical stop latency remains an owner obligation.
  [Guarded primary admission](audit-0.6-joint-admission.md) now rejects expired
  session/holding windows using the flight's actual submission clock sample and
  prevents repeated primary admission. The
  [queued dispatch window](audit-0.6-joint-handoff.md) now reaches the simulated
  owner and is rechecked at actual write, without extension on session renewal.
  Physical hardware implementation and qualification remain open.
  [Automatic arrival stopping](audit-0.6-joint-auto-arrival.md) now consumes the
  reserved Stop on fresh measured target arrival and settles only after its
  separate ACK and stationary target proof; cancellation and deadlines cannot
  become normal completion.
  [Joint Skill admission input](audit-0.6-joint-skill.md) now preserves semantic
  proposal identity and derives device scope from a live capability/session
  check. It does not itself grant authority or issue a command.
  [Joint execution preparation](audit-0.6-joint-preparation.md) now binds that
  request to accepted authority, real policy and two safety checks, producing
  separate single-use primary/Stop permits. Both-direction simulation reaches
  automatic measured arrival through this assembled path.
  [Unified joint execution](audit-0.6-joint-execution.md) now fixes the original
  proposal goal internally and gates successful task receipts on fault-free
  settled supervision, including cancellation after a verified physical Stop.
  [Joint observation events](audit-0.6-joint-observation-events.md) now retain
  complete state provenance in the existing recorder/private protocol 1.5, with
  malformed-wire rejection and generic replay device/ACK-time checks. Full joint
  stage emission and outcome reconstruction remain open.
  [Joint proposal events](audit-0.6-joint-proposal-events.md) now retain the
  original angle target and semantic identities in private protocol 1.6; causal
  replay rejects identity and observation-domain substitutions. Typed command
  evidence and complete physical-outcome reconstruction remain open.
  That audit also corrects native-test qualification: setting only
  `ORT_DYLIB_PATH` does not activate `KINETRA_ONNXRUNTIME_LIBRARY`-gated tests.
  Joint Skill/session supervision, typed event replay and physical
  owner qualification remain open. The
  [gripper dispatch-clock qualification](audit-0.6-gripper-dispatch-clock.md)
  adds actual adapter clock sampling and exclusive-expiry rejection to normal
  and fallback gripper dispatch. This is a tested runtime prerequisite, not a
  hardware driver or physical stopping qualification.
  Its observation follow-up rejects pre-ACK, foreign-clock and post-record
  source evidence before recording, and preserves replayable observation
  failures after acknowledged cancellation stops. The [gripper acquisition
  clock boundary](audit-0.6-gripper-acquisition-clock.md) now samples before and
  after bounded reads, preserves exact results across clock faults and replays
  deferred observations across heartbeats. The [gripper stage clock
  boundary](audit-0.6-gripper-stage-clock.md) now samples policy, command safety
  and permit entry, checks session expiry at each stage, and samples selected
  stops independently. Executable scheduling and real gripper-driver
  qualification remain open.
  The portable [gripper movement and budget proof](audit-0.6-gripper-movement-budget.md)
  now starts from an independent 40 mm fixture, verifies actual simulated opening
  and closing, and records moving feedback followed by verified stopping when
  the invocation budget is insufficient. The timeout path passes a real
  supervisor/worker exchange and archive replay without changing wire fields.
  The [parent gripper receipt binding](audit-0.6-gripper-parent-receipt.md)
  now joins successful receipts to exact authority, permit, action, dispatch,
  ACK and verification events, with a captured real-worker mutation fixture.
  Success also binds the parent session and exclusive request budget, validates
  optional heartbeats, and passes supervised Close and Hold execution proofs.
  The [parent gripper terminal binding](audit-0.6-gripper-parent-terminal.md)
  also checks cancellation/deadline cause, parent session and budget, finite
  permit counts, exact stop ACK and stationary verification. Other failure
  shapes remain unqualified and fail closed at the parent boundary.
  The [egress drain correction](audit-0.6-egress-drain.md) preserves queued
  heartbeat/drain output after the control owner exits, with a deterministic
  pre-fix EOF reproduction and unchanged supervisor validation.
- Hardware-specific emergency-stop inputs and device-verifiable hold-position,
  safe-stand, torque-off, or operator-takeover fallback contracts.

## 0.7.x — Ecosystem integration and qualification

- Managed visual worker loading, health checks and unloading now reuse the
  existing model deployment owner, with durable bounded lifecycle records and
  complete late-output retention. See [qualification](audit-0.7-managed-visual-model.md).
  Joint evaluation with physical/visual replay remains outstanding.

- Qualified finite visual supervisor entity and duration options: original owner
  selection and source validity remain authoritative; short budgets retain a
  verified stop and failed task. See [entry qualification](audit-0.7-visual-request-options.md).

- ROS 2 bridge for state/events and skills/actions.
- Zenoh and shared-memory adapters behind the qualified bulk-data contract.
- Remote identity, session, lease, and bounded failure semantics.
- Cross-platform process, permission, and transport qualification.

## 0.8.x through 0.11.x — Production hardening

- Production failure model and long-running reliability evidence.
- Versioned public contracts and migration policy.
- Security, authority, deployment, recovery, observability, and replay hardened
  across simulation and multiple real robot classes.

The exact scope of `0.7.0` through `0.11.0` is intentionally not frozen before
earlier milestones produce evidence. These versions are real minor releases,
not decimal fractions: `0.10.0` follows `0.9.0`.

## 1.0.0 — Stable production contract

`1.0.0` requires a stable supported API, an explicit compatibility policy, and
evidence that the runtime operates across simulation and multiple real robot
classes. It is not assigned merely because a list of features is complete.

Joint command evidence is now retained by flights and private protocol 1.7; see
[the command evidence audit](audit-0.6-joint-command-events.md). Automatic emission
and complete joint outcome replay remain open.

[Joint command causal replay](audit-0.6-joint-command-replay.md) now requires exact
permit-use evidence before dispatch and checks the retained write deadline.

[Joint outcome replay](audit-0.6-joint-outcome-replay.md) now recomputes recorded
conclusions from original targets and independently supplied verifier limits.

[Joint preparation evidence](audit-0.6-joint-preparation-evidence.md) now retains
both preauthorized commands and their original state/configuration through the
execution facade, including before reserved Stop submission.

[Joint Stop reservation](audit-0.6-joint-stop-reservation.md) now records and checks
the independent preconsumed Stop before admitting joint motion in replay.

[Worker diagnostic tails](audit-0.6-worker-diagnostic-tail.md) now preserve bounded
raw error output in loss receipts; the intermittent early-exit cause still needs
reproduction evidence.

[Normal-arrival Stop replay](audit-0.6-joint-arrival-stop-replay.md) now joins both
commands through distinct submission, ACK and observed-outcome evidence.

[Joint timing replay](audit-0.6-joint-timing-replay.md) independently reconstructs
holding and Stop budgets and requires exact normal-arrival completion deadlines.

[Atomic bounded recording](audit-0.6-atomic-recording.md) adds all-or-nothing
non-overwriting event batches as groundwork for joint transition recording.

[Joint preparation event generation](audit-0.6-joint-preparation-events.md) now
preserves real preparation evidence and preissued authority timestamps, with
a complete real-simulation arrival chain checked through independent replay.

[Automatic joint recording](audit-0.6-joint-automatic-recording.md) now captures
normal execution transitions directly, supports explicitly bounded renewals,
and preserves physical Stop operation after journal exhaustion. Fault and
cancellation histories remain explicitly incomplete.

[Recording-degradation stopping](audit-0.6-joint-recording-degraded-stop.md) now
requests the reserved joint Stop on the next supervision cadence after capture
failure, preserving safety-cause precedence and already settled physical state.

[Rejected joint completion handoffs](audit-0.6-joint-rejected-handoff.md) now
retain the first raw transferred completion in fixed storage and count later
unretained handoffs, including after normal event recording freezes.

[Joint timeout command identity](audit-0.6-joint-timeout-identity.md) now binds
each immutable timeout to its exact permitted action, distinguishing coincident
primary and Stop deadlines before fault-event export.

[Joint owner completion events](audit-0.6-joint-completion-events.md) preserve
accepted failure/supersession reasons before normal recording freezes. Their
validated replay prefix cannot become a success receipt; complete recovery
histories and durable joint fault export remain unfinished.

[Joint fault snapshots](audit-0.6-joint-fault-snapshot.md) now retain the immutable
first watchdog cause and latest accepted primary/Stop evidence independently of
frozen or exhausted event storage. Actual completion reception time remains
distinct from physical ACK, measurement and supervision, including after
observation-triggered timeout. Complete fault-history export is still pending.

[Joint holding-expiry events](audit-0.6-joint-holding-events.md) now retain the
primary action and exact holding deadline in the formal stream. Offline replay
recomputes the deadline from trusted configuration and preserves an interrupted
prefix without claiming successful physical stopping.

[Holding-expiry recovery](audit-0.6-joint-holding-recovery.md) now binds the
independent Stop, retains delayed primary results, and replays measured stopping
through an atomic failed-task terminal. Unverified stopping and other fault
causes still carry explicit incomplete-history status; durable export is pending.

Private 1.13 holding recovery now records the bound Stop's first completion or
observation deadline miss. Routing and late observation capture the same evidence
as supervision; delayed owner results remain recorded without reviving the
flight. Replay retains an unverified, nonterminal outcome. Failed-recovery
terminal receipts, other joint watchdog causes, and durable joint archive
integration remain outstanding.


Private 1.14 holding recovery now terminates the task when stopping cannot be
verified, without synchronously waiting for owner results. The existing terminal
receipt records `FallbackFailed` and the exact first failure stage/time; later
accepted completions do not rewrite it. Physical stopping remains unverified.
Other watchdog causes, durable archive integration and physical-device rollout
remain outstanding.

Offline archive version 2 now accepts terminal joint snapshots, delayed joint
evidence, and late owner completions after failed task terminals. The existing
archive example can replay them against explicit independent joint limits and
timing. Real simulated fault executions pass file write/sync/reopen/decode/replay
roundtrips. This closes the offline terminal-event archive path; crash-safe
publication, auxiliary rejected evidence and other watchdog causes remain open.

Unix archive publication now stages and synchronizes before non-overwriting
atomic destination creation, with typed partial-publication errors and validated
staging recovery. The offline tool uses this path and can recover an interrupted
publish. File roundtrip and concurrent-publisher tests cover this boundary;
continuous event capture and storage-device power-cut qualification remain open.

[Incremental execution streams](audit-0.6-episode-stream.md) now append bounded
chained event frames and recover explicit unfinished/torn prefixes. A task
terminal without the stream footer cannot become a complete archive. Real joint
executions pass incremental file/replay tests. The [bounded file worker connection](audit-0.6-episode-recording-worker.md)
now connects automatic joint capture, detects queue/worker loss and triggers
recording-degraded supervision. Unverified Stop task terminals can also explicitly
seal their recorded history without acquiring a physical-verification conclusion.
Broader fault-history encoding, continuation segments after closure,
deployment-linked continuous recording and storage-device power-cut qualification
remain open.

[Joint cancellation recovery](audit-0.6-joint-cancellation.md) now records exact
Stop dispatch/adoption and cancelled or failed terminals through the bounded file
worker. Replay checks reason, timing and prior-fault precedence. Subsequent
session-loss and owner-failure recovery work is recorded below.

[Joint session-expiry recovery](audit-0.6-joint-session-expiry.md) now retains the
latest lease deadline, exact Stop admission and session-ended/failed terminal.
Replay preserves completed Stop proof and rejects replacement observations.
Timely [owner-failure recovery](audit-0.6-joint-owner-recovery.md) now records and
replays exact failure reception, first-cause supervision, independent Stop and
failed-task outcome. Primary-completion-deadline and complete rejected-Stop-
admission histories remain open.

[Explicit joint control times](audit-0.6-joint-control-times.md) now distinguish
ACK reception, feedback comparison, sensor acquisition and recording. Qualified
outcomes require the explicit operation times, including in reopened file-worker
histories. This is a prerequisite for the remaining primary-timeout recovery path.

The [joint timeout evidence contract](audit-0.6-joint-timeout-evidence.md) now
preserves exact action and phase plus distinct first detection and supervision
times. At private 1.20 automatic timeout recovery capture and causal replay still
required wiring and qualification. The subsequent primary recovery qualification
is recorded below.

[Recorded primary timeout recovery](audit-0.6-primary-timeout-recovery.md) now
joins automatic capture, immutable cause-selection time, exact primary phase,
new/adopted Stop, late replies and independently verified or failed stopping.
Normal-arrival Stop timeout as its own first cause and rejected Stop admission
remain separate unfinished recovery histories.

[Normal-arrival Stop timeout](audit-0.6-arrival-stop-timeout.md) now records and
replays its own first fault, including late replies before or after supervision,
without retry or deadline extension. Rejected Stop admission and complete
recording-degradation histories remain unfinished.

[Adopted Stop late pre-fault replies](audit-0.6-adopted-stop-late-replies.md) now
qualify the original timeout phase under higher-priority holding, primary and
session faults, including duplicate-reply and changed-stage rejection.

[Observation-timeout reception evidence](audit-0.6-timeout-reception-evidence.md)
now prevents a legacy ACK downgrade from qualifying an adopted Stop's waiting
phase, while preserving structural archive reading and delayed capture.

[Rejected Stop admission diagnostics](audit-0.6-stop-admission-diagnostics.md)
now retain the exact owner-call entry separately from clock/preflight failure,
without retry or physical Stop claims. Complete rejected-admission event/replay
histories remain open.

[Fault Stop refusal histories](audit-0.6-rejected-stop-history.md) now retain
actual refusal observation, an unverified failed terminal, late primary results
and bounded stream sealing. Replay rejects changed identities/deadlines and
Stop completions for refused admission. Normal-arrival refusal before a selected
fault and complete recording-degradation histories remain open.

[Normal-arrival Stop refusal](audit-0.6-arrival-stop-refusal.md) now qualifies
failure recording, archive replay and bounded stream sealing, with separate
selection/entry/observation times and an immutable first cause. Missing clock
or capture evidence continues to reject complete export; complete recording-
degradation histories remain open.

[Accepted arrival decision time](audit-0.6-arrival-admission-time.md) now fixes
entry-delay replay without extending Stop deadlines. Legacy reading remains;
qualification requires an invariant deadline over the possible decision
interval. Complete recording-degradation histories remain open.

[Detached capture-failure evidence](audit-0.6-recording-failure-snapshot.md) now
retains the first typed journal failure alongside the physical fault snapshot,
including failure during the same supervision transition. This preserves
diagnostics after execution release without treating missing events as a
complete history.

[Explicit local retention after sink failure](audit-0.6-local-sink-recovery.md)
now captures complete non-success joint histories in the existing bounded buffer,
qualifies recording-degradation Stop/adoption and exports the original handoff
failure alongside local events. Failed original streams remain unsealable;
missing local transitions still prohibit complete export. Durable recovery of
this local evidence after process or power loss remains unqualified.

[Offline handoff reports](audit-0.6-handoff-report.md) now preserve exact Full/Closed
facts and the local-only event boundary in published archives. Reporting closes
local capture with a unique final event; later accepted owner outcomes remain
observable and explicitly invalidate a new complete export. Process-loss recovery
before publication and power-cut durability remain unqualified.

[Source-checked offline recovery](audit-0.6-handoff-source.md) now joins a reported
local archive to its original unfinished/torn external stream using exact source
identities and persisted event prefixes. The offline tool checks this relation
and independently replays before new publication. It does not seal the original
stream, infer persistence of accepted queued events or recover lost local memory.

The source-checked recovery command now passes ten real file invocation cases,
including independent reopening of successful publications and preservation of
inputs/targets/staging on rejected recovery. The repeatable qualification script
and JSON evidence are linked from the handoff-source audit; actual power-cut and
physical-device qualification remain separate requirements.

[Offline diagnostic presentation](audit-0.6-handoff-diagnostics.md) now preserves
the validated task termination and exact Full/Closed report metadata through
archive/stream inspection and recovered-file reopening. Thirteen real command
cases distinguish physical Stop verification from failed-task outcome and leave
legacy/unreported sources without inferred queue diagnostics.

[Joint hardware admission/state guarding](audit-0.6-joint-hardware-guard.md) now
adds independent commissioned limits, half-open freshness, source-local state
lineage, physical handoff cutoff shortening and a Stop admission watermark within
the approved core-only hardware adapter boundary. Reserved Stop preparation age
does not disable its live original window. First-fault diagnostics retain owner
identity, a last-verified-clock anchor and raw completion evidence; unavailable
clock samples cannot produce a new timestamped Unhealthy observation.
Native rotary-owner implementation,
worker assembly and actual physical qualification remain open.

[XL330 feedback adaptation](audit-0.6-dynamixel-readonly.md#joint-feedback-adaptation)
now retains local read-window identity and maps signed encoder/speed/current
feedback into the existing joint observation contract. The original read-only
probe uses the same decoder. This prepares the native owner unit boundary;
model/firmware/readback, unique bus custody and timeout containment remain open.

[Bounded XL330 preflight](audit-0.6-xl330-preflight.md) now supplies the reviewed
profile/readback gate for the approved native owner. It requires one pending
read, a half-open total window, exact configuration and torque-off checks;
first rejection is immutable. Completion does not grant device readiness or
physical authority. Native serial assembly and hardware qualification remain open.

The [native read-only preflight command](audit-0.6-xl330-preflight.md#native-read-only-probe-integration)
now uses exclusive Unix serial custody and the shared bounded transaction path.
It returns timestamped historical evidence or a typed step/source diagnostic and
closes on failure without another request. Actuator execution and actual-device
qualification remain open.

The [permitted XL330 write transaction](audit-0.6-xl330-write-transaction.md)
now binds a fixed Goal Velocity packet to a unique dispatch token and retained
write cutoff. Conservative signed quantization, bounded progress, immutable
partial-write faults and an anchored one-shot ACK window are covered by tests.
Native owner assembly and physical acceptance remain open.

The [owned XL330 native I/O executor](audit-0.6-xl330-native-write-io.md) advances one permitted
transaction through at most one transport operation per poll, preserving actual
partial progress before fallible post-return time sampling. Failure permanently
isolates the transaction; complete serial-owner/Stop queue assembly and physical
qualification remain open.

The [joint owner mailbox](audit-0.6-joint-owner-mailbox.md) reserves independent Stop request and
completion storage while ordinary work is occupied. It preserves taken-request
custody, exact supersession/expiry evidence and completion backpressure. Native
owner/channel assembly, session liveness and physical acceptance remain open.

The [joint owner session gate](audit-0.6-joint-owner-session.md) binds control liveness to an exact
session incarnation and finite locally sampled silence deadline. Authority loss
rejects queued motion, denies background bus traffic and can permanently abort
partial native writes while retaining uncertainty. Separately authorized Stop
remains eligible; complete owner assembly and physical acceptance remain open.

The [authority-guarded XL330 executor](audit-0.6-xl330-guarded-io.md) checks the exact owner
session before and after each native operation. Denial closes without retries,
preserves known partial writes and forbids a rejected post-read ACK. Complete
serial-owner/channel assembly and physical qualification remain open.

The [direct XL330 owner binding](audit-0.6-xl330-owner-binding.md) compares complete typed command,
permit evidence and retained cutoff before native progression, deriving its Stop
lane from the actual request. Mismatched custody closes before I/O; bounded
cross-thread/serial assembly and physical qualification remain open.

The [joint control/owner exchange](audit-0.6-joint-owner-exchange.md) now separates unique non-cloneable
roles around fixed ordinary/Stop/completion storage. One nonwaiting access attempt
and locally serialized clock sampling preserve peer-loss and completion uncertainty.
Production serial lifecycle and physical qualification remain open.


The [XL330 exchange binding](audit-0.6-xl330-exchange-binding.md) gates each native operation
before and after I/O with locally serialized actual samples, releasing shared
custody before native Read/Write. Contention remains an authority failure; partial
physical progress and missing outcomes are retained without resend or fake ACK.
Production serial worker assembly and physical qualification remain open.


The [cached joint HAL endpoint](audit-0.6-joint-cached-endpoint.md) now reads owner-acquired
state/health through fixed storage, preserving acquisition/source/version/validity
and independently bounded ages. The native owner rechecks those same ages at
handoff; immutable inhibition preserves separately permitted Stop eligibility.
Production serial lifecycle, physical commissioning and real-drive acceptance
remain open.


The [retained XL330 transaction transition](audit-0.6-xl330-continuous-transactions.md)
now reuses the same sole native resource after settled successful work, with exact
new custody and one bounded quiet check. Residual input or any failed transaction
is permanently isolated without reopen/retry. Full serial worker scheduling and
physical qualification remain open.


The [XL330 native command owner](audit-0.6-xl330-owner-settlement.md) now holds one exact
completion through backpressure, publishes before taking more native work, and
settles accepted custody after bus isolation without inventing fault timestamps
or Stop ACKs. Feedback acquisition, physical startup and hardware qualification
remain open.


The [bounded XL330 native feedback read](audit-0.6-xl330-native-read.md) now retains
causal raw feedback and explicit local first-offer/reception times under owner
gates. It does not relabel reception as sensor acquisition or publish readiness.
Time qualification and real-drive acceptance remain open.

The [retained XL330 command/feedback owner](audit-0.6-xl330-owner-arbitration.md)
now arbitrates both transactions on one native resource. In-flight reads finish
before queued Stop; raw feedback retention cannot block commands. Residual bytes
and read faults isolate the bus without retry or invented acquisition time.
Physical timing, startup and real-drive acceptance remain open.

The [XL330 feedback publication binding](audit-0.6-xl330-feedback-binding.md)
now checks published measurements against the exact retained raw record and
rejects contradictory acquisition clocks. Success returns original causal
evidence and clears the slot; independent physical timing qualification remains
required.

The [bounded XL330 feedback cadence](audit-0.6-xl330-feedback-cadence.md)
now skips missed release periods without backlog and prioritizes existing command
work. A queued Stop can defer an unsent READ; started frames retain their original
deadline. Actual serial scheduling and physical qualification remain open.

The [first joint feedback source binding](audit-0.6-joint-first-source-binding.md)
now rejects a wrong configured source during the first publication, before it
can enter the cache. Original raw evidence and separately permitted Stop remain
available; corrected publication cannot reset the source fault.

The [native joint owner/runtime composition](audit-0.6-joint-native-spine.md)
now exercises the full Skill-to-receipt spine on a real nonblocking kernel stream,
including measured stationary Stop, cancellation and causal replay. Worker gains
only a hardware test dependency; physical serial startup and acceptance remain
open.

The [native joint failure composition](audit-0.6-joint-native-failure-spine.md)
now preserves an actual written command after response-channel EOF or corrupt ACK,
records rejected fallback Stop, and replays physical uncertainty without task
success or implicit resend. Actual drive fault acceptance remains open.

The [XL330 fault handoff evidence](audit-0.6-xl330-fault-handoff.md) now retains
the original authorized first-offer sample separately from last verified time
and later failure publication. A zero reported write prefix cannot erase possible
native effects; preparation failure cannot manufacture a handoff.


The [finite visual supervisor entry](audit-0.7-visual-supervisor-entry.md) now runs
the approved independent-template, entity-only worker session from the existing
supervisor executable. Complete evidence is acknowledged before child drain;
original three-stream recordings reopen through the independent Agent SDK.
Both platforms pass 1,675 tests and 68 native worker matrices with matching
frozen source. No dependency boundaries changed. See the
[run guide](visual-simulation-entry.md). Real cameras/hardware, remaining failure
profiles and the separate public CLI dependency proposal remain open.


The [visual task-deadline evidence](audit-0.7-visual-task-deadline.md) now delivers
the original Failed/DeadlineExceeded outcome after a verified permitted Stop,
including late normal-Stop verification with its original source checks and a
separate reserved Stop. An actual supervised 100ms task proves complete original
evidence, exact final acknowledgement, non-success child exit and independent
SDK Terminal replay. Both platforms pass 1,676 tests, 69 native worker tests and
70 exact behavior markers with 537 matching frozen inputs. Unknown failure
combinations and physical sensor/hardware qualification remain open.


The [deadline Stop lifecycle evidence](audit-0.7-visual-secondary-stop.md) retains
valid original heartbeats and one AlreadyStopping request at the two actual
feedback polling boundaries. A cancellation retires later polling; original
lease checks remain strict, and the original task failure and sole reserved
Stop are unchanged. Thirteen native cases and counterexamples cover heartbeat
before/after feedback, both boundaries and heartbeat then cancellation. An
actual supervised deadline heartbeat gap was reproduced and repaired; earlier
independent concurrent rejection is not claimed resolved. Final serial macOS
and Linux qualification passes 1,676 tests/37 groups each, 69 native worker tests
and 72 exact markers, with 537 matching inputs and two existing source changes.
Physical sensor/hardware, other failure combinations and concurrent qualification
remain open; the full vision goal remains active.


The [World receipt diagnostics](audit-0.7-world-receipt-diagnostics.md) now preserve
original protocol errors and distinguish receipt mode, presence, witness and
sealed-history rejections. Fourteen native counterexamples prove exact causes,
unchanged prefixes, no final ACK and poisoned retries without relaxing safety.
Final serial qualification passes 1,677 tests/37 groups on each platform, 70 native
worker tests and 73 exact markers with 537 matching inputs. The historical
concurrent rejection was not reproduced and is not claimed fixed. Real sensor/
hardware qualification and unproven failure combinations remain open; the full
vision goal remains active.


The [terminal sender error preservation](audit-0.7-visual-terminal-proof-errors.md)
retains both original execution failure and rejected owner proof through later
cleanup failures. Existing archive, delivery refusal and non-success behavior
remain strict; valid terminal proof permits evidence delivery without task
success. Success and local mode never consult terminal delivery proof. Real
sensor/hardware qualification and unproven failure profiles remain open.


The [source/grant boundary evidence](audit-0.7-visual-source-grant-boundary.md)
covers nine native cases across original grant expiry and command/feedback
stages. A delayed task can prove an authorized Stop before the grant expires;
after exclusive expiry, fallback permit refusal remains physical uncertainty,
with no fabricated Stop feedback or final ACK. Production authority and safety
rules are unchanged. Hardware fault safety and real sensor qualification remain
open; the full vision goal remains active.


The [visual deployment replay](audit-0.7-visual-deployment-replay.md) joins the
original candidate and its exact native use interval to an independently scoped,
closed finite load/unload history and the original causal physical/World/calibration
archive. Default replay keeps deployment not evaluated; explicit options report
verified_original_interval. Both platforms pass 1,685 tests in final serial runs
and actual supervised deployment joins. A first macOS concurrent session test
ended with UnexpectedEof; its root cause remains open and is not claimed fixed.
Raw output bytes, native rerun, current health, authenticity, real sensors and
hardware retain their separate qualification scope. The full goal remains active.


The [ingress decision clock](audit-0.7-visual-ingress-clock.md) samples decision
time after dequeueing the trusted bounded signal, preserving its original receipt
stamp. A deterministic native owner matrix reproduces the earlier false-future
rejection and proves that genuinely future receipts remain rejected. Original
source/grant/lease/task deadlines and Stop evidence remain strict. Final full
runs pass 1,686 tests on each platform (macOS two threads, Linux one). The earlier
UnexpectedEof was not reproduced; its causal attribution remains unproven.
[Failure capture](audit-0.7-visual-session-diagnostics.md) preserves bounded child
diagnostics and original archive copies without promoting them to safety proof.


The [offline visual reproduction](audit-0.7-visual-offline-replay.md) now reads
actual closed supervisor/worker recordings, validates the original staged request,
RGB/tensor/full-output digests, reloads the frozen model through its known-answer
gate, and compares every probability bit and the complete historical projection.
A rehashed changed output is still refused. An actual deadline failure stays
Terminal; no device, World publication or new authority is created. Both platforms
pass 1,688 tests/37 groups with 539 matching inputs and actual native replay.
macOS completes all four Rust gates; the fixed Linux image runs check/test and
lacks the formatting/lint tools. Real sensors/hardware, public Agent composition,
other unproven failure profiles and the earlier EOF attribution remain open.


The next reviewed gap is the public Agent path across the actual visual process
boundary. Existing native Agent motion tests compose the action path in-process;
the actual visual worker currently exposes the internal entity call. The
[concrete public integration proposal](proposal-0.7-public-visual-agent-process.md)
would reuse the SDK in the existing worker/supervisor with two inward dependency
edges, preserving the full selected World record, bounded admission, sole owner,
original physical validation and public receipt. It awaits explicit architecture
approval; no production dependency or source implementation has changed.
Three paired native diagnostic rounds on the final qualified executable passed
without reproducing the historical EOF; its root cause remains unproven.


The [original visual event inspection](audit-0.7-visual-original-events.md) now
prints every trusted World/calibration/physical event with both historical times,
clocks, causal identities and exact payloads after all requested joins succeed.
Producer ordering is preserved; no cross-clock chronology is invented. Output
failure has no complete tail, and named path values equal to `--events` preserve
compatibility. Final full runs pass 1,692 tests/37 groups on each platform with
539 unchanged matching inputs, all 84 native markers and actual independent SDK
inspection. This extends the existing offline example; the public Agent process
proposal still awaits approval, and the complete vision remains active.


The [repeatable visual qualification tool](audit-0.7-visual-qualification-tool.md)
now composes the existing actual supervisor, independent SDK deployment/original
inspection and native historical reproduction in one bounded offline command.
It retains hashes and original logs, refuses overwrite, stops on failed stages
and scopes cleanup to owned POSIX groups. Final macOS native success, invalid-model
and existing-directory cases pass, plus five failure tests. All 539 previously
qualified Rust/frozen inputs remain unchanged; Linux tool/hardware qualification
is not claimed. The full vision remains active.


The same frozen visual qualification tool now passes actual Linux native
execution, SDK original deployment/event inspection and complete historical
model reproduction. Success, invalid model, existing-directory refusal and all
five failure tests pass. The fixed Rust compiler image builds the binaries; a
separate fixed Python3.10 Debian13 arm64 image executes them without networking.
All original evidence/log hashes and 541 source inputs remain unchanged, and
both owned containers are independently confirmed absent. See the
[updated tool audit](audit-0.7-visual-qualification-tool.md); this is tool-specific
qualification, not new full-workspace/hardware/public-Agent qualification.


The [public visual boundary audit](audit-0.7-public-visual-boundary.md) now checks
the existing exact-selection codec, trusted one-owner handoff and current
scene/session validation against the actual worker transport and production
dependency metadata. The worker still exposes only the internal entity request.
The next integration requires the concrete proposal's two Agent dependency edges
and actual public discovery/state/invocation/receipt process qualification.
That architecture approval remains pending; internal calls and offline tooling
are not substitutes for this missing requirement.


The owner explicitly approved the public visual Agent process proposal on
2026-10-04. Worker/supervisor Agent dependency edges, machine declarations and
the engineering contract are now applied. The new parent binding joins the full
public selection/request window and Accepted identities to original prepared
evidence; ten request and four acceptance substitutions are refused. Both
platforms pass 1,692 tests/37 groups with 539 matching inputs and 85 native
markers, retaining actual internal execution/replay compatibility. See the
[call binding audit](audit-0.7-public-visual-call-binding.md). Actual public process
composition remains in progress; its lease/allocator identities must preserve
the SDK contracts and cannot be bypassed by the internal entity route.


The public visual Agent handoff now preserves a commissioned reader/writer's
identity, sequence and bounded buffers across private/public/private transitions.
Trusted pending World reads retain the SDK request without claiming execution;
backdated owner admission is rejected before recording and leaves a valid retry.
Four added behavioral cases and the original disconnected-owner case pass on
both platforms: 1,696 tests/37 groups, 539 matching unchanged inputs and all
85 native markers. Existing internal process execution, original event inspection
and native reproduction remain compatible. See the [handoff audit](audit-0.7-public-visual-agent-handoff.md).
The actual public process mode and lease/liveness composition remain in progress.

The explicit public World owner admission can now use a separately commissioned
control lease within the same semantic session and clock. The original exact-lease
entry stays strict; semantic deadline, expiry, revocation and the one-time claim
remain authoritative. A native RGB/public SDK/sole simulated device test proves
movement followed by exclusive shorter-watchdog expiry, measured Stop, original
Terminal replay and a public Failed receipt. Both platforms pass 1,700 tests/37
groups with 539 identical unchanged inputs; previous real internal process
execution and reproduction remain compatible. See the [control lease audit](audit-0.7-public-visual-control-lease.md).
Actual public process composition remains in progress.

2026-10-04 后续检查点：实际公开 worker 的发现、World 读取、原 SDK 完整
调用、可信 owner、停止与最终 ACK 后公共回执已通过真实子进程十一类场景。
双平台各1703项/37组、542一致输入，原模式兼容资格通过。见
[实际 worker 验收](audit-0.7-public-visual-worker-process.md)。新公共 supervisor
仍待接入，完整方案及原愿景继续实施；无需再认可同一方案。

2026-10-04 后续检查点：新公开实际 supervisor/worker 入口已通过，含原
完整选择、独立物理验收/精确最终 ACK、公共回执匹配与回收。取消/关停/
任务到期保留非成功，独立新公开记录 SDK/原生4096位/全原事件检查通过。
双平台各1707项/37组、546一致输入。见
[实际 supervisor 验收](audit-0.7-public-visual-supervisor-process.md)。
继续公开新模式故障/公共回执丢失及篡改矩阵，原完整愿景仍 active。


2026-10-04 后续检查点：公开实际进程最终回执故障通过一个透明控制及十三
个真实传输故障场景；原停稳/最终ACK和原Completed记录保留，破坏的公共
回执不能返回联合成功。借用Event ID消除重复扫描中的整份事件复制，规则
和生产期限不变。双平台串行各1709项/37组、547一致且不变输入；独立新
公开入口、SDK/原生4096位/全部原事件通过。并发失败因果定位仍未完整完成。
见[真实传输故障验收](audit-0.7-public-visual-wire-faults.md)。完整愿景仍 active。


2026-10-04 后续 SDK 检查点：现有 Agent state 提供按真正决策时刻选择原 World
实体的窄接口，拒绝过期、回溯时间及上下文身份替换，保持完整原记录。既有
World/native/实际父端请求组合通过；当前单次父端仍使用原 read instant，
不能视为真实 GPT 等待或持续自主闭环。双平台串行各1711项/37组、547一致且
不变输入通过；Mac四项Rust检查、Linux固定离线check/test、原DTO/依赖图、
实际入口及原生/SDK独立重现通过。详见[延迟选择验收](audit-0.8-delayed-world-selection.md)。
[真实GPT多步骤仿真方案](proposal-0.8-real-gpt-autonomous-simulation.md)已形成，
新增适配器/持续任务边界待针对该方案认可；API key未配置，整体愿景继续 active。

同一最终源码的后续四线程并发Worker复核：Mac/Linux各150项、89条原生
矩阵通过，生产期限未改，547输入仍一致；范围限Worker target及其实际
子进程，不等于整仓库所有target并发资格或历史故障完整根因已定位。
详细原日志、hash、命名场景及容器回收证据见上述延迟选择验收的并发章节。


2026-10-04 新GPT架构已获明确认可，开始按方案实施。独立OpenAI adapter已
具备有界HTTPS、strict工具提案、原call identity/continuation、失败关闭和
原SDK World绑定，供应商/认证/网络只在新适配器；Supervisor新向内依赖和
机器图约束同步。双平台串行整仓库各1726项/38组、556一致且不变输入，
原实际视觉/SDK/原生重放保持通过。详见[外部适配器验收](audit-0.8-openai-adapter.md)。
15项新测试使用明确loopback协议替身，不能代替真实GPT；持续设备多步任务、
父任务预算/持久证据、生产GPT入口、真实API、Memory与实机继续实施，整体
愿景未完成。此前方案待认可状态已由本次明确认可解除，不再重复申请。


同次认可实施继续补齐自主任务声明和原task累计预算：原目标/身份/期限保持
不变，模型失败与replanning不退款或重置额度，拒绝超限/过期/倒退时间。
任务预算检查点双平台串行整仓库各1732项/38组、559一致且不变输入通过，原视觉真实
进程和原SDK/native重现保持通过。见[任务声明与预算验收](audit-0.8-task-contract-budget.md)。
这是coordinator基础，不是持续多步执行、实际返回home或真实GPT的成功证明；
后续生产task owner/context/记录、真实API和Memory/实机继续按已认可范围实施。


### 有界自主子计划协调检查点（2026-10-05）

TaskPlanCoordinator已复用原sealed SkillPlanCoordinator/ChildSettlement，保留
原任务预算/期限，拒绝并发与跨计划身份重放；失败后新计划共同消耗运动和
恢复额度，额度不足不部分扣费。取消及原task/lease到期关闭后续动作，
迟到success不能重开；single入口明确单primary，原多步骤builder规则不变。
子计划协调检查点双平台串行整仓库各1741项/38组通过，561个选定输入一致且不变。
见[任务协调验收](audit-0.8-task-plan-coordinator.md)。持续同一设备、World联合结算、home完成
判定、真实GPT及持久任务记录仍待整合；阶段A与完整愿景均未完成。


### World子动作可信结算检查点（2026-10-05）

WorldChildSettlementAdapter已将普通World来源联合回放、视觉World/校准/
物理三流联合回放接到原ChildSettlement分类；不完整来源、错误身份、未
结束执行及缺少独立校准不能生成可信结算。已有实际native/Sim动作在原
档案重开后验证原身份/时刻的VerifiedSuccess，拒绝后原记录保持有效。
当前最终双平台串行整仓库各1744项/38组通过，561一致且不变选定输入，
90原生标识各一次。见[World结算验收](audit-0.8-world-child-settlement.md)。持续同一设备多步、
home任务完成判定、真实GPT和完整愿景仍未完成；检查点不替代阶段A验收。


### 访问并返回原起点的可信完成判定检查点（2026-10-05）

VisitAndReturnEvaluator已固定原始起点，累计无顺序访问事实，要求最后新鲜
实际反馈证明返回原pose且停稳；完整原IntentProposal与原task/子回执一致，
其他principal、重复/旧反馈、移位home和取消后迟到成功不能完成任务。接受
延迟事实推进任务时刻，后续动作不能倒退；最终完成关闭后续工作。
双平台串行整仓库各1750项/38组通过，563个选定输入一致且不变，91个原生
标识各一次。见[目标完成判定验收](audit-0.8-visit-return-goal.md)。6项新目标场景为受控fixture，
实际native/Sim原档案证明完整outcome提取；持续同一设备多步任务、SDK/
持久记录和真实GPT闭环仍待接入，阶段A及完整愿景尚未完成。


### 持续仿真设备与提交前拒绝检查点（2026-10-05）

同一个SimMobileBase现可沿原任务累计预算连续执行World子动作，保留真实
pose、时钟和状态版本，访问两个目标后由可信完成判定确认返回原测量起点
且停稳。提交前真实过期拒绝保留原原因与motion费用，新计划消耗recovery；
运动后取消、World变化和迟到目标反馈不能伪装成功。新增7个实际Sim场景
和1个实际Worker进程测试。机制入口明确model=none、task_acceptance=false。
原Mac/Linux验证批次各1758项/39组、570个选定输入一致且运行期间不变，
91个原生标识各一次；之后同工作区新增了已认可的0.9学习代码，因此这些
历史资格不能代表当前合并源码。见[持续仿真验收](audit-0.8-persistent-simulation-owner.md)。任务SDK/监督/
持久journal、真实GPT自行查询和恢复仍待接入，阶段A及完整愿景尚未完成。

### 0.9 已认可的仿真自主学习候选基础（2026-10-05）

[自主学习方案](proposal-0.9-autonomous-learning-simulation.md)已明确认可，开始
按既有 crate 职责扩展。core 增加有限参考候选与节奏/停顿契约；runtime
基于原停稳反馈适配身体目标，保留完整来源/版本/时刻，拒绝越界、过期和
必要速度超限。学习额度共用原任务总账，旧默认禁用。新增10项受控行为，
本机原生启用的完整合并源码1768项/39组通过，fmt/check/clippy通过，13crate
依赖声明通过；未另跑合并源码Linux。见[检查点](audit-0.9-learning-candidate-foundation.md)。
L0真实大脑入口/任务持久记录继续整合；搜索、隔离试演、舞蹈执行评估、
跨任务经验和视频理解尚未完成。此纯候选检查点不改变L0-L5的验收条件。


### 原任务声明格式与 SDK 绑定检查点（2026-10-05）

独立version=1的原任务声明格式已保留完整身份、原时间/目标和七类累计预算，
1024字节解码上限与canonical Protobuf拒绝未知/重复/截断字段。SDK后续投影
不能替换原合同或倒退接收时刻，旧任务学习额度仍为零。固定源码副本上，
双平台各8项新行为测试通过，Agent/protocol all-target编译、Mac局部格式、
原DTO生成和架构图核对通过。整仓库原测试各1776项通过，但运行期间同
目录发生Runifold迁移，最终原输入一致性失败；新Rust最低版本还触发旧core
静态检查错误，当前完整合并资格未通过。见[任务声明/SDK证据](audit-0.8-task-declaration-sdk.md)。
持续task通信、完整journal独立因果重开和实际模型自主恢复仍待接入。

### 0.10 Runifold provider bridge (2026-10-05)

Runifold 0.10.1 model/provider subset is confined to the existing external model
adapter. Supervisor composes an explicit provider/model and finite conversation;
core/runtime/Agent/device crates remain independent. OpenAI and DeepSeek have
separate credentials, no implicit fallback, and original tool-result identity,
finite context/token/call bounds, deadline and cancellation enforcement.

The development `--brain-sim` path now joins a real model to the persistent
mobile-base owner. A live `deepseek-flash` run chose the target order and completed
three verified actions including measured home and stationary final feedback.
This does not close 0.9 reference search, candidate creation, isolated learning
trials, persistent experience or video milestones. It does not qualify production
Agent authentication, durable recovery, hardware or AGI. See
[proposal](proposal-0.10-runifold-brain.md) and [audit](audit-0.10-runifold-brain.md).


### 原任务起点持久档案检查点（2026-10-05）

原任务完整声明和同一Sim owner的实测home现可在任何动作前保存、同步、关闭
并独立重开；保留原时间、来源、地图/机体frame及浮点正负零，拒绝腐坏、缺失
字段和覆盖已有完整/部分文件。记录失败直接退出，不继续动作。
固定源码双平台各1792项/43组通过，585个所选输入一致且检查期间不变；Mac
四项整仓库检查通过。最终共享目录中4个模型接入文件已继续变化，因此不能
将固定源码资格扩展至当前整个共享目录。见[原任务起点档案验收](audit-0.8-task-origin-archive.md)。
完整任务journal、模型自主规划/恢复和真实模型验收仍待实现；阶段A及完整愿景未完成。


### 原任务逐步物理/World档案检查点（2026-10-05）

明确持续仿真资格入口现在可创建新证据目录，在动作前保存原起点，每个
动作结束后、下一动作之前保存该步完整原物理Episode和当时World来源前缀。
逐文件同步、关闭、独立重开并联合因果重放；失败退出，已有目录/文件不覆盖。
真实进程测试证明重新checksum的旧来源替换仍被因果重放拒绝。
固定合并源码双平台各1797项/43组通过，590个所选输入一致且检查期间不变；
Mac四项整仓库检查通过。最终3个并行舞蹈试演文件已变化，本次归档代码不变，
所以不能将固定源码资格推广至当前整个共享目录。
见[逐步物理/World档案验收](audit-0.8-task-physical-archives.md)。完整任务
journal（模型调用/预算/计划/恢复/终态）、真实模型自主闭环和完整愿景仍待完成。

### 隔离舞蹈试演机制检查点（2026-10-05）

在原候选和身体适配基础上增加独立 SimMobileBase 试演，经过可信技能、安全、
资源与验证链，保留原执行事件和停顿采样，检查到达期限与原累计预算。
固定刺激资格不能代替 Runifold 参考检索、模型编舞、反馈修正或正式执行。
见[隔离试演验收](audit-0.9-isolated-dance-trial.md)。


### 原任务转换记录器检查点（2026-10-05）

任务协调器现保留原查询/模型等预算消耗、完整单步绑定、原能力准入、原
子结果与完整ledger、停止/期限和goal判定的有界只读历史。容量在启动时
按原预算分配；满/丢失后拒绝新决策和虚假完成，Stop和物理结算仍可处理。
实际同一Sim设备三步证明15条原查询→绑定→激活→结算→goal记录完整关联。
固定合并源码双平台各1811项/43组通过，591个所选输入一致且检查期间不变，
Mac四项整仓库检查通过；最终当前所选源码与验证副本完全一致。
见[任务转换记录器验收](audit-0.8-task-transition-journal.md)。这仍是运行时
内的原转换保留；显式持久编码、模型调用/去重及完整任务跨进程因果重开、
真实模型自主闭环与全部愿景继续实现，现有物理入口保持task_journal=false。


## 2026-10-05：原任务历史独立重放与视觉输入回收

新增有界原任务历史重建：以独立原契约/home/配置和封闭原物理结果，逐条重做预算、
计划、结算与目标判断，再比较原记录；篡改序号、预算、回执、完成标记、缺失/重复/
多余物理结果均拒绝。实际持续Sim验证正常完成、自然过期后的恢复和取消，重放
不驱动设备、不更新旧反馈。验证中修复最终Draining之前回收输入线程的退出竞态。
明确源码副本双平台各1817项/43组通过，Mac四项全仓库检查通过，原91个native标识
和SDK/原生/档案/通信故障资格保持通过；两次原Linux失败及脚本旧计数错误保留。
本次593个所选固定输入不包含共享目录后续学习改动，不能宣称当前全部合并代码
已获同一资格。见[原任务历史重放验收](audit-0.8-task-journal-replay.md)。完整持久任务/模型/context/
调用去重、生产任务通信、真实模型自主闭环、Memory、实机和全部愿景继续实施；
既有机械入口仍为model=none task_journal=false task_acceptance=false。

### 0.9 文本参考学习与正式平面仿真（2026-10-05）

已连接 Runifold 模型工具、有限公开 README 检索、参考身份绑定候选、隔离试演、
反馈改编和原仿真设备的正式执行；成功 episode 保存后重开回放，原预算不重置。
真实 DeepSeek 完成和受控越界后改编均已观察到；失败尝试如实关闭，尚无稳定性比例资格。
当前仅 8 秒加速平面动作，视频模仿、人形机器人、音乐节拍、跨任务经验库和认证
生产接入仍需实现。[范围和验收证据](audit-0.9-reference-learning-simulation.md)。


## 2026-10-06：原转换存储与解码接入检查点

运行时新增不授予执行权的原操作输入，结合封闭原物理结果重建记录并要求逐条完整
比较；实际 Sim 验证删除原回执而保留相同操作仍被拒绝。协议新增有界原起点与不透明
记录容器，具备规范编码、校验、独占发布、同步关闭重开和错误原因保留。
固定 957 文件副本在 macOS 四项全仓库检查通过，1,838 项测试/45 组、原 91 个
native 标识各一次；固定 protoc 35.1 的四份 DTO 与 13 crate 架构检查通过。
此资格不覆盖共享目录后续修改，也没有重取本轮 Linux 资格。
见[原转换存储与接入验收](audit-0.8-task-transition-storage.md)。记录内容的完整版本化编解码及实际 worker
保存/重开接入仍待完成，协议测试的不透明字节样本不能代替完整真实任务重放。
模型/context/调用去重、生产任务通信、Memory、实机及全部愿景保持活动目标。


## 2026-10-06：原转换完整编码与实际持久接入

World 任务现有八类 accepted 转换已有完整版本化编码；实际机械入口在每步结算后
独占保存原任务前缀，同步关闭重开，并以独立原物理结果重建且逐字节比较全部记录。
三个实际前缀保留 5/10/15 条转换；取消、过期恢复、能力拒绝、期限处理、完整回执
篡改和有符号零的物理位模式替换分别验证。没有在设备控制循环中加入文件读写。
固定 963 文件副本双平台各 1,844 项/45 组通过，Mac 四项全工作区检查通过，原
91 个 native 标识各一次；Linux 原 SDK/公开入口/档案导出继续通过。旧计数脚本
错误保留，原成功日志不变，仅接续未完成资格；两个容器已移除。复核时当前所选
源码与资格副本一致。见[完整转换编码与接入验收](audit-0.8-task-transition-codec.md)。
这补齐 accepted 转换记录，不等于完整任务 journal 或真实模型验收；模型/context/
调用去重、拒绝入口、生产任务认证和公共任务重开入口仍需接入。原模型自主闭环、
Memory、实机、真实感知和学习验收继续推进，整个愿景 goal 保持活动状态。


## 2026-10-06：模型调用与反馈的原记录门槛

Runifold Brain 新增任务/会话/原上下文/原期限绑定的有限记录器。原请求在模型调用前
独占保存、同步关闭重开；完整允许的规范化响应和接受决定保存后才返回提案，原工具
结果保存后才接续上下文。实际 `--brain-sim` 可选 `--record-directory ABS_NEW_DIR`；
记录失败、重复调用、取消后的迟到响应不能放行后续提案，原预算不复位。明文思考
内容不保存，供应商失败只保存类别。记录化会话拒绝旧的未记录入口，启动失败经过
停止和进程回收。未新增 crate、目录或依赖方向，仅明确启用原 Tokio 的 rt feature。
见[模型调用记录实施与验收](audit-0.8-brain-call-recording.md)。规范化对象记录不等于原 HTTP、完整任务 journal、
生产来源认证或跨进程恢复；真实模型、Memory、实机、真实感知与学习继续推进。

本轮固定 968 文件副本的 macOS 四项全工作区检查通过；双平台各 1,854 项/45 组，
零失败、零忽略，原 91 个 native 标识各一次。八项模型记录与两项监督入口新案例
通过；Linux 原 SDK、公开入口和档案资格继续通过，容器已移除。独立复核确认
资格代码与当前代码一致；详见上述记录验收说明，整个愿景 goal 仍保持活动状态。


## 2026-10-06：Brain 原任务前缀与物理历史接入

记录化 Brain 入口现将原 worker 起点、accepted 转换、查询的 World 来源和物理
子档案保存在模型记录目录的 worker 子目录。原身份/时钟/目标核对通过后才开始
模型请求；每次语义回应前原前缀保存、关闭重开、以独立原物理结果逐字节重建。
零动作预算与取消也能保存，反馈带原任务前缀引用，原 EOF 终态不重取时间。
运动中异常命令先实际停止和结算再失败，记录冲突不能放行新回应或动作。
见[Brain 任务前缀接入与验收](audit-0.8-brain-task-prefix.md)。模型/物理 InvocationId 的直接绑定、全部
拒绝记录、组合公共重开、生产认证和真实模型验收仍需完成，完整愿景保持活动目标。

本轮冻结 969 文件副本完成 macOS 四项全工作区检查；双平台各 1,859 项/45 组，
零失败、零忽略，原 91 个 native 标识各一次。四项新 Brain 实际子进程案例及原
设备/视觉/SDK 检查通过，容器已移除；复核时代码与资格输入一致。检查另确认
重复已满足目标和提前 home 仍需在可信 worker 的动作前拒绝，下一轮优先补齐。


## 2026-10-06：动作前拒绝已满足目标与提前返航

目标评估器新增只读候选约束，实际 worker 在申请/绑定新的物理步骤之前拒绝已验证
访问目标、提前 home、偏移原 home 和错误坐标系。拒绝不变更原事实、记录或动作
预算，Brain 反馈明确未执行，后续重新观察并更正仍可完成同一个原任务。领域、
持续 Sim 拥有者和实际记录化子进程均有行为证据；固定刺激不是模型自主验收。
见[动作前目标约束与验收](audit-0.8-goal-admission.md)。此变化不更新原档案重放语义或提供恢复权限，
调用身份绑定、组合重开、生产认证、真实模型和完整愿景继续推进。

本轮冻结 970 文件副本完成 macOS 四项全工作区检查；双平台各 1,862 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。三项新目标约束行为案例及原
设备/视觉/SDK/重放检查通过，容器已移除，独立复核确认编译输入一致。


## 2026-10-06：模型提案与原物理调用动作前绑定

状态公布 worker 预分配的下一 InvocationId；记录化 Brain 在提交之前把原
response/call ID、全部已接受参数和该身份同步保存并重开。worker 检查该身份
属于当前物理槽位，结果与原物理事件携带同一身份；原上下文、目标与安全检查
继续独立执行。记录失败阻止提交，旧身份配合新上下文也不会产生新动作。
见[模型提案与原物理调用绑定验收](audit-0.8-action-binding.md)。固定刺激只证明机制，完整去重、
公共组合重开、真实模型、Memory、硬件与全部愿景继续推进。

最终冻结 972 文件副本完成 macOS 四项全工作区检查；双平台各 1,866 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。四项新绑定行为案例及原
设备/视觉/SDK/回放检查通过，独立复核确认编译输入一致，专用容器已移除。


## 2026-10-06：原模型调用的重复提交返回原反馈

supervisor 提交完整原 task/session、response/call ID、参数与 InvocationId，worker
在首次动作前保留有限去重槽位；记录化路径先同步重开原请求，结算后保存原结果。
同参重复（含执行中和新状态后）返回原字节，异参拒绝，不增加物理步骤。原反馈
时间不会刷新，容量仍固定。见[原模型调用重复提交验收](audit-0.8-call-dedup.md)。公共组合重开、
完整拒绝与 delivery 记录、认证、真实模型、Memory、实机和全部愿景继续推进。

本轮冻结 974 文件副本完成 macOS 四项全工作区检查；双平台各 1,869 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。三项新去重案例和原入口/SDK/回放
均通过，独立复核确认编译输入一致。Linux 统计脚本修正后沿用原完整测试日志，
单独补充入口证据导出；两次专用容器均已移除。


## 2026-10-06：有界本地命令观察

原输入、已处理拒绝、重复响应及本地写入阶段接入原任务记录；执行中只保存有界内存，结算后写档案。公共单项只读格式可独立校验身份、时间、容量和原字节。见[命令观察验收](audit-0.8-command-observations.md)。组合完整重开、认证和全部失败覆盖仍需推进。

固定 976 文件完成 macOS 四项检查；最终 macOS 与 Linux 各 1,876 项 / 45 组，七项新增观察案例及原 91 个 native 标识通过。Linux 首次两个旧视觉接口案例发生超时/EOF，原日志保留；同一固定代码在 macOS 结束后的 Linux 单独全量复核通过，根因仍未确定。614 项编译输入一致，两次专用容器已移除。


## 2026-10-06：原命令历史的一致性检查

公共历史校验接入连续来源、独立计数、原时钟、输入/输出阶段与完整重复字节关联。开放输入和未结算本地输出仍显式保留；它不提供认证、物理结果或重新执行。见[命令历史验收](audit-0.8-command-history.md)。组合公共重开与完整愿景继续推进。

固定 978 原文件完成 macOS 四项全工作区检查：1,882 项 / 45 组，原 91 个 native 标识各一次。Linux 单独完成 protocol 203 项与实际 Brain 会话 14 项，六项新增历史案例双平台通过；此范围不称为 Linux 新全工作区资格。627 项 crate/资源/Cargo 输入与当前工作区一致，专用容器已移除；中间复核发现的等价空白输入误拒绝已修正，原源码及日志保留。


## 2026-10-06：有限命令 producer 的关闭

原接收线程独立报告数量、结束时间和原因，记录 producer 在已结算退出时保存原分配数量；未观察到 ingress 结束时保留不完整。公共关闭检查拒绝遗漏帧、开放阶段和晚到来源，不把上限或失败关闭称为任务成功。见[命令关闭验收](audit-0.8-command-close.md)。完整组合重开与愿景继续推进。

固定 980 原文件完成 macOS 格式/编译/严格检查；全工作区测试范围分阶段完成 1,888 项 / 45 组。首次脚本总时限退出后保留原 42 组，只补完同一源码尚未到达的三个目标；原日志及摘要保留。原 91 个 native 标识在完整组合日志各一次。Linux 单独完成 protocol 207 项与实际会话 16 项，六项新增关闭行为双平台通过；628 项编译与资源输入一致，专用容器已移除。

## 0.8 最终会话组件关联

最终关闭绑定原起点、最终任务/世界前缀与按序物理子档案的完整字节及数量，公共只读检查拒绝遗漏、调序和旧前缀替换。零来源保持没有世界对象，仍不等于任务因果证明或认证。见[会话组件关联验收](audit-0.8-session-component-binding.md)。完整愿景继续推进。

## 0.8 原会话只读因果重放

公开 worker 离线入口用独立原起点重开关闭、命令、最终任务/世界和物理子档案，重建物理结果与全部任务转换字节；重新计算摘要的虚假结果声明仍拒绝。重放不启动设备，不产生新执行，模型决策关联仍待完成。见[会话因果重放验收](audit-0.8-session-causal-replay.md)。完整愿景继续推进。

## 0.8 原模型动作关联

公共只读关联校验原请求/响应、接受决定和动作绑定的相同作用域、调用及六个参数，不把绑定记录当成当前执行许可。跨轮次原预算、状态来源和 worker 执行关联仍继续推进。见[模型动作关联验收](audit-0.8-model-action-association.md)。

原模型与 worker 命令回执的只读关联见 [验收记录](audit-0.8-worker-model-feedback-association.md)；关联不代表物理成功或完整模型因果重放。

公开组合离线入口见 [所选模型动作与物理任务重放验收](audit-0.8-combined-selected-replay.md)；整段模型历史仍单独标记未验证。

原模型预算与判断时刻的只读前缀校验见 [验收记录](audit-0.8-original-model-budget-prefix.md)；旧记录缺失依据时不视为已验证。

原模型消息续接的只读前缀校验见 [验收记录](audit-0.8-original-model-message-prefix.md)，完整模型历史仍待验证。

原模型记录生产端的精确结束范围见 [验收记录](audit-0.8-original-model-producer-close.md)；结束不替代模型语义、原来源或物理结果验证。

已封存模型历史的完整消息、原预算及原工具快照只读回放见 [验收记录](audit-0.8-closed-model-history-replay.md)；未完成尾部与未知原来源保持显式未知。

公开大脑入口现支持显式的一次可恢复场景变化，运行方式和边界见 [验收记录](audit-0.8-recoverable-scene-scenario.md)；受控刺激仍不替代真实模型恢复验收。

Worker 传输换行与原反馈正文的一致性修正见 [验收记录](audit-0.8-worker-feedback-frame-body.md)；保留正文原字节，不转换旧记录或放宽关联条件。

规划观察的原时钟、来源、坐标系与排他有效期见 [验收记录](audit-0.8-planning-observation-provenance.md)；查询新鲜度不等于当前动作权限。

模型规划所见的原始实体几何及实际场景变化见 [验收记录](audit-0.8-planning-scene-geometry.md)；几何是带来源的数据，不是执行命令。

完整模型历史与 Worker 原始动作反馈关联见 [验收记录](audit-0.8-whole-model-worker-feedback.md)；原模型结束状态与物理成功分别核对。

原始规划观察与消耗上下文关联见 [验收记录](audit-0.8-planning-observation-association.md)；关联不授予观察或执行权限。

GPT 原加密续接兼容见 [验收记录](audit-0.8-openai-encrypted-continuation.md)；保留完整必要续接，仍拒绝明文思考和未知供应商载荷。

实际 Worker 原观察与公共规划回放的正向验收见 [验收记录](audit-0.8-actual-worker-planning-replay.md)，模型决策仍为明确标注的受控输入。

2026-10-07 用户授权的 DeepSeek 真实模型正常任务及一次故障恢复通过，原模型/Worker 记录保存后独立回放通过，见 [验收记录](audit-0.8-deepseek-live-simulation.md)。这不是 OpenAI/GPT、Memory 或实机验收。
