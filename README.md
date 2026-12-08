# Kinetra

**The Rust runtime for Physical AI.**

Kinetra is an AI-native robot runtime that treats devices, state, models,
policies, skills, intents, capabilities, resources, safety, and episodes as
first-class concepts.

Its central boundary is simple:

```text
Agent / Operator
       |
       v
Skill Invocation
       |
       v
Typed Intent
       |
       v
Authority + Intent Safety
       |
       v
Policy / Controller
       |
       v
Command Safety
       |
       v
Device
       |
       v
Observation + Execution Receipt
```

Kinetra is not a Linux or RTOS kernel, a Rust rewrite of ROS 2, an AI training
framework, or a replacement for hardware safety systems. It is the runtime
boundary that turns untrusted, nondeterministic AI proposals into bounded,
observable, and recoverable physical execution.

## Architectural promises

1. AI never owns hardware.
2. Agents invoke skills and propose intents, not motor commands.
3. Real-time execution never depends on AI, a network, or a cloud service.
4. Safety has final execution authority.
5. Simulation and hardware implement the same contracts.
6. Every externally visible action is timestamped and attributable.
7. Every physical execution produces evidence.
8. Everything important is observable and replayable.

## Status

Kinetra has completed the portable **0.4.2** implementation after the
bounded bulk-data proposal was approved on 2026-09-04, and is now qualifying
the next cross-process boundary. The process-isolated MuJoCo qualification
remains the prior 0.4.1 native checkpoint. The 0.4.2 milestone adds validated
opaque bulk descriptors, fixed-capacity in-process pools, model-side deadline
and lineage checks, and a transport-neutral cross-process reference contract
for qualification. The qualification phase now also has a bounded,
supervisor-owned segment registry for publisher loss, reader leases, and
retryable cleanup outcomes; it does not add a cross-process transport
implementation. An isolated Zenoh 1.10.0 qualification fixture now proves
same-host SHM borrowed delivery and explicit copy fallback while remaining
outside the portable workspace; provider lifetime, crash smoke, and receipt
binding are covered there, but macOS orphan cleanup and production adapter
selection remain gated. The candidate's success, identity, digest, publisher
loss, and abort scenarios are now replayable through a bounded qualification
matrix script with retained per-case logs.
The first V0.5 resource foundation is portable as well: typed resource
identity, owner, generation, sharing mode, fixed-capacity admission, bounded
shared-reader leases, explicit expiry, and owner-checked release are covered by
runtime tests. Fixed-array bundle admission and release are now all-or-nothing:
one conflict, missing lease, duplicate resource, or wrong owner leaves the
other reservations unchanged. The portable
`ExecutionPermit::issue_with_resource` path now
binds a lease to the same execution and full permit interval; private protocol
version `1.2` serializes that lease in both permit issuance and use evidence
with strict decode and replay checks. The portable motion and gripper workers
now reserve their actuator resource from a fixed local registry before permit
issuance; cross-process arbitration and parallel admission remain deployment
work. Managed model descriptors can now bind logical CPU threads, byte-scale
RAM or VRAM, and compute or accelerator execution slots to role-indexed
resource requirements. The local arbiter admits every configured role as one
fixed, all-or-nothing bundle for the inference window. Motion and heterogeneous
runners reject missing, substituted, stale, insufficient, or deadline-short
leases before calling the backend; successful motion receipts retain the full
lease set. Private protocol `1.2` widens resource quantities to `u64`, so
memory evidence is not truncated at 4 GiB. Durable heterogeneous model
receipts and cross-process model arbitration remain open V0.6 work. Local
model lifecycle ownership is now explicit: one bounded deployment manager
loads and validates a candidate before cutover, retains one warm rollback
revision, requires an exclusive deployment-coordinator lease, fails closed on
resource or backend errors, and records every accepted or rejected mutation in
a bounded causal receipt ring. Explicit active/rollback unload and rollback do
not expose the backend or any actuator handle; see the
[local model deployment audit](docs/audit-0.6-model-deployment.md).
Deployment receipts can now be sealed as a bounded Protobuf journal, saved
outside control execution, and reopened to validate resource provenance and
reconstruct revision selection. Offline physical replay can also cross-check
each selected motion-model revision against the deployment interval that made
it active, preserving ordinary safety and outcome validation. See the
[recording and replay audit](docs/audit-0.6-deployment-journal.md).
An incremental writer now records each deployment receipt before ring overwrite;
recovery distinguishes a sealed stream from an unfinished or torn-tail prefix.
It never restarts a model or actuator. See the
[incremental recording audit](docs/audit-0.6-deployment-stream.md).
A bounded background recorder now hands receipts to a single file-writing
thread without waiting for disk; queue loss prevents a successful seal and
completion is acknowledged separately. See the
[background recording contract](docs/audit-0.6-background-deployment-recording.md).
`ModelDeploymentManager::new_recorded` now owns that bounded handoff and
automatically submits emitted receipts, including rejected attempts, until loss
permanently invalidates that recording segment.
Recording failure is observable separately from actual model outcome. Explicit
finish requires unloaded slots and permanently closes deployment admission;
only the background task can acknowledge durable completion.
An independent, bounded Episode file now joins physical events with optional
identity-matched deployment history. The supervisor's explicit `--archive` option
saves completed retained evidence after worker shutdown; the offline
`episode_archive` example validates and replays files without re-execution.
For a saved three-stream visual episode, provide a separately reviewed configuration:

```bash
cargo run -p kinetra-agent --example episode_archive -- \
  --visual /absolute/path/visual-episode.pb --trust /absolute/path/reviewed-trust.pb
```

The tool validates configuration before opening the episode, then runs the SDK's
joint World/calibration/physical replay. Its output distinguishes task completion
from failed/cancelled termination and reports physical verification separately.
It does not load a model or execute devices. The explicitly printed validation
scope excludes raw sensor/model rerun and optional model deployment attribution.
See the [visual replay tool audit](docs/audit-0.7-visual-replay-entry.md).

To check a saved output metadata record against the replayed task, append
`--output /absolute/path/output-metadata.pb`. The tool opens this file only after
joint replay succeeds and rejects a corrupt or foreign episode/publication record
before printing any success diagnostics. It prints the bound output SHA separately;
`raw_output=not_evaluated native_rerun=not_evaluated` makes clear that this command
has not checked raw probabilities or rerun a model. See the
[output command audit](docs/audit-0.7-visual-output-command.md).


The ONNX adapter also provides fixed raw image/tensor retention and offline native
rerun with caller-supplied original typed metadata. File reload preserves original
time and validity. This is separate from the archive tool; automatic episode
payload indexing and a model-rerun command remain open. See the
[raw retention audit](docs/audit-0.7-visual-raw-retention.md). Archived visual publications now also restore the original
request and locate digest-named raw files for native rerun; the independent profile
and historical read time remain required. See the
[archive/raw join audit](docs/audit-0.7-visual-archive-raw-join.md). Full native probability tensors can also be saved with
sealed episode/publication metadata and compared bit-for-bit after native rerun;
see the [complete visual output audit](docs/audit-0.7-complete-visual-output.md). The public SDK now includes
bounded output metadata capture and joint-replay-before-output-read composition;
raw data retention and native rerun remain separate model-worker responsibilities.
See the [SDK output recording audit](docs/audit-0.7-sdk-output-recording.md).
Original input retention time can now be saved separately with exact episode and
canonical publication binding, then checked before restoring raw files. Existing
native consumers use the reopened record rather than resupplying a fixture time.
This is accepted-publication evidence export, not a production all-input journal
or proof of camera acquisition time. See the
[input capture audit](docs/audit-0.7-visual-input-capture.md).
The ONNX adapter also exposes one historical reproduction operation that requires
an exact retained request and reviewed descriptor, verifies every output bit and
recomputes the full projection before returning evidence. Native archive consumers
use it directly; a user-facing native rerun command remains pending. See the
[public native replay audit](docs/audit-0.7-public-native-visual-replay.md).



See the [archive audit](docs/audit-0.6-episode-archive.md). Private protocol `1.3`
now preserves deadline and safety-intervention events. The executable deadline
and workspace-clamp paths retain verified-stop terminal evidence and replay
offline; unqualified terminal shapes remain fail-closed. See the
[terminal-evidence qualification](docs/audit-0.6-terminal-evidence.md).
Private protocol `1.4` additionally retains session-lease expiry before
admission. The parent validates its cause without claiming a physical stop;
foreign-session leases are rejected before Skill admission. See the
[admission evidence qualification](docs/audit-0.6-admission-evidence.md).
Private protocol `1.5` adds typed joint state observations, preserving signed
angle, velocity and current with source, version and validity. See the
[joint observation evidence audit](docs/audit-0.6-joint-observation-events.md).
Private protocol `1.6` additionally preserves joint Skill proposals with explicit
target angles and causal identity. See the
[joint proposal evidence audit](docs/audit-0.6-joint-proposal-events.md).
Private protocol `1.7` adds typed command and bounded dispatch-window evidence; see
the [joint command evidence audit](docs/audit-0.6-joint-command-events.md).
Private protocol `1.8` preserves independent Stop reservations; see the
[joint Stop reservation audit](docs/audit-0.6-joint-stop-reservation.md).
Private protocol `1.9` distinguishes normal-arrival Stop submission; see the
[arrival Stop replay audit](docs/audit-0.6-joint-arrival-stop-replay.md).
Private protocol `1.10` preserves accepted joint owner failure and supersession
results with separate occurrence and reception times; see the
[joint completion evidence audit](docs/audit-0.6-joint-completion-events.md).
Private protocol `1.11` additionally records joint holding expiry with independently
recomputed replay deadlines; see the [holding-expiry audit](docs/audit-0.6-joint-holding-events.md).
Private protocol `1.12` binds fault recovery to its independently submitted Stop.
Holding-expiry recovery can now replay verified stopping with a failed-task terminal;
see the [holding-recovery audit](docs/audit-0.6-joint-holding-recovery.md).
Private protocol `1.13` records holding-recovery Stop completion/observation
timeouts using the bound Stop and existing typed deadline event. Late owner
results remain replayable without reviving a timed-out flight.
Private protocol `1.14` adds failed-task terminals for unverified holding recovery.
The terminal does not wait for owner replies and does not prove physical stopping;
late replies extend the evidence history without changing the task outcome.
Private protocol `1.18` connects timely owner-failure reports to independent Stop
recording and replay, including failed Stop adoption and late ACKs without task
success; see the [owner-recovery audit](docs/audit-0.6-joint-owner-recovery.md).
Private protocol `1.19` retains explicit joint ACK reception and feedback comparison
times. Delayed capture remains valid, while missing or backdated operation times
cannot establish physical completion; see the [control-time audit](docs/audit-0.6-joint-control-times.md).
Private protocol `1.20` adds exact action/phase and separate detection/supervision
times for timeout evidence. The evidence contract is described in the
[timeout-evidence audit](docs/audit-0.6-joint-timeout-evidence.md).
Private protocol `1.21` records and causally replays primary timeout Stop recovery,
including late replies and adopted Stop deadlines; see the
[primary timeout recovery audit](docs/audit-0.6-primary-timeout-recovery.md).
The inference runner now samples host-clock timestamps around live backend
load, validation, motion/state inference, and unload. Queue-expired work never
enters inference, and actual late completion cannot be reported as on-time.
This is a prerequisite for model bootstrap. The deployment manager now exposes
observed motion/state inference and preserves its last trustworthy time fence.
Deployment receipts can also retain actual failures beyond lease expiry without
authorizing late commits; see the
[deployment clock evidence audit](docs/audit-0.6-deployment-clock-evidence.md).
Failed candidate cleanup now retains its backend owner, blocks further loads,
and supports explicitly admitted cleanup retries without blocking active-model
shutdown. Recorded history reconstructs this pending obligation; see the
[candidate cleanup audit](docs/audit-0.6-candidate-cleanup.md).
Cleanup retries now sample actual completion, retain backend results across
clock faults, and finalize the original causal attempt after clock recovery.
Expired admission cannot authorize cleanup commit; see the
[observed cleanup audit](docs/audit-0.6-observed-cleanup.md).
Observed initial loading and upgrade now check deadlines between backend stages
and recheck health/lease at actual cutover after coordinator release. Clock
recovery never resumes promotion; see the [observed deployment
audit](docs/audit-0.6-observed-load.md). Observed active/rollback shutdown now
retains results across clock faults without repeating backend unload; observed
rollback rechecks health and lease at cutover and never promotes during recovery.
The full deployment lifecycle reopens from bounded file recording, and native
ONNX loading/shutdown uses live host observations; see the
[observed selection audit](docs/audit-0.6-observed-selection.md).
The deterministic worker now supports [explicit native model bootstrap](docs/audit-0.6-worker-model-bootstrap.md):
load/validate and persist startup before discovery, retain native ownership away
from control, then unload and seal recording after control exits. The supervisor
accepts explicit runtime/artifact/recording paths; no native library is inherited
from the environment. After cleanup, the supervisor now
[validates the sealed recording](docs/audit-0.6-supervisor-model-recording.md)
against the exact worker generation and committed load/unload before reporting
its model recording path. This is optional model residency, **not learned-policy
execution**: motion still uses the rule policy. The actuator-owning loop now
accepts [already available model results](docs/audit-0.6-model-control.md) through
the mandatory supervisor and existing command-safety/permit path. Missing results
can be explicitly abandoned for rule fallback without waiting or inventing a
backend timeout. A [single-flight inference task](docs/audit-0.6-model-task.md)
now exclusively owns native load/inference/unload and exchanges exact typed
requests/results over preallocated one-slot lanes. Late results must be retired
before another submission; control never waits for the worker. The
[control-owner handoff](docs/audit-0.6-control-handoff.md) now transfers that
non-cloneable endpoint exactly once to the real actuator thread. Its host timer
skips obsolete releases without catch-up bursts, and critical-command processing
has a fixed per-cycle budget. Native cleanup remains outside control. The
[host motion owner](docs/audit-0.6-host-worker.md) now composes the actual
`ActiveMotion` implementation with native inference and host-clock simulation,
including nonblocking selection, late retirement and bounded recording stops.
The supported supervisor demonstration still uses the rule policy: its strict
fixed-simulation validator cannot yet accept host/model events. The
[parent replay boundary proposal](docs/proposal-0.6-host-replay-boundary.md)
awaits approval before that mode is exposed. See the
[observed model clock audit](docs/audit-0.6-observed-model-clock.md).
The motion loop also supports [post-acquisition observation timing](docs/audit-0.6-observed-observation.md):
it samples recording time after the device read and retains the exact read across
completion-clock faults without reading again. Deferred observations and model
completions preserve source occurrence time while replay checks their causal
ACK/request rather than imposing a false order against unrelated heartbeats.
The [dispatch-boundary clock gate](docs/audit-0.6-dispatch-clock.md) now requires
each motion adapter to provide its clock sample after permit-use recording.
Normal, model-selected and fallback actions all recheck permit expiry before the
device call, and ACK/events bind the sampled time. Deterministic adapters retain
their explicit virtual timeline. This does not convert simulation time into host
time or complete live model-policy integration. An [observed stage path](docs/audit-0.6-observed-stages.md)
now samples policy, command-safety and permit-use entry times in the actuator-owning
loop, with intervening session/deadline checks and independently sampled stop
fallbacks. A [clock-paced planar simulator](docs/audit-0.6-clocked-simulation.md)
now uses a caller-owned clock for dispatch and observation. Native ONNX/control
qualification shares one host clock through learned selection, safety clamping,
verified emergency stop and sealed deployment-history replay. This is component
composition qualification, not the shipped executable's periodic model scheduler.
Model-to-rule fallback now builds a [selection-time state view](docs/audit-0.6-model-selection-state.md)
from the trusted current snapshot. Same-owner version advances can drive the
rule while the old learned action is rejected; observation times and validity
deadlines are preserved, and replay distinguishes this from learned output's
strict request-version binding. This includes locally abandoned model selection
without a backend wait or fabricated cancellation of native work.
The state foundation now also exposes fixed-field, all-fresh
`RobotStateView` and `WorldStateView` reads with duplicate, stale, missing, and
mixed-clock rejection, plus a core-owned `StateViewLineage` contract carrying
ordered field/source/version/time evidence. Motion model requests and policy
outputs can now carry and validate that exact lineage end to end; heterogeneous
multi-field contexts now have a validated bounded `StateViewBinding<8>` and
`ModelStateInput<8>` plus an exact-binding `BoundModelStateInput` at the
policy/model boundary, with a ready/health/deadline-gated heterogeneous model
runner. A transport-neutral, fixed-capacity `ModelStateTransportLineage`,
request envelope, and deadline-checked result receipt now preserve the same
metadata across a process boundary without copying state or payload bytes;
dedicated KTR message kinds and Protobuf conversion now carry that envelope;
the request/result metadata is also recorded as bounded Episode events and
validated by causal replay. The ONNX adapter now provides a concrete bounded
tensor payload contract over immutable bulk references and a fixed-shape state
backend that executes through the reviewed ONNX session; broader adapter output
schemas remain outside core evidence.
The non-motion gripper foundation is now also present: typed open/close/hold
intents, bounded force/width/velocity values, an explicit `GripperDevice`
contract, deterministic `SimGripper`, independent stale-aware intent and
command safety, and typed width/force/velocity outcome verification. Its
local execution orchestrator now also binds authority, resource-aware permits,
policy, command safety, device acknowledgement, observation, verification,
receipt, causal replay, and a verified controlled-stop fallback for stale
commands, permit reserve, lifecycle cancellation (including in-flight actions),
session watchdog expiry, and permit-bound resource lease expiry. Resource loss
is recorded as an explicit event and replayed; an already-expired permit
therefore produces a terminal `FallbackUnavailable` receipt rather than an
unproven device write. `GripperSkill`
and its scope-deriving bridge feed that path without exposing device handles.
The public Agent schema and fixed frame codec now carry typed Gripper
invocations across a process boundary. The private protocol `1.2` also
defines typed Open/CloseToWidth/Hold invocation requests plus gripper
observations and verification receipts. The portable deterministic worker and
parent supervisor now execute and validate this gripper path, including
controlled-stop cancellation; production hardware and native MuJoCo mappings
remain adapter work.

The local Agent edge now provides an immutable semantic capability snapshot and
a bounded invocation ledger for Motion and Gripper skills. It returns only
typed skill requests, opaque invocation/session handles, progress, and terminal
receipts; device handles and permits remain inside the trusted runtime. The
`AgentSession` facade binds principal/session identity once, checks each
invocation against a half-open `SessionLease`, and requires strict lease
renewal; lease expiry rejects new admission without entering the control path.
The `kinetra-agent` adapter now bridges the versioned Agent protocol to this
session through an explicit finite skill-route table and a local capability
evidence source. It returns only accepted/rejected/progress/receipt projections; socket
transport and authentication remain outside the adapter. A detected disconnect
revokes the session idempotently and returns a bounded snapshot of active
invocations for the trusted executor; it never fabricates a physical outcome.
The adapter also exposes a public-Agent frame codec that reuses the fixed
runtime/generation header, strict sequence checks, and 64 KiB body bound; it
does not authenticate peers or run on the actuator path.
`LocalAgentService` now provides the bounded local dispatch lifecycle on top of
that codec: capability requests, lease heartbeats, and typed invocations are
session-checked, while progress and terminal receipts are polled with their
caller-supplied causal correlation. Typed invocation-admission rejections are
also available as timestamped envelopes; internal adapter failures remain
typed errors rather than being misreported as physical outcomes. It still owns
no socket, authentication, AI call, device, or actuator handle.
`AgentIngressGuard` composes the same reader with a finite,
generation-scoped nonce table, so repeated session-open frames fail closed
before any session admission.

The local edge now also exposes read-only semantic state projections for Gate A:
`RobotKinematics` carries fresh planar pose/velocity snapshots with exact
two-field lineage, `GripperState` carries one fresh width/force/velocity/contact
snapshot with field/source provenance, and `WorldScene` carries a bounded
all-fresh entity table and scene revision. Every read is checked against the
session's half-open lease and the requested read instant; a source cannot
substitute another query or timestamp. The bounded `StateRequest` /
`StateResponse` Protobuf bodies and fixed frame kinds now preserve these three
projections across the public Agent edge, while `LocalAgentService::handle_state`
keeps correlation and lease checks explicit. Deterministic lease/request
failures return `StateRejected` evidence; source faults stay typed and local.
Heterogeneous state catalogs, bulk-data references, remote transport, and
authentication remain separate adapters. The boundary and limitations are
recorded in the [Agent state-edge audit](docs/audit-0.5-agent-state-edge.md).

Accepted robot/world field publications can also append compact
`StatePublished` Episode evidence containing only field/source/version and
validity timestamps; state values and bulk bytes stay in their bounded stores.

The semantic world layer now also has a bounded `WorldEntityCatalog` with
typed classes, validated planar geometry, confidence, source/version lineage,
scene revisions, all-fresh views, atomic perception-frame commits, and
metadata-only `WorldEntityPublished`
Episode evidence.

The 0.4.1 process-isolated MuJoCo proposal
was approved on 2026-09-03. The completed 0.4.0 process boundary adds explicit 128-bit clock
instances and process generations, the fixed 80-byte `KTR4` frame, a private
Unix-socket handshake, a dependency-minimal supervisor, and a process-isolated
deterministic worker. The worker's named control thread owns the complete typed
Skill-to-verified-`SimMobileBase` path and communicates with socket I/O through
preallocated bounded SPSC lanes. Readiness now requires one typed capability
discovery exchange whose digest must match both the worker's handshake
declaration and an independently configured parent expectation. That digest is
SHA-256 over a bounded, canonical, order-independent manifest of the actual
`CapabilityDescriptor` and `SkillDescriptor` values—not the configuration
digest. Missing, unexpected, mismatched, duplicate, or malformed discovery
fails the generation; descriptor order is canonicalized before hashing. The
post-handshake wire snapshot also carries the
bounded typed descriptors; the parent recomputes the digest before readiness,
and `WorkerSession::capability_manifest()` exposes only the validated semantic
surface, never a device or actuator handle. Per-control-cycle evidence deltas
are copied and acknowledged at exact batch boundaries without blocking the
actuator owner. See the [discovery-manifest audit](docs/audit-0.5-discovery-manifest.md).
Cross-process behavioral tests prove handshake, a 45-event physical execution
spine plus three source-clock-preserving watchdog renewals in 17 evidence
batches, three independently interleaved worker-progress heartbeats, retained
evidence acknowledgement, blocked-ACK watermark shutdown, recording-failure
terminal evidence, graceful exit, public-session drop cleanup, parent-loss
settlement, worker-progress timeout after a real accepted heartbeat, forced
termination, child abort/panic classification, live malformed-protocol
containment, ignored-shutdown forced reaping, exact bounded diagnostic
truncation, monitor-panic containment, explicit fresh restart, and child
reaping. Failure receipts retain the last validated control-cycle counter,
partial protocol/evidence watermarks, and only the bounded event prefix for
which the parent emitted a cumulative ACK. A dedicated causal-replay entry
validates that prefix and returns `EvidenceInterruptedByWorkerLoss` instead of
inventing a terminal physical result. If an OS kill or wait operation fails,
shutdown returns an interim `SupervisionIndeterminate` report while the private
monitor retains the `Child` and retries observation/reaping at a bounded rate;
it does not discard process ownership. A pending move now exposes only a
capability-limited, non-blocking cancellation handle: the private monitor binds
that signal to the worker-created invocation identity, sends it on the critical
lane, validates the complete cancellation/fallback/terminal stream, ACKs the
retained evidence, and returns a typed non-success receipt. Concurrent shutdown
now preempts the pending transaction instead of waiting behind it: a request
drained before acceptance returns typed `Draining` without execution identity
or authority evidence, while an accepted request reaches a recorded,
replayable `Cancelled/Shutdown` physical terminal before clean process exit.
The single invocation slot now has explicit `Available`, `Pending`, and
`Exhausted` states: a concurrent second request is `Busy` without reserving
identity or authority, while a request after the first terminal ACK is
`BudgetExhausted`. Verified and cancelled terminal ACKs now converge on one
automatic budget-exhausted drain, so a caller shutdown cannot race a second
drain transaction; unknown drain reasons fail closed.
Final worker-loss receipts also carry closed `Pending | Complete` endpoint
cleanup status. Socket or generation-directory removal failure is retained as
fixed-size diagnostic evidence and never rewrites the already observed process
exit classification.
The committed V1 Protobuf DTO is now the byte-for-byte output of pinned
`prost-build 0.14.4` and `protoc 35.1`; an explicit non-mutating generator gate
uses a separately verified compiler and ordinary Cargo builds still perform no
code generation or tool download. The 45-row failure matrix and all 18 technical
acceptance criteria pass. The selected dual license and warnings-denied
dependency-license policy complete the local V0.4.0 acceptance recorded in the
[V0.4.0 completion audit](docs/audit-0.4.0-progress.md).

The 0.4.1 candidate adds an explicitly excluded, executable-only Rust 1.95
workspace for one digest-frozen differential-drive MuJoCo 3.12.0 fixture. The
worker uses the same V1 protocol and trusted runtime path as the deterministic
worker, but keeps the native model and its sole mutable data instance on one
control-owner thread. Pre-ready validation freezes the model shape, names,
addresses, controls, one-millisecond timestep, solver, storage, finite state,
and command mapping. A fixed 50-step device window makes movement and Stop
observation deterministic without wall-clock waiting. The macOS qualification
assembles an application-relative framework bundle from a digest-verified
official DMG and proves both verified execution and actual native-fatal child
containment without invented terminal evidence. See the
[approved proposal](docs/proposal-0.4.1-process-isolated-mujoco-worker.md) and
[fixed-fixture record](docs/research-0.4.1-mujoco-fixture.md).

The 0.4.1 native qualification candidate is **GO under an approved,
time-bounded exception**: exact `mujoco-rs 6.0.0` unconditionally depends on
unmaintained `paste 1.0.15` (`RUSTSEC-2024-0436`). The exception covers only
that advisory and the excluded native worker, and must be reviewed/removed by
2026-12-31. The candidate remains excluded from the portable root workspace;
`SimMobileBase` remains the default accepted device. See the [V0.4.1 audit](docs/audit-0.4.1-mujoco-worker.md) and [decision record](docs/decision-0.4.1-paste-advisory-exception.md).

The completed **0.3.0** managed-model slice binds immutable model
identity, revision, artifact digest, backend, execution target, readiness,
health, typed input state, deadline, and fallback into bounded evidence. A CPU
ONNX adapter executes only on an external inference worker; the actuator-side
runtime accepts an already completed receipt, rejects missing/late/invalid or
substituted evidence, and routes every selected action through command safety,
permit authorization, HAL dispatch, physical verification, receipt formation,
and causal replay. The deterministic ONNX fixture is proven against
`SimMobileBase`. The conditional V0.3.1 MuJoCo work stopped at its approved
dependency gate because the reviewed wrappers cannot contain MuJoCo's
process-fatal step failures. See the
[V0.3.0 completion audit](docs/audit-0.3.0.md) and the
[MuJoCo dependency-gate audit](docs/audit-0.3.1-mujoco-dependency-gate.md).
The [approved V0.4 supervised process boundary](docs/proposal-0.4-supervised-process-boundary.md)
is the binding parent-process contract. The separate process-isolated MuJoCo
checkpoint was approved on 2026-09-03 and is now being qualified as V0.4.1.

Kinetra has also completed **Phase 0: architecture**, the V0.1 trusted motion spine,
and the `0.2.1` bounded Skill/Capability plan slice. V0.2 adds bounded deterministic
registries, typed skill metadata, timestamped capability availability derived
from health/lifecycle/mode/configuration evidence, and an immutable proposal
binding Invocation, Execution, Intent, Skill revision, Principal, Session, and
Capability identities. A concrete side-effect-free `MoveToSkill` now enters the
existing trusted path without receiving a device, policy, permit, runtime, or
network handle. The event prefix `SkillInvoked -> CapabilityEvaluated ->
IntentProposed` is recorded before `Requested`; semantic failures have distinct
Skill/Capability stages and receipts, and causal replay rejects substitution of
semantic identities or availability evidence. See the
[V0.2.0 completion audit](docs/audit-0.2.0.md). V0.2.1 adds a separate
`PlannedSkill` contract, preallocated ordered plans, trusted child identity
binding, a half-open parent lease, exact progress and partial ledgers, verified
safe handoff, owner cancellation, and one explicit recovery child. The
coordinator owns no device or permit and admits at most one child at a time;
each primary and recovery independently traverses authority, both safety
stages, policy, permit, HAL, verification, and receipt. `SkillCausalReplay`
binds the exact typed motion intent—not only its IDs—and rejects substituted
targets, identity reuse, progress inflation, fake settlement, or activation
after admission closes. A two-step `SimMobileBase` integration proves two
separately verified physical receipts and one exact successful parent receipt.
See the [V0.2.1 completion audit](docs/audit-0.2.1.md).

