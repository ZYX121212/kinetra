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

The existing local learning adapter now supports an explicit v3 read-only Context command. It binds original owner-pinned source bytes, composite trial children, the actual formal-device observation and the shared original query ledger. An ordinary single-slot IO worker cold-checks sources without joining it on Stop. Prepared historical Memory receipts remain distinct from current repository validity, delivery and model consumption. This is Worker source assembly; model-profile/tool consumption and aggregate learning experience remain in progress. See [the Worker context audit](docs/audit-0.9-learning-context-worker.md).