The V0.1 domain contracts provide strongly typed
identifiers, explicit clock domains and timestamps, timestamped health, and a
validated lifecycle state machine. Versioned state snapshots now carry explicit
ownership, observation time, validity deadlines, and fail-closed stale-state
checks. The initial planar motion contract now separates framed, high-level
`MotionIntent` values from framed candidate `MotionAction` values. Distinct
intent-stage and command-stage safety decisions carry state-version evidence and
cannot be interchanged. The first runtime rules now enforce freshness, workspace,
coordinate-frame, and velocity limits while preserving an always-available
bounded stop path. The first rule-based `MoveToPolicy` converts approved framed
targets and fresh pose snapshots into causally attributed body-frame candidate
velocities. Command safety turns permitted candidates into a
`SafetyApprovedAction` whose fields cannot be constructed directly. A scoped,
expiring, finite-use `ExecutionPermit` then binds that approval to principal,
authority decision, intent, capability, target device, state lineage, and orphan
behavior. A `PermittedAction` must then bind the actual physical dispatch instant
inside the permit's half-open validity window. Only the resulting non-cloneable
`DispatchableAction` is accepted by the motion-device HAL. A deterministic
`SimMobileBase` closes the path through distinct dispatch,
acknowledgement, and observation evidence. Motion verification checks target
pose and settled velocity, and a causally validated `ExecutionReceipt` records
either verified completion or an observed outcome mismatch. Failed,
interrupted, and cancelled executions use a separate typed terminal receipt.
A fixed-capacity episode recorder now assigns monotonic event sequences without
growing its storage, reports overwritten evidence explicitly, and feeds a
causal replay state machine that rejects loss, gaps, duplicate IDs, illegal
transitions, regressed authoritative evidence time, and identity or scope
contradictions. Replay reconstructs the immutable permit contract and finite-use
counter, rejecting substituted authority, validity, safety lineage, fallback
scope, policy state, or remaining-use evidence. Replay also binds each device
acknowledgement to the exact preceding dispatch instant, rather than accepting
an internally coherent ACK for another send. Non-success receipts are likewise
bound to their cause: rejection, trigger, and cancellation outcomes must retain
the exact authoritative occurrence time, an uncaused cancellation is invalid,
and a later direct failure cannot be backdated before preceding evidence. A
runtime-owned
`MotionExecutionOrchestrator` now advances admission, finite permit use, policy,
command safety, HAL dispatch, observation, verification, and terminal outcomes
while producing those events automatically. Recording failure enters a
non-dispatchable runtime phase. Each admitted execution now carries a half-open
session lease. Heartbeats can extend a live lease but cannot revive an expired
one. Command interruption, watchdog expiry, and the permit use reserved for
fallback all enter a runtime-generated controlled-stop path that passes through
command safety, permit authorization, HAL dispatch, physical observation,
verification, and causal replay. The V0.1 motion runtime rejects
`HoldPosition`, `SafeStand`, `TorqueOff`, and `OperatorTakeover` before
admission because it cannot yet execute those physical contracts; it never
issues authority-backed permit evidence for an unavailable fallback. Policy
cycles carry a soft deadline inside the
permit interval, preserving a non-empty window for that stop path. A trusted,
software-unclearable emergency-stop latch input enters the same auditable
fallback while remaining subordinate to physical safety hardware. A
deterministic local `MotionSupervisor` now gives the actuator-owning loop an
explicit maximum tick interval and evaluates emergency stop, session watchdog,
and cadence overrun in that priority order. A late tick records a
supervisor-stage deadline failure and uses the same verified controlled-stop
path; the exact cadence boundary is still on time. The supervisor owns no
thread, clock, device, or async runtime. `MotionControlLoop` now consumes the
admitted orchestrator, supervisor, and HAL handle so there is one explicit
actuator writer. Construction inherits the orchestrator's latest evidence time,
rejects a supervisor from another clock domain, and prevents the first heartbeat
or tick from being backdated before admission. Every
healthy tick must perform the operation required by the
runtime phase—dispatch, observe, or verify—and no idle variant can silently
leave motion unobserved. A phase-mismatched or causally invalid operation does
not refresh supervisor cadence, so repeated caller errors cannot emulate a
healthy loop; a real E-stop, watchdog expiry, or cadence miss still preempts the
invalid operation. If trigger evaluation records new safety evidence before a
caller error, cadence may roll back but the local causal-time anchor may not.
Cancellation is a high-priority loop operation rather
than a metadata-only terminal transition: every active execution dispatches a
controlled stop because the runtime cannot infer physical quiescence merely
from the absence of a command in that execution. An already-dispatched ordinary
stop is adopted without another permit use, and an existing stronger fallback
remains authoritative. Each disposition is typed event evidence and
is checked by causal replay. Once fallback stop is accepted, recovery ticks
observe
and verify that same stop without redispatching or consuming another permit;
missing the recovery cadence becomes terminal evidence. Other orphan behaviors,
hardware-specific emergency-stop adapters, and production thread/affinity
integration belong to later capability, process, and hardware-adapter
milestones. The [V0.1 completion audit](docs/audit-0.1.md) distinguishes the
verified functional contract from repository release readiness.

Run the deterministic V0.1 vertical slice directly:

```bash
cargo run -p kinetra-cli -- demo-motion
```

It drives the simulated mobile base through typed intent, authority, two-stage
safety, finite permit use, policy, HAL dispatch, physical observation,
verification, receipt formation, and replay. Success reports a verified,
stationary outcome and an 18-event completed replay.

The semantic surface and non-motion parity slice are also runnable without
exposing device handles to the caller:

```bash
cargo run -p kinetra-cli -- skills
cargo run -p kinetra-cli -- run open_gripper
cargo run -p kinetra-cli -- run close_gripper
cargo run -p kinetra-cli -- run hold_gripper
cargo run -p kinetra-cli -- run move_to
cargo run -p kinetra-cli -- demo-gripper
cargo run -p kinetra-cli -- replay demo-motion
cargo run -p kinetra-cli -- replay demo-gripper
```

`skills` lists capability-limited actions, `demo-gripper` executes a typed
Hold intent through the trusted path, and `replay` prints a retained motion or
gripper episode's sequence, authoritative timestamps, and event kinds.

Run the supervised V0.4.0 process-boundary slice with the exact worker binary:

```bash
cargo build -p kinetra-worker -p kinetra-supervisor
cargo run -p kinetra-supervisor -- "$PWD/target/debug/kinetra-worker"
```

The dependency-minimal parent starts one isolated deterministic worker, invokes
one typed move, retains and acknowledges its bounded evidence, verifies the
physical outcome, requests a clean drain, and reports both execution and reaping
evidence. The demo uses an ordinary Linux/macOS process and makes no hard
real-time claim.

On macOS, qualify and assemble the approved V0.4.1 native bundle from the
operator-supplied official MuJoCo 3.12.0 universal DMG:

```bash
crates/kinetra-mujoco-worker/tools/qualify_macos.sh \
  /absolute/path/mujoco-3.12.0-macos-universal2.dmg \
  /absolute/path/to/new/KinetraMuJoCo
cargo run -p kinetra-supervisor -- \
  /absolute/path/to/new/KinetraMuJoCo/bin/kinetra-mujoco-worker \
  fixed-mujoco-worker 0.10
```

The script refuses to overwrite an existing output, verifies every pinned
hash, signature, architecture, install name, rpath, system dependency, license,
and test gate, and never supplies a `DYLD_*` loader-path override. This is a
simulation qualification, not a real-hardware or hard-real-time claim.

## License

Kinetra is dual-licensed under either of the following, at your option:

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT License](LICENSE-MIT)

Copyright (c) 2026 Kinetra Contributors.

Read the project documents in this order:

1. [Vision](docs/vision.md)
2. [Architecture](docs/architecture.md)
3. [Invariants](docs/invariants.md)
4. [Execution model](docs/execution-model.md)
5. [Safety model](docs/safety-model.md)
6. [V0.1 completion audit](docs/audit-0.1.md)
7. [V0.2.0 completion audit](docs/audit-0.2.0.md)
8. [V0.2.1 completion audit](docs/audit-0.2.1.md)
9. [V0.3.0 completion audit](docs/audit-0.3.0.md)
10. [Approved V0.4 supervised process boundary](docs/proposal-0.4-supervised-process-boundary.md)
11. [V0.4.0 completion audit](docs/audit-0.4.0-progress.md)
12. [Approved V0.4.1 MuJoCo worker](docs/proposal-0.4.1-process-isolated-mujoco-worker.md)
13. [V0.4.1 fixed-fixture record](docs/research-0.4.1-mujoco-fixture.md)
14. [V0.4.1 native qualification audit](docs/audit-0.4.1-mujoco-worker.md)
15. [V0.4.1 `paste` exception decision](docs/decision-0.4.1-paste-advisory-exception.md)
16. [MuJoCo Rust binding review](docs/research-0.4.2-mujoco-rust-bindings.md)
17. [Approved V0.4.2 bounded bulk-data proposal](docs/proposal-0.4.2-bounded-bulk-data-handles.md)
18. [V0.4.2 bounded bulk-data implementation audit](docs/audit-0.4.2-bulk-data.md)
19. [Future bulk-data transport review](docs/research-0.4.2-bulk-transport-options.md)
20. [Approved V0.4.3 cross-process bulk transport proposal](docs/proposal-0.4.3-cross-process-bulk-transport.md)
21. [V0.4.3 qualification record](docs/qualification-0.4.3-cross-process-bulk-transport.md)
22. [V0.4.3 Zenoh macOS smoke evidence](docs/evidence-0.4.3-zenoh-macos-smoke.md)
23. [Roadmap](docs/roadmap.md)
24. [Versioning](docs/versioning.md)
25. [Non-goals](NON_GOALS.md)

Offline joint fault event histories can now be exported to episode archive version 2
and replayed with explicit independent limits via the existing
`episode_archive --joint` example. Task failure and physical Stop verification remain separate;
see the [joint archive integration audit](docs/audit-0.6-joint-holding-recovery.md).
Archive publication on Unix now stages and synchronizes files before introducing
the final name without overwrite. The offline tool supports `--recover` and
`--recover-joint` for validated staging files left by interrupted publication.
Incremental execution streams now retain running-task evidence and recover
explicit unfinished or torn prefixes; see the
[execution stream audit](docs/audit-0.6-episode-stream.md). Stream completeness,
task termination and physical verification remain separate results.

Automatic joint capture can now use a bounded handoff to a separate file worker;
queue loss and asynchronous recording failure feed the existing Stop supervision.
See the [event recording worker audit](docs/audit-0.6-episode-recording-worker.md)
for admission, explicit finish and durability boundaries.

A recorded failed joint task may also seal its event stream when stopping remains
unverified. Replay preserves that unknown physical outcome; successful recording
never grants a successful task receipt.

Joint cancellation now records and replays its reason, exact independent Stop and
cancelled or failed outcome; see the [cancellation audit](docs/audit-0.6-joint-cancellation.md).

Joint session expiry now records the renewed lease deadline, independent Stop and
session-ended or failed outcome through the same bounded recorder; see the
[session-expiry audit](docs/audit-0.6-joint-session-expiry.md).

Private protocol `1.22` also qualifies normal-arrival Stop timeout as its own
first fault, retaining the original deadline and late replies; see the
[arrival Stop timeout audit](docs/audit-0.6-arrival-stop-timeout.md).

Private protocol `1.23` preserves the original timeout phase when a higher-priority
fault adopts a Stop after a late reply; see the
[adopted Stop audit](docs/audit-0.6-adopted-stop-late-replies.md).

Private protocol `1.24` requires actual ACK reception to qualify joint observation
timeout; see the [reception evidence audit](docs/audit-0.6-timeout-reception-evidence.md).

Rejected Stop owner-admission diagnostics now distinguish actual owner refusal
from clock failure and retain the first exact attempt without an accepted Stop
claim; see the [diagnostics audit](docs/audit-0.6-stop-admission-diagnostics.md).
Complete rejected-admission event and replay histories remain unfinished.

Selected-fault Stop refusal now records and replays a complete failed outcome,
with explicit post-return timing and no physical stopping conclusion. See the
[refused Stop history audit](docs/audit-0.6-rejected-stop-history.md). Refusal
before a normal-arrival fault is selected remains unfinished.

Normal-arrival Stop refusal now preserves its first failure through cancellation
and expiry, records and replays the original clipped deadline, and seals a failed
history without physical stopping proof. See the
[arrival refusal audit](docs/audit-0.6-arrival-stop-refusal.md).

Accepted arrival Stop now records its original decision separately from owner
entry, preserving valid delayed-admission replay and cancellation adoption.
See the [admission-time audit](docs/audit-0.6-arrival-admission-time.md).

Detached joint fault snapshots retain the first typed capture failure separately
from physical fault priority; see the
[capture-failure audit](docs/audit-0.6-recording-failure-snapshot.md).

An explicit [local retention mode](docs/audit-0.6-local-sink-recovery.md) can preserve
complete failed-task Stop histories after external event handoff fails, while
retaining the original failure and rejecting missing local transitions or stream
durability claims.

[Offline handoff reporting](docs/audit-0.6-handoff-report.md) preserves those failure
facts through archive publication and replay, with an explicit local capture
boundary and no inferred queue-failure timestamp.

[Source-checked handoff recovery](docs/audit-0.6-handoff-source.md) compares the
reported local archive against the original unfinished stream before independent
causal replay and publication to a new destination (`episode_archive --recover-handoff`).

[Offline replay diagnostics](docs/audit-0.6-handoff-diagnostics.md) display the
original task termination and handoff reason/boundary/report time alongside the
independently verified physical outcome, including after recovered-file reopen.

The [independent joint hardware guard](docs/audit-0.6-joint-hardware-guard.md)
checks commissioned limits, state lineage, freshness and shortened movement
handoff windows while preserving a live reserved Stop path. It retains the first
classified owner fault with an explicit last-verified-clock anchor and raw
failure evidence. It requires a
qualified nonblocking owner; no native rotary driver or hardware qualification
is implied.

The [XL330 feedback adapter](docs/audit-0.6-dynamixel-readonly.md#joint-feedback-adaptation)
converts exact supported read windows into signed joint feedback and core physical
units, preserving acquisition identity without implicit encoder wrapping. Native
owner commissioning and response-causality qualification remain required.

The [bounded XL330 preflight](docs/audit-0.6-xl330-preflight.md) validates an exact
reviewed profile through seven sequential readbacks, closing on mismatch, clock
failure or expiry. Its result is historical configuration evidence; native
owner readiness and physical qualification remain separate requirements.

The same [preflight gate now runs through the Unix probe](docs/audit-0.6-xl330-preflight.md#native-read-only-probe-integration)
with explicitly supplied installation parameters, an independent inspection clock
and bounded serial transactions. Native I/O or readback failure ends the check
without retry; seven-step kernel PTY coverage does not qualify a physical drive.

The [permitted XL330 velocity transaction](docs/audit-0.6-xl330-write-transaction.md)
consumes one unique dispatch token, encodes a bounded Goal Velocity write and
retains partial-write uncertainty through a one-shot causal status ACK. Native
owner execution, response freshness and physical stopping qualification remain open.

The [owned XL330 native I/O executor](docs/audit-0.6-xl330-native-write-io.md) advances one permitted
transaction through at most one transport operation per poll, preserving actual
partial progress before fallible post-return time sampling. Failure permanently
isolates the transaction; complete serial-owner/Stop queue assembly and physical
qualification remain open.

The [joint owner mailbox](docs/audit-0.6-joint-owner-mailbox.md) reserves independent Stop request and
completion storage while ordinary work is occupied. It preserves taken-request
custody, exact supersession/expiry evidence and completion backpressure. Native
owner/channel assembly, session liveness and physical acceptance remain open.

The [joint owner session gate](docs/audit-0.6-joint-owner-session.md) binds control liveness to an exact
session incarnation and finite locally sampled silence deadline. Authority loss
rejects queued motion, denies background bus traffic and can permanently abort
partial native writes while retaining uncertainty. Separately authorized Stop
remains eligible; complete owner assembly and physical acceptance remain open.

The [authority-guarded XL330 executor](docs/audit-0.6-xl330-guarded-io.md) checks the exact owner
session before and after each native operation. Denial closes without retries,
preserves known partial writes and forbids a rejected post-read ACK. Complete
serial-owner/channel assembly and physical qualification remain open.

The [direct XL330 owner binding](docs/audit-0.6-xl330-owner-binding.md) compares complete typed command,
permit evidence and retained cutoff before native progression, deriving its Stop
lane from the actual request. Mismatched custody closes before I/O; bounded
cross-thread/serial assembly and physical qualification remain open.

The [joint control/owner exchange](docs/audit-0.6-joint-owner-exchange.md) now separates unique non-cloneable
roles around fixed ordinary/Stop/completion storage. One nonwaiting access attempt
and locally serialized clock sampling preserve peer-loss and completion uncertainty.
Production serial lifecycle and physical qualification remain open.


The [XL330 exchange binding](docs/audit-0.6-xl330-exchange-binding.md) gates each native operation
before and after I/O with locally serialized actual samples, releasing shared
custody before native Read/Write. Contention remains an authority failure; partial
physical progress and missing outcomes are retained without resend or fake ACK.
Production serial worker assembly and physical qualification remain open.


The [cached joint HAL endpoint](docs/audit-0.6-joint-cached-endpoint.md) now reads owner-acquired
state/health through fixed storage, preserving acquisition/source/version/validity
and independently bounded ages. The native owner rechecks those same ages at
handoff; immutable inhibition preserves separately permitted Stop eligibility.
Production serial lifecycle, physical commissioning and real-drive acceptance
remain open.


The [retained XL330 transaction transition](docs/audit-0.6-xl330-continuous-transactions.md)
now reuses the same sole native resource after settled successful work, with exact
new custody and one bounded quiet check. Residual input or any failed transaction
is permanently isolated without reopen/retry. Full serial worker scheduling and
physical qualification remain open.


The [XL330 native command owner](docs/audit-0.6-xl330-owner-settlement.md) now holds one exact
completion through backpressure, publishes before taking more native work, and
settles accepted custody after bus isolation without inventing fault timestamps
or Stop ACKs. Feedback acquisition, physical startup and hardware qualification
remain open.


The [bounded XL330 native feedback read](docs/audit-0.6-xl330-native-read.md) now retains
causal raw feedback and explicit local first-offer/reception times under owner
gates. It does not relabel reception as sensor acquisition or publish readiness.
Time qualification and real-drive acceptance remain open.

The [retained XL330 command/feedback owner](docs/audit-0.6-xl330-owner-arbitration.md)
now arbitrates both transactions on one native resource. In-flight reads finish
before queued Stop; raw feedback retention cannot block commands. Residual bytes
and read faults isolate the bus without retry or invented acquisition time.
Physical timing, startup and real-drive acceptance remain open.

The [XL330 feedback publication binding](docs/audit-0.6-xl330-feedback-binding.md)
now checks published measurements against the exact retained raw record and
rejects contradictory acquisition clocks. Success returns original causal
evidence and clears the slot; independent physical timing qualification remains
required.

The [bounded XL330 feedback cadence](docs/audit-0.6-xl330-feedback-cadence.md)
now skips missed release periods without backlog and prioritizes existing command
work. A queued Stop can defer an unsent READ; started frames retain their original
deadline. Actual serial scheduling and physical qualification remain open.

The [first joint feedback source binding](docs/audit-0.6-joint-first-source-binding.md)
now rejects a wrong configured source during the first publication, before it
can enter the cache. Original raw evidence and separately permitted Stop remain
available; corrected publication cannot reset the source fault.

The [native joint owner/runtime composition](docs/audit-0.6-joint-native-spine.md)
now exercises the full Skill-to-receipt spine on a real nonblocking kernel stream,
including measured stationary Stop, cancellation and causal replay. Worker gains
only a hardware test dependency; physical serial startup and acceptance remain
open.

The [native joint failure composition](docs/audit-0.6-joint-native-failure-spine.md)
now preserves an actual written command after response-channel EOF or corrupt ACK,
records rejected fallback Stop, and replays physical uncertainty without task
success or implicit resend. Actual drive fault acceptance remains open.

The [XL330 fault handoff evidence](docs/audit-0.6-xl330-fault-handoff.md) now retains
the original authorized first-offer sample separately from last verified time
and later failure publication. A zero reported write prefix cannot erase possible
native effects; preparation failure cannot manufacture a handoff.

The [optional XL330 serial resource](docs/audit-0.6-xl330-serial-resource.md) now
opens Linux/macOS terminals inside the trusted owner with exclusive custody,
verified raw 8N1 settings and one nonblocking kernel operation per I/O step.
Its first command checks retained input before any WRITE. Kernel PTY tests cover
command/read/Stop transitions; physical startup, response causality, worker
scheduling and actual drive acceptance remain open.

The [retained XL330 startup readback](docs/audit-0.6-xl330-owner-preflight.md)
now checks the installed profile through the same nonblocking owner resource,
with one total deadline, per-step local evidence and immutable first faults.
It records torque-off inspection without publishing State/Healthy or enabling
torque. Startup commissioning and real-drive qualification remain open.

The [mandatory serial startup boundary](docs/audit-0.6-xl330-mandatory-startup.md)
now makes the public native factory read-only until all seven checks complete.
A fresh owner/session gate is required to hand off the same inspected resource;
queued commands or lost control cannot bypass startup through the serial API.

The [Linux arm64 qualification](docs/audit-0.6-xl330-linux-target.md)
now includes native kernel execution: 189 hardware library tests, 7 read-only
probe tests and 7 joint owner/runtime integration tests pass on Linux arm64.
Cross-target compilation, Clippy and documentation checks also pass. PTY evidence
does not establish real-drive timing, response lineage or actuator readiness.

The [native Linux workspace qualification](docs/audit-0.6-linux-workspace.md)
now passes all-target workspace compilation and 1,341 tests on Linux arm64,
including actual ONNX Runtime 1.23.2 inference and supervised worker cleanup.
This covers the existing software paths; production hardware worker assembly and
real-drive acceptance remain open.

The [public serial startup/runtime composition](docs/audit-0.6-joint-public-serial-spine.md)
now runs the mandatory seven-step factory through the complete joint Skill-to-receipt
fixture on a kernel PTY, including measured stationary completion, cancellation
and corrupt-ACK uncertainty with causal replay. Kernel exclusivity remains driver
dependent; cooperating-owner lock rejection is checked separately. Physical
commissioning and production worker assembly remain open.

The [immutable serial startup deadline](docs/audit-0.6-xl330-startup-deadline.md)
now bounds configuration, seven-step inspection and resource handoff with one
original cutoff. Completed polls cannot renew it; expiry retains historical
readback and closes native admission before further device bytes.

The [startup movement-indicator check](docs/audit-0.6-xl330-moving-startup.md)
now rejects asserted or invalid Moving readback even when sampled velocity is
zero, preserving exact register rejection evidence before resource handoff.

The [XL330 operational-register codec](docs/audit-0.6-xl330-operational-codec.md)
now decodes a separate bounded block for torque, response configuration, pending
registered instructions, raw hardware errors and watchdog configuration/faults.
It preserves invalid register evidence without creating State/Healthy or enabling
torque. Physical acceptance remains open.

The [retained operational owner read](docs/audit-0.6-xl330-operational-owner.md)
now uses the same resource after mandatory serial startup, retaining original
event/session and local timing evidence. Stop overtakes unsent reads and cannot
be blocked by retained evidence; invalid register decoding isolates the bus with
immutable fault evidence and bounded accepted-command settlement.

The [failed-read first-offer evidence](docs/audit-0.6-xl330-read-offer.md)
now preserves the original authorized READ/PING offer separately from known byte
prefix, reception/failure anchor and later settlement. Native errors with zero
known progress cannot erase possible effects; pre-offer and completed-startup
handoff failures do not manufacture a new request offer.


The approved visual-worker integration now has a non-actuating native startup check:
`kinetra-worker --vision-check /absolute/trust.pb /absolute/native-library /absolute/model.onnx`.
It validates the independent profile and trained marker model on a dedicated thread,
checks the full known image answer, and confirms unloading before success. Both macOS
and Linux passed this actual native command. The bounded internal visual task now also
passes seventeen actual native inference/recording/handoff/input matrices, with 1,604 workspace tests per
platform. It explicitly reports `execution=unavailable`: supervised World execution and
complete three-stream recording are still in progress. See
[the scoped startup audit](docs/audit-0.7-visual-worker-startup.md).

The model task retains original input and complete native output in a finite journal,
including unpublished/failed/late results, and distinguishes queued responses from
client loss. An explicit internal recording configuration now saves immutable bounded
request/input/result stages and complete raw files before responding, checks delivery
freshness after disk waits, and stops on persistence failure. Saved candidates carry
no publication or actuator authority; this is not a complete World/physical archive.
See [the bounded visual-task audit](docs/audit-0.7-bounded-visual-task.md) and
[the attempt persistence audit](docs/audit-0.7-visual-attempt-persistence.md).


Visual responses now retain the exact original request/leases, capture and native
completion times. The bounded consumer handoff checks durable retention and current
freshness before forming a World-compatible output; actual native cross-thread tests
publish the three-event World source frame and bind an independent calibration owner.
This grants no motion authority and does not complete the supervised visual path.
See [the World handoff audit](docs/audit-0.7-visual-world-handoff.md).


The ONNX input adapter now owns one bounded RGB8 frame and its exact prepared NCHW
tensor, records actual acquisition/preparation times, checks immutable local references
at read time, and never renews source expiry. Actual file-to-worker inference matches
independent frozen image/tensor hashes and survives complete output save/close/reopen.
This is a model/acquisition-thread API; explicit visual invocation and sole simulated
actuator/resource owner composition remain in progress. See
[the finite file-capture audit](docs/audit-0.7-visual-file-capture.md).


第六视觉实施检查点（2026-10-03）：worker 已有显式 --vision-sim-file-check
单帧入口，native 验证后由模型线程读取/准备固定 RGB，保存原模板与显式
新仿真配置，真实推理后卸载并重开完整输入/输出。两端各 1,608 项测试、
518 个源指纹、26 项视觉过滤与 20 组原生/记录标记一致。详见
[有限文件入口验收](docs/audit-0.7-visual-file-entry.md)。
这是 execution=unavailable 的输入检查：资源 owner、独占仿真动作、三流
持久化和完整监督闭环继续实施，原始愿景仍 active、整体估计约 62%。


资源生命周期检查点（2026-10-03）：已将原始租约授权期限与 native 工作
占用分离。固定三角色可在进入工作前原子保留，expiry 不回收仍占用的 slot；
模型部署协调资源默认要求显式 owner 释放。两端各 1,612 项测试、518 个源
指纹和原有 20 组视觉原生/记录标记一致。详见[资源保留验收](docs/audit-0.7-retained-model-resources.md)。
这是有界 reservation metadata 的安全修复；独立视觉驻留预算、资源 owner、
独占仿真动作及三流进程闭环继续推进，整体仍估计约 62%，原始目标 active。


视觉驻留检查点（2026-10-03）：模型线程已接入独立固定预算和实际 CPU/
Memory 预留，60 秒授权到期后占用仍保留；卸载并销毁 backend/reader 后才
显式归还。两端各 1,616 项测试、519 个源指纹、30 项视觉过滤与 21 组原生/
记录标记一致。详见[视觉驻留验收](docs/audit-0.7-visual-residency.md)。它是任务级声明准入与预留，
不是 RSS 限额或全进程多模型调度；独占仿真动作、资源历史、三流持久化及
完整监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉 World 启动准备检查点（2026-10-03）：已接入独占停止仿真 owner，
真实候选经完整来源帧和独立校准历史绑定，两份来源文件同步、关闭、回读
并复查原始有效期后才允许选择。双平台各 1,623 项测试、520 个源指纹、
34 项视觉过滤和 25 组原生/记录标记一致。详见[World 所有者验收](docs/audit-0.7-visual-world-owner.md)。
它仍是 execution=unavailable 的启动准备，未发生运动；显式实体调用、
可信动作/停止与资源/三流监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉来源重建检查点（2026-10-03）：准备成功前已从重开 World 记录独立
重建原始选择，并核对校准实际记录不晚于场景发布。八类外部信任替换及
较晚记录追溯接受均拒绝。两端各 1,625 项测试、520 个一致指纹、36 项
视觉过滤和 27 组原生标记。详见[来源重建验收](docs/audit-0.7-visual-source-reconstruction.md)。仍无视觉动作/
外部实体调用，完整目标 active、整体估计约 62%，按认可方案继续推进。


实体调用协议检查点（2026-10-03）：固定消息头更新为精确 1.40，新增
独立 kind 33 的实体 ID/有限预算请求，原始 body 严格拒绝附加坐标、
重复及非 canonical 字段。普通 worker 实际 ingress 拒绝该消息，未
排入坐标 Move。双平台各 1,630 项测试、521 个一致指纹；现有视觉
36 项过滤和 27 组原生标记保持。详见[实体调用协议验收](docs/audit-0.7-world-invocation-protocol.md)。
视觉运行模式与调用处理尚未接通，可信动作/停止和三流监督闭环继续实施；
原始目标 active、整体估计约 62%。


本地实体提议检查点（2026-10-03）：entity-only 请求已由可信 owner 解析
原始目录选择，并经独立 World Skill/registry bridge 形成 typed intent，
保留调用身份与精确预算，拒绝 foreign entity 和超过原始来源有效期的请求。
有限文件入口已走该提议路径，仍 execution=unavailable。两平台各
1,632 项测试、521 个一致指纹、38 项视觉过滤和 29 组原生标记；详见
[实体提议验收](docs/audit-0.7-world-entity-proposal.md)。监督者 World 事件/时钟验证与实际权限/动作/停止
仍继续实施，原始目标 active、整体估计约 62%。


本地视觉仿真执行检查点（2026-10-03）：--vision-sim-run 已实际走通
原生视觉、World 意图、独立本地权限/安全、私有仿真动作、到达/停止反馈及
三流保存重开/因果回放。每次运行使用独立代际和时钟身份；超时、冻结时钟
与外来身份不能成功，原 Check 模式保持兼容。双平台各 1,638 项测试、
522 个一致指纹、44 项视觉过滤和 33 组原生标记；详见
[本地视觉执行验收](docs/audit-0.7-visual-local-execution.md)。它是有限本地仿真，
监督会话与外部实体调用继续实施；原始目标 active、整体工程估计约 63%。


World 监督证据基础检查点（2026-10-03）：平台独立验证器现保留全部原始
World/校准事件和 Monotonic 时间，逐周期核对选择、权限、安全、permit、
命令、实际 Stop 与最终 receipt。原子批次存储限定 4,096 条/每批 13 条，
损坏批次不提交部分前缀且锁存拒绝；本地 Run 已在成功归档前采用。
双平台各 1,640 项测试、524 个一致指纹、46 项视觉过滤和 35 组原生标记；
详见[World 证据验收](docs/audit-0.7-world-parent-evidence.md)。实际跨进程 World 调用与监督会话仍继续实施，
原始目标 active、整体工程估计仍约 63%。


World 实体入口检查点（2026-10-03）：transport 已有独立类型化 World lane，
保留原始接收时钟和实体/有限预算，严格原始 body 解码并复用发现、单次调用、
取消、心跳和 ACK 范围检查。实际 socket 收到的实体请求已在原生视觉 owner
测试中走原始 World 意图、实际仿真 Stop 和三流回放。双平台各 1,644 项测试、
525 个一致指纹、47 项视觉过滤和 36 组原生标记；详见[实体入口验收](docs/audit-0.7-world-ingress.md)。
生产视觉 endpoint/控制 owner 和完整 supervisor 子进程组合继续实施，本轮
不声称已完成跨进程视觉监督；原始目标 active、整体估计仍约 63%。


World 会话安全接口检查点（2026-10-03）：领域执行器已支持 heartbeat 和
watchdog（含独立来源时钟），心跳不续期实体/permit，保留 Stop 空间，精确
会话到期形成停止后的非成功终态及 World 回放。双平台最终各 1,648 项测试、
525 个一致指纹；macOS 默认并发通过，Linux 默认并发首轮有两项原生期限
拒绝，最终完整验收使用两个测试线程，生产期限不变。详见[World 会话验收](docs/audit-0.7-world-session-watchdog.md)。
真实视觉 owner/endpoint 的会话权限与控制信号组合继续实施，完整目标 active、
整体工程估计仍约 63%。


视觉 owner 会话控制检查点（2026-10-03）：独立可信会话范围、有界心跳/取消/会话结束与 watchdog 已在实际原生视觉/私有仿真 owner 中驱动 Stop，保留运动前缀、原始错误和三流终态回放；新增15类场景。双平台使用两个测试线程，各1651项/零ignored，526个一致指纹。真实 endpoint 信号接线和父进程成功证据 profile 扩展继续实施，未声称完成跨进程视觉监督。详见[视觉会话控制验收](docs/audit-0.7-visual-session-control.md)。完整目标active，整体工程估计仍约63%。


视觉入口信号消费检查点（2026-10-03）：新增有界 Inbox，临界命令优先，保留原始心跳时间，任一入口生产者退出即终止会话。真实 socket 七类场景已驱动原生视觉/私有仿真运动后的实际 Stop 和三流终态回放；到期事件明确核对。双平台最终各1654项/零ignored、526个一致指纹，测试并发为2。测试接受状态来自可信组合，生产视觉入口与完整握手/子进程监督继续实施，详见[视觉入口消费验收](docs/audit-0.7-visual-live-ingress.md)。完整目标active，整体工程估计仍约63%。


可启动视觉会话入口检查点（2026-10-03）：--vision-sim-session 已真实启动 worker 子进程，完成Hello、原生退休/持久来源后的发现、权限入场后的实体接受和会话停止归档。七类子进程场景与接受消息投递失败通过，终态由独立SDK executable重开回放并确认进程回收。双平台各1657项/零ignored、527个一致指纹，测试并发为2。短初始lease/heartbeat的成功证据profile、流式ACK与完整视觉supervisor仍未完成；未绕过现有成功验证器。详见[视觉会话入口验收](docs/audit-0.7-visual-session-endpoint.md)。完整目标active，整体工程估计仍约63%。


World 会话成功检查点（2026-10-03）：独立启动授权/短初始租约/原始心跳证据 profile 已实现，真实视觉子进程持续心跳后实际到达、停止、成功归档退出，独立 SDK 重开确认 Completed / Verified。停止后入口线程在有界消费者释放前回收，控制不等待归档或通信。双平台各1659项/零ignored、528个一致指纹、45组原生标记，测试并发为2；流式父端 ACK 与完整视觉supervisor继续实施。详见[World 会话成功验收](docs/audit-0.7-world-session-evidence.md)。完整目标active，整体工程估计仍约63%。


World 会话原子回执检查点（2026-10-03）：接收端新增最后一批与完整成功回执的原子验证/提交，失败不提交批内前缀、不返回 ACK 序号并永久拒绝重试；真实 socket 上完整原始历史逐批传输，最后回执通过后才发送精确 ACK。双平台各1661项/零ignored、528个一致指纹、47组原生标记，测试并发为2。控制时间为明确注入的原生fixture；production视觉批次发送、WorkerSession与完整视觉supervisor仍待接线。详见[World 原子回执验收](docs/audit-0.7-world-session-receipt.md)。完整目标active，整体估计仍约63%。


视觉停止后入口检查点（2026-10-03）：正常成功路径在实际Stop之后发布受限内部停止状态，归档期间保留入口读端；状态应用后合法心跳不再续租或写控制队列，ACK路由保持可用，控制接收端直到入口线程回收后才释放。两项socket事务与真实视觉子进程回归通过；双平台各1663项/零ignored、528个一致指纹、47组原生标记，测试并发为2。内部确认不代表父端ACK；实际批次发送与完整视觉supervisor仍需接线。详见[视觉停止后入口验收](docs/audit-0.7-visual-control-settlement.md)。完整目标active，整体估计仍约63%。


实际视觉流式交付检查点（2026-10-03）：显式 --vision-sim-session-stream 在实际Stop和归档校验之后发送全部原始World/物理事件，一次最多13项未确认，最后回执也须精确ACK；整个交付过程使用一个5秒截止时间，心跳和迟到ACK不能续期。真实子进程十二例含成功、缺失/错误/迟到确认，通信失败仍保留已停止完整归档，独立SDK回放通过。双平台各1663项/零ignored、529个一致指纹、48组原生标记，测试并发为2。父端当前仅验证批次保留，WorkerSession独立证据校验与完整视觉监督继续实施。详见[实际视觉流式交付验收](docs/audit-0.7-visual-stream-delivery.md)。完整目标active，整体估计仍约63%。


World 父端绑定接收层检查点（2026-10-03）：固定独立启动预期，逐批复核runtime/generation/correlation及证据帧顺序，最后回执经完整profile原子校验后才返回ACK序号；任何拒绝保留原前缀并锁定失败。真实socket完整成功与外来身份/重放/损坏最终回执等拒绝场景通过。双平台各1665项/零ignored、530个一致指纹、51组原生标记，测试并发为2。production WorkerSession独立启动来源与实际World monitor继续实施，实际stream父端仍为retained_only。详见[World 父端绑定接收层验收](docs/audit-0.7-world-bound-receiver.md)。完整目标active，整体估计仍约63%。


World 独立父端来源准备检查点（2026-10-03）：新增完整initial visual frame/calibration准备校验及按原始启动模板核对新generation、handshake clock、精确calibration变换的接口；真实视觉子进程测试父端在实体调用前已接入，既有独立成功/原子回执fixture改用来源构造。合法checksum/standalone结构下的来源替换、迟到记录、调用身份混用及模板策略替换均拒绝。双平台各1667项/零ignored、531个一致指纹、54组原生标记，测试并发为2。production WorkerSession调用/授权/初始lease时刻与完整视觉监督继续实施，实际stream物理父端仍retained_only。详见[World 独立父端来源准备验收](docs/audit-0.7-world-source-preparation.md)。完整目标active，整体估计仍约63%。


World 入场前准备与实际父端完整回执检查点（2026-10-03）：生产stream child在入场前持久原始proposal/grant/lease并重开核对，I/O后按实际clock入场且原期限不顺延；真实子进程测试父端按独立template/source/call绑定，最终完整profile通过后才ACK，parent_profile已为independent_prepared。双平台各1671项/零ignored、534个一致指纹、56组原生标记；macOS并发2、最终Linux并发1。首次Linux并行旧场景超时及single-thread日志harness误判已保留，修正后完整复验通过，不宣称并发负载资格。production WorkerSession World monitor及完整视觉监督继续实施。详见[World 入场前准备验收](docs/audit-0.7-world-pre-admission.md)。完整目标active，整体估计仍约63%。


生产视觉WorkerSession检查点（2026-10-03）：显式Supervisor启动经独立template/World/calibration准备屏障，普通会话与视觉实体调用互斥；生产monitor绑定原始入场前proposal/grant/lease，主动scoped heartbeat，原始最终profile原子验证后才ACK，成功完整drain/reap。真实五例覆盖成功、取消error与stationary terminal归档、已有文件、模型失败、peer template替换拒绝。双平台各1672项/零ignored、536个一致指纹、57组原生标记；macOS并发2、Linux并发1。非成功terminal流式证据、公开Agent/CLI与完整视觉supervisor入口继续实施。详见[生产视觉WorkerSession验收](docs/audit-0.7-visual-worker-session.md)。完整目标active，整体估计仍约63%。


World终止profile检查点（2026-10-04）：独立cause、完整原World/admission/heartbeat/运动历史、reserved Stop命令/ACK/静止反馈与原Terminal回执严格校验；最终13项批次原子提交，缺失/外来/mixed/gap或失败不提交前缀、不返回ACK结果且poisoned retry。真实native来源+实际simulation owner五例扩展覆盖caller/session/shutdown/watchdog/renewal；决策clock明确注入，terminal transport尚未接线。双平台各1672项/零ignored、537个一致指纹、58原生标记；macOS并发2、Linux并发1。完整非成功流式交付、adopted/partial Stop、deadline/fallback失败及公开入口继续实施。详见[World终止证据验收](docs/audit-0.7-world-terminal-profile.md)。完整目标active，整体估计仍约63%。


World终止接收层检查点（2026-10-04）：冻结独立scope/correlation/cause，复用身份、帧顺序与失败锁定保护；真实socket传输原生来源+实际仿真owner的五类完整停止记录，最终完整profile原子验证后才精确ACK。六类最终损坏、外来header与reader重建/重放均拒绝，保留原前缀且不发最终ACK。控制clock明确注入，生产终止sender/monitor仍未接线。双平台各1672项/37组、零ignored、537个一致指纹、59原生标记；macOS并发2、Linux并发1。完整目标active，整体工程估计仍约63%。详见[World终止接收验收](docs/audit-0.7-world-terminal-receiver.md)。


实际视觉终止交付检查点（2026-10-04）：worker在完整证明Stop并保存/重开三流后发送原始终止事件，最多13项单飞，独立scope/cause父端最终严格验证后才精确ACK。实际子进程新增取消/关闭/watchdog完整交付及缺失/外来/迟到ACK拒绝，均保持stationary归档、独立SDK Terminal回放与非成功退出；5秒交付不被心跳续期。旧生产monitor仍拒绝最终终止结果，但准确保留任何实际prefix（可为空），不伪造完成。双平台各1672项/37组、零ignored、537一致指纹、61原生标记；macOS并发2、Linux并发1。首次专项非空prefix假设失败已保存，修正真实时序断言后完整复验通过；根因未宣称确定。生产terminal monitor及完整公开入口继续实施。完整目标active，整体工程估计仍约63%。详见[实际视觉终止交付验收](docs/audit-0.7-visual-terminal-delivery.md)。


生产视觉终止监督检查点（2026-10-04）：生产World会话接收完整成功/终止结果，按实际已发出的可信取消/关闭请求冻结独立策略；原完整profile最终原子通过后才ACK。旧成功API对终止返回带完整原receipt/events的Typed Terminated error，实际退出仍为非成功。停止后迟到合法控制不会复活控制或重写实际成功；新增原dispatch/ACK之后、Observed之前取消的真实owner profile，必须有完整reserved Stop与静止反馈。首次回归与重复shutdown失败日志保留；确定性旧profile缺口已复现修复，不冒称已解释所有历史偶发失败。最终双平台各1673项/37组、零ignored，537一致指纹、67原生Worker测试/65行为标记；macOS并发2、Linux并发1，完整复验和独立验证器通过、专属容器已移除。adopted Stop/其他fallback、公开入口与长期愿景继续实施，整体工程估计仍约63%。详见[生产视觉终止监督验收](docs/audit-0.7-visual-terminal-monitor.md)。


视觉普通停止接纳检查点（2026-10-04）：完整独立终止profile支持取消在原Stop ACK之后、真实反馈之前/之后到达；保留原World checks、原action、许可与反馈，不重复下发或消耗许可，结果仍为非成功。新增两例真实有界Inbox/原生来源/仿真owner与原socket原子ACK验证。收尾发现取消后记录的反馈仍须证明实际采样晚于取消；旧检查误收的确定性失败已保存，补齐时间关系后重新做完整双平台资格。最终两端各1673项/37组、零ignored，537一致指纹、67原生Worker测试/66行为标记；macOS并发2、Linux并发1。独立验证器通过、容器移除、源码仅变更两个既有文件。AlreadyStopping/其他failure、公开入口与完整愿景继续实施，工程总体估计仍约63%。详见[视觉停止接纳验收](docs/audit-0.7-visual-adopted-stop.md)。


视觉普通停止期间watchdog检查点（2026-10-04）：独立终止profile支持原普通Stop ACK后、实际反馈后两个边界发生的原exclusive lease到期。严格保留原ordinary Stop与运行时独立reserved Stop、各自许可消耗/原目标/真实反馈和原SessionEnded终止；不删除或改写实际历史。真实有界Inbox/原生来源/仿真owner两例、socket原子ACK与四策略矩阵通过，原Stop目标/反馈替换与reserved Stop四类替换拒绝。旧Shape误拒绝稳定复现，修复后完整双平台资格与独立验证器通过：各1673项/37组、零ignored，537一致指纹、67原生Worker测试/67行为标记。macOS并发2、Linux并发1，专属容器及测试进程已回收，只变更两个既有源文件。AlreadyStopping/其他failure、完整公开入口与长期愿景继续推进，总体工程估计仍约63%。详见[视觉停止期间watchdog验收](docs/audit-0.7-visual-watchdog-stop.md)。


视觉监督入口检查点（2026-10-04）：既有 `kinetra-supervisor --vision-sim` 已接通绝对路径冻结配置、新目录录制、原实体四秒调用和生产成功/终止监督；完整原事件最终严格验证后精确ACK，分别报告物理结果与进程回收状态。真实入口成功、原目录拒绝/不覆盖、无效模型无成功及独立SDK三流回放通过。双平台各1675项/37组、零ignored，537一致指纹、68项原生Worker测试/68行为标记，完整验收与独立验证器通过。无新crate、依赖、schema或模型修改，专用容器已移除。见[视觉仿真入口使用说明](docs/visual-simulation-entry.md)和[完整验收记录](docs/audit-0.7-visual-supervisor-entry.md)。真实相机/硬件、其他失败profile、独立CLI依赖方案及长期愿景继续推进，完整goal保持active，总体工程估计仍约63%。


视觉任务期限交付检查点（2026-10-04）：监督者现在接收原任务期限导致的完整 Failed/DeadlineExceeded，保留真实受许可 Stop、原失败 stage/时间、全部原事件、最终精确ACK及非成功回收。新增真实有界Ingress五例覆盖精确/晚一期限、普通Stop反馈前后和合法续期；普通Stop验证超时保留旧Stop并证明独立新reserved Stop。真实生产WorkerSession新增100ms任务期限失败与独立SDK Terminal回放，取消/关闭/watchdog和正常入口回归保持通过。双平台各1676项/37组、零ignored，69原生Worker测试/70行为标记，537一致指纹、仅五个既有源文件变更，独立验收通过且容器移除。见[视觉任务期限验收](docs/audit-0.7-visual-task-deadline.md)。其他失败组合、真实传感器/硬件和长期愿景仍继续推进，完整goal保持active，工程估计约63%。


视觉超时停止后续请求检查点（2026-10-04）：原任务期限触发的安全Stop期间，
合法心跳与AlreadyStopping取消/关闭/会话失联已支持完整原失败交付。最多两个
真实反馈边界轮询槽；取消后停止轮询，心跳按原lease规则核对，不救活原期限、
不扩展grant/source/permit、不重复Stop。原生矩阵五扩十三例，实际100ms监督
中的反馈前心跳误拒绝已复现修复；此前独立并发拒绝不冒称已解释。
最终串行双平台各1676项/37组、零ignored，69原生Worker项/72标记、537一致
指纹，两个既有源文件变化，独立验收通过且容器移除。详见
[后续请求验收](docs/audit-0.7-visual-secondary-stop.md)。完整愿景继续active，
工程总体估计仍约63%，真实传感器/硬件与其他未证明失败组合继续推进。


World最终回执诊断检查点（2026-10-04）：拒绝原因现在区分原typed解码错误、
错误类型/互斥结果、缺失或过早回执、原action/目标/反馈/时间/结论/独立限值
不一致及封口。14类原生反例验证原前缀不变、无最终ACK和poisoned重试；原安全
条件未放宽。此前并发拒绝本轮未复现，不宣称根因已确定或修复。双平台各1677项/
37组、零ignored，70原生Worker测试、73标记、537一致输入指纹；五个既有源文件
变化，独立核验通过且容器回收。详见[回执诊断验收](docs/audit-0.7-world-receipt-diagnostics.md)。完整愿景保持active，
工程总体估计约63%，真实相机/硬件与其他未证明失败组合继续推进。


视觉终止发送端错误保留检查点（2026-10-04）：原执行失败且终止proof拒绝时，
两个原typed cause现在同时保留，后续cleanup失败不会覆盖它们。原关闭、归档、
拒绝交付与非成功结果保持严格；有完整proof的原失败仍可交付，但不能称为成功。
成功和Local模式不读取终止交付proof。见[行为与最终验收](docs/audit-0.7-visual-terminal-proof-errors.md)。
完整愿景保持active，真实相机/硬件与未证明失败组合继续推进。


视觉来源/授权期限边界检查点（2026-10-04）：新增九例真实原生来源、仿真owner
和独立scope验证，覆盖期限前/精确期限/后1ns以及三个原命令反馈阶段。期限前
保留真实受许可Stop与原任务失败；许可已过期时保留原FallbackUnavailable和
物理未确认，不能制造静止反馈或最终ACK。原权限、安全与接收规则未修改。
验收范围、首次失败和最终证据见[期限边界记录](docs/audit-0.7-visual-source-grant-boundary.md)；完整愿景继续active。


视觉监督入口现在接受可选实体和任务期限，默认行为保持原义。短期限保留真实
停止与超时失败；合法期限格式不续期原来源或授权。双平台各1682项及六类实际
入口检查通过，见[调用说明](docs/visual-simulation-entry.md)和
[验收记录](docs/audit-0.7-visual-request-options.md)。完整愿景继续active。


视觉模型已接入既有部署管理器，加载记录同步后报告就绪，实际卸载并关闭部署流
后释放原资源；完整迟到输出仍被保留，不能获得发布权。双平台各1684项及实际
监督执行/独立三流回放通过。见[模型生命周期验收](docs/audit-0.7-managed-visual-model.md)。
此检查点尚未联合评价部署流；后续进展见下方联合回放记录。完整愿景继续active。


视觉部署联合回放检查点（2026-10-04）：独立SDK现在可将原视觉/物理三流、
原推理候选和完整有限加载/卸载历史联合校验，显式--deployment/--attempt通过
后报告model_deployment=verified_original_interval。双平台最终串行各1685项及
实际监督后的联合回放通过；首次macOS并发监督测试连接提前结束，根因尚未
定位，不声称修复。见[联合回放验收](docs/audit-0.7-visual-deployment-replay.md)和
[调用说明](docs/visual-simulation-entry.md)。完整愿景仍active，整体估计约63%。


视觉入口决策时间检查点（2026-10-04）：可信入口先出队、再采样决策时间，
消除合法心跳在旧时间样本之后到达而被误判未来的竞态；原接收时间和权限/
期限不变。新增三种实际原生/唯一Sim设备对照并保留严格未来拒绝及实际停止。
双平台最终各1686项和实际监督/部署联合回放通过，macOS并发为2、Linux为1。
原UnexpectedEof根因仍未证实；失败诊断保留也经过实际超时失败验证。见
[采样顺序验收](docs/audit-0.7-visual-ingress-clock.md)及
[诊断保留验收](docs/audit-0.7-visual-session-diagnostics.md)。完整愿景仍active。


视觉原始文件重放检查点（2026-10-04）：既有 worker 新增有限离线入口，实际
supervisor/worker 关闭的原 RGB、准备张量、完整输出、原候选与三流记录可直接
重开。重新加载冻结模型与已知答案，4096 个概率各自逐位和完整投影必须一致；
重算摘要但改变的输出也拒绝。实际期限失败保持 Terminal，无新动作授权，
全部原文件不写入。双平台各1688项/37组、零ignored、539一致指纹及真实入口
重放通过；macOS完成四项Rust检查，固定Linux完成check/test（未安装格式/
Clippy工具）。见[验收记录](docs/audit-0.7-visual-offline-replay.md)和
[运行说明](docs/visual-simulation-entry.md)。原EOF根因、真实相机/硬件、公开
Agent整合与完整愿景仍继续推进，整体工程估计约63%。


视觉原事件查看检查点（2026-10-04）：独立SDK显式 `--events` 在可信三流及
全部请求的部署绑定通过后，打印全部原事件、记录/证据时间、clock、因果身份
和payload，保留生产者原顺序；输出中断不报告完整。命名路径为 `--events` 的
兼容性经过回归。最终双平台各1692项/37组、539一致指纹、84原生行为标记和
实际监督后的独立查看通过。见[验收记录](docs/audit-0.7-visual-original-events.md)
及[使用说明](docs/visual-simulation-entry.md)。真实硬件、公开Agent整合及完整
愿景继续推进，整体工程估计约63%。


有限视觉验收工具检查点（2026-10-04）：仓库内工具串联实际监督、独立部署/
原事件查看和原生重放，保留程序/输入/录制/日志指纹，失败不进入后续阶段。
macOS最终实际成功、错误模型和旧目录拒绝通过，5项失败路径测试通过；Rust
及冻结输入539指纹不变，沿用原双平台资格。工具本身不声称Linux/硬件资格。
见[验收记录](docs/audit-0.7-visual-qualification-tool.md)及
[用法](docs/visual-simulation-entry.md)。完整愿景继续active。


有限视觉验收工具Linux检查点（2026-10-04）：同一冻结工具在实际Linux执行
监督、独立SDK联合原事件查看和原生重放，成功、错误模型、旧目录拒绝及
5项失败测试均通过。原记录/日志哈希和541份输入不变；两个专属容器已独立
确认移除。完整Rust资格仍沿用此前双平台1692项；未借此宣称硬件/公开Agent
完成。见[工具验收记录](docs/audit-0.7-visual-qualification-tool.md)。


公开视觉Agent实施检查点（2026-10-04）：所有者明确认可后，worker/supervisor
到Agent的两个依赖、机器声明与工程合同已同步。父端新API将完整公开选择、
请求时间/期限和Accepted身份绑定原准备证据；10项请求及4项Accepted替换
均拒绝，不能降级为坐标或同一实体的新来源。双平台各1692项/37组、539一致
输入、85原生行为标记及旧实际入口/联合重放通过。见
[验收记录](docs/audit-0.7-public-visual-call-binding.md)。公开实际进程模式继续
实施，完整目标active；无需再认可同一方案。

公开视觉Agent交接检查点（2026-10-04）：补齐公共/私有编解码器的连续所有权
移交及原SDK pending World调用读取，保留序号、身份、完整选择与原时间。
真实owner拒绝调用前的执行时间，零记录且允许合法重试；重复读取不提前
认领，认领后再次读取及断开后读取均拒绝。双平台各1696项/37组、539一致
输入与原实际入口兼容回放通过。见[交接记录](docs/audit-0.7-public-visual-agent-handoff.md)。
公开进程模式仍在实施，未将这些接口测试计作端到端完成。

公开视觉Agent双期限检查点（2026-10-04）：新增显式可信准入接口，保持SDK
原任务期限/语义lease检查，另以同会话/时钟内更短的控制lease执行失联Stop。
原严格接口不变；撤销/过期、范围替换与重复owner拒绝。原生RGB模型+公共
SDK+独占仿真证明控制到期后真实停稳、原三流Terminal回放及公共Failed回执。
双平台各1700项/37组、539一致输入及旧实际入口兼容重放通过。见
[双期限验收](docs/audit-0.7-public-visual-control-lease.md)。公开进程模式继续实施。

公开视觉 Agent 实际 worker 检查点（2026-10-04）：显式新模式已接通公共发现、
World 读取、完整 SDK 选择调用、原可信唯一 owner、动作/Stop、原记录及精确
最终 ACK 后的公共回执。实际子进程十一类场景通过，缺少最终 ACK 不发布公共
回执；可信编号与视觉来源隔离。双平台各1703项/37组、542一致输入通过。见
[实际 worker 验收](docs/audit-0.7-public-visual-worker-process.md)。实际公共
supervisor 尚未接入，继续同一已认可方案，完整目标仍 active。

公开视觉 Agent 实际 supervisor 检查点（2026-10-04）：新显式入口已完成
真实父子进程公开发现、SDK World 读取、完整 selection 调用、原独立物理
profile/精确 ACK、匹配公共回执与 Clean/reaped；取消/关停/任务到期仍保留
非成功结论。新公开记录独立 SDK/原生4096位重现/全部原事件检查通过。
双平台各1707项/37组、546一致输入。见
[实际 supervisor 验收](docs/audit-0.7-public-visual-supervisor-process.md)。
继续公开模式故障矩阵与原完整愿景，未将冻结仿真视作完整产品完成。


2026-10-04 后续检查点：公开实际进程最终回执故障通过一个透明控制及十三
个真实传输故障场景；原停稳/最终ACK和原Completed记录保留，破坏的公共
回执不能返回联合成功。借用Event ID消除重复扫描中的整份事件复制，规则
和生产期限不变。双平台串行各1709项/37组、547一致且不变输入；独立新
公开入口、SDK/原生4096位/全部原事件通过。并发失败因果定位仍未完整完成。
见[真实传输故障验收](docs/audit-0.7-public-visual-wire-faults.md)。完整愿景仍 active。


2026-10-04 后续 SDK 检查点：现有 Agent state 提供按真正决策时刻选择原 World
实体的窄接口，拒绝过期、回溯时间及上下文身份替换，保持完整原记录。既有
World/native/实际父端请求组合通过；当前单次父端仍使用原 read instant，
不能视为真实 GPT 等待或持续自主闭环。双平台串行各1711项/37组、547一致且
不变输入通过；Mac四项Rust检查、Linux固定离线check/test、原DTO/依赖图、
实际入口及原生/SDK独立重现通过。详见[延迟选择验收](docs/audit-0.8-delayed-world-selection.md)。
[真实GPT多步骤仿真方案](docs/proposal-0.8-real-gpt-autonomous-simulation.md)已形成，
新增适配器/持续任务边界待针对该方案认可；API key未配置，整体愿景继续 active。

同一最终源码的后续四线程并发Worker复核：Mac/Linux各150项、89条原生
矩阵通过，生产期限未改，547输入仍一致；范围限Worker target及其实际
子进程，不等于整仓库所有target并发资格或历史故障完整根因已定位。
详细原日志、hash、命名场景及容器回收证据见上述延迟选择验收的并发章节。


2026-10-04 新GPT架构已获明确认可，开始按方案实施。独立OpenAI adapter已
具备有界HTTPS、strict工具提案、原call identity/continuation、失败关闭和
原SDK World绑定，供应商/认证/网络只在新适配器；Supervisor新向内依赖和
机器图约束同步。双平台串行整仓库各1726项/38组、556一致且不变输入，
原实际视觉/SDK/原生重放保持通过。详见[外部适配器验收](docs/audit-0.8-openai-adapter.md)。
15项新测试使用明确loopback协议替身，不能代替真实GPT；持续设备多步任务、
父任务预算/持久证据、生产GPT入口、真实API、Memory与实机继续实施，整体
愿景未完成。此前方案待认可状态已由本次明确认可解除，不再重复申请。


同次认可实施继续补齐自主任务声明和原task累计预算：原目标/身份/期限保持
不变，模型失败与replanning不退款或重置额度，拒绝超限/过期/倒退时间。
任务预算检查点双平台串行整仓库各1732项/38组、559一致且不变输入通过，原视觉真实
进程和原SDK/native重现保持通过。见[任务声明与预算验收](docs/audit-0.8-task-contract-budget.md)。
这是coordinator基础，不是持续多步执行、实际返回home或真实GPT的成功证明；
后续生产task owner/context/记录、真实API和Memory/实机继续按已认可范围实施。


### 有界自主子计划协调检查点（2026-10-05）

TaskPlanCoordinator已复用原sealed SkillPlanCoordinator/ChildSettlement，保留
原任务预算/期限，拒绝并发与跨计划身份重放；失败后新计划共同消耗运动和
恢复额度，额度不足不部分扣费。取消及原task/lease到期关闭后续动作，
迟到success不能重开；single入口明确单primary，原多步骤builder规则不变。
子计划协调检查点双平台串行整仓库各1741项/38组通过，561个选定输入一致且不变。
见[任务协调验收](docs/audit-0.8-task-plan-coordinator.md)。持续同一设备、World联合结算、home完成
判定、真实GPT及持久任务记录仍待整合；阶段A与完整愿景均未完成。


### World子动作可信结算检查点（2026-10-05）

WorldChildSettlementAdapter已将普通World来源联合回放、视觉World/校准/
物理三流联合回放接到原ChildSettlement分类；不完整来源、错误身份、未
结束执行及缺少独立校准不能生成可信结算。已有实际native/Sim动作在原
档案重开后验证原身份/时刻的VerifiedSuccess，拒绝后原记录保持有效。
当前最终双平台串行整仓库各1744项/38组通过，561一致且不变选定输入，
90原生标识各一次。见[World结算验收](docs/audit-0.8-world-child-settlement.md)。持续同一设备多步、
home任务完成判定、真实GPT和完整愿景仍未完成；检查点不替代阶段A验收。


### 访问并返回原起点的可信完成判定检查点（2026-10-05）

VisitAndReturnEvaluator已固定原始起点，累计无顺序访问事实，要求最后新鲜
实际反馈证明返回原pose且停稳；完整原IntentProposal与原task/子回执一致，
其他principal、重复/旧反馈、移位home和取消后迟到成功不能完成任务。接受
延迟事实推进任务时刻，后续动作不能倒退；最终完成关闭后续工作。
双平台串行整仓库各1750项/38组通过，563个选定输入一致且不变，91个原生
标识各一次。见[目标完成判定验收](docs/audit-0.8-visit-return-goal.md)。6项新目标场景为受控fixture，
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
历史资格不能代表当前合并源码。见[持续仿真验收](docs/audit-0.8-persistent-simulation-owner.md)。任务SDK/监督/
持久journal、真实GPT自行查询和恢复仍待接入，阶段A及完整愿景尚未完成。

### 仿真自主学习候选基础（2026-10-05）

[0.9 自主学习架构](docs/proposal-0.9-autonomous-learning-simulation.md)已获明确认可。
新增参考关联的有限动作候选、身体/任务/revision 身份、拍点与停顿，以及
基于新鲜停稳起点的纯身体适配。拒绝过期/错范围、活动范围越界和必要速度
超限；搜索/候选/试演额度归原任务总账，旧任务默认不开放学习额度。
本机合并源码 fmt/check/clippy/test 完整通过，1768项/39组，新10项受控行为
通过，原 native ONNX 启用。见[候选基础检查点](docs/audit-0.9-learning-candidate-foundation.md)。
此检查点没有真实参考检索、舞蹈试演/执行、跨任务 Memory 或真实 GPT 结果；
静态编译不授予执行权限、不证明舞蹈可执行或 AGI。合并源码未另跑 Linux。


### 原任务声明格式与 SDK 绑定检查点（2026-10-05）

独立version=1的原任务声明格式已保留完整身份、原时间/目标和七类累计预算，
1024字节解码上限与canonical Protobuf拒绝未知/重复/截断字段。SDK后续投影
不能替换原合同或倒退接收时刻，旧任务学习额度仍为零。固定源码副本上，
双平台各8项新行为测试通过，Agent/protocol all-target编译、Mac局部格式、
原DTO生成和架构图核对通过。整仓库原测试各1776项通过，但运行期间同
目录发生Runifold迁移，最终原输入一致性失败；新Rust最低版本还触发旧core
静态检查错误，当前完整合并资格未通过。见[任务声明/SDK证据](docs/audit-0.8-task-declaration-sdk.md)。
持续task通信、完整journal独立因果重开和实际模型自主恢复仍待接入。

### Runifold model integration (0.10)

The non-control adapter now supports explicit OpenAI and DeepSeek selection
through pinned Runifold 0.10.1 model/provider contracts. Credentials stay in the
selected adapter; the simulation worker does not inherit either API key.

For the local persistent mobile-base development task, configure the selected
key in your process environment, then run:

```bash
cargo build -p kinetra-worker -p kinetra-supervisor
./target/debug/kinetra-supervisor --brain-sim "$PWD/target/debug/kinetra-worker" deepseek deepseek-flash
```

The task visits two declared landmarks and returns to its measured initial home.
The model chooses the sequence using bounded tools; the existing worker owns
admission, authority, command safety, control and physical feedback verification.
Ctrl-C requests stop independently of model quota. Each turn offers only the
current state read or invocation; verified visited/remaining target lists drive
the next decision. At most two known proposal/schema corrections are allowed
with no dispatch of rejected arguments and no reset of the original budget. OpenAI selection uses
`openai gpt-5.4-2026-03-05` and `OPENAI_API_KEY`; DeepSeek uses
`DEEPSEEK_API_KEY`, with exact reviewed profiles for `deepseek-flash` and
`deepseek-v4-pro`. There is no automatic provider fallback or durable restart.

This is a local simulation interface, not a commissioned/authenticated production
Agent transport. Live DeepSeek visit-and-return succeeded on 2026-10-05; OpenAI
has native loopback protocol tests but no live acceptance in this integration.
The newer reference-learning simulation checkpoint below connects search, model
candidates, trials and formal planar execution. Experience reuse and video
understanding remain separate 0.9 milestones.
See [the approved boundary](docs/proposal-0.10-runifold-brain.md) and
[verification evidence](docs/audit-0.10-runifold-brain.md).

### Isolated candidate trials (0.9 checkpoint)

Timed planar candidates can run on an independent simulation device through the
trusted skill, authority, safety, policy and verification path. Evaluation checks
original arrival deadlines and stationary-hold samples. Original episodes are
causally replayed and retained in memory; trials consume the original task budget.

Run `cargo run -p kinetra-worker -- --dance-trial-check` for the explicitly
fixed-stimulus qualification. It uses no model or retrieved reference and grants
no formal execution authority. This fixed-stimulus entry is separate from the
newer reference-learning session below; experience reuse remains incomplete.
See [the trial checkpoint](docs/audit-0.9-isolated-dance-trial.md).


### 原任务起点持久档案检查点（2026-10-05）

原任务完整声明和同一Sim owner的实测home现可在任何动作前保存、同步、关闭
并独立重开；保留原时间、来源、地图/机体frame及浮点正负零，拒绝腐坏、缺失
字段和覆盖已有完整/部分文件。记录失败直接退出，不继续动作。
固定源码双平台各1792项/43组通过，585个所选输入一致且检查期间不变；Mac
四项整仓库检查通过。最终共享目录中4个模型接入文件已继续变化，因此不能
将固定源码资格扩展至当前整个共享目录。见[原任务起点档案验收](docs/audit-0.8-task-origin-archive.md)。
完整任务journal、模型自主规划/恢复和真实模型验收仍待实现；阶段A及完整愿景未完成。


### 原任务逐步物理/World档案检查点（2026-10-05）

明确持续仿真资格入口现在可创建新证据目录，在动作前保存原起点，每个
动作结束后、下一动作之前保存该步完整原物理Episode和当时World来源前缀。
逐文件同步、关闭、独立重开并联合因果重放；失败退出，已有目录/文件不覆盖。
真实进程测试证明重新checksum的旧来源替换仍被因果重放拒绝。
固定合并源码双平台各1797项/43组通过，590个所选输入一致且检查期间不变；
Mac四项整仓库检查通过。最终3个并行舞蹈试演文件已变化，本次归档代码不变，
所以不能将固定源码资格推广至当前整个共享目录。
见[逐步物理/World档案验收](docs/audit-0.8-task-physical-archives.md)。完整任务
journal（模型调用/预算/计划/恢复/终态）、真实模型自主闭环和完整愿景仍待完成。


### 原任务转换记录器检查点（2026-10-05）

任务协调器现保留原查询/模型等预算消耗、完整单步绑定、原能力准入、原
子结果与完整ledger、停止/期限和goal判定的有界只读历史。容量在启动时
按原预算分配；满/丢失后拒绝新决策和虚假完成，Stop和物理结算仍可处理。
实际同一Sim设备三步证明15条原查询→绑定→激活→结算→goal记录完整关联。
固定合并源码双平台各1811项/43组通过，591个所选输入一致且检查期间不变，
Mac四项整仓库检查通过；最终当前所选源码与验证副本完全一致。
见[任务转换记录器验收](docs/audit-0.8-task-transition-journal.md)。这仍是运行时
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
已获同一资格。见[原任务历史重放验收](docs/audit-0.8-task-journal-replay.md)。完整持久任务/模型/context/
调用去重、生产任务通信、真实模型自主闭环、Memory、实机和全部愿景继续实施；
既有机械入口仍为model=none task_journal=false task_acceptance=false。

### Reference learning and formal dance simulation (0.9 checkpoint)

The local learning session connects real Runifold model tools to bounded public
GitHub README research, original-reference candidates, isolated trials, feedback
revision and formal execution on the persistent simulation owner. Every successful
episode is saved, reopened and causally replayed before completion; model text or
trial success alone cannot finish the task. The worker receives neither API key.

```bash
cargo build -p kinetra-worker -p kinetra-supervisor
./target/debug/kinetra-supervisor --learning-sim "$PWD/target/debug/kinetra-worker" deepseek deepseek-flash '跳一段温和的舞蹈，回到起点并停稳'
```

Current scope: an eight-second accelerated planar dance, three to six targets,
two distinct nonhome poses, final return and verified stationary feedback. Original
model/search/candidate/trial/motion limits remain cumulative across revisions.
Live DeepSeek completion and an invalid-candidate revision were verified on
2026-10-05. Some live attempts failed retrieval, timing or capacity and are retained
as failures. This is local simulation, with no video imitation, experience reuse,
production Agent transport, humanoid or real-device qualification.
See [implementation and evidence](docs/audit-0.9-reference-learning-simulation.md).


## 2026-10-06：原转换存储与解码接入检查点

运行时新增不授予执行权的原操作输入，结合封闭原物理结果重建记录并要求逐条完整
比较；实际 Sim 验证删除原回执而保留相同操作仍被拒绝。协议新增有界原起点与不透明
记录容器，具备规范编码、校验、独占发布、同步关闭重开和错误原因保留。
固定 957 文件副本在 macOS 四项全仓库检查通过，1,838 项测试/45 组、原 91 个
native 标识各一次；固定 protoc 35.1 的四份 DTO 与 13 crate 架构检查通过。
此资格不覆盖共享目录后续修改，也没有重取本轮 Linux 资格。
见[原转换存储与接入验收](docs/audit-0.8-task-transition-storage.md)。记录内容的完整版本化编解码及实际 worker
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
源码与资格副本一致。见[完整转换编码与接入验收](docs/audit-0.8-task-transition-codec.md)。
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
见[模型调用记录实施与验收](docs/audit-0.8-brain-call-recording.md)。规范化对象记录不等于原 HTTP、完整任务 journal、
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
见[Brain 任务前缀接入与验收](docs/audit-0.8-brain-task-prefix.md)。模型/物理 InvocationId 的直接绑定、全部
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
见[动作前目标约束与验收](docs/audit-0.8-goal-admission.md)。此变化不更新原档案重放语义或提供恢复权限，
调用身份绑定、组合重开、生产认证、真实模型和完整愿景继续推进。

本轮冻结 970 文件副本完成 macOS 四项全工作区检查；双平台各 1,862 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。三项新目标约束行为案例及原
设备/视觉/SDK/重放检查通过，容器已移除，独立复核确认编译输入一致。


## 2026-10-06：模型提案与原物理调用动作前绑定

状态公布 worker 预分配的下一 InvocationId；记录化 Brain 在提交之前把原
response/call ID、全部已接受参数和该身份同步保存并重开。worker 检查该身份
属于当前物理槽位，结果与原物理事件携带同一身份；原上下文、目标与安全检查
继续独立执行。记录失败阻止提交，旧身份配合新上下文也不会产生新动作。
见[模型提案与原物理调用绑定验收](docs/audit-0.8-action-binding.md)。固定刺激只证明机制，完整去重、
公共组合重开、真实模型、Memory、硬件与全部愿景继续推进。

最终冻结 972 文件副本完成 macOS 四项全工作区检查；双平台各 1,866 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。四项新绑定行为案例及原
设备/视觉/SDK/回放检查通过，独立复核确认编译输入一致，专用容器已移除。


## 2026-10-06：原模型调用的重复提交返回原反馈

supervisor 提交完整原 task/session、response/call ID、参数与 InvocationId，worker
在首次动作前保留有限去重槽位；记录化路径先同步重开原请求，结算后保存原结果。
同参重复（含执行中和新状态后）返回原字节，异参拒绝，不增加物理步骤。原反馈
时间不会刷新，容量仍固定。见[原模型调用重复提交验收](docs/audit-0.8-call-dedup.md)。公共组合重开、
完整拒绝与 delivery 记录、认证、真实模型、Memory、实机和全部愿景继续推进。

本轮冻结 974 文件副本完成 macOS 四项全工作区检查；双平台各 1,869 项 / 45 组，
零失败、零忽略，原 91 个 native 标识各一次。三项新去重案例和原入口/SDK/回放
均通过，独立复核确认编译输入一致。Linux 统计脚本修正后沿用原完整测试日志，
单独补充入口证据导出；两次专用容器均已移除。


## 2026-10-06：有界本地命令观察

原输入、已处理拒绝、重复响应及本地写入阶段接入原任务记录；执行中只保存有界内存，结算后写档案。公共单项只读格式可独立校验身份、时间、容量和原字节。见[命令观察验收](docs/audit-0.8-command-observations.md)。组合完整重开、认证和全部失败覆盖仍需推进。

固定 976 文件完成 macOS 四项检查；最终 macOS 与 Linux 各 1,876 项 / 45 组，七项新增观察案例及原 91 个 native 标识通过。Linux 首次两个旧视觉接口案例发生超时/EOF，原日志保留；同一固定代码在 macOS 结束后的 Linux 单独全量复核通过，根因仍未确定。614 项编译输入一致，两次专用容器已移除。


## 2026-10-06：原命令历史的一致性检查

公共历史校验接入连续来源、独立计数、原时钟、输入/输出阶段与完整重复字节关联。开放输入和未结算本地输出仍显式保留；它不提供认证、物理结果或重新执行。见[命令历史验收](docs/audit-0.8-command-history.md)。组合公共重开与完整愿景继续推进。

固定 978 原文件完成 macOS 四项全工作区检查：1,882 项 / 45 组，原 91 个 native 标识各一次。Linux 单独完成 protocol 203 项与实际 Brain 会话 14 项，六项新增历史案例双平台通过；此范围不称为 Linux 新全工作区资格。627 项 crate/资源/Cargo 输入与当前工作区一致，专用容器已移除；中间复核发现的等价空白输入误拒绝已修正，原源码及日志保留。


## 2026-10-06：有限命令 producer 的关闭

原接收线程独立报告数量、结束时间和原因，记录 producer 在已结算退出时保存原分配数量；未观察到 ingress 结束时保留不完整。公共关闭检查拒绝遗漏帧、开放阶段和晚到来源，不把上限或失败关闭称为任务成功。见[命令关闭验收](docs/audit-0.8-command-close.md)。完整组合重开与愿景继续推进。

固定 980 原文件完成 macOS 格式/编译/严格检查；全工作区测试范围分阶段完成 1,888 项 / 45 组。首次脚本总时限退出后保留原 42 组，只补完同一源码尚未到达的三个目标；原日志及摘要保留。原 91 个 native 标识在完整组合日志各一次。Linux 单独完成 protocol 207 项与实际会话 16 项，六项新增关闭行为双平台通过；628 项编译与资源输入一致，专用容器已移除。

## 0.8 最终会话组件关联

最终关闭绑定原起点、最终任务/世界前缀与按序物理子档案的完整字节及数量，公共只读检查拒绝遗漏、调序和旧前缀替换。零来源保持没有世界对象，仍不等于任务因果证明或认证。见[会话组件关联验收](docs/audit-0.8-session-component-binding.md)。完整愿景继续推进。

## 0.8 原会话只读因果重放

公开 worker 离线入口用独立原起点重开关闭、命令、最终任务/世界和物理子档案，重建物理结果与全部任务转换字节；重新计算摘要的虚假结果声明仍拒绝。重放不启动设备，不产生新执行，模型决策关联仍待完成。见[会话因果重放验收](docs/audit-0.8-session-causal-replay.md)。完整愿景继续推进。

## 0.8 原模型动作关联

公共只读关联校验原请求/响应、接受决定和动作绑定的相同作用域、调用及六个参数，不把绑定记录当成当前执行许可。跨轮次原预算、状态来源和 worker 执行关联仍继续推进。见[模型动作关联验收](docs/audit-0.8-model-action-association.md)。

原模型与 worker 命令回执的只读关联见 [验收记录](docs/audit-0.8-worker-model-feedback-association.md)；关联不代表物理成功或完整模型因果重放。

公开组合离线入口见 [所选模型动作与物理任务重放验收](docs/audit-0.8-combined-selected-replay.md)；整段模型历史仍单独标记未验证。

原模型预算与判断时刻的只读前缀校验见 [验收记录](docs/audit-0.8-original-model-budget-prefix.md)；旧记录缺失依据时不视为已验证。

原模型消息续接的只读前缀校验见 [验收记录](docs/audit-0.8-original-model-message-prefix.md)，完整模型历史仍待验证。

原模型记录生产端的精确结束范围见 [验收记录](docs/audit-0.8-original-model-producer-close.md)；结束不替代模型语义、原来源或物理结果验证。

已封存模型历史的完整消息、原预算及原工具快照只读回放见 [验收记录](docs/audit-0.8-closed-model-history-replay.md)；未完成尾部与未知原来源保持显式未知。

公开大脑入口现支持显式的一次可恢复场景变化，运行方式和边界见 [验收记录](docs/audit-0.8-recoverable-scene-scenario.md)；受控刺激仍不替代真实模型恢复验收。

Worker 传输换行与原反馈正文的一致性修正见 [验收记录](docs/audit-0.8-worker-feedback-frame-body.md)；保留正文原字节，不转换旧记录或放宽关联条件。

规划观察的原时钟、来源、坐标系与排他有效期见 [验收记录](docs/audit-0.8-planning-observation-provenance.md)；查询新鲜度不等于当前动作权限。

模型规划所见的原始实体几何及实际场景变化见 [验收记录](docs/audit-0.8-planning-scene-geometry.md)；几何是带来源的数据，不是执行命令。

完整模型历史与 Worker 原始动作反馈关联见 [验收记录](docs/audit-0.8-whole-model-worker-feedback.md)；原模型结束状态与物理成功分别核对。

原始规划观察与消耗上下文关联见 [验收记录](docs/audit-0.8-planning-observation-association.md)；关联不授予观察或执行权限。

GPT 原加密续接兼容见 [验收记录](docs/audit-0.8-openai-encrypted-continuation.md)；保留完整必要续接，仍拒绝明文思考和未知供应商载荷。

2026-10-07 用户授权的 DeepSeek 真实模型正常任务及一次故障恢复通过，原模型/Worker 记录保存后独立回放通过，见 [验收记录](docs/audit-0.8-deepseek-live-simulation.md)。这不是 OpenAI/GPT、Memory 或实机验收。

### Explicit historical Memory in local brain simulation (0.11)

An operator can add `--memory-repository ABS_CANONICAL_PRIVATE_DIR`
and `--context-robot ROBOT_HEX` to `--brain-sim`, together with an original
`--record-directory ABS_NEW_DIR`. The paired directory must already exist and
have private 0700 permissions; it is never selected by model arguments.
The existing opt-in simulation experience export is enabled for this route.

With the same trusted directory and robot binding, `--record-task-memory`
also publishes the original Task declaration before any action. Query
`task-declaration-v1` to retrieve its original goal identities, clock/window and
all cumulative ceilings. Only that exact task/session/principal/window can
retrieve the record. Each query and Context read rechecks the current complete
source bytes; missing or damaged originals are excluded. Declaration memory
asserts no plan, progress, current state, physical result or restored permission.
The flag is an operator configuration, not a model mutation tool. Knowledge
producers and full Task progress/lifecycle memory remain unfinished.

`read_memory` accepts at most 256 bytes of literal keywords. Historical results
preserve source references, original query charges and explicit degradation;
they grant no execution authority and cannot update goal progress. The model
must obtain a new `read_state` before proposing an action. Original query
archives remain in the Worker recording and exact feedback remains in the model
journal. Local route tests use actual Worker processes with provider=none;
combined model/Memory/physical replay and live cross-task model acceptance remain
pending. See [checkpoint 23](docs/audit-0.11-model-memory-tool.md).

The offline `--brain-sim-replay` entry supports an independently selected
`--memory-robot ROBOT_HEX` with `--model-close` and `--planning-observations`.
It reopens original query archives by finite Worker input index, checks exact
model/Worker Memory feedback and subsequent consumed fresh state, then runs the
existing independent physical replay. It creates no model or execution and
preserves incomplete original goals. The legacy planning verifier still refuses
Memory history unless this explicit association path is selected. See
[checkpoint 24](docs/audit-0.11-model-memory-joint-replay.md).


A complete simulation Task progress source can be inspected offline with
`kinetra-worker --task-progress-source-replay ROOT BUNDLE EXPECTED_SHA256 ROBOT_ID`.
The independently retained root and whole-source digest bind the original task
prefix and complete World/physical child bytes; every task record is regenerated
and compared before historical progress is printed. This command performs no new
execution or repository publication. It does not enable live progress queries;
see [the progress-source byte audit](docs/audit-0.11-task-memory-progress-bytes.md).

The ordinary Memory source worker also verifies registered progress records by
reopening both the initial and current complete sources, comparing their full
original task roots, and checking that the current history extends the initial
history. Both files are rechecked before delivery; a cached projection cannot
hide a missing or corrupt source. This query backend has simulation tests;
automatic progress publication and actual model retrieval remain pending. See
[the progress-query audit](docs/audit-0.11-task-memory-progress-query.md).


For explicitly configured direct Worker simulation sessions,
`--record-task-progress-memory` replaces `--record-task-memory` and additionally
publishes complete progress at settled idle checkpoints. It requires the same
robot scope, private memory repository, and evidence directory. Query/model
charges alone do not publish revisions. Initial/current sources are cold checked
before each atomic correction; missing sources or removed records refuse
publication. Background preparation shares the existing bounded source service
and cannot extend a query deadline. Actual model retrieval and complete progress
Context delivery remain pending; see [the publication audit](docs/audit-0.11-task-memory-progress-publication.md).


Complete local Context responses may use explicitly versioned lossless Context
archive v2 when the original v1 response exceeds the unchanged local capacity.
Original v1 artifacts still reopen and re-encode exactly. The compact format
shares repeated metadata and retains every field, receipt and source reference;
expanded and encoded capacities and the original query deadline remain bounded.
Trusted progress prewarming transfers already replayed immutable facts through
the existing source service; current files are still checked at every read.
Actual simulation tests deliver both initial and updated progress Context and
withdraw older revisions. Actual provider/model progress decisions remain pending.
See [the Context delivery audit](docs/audit-0.11-task-progress-context-delivery.md).


Supervisor `--brain-sim` also accepts the trusted
`--record-task-progress-memory` option with the existing private repository,
robot scope and recording directory. It is mutually exclusive with the original
declaration-only option. The model-facing Context projection exposes complete
decoded domain data for either archive format and retains the exact original
query digest; storage dictionaries are not model domain fields. Actual
provider-free Supervisor/Worker tests cover initial and updated reads and three
fresh-state-bound simulation actions. Real model progress decisions remain
pending; see [the Supervisor progress audit](docs/audit-0.11-supervisor-task-progress.md).


A controlled normalized model fixture now joins eight original model records,
actual progress Memory and full v2 Context queries, fresh State, and three
verified simulation actions through independent roots and closed histories.
Export-only progress recording provides no model read guidance. Real provider
progress decisions remain pending; see [the model progress joint audit](docs/audit-0.11-model-task-progress-joint.md).


The versioned model window can link duplicate Memory records to an exact later
complete Context, preserving original journal bytes and query facts. Legacy
windows remain replayable. Real DeepSeek progress/context reads are verified,
but the subsequent task still exceeds the unchanged input limit; provider task
acceptance remains pending. See [the input capacity audit](docs/audit-0.11-model-task-progress-window.md).


Real DeepSeek now completes one nominal progress-aware simulation task within
the original limits: eight calls, three verified actions, maximum reported input
7,593 of 8,000 tokens. Full Context is delivered before the source-linked v5
window retains its complete Memory and guide after a fresh State. Independent
model, query, planning and physical replay verifies the original goal. Legacy
windows and failed records remain intact. This is simulation acceptance only;
see [the complete Context and real progress audit](docs/audit-0.11-context-scalar-sharing.md).


Source-linked Knowledge now supports bounded historical preference/scene
assertions, trusted publication, cross-task reads, complete-prefix correction
and persistent deletion. Independent Worker/operator tests verify original
sources, unchanged retention, withdrawn old Context, and missing/unsafe source
exclusion. Assertions provide no physical truth or execution authority.
All seven qualification stages and 2,269 tests pass. Actual model use of
Knowledge remains pending; see [the Knowledge audit](docs/audit-0.11-knowledge-memory.md).


Actual DeepSeek now reads source-linked Knowledge and full Context across
tasks in two bounded simulation cases: a synthetic preference selects target
order, and a conflicting old scene summary does not replace the current task
or fresh State. Both original goals and six actions pass independent model,
query, planning and physical replay; six missing/substituted-source checks
refuse acceptance. These are synthetic assertions with real model calls,
not real-world knowledge or hardware validation. See [the real Knowledge
model audit](docs/audit-0.11-knowledge-real-model.md).


Explicit trusted `--memory-expire` maintenance now atomically clears expired
Memory bodies while preserving tombstones, original sources and delivered
history. Missing, foreign or rolled-back clocks reject the entire batch;
no-op maintenance preserves generation and bytes. Identity slots remain
reserved. All seven qualification stages, 2,275 tests and independent
expiry/real-model replays pass. Source GC and long-term identity capacity
remain pending; see [the expiration audit](docs/audit-0.11-memory-expiration.md).


Trusted `--memory-collect-expired-knowledge-sources` maintenance collects at
most one canonical Knowledge source whose original retention expired and
whose ID has a newer tombstone, while protecting every current reference.
It preserves the Memory archive, Task/physical source formats and identity
tombstones. A durable fixed intent precedes unlink; unresolved intents refuse
retries. All seven stages pass on the second fixed-source qualification with
2,282 tests and independent collection/history checks. The first run's
existing visual Deadline failure remains unexplained and retained. General
source GC, long-term identity capacity and automatic crash recovery remain
pending; see [the collection audit](docs/audit-0.11-knowledge-source-collection.md).


Failed learning attempts now retain and reopen closed original motion Episodes
before permitting candidate revision. Failure summaries preserve task/body/source
lineage, actual stop time and original budget; archive failures close the task
without retry or success. Later success preserves earlier failure bytes.
All seven stages, 2,284 tests and independent seven-Episode replay pass.
These are controlled offline simulation fixtures; partial hold sampling and
cross-task model learning remain pending. See [the failed learning audit](docs/audit-0.9-failed-learning-episodes.md).


## Learning model records (checkpoint 57)

Append `--record-directory ABS_NEW_DIR` to `--learning-sim` to preserve the original normalized model conversation and tool feedback. The explicit learning profile keeps the original 250,000-token/24-turn ceiling; legacy navigation records remain bounded by 100,000. Read a closed learning model history with:

```text
kinetra-supervisor --learning-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_DIRECTORY
```

Supply independently retained original identities and files. This read-only command evaluates model-history consistency; physical outcomes, task success and real-provider provenance remain separately unverified. Controlled fixture verification and qualification limits are documented in [the learning model record audit](docs/audit-0.9-learning-model-records.md).

## Real learning failure associations (checkpoint 58)

`python3 tools/qualify_learning_record.py --help` describes the read-only join of explicitly selected original learning model records and physical Episode sources. It delegates typed replay to the qualified public Rust replayers, checks original task/reference/candidate/physical identities and preserves unavailable terminal proposal outcomes. It does not call a provider, launch a worker or verify task success.

Two new real DeepSeek tasks both failed within their original budgets. Their three failed trials and nine physical Episodes were independently joined to original model feedback; ten substituted, missing, linked or oversized source cases were refused. See [real learning failure evidence and current limitations](docs/audit-0.9-real-learning-failure-joint.md).


## Original learning budget continuation (checkpoint 59)

The worker stops when the original remaining budget cannot support the next required learning stages; it reports a named `continuation_blocked_by` reason. Checks reserve nothing and extend no deadline. A passed final trial may still proceed to formal execution without another candidate or trial credit. Schema correction feedback retains the actual worker terminal status.

Full qualification passed 2,296 tests / 58 groups and 21 independent scripts. One new real DeepSeek task revised two failed trials, passed the final available trial and completed formal simulation with 9 model calls and 10 original physical Episodes. The independent recorded feedback, sampled timing and home/stop evidence are documented in [the continuation audit](docs/audit-0.9-learning-continuation.md); this is a scoped accelerated simulation result.


## Explicit stopped-motion experience sources (checkpoint 60)

`AgentMemoryEpisodeReader::decode_stopped_motion` derives historical failure only from a fully associated failed/interrupted Episode with matching Stop ACK, stationary feedback and independently recomputed fallback verification. It uses `stopped-motion-v1`; ordinary decoding still leaves terminal failures physically unknown. Records carry original targets, skill/device identities, source clocks and conditions, with no current state or execution authority.

The read-only inspector accepts independently selected association metadata and commissioned parameters:

```text
stopped_experience EPISODE INDEPENDENT_BINDING RUNTIME32 GENERATION32 DEVICE32 POSITION_TOL HEADING_TOL LINEAR_SPEED_TOL YAW_SPEED_TOL
```

Build it with `cargo build -p kinetra-agent --example stopped_experience`. Source integrity does not authenticate its producer or body configuration. Full qualification passed 2,301 tests / 60 groups and 22 independent scripts, including cold task-B query/deletion fixtures and nine public-entry refusals. The learning model route and complete reference/candidate context remain unfinished; see [the source audit](docs/audit-0.9-stopped-experience-source.md).

## Registered stopped-motion history (checkpoint 61)

The explicit trusted operator can publish a verified stopped failure into an existing private warehouse:

```text
kinetra-worker --memory-publish-stopped ABS_REPO PRINCIPAL32 ROBOT32 EXPECTED_GENERATION ABS_INDEPENDENT_BINDING ABS_EPISODE RUNTIME32 GENERATION32 DEVICE32
```

This uses existing sole-writer/CAS storage and fixed local simulation commissioning. Ordinary Worker queries reopen registered source files and withdraw missing, corrupt or ambiguous evidence; deletion remains a tombstone. The operator supplies independent metadata; source integrity does not authenticate a producer. This does not connect the learning model's Memory route or demonstrate learned transfer. See [the registration audit](docs/audit-0.9-registered-stopped-experience.md).

Checkpoint 61 qualification passed 2,306 tests / 60 groups, 13-crate architecture checks and 23 independent checks; the full vision remains active.

## Learning-task history reads (checkpoint 62)

The learning Worker can explicitly read an existing private warehouse with `--learning-sim-session --memory-repository ABS_REPO --context-robot ROBOT32`. Its Memory extension uses a local v2 command; original commands remain v1. Queries retain the actual dance task and share its original query allowance with body reads. Source IO is polled without blocking control; cancellation and expiry retain original charges and outstanding IO credits.

Sealed admission/result receipts keep the original scope, clocks, limits and sources. They record prepared history, not model delivery or execution authority. The learning model's tool route and complete delivery association remain pending. See [the learning Worker audit](docs/audit-0.9-learning-worker-memory.md).

Checkpoint 62 passed 2,313 tests / 60 groups, all 13-crate architecture checks and 24 independent checks. The full vision and learning-model delivery route remain unfinished.

## Learning-model Memory route (checkpoint 63)

Explicit `--learning-sim` Memory configuration now requires `--record-directory ABS_NEW_DIR --memory-repository ABS_REPO --context-robot ROBOT32`. The distinct `bounded-learning-memory-v1` profile preserves the original learning budget and excludes navigation/device tools. Body discovery is followed by one read-only history query, then the original reference/candidate/trial/formal path.

Strict Worker receipt projection preserves original identities, limits, clocks, charges and complete history. Closed-source verification requires the committed feedback to appear in the next accepted normalized call; a saved/committed receipt without that call is refused. The read-only `--learning-memory-model-replay` entry independently associates selected sources. Controlled actual-Worker tests do not establish a real provider, learned transfer or physical completion. See [the route audit](docs/audit-0.9-learning-memory-model-route.md).

Checkpoint 63 passed 2,322 tests / 60 groups, all 13-crate architecture checks and 25 independent checks. Full and incomplete consumption histories were independently distinguished; real-provider learning and transfer remain unverified.

## Original learning Memory replies (checkpoint 64)

The learning Worker now durably captures each complete prepared Memory reply before stdout emission. `memory-read-N-wire.json` preserves original Worker status and charges alongside the sealed receipt. Exclusive collisions or persistence failures keep the original file and suppress unrecorded replies. Prepared files still require closed-model feedback/next-request association to establish consumption. See [the original-response audit](docs/audit-0.9-learning-memory-original-wire.md).

Checkpoint 64 passed 2,323 tests / 60 groups, the 13-crate architecture check and 26 independent checks. A real DeepSeek task independently verified consumption of an original failed Episode through the saved Worker reply and the next accepted model call. The task itself failed: three candidates were rejected before motion, then reported input exceeded the unchanged 8,000-token per-call ceiling (8,215). No trial or motion occurred. Compact versioned history and actionable timing feedback remain open; this is no learning-transfer or physical-success claim.

## Compact learning history (checkpoint 65)

New explicit Memory sessions record `bounded-learning-memory-v2`: the model receives the fully validated decoded history, receipt metadata and original query archive digest, without a second hex-encoded copy of the same snapshot. Complete Worker source replies remain durable. Original v1 roots and projections retain their replay semantics; association verification selects the exact projection from the original root.

Rejected bounded dance candidates now receive per-segment transit lower bounds from the same configured body limits, including time occupied by preceding holds. These are necessary bounds only; static admission and actual trial/formal safety remain required. Original budgets and authority remain unchanged. Qualification and live evidence are tracked in [the compact-history audit](docs/audit-0.9-learning-memory-compact.md).

Checkpoint 65 passed 2,327 tests / 60 groups and 28 independent checks. Controlled history shrank by 57.1% without omitting decoded evidence. A new real DeepSeek task consumed the original history and timing feedback, stayed below the original input ceiling (maximum 6,707 / 8,000), and reached an accepted candidate. Its isolated trial failed on the final cue and stopped at the original candidate limit; three Episodes were independently joined and no formal execution occurred. Learning-task success and transfer remain unverified.

## Source-linked execution context (checkpoint 66)

The learning body query now describes the same fixed proportional policy used by trial/formal execution, including deceleration, 5 mm / 5 mrad Stop conditions and the 10 ms simulation step. Original parameters and safety remain unchanged. The original task stores this configuration; each paid query rechecks its original digest, records admission and persists the complete reply before emission. Configuration metadata is neither a current physical observation nor execution authority. See [the execution-context audit](docs/audit-0.9-learning-execution-context.md) for qualification and limits.

Checkpoint 66 passed 2,330 tests / 60 groups and 31 independent checks. A real DeepSeek task received the source-linked policy configuration in its next accepted call and stayed within the original input ceiling (7,551 / 8,000). It still exhausted four candidates and failed its isolated trial on the second cue; two Episodes were independently joined, and no formal execution occurred. Correct configuration delivery does not establish reliable planning or learning transfer. The complete learning-context source bundle remains open.

## Typed learning context (checkpoint 67)

Core now defines `LearningContextPacket` for the original dance task, original usage, scalar observation lineage and bounded source-role references. Same-revision trial/formal relationships are checked without fabricating a navigation declaration. Failures, cancellations and unknown outcomes remain distinct; prepared history is not a delivery acknowledgement. Protocol provides an independently versioned historical `LearningContextArchive`, and the existing offline example can inspect it with an independently selected task/session/clock. These types grant no authority and do not validate source files or physics. Live Worker/model context assembly and cross-task experience integration remain in progress. See [the context-contract audit](docs/audit-0.9-learning-context-contract.md).


Checkpoint 67 qualification: all seven stages, 2,342 tests across 60 groups, 13 crate architecture declarations and 32 independent checks passed. The first two failed qualifications and original expiry evidence remain recorded; production deadlines and control policy were not relaxed. This qualifies the domain/archive foundation, not live learning-context assembly.


## Actual learning Worker context (checkpoint 68)

The existing local learning adapter now supports an explicit v3 read-only Context command. It binds original owner-pinned source bytes, composite trial children, the actual formal-device observation and the shared original query ledger. An ordinary single-slot IO worker cold-checks sources without joining it on Stop. Prepared historical Memory receipts remain distinct from current repository validity, delivery and model consumption. Worker source assembly and controlled learning-model Context consumption are implemented; Explicit Supervisor Context composition is implemented as described below; aggregate learning experience remains in progress. See [the Worker context audit](docs/audit-0.9-learning-context-worker.md). The pure learning Context projection API additionally passed 2,363 tests and 34 independent evidence checks, including nine actual Worker replies and 29 refusal cases; see [the model projection audit](docs/audit-0.9-learning-context-model-projection.md). The explicitly versioned learning Context profile and next-request association passed all seven fixed-source qualification stages, 2,372 tests in 61 groups, the 13-crate architecture check and 36 independent checks. Two actual Worker corpora prove initial Context consumption with controlled normalized model callbacks, including compact Memory. Bounded archive-prefix validation and exact cold Context byte comparison reduced repeated work while preserving original deadlines, query charges and strict external decoding. Both earlier full failures remain recorded. The later Supervisor/v2 stage below qualifies refusal handling and controlled post-trial consumption; real-provider and broader learning acceptance remain open. Checkpoint 68 passed all seven fixed-source qualification stages (2,359 tests in 60 groups), the 13-crate architecture check and 33 independent evidence checks; qualification round 11 is retained. Checkpoint 68 alone establishes Worker source assembly; the subsequent controlled consumption qualification remains scoped as above and does not complete the full vision.


The explicit `--learning-context` Supervisor route and `bounded-learning-context-v2` history passed seven fixed-source gates, 2,385 tests / 61 groups, 13 crate architecture declarations and 37 independent checks. Complete post-trial history (74,391 bytes) stays retained while each normalized model input remains within 8,000 estimated tokens. Three original trial Episodes and explicit source-unavailable consumption were independently replayed; no formal execution or real-provider Context task is claimed. Two failed full runs and a sampled failure remain preserved. The original deadlines/charges remain unchanged; only the existing SHA-256 dependency receives a debug compiler optimization with assertions retained. See [the bounded Context audit](docs/audit-0.9-learning-context-model-projection.md) for scope and open work.


A subsequent real Supervisor→DeepSeek run independently associated two original Context outcomes with later accepted provider responses (six original calls / 60k reservation, maximum estimated/reported input 4,289/5,536). It failed when the provider invented an unoffered, globally unknown tool. The original failed history is preserved; no candidate, trial or formal execution was dispatched. This verifies real Context consumption and refusal, not autonomous task completion.


Explicit `--learning-proposal-recovery` alongside Context opts new tasks into `bounded-learning-context-v3`. Unknown bounded names become rejected, non-executing proposal data; no alias is mapped and the original two-correction / model / task budgets remain. Old v2 roots stay strict. The pending-rejection feedback exposes exactly the single offered schema. Fixed-source qualification passed 2,391 tests / 61 groups, all seven gates, 13 crate architecture declarations and 39 independent checks, including replay of the prior real-v2 failure. Controlled recovery used an actual Worker with three original model reservations and zero motion; a complete real v3 task remains a separate gate. See [the recovery audit](docs/audit-0.9-learning-context-model-projection.md).


A separate real v3 Flash run exercised non-executing recovery and continued after unknown/premature tool calls. Eight original calls / 80k reservation associated three Context outcomes with later accepted provider responses. A third schema error then exceeded the unchanged two-correction allowance: heading targets 900/-1100/1000 violated the original [-500,500] bound. No candidate, trial, formal action or motion was dispatched. Real recovery is verified; autonomous task success remains open.


Rejected typed-candidate revision accounting is now qualified. A separate original DeepSeek Pro task correctly rejected an out-of-body-range candidate, then exposed a Context binding bug: the Worker had consumed a revision even though no candidate was accepted. Context now bounds the reported revision by accepted source history and burned candidate credits, retaining the absent current candidate. Qualification passed 2,393 tests / 61 groups, all seven gates, 13-crate architecture and 40 independent checks. Actual Worker controlled continuation and read-only replay of the original Pro final Context passed; the old task remains failed and its unconsumed Context is still excluded. No new provider call or hardware acceptance is claimed. See [the rejection-accounting audit](docs/audit-0.9-learning-context-model-projection.md).


Native learning tools now explain their distinct roles, radial/timing constraints and trial/formal success boundaries, using the current offered tool's description. Names, JSON schemas, metadata, budgets and device/control paths are unchanged. The second fixed-source qualification passed 2,394 tests / 61 groups, all seven gates, 13-crate architecture and 41 independent checks. A first native-recorder timeout remains preserved; its original two-second limit was not changed and the root cause is unconfirmed. A new real Pro comparison returned the offered function on all eight calls, but failed on candidate timing and then reported input 8,008 > 8,000. Three Context outcomes have later accepted responses; the last was sent but its next response was rejected, so complete consumption remains refused. This does not prove reliable planning improvement or task success. See [the current audit](docs/audit-0.9-learning-context-model-projection.md).


The preceding v3 release declared lossless message window v7. Repeated byte identities/digests and immutable task identities use bounded dictionaries; an earlier identical execution profile may reference the complete original TaskOrigin document in the latest Context. Original journal pairs and document strings remain unchanged, and decoding must reproduce the full original projection. Legacy v3/window-v6 histories retain exact replay. A captured original request shrank from 25,242 to 23,687 normalized bytes without raising the 8,000-token ceiling. Second-round qualification passed 2,397 tests / 61 groups, all seven gates, 13-crate architecture and 42 independent checks. The first round's paid Context delivery expiry and 74 source files remain preserved; its cause is unconfirmed. A new real Pro run verified dictionary delivery and restoration, but still failed: the first cue rejection exceeded the 250mm body radius and final reported input was 8,147. Four Contexts have later accepted responses; the last has none, so complete consumption stays refused. No trial, formal execution or motion occurred. See [the lossless-window audit](docs/audit-0.9-learning-context-model-projection.md).


### Necessary candidate feasibility feedback

Rejected typed candidates now receive bounded geometry and total-time diagnostics in the existing Worker module. The original captured candidate still fails: three targets exceed the 250mm radius and its necessary lower bound is 12,320ms against the immutable 8,000ms task. No automatic repair or execution authority is granted. Third-round qualification passed all seven gates, 2,400 tests / 61 groups, 13-crate architecture and 43 independent checks; the earlier interrupted round and two original visual failures remain preserved with unconfirmed causes. A new real Pro run made 10 calls / 100k reservations and obtained one accepted candidate, but exhausted the original correction allowance before any trial or motion. Four Context associations passed public replay. This run never triggered the new rejection diagnostics, so real model use of that feedback remains unproven. Full autonomous learning and hardware acceptance remain open. See [the detailed audit](docs/audit-0.9-learning-context-model-projection.md).


A subsequent unchanged-binary Pro task verified actual use of the new rejection feedback: the first complete feedback entered the next accepted response and the subsequent revised-candidate request. The revision removed one segment shortfall but left insufficient time for the final return. Both candidates stayed rejected; no trial or motion occurred. The ninth call reported 8,190 input tokens and was refused at the unchanged 8,000 limit (9 calls / 90k reservation, 8 accepted responses and feedback records). Four Context associations passed public replay. Offline provider-codec re-encoding preserved Named choice; a separate one-call, non-dispatching diagnostic returned the correct function, without explaining the earlier mismatches. These results prove bounded feedback delivery, not reliable planning or learning transfer. See [the follow-up audit](docs/audit-0.9-learning-context-model-projection.md).


### Lossless candidate feedback in learning window v8

New explicit v3 recovery conversations now declare window v8. Rejection timing segments use reversible column tables; identical rule text can reference earlier feedback in the same history. Original results remain recorded. A strict original-text check preserves any feedback whose legacy JSON parsing changes numeric spellings; unknown shapes stay opaque. Legacy v3/v6 and v3/v7 replay unchanged, and plain v2 Context stays v6. The captured failed request shrank from 28,169 to 27,393 normalized bytes (public provider encoding: 28,492 to 27,599), without changing budgets.

Fifth-round qualification passed 2,405 tests / 61 groups, all seven gates, 13-crate architecture and 44 independent checks. Earlier interrupted, numeric-integrity, expiry and capacity failures remain preserved; the unqualified numeric development projection is refused. A real Pro run verified the new feedback table in accepted requests and subsequently accepted a revised candidate. It still failed before trial: the twelfth call reported 8,602 input tokens at the unchanged 8,000 ceiling (12 calls / 120k reservation). Four of five Contexts have later accepted responses, so complete consumption remains refused. No trial, formal execution or motion occurred; reliable learning, transfer and hardware acceptance remain unproven. See [the v8 audit](docs/audit-0.9-learning-context-model-projection.md).


### Bounded decision view and evidence-slice foundation

The model adapter now exposes a distinct pure decision projection and a validated historical evidence-slice formatter. The decision view retains the complete typed packet, source manifest, decision fields and provenance while explicitly omitting document bodies; slices bind the original Context, source digest and byte offset, with at most 4,096 UTF-8 payload bytes per selection. Original scope, time, version and non-authority flags remain unchanged. The existing complete projection stays byte-exact. Qualification passed all seven gates, 2,410 tests / 61 groups, 13-crate architecture and 45 independent checks. An original real-task snapshot shrank from 10,519 to 6,405 bytes; all three documents reassembled exactly. This is an offline foundation: no model dispatch, evidence tool, query charging or current access-revocation service is installed. Default v3/window-v8 still sends complete Context; the previous real task remains failed before trial at input 8,602 > 8,000. See [the foundation audit](docs/audit-0.9-learning-context-model-projection.md).


### Charged Worker evidence reads — full regression pending

The existing local learning protocol adds an explicit version-4 `Evidence` command. A validated Context/source/digest/byte selection consumes the original shared query quota, rechecks the current owner catalog and source files on bounded ordinary IO, and retains original source metadata. Expired reads keep their occupied slot until actual completion; stop acknowledgement does not join IO. Memory source documents remain unavailable through this endpoint until current repository access is verified. The model tool surface and default v3/window-v8 are unchanged.

Seven new behavior tests and an independent actual Worker probe passed (three Context captures, 48 shared queries, no model calls or motion). Full qualification is **not passed**: round one retained a legacy v6 capacity failure; round two had three existing brain-session failures. All five remaining targets passed separately; across the latter full run and those targets, 2,414 tests passed and three failed in 61 groups. Original binaries rechecked successfully without source or deadline changes, but those rechecks do not convert either full run into a pass. See [the evidence and unresolved failures](docs/audit-0.9-learning-context-model-projection.md).


### Goal rejection evidence and explicit producer closure

A settled simulation child is now retained even when the later task-goal check rejects stale feedback. The failure response separates physical child verification from goal verification, preserves original observation/decision times and exact progress JSON, and retains recording failure alongside the original goal error. The original 100ms freshness limit is unchanged. Stop acknowledgement and process exit remain independent of input-producer EOF: an open producer yields explicitly incomplete command history; genuine EOF can prove closure. The foreign-frame recovery replay test now finishes through actual EOF and a separate process test protects nonblocking stop with stdin held open.

Final qualification passed all seven gates, 2,420 tests / 61 groups, zero failures or ignored tests, 13-crate architecture and six independent public probes. Earlier full failures and a newly caught decimal-reparse regression remain preserved. These are simulation/error-recording and compatibility checks; Memory evidence access, a model evidence tool, the default model window and autonomous-task completion are unchanged. See [the detailed scope and evidence](docs/audit-0.9-learning-context-model-projection.md).


2026-10-20 当前 Memory 证据读取已验收：所选旧文档的每一条原命中、当前仓库和来源均须重新核验；删除、过期、版本或来源变化拒绝后续分段读取，原时间和原文不变。原 48 次查询/100ms 期限与权限边界保留。七阶段、2,425 tests/61 groups、13 crate 架构及独立实际 Worker 检查通过。模型按需证据工具及新会话版本尚未接入，默认完整 Context 模型路径不变；完整自主学习仍未完成。详见 [限定验收与证据](docs/audit-0.9-learning-context-model-projection.md)。


2026-10-20 证据读取的类型化参数和实际 Worker 回复校验已验收：来源字节、原元数据、费用、期限和明确拒绝结果关联；七阶段、2,433 tests/61 groups 与独立实际 Worker/公开 SDK 检查通过。旧学习会话继续拒绝新工具，新会话、模型读取调度及送达关联尚未启用，默认完整 Context 路径不变。详见 [限定验收](docs/audit-0.9-learning-context-model-projection.md)。


### Explicit evidence-reading conversations — bounded integration, real-task capacity unresolved

An opt-in v4 learning conversation now dispatches `read_evidence` through the existing charged Worker path and records original replies before feedback. Window v10 uses historical decision views, reversible metadata dictionaries and explicit journal references; legacy sessions retain their original behavior. Public replay checks source association, shared query charges and subsequent accepted normalized model input. All original budgets and safety boundaries remain.

Final qualification passed seven gates, 2,443 tests / 61 groups and the 13-crate architecture check. Independent Worker, Memory withdrawal and public SDK/CLI probes passed. Actual DeepSeek tasks did read source slices, but the next requests exceeded the unchanged 8,000-input ceiling: 8,902 tokens after a Memory slice and 8,545 after a 512-byte Reference slice. Consumption verification correctly refuses both; neither reached a candidate, trial or formal motion. Smaller slices alone have not resolved accumulated context cost. Full autonomous learning, deep reading, transfer and hardware acceptance remain open. The [detailed audit](docs/audit-0.9-learning-context-model-projection.md) also records a temporary validation-runner output collision; original model journals and Worker sources remain intact.


### Evidence window v11 — partial real delivery verified

New explicit v4 sessions now use window v11: consumed evidence pairs become a compact read ledger, duplicate retrieved text links to its exact retained source, and evidence-reading/candidate reflection notes remain available. The latest pending slice stays intact; old v9/v10 histories retain their original replay rules. Final qualification passed all seven gates, 2,446 tests / 61 groups, the 13-crate architecture check and independent public probes.

A real DeepSeek task verified two Memory source slices totaling 1,024 bytes in subsequent accepted normalized inputs. It still failed before any candidate, trial or motion: the response following the first Reference slice reported 8,607 input tokens at the unchanged 8,000 limit (11 calls / 110k reservation). Full consumption verification correctly refuses. The run also exposed confusion between historical Memory health and the absence of a current access lease; clearer status and bounded working notes remain needed. This is partial delivery progress, not completed deep reading or autonomous learning. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v12 — explicit bounded notebook, live tool selection still unresolved

New v4 sessions use window v12. Original Memory query health is now distinct from the absence of a current access lease. An explicit model-authored notebook may replace covered older reading prose only when its exact prior-evidence query boundary and 1,024-byte UTF-8 limit validate; unknown or invalid notes preserve the original text. Original journals, pending evidence and all safety/budget limits remain. Malformed unpaired history tails are preserved, and old v9/v10/v11 replay stays unchanged.

Qualification passed all seven gates, 2,453 tests / 61 groups, the 13-crate architecture check and independent public probes. A new real task still failed before evidence reading: it proposed tools outside the current offer three times and exhausted the unchanged two-correction allowance (8 calls / 80k reservation). Context/Memory delivery verified, but no evidence, valid notebook, candidate, trial or motion occurred. This run does not prove the prior input-capacity problem solved. Current-offer clarity and historical correction scoping are next; full autonomous learning remains open. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v13 — current offers followed in one real run

New v4 sessions append a bounded snapshot of the actual current tools and choice. Old correction schemas remain intact for the immediate correction request, then become explicitly historical journal references. Notebook guidance uses the actual latest evidence query and only currently offered functions. All original budgets, journals and execution boundaries remain; old v9-v12 replay is unchanged.

Seven gates, 2,458 tests / 61 groups, the 13-crate architecture check and independent public probes passed. In one new DeepSeek task, all ten proposals matched their current offers, including Named choices. The task still failed before any candidate or motion: the response following the first 512-byte Reference read reported 8,514 input tokens at the unchanged 8,000 ceiling (10 calls / 100k reservation). No valid notebook or subsequent evidence consumption was verified. Repeated decision/source metadata remains a material input cost; full autonomous learning is still open. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v14 — selected decision state and retained-reference delivery

New explicit v4 sessions use window v14. The model view selects original scope, state, observation time/version/source/validity and usable source references; complete packets and source metadata remain in the journal. Original numeric spelling is preserved. Omitted fields are explicit, unknown formats remain opaque, and old v9–v13 replay and all budgets/permissions remain unchanged. The representative Context shrank from 5,282 to 3,225 UTF-8 bytes.

Seven qualification gates and 2,462 tests / 61 groups passed, with independent Worker, public SDK/CLI and historical replay checks. One new real DeepSeek task delivered all four slices of the complete 1,866-byte retained Reference record into following accepted normalized responses. The external original is still truncated; this is not full external reading or learning evidence. The candidate was rejected because its first `arrive_ms` was 0 (minimum 1), then the caller failed with Capacity after 13 accepted responses / 130k reservation. Candidate quota 1 is not an admitted candidate; trials, motions and task completion remain zero. Full outcome-delivery verification correctly refuses the final Context without a following accepted response. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v15 — historical correction status retained, real task still fails

New explicit v4 sessions use window v15. Completed historical schema corrections may become source-linked references even when their original charged task status is attached; that status, assistant reasoning and arguments remain intact. Immediate corrections and unknown formats remain unchanged. Deterministic projection-proof details are digest-bound and recomputed from original journal messages rather than repeated in every request. Current candidate guidance derives arrival bounds from the actual offered schema. Old v9–v14 replay, source bytes, safety and budgets remain unchanged.

All seven gates, 2,465 tests / 61 groups and nine independent checks passed. The original v14 next-request Capacity refusal reproduced offline (34,408 bytes); v15 reduces it to 30,501 bytes / 7,631 estimated tokens under the original 8,000 limit. This is an offline result. A new real task ended after seven responses / 70k reservation with text containing malformed tool markup, no native tool call and provider finish `stop`; the Supervisor correctly refused to treat text as completion. Three Contexts and one Memory outcome were delivered, but evidence reads, candidates, trials and motions were zero. Real capacity recovery and autonomous completion remain unverified. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v16 — native tool requirement verified, repeated reading exhausts task

New explicit v4 sessions use native Required for multiple offered tools and the exact Named choice for one. Text-only responses are rejected locally without committing messages or tools, while retaining their raw response and original reservation. Cold verification rejects forged text acceptance and Auto downgrades. Old v9–v15 semantics and all source, authority and budget limits remain.

Seven gates, 2,468 tests / 61 groups and ten independent checks passed. One new real task returned exactly one currently offered native tool in all 24 attempts; every Named choice matched. It still failed after 40.9 seconds at the original model-call limit (240k reservation). The same 1,878-byte retained Reference was read in four complete cycles and another prefix; unique retained-byte delivery is verified, but the external source is truncated, no valid notes appeared, and there were no candidates, trials or motions. The final repeated read has no following accepted response, so full outcome-delivery verification correctly refuses. This is one run of native-tool compliance, not general reliability or autonomous completion. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v17 — complete bounded source acquired, task still capacity-limited

Explicit evidence tasks now use complete-document research within the existing 4,096-byte content / 65,536-byte HTTP bounds and two-repository limit; the legacy excerpt API stays unchanged. Window v17 derives exact historical Reference coverage and duplicates from original matching bytes, preserves gaps/refusals, and supplies the exact retained text only after full coverage. It never asserts understanding, current access or authority; unknown outcomes retain opaque original messages. Old v9–v16 requests remain replayable.

Seven gates, 2,478 tests / 61 groups and eleven independent checks passed. One real task acquired an untruncated 3,701-byte README (4,039-byte reference record). The complete source object appeared exactly in request 6 with a following accepted response. Later evidence reads overlapped and repeated: all 4,039 bytes were prepared, but only 3,836 unique bytes had a following accepted response. The next request after the final slice failed local Capacity before publication (23 calls / 230k reservation), so the completed-read text view was never published. No candidate, trial, motion or task completion occurred. Next work must preserve the full source while reducing duplicated read metadata and making the next uncovered offset explicit; budgets remain unchanged. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v18 — sequential reading and raw candidate, provider input still over budget

New evidence sessions keep exact charged Reference slices and their original scope, query times, selection, status and source digests in a compact view; complete originals remain in the journal. Progress exposes the next uncovered byte, and full coverage retains the exact original reference text. Unknown results stay opaque; old v9–v17 replay, original budgets and authority boundaries remain.

Seven gates, 2,483 tests / 61 groups and thirteen independent checks passed. One real DeepSeek task read the untruncated 4,039-byte reference record in eight consecutive slices with zero duplicates and published the complete original text in request 16. The model returned a six-cue candidate tied to the original reference digest, but reported input was 8,532 tokens, above the original 8,000 limit. The response was rejected before candidate admission: 17 attempts / 170k reservation, 16 accepted responses / feedback, zero admitted candidates, trials or motions. Full outcome-delivery verification correctly refuses because the final slice lacks a following accepted response. This improves reading behavior but does not complete autonomous learning; provider capacity still needs work while preserving full evidence and existing limits. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v19 — fewer historical references, capacity and ordinary-goal planning still incomplete

Superseded Context pairs now use a bounded source-linked table; latest Context, full reference text and the current slice stay exact. Application guidance is shorter, while original task/user bytes, safety, budgets and old v9–v18 replay remain. Seven gates, 2,488 tests / 61 groups and fifteen independent checks passed.

A detailed real goal still failed after complete sequential reference reading: provider input fell from 8,532 to 8,007 tokens, above the unchanged 8,000 limit. Its raw seven-cue candidate was rejected before admission (the offered schema also allowed at most six). A separate concise-goal task, using the same qualified code and per-task bounds, exhausted 24 calls reading TaskOrigin/MemoryReply without searching for a public Reference. It did not exercise complete-reference capacity recovery. Neither task admitted a candidate, trial or motion. Remaining work includes provider input headroom and clearer source-kind/task-stage guidance for ordinary goals. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v20 — source-stage facts verified; ordinary-goal planning still fails

Current offers expose the latest recorded Reference presence/indexes and current cue bounds; unknown/newer refused Context stays unknown. Repeated guidance is shorter, while full source text, latest slices, old v9–v19 replay, tools, budgets and authority remain. Seven gates, 2,493 tests / 61 groups and seventeen independent checks passed.

The unchanged concise real goal still exhausted 24 calls: one public search failed with Content, ten TaskOrigin/MemoryReply slices were prepared, and two stale Context requests were refused. No Reference, candidate, trial or motion resulted. The source-stage facts matched all original Contexts, which does not prove successful planning. A separate probe repair correctly handles refusal linkage to the latest prepared Context; original failed logs and production SDK remain unchanged. Complete-reference capacity recovery and autonomous learning remain unverified. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v21 — current tool purposes verified; planning and correction capacity remain incomplete

Current tool descriptions derive from recorded source kinds, Context IDs, coverage and recognized search failures. New roots reject forged descriptions and unknown tool metadata; names, schemas, eligible tools, source text, budgets and authority remain unchanged. Seven gates, 2,499 tests / 61 groups and eighteen independent checks passed.

The unchanged ordinary real goal still failed after eleven responses / 110k reservation: two public searches failed, two partial TaskOrigin slices were delivered, then an undeclared notes argument was rejected. The following request hit local Capacity before publication. Four Contexts, one Memory result and two slices passed scoped SDK/CLI delivery checks, which does not establish full reference reading, candidate admission or task completion. No candidate, trial or motion occurred. Work continues on bounded decision context and explicit notes/argument contracts. See [the audit](docs/audit-0.9-learning-context-model-projection.md).


### Evidence window v22 — bounded decision data verified; reference acquisition still fails

New learning recordings send the original system/task plus one bounded data frame and the current offer. The frame retains the latest named outcomes, latest feedback, exact source-linked coverage, and original normalized Memory result; every original message stays in the journal. Reversible dictionaries are expanded for exact query-delivery checks. Superseded history claims and working-note instructions are absent from the new frame; native parameter schemas, required/named tool choices, provider options, budgets, and device authority are unchanged. Old v9–v21 recordings retain their original replay behavior.

The corrected fixed source in `tmp/learning-evidence-v4-qualification-2026-10-20-r16/` passed seven gates, **2,507 tests / 61 groups**, and nineteen independent checks. The earlier r15 batch remains failed and preserved (2,504 passed / 2 failed). The real v21 rejection is reproducible in the new input at an estimated 6,607 tokens within the unchanged 8,000 limit.

One real DeepSeek task still failed: 11 accepted responses, 10 confirmed feedback records, 110,000 reserved tokens, and Supervisor exit 2 without timeout. Three searches returned Content failures; a fourth accepted search proposal exceeded the original research allowance and has no confirmed feedback. Public SDK/CLI verify delivery of five Context queries and one Memory query; there are no Evidence reads, external Reference, candidates, trials or motions. Maximum reported input was 4,654 tokens. This run did not hit input capacity or demonstrate complete-Reference capacity recovery. Planning, remaining research allowance exposure, safe refusal continuation, learning, transfer and the full vision remain incomplete. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Original research allowance — current offers and explicit refusals verified

The existing Supervisor composition now reopens checked typed Context archives to derive the original remaining research allowance. Exhausted searches are no longer offered; the owner still reserves every actual search independently. Research reservation lines are retained before retrieval, and an explicit owner refusal becomes exact recorded feedback without starting public retrieval. The Evidence guide again separates the user's literal history phrase from short public movement-topic searches. Crates, dependencies, native tool schemas/Required/Named choices, provider options, window-v22 representation, original budgets and actuator authority are unchanged.

The r17 fixed source passed seven gates, **2,511 tests / 61 groups**, and twenty-one independent checks, including immutable replay of the previous v22 pending-search failure. Actual-owner controlled evidence covers usage 0→3, stale-offer refusal, exact bytes/pins and no retrieval. The finite five-stage coordinator completed successfully.

The real task still failed: 11 accepted responses / 11 confirmed feedback / 110,000 tokens reserved, no timeout, Supervisor exit 2. Three movement-topic searches returned Content failures; the next offer contained cancel_task only, and cancellation was recorded. SDK/CLI verify five Context and one Memory query deliveries. There was no fourth search, external Reference, Evidence read, candidate, trial or motion; maximum reported input was 4,732 tokens. Search phrases no longer included the Memory tag, but the history query still included an extra word. Retrieval failure details, successful reference-driven adaptation/feedback/learning and the full vision remain incomplete. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Observed research failures — classified feedback verified; reference acquisition remains incomplete

The additive `ReadOnlyResearch::search_complete_observed` API returns a named `ResearchFailure` with versioned bounded diagnostics. It separates query, repository-page, HTTP/transport/capacity and complete-README retention failures. Missing facts stay unknown; drained byte counts, UTF-8 body digests, reported page counts and at most two rejected README outcomes are retained without remote bodies. These are client observations, not authenticated remote facts. Existing `search`/`search_complete` APIs and `ResearchError` remain unchanged. Evidence composition forwards the observed failure and diagnostics into the existing recorded result; no query rewrite, extra page, truncated-reference fallback, budget increase or device access was added.

The r18 fixed source passed seven gates, **2,519 tests / 61 groups**, and twenty-three independent checks. Six finite coordinator stages completed successfully. Sixteen controlled negative transport cases were separately verified; they are not actual HTTP or model evidence.

The real task still failed: 11 accepted responses / 11 confirmed feedback / 110,000 reserved tokens, no timeout, Supervisor exit 2. The client reported two empty candidate pages, then two eligible candidates whose entire README sizes were 4,787 and 7,151 bytes, both above the original 4,096-byte complete-reference bound. All three diagnostic results entered the next accepted normalized input; a query visibly shortened to two keywords. No complete reference was retained, and there were no Evidence reads, candidates, trials or motions. The final offer was cancel_task only and stop feedback was confirmed. Maximum reported input was 4,863 tokens. Retrieval scope/strategy, reference-driven feedback creation, learning/transfer and the full vision remain incomplete. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Configured research capabilities — real reference acquired; candidate remains rejected

`ReadOnlyResearch::capabilities` now advertises the existing GitHub public repository/README scope, default search fields, `in:readme` qualifier and original bounds as typed, versioned metadata. It performs no lookup or reservation and grants neither connectivity nor execution authority. Evidence instructions record that same contract, preserve original task/user bytes, and distinguish selecting a reference movement idea from adapting it to this body's kinematics. Query/candidate constants are shared with the actual request/parser paths. Tool schemas, required/named choices, provider options, window-v22 algorithm and original task/token/source limits are unchanged.

The r19 fixed source passed seven gates, **2,522 tests / 61 groups**, and twenty-five independent checks; all seven finite coordinator stages passed. Public metadata, controlled guide and all 18 actual inputs match. Source-query semantics were checked against [GitHub's repository-search documentation](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories); configuration is not a live-health claim.

The real model chose `holonomic robot move path in:readme` after two failed searches and retained a complete 3,148-byte README in a 3,467-byte original record. Seven source reads covered the entire record. The next raw response proposed five cues but reported **8,048 input tokens**, exceeding the unchanged 8,000 limit; it was rejected before candidate admission. There were 18 provider responses, 17 accepted decisions/feedback and 180,000 reserved tokens, Supervisor exit 2, no timeout. Only 3,072 bytes have a following accepted normalized response; the last 395-byte slice does not. Public SDK/CLI therefore refuse complete query-delivery verification. No candidate, trial or motion was admitted.

Cold inspection found one complete reference text copy, not duplicate full bodies; successful search content was already a source reference. The last local input estimate was 7,064 for 28,255 normalized bytes, versus 8,048 reported. The next work is reversible compaction of decision packaging and examination of counting margins while preserving complete source/outcome facts and original limits. Learning, transfer and the full vision remain incomplete. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Window v23 — reversible envelope compaction; learning remains unaccepted

New Evidence recordings use window-v23. It reuses v22's exact selected source/outcome data and current offers, but elides a tool-result envelope only when the complete serialized header matches a known shape and its inverse reproduces the complete normalized Message. Role/type, empty metadata and duplicate call/name fields are reconstructed; is_error and result bytes remain explicit. Per-entry digests move to the recorded manifest, outside model message text. Extra metadata or other unknown shapes retain the original opaque v22 envelope. Closed-history verification rederives the entire request and manifest from original messages; data frames grant no access, freshness or execution authority. Old v22 projection/replay behavior remains available.

The r20 fixed source passed all seven gates, **2,526 tests / 61 groups**, and twenty-six independent checks. A captured r19 request replays exactly under v22 and compacts from 23,777 to 22,533 model-message bytes (1,244 bytes, about 5.2%). The local normalized estimate becomes 6,949; this is not a measured new provider token count, and the original 8,048-token rejected candidate remains rejected. Original 8k/2k, 24-call/250k, research, reference and source-read limits are unchanged.

The initial real launch failed in research-client initialization before a Worker/model journal or provider request. Its driver flag actual_provider_attempted is not call evidence; the failed coordinator and logs remain preserved. On 2026-10-28, source hashes and the Worker/Supervisor binaries still matched. Missing example executables were rebuilt separately, preserved, then restored from identical-hash qualified archives. After a successful no-HTTP client preflight, one fresh task used all four original qualified program hashes. Seven recovery/verification stages passed; the original coordinator is still failed, not relabeled green.

That real task failed after 22.121897 seconds: 11 accepted responses, 11 confirmed feedback, 110,000 reserved tokens, Supervisor exit 2 without timeout. Two repository pages had no eligible candidates; the third returned two README documents reported as 32,849 and 5,738 bytes, both over the unchanged 4,096-byte complete-reference bound. All three bounded failure diagnostics reached the next accepted normalized input. SDK/CLI verify five Context reads and one Memory read; there are no Evidence reads, reference, candidates, trials or motions. Maximum reported input was 4,699 tokens. This run does not establish full-reference capacity, learning or task success. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Window v24 — current query contracts and a real historical-memory hit

New Evidence recordings put the configured backend semantics into the actual `search_references` function description: GitHub repository/README scope, default name/description/topics fields, explicit `in:readme`, unchanged query/finite candidate/complete-document bounds, and repository KB versus README bytes. `read_memory` now retains the precise complete-literal-substring and cold-expiry semantics instead of the older ambiguous description. No query is rewritten; names, argument schemas, eligibility, budgets and authority remain unchanged. A new recorded profile rederives descriptions and the current-tool digest; old v23 replay remains available. The initial guide preserves original task/user bytes and distinguishes identifiers from narrative instructions.

The r21 fixed source passed all seven gates, **2,528 tests / 61 groups**, and twenty-eight independent checks. Builds use `tmp/window24-target` with debug information/incremental caches disabled, after a dependency build directory disappeared and disk space became low; old qualified programs and failed development logs remain preserved. This changes build storage, not product resource limits.

One real task used the exact tag `stopped-motion-v1` and retrieved one original failed-motion experience. Its selected Episode digest, principal/robot scope, original task/session, time, conditions and failure remained intact; the full 3,994-byte normalized result reached the next accepted input. This is historical query delivery, not learned skill or current physical truth. All three public queries included `in:readme`. Every returned finite alternative was too large for the unchanged complete-reference or response bounds, so no Reference was retained. The task cancelled after 30.388995 seconds: 11 accepted responses/feedback, 110,000 reserved tokens, Supervisor exit2, no timeout. SDK/CLI verify Context5/Memory1; no Evidence read, candidate, trial or motion occurred. Maximum reported input was6,256 tokens.

The original coordinator remains failed because an auxiliary verifier still asserted the old description wording. Public SDK/CLI had passed; a separate repaired verifier compares exact controlled v24 descriptions, retains all eleven purpose rows, and rechecks the unchanged source. Six further read-only verifiers and an independent positive Memory/source check pass. No extra model task was run to obtain these results. Full-reference capacity, reference-driven adaptation/trial/revision, learning/transfer and the full vision remain unaccepted. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Bounded research recovery advice — actual query adaptation, no retained reference

The additive `ResearchFailure::recovery_guidance()` API returns typed, versioned next-query advice without changing the failure, selecting a query/source, performing a retry or granting budget. `PreferSmallerRepositories` is offered only when a failed README attempt actually reports an oversized alternative. It advertises the optional `size:<N` repository-KB syntax; the model chooses N and this cannot guarantee README size or relevance. Invalid queries, empty candidate pages and other failures receive distinct strategies. Immutable policy enums preserve model query text, require a new model decision and original charged admission, retain the original task budget, and grant no authority. Legacy research APIs, window-v24, tool schemas and all original limits remain unchanged.

R22 passed seven gates, **2,532 tests / 61 groups**, thirty independent checks and all eleven finite coordinator stages. Eighteen scripted failure cases, two controlled recovery outputs and qualifier-preservation/oversize tests were separately checked; they are not actual HTTP or learning evidence.

The one real task delivered all three recovery results to the next accepted input. The model changed its queries to include `size:<200`, then `size:<50`, after observed size rejections. Every finite alternative still exceeded original document/response bounds: no Reference, Evidence read, candidate, trial or motion resulted. It cancelled after 21.704915s, 11 accepted responses/feedback and 110k reservation, Supervisor2, no timeout. Context5/Memory1 delivery passed SDK/CLI, maximum input6,322. Query adaptation is observable; task success, learned skill and complete-reference capacity remain unaccepted. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### Complete-document owner and bounded windows — source QA passed, task integration pending

The separate `ReadOnlyResearch::search_document` API retains a complete UTF-8 document up to the existing 65,536-byte HTTP bound. `ResearchDocument` owns the body outside serializable model/state metadata; it has no Serialize or Clone implementation and redacts the body from Debug. A digest handle binds version, original query, selected fixed-host URL, client retrieval time, byte length and full content digest. `read_slice` checks that handle and UTF-8 offsets, returns at most4,096 bytes and reports explicit EOF. Task binding, query charging and current access remain caller obligations; metadata says CallerMustBind/HistoricalUntrustedText/authority None. This is a separate source API, not promotion into the existing4,096-byte learning Reference. Old tasks, schemas, window-v24, budgets and research methods remain unchanged. New document-fetch failures use version2 diagnostics with the separate complete-document bound; reference diagnostics stay version1.

R23 passed seven gates, **2,541 tests /61 groups**, thirty-two independent checks and all four finite coordinator stages. Nine new behavioral tests cover whole-source bounds, exact UTF-8 reconstruction, mismatched handles/provenance, invalid windows, EOF, finite retrieval alternatives and legacy reference refusal. An external compiler check rejects whole-document Serde snapshots.

One no-credential public source QA (no model or Worker task) fetched16,226 exact bytes and reconstructed them through32 local windows of at most512 bytes. The body digest matches the previously size-rejected response. Its entire README was reviewed: it describes a game mod, with search keywords appearing as class/spell names. It was **not accepted as a physical movement/dance reference**. This proves complete source transport/reading, not relevance, model consumption, task admission, learning or motion. Next work must bind documents to task-owned source access and vet relevance before activating a learning reference. See [the source audit](docs/audit-0.9-learning-context-model-projection.md).


### 2026-10-28: rejected-source preview integration (r25)

Evidence research now preserves complete oversized UTF-8 sources rejected by the original 4,096-byte Reference limit and returns at most512 bytes per original eligible candidate. The same charged one-page/two-candidate search is used; failed, partial or invalid-UTF8 bodies are excluded. Complete bytes stay in the private original-task archive, outside model/state snapshots. Task/session/principal, original reservation/model-call ordinal, candidate ordinal, original query/URL/time and whole-source identity are recorded; exclusive0600 files in0700 directories are cold-checked. Source storage is bounded by original searches times two candidates, with body and provenance files. Filesystem work runs outside the async executor and control process. The original deadline is checked before/after retention.

Previews explicitly remain incomplete historical untrusted text, without producer authentication, Reference activation, extra read permission or execution authority. Inspection may inform the next model-selected query; there is no automatic query rewrite, retry, relevance approval or fixed replacement reference. Public restore_complete checks original complete bytes/metadata/time only; it never refetches, authenticates provenance or renews access. The original4KiB Reference, window24,24calls/250k reservation,8k/2k model bounds,3 searches/48 queries, tool schemas and control/safety path remain unchanged. No new crate, dependency or architectural edge was introduced.

All seven gates passed: **2,549 tests /61 groups**,35 independent checks,11 repaired/resumed coordinator stages (the original coordinator stopped at an erroneous external JSON-order assertion and its failure is preserved). Controlled tests cover exact source/preview identity, original candidate order, no additional requests, unchanged small-reference success, invalid-order/deadline rejection, original storage capacity, no overwrite, symlink-directory refusal and archive tamper rejection. Previous source/failure records remain preserved.

The preceding r24 full run remains failed (2,548 passed/1 failed): the original command archive and physical causal replay show a completed child but304,978,542ns-old feedback rejected against the unchanged100,000,000ns goal limit. The named case then passed a single fresh reproduction; this r25 run is a separate complete qualification with unchanged source and limits, not relabelling r24. The wall-scheduling delay cause was not established.

Actual-run boundary: both README candidates declared238,045/443,825 bytes, beyond the unchanged65,536 response ceiling, so neither body was downloaded completely and no preview was produced. The sixth accepted model call requested Context; its Worker query was Prepared within the original100ms, but the Supervisor roundtrip expired before feedback delivery. The caller closed with pending feedback; whole normalized delivery is Binding/false and the readonly CLI exits2. One stopped-motion Memory record was exact in an earlier accepted input. The real preview path was therefore NOT exercised and no preview-delivery or learning success is claimed. Controlled archive/preview checks and the product-code qualification remain distinct. The external verifier repair compares complete JSON values without discarding fields; it changes no product source or policy.

One unchanged-goal real task ran for11.704735s: Supervisor exit2, attempts/accepted/feedback=6/6/5, reservation=60000, highest reported input=5757. Complete rejected sources archived=0; previews in following accepted normalized inputs=0. Reported candidates/trials/motions={'candidates': 0, 'trials': 0, 'motions': 0}; reported task completion=False. These are distinct from general relevance, model understanding, successful learning and full-vision acceptance. Full-document task read/activation, reference-driven candidate/trial/feedback revision/formal success, experience reuse/transfer, video/training/other bodies/hardware remain open. Evidence: tmp/learning-evidence-v4-qualification-2026-10-28-r25/rejected-source-preview-acceptance.json and actual-preview-verification.json.


### 2026-10-28: bounded original Context caller-expiry recovery (r27)

The explicit Evidence mode now records a version1 caller-delivery refusal when a valid Worker Prepared Context arrives outside the original100ms Supervisor roundtrip. Worker health remains Prepared; the exact original wire is retained. The model receives unavailable historical metadata with original scope/hash/charges and caller-observed elapsed time, without packet/source bodies or usable source handles. No independent clock/producer authentication, fresh observation, prepared delivery or execution authority is asserted. The old Context is cleared, one new separately charged Context read may be offered, and a second refusal forces cancellation. No automatic retry, refund, source-time renewal or session extension is added. Legacy modes keep their prior expiry behavior.

Public pure formatting and closed-history verification distinguish delivered refusal metadata from delivered prepared data. Elapsed time is bounded by original task duration and original Decision-to-ToolResult journal time; exact projection/source/charges and next accepted input remain required. A refused Context cannot serve as evidence-read basis; a new paid successful Context can. Original window24/tools,24calls/250k,8k/2k,3 searches/48 queries,4KiB Reference,64KiB separate source,512 preview and all control/safety paths remain unchanged. No new dependency/crate/architecture edge.

Seven gates passed: **2,556 tests /61 groups**,39 independent checks and13 finite coordinator stages. Seven new tests include actual Worker queries with controlled caller clocks, exact next-input/replay, legacy/session preservation, one-retry capacity, and negative rejected-source reads. External public SDK and readonly CLI accept recovery and reject the invalid read. The preceding six-call/five-feedback live task remains Binding/false; its original Prepared wire/bootstrap are exact regression fixtures, not repaired old history.

One unchanged-goal real model experiment included at most one deliberate150ms pause of the selected non-actuator Supervisor during first Context persistence. No Worker was signalled; original budgets, times and deadline stayed fixed. Actual result (separate from qualification): {"accepted": 14, "caller_refusals": [{"execution_authority": false, "following_accepted_input": true, "new_charged_context_query": 2, "next_tool": "read_context", "observed_roundtrip_nanos": 178042792, "original_model_turn": 0, "prepared_context_delivered": false, "query_ordinal": 1, "source_time_refreshed": false}], "candidate_admitted": false, "controlled_fault_injections": 1, "fault_exercised_caller_expiry": true, "feedback": 14, "final_capacity_refused": true, "final_local_input_estimate": 7315, "final_provider_input_reported": 8215, "highest_reported_input_tokens": 8215, "model_attempts": 15, "previews_with_next_accepted_input": 1, "raw_candidate_cues": 3, "real_model_received_refusal_and_queried_again": true, "reference_read_bytes_with_next_accepted_response": 2048, "reference_record_read_bytes": 2241, "reference_retained": true, "rejected_source_archives": 1, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "reservation": 150000, "retained_small_reference_semantically_accepted": false, "seconds": 36.228768, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"error": "Binding", "verified": false}}. A recorded refusal/new query proves that limited recovery behavior only, not unconstrained model understanding, reference relevance, a learned skill, physical success or the full vision.

Remaining work includes real reference-source relevance/admission, bounded large-document task reading, reference-driven candidate/trial/feedback revision/formal acceptance, experience reuse/transfer, video/training/other bodies and hardware. Evidence: tmp/learning-evidence-v4-qualification-2026-10-28-r27/context-delivery-acceptance.json, context-delivery-verification.json, actual-context-delivery-verification.json and final-source-verification.json.

The preceding r26 full run remains failed (2,555 passed/one failed): a cold Memory cancellation test failed before its target query, while creating an unrelated moving seed whose161,492,708ns-old feedback was correctly rejected by the original100,000,000ns goal limit. Only that cancellation test now seeds a real registered Task declaration Memory without motion and queries its literal tag; real Worker/cold source read/query charging/stop/zero-motion/unchanged-store assertions remain. World/movement/goal acceptance code and their tests are unchanged. The original failed source, cold replay, saved programs and logs remain pinned; the new seed has an independent public archive check.

Actual task limitation: the last native response proposed three cues but reported8,215 input tokens against the unchanged8,000 limit; local estimate was7,315 for29,257 normalized bytes. The response was rejected before candidate admission (no feedback for that turn), leaving15 attempts/14 accepted/14 feedback and150k reservation. The1,976-byte retained README (2,241-byte Reference record) describes a children art game and mentions art forms; complete manual text review did not accept it as movement instruction. This is a manual review, not a completed semantic gate; the Worker had retained it by byte/provenance rules. All2,241 record bytes were read via evidence slices, but only2,048 had a following accepted response; the last193-byte slice therefore lacks confirmed subsequent normalized consumption and whole normalized delivery stays Binding/false. The specific Context recovery and512-byte rejected-source preview were confirmed in earlier accepted inputs. No candidate, trial, motion, formal execution or learning success is claimed. Next work must reduce exact input overhead/improve estimation without raising limits and establish suitable source relevance before candidate creation.


### 2026-10-28: Exact shared metadata in bounded Evidence input (window25, r28)

Window25 adds reversible per-request hex-octet, literal metadata-string and Task identity tables over the unchanged window24 decision frame. It preserves exact original text, query spelling, Memory, arguments, source time, current offer, schemas and options. Unknown/reserved shapes or no net byte saving fall back to the old opaque frame. The decoder bounds tables (512 atoms/32 tasks), nesting and reconstructed size; invalid indexes, cycles, duplicate entries, altered policy/hash and noncanonical encodings are rejected. The original complete journal remains authoritative, and closed replay independently rederives the complete request. Old versions1–24 stay unchanged. No crate/dependency edge or domain/control/device implementation changed. Original8k/2k,24calls/250k,3search/48query,4KiB Reference,64KiB separate source and512-byte preview limits and token estimator remain unchanged.

All seven engineering gates passed:2,560 tests/61groups, zero failed/ignored;41 independent checks passed, including public SDK/CLI delivery and the exact original r27 refused request. That controlled original request decreases from29,257 to28,227 bytes with an exact inverse; this is not paired provider-token measurement. Compiled inputs:934; whole inputs:1377. The old8,215-token rejection, missing feedback, source and immutable snapshot remain failed/unchanged.

One real DeepSeek original-goal task only: {"accepted": 12, "caller_expiry_and_new_paid_query_verified": true, "cancelled_without_completion": true, "feedback": 12, "highest_reported_input_tokens": 6381, "model_attempts": 12, "near_8000_capacity_resolution_proved": false, "paired_provider_token_savings_measured": false, "previews_with_next_accepted_input": 3, "rejected_source_archives": 3, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "requests_with_shared_metadata": 9, "reservation": 120000, "retained_reference": false, "seconds": 26.299823, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"available_slices": 0, "contexts": 6, "memory_reads": 1, "reads": 0, "verified": true}}. The same single controlled Supervisor pause exercised caller expiry followed by a new paid Context; Worker was not signalled. All12 native responses were accepted and full normalized delivery cold-verified; three oversized source previews were confirmed in following accepted input. No within-limit complete Reference was obtained; after the original three searches the model cancelled. There is no admitted candidate, trial, movement, formal execution or learning-success evidence, and the shorter path does not prove the old near8k capacity problem solved.

The original post-run diagnostics checker failed because it compared dictionary references directly to decoded data. Its pinned source, failed coordinator and logs are preserved. Four separately named restored-frame checkers use the independently checked inverse; the remaining eight read-only stages passed without product changes or another provider task. This is recovered verification, not an originally all-green coordinator.

Reference relevance/activation, bounded large-document task reading, reference-derived creation/trial/feedback revision/formal success, experience reuse/transfer, video/training/other bodies and real hardware remain open. Evidence:tmp/learning-evidence-v4-qualification-2026-10-28-r28/shared-metadata-acceptance.json, shared-metadata-verification.json, prior-v24-verification.json, actual-v22-verification.json, recovered-verification.json and final-source-verification.json.


### 2026-10-29 verification checkpoint (r33)

New simulation tasks declare independent post-settlement owner goal observations, preserving original motion receipts, the100ms goal bound and50ms snapshot validity. Legacy roots remain on their original rule; standalone observation sources are required for replay and portable task Memory. Idle session notifications remove an avoidable polling wait without changing control ticks, query deadlines or credits. All7 engineering gates, architecture/schema checks,2,582 tests in61 groups and50 independent cold checks passed. Original failed runs and their exact source/program artifacts remain preserved.

The single real v5 DeepSeek task made8 accepted calls (80k reserved). It requested512 document bytes, which were read and recorded, but the next input failed local Capacity before another request; those bytes are not proven delivered to the model. No candidate, trial, motion, formal execution or learning success is claimed. The original read-only checker failure is retained; separate bounded recovery completed10 remaining checks without another provider task. Full vision remains open; next work is exact reconstruction of that capacity failure under the original limits, followed by source relevance/activation and actual reference-linked learning. See[the acceptance record](tmp/learning-evidence-v4-qualification-2026-10-29-r33/acceptance.json) and[the detailed audit](docs/audit-0.9-learning-context-model-projection.md).


### 2026-10-29：资料阅读窗口 v26 实施，整体验收未通过（r34）

从 r33 原始8轮规范化请求/响应/工具回执精确重建未准入的下一轮输入：32,662 bytes / 8,166 estimated tokens，超过原8,000限制；这不是原任务第9次调用，也未新增预约。v26仅供明确声明的 v5 资料读取任务使用，旧1–25视图与v4根记录保持原算法。原预约以可逆字段及完整digest保留；已先送达的搜索诊断在随后付费原文读取后，可改为保留原journal digest、完整source metadata及attempt/candidate/pin的历史目录。当前原文字节保持，新增读取范围明确不表示理解、Reference激活或权限。未增加依赖、crate或控制路径；本轮仅11份模型适配层文件变更。

5项针对检查与实际Worker/受控模型回调检查通过。旧历史的受控v26下一输入为28,412 bytes / 7,103 estimated tokens；另13个受控窗口覆盖原25,005 bytes，最高7,606 estimated tokens，仍在原调用/预约/查询限额内。这些是未准入的离线表示检查，不是实际模型全文送达或学习证据；原r33仍为8次调用、未送达完整资料。

冻结950编译输入/1393全输入；构建、examples、schema生成、fmt、check、严格clippy及架构检查通过。完整61组测试为2,586通过、1失败、0忽略，故整体验收失败，未启动后续独立验收批次或真实API任务。失败为旧视觉流程 native_visual_live_ingress_controls_stop_owner_and_replay_original_history 的 WorldCandidate(Deadline)。9份原现场文件、完整失败日志、固定源码和四份精确入口程序保留；公开VisualAttemptArchive冷读确认原Rejected(Deadline)、原输出digest和无local-execution。原请求26,907,375ns、截止2,026,907,375ns、capture36,006,833ns、native completion78,455,542ns；capture至completion的42,448,709ns含其他工作，不能当作纯推理耗时。配置20ms native latency，但内部各阶段时间未记录，具体失败阶段与原因尚未证明，不扩大限制、不通过重试改写失败。下一步补齐原始阶段诊断并修复后重新冻结验证。完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r34/failed-checkpoint.json、qualification.json、original-failed-native-verification.json、original-failed-native-visual-sha256.json及final-source-verification.json。


### 2026-10-29：v26 阅读视图与视觉超时阶段通过工程核验，真实任务仍未完成（r35）

保留 r34 的原失败现场、固定源码、四份精确程序及全部3,469份原文件；公开协议冷读仍为原Rejected(Deadline)，不补写其内部时间或推断旧根因。现有Worker模型线程以私有类型记录Admission、AfterRetention、ManagedCompletion、NativeLatency、AfterDecode及原检查/调用区间，写入现有512-byte不可信诊断字段；不新增协议、依赖、crate、权限或控制等待。原20ms native latency与原请求期限保持。实际ONNX配受控读取延迟验证：模型调用外层原区间39,893,958ns超过20ms时保留16,384-byte完整输出与digest、拒绝World发布；独立冷读核对原区间/配置/期限/全部概率字节。该区间含模型管理和受控读取，不等于纯ONNX算子耗时；不证明旧随机延迟消除或普通宿主机具有硬实时保证。

七工程gate、架构与schema检查通过；2,588 tests/61 groups，0失败/0忽略；53独立冷检查通过。950编译输入/1393全输入冻结。v26明确仅用于v5任务；原r33全部3,903份文件保持。独立逆变换确认r33未准入输入8,166 estimated tokens，新受控视图7,103，原限额8,000；受控13窗口覆盖25,005 bytes，最高7,606。原r33仍只有8次调用、全文未送达，未续跑或新增原预约；受控表示检查不是模型理解或学习。

仅一次真实DeepSeek任务：26.41484s，14 requests/responses/accepted/feedback、140k预约、最高实际input7,235，无超时，Supervisor exit2/Capacity；没有attempt-14-request，确切未准入下一输入尚待重建。单次非执行器Supervisor停顿沿用原过期拒绝/新增付费Context恢复，Worker未被暂停。三次模型自主搜索后保留一份2,727-byte原文（3,029-byte Reference记录，无截断）；资料语义适用性与理解仍未证明。两次ReadEvidence使用错误32-byte来源摘要，原收费查询均SourceUnavailable；两份拒绝进入随后准入输入。第三次提案提供33个字节而被schema拒绝，没有对应evidence-14来源文件。独立核对当前原输入包含正确hex摘要，但current offer没有其完整原生数组；核验器不修正模型参数、不重查、不替换摘要。有效Reference读取片段0、候选/试演/动作/正式执行/学习成功0；没有read_research_document实际调用，此路径的空delivery成功不能当作全文送达。下一步从原记录重建此次Capacity并提供确切可复制的原生读取参数，再验证资料消费、适用性及参考驱动创作/修订/正式执行。

原只读协调器的query-contract检查仍断言窗口25而失败；第一次只读恢复的inspection同样断言25而失败。原脚本/pin/协调器/进度/失败日志均保留；另名v26检查器完成剩余8项只读核验，无产品改动或第二次模型任务。新增参数取证脚本最初错误期待不存在的worker_command_sent字段，原脚本及KeyError日志保留；另名v2依实际proposal_rejected、executed及独立来源文件核对通过，不编造该字段。完整愿景、真实资料学习、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r35/acceptance.json、native-deadline-stage-verification.json、research-window-v26-verification.json、original-r33-sdk-verification.json、actual-v22-verification.json、actual-native-selector-verification.json、recovered-verification-v35.json及final-source-verification.json。


### 2026-10-29：原生参考读取参数 v27，完整搜索文本与付费读取回执分别取证（r36）

从原 r35 14轮请求逐字重建未准入的下一输入：43,310 bytes / 10,829 estimated tokens，原限额8,000，未续跑任务或新增预约。主要增量是schema拒绝后历史Context恢复为包含源文档的完整包。v27仅用于新v5任务，沿用现有严格formatter把历史Context保留为原时间/版本/来源/有效期的元数据，原完整包留journal，并重建所选Message及完整来源digest；不把旧观察刷新或给予权限。当前offer提供原生read_evidence参数：原Context ID、index、确切32个整数摘要、经既有范围证明得到的下一未覆盖字节及512-byte上限。模型仍须自主提案；错误摘要/数组/窗口照旧拒绝，未自动修正或调用。最新Context拒绝或格式损坏时不退回旧prepared Context，未提供该工具时不提供读取参数。重新封装的摘要/Context/offset/上限替换仍被原journal重建拒绝。旧窗口1–26与v4保持原算法；不新增crate、依赖或控制路径。

旧r35历史的新受控表示30,489 bytes / 7,623 estimated tokens，原拒绝反馈保持，仍未预约/调用。实际Worker配受控source/model callback完成5个原收费窗口，完整2,142-byte测试Reference记录进入随后准入输入；公开SDK独立冷读及缺失/更改来源拒绝通过，这不是HTTP/真实模型理解或学习。七工程gate、架构与schema检查通过；2,593 tests/61 groups，0失败/0忽略；56独立冷核验通过。原r35全部4,085份文件及旧r33/r34记录、源码和精确程序不变。

仅一次真实DeepSeek任务：15.533248s，10 requests/responses/accepted/feedback、100k预约，最高实际input7,420；无超时，Supervisor exit2/Capacity。保留2,040-byte完整ChoreoMaster README（2,330-byte Reference记录，无截断）。独立对比原Worker文件、原search回执、字典逆变换后的frame及accepted响应，确认完整参考正文已随search进入原第8、9轮归一化模型输入；这不证明原始provider HTTP字节已另行记录、模型理解、资料语义适用性或学习。search成功包还包含rejected_source_inspection第五字段，未匹配旧四字段参考去重形状；下一输入重复数据需从原件继续重建，尚不将此推断为唯一Capacity原因。

第10次模型响应原样复制了当前offer的完整原生参数，Worker原查询Prepared并返回确切原文记录[0,512)，未改摘要、期限、预算或源文件，反馈已记录并准入。随后没有attempt-10-request；确切失败输入字节/token仍待重建。此最后付费读取片段无随后准入模型输入，公开整批付费读取delivery仍为Binding/false；不能因搜索正文已经送达而改写该拒绝，也不能把最后片段回执未送达说成模型完全没收到参考。取证字段original_roundtrip_ns为Worker completed-requested间隔，非Supervisor往返耗时。候选/试演/运动/正式执行/学习成功均0，没有read_research_document实际调用。完整愿景及视频/训练/更多身体/实机仍未完成。

15项顺序后续阶段全部结束，无新检查器失败或恢复重试，无第二次模型任务。下一步保持本次原任务及失败，重建首个有效读取后的Capacity，审查完整search/Context/reading-progress重复表示，并在后续任务中准确区分参考正文送达与特定读取通道的回执送达，再推进参考驱动候选、隔离试演、反馈修订、正式验收与经验效果。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r36/acceptance.json、native-selections-v27-verification.json、native-selector-model-verification.json、original-r35-sdk-verification.json、actual-native-selections-v27-verification.json、actual-first-literal-read-verification.json、actual-reference-text-delivery-verification.json及final-source-verification.json。


### 2026-10-29：v28 已送达替代来源目录与完整正文单份保留（r37）

原r36十轮请求逐一重建一致；首个有效付费读取后的未准入输入为33,091 bytes / 8,285 estimated tokens，原限额8,000，未续跑或新增预约。新v28仅用于新v5任务；不改变v4及旧窗口1–27算法、输入/输出/调用/查询/搜索额度、4KiB完整Reference或64KiB独立文档上限、原100ms期限及执行权限。首次搜索后的模型输入保留完整原search/preview数据；有随后完成的准入响应且后续原Context关联相同Reference和任务后，才把旧替代预览变为历史来源目录，保留原inspection digest、handle、attempt/candidate/pin、来源URL/原获取时间/长度及未激活/无权限声明。未知字段、外来任务或错误元数据身份不精简。全部原件留journal及原pin文件，目录不认证生产者、不自动读取或激活Reference。

部分读取期间完整主参考正文不变；只有既有严格阅读范围证明覆盖完整记录、且完整正文/URL/截断状态/Reference ID逐项一致，才把search中的第二份正文改为指向当前reading_progress完整正文的显式位置，保留一份全文与原元数据。所选Message、entry完整性、共享字典及封闭重放均从原件重建。原r36历史的新受控下一输入31,465 bytes / 7,867 estimated tokens；原首512 bytes后其余4个受控窗口覆盖2,330-byte同源记录，最高7,892估算，无新预约/API。此为未准入表示检查，不是旧任务模型消费或学习。

实际Worker配受控source/model callback同时验证首次search原文/inspection完整送达，以及5次原收费读取后在当前输入保留一份完整2,142-byte参考文本，8轮封闭记录和公开SDK冷读证明来源及随后准入输入；缺失/改变来源仍拒绝。新版本没有增加crate、依赖或控制路径。七工程gate、架构、schema检查通过；2,598 tests/61 groups，0失败/0忽略；59独立冷核验、16顺序后续阶段全部通过，无新验收检查器失败。原r36全部4,153份文件及旧r33/r34/r35记录、源码、精确程序保持。针对测试早期把完整read回执误当所选read-view作精确比较而失败，已按既有接口同时保留完整journal并比较经审查所选视图；另一受控fixture最初缺少由Supervisor补入的完整reference对象，原失败记录保留，修正为读取实际Worker保存的原Reference文件，不伪造来源或放宽产品验证。

仅一次真实DeepSeek任务：19.974975s，12 requests/responses/accepted/feedback、120k预约，最高实际input7,335；无超时，Supervisor exit2且明确取消而非完成。原三搜索结果为NoRetainableReadme、NoRetainableReadme、NoEligibleRepository；有界拒绝文档/预览仍为未激活来源，没有界内完整主Reference。模型未调用read_evidence或read_research_document，最后cancel_task明确task_completed=false；候选/试演/动作/正式执行/学习成功均0。Context/Memory等原结果的整批normalized delivery通过，空research-read delivery不表示文档全文消费。没有新Capacity错误，但本次没有实际走成功Reference目录/全文复用路径，不能据此声称真实近8k问题已完全解决。没有第二次模型任务或直到成功的重试。

下一步继续已批准的学习闭环：审查已完整保留文档的任务作用域阅读/适用性审查与Reference接入，以及真正参考驱动候选、隔离试演、反馈修订、正式验收与经验效果；不能把取消、已保存来源、候选编译或工程全绿当作学习完成。视频/训练/更多身体/实机及完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r37/acceptance.json、retained-reference-v28-verification.json、retained-reference-model-verification.json、original-r36-sdk-verification.json、actual-retained-reference-v28-verification.json、actual-v22-verification.json及final-source-verification.json。

### 2026-10-29 r38：显式原文片段选择契约

非控制资料适配器新增 ResearchDocument::select_reference_excerpt 与 restore_reference_selection：最多4096字节的精确UTF-8片段带完整原文元数据、原始字节范围及选择身份；独立重开必须重新核对完整原文。它不是已激活Reference，也不证明模型理解或任务作用域授权。2,602项测试及两份历史实际大文档的公开SDK冷核验通过；模型工具到候选接入仍未完成。详见 docs/audit-0.9-learning-context-model-projection.md 的r38记录。

### 2026-10-29 r41：显式参考选择接入；真实任务尚未通过

新增显式v6参考选择模式（--learning-reference-selection，需既有document/evidence/context/recovery及record配置）。完整原文与任务pin经检查，选择消耗原模型/查询预算，owner核对原预约后允许参考关联候选。2,611项测试及六份受控试演/正式执行Episode的独立重开通过。一次真实DeepSeek任务用尽24次调用，完整读到了版权智能合约简介，随后重复错误读取，候选/试演/正式动作均0；未调用新选择工具。资料字节完整不代表适合动作学习，完整愿景仍未完成。见模型投影审计r41及tmp/learning-evidence-v4-qualification-2026-10-29-r41/acceptance.json。


### 2026-10-29 r42：参考适用性审查与取消生命周期

新增明确v7审查模式：完整取回的资料保持未激活，模型可读原文、重选、搜索或取消；只有显式review_research_reference提交原选择、原文字面引文、动作想法和身体适配说明，独立核对完整来源/pin及原收费查询后才可保留Reference。字面引文校验不认证语义适用性或理解。旧v6选择/旧模式、原8k输入及其他预算、期限和安全链保持，无新crate或依赖边。

七工程检查、架构/schema及2,623项测试通过；受控模型配真实Worker的审查拒绝/再次收费审查/候选/隔离试演/正式执行和六份Episode冷核验通过。一次真实DeepSeek任务成功读取1,024字节原文后遇到下一输入Capacity，7次调用、70k记录预约，未提交审查、候选或动作。最后读取回执无随后准入模型输入，公开SDK及只读CLI严格拒绝整批研究读取delivery（Binding）。真实学习及完整愿景仍未完成。详见模型投影审计r42和tmp/learning-evidence-v4-qualification-2026-10-29-r42/acceptance.json。


### 2026-10-29 r43：已付费读取关联的来源目录 v29

从原r42七轮逐字重建失败输入：35,654 bytes / 8,914 estimated tokens，超过原8,000限额。新v29仅用于新v7审查任务；完整搜索已送达、后续原任务的实际付费读取匹配同源metadata/handle/attempt/candidate/pin后，才将历史预览和诊断转为带原摘要的未激活来源目录。完整原件保留，当前读取正文不变；旧窗口1–28保持原算法，原来源时间、预算、工具schema和安全链不变。该旧输入的新离线视图为31,612 bytes / 7,903 estimated tokens，不是恢复原失败任务或理解证明。

全部七工程检查、架构/schema及2,628项测试通过。一次真实DeepSeek任务61.331236s、24次调用/240k记录预约、最大输入估算7,746；没有Capacity或超时，但反复读取后耗尽原调用次数，审查/候选/试演/动作均0。15次有效读取中14份回执逐字进入随后准入模型输入，其中2,826-byte来源已覆盖全文；最后读取没有后续接收，整批delivery仍严格Binding。真实学习和完整愿景仍未完成。下一步完善有界文档阅读进度及适用性决策，保留失败，不扩大预算或追加调用覆盖结果。见模型投影审计r43和tmp/learning-evidence-v4-qualification-2026-10-29-r43/acceptance.json。


### 2026-10-29 r44：有界原文阅读进度 v30

新v7任务使用窗口30，合并来源字节范围，区分当前可用文字和此前已接纳响应所对应的送达范围，保留最近检查文档最多4096字节的确切UTF-8连续片段。完整覆盖需核对整份内容摘要，覆盖不表示理解或激活Reference。当前读取可从同一文字与来源目录无损恢复；原窗口1–29不变。旧r43的24份输入逐字重建，25份受控视图最高7,749估算tokens，保持原8,000上限；未恢复原任务。

七工程检查、架构/schema及2,635项测试通过；公开SDK独立核对实际Worker三份收费查询及其随后接纳输入，受控试演/正式执行六Episode继续冷核验通过。一次真实DeepSeek任务返回审查提案，但其报告输入8,287超过原8,000上限，响应拒绝；引文也不在提案所选窗口中。没有参考激活、候选或动作。下一步处理用量余量和精确审查选择参数，保留失败与原约束；真实学习及完整愿景仍未完成。见模型投影审计r44及tmp/learning-evidence-v4-qualification-2026-10-29-r44/acceptance.json。


### 2026-10-29 r45：精确保留片段审查参数 v31 与简明指导

新v7根使用window31。仅在当前提供review_research_reference、且原任务/来源/收费读取与保留文字有效时，在当前offer给出可复制到selection的完整retained_reference_selection；它覆盖确切保留片段，不代表调用、认证、适用性或权限。旧1–30窗口保持。原任务与用户文字不变，重复指导上下文从4,932缩至3,166 bytes；原r44失败的纯新表示为30,183 bytes/7,547估算tokens，原8k估算/报告上限保持，原8,287报告仍拒绝。

七工程检查、架构/schema及2,639项测试通过。一次真实任务24.479241s、12次接纳/120k记录预约，三次搜索未保留资料，随后取消；一次Context caller超时被拒绝并以新收费Context恢复。未读取资料、未提供新选择模板、无审查/候选/舞蹈执行。本次不证明近8k报告余量或真实模板路径已通过。下一步改进资料搜索决策并验证审查/创作闭环；完整愿景仍未完成。见模型投影审计r45及tmp/learning-evidence-v4-qualification-2026-10-29-r45/acceptance.json。


### 2026-10-29 r46：原始观察驱动的搜索决策 v32

新v7根使用window32，旧1–31窗口保持。仅当前提供search_references时，给出原Memory请求、原公共查询、精确子串关系及有限页面/候选结果的可重建决策数据；这些是提示，不自动改写、重试、挑选仓库或增加权限。未知/畸形最新结果不回退到更早失败，未知声明字节保持未知；已有候选资料时提示检查、阅读和审查，不把旧4KiB失败当成没有资料。原8k输入、搜索/调用/期限及控制安全路径不变，无新crate或依赖。旧r45十二轮逐字重建，受控新视图最高5,680估算tokens，未恢复原任务。

七工程检查、架构/schema及2,643项测试通过；公开SDK核对三次受控收费读取、受控审查及六Episode冷重开通过。一次真实DeepSeek任务17.962518s、11次接纳/110k记录预约、最高估算5,550/报告5,397；三次搜索均零条，随后取消，无资料/审查/候选/试演/动作。虽已送达新提示，查询仍混入缩短的历史词和身体约束，不能宣称搜索策略改善、真实模板路径、近8k报告余量或学习成功。下一步处理搜索词与实际检索字段选择，再验真参考驱动创作/试演/修订/正式执行及跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r46及tmp/learning-evidence-v4-qualification-2026-10-29-r46/acceptance.json。


### 2026-10-29 r47：原查询字段与关键词交集 v33

新v7根使用window33，旧1–32窗口保持原算法。仅当前提供search_references、最新诊断可识别且没有待检查候选资料时，给出最多三次原搜索的字段和简单关键词交集关系。仅识别ASCII字母数字及明确in:readme/in:name,description选择；引号、连字符、布尔操作、其他限定符和非ASCII文本保持opaque，既不拒绝也不改写原查询。只有原报告total_count=0、incomplete_results=false且HTTP200完整取回的页面支持零结果比较；字段相同并增加正向词的严格扩展标出原尝试号，不据此断言当前网络或全球无资料。无自动重试、新工具、预算、权限、crate或依赖边。

七工程检查、架构/schema及2,648项测试/61组通过。旧r46十一轮逐字重建，受控新视图最高5,801估算tokens。独立SDK核对受控收费读取/审查和六份试演/正式Episode冷重开通过。一次真实DeepSeek任务28.207959s，12请求/响应、11接纳决策/回执、120k记录预约。第三次查询dance choreography in:readme取回两份完整候选README（7,266与5,835 bytes），首份读取4,096 bytes；下一请求估算7,725但供应商报告8,166，超过原8,000，响应拒绝，所提第二次读取未执行。该原文进入下一请求但无随后接纳响应，整批delivery仍严格Binding；无审查、候选或动作。资料取回不证明适用性、理解或学习。下一步解决原文阅读后的报告输入余量，再验证精确审查、创作/试演/修订/正式执行与跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r47及tmp/learning-evidence-v4-qualification-2026-10-29-r47/acceptance.json。


### 2026-10-29 r48：完整原文独立消息 v34

新v7根使用window34，旧1–33窗口保持原算法。实际收费资料读取形成有效阅读进度后，把保留片段的全部确切UTF-8字节放入独立的有界User资料消息（最多4,096 bytes）；frame以明确索引指向它，仍标记历史/不可信/无执行权限。重复document handle复用原有十六进制字典，slot用原turn定位同一原call_id；恢复后必须通过旧frame摘要及规范重编码逐值核对。原文、记忆、身体能力、时间、来源和原工具schema均保留。消费核验先恢复并移除该资料消息，再执行原核验，避免把资料内的JSON当作另一份上下文。无新工具、权限、crate或依赖，原8k输入及其它限额不变。

七工程检查、架构/schema及2,651项测试/61组通过，受控SDK三次收费读取与六Episode冷重开继续通过。旧r47十二份输入逐字重建，原失败输入的新表示为30,731 bytes/7,683估算tokens（旧30,898/7,725）；8,166报告与原拒绝保持，离线变化不证明真实报告余量。一次真实DeepSeek任务29.236008s、12请求/响应、11接纳决策/回执、120k记录预约，取回四份完整候选；实际读取vision-demos的4,096 bytes进入独立消息。下一响应报告8,139>8,000，读取提案拒绝、无第二次读取执行；SDK/只读CLI整批delivery仍Binding。无审查/候选/试演/动作，资料适用性与学习未证实。下一步联动有界读取窗口、源文字保留和实际输入余量，保持每次当前读取完整送达及旧拒绝，不抬限或追加调用覆盖失败。创作/修订/正式执行、跨任务效果、视频、训练、多身体与实机仍在完整愿景内；目标未完成。见模型投影审计r48及tmp/learning-evidence-v4-qualification-2026-10-29-r48/acceptance.json。


### 2026-10-29 r49：当前读取与保留窗口联动 v35

新v7根使用window35，旧1–34窗口保持原算法。当前研究读取schema/实际接纳/闭合历史校验统一限制每次1,024 bytes；全局协议和旧任务仍可读4,096 bytes。新任务保留最多2,048 bytes连续原文，并要求当前完整读取全部包含在内，不能为省空间截断当前回执；较早文字在原日志和此前送达范围中区分保留。当前审查selection覆盖实际保留片段，审查工具原4KiB上限保持。超大读取提案在派发前变成非执行更正，模型/查询/时间/8k输入等原预算不增加；schema修改后重新封摘要仍不能放宽上限。

七工程检查、架构/schema及2,656项测试/61组通过。独立SDK确认两次受控模型决定中的超大读取没有付费研究查询，真实Worker无读取预约；受控三次合法读取的全部字节分别进入后续接纳输入，当前2,048-byte片段可审查，六Episode继续冷重开。一次真实DeepSeek任务19.547479s、9请求/响应、8接纳决策/回执、90k记录预约。模型按1,024-byte新上限请求，但两次填错source_attempt及pin_sha256，均SourceUnavailable；两次均未获得可用读取片段，保留窗口未实测。下一响应报告8,015>原8,000，第三次读取未派发。无审查/候选/试演/动作，完整愿景与学习未完成。下一步简化模型的来源接口，让可信程序按任务内资源标识解析和校验来源元数据，不再要求模型手动组装来源编号/校验值；保留全部失败和原限额，再验证真实参考驱动创作/修订/正式执行及跨任务效果、视频、训练、多身体和实机。见模型投影审计r49及tmp/learning-evidence-v4-qualification-2026-10-29-r49/acceptance.json。


### 2026-10-29 r50 — task-local source-handle resolution

New v7 tasks use window36. The model selects only `document_handle`, `offset`
and `maximum_bytes` for research reads and review selections. The non-control
model adapter resolves original search attempt, candidate and pin digest from
at most six original task-bound search previews. Unknown handles and extra
private provenance fields are rejected before an owner query. The original
pin/document reopening, typed domain contracts, paid query ledger and owner
checks still apply. This resolution authenticates neither web text nor its
meaning. Original native model responses retain their three fields; derived
historical arguments and source-pair hashes are explicitly marked as a
resolution projection. A missing/refused newest Context does not fall back to
an older source scope. Versions1–35 remain reconstructible.

The original r49 nine model inputs reconstruct exactly, including its invented
source/pin values and8015-token refusal. The new pre-read comparison binds the
selected handle to original search5 and the original pin, without resuming the
old task. Controlled tests bind three1024-byte paid reads to subsequent accepted
inputs, retain2048 exact bytes from a2680-byte source and reject oversized reads
before owner research IO. A separate controlled three-field review is resolved
to the original typed source, checks literal quote membership, and proceeds
through isolated trial and formal simulation; its six original Episodes are
independently reopened. These controlled runs are not real-model learning.

Qualification: 2659 tests in 61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture graph and protocol
schema checks pass. The992 compiled inputs and1435 frozen files, four live and
saved entry programs, previous r48/r49 records and this task's originals are
separately pinned in `tmp/learning-evidence-v4-qualification-2026-10-29-r50/`.

Exactly one new real DeepSeek task ran: 24 model requests,
24 accepted decisions,
240000 recorded reserved tokens,
17 paid research reads and17 available slices;
0 reference-retained outcomes and0 formal-verified outcomes.
The process returned2 after51.976199s
(timeout=False). General closed-history verification passes;
source-read association is recorded as
`{"delivered_available_slices":17,"reads":17,"verified":true}`
and public CLI replay returned0.
The complete real-model outcome, source hashes and all refusals remain in
`actual-source-handles-verification.json`; successful provenance is not a
claim of useful-source understanding, cross-task learning or full completion.

Original1024 read/2048 retained-byte limits,8000 input-token admission,
24 model-call limit and250000 token reservation ceiling remain. No new crate,
dependency edge, video/training backend, body, device authority or physical
hardware acceptance is introduced. The full vision goal remains active.

The r50 real-task diagnosis is narrower than overall task success:17 paid slices
are independently bound to17 subsequent accepted model inputs; the highest
reported input was7072/8000, with no input-capacity refusal. The task consumed
all24 calls/240000 recorded reservations after repeated reads. Its final review
omitted `movement_idea` and `body_adaptation` and added top-level `offset` and
`maximum_bytes`; it was recorded as an unexecuted schema rejection before any
reference-query reservation. Its purported quote was also absent from the
complete original source, while the actual2048-byte current source message
exactly matched the chosen native range. This latter comparison is an offline
diagnosis, not the cause asserted by the original schema gate. No actual
reference activation, candidate, trial or formal execution occurred. The next
work is bounded review-decision/proposal generation from the delivered source,
without repairing the old malformed response or continuing its exhausted task.
The first offline verifier wrongly treated a new Context protobuf as an
Episode; the original Encoding failure is retained. Its v2 selects the six
original trial/formal cue Episodes explicitly and passes; no task was rerun.


### 2026-10-29 r52 — explicit provider strict-tool encoding

New v7 tasks use window37. Inspection of the installed Runifold0.10.1 codec
showed that a strict declaration in the original domain schema did not set a
ToolSpec provider metadata flag; that path encoded function `strict:false`.
New requests explicitly set the selected provider's strict flag. DeepSeek uses
its documented `https://api.deepseek.com/beta/` endpoint; OpenAI retains its
Responses endpoint. The adapter uses the same original provider credential,
HTTPS-only/no-redirect/no-retry transport and task budgets. Missing strict
transport or provider rejection never falls back to non-strict requests.
The provider contract is reconstructed from original roots during closed
history verification; changed endpoint/strict flags or wire schemas are refused.

DeepSeek's strict subset does not support string minLength/maxLength or array
minItems/maxItems. These four keywords are omitted only from its wire-schema
view. The original global/local schemas, typed argument parser, source/pin and
quote checks, candidate bounds, owner safety and budgets remain enforced.
This does not claim the provider enforces omitted bounds, semantic relevance,
source truth or physical success. Provider/schema reference:
[DeepSeek tool calls](https://api-docs.deepseek.com/guides/tool_calls/), observed
2026-10-29. No new crate, vendor dependency, dependency edge or execution
permission was introduced. Versions1–36 retain their original representations.

Controlled native HTTP captures verify `/beta/chat/completions`, strict flags
on every offered function, a200 response and a400 error without lax fallback.
All24 original r50 inputs, seventeen original paid-read outcomes and the final
malformed review remain immutable. Offline reconstruction adds no API call or
reservation and does not repair that proposal. An initial r51 precheck caught
a missing default-selector update: private strict tests passed, but the default
v7 constructor still selected36. Its partial qualification was intentionally
stopped for that verified wiring defect; all four known owned processes were
confirmed terminal. Original partial logs and source are preserved. The r52
production default now selects37, and the tests assert that default directly.

Qualification: 2664 tests/61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture and schema gates pass.
The995 compiled inputs and1438 frozen files, four entry programs and original
r48–r51 checkpoints are pinned independently in
`tmp/learning-evidence-v4-qualification-2026-10-29-r52/`.

One real DeepSeek task was attempted after qualification: 16
recorded requests, 16 native responses,
16 accepted decisions and
160000 recorded reservations. It produced 8
paid research reads/8 available slices; highest reported input
was7385. Process exit=2,
elapsed=37.269473s, timeout=False.
All normalized requests declare strict Beta encoding. Observed native calls
contain their required top-level fields without extra fields:
`True`
(None means there was no native tool response, not a success).
General public SDK history verification passes; source-read association is
`{"delivered_available_slices":8,"reads":8,"verified":true}`,
reference association is
`{"paid_selections":1,"retained":1,"verified":true}`,
and public CLI replay returns2.
The actual outcome is separate from the controlled HTTP tests; provider
availability, task completion, useful-source understanding and learning are not
inferred from an encoded strict flag. Full-vision completion remains unproven.

The next work follows the actual provider/task outcome: resolve any strict API
compatibility failure or continue bounded useful-source review, creation,
trial/revision/formal simulation and cross-task effects. Video, training,
additional bodies and physical hardware remain separate required work.

The real strict-mode task confirms all16 native responses have the required
fields without extras. Eight paid source slices and one paid quote-bound
reference commitment independently verify. The task then fails before model
request17 is recorded: Candidate-phase `read_evidence` selector construction
tries to decode the relocated/packed literal-source frame without restoring it,
so shared-frame integrity refuses the request. This is a renderer/frontier
failure, not an input-token refusal or completed candidate. Full-context public
CLI replay refuses Binding because the final captured Context has no next
accepted model input; the separate read/reference associations still pass.

A scratch-only source probe exactly reconstructs all16 original requests and
reproduces InvalidResponse. Restoring the literal-source representation before
native selector frame decoding in that isolated copy constructs the next view
at7237 estimated tokens under the original8000 limit. No API, reservation,
Worker, task continuation, policy action or live source change occurred. Original
compiler failures in the diagnostic probe are retained with its later successful
versions. This counterfactual is not a qualified production fix or new execution.
The next implementation is that reversible restoration plus a behavioral
post-review Context-to-Candidate/read_evidence regression.

The committed quotation is an example that loads and plays an external VMD
animation. The actual VMD/video motion was not retrieved by this README-only
research path. Its literal integrity and generic planar adaptation do not prove
learning concrete dance movements. Useful motion evidence and grounded
creation/trial/revision/formal execution remain required, as do cross-task
learning and the rest of the full vision.


### 2026-10-29 r54 — evidence selectors after literal-source restoration

The native Context evidence selector now restores and verifies the reversible
literal-source representation before decoding the shared frame. This fixes the
real r52 transition from a reviewed research reference through a fresh Context
to a Candidate offer containing `read_evidence`. The unchanged source, scope,
SHA, quote, typed argument, actor and safety checks still apply. No profile,
crate, dependency, model budget or execution permission was added. Existing
accepted representations retain their original encodings.

The regression exactly reconstructs r52's16 original model inputs, then builds
the previously refused Candidate/read_evidence/cancel request at7237 estimated
tokens under the original8000 limit. Its native512-byte evidence selection
matches the captured Context's actual reference source index and digest.
Changed source bytes and rehashed forged selector offers are rejected. This is
an offline view test, not resuming r52. A fresh controlled Worker additionally
captures Context after reference commitment, offers all three Candidate choices,
then records isolated trial and formal execution. Eight controlled model
responses/80000 reservations and the six original cue Episodes are independently
reopened; controlled sources and model responses are not actual learning.

Qualification: 2667 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture graph and
protocol schema gates pass. All998 compiled inputs,1441 frozen files and four
live/saved entry programs are separately pinned. Previous r48–r53 archives,
including r51's intentionally stopped check, remain unchanged.

One new real DeepSeek task ran after qualification: 24 recorded
requests, 24 accepted decisions,
240000 recorded reservations,
18 paid research reads. Process exit=2,
elapsed=53.065439s, timeout=False.
The separate public SDK reports source-read association
`{"error":"Binding","verified":false}`
and reference association
`{"paid_selections":0,"retained":0,"verified":true}`;
full-context CLI replay exit=2.
The complete outcome, candidate/trial/formal checks and material limits are in
`tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-strict-tools-diagnosis.json`.

Next: Expose the remaining original budget and a bounded reference-review decision clearly, and investigate repeated requests for source spans already supplied in the current model input. Preserve valid rereads of omitted historical text, source rejection, search and cancellation; never auto-approve source relevance, fabricate movement claims, widen budgets or resume the exhausted task. Then qualify a new implementation before one fresh bounded task.
A literal quote, reference commitment, generated candidate, stopped device or
successful simulation does not by itself prove source understanding, learned
movement, cross-task transfer or the full vision. Video, training, more bodies,
real hardware and other unmet vision requirements remain active work.


Additional r54 limits: the prior r53 full qualification failed one positive
memory-evidence preparation test because its real 141.053418 ms read exceeded
the unchanged 100 ms deadline. That original expiry and failed qualification
are preserved. The test setup now permits at most one new, separately charged
identical query after Expired, with a distinct ID, next ordinal, original limits
and original duration. It neither changes Worker production code nor repairs
an expired result; a second expiry remains a failure.

The real r54 task used all 24 calls, including 18 available reads of candidate0
from search5. Its 512-byte preview and first five paid reads covered the entire
5132-byte document by attempt10. The remaining 13 reads revisited those bytes;
attempt16 exactly repeated attempt15. Maximum reported input was
7492/8000, with no input-capacity refusal.
There were zero reviews, candidates, trials or formal executions. The final
read has no subsequent model request: whole-history source-read association
and full-context CLI replay remain Binding, not successful acceptance.
This real task never reached the post-review branch; that repair is supported
by the preserved r52 regression and the separate controlled Worker flow only.
See `tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-read-loop-diagnosis.json`.


### 2026-10-29 r55 — bounded current research decisions

The new-task model view is version38. The current research offer now exposes
original document byte coverage, the exact source span retained in this input,
and the original model-call limit, used count and balance at the last owner
receipt. The receipt is historical, not a current allowance or refreshed lease;
unknown evidence stays unknown. A latest Context is checked before using its
original limits. A newer Context usage receipt takes precedence over an older
status receipt. Each current call still costs one original reservation.

The model is told to assess the text already present, review only a useful
literal movement passage with its own idea and body adaptation, or inspect a
different candidate, search movement topics or cancel. Rereading omitted older
bytes remains possible and charged. No model action, quotation, relevance,
new search, movement candidate or completion is automatically supplied. The
unchanged typed parser, pinned-source owner, quote, trial, authority and both
safety gates continue to decide acceptance. This is a non-control projection
within existing crates: no new dependency, actuator access or budget.

A frozen regression exactly reconstructs all24 original r54 provider inputs
under their original version37, then rederives all24 new version38 views under
the same8000 estimated-input limit. Seventeen paid-read decision points check
original coverage, exact retained span and original24-call balance. A forged,
rehashed balance is rejected. The last view still retains an exact substring
of the original5132-byte document. This offline test neither resumes the old
exhausted task nor reserves another call. Version1–37 remain read-only original
encodings. The new default additionally passes the real controlled Worker
reference/Context/Candidate/trial/formal recording and public SDK verification;
its six original simulation cue Episodes are independently reopened. Controlled
sources and model responses do not prove autonomous learning.

Qualification: 2668 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1001 compiled inputs and
1444 frozen inputs, four live/saved entry programs, all helper
sources and old r48–r54 evidence are independently pinned and checked.

Exactly one fresh real DeepSeek task ran: 11 recorded requests,
11 accepted decisions, 110000
reserved tokens and 4 paid source reads. Its process exit
was 2 after 25.466113s, with timeout
False. Recorded positive outcome counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
The independent source-read association reports
`{"delivered_available_slices":4,"reads":4,"verified":true}`; source-review
association reports `{"error":"Binding","verified":false}`.
The full-context public CLI replay exits 2.
These scopes remain separate; a recording or source match is not success.

Actual details and next action:
`tmp/learning-evidence-v4-qualification-2026-10-29-r55/actual-strict-tools-diagnosis.json`.
Next: Implement a versioned reversible representation for exact duplicate review arguments and retained source text, with original frame/source digest validation and tamper tests. Reconstruct all11 r55 inputs and its refused next Context at8117/8000; the scratch lossless representation restores identical original JSON and estimates7348, but is not an accepted production codec. Preserve this failed task and all original limits, then qualify before one fresh real task toward source-grounded candidate trial/revision/formal execution and cross-task effects.
The full vision remains active: useful source-grounded creation, feedback-driven
revision, measured cross-task effects, video, training, more bodies, actual
hardware and other unmet requirements require their own implementation and
acceptance. Finite simulation and tool success do not establish general learning.


The actual r55 run made four consecutive nonoverlapping source reads, then
committed one literal review. Its quoted text is a storyboard prompt example
about standing, spinning and dancing; no measured movement/video payload was
retrieved, and the body adaptation remains model interpretation. All four paid
read deliveries verify independently. The final review has no later accepted
model input: full review association and full-context CLI replay correctly
remain Binding. There is no candidate, trial, formal action or task success.

A pure offline source-copy probe reconstructs all11 original provider inputs
exactly. The next ReadContext representation builds, but the unchanged complete
normalized-request estimate is8117/8000, so no twelfth API request is recorded.
The packed review entry repeats model_review arguments and source text already
present in the same entry/input. A separate scratch JSON experiment references
only these equal copies, restores the identical full original JSON and estimates
7348. This is a lossless counterfactual, not an implemented/accepted codec,
resumed task, allowance extension or model execution. Original source/scope,
quote and frame digests must still be validated by any production implementation.
Both old version37 helper assertion failures and their version38 successors are
retained; the full production qualification passed on unchanged frozen sources.


### 2026-10-30 r58 — reversible exact review duplicates

New tasks use model-view version39. A successful review entry may reference its
own equal proposed arguments instead of repeating model_review. If its selected
reference content exactly equals the retained literal-source message, it may
reference that same message's bytes, length and SHA. The frame records a bounded
list of affected original turns and the original packed-frame digest. Expansion
checks marker fields, original turn uniqueness, entry type, successful reference
receipt, source bytes and digests before restoring the existing literal/shared
frame. Source and authority metadata remain unchanged. Missing equality leaves
the original values literal. This adds no call, permission, source lookup,
dependency, crate, lease, automatic proposal or control-path work.

A frozen regression reconstructs all11 actual r55 inputs exactly under their
original version38. Its previously refused next ReadContext remains8117/8000
under that old codec. Version39 constructs the same decision at7390/8000 and
expands to identical original messages. Independent code restores the complete
old packed frame and verifies its digest and original source bytes. Tampered
source bytes, marker flags, duplicate turns and changed movement descriptions
are refused even after resealing the outer projected-message hash. Version1–38
recordings retain their encodings and limits; the old exhausted/failed task is
not resumed. Earlier r55's7348 estimate was scratch JSON only;7390 is the
qualified production representation including codec metadata.

The new default also runs through a controlled real Worker reference review,
fresh Context, three-choice Candidate offer, isolated trial and formal execution.
The public SDK reopens its8 decisions/80000 original reservations and all6 cue
Episodes. These controlled model/source responses are not actual learning.

Qualification: 2670 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema checks pass. 1004 compiled inputs,
1447 frozen inputs, all4 live/saved entry programs, helper sources
and old r48–r57 archives are independently pinned and verified.

Exactly one new real DeepSeek task ran: 7 recorded requests,
7 accepted decisions, 70000
reserved tokens and 0 paid source reads. Process exit=
2, elapsed=14.014957s, timeout=False.
Recorded positive counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":0,"reads":0,"verified":true}`.
Independent review association:
`{"paid_selections":0,"retained":0,"verified":true}`.
Full-context public CLI replay exit=0.
These distinct scopes are not interchangeable with task success or learning.

Actual details and material limits:
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/actual-strict-tools-diagnosis.json`.
Next: Expose original bounded search and model-call balances in the current Search/Cancel offer after no retainable document, using a validated typed original Context archive rather than positional JSON counters. Distinguish reported oversized responses from global source absence, clarify existing finite query-recovery choices, preserve the model-selected exact query and cancellation option, and add frozen r58 regression/tamper coverage. Do not resume this cancelled task, widen old budgets, automatically rewrite queries, fabricate source relevance or retry the provider; qualify a meaningful implementation before one fresh task toward grounded candidate/trial/revision/formal execution and cross-task effects.
The full vision remains active. Source-grounded creation, isolated trial and
feedback revision, exact passing-revision formal execution, measured cross-task
effects, video, training, more bodies and actual hardware require their own
implementation and acceptance. A reference, source match, stopped device or
finite simulation does not prove general learning or the whole vision.


The failed r56 whole qualification (two tests) and failed r57 whole qualification
(one test), their exact original caller/Worker source copies and the unchanged
r56 exact-test rechecks remain preserved. Both failures involved positive test
preparation assuming a timely Context delivery. The owner Prepared replies in
r56 completed after47.132959 ms and34.107334 ms, within their original100 ms
query windows; caller delivery was refused. The exact caller elapsed values
were not recorded and are not invented here. These failed whole checks are not
reclassified as passes.

After repeated evidence-mode preparation failure, only the research allowance
test fixture changed. It follows the already-existing evidence retry contract:
keep the expired receipt, reserve one new original model call and query, use a
new Context identity/ordinal and the unchanged100 ms duration, and require a
fresh Ready result. Missing sources, other refusals and a second expiry still
fail. There is no retry loop or production deadline/budget change. All other
1003 compiled inputs match r57; production source is unchanged. The subsequent
r58 complete check and independent evidence checks stand on their own.

This qualified run retained 0 actual test-preparation recovery pairs.
An unobserved branch is not claimed as exercised. Separate controlled caller
clock tests use actual Worker queries to verify one new paid recovery and
cancellation after a second refusal; their controlled timing does not prove
ordinary-host latency. See
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/context-preparation-verification.json`
and `failed-r56-verification.json` in the same directory.


Actual r58 outcome: seven accepted model calls/70000 recorded reservations in
14.014957 seconds, one public search, then cancellation and reported stationary
Stop with task_completed=false. The exact original query was
`planar dance choreography body movement sequence in:readme`. The adapter
reported two HTTP200 candidate responses with declared lengths512000 and379829
bytes, both above its unchanged65536-byte response cap; neither was fully
drained or retained as a source. No document was read or reviewed, and no
candidate, trial or formal movement was produced. One failed finite search does
not establish global absence of useful material, and model internal reasons
for cancellation are not inferred.

A separate cold probe decodes the original versioned Context archive through
its typed protocol API, validates its digest and original declaration, and
finds3 original search admissions with1 used:2 remained at that last Context.
The same receipt reports24 model calls with6 used:18 remained before the final
cancel call. These are historical balances; the task is now cancelled and none
is a current allowance or permission to resume it. Its final offer contained
only search_references/cancel_task; the review-gated research_choice overlay
was absent. Raw sizes/outcomes and query guidance were present, but no explicit
remaining-search balance was visible there. The public SDK and full-context CLI
verify the complete cancelled history (CLI exit0), not task success.

The real run therefore did not exercise successful-review duplicate expansion;
that repair is supported by exact r55 reconstruction and the separately
controlled Worker history. Next work is a versioned current Search/Cancel
balance and finite-recovery view derived from a validated typed archive, with
original failure/scope tests. Keep the exact model-selected query, old budgets
and cancellation outcome; never auto-rewrite, auto-retry or fabricate relevance.
See `actual-research-cancellation-diagnosis.json` and
`actual-original-search-budget-verification.json` in the r58 evidence directory.


### 2026-10-30 r59 — typed original research balances and finite recovery

New tasks use model-view version40. When Search is offered without Review, the
current offer exposes original search/model-call limits, used counts and checked
remainders at the latest valid Reference Context. Context ID, source task/session,
assembly time, archive version and complete original archive SHA accompany them.
The balances remain historical, unauthenticated producer assertions, not current
allowances, observation renewal or permission to resume a cancelled task. Missing,
malformed or newer refused Context produces unknown budget rather than falling
back to an older valid Context or manufacturing healthy zero usage.

The existing protocol archive now supports reopening an exact canonical body
against the whole original archive SHA. It reconstructs the same version1 envelope
and delegates to existing bounded canonical/domain validation; existing encoding
bytes remain unchanged. Capacity, altered digest, noncanonical and invalid usage
are rejected. This adds an API within the existing codec, not a protocol version,
new crate/dependency, producer authentication, source access or execution permit.
The adapter obtains counters from this typed archive rather than interpreting
positional JSON arrays. Existing local safety, scope and owner checks remain.

The new recovery view distinguishes an unsuccessful finite retrieval from global
source absence. It offers model-selected topic/field changes and explains the
existing repository-size qualifier's units/limits while preserving the exact
model-selected query, original budgets and cancellation option. No query rewrite,
retrieval, extra admission or retry runs automatically. Data/model work remains
outside control; Agents/models still own no device or actuator handle.

A frozen regression reconstructs all7 actual r58 model inputs exactly as version39.
Before its final cancellation, the typed original archive reports search3/used1/
remaining2 and model24/used6/remaining18. Version40 exposes these in the previously
missing Search/Cancel view at6596/8000
estimated input tokens. The exact query and old search/cancel schemas remain.
Tampered/rehashed offer balances and queries, changed packet bytes/digest, and a
newer unavailable Context cannot substitute false or stale information. The old
cancelled task is not resumed. A separate cold SDK probe decodes the original
archive, binds its declaration and verifies exact new body restoration. Older
profiles1–39 retain their original representations.

The version40 default also passes the controlled real Worker reference review,
fresh Context, Candidate/read_evidence/cancel offer, isolated trial and formal
execution history. Its8 controlled decisions/80000 reservations and6 original cue
Episodes are independently reopened. Controlled models/sources are not evidence
of actual autonomous learning. Earlier r56/r57 failed qualifications and the r58
qualified test-preparation correction remain unchanged; current Context delivery
and that retry fixture retain their original production limits and implementation.

Qualification: 2675 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1007 compiled inputs,
1450 frozen inputs and4 live/saved entry programs are pinned, as are all
helper sources and original r48–r58 archives (including failed checks).

Exactly one new real DeepSeek task ran: 17 recorded requests,
17 accepted decisions, 170000
recorded reservations and 4 paid source reads. Process
exit=2, elapsed=43.090178s,
timeout=False. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":4,"reads":4,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes are reported separately from task success, source understanding
and learned movement. Details:
`tmp/learning-evidence-v4-qualification-2026-10-30-r59/actual-strict-tools-diagnosis.json`.
Next: Implement a bounded reversible representation of the post-read_evidence candidate frontier, preserving exact evidence bytes, source identity, original task allowances and safety gates. Regress all17 original inputs and the8514/8000 refused frontier offline before a separately qualified fresh task; never resume or retry this exhausted task. Then require grounded candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects.

The full vision remains active: genuinely grounded creation, feedback revision,
exact passing-revision formal execution, measured cross-task effects, video,
training, more bodies, actual hardware and other unmet requirements still need
their own implementation and acceptance. Finite task/tool success is not AGI.


r59 actual frontier supplement: all17 original normalized inputs are exactly
reconstructed by an offline append-only source-copy probe, with zero new model
calls/reservations or execution. The next Candidate/read_evidence/cancel request
constructs successfully but measures34055 normalized bytes and8514 estimated
tokens against the unchanged8000 limit, and is never admitted. The final evidence
read returns512/4213 bytes of Reference JSON beginning with embedded document
text; there is no next accepted input proving delivery. Full-context public CLI
replay remains Binding; independent source-read/review associations pass within
their separate scopes. The quote concerns Rythm.js CSS translateX shake settings;
the proposed mobile-base mapping is model interpretation, not measured movement,
video understanding, training or physical learning. No candidate, trial or formal
execution occurred. Preserve this failed boundary and all original artifacts.
See actual-frontier-capacity-diagnosis.json in the r59 qualification directory.


### 2026-10-30 r60 — lossless evidence pairs and typed reviewed-reference read progress

New tasks use model-view version41. Repeated historical field/value pairs are
represented by at most64 indexed pairs with an explicit format legend. A byte-exact
Reference JSON prefix may refer to the existing bounded literal source message;
UTF-8 boundaries and JSON escaping are preserved. Restoration rejects unknown or
duplicate references, collisions, invalid lengths, altered source text, excess
depth and changed original frame SHA. The resulting historical messages restore
exactly before existing literal/shared-metadata decoding and source checks. This
is reversible model representation, not dropped evidence, payload authorization,
source authentication, current observation, extra budget or physical authority.
Only a representation strictly smaller than its original is retained.

The frozen regression reconstructs all17 original r59 requests exactly as version40.
Its next Candidate/read_evidence/cancel request remains an original refused
8514/8000 input. Version41 admits the corresponding offline view at
7925/8000 estimated tokens with unchanged tools,
task allowances and source selections. An independent decoder restores the exact
original frame, literal JSON prefix and all historical messages against original
r59 files/digests. No old task is resumed and no model call/reservation occurs in
this regression. Capacity remains a real limit, not a guaranteed task headroom.

The earlier read-progress parser only accepted legacy FetchedLearningReference
JSON. A reviewed excerpt instead carries SelectedLearningReference and a typed
LearningReferenceReview inside its retained envelope. Version41 separately checks
those types, exact quote membership, source/document identity, original Context,
manifest, query charges, time bounds and returned UTF-8 range. It then derives the
next native selector from the contiguous returned prefix: the original r59 next
offer advertised offset0 after512 returned bytes; the new offer advertises512.
The original512-byte read and all old offers remain untouched. Complete returned
ranges are not model consumption, understanding, an untruncated external source
or permission. Versions1–40 retain their recorded representations and legacy
progress interpretation. No worker/device/control path, crate, dependency or
protocol version changes.

Qualification: 2680 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1010 compiled and1453 frozen
inputs, four live/saved entry programs, verification sources, original r48–r59
archives and earlier failed qualifications are pinned. Controlled Worker review,
fresh Context, candidate/trial/formal history and six separate original cue
Episodes are independently checked; controlled models are not real learning.

Exactly one new bounded real DeepSeek task: 20 recorded requests,
20 accepted decisions and
200000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
52.258220s. Recorded positive outcome counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent read association:
`{"delivered_available_slices":2,"reads":2,"verified":true}`.
Independent review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes remain separate from semantic source usefulness, autonomous learning,
model understanding, formal simulation and physical success. Original records,
including failures or missing next-input evidence, remain intact.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r60/actual-strict-tools-diagnosis.json.
Next: Repair the Candidate decision view so original validated reviewed-reference identity, completed returned ranges and distinct artifact/excerpt/source digest roles remain explicit after reading; supply no candidate/query or new allowance. Independently isolate and repair the full Context/evidence SDK and public CLI Binding failure without rewriting old results. Regress the20 original r60 inputs, cancellation and all source/identity substitutions, then separately qualify a fresh bounded task. Continue useful movement grounding, model-created candidate, isolated trial/revision, exact passing-revision formal execution and measured cross-task effects; never resume cancelled r60.

The full vision stays active. Grounded creative motion, real feedback revision,
exact passing-revision formal execution, measurable cross-task effects, video,
training, more bodies, real cameras and physical hardware require their own
implementation and acceptance. A finite task is not an AGI acceptance test.


r60 actual outcome supplement: the one real task ended after20 accepted decisions
and200000 reserved tokens,52.258220s, without timeout. It performed one search,
two pinned source reads, one quoted review, eight available Reference-record reads,
one refused read and explicit cancellation. The8 slices exactly cover3964 bytes,
with original offsets0,512,1024,1536,2048,2560,3072,3584; every next offered native
selector advances correctly and no further native read is listed after complete
coverage. Original bytes, record SHA and all next model inputs are preserved.
This actual branch no longer terminates at the first evidence-capacity boundary.

The source is Bailando README prose about temporal coherence; the triangle/zigzag
mobile-base adaptation is a model interpretation, not measured movement, a new
policy or proof of understanding. After full record coverage the model proposed
a foreign source digest (matching neither the retained record, selected excerpt
nor complete external document digest). The owner returned SourceUnavailable
with no evidence/motion; the model then cancelled. stopped=true, stationary=true,
task_completed=false. Its internal reason and the foreign digest's origin are
not established. No candidate, isolated trial or formal execution occurred.

The selected excerpt identity is literal in input09 and once in a later slice,
but is absent as a literal reference_id in current Candidate offers after full
coverage; source_stage also becomes unknown after the first read. This is an
observed presentation gap, not proof of why the model cancelled. Repair must
preserve independently validated identity and digest roles without manufacturing
candidate cues, query choices, source usefulness, authority or additional budget.

Closed model/source-read/source-review SDK checks pass within their separate
scopes. Full Context/evidence public CLI replay remains Binding. A separate cold
public SDK probe using all4 original Contexts,9 original evidence outcomes and1
Memory outcome also returns Binding. Exact returned-byte/next-selector checks do
not establish that complete delivery/association contract. The failure remains
unresolved and unmodified for the next implementation; this is not full end-to-end
acceptance. Earlier offline helper assumptions about the foreign digest and cancel
schema, and the first standalone probe build failure, remain retained with their
corrected helper versions; none caused a provider retry or changed original data.

See actual-reference-progress-verification.json, actual-reference-identity-diagnosis.json
and actual-context-delivery-verification.json in the r60 qualification directory.


### 2026-10-30 r61 — complete-reply delivery proof and retained Candidate identity

The r60 binding failure is isolated in an append-only frozen-source inspection:
all8 prepared evidence replies are present exactly in their next accepted input,
but the old checker selects an optional compact projection absent from that input.
Bounded source windows intentionally retain complete replies for unsupported
progress formats. The corrected read_evidence delivery check accepts either the
exact original full reply or its exact reversible compact view, with unchanged
source checks, call identity and next-response acceptance. It does not add this
fallback to Context/Memory, accept partial fields, rewrite records or resume tasks.
The diagnostic's raw Context rows are not interpreted as Context API failures:
that public path first derives the distinct Context decision projection.

All146 original r60 model files are byte-exact in the regression fixture. Original
root profile41,20 decisions and200000 historical reserved tokens remain unchanged.
The full public SDK now verifies4 Contexts,9 evidence outcomes,8 available slices
and1 Memory outcome. An independent cold public SDK probe and new qualified public
CLI reopen those same cancelled originals; CLI exit=0.
The old r60 SDK/CLI Binding outcomes remain preserved, and cancellation is still
not success, understanding, new model work or physical execution. Changed content
and foreign call identity continue to fail delivery proof.

New tasks use model-view version42. The current source stage is derived from the
newest checksum/domain-validated historical Context rather than a collapsed
history frame. Candidate offers expose the typed reviewed excerpt's reference_id,
a distinct Context-record SHA, original byte extent and checked returned ranges.
The selected source is parsed through shared closed typed selection/review
validation, including literal quote membership, trust flags and query/retention
bounds. Missing, changed or newer refused Context cannot substitute stale identity.
Returned record coverage is not model understanding, current source access,
complete external-document selection, a renewed allowance or execution authority.
No candidate cues or query are supplied; original tools and schemas are unchanged.
Research-document selector guidance is omitted only from Candidate offers where
those tools are absent; exact native Context selectors remain.

The regression reconstructs all20 original r60 profile41 requests exactly. Each
new profile42 historical message and tool set is unchanged; only current guidance
and its versioned checksums differ. All20 current inputs remain within the original
8000 limit, with maximum7987 estimated
tokens. The older r59 first-evidence frontier also retains identity within the
same bound at7940 estimated tokens. Resealed identity
or artifact-digest substitutions, changed materials and newest refused Context
are rejected or explicitly unknown. Earlier scoped capacity/static-check failures
remain retained. Older1–41 views retain their exact recorded representations.

Qualification: 2685 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1015 compiled and1458 frozen
inputs, four live/saved entry programs, helpers and original r48–r60 archives are
pinned. Controlled Worker review/candidate/trial/formal and6 separate original cue
Episodes are independently verified. No crate, dependency, protocol version,
worker/device owner, control, authority or safety-path change is introduced.

Exactly one fresh bounded real DeepSeek task: 12 recorded requests,
12 accepted decisions and
120000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
27.779979s. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":3,"reads":3,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":0,"verified":true}`.
Full Context public CLI exit=0.
Actual results and limitations remain separate from source usefulness, model
understanding, learning, trial, formal execution and physical acceptance.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r61/actual-strict-tools-diagnosis.json.
Next: Implement a bounded current-tool and nonexecuting correction view that fits the original8000 limit after a schema rejection, while preserving complete native arguments, source bytes, feedback and replay. Make exact literal quotation (including Markdown) and the existing512 UTF-8 byte review bounds explicit; do not shorten/normalize a model quote, change a source/query, supply candidate cues, renew budgets or weaken membership. Regress all12 original r61 inputs and the8143-token refused frontier, plus previous Candidate identity/full-delivery controls. Then separately qualify one fresh task toward useful movement-source review, model-created candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects. Never resume ended r61.

The full embodied-intelligence vision remains active. Source-grounded creative
motion, feedback revision, exact passing-revision formal execution, measured
cross-task effects, video/training, additional bodies, cameras and real hardware
still need their respective implementation and acceptance. A finite success
cannot establish AGI or the complete vision.


r61 actual outcome supplement: the one new real task ended after12 accepted
model decisions/120000 reserved tokens,27.779979s, process exit2 and no timeout.
Three pinned source reads and one paid rejected reference review are independently
associated with their original model inputs. The actual full Context public CLI
now exits0 and verifies4 Contexts,0 Context-evidence reads and1 direct Memory read,
as well as3 research reads and1 unretained review. No retained reference,
candidate, trial, formal execution or learning result occurred. The new Candidate
identity branch is exercised by frozen regressions and controlled Worker history,
but this real task never reached that branch.

The first review's287-byte quote omits Markdown emphasis present in the original
selected source and is not a literal member. A diagnostic Markdown-removal check
matches the phrase, but source/quote bytes were never normalized or replaced;
the owner correctly returns QuotedTextNotInSelectedSource. The cited passage
concerns Evolution Strategies, while the motion adaptation is unexecuted model
interpretation, not measured choreography or a learned policy.

After the required new Context, the model submits another review with647 quoted
UTF-8 bytes against the existing512-byte limit. The tool name IS currently offered;
its parameters are invalid. The local nonexecuting schema correction is retained,
and no corresponding owner review query is dispatched. The generic correction
reason does not establish an unavailable/unknown tool. Other review text remains
within512 bytes. This distinction corrects an earlier live commentary inference.

An append-only frozen-source probe reconstructs all12 original requests exactly,
with no provider calls, reservations or execution. The next request constructs,
but is32570 normalized bytes/8143 estimated tokens against the unchanged8000
limit and is not admitted or sent. Its original rejected arguments and full
expected-tool schema feedback remain intact. This later correction frontier was
not covered by the earlier first-read/Candidate regressions. Source membership,
quote limits, task allowance and refusal outcomes must not be weakened to fit.

Next: keep current-tool/review-correction guidance bounded and explicit about
literal Markdown-inclusive quotation and512 UTF-8 bytes; omit irrelevant tool
hints or use a declared verifiable representation without dropping original
records. Do not auto-shortcut quotes, choose sources/queries, supply candidate
cues or resume this ended task. Require a fresh qualified task for any subsequent
real model attempt, then genuine candidate/trial/revision/formal/transfer evidence.
See actual-review-rejection-verification.json and actual-frontier-diagnosis.json
in the r61 qualification directory.


### 2026-10-30 r62：逐字审阅纠错与新的证据读取容量失败

本轮默认视图为43。非执行的本地参数拒绝仍保存完整原生参数和原始反馈；模型视图中的重复工具约束用原工具名、schema SHA及整帧SHA作可逆引用。仅匹配原始完整约束时压缩，恢复后逐消息核对。当前审阅提示明确逐字保留Markdown与标点、引文/想法/身体改编各为1..512个UTF-8字节。最新本地拒绝也进入纠错提示；不会回退采用更早错误，不会截断或规范化模型引文，不会续期或增加预算。

原r61的88个模型文件及12次原始输入逐一匹配；原下一次输入8143/8000，新视图为7953/8000。完整历史及工具约束准确恢复。篡改工具名、重复回合、重封校验值或伪造字节数均被行为测试拒绝。全工作区61组2688项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；公开SDK、独立命令入口及六段受控仿真Episode离线回放通过。这些是工程及受控证据，不证明真实任务已完成。

固定代码后只运行一次新的真实DeepSeek任务，原24次调用和250000预留上限保持不变。实际21次请求、21次决策和21次反馈，210000预留，49.719428秒，进程退出2且未超时。三次搜索、七次原生资料读取后，序号17的审阅调用保留了2048字节的Bailando README段落，121字节引文逐字匹配；语义相关性仍未验证。资料包含特征提取、指标评估、训练及演示生成说明，不是已提取的动作轨迹、视频理解、训练结果或舞蹈执行证据。

随后序号18的Context包含3924字节的审阅参考记录，序号19、20的调用按0、512偏移各读取512字节证据。下一次输入可构造，但32308规范化字节估算为8077，超过原8000限制，模型调用前拒绝。冻结代码的独立附加诊断逐一重建21次原始输入，未产生新预留或供应商调用，未恢复已结束任务。公开SDK核验21次决策、原始资料读取和审阅关联通过；完整Context公开命令入口退出2并返回Binding拒绝。独立完整SDK及原始解码器诊断显示，序号20的最后证据回执没有后续已接受的请求/响应，不能证明该段已被模型消费；原require_next约束正确拒绝，不补造消费记录或放宽校验。封存助手v1错误预期CLI退出0而失败，原脚本和失败日志保留，v2按实际拒绝事实记录。实际走到了候选阶段的来源身份提示，但没有提交类型化候选、没有试演、正式执行、新动作或学习成果。

证据目录：`tmp/learning-evidence-v4-qualification-2026-10-30-r62/`，含`review-correction-verification.json`、`actual-strict-tools-verification.json`及`actual-evidence-frontier-verification.json`。下一步修复后续证据读取历史的容量，并核对完整任务剩余预算；保留原文、原生参数、来源和失败结果。目标继续为参考驱动的自主候选、隔离试演、反馈修正、准确版本正式执行及跨任务效果；视频、训练、更多身体、相机和实机仍需独立实施与验收。整体愿景保持未完成。


### 2026-10-30 r63：候选调用预算、逐字片段复用与新的容量边界

本轮默认视图为44，新增候选阶段的历史原始调用余额。最新类型化Context与原始调用序列必须一致；异常或失效Context不回退到旧余额，不补足次数。无失败情况下，候选→Context→试演→Context→正式执行至少需要五次调用；提示是历史信息，不授予权限，也不保证试演成功。原r62进入候选时剩五次，额外读取后只剩三次；新提示明确显示这一差额。

历史证据片段仅在与现有原文JSON转义表示的对应字节范围完全相同、原偏移一致时使用可逆引用。记录仍保留完整原生参数、反馈与资料；全帧校验、UTF-8边界、长度/偏移上限、重复字段及篡改检查不放宽。原r62的157个模型文件、21次原始输入和终止位置保持不变；新表示将旧8077/8000输入降至7987/8000。旧任务没有复活，最后一段没有后续已接受输入这一事实保持不变。

全工作区61组2691项测试零失败、零跳过，格式、编译、严格Clippy、协议及架构检查通过；1021个编译输入、1464个冻结输入和四个运行入口核对一致。公开SDK、独立命令入口、受控六段Episode及新预算/片段原始记录核验通过。独立验收曾因漏复制一个辅助脚本而停止；原失败日志保留，补齐已封存版本并核对引用依赖后，仅继续未完成检查。没有修改生产代码或重新运行真实任务。

固定代码后只运行一次新的真实DeepSeek任务：17次请求、17次决策和17次反馈，170000预留，45.339187秒，退出2且未超时。一次搜索、六次资料读取后，序号12的审阅调用保留2048字节README摘录；引文逐字匹配，但语义相关性未验证。摘录讨论遗传算法的基因、编码、适应度及选择，不能当作已提取的舞蹈轨迹、视频理解或训练结果。

序号13的Context包含4042字节参考记录；序号14、15、16的证据读取偏移分别为0、1024、2048，读取1024、1024、512字节。新调用预算分别显示剩余10、9、8次。下一次输入仍剩七次调用，但32176规范化字节估算为8045，超过原8000限制，在新供应商调用前被拒绝。冻结代码的只读诊断逐一重建17次原始输入，无新增模型调用、预留或执行。

真实资料读取和审阅的公开SDK核验通过；完整Context公开命令入口退出2并返回Binding。原始解码器诊断确认四次Context和前两段证据准确进入后续已接受输入，最后一段没有下一次请求/响应，不能宣称已消费。另核对到：模型提出的movement_idea和body_adaptation在序号13输入仍可见，进入候选阶段的14至16输入后不可见。模型继续读取的内部原因未知，不能据此推断其动机。

本轮没有类型化候选、试演、正式执行、新动作或学习证据。下一步保留有来源的原始审阅想法与身体改编作为候选工作材料，并在原预算内处理参考记录跨越原文字节范围后的容量；需明确区分模型解释、源资料及当前授权，不能通过截断、补写候选或续期制造成功。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r63/`中的`candidate-budget-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-budget-verification.json`及`review-working-material-visibility.json`。原始检查助手v1错误假定第三段也是1024字节，失败脚本和日志保留；v2绑定实际512字节及其原始范围。完整愿景、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r64：候选工作材料、可逆字节表与真实取消

本轮默认视图为45。仅在最新类型化Context与原始审阅调用、资料身份逐项一致且当前提供候选工具时，显示模型原来的movement_idea和body_adaptation；明确标为模型解释，不是源资料、候选或执行权限。历史字节表采用有界、可逆的四字节到五符号表示，原文及原生参数不变，恢复整帧校验不放宽。当前提示根部的execution_authority:false覆盖整份提示；仅省略其下完全相同的重复false，工具契约、访问和新鲜度字段保持不变。

原r63的127个模型文件、17次原始输入及8045/8000终止位置逐一重建；新输入为31933规范化字节、7984/8000，完整历史可精确恢复。工作材料与原始模型调用及Context一致；改动字节表、重封伪造工作材料或提供失效最新Context均被拒绝。旧任务没有重启，原最后一段未证明消费这一事实保持。全工作区61组2695项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；1025个编译输入、1468个冻结输入及四个运行入口参与封存核对。公开SDK、命令入口及六段受控仿真记录独立核验通过。这些受控结果不代表真实任务已创作或学会动作。

固定代码后只运行一次新的真实DeepSeek任务。实际10次请求、10次决策、10次反馈，100000预留，17.121559秒，进程退出2且未超时。序号4搜索后，序号6、7、8读取同一README的512、1536、2560偏移，各1024字节；序号9调用原生空参数cancel_task，回执stopped=true、stationary=true、task_completed=false。最大估算输入7489/8000，取消输入7481/8000；这次没有容量拒绝。没有审阅、类型化候选、试演、正式执行或新运动，因此真实任务未进入新增候选工作材料路径。

公开SDK核验10次决策/反馈、三段实际资料交付及零次审阅关联；完整Context命令入口退出0，核对三次Context与一次直接Memory查询。此处是本轮取消历史的完整记录核验，不是任务成功、物理真值或学习证明。74个原始模型文件、18个原始Worker文件及独立副本保持不变。当前后端仍仅覆盖GitHub仓库/README；这次读取包括配置和进化算法介绍，不能作为已提取的动作轨迹或训练结果。

取消时搜索、读取、审阅和取消工具仍全部提供，原三次搜索仅使用一次，仍有两次未用；原24次模型调用未耗尽。模型没有给出可观察的取消原因，不能据此推断其动机。检查到现有搜索余额提示仅在“提供搜索且不提供审阅”时显示；这次两者同时可用，当前提示没有明确列出原搜索余额。这是提示覆盖缺口，不能宣称已经解释或修复真实取消。下一步在既有边界内，为参考阶段的可选搜索补齐有来源的历史原额度和有限来源范围提示，不选择模型的查询、来源或动作，不强制继续，不放宽取消、原预算或最新Context校验。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r64/`中的`candidate-material-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-options-verification.json`。完整愿景、可用动作资料、参考驱动候选、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r65：参考阶段搜索余额与真实证据读取预算失败

本轮默认视图为46。在参考阶段同时提供搜索与审阅时，新增原始最新类型化Context的历史搜索余额、Context身份、归档SHA与组装时间，并声明当前仅覆盖GitHub仓库/README及原单页/两候选配置。提示不验证当前权限、可用性或语义，不更新额度，不替模型选择查询或限制取消。失效或错误的最新Context保持未知，不回退采用更早余额。旧45及更早记录仍按原版本重开，原生工具契约和历史消息保持。

原r64的74个模型文件、10次原始输入和原取消结果精确核对；新最高估算7680/8000，取消前输入7673/8000，原7481/8000取消输入未被改写。重封伪造余额、无效及被拒绝最新Context均被拒绝。全工作区61组2697项测试零失败、零跳过，模型适配模块393项通过；格式、编译、严格Clippy、协议、架构及独立验收通过。1028个编译输入、1471个冻结输入与四个运行入口参与封存核对。受控试演/正式执行记录不等于真实模型已学会动作。

固定代码后只运行一次新的真实DeepSeek任务：21次请求、21次决策、21次反馈，210000预留，62.183192秒，退出2且未超时。实际三次搜索、三次资料读取、一次审阅；新增搜索余额提示出现在两次输入中，原始审阅想法与身体改编出现在五次候选阶段输入中。模型选择这些工具的内部原因未知，不能由单次任务归因于提示变化。原三次搜索及24次模型调用限制未增加。

序号14审阅保留RoboMimic_Deploy README的2048字节片段（偏移1536，完整文档6898字节）。98字节引文逐字匹配“Charleston dance routine”表格行；原模型想法和身体改编有来源关联，但表格标题及部署介绍不是已提取的动作轨迹、视频理解、训练结果或语义理解证据。序号15的Context包含3801字节参考记录。序号16至20按0、512、1024、1536、2048偏移各读取512字节证据；五次候选输入中都保留原始工作材料，并显示原剩余调用8、7、6、5、4及无失败至少五次的完成路径。没有类型化候选、试演、正式执行、新运动或学习成果。

下一次输入可构造，32555规范化字节估算为8139，超过原8000，在新供应商调用前被拒绝；此时剩三次调用，已少于候选→Context→试演→Context→正式执行的名义五次。冻结副本逐一重建21次原始输入，没有新预留、供应商调用或执行。最后片段跨越可复用的原文JSON前缀进入记录元数据，原来源、偏移及完整反馈不改写。

公开SDK核验21次决策/反馈、三段实际资料读取和一次审阅关联。完整Context SDK与公开命令入口均保留Binding拒绝；原始解码器观察确认七次Context与前四段证据准确进入后续已接受输入，最后序号20没有下一次请求/响应，不能宣称已消费；也不据这次提前拒绝另行宣称完整Memory来源核验。159个原始模型文件、42个原始Worker文件及副本保持不变。

首轮离线核验因300秒观察上限停止，原脚本和失败日志保留；确认进程已终止后，仅用同一固定程序在900秒只读观察上限下重新核验，原真实任务期限、调用和预算完全不变，没有重跑供应商。完整交付诊断首轮缺少源码副本而编译停止，失败脚本/日志保留；从本轮冻结源码补齐副本，仅增加两处观察日志，原require_next与校验逻辑保持。

另核对到：证据工具上限4096字节，原示例及模型本次选择均为512。整份3801字节记录的无损尺寸原型保留原始LF，但当前原型仍大于8000；它使用构造回执，仅是非执行尺寸测算，不能作为有效请求、消费或执行证明。下一步先明确参考记录包装与当前创作材料的角色，并对照真实Worker契约证明完整包装读取不是候选提交前提；继续研究有界表示与完整路径调用成本，不能增加原预算、补写模型动作或复活旧任务。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r65/`中的`reference-alternatives-verification.json`、`actual-strict-tools-verification.json`、`actual-reference-alternatives-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-budget-path-verification.json`。完整愿景、可用动作资料、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r67：引用记录角色与真实任务容量边界

默认模型视图47明确：候选阶段的完整引用记录包装不是提交候选的前提；原始来源、审阅材料、最新Context与执行安全检查保持。原r65的159个文件、21次输入可精确重建，新视图最高7992/8000；原超限任务仍拒绝，不恢复执行。

r66完整测试为2698项通过、1项原生视觉延迟失败：37.987541毫秒超过原20毫秒，系统拒绝发布且没有运动。原记录与副本保留。r67只为因果执行成功路径测试在启动前声明100毫秒非实时配置；默认及独立20毫秒拒绝测试不变，生产代码和请求期限不变。重新完整验收61组2699项零失败、零跳过；协议、架构、格式、编译和严格Clippy通过。

固定代码后仅一次真实DeepSeek任务：16次调用、160000预留、36.434276秒，未超时，下一输入8198/8000被拒绝。八次资料读取的前七段准确进入后续已接受输入；最后一段没有下一请求/响应，不能证明消费。完整资料交付SDK及命令入口保留Binding拒绝。无审阅、候选、试演、正式执行或新运动，候选阶段新提示未被实际使用。证据见`tmp/learning-evidence-v4-qualification-2026-10-30-r67/`；完整愿景仍未完成。


### 2026-10-30 r69：历史空搜索引用与真实任务取消

默认视图48以原日志SHA、原时间、状态和完整零结果页生成可恢复的历史摘要；当前资料与原生工具不变。受控原r67超限输入从8198降至7888/8000，原任务不恢复，缺少后续响应的交付仍拒绝。r68全量2702通过、1失败且未调用供应商；r69仅修复既有cfg(test)矩阵对macOS已断开连接关闭的误报，并加强五种非法请求的ProtocolState断言。生产逻辑、权限和期限不变。

全量61组2703项零失败、零跳过，所有工程与独立检查通过。一次真实DeepSeek任务23次调用、230000预留、52.817681秒后取消，输入最大7677/8000；十二次资料读取中五次重复既有范围，没有审阅、候选、试演、新动作或学习成果。公开SDK与完整命令入口核验五次Context、一次Memory及十二段资料关联；新空搜索引用在五个真实输入核验。完整文档消费、语义相关性及整体愿景仍未证明。165个原始模型文件、33个Worker文件与副本保持不变。

下一步核对参考阶段资料选择及完整路径调用成本，推进有用来源、模型候选、试演修正、正式执行和跨任务效果。详见docs/audit-0.9-learning-context-model-projection.md及tmp/learning-evidence-v4-qualification-2026-10-30-r69/；视频、训练、更多身体、相机和实机继续未完成。
