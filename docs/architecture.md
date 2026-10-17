# Architecture

## Layer model

```text
┌──────────────────────────────────────────────────────────┐
│ AI and applications                                      │
│ Agent / VLM / VLA / planner / operator / Python          │
├──────────────────────────────────────────────────────────┤
│ Semantic runtime                                         │
│ Skill / Intent / Capability / Robot State / World State  │
├──────────────────────────────────────────────────────────┤
│ Trusted execution                                        │
│ Authority / Safety / Policy / Control / Receipt / Episode│
├──────────────────────────────────────────────────────────┤
│ Platform adapters                                        │
│ HAL / simulation / ROS 2 / Zenoh / model and vendor SDKs │
├──────────────────────────────────────────────────────────┤
│ Linux / RT Linux / RTOS / MCU / certified safety systems │
└──────────────────────────────────────────────────────────┘
```

Dependencies point inward. Domain rules do not depend on transports, simulation
engines, model backends, or hardware vendors.

## Execution zones

### Asynchronous world

Agents, cloud services, configuration, OTA, telemetry, and user interfaces may
use an async runtime. Their latency and availability are not part of the robot's
minimum safe behavior.

### Soft-real-time world

Perception and learned policy inference have deadlines and explicit fallbacks.
They may allocate or call synchronous foreign libraries only outside the bounded
control loop and behind measured interfaces.

### Real-time island

Control, watchdog, final command guards, and actuator access use dedicated,
bounded execution. The island has no network dependency, no AI dependency, no
unbounded queues, and no synchronous cross-service RPC.

The runtime exposes deterministic supervisor state and tick contracts for this
island, including a maximum cadence and fail-closed overrun behavior. It does
not hide platform scheduling inside that contract: deployment code owns the
thread, clock reads, priority, affinity, and wake-up mechanism.

`MotionControlLoop` is the synchronous composition inside that platform-owned
thread. It consumes one HAL handle together with its orchestrator and supervisor,
runs the supervisor before normal phase work, and requires phase-matched
dispatch, observation, or verification on every healthy cycle. It does not
create a general scheduler or expose the device back to agent-facing code.

Rust and a dedicated thread improve control over execution but do not, by
themselves, make an ordinary Linux process hard real-time.

Model artifact load, validation, update, rollback, and unload run in a separate
deployment worker, never in the actuator-owning control loop. The portable
runtime provides a bounded two-slot owner—one active revision and one warm
rollback revision—with ready-before-cutover selection and an exclusive local
deployment-coordinator lease. It contains no artifact distributor, network
rollout service, device handle, or backend-specific type.

## State planes

State is split by semantics and timing rather than placed in one universal lock:

1. **Control state** is compact, bounded, coherent, and suitable for policy and
   control decisions.
2. **Semantic world state** is lower frequency, provenance-aware, and may be
   eventually consistent.
3. **Bulk sensor data** is stored in bounded buffers and referenced by handles.
4. **Task and authority state** tracks sessions, leases, permits, cancellation,
   and operating mode.

The proposed V0.4.2 contract makes those bulk references opaque,
generation-checked, and lease-bounded; payload bytes stay in an adapter-owned
fixed-capacity pool. See the [bounded bulk-data proposal](proposal-0.4.2-bounded-bulk-data-handles.md).

Every decision-relevant snapshot includes time, clock domain, version, source,
and validity. A stale value is not silently treated as current truth.

Snapshot validity is a half-open interval. A snapshot is fresh before its
`valid_until` deadline and stale exactly at or after that deadline. Freshness
checks reject mixed clock domains and check times that precede the observation.

## Workspace boundaries in Phase 0

### `kinetra-core`

Domain contracts, identifiers, time semantics, health, lifecycle, intents,
actions, decisions, permits, receipts, and errors. No async runtime or external
system dependency belongs here.

### `kinetra-runtime`

Execution orchestration, registries, state access, safety evaluation, policy
invocation, outcome verification, event production, episode recording, and
lifecycle coordination. The initial episode recorder uses fixed-capacity local
storage with explicit evidence-loss reporting; causal replay refuses incomplete
history and remains outside the device-authority path. The first motion
orchestrator owns the permit and legal stage transitions, injects only the core
`MotionDevice` HAL, and automatically emits the evidence stream. It contains no
simulator, hardware-vendor, transport, network, or async-runtime dependency.

### `kinetra-sim`

Simulated implementations of core device and clock contracts. The initial
`SimMobileBase` uses an explicit simulation clock, integrates framed planar
commands deterministically, and implements the same `MotionDevice` HAL intended
for hardware adapters. An in-process MuJoCo adapter was rejected at the V0.3.1
dependency gate because native fatal failures cannot be represented by the
reviewed wrappers as typed device errors. V0.4.1 therefore integrates MuJoCo
only behind the already-qualified supervised process boundary; it never leaks
into this crate or into domain APIs.

### `kinetra-onnx`

An outward CPU inference adapter for the typed core model contract. It owns the
native session, explicit CPU thread configuration, private schema conversion,
artifact digest verification, and known-answer validation. It depends inward
only on `kinetra-core`; no ONNX type crosses into core or runtime, and no device
handle crosses into the model worker.

### `kinetra-cli`

A thin executable entry point for inspection, demos, safety diagnostics, and
replay. Domain behavior remains in libraries.

### `kinetra-protocol`

The fixed, bounded V1 local-worker frame and committed Protobuf DTOs. It depends
only on core domain identities, performs explicit wire validation, and contains
no process, runtime, simulator, policy, authority, or device implementation.

### `kinetra-agent`

The public Agent-edge adapter. It depends inward on core, protocol, and the
semantic runtime, and owns only the translation between decoded Agent messages
and an already-authenticated `AgentSession`. A finite skill-route table binds
each public skill to its typed invocation family; a local evidence-source trait
supplies fresh capability evidence before admission. The adapter exposes only
public accepted/rejected/progress/receipt projections and keeps runtime handles,
permits, child ledgers, and device scope private. Authentication, encryption,
and socket ownership remain outside this crate.

### `kinetra-platform`

Private Unix-socket setup, pre-spawn identity generation, isolated child
configuration, exact handshake, bounded SPSC lane adapters, process monitoring,
loss evidence, and child reaping. It contains no simulator or motion HAL.

### `kinetra-worker`

A binary-only deterministic execution worker. Its named control thread owns the
typed Skill-to-receipt runtime and `SimMobileBase`; its protocol thread owns the
socket. Only bounded non-blocking lane operations cross between those owners.

### `kinetra-mujoco-worker` (excluded native workspace)

A binary-only macOS qualification leaf with its own Rust 1.95 lockfile. It
compiles the same bounded endpoint and control-owner implementation as the
deterministic worker, replacing only the private device/policy support module
with one fixed differential-drive MuJoCo 3.12.0 model. Preflight, model/data
allocation, all stepping, observation, and Stop settlement stay on the unique
control-owner thread. The root workspace excludes this package, and no root
crate depends on it.

The fixed bundle carries the exact signed `mujoco.framework` beside the worker
and uses only `@executable_path/../Frameworks`. A native panic, exit, or fatal
MuJoCo error is process loss at the parent, never a fabricated physical
receipt. The worker exposes no library target, generic model loader, MuJoCo
type, callback, raw FFI, or unsafe Rust.

An already-completed external model receipt can enter the existing runtime
selection contract before device dispatch. Eligibility, lineage, deadline,
intent safety, command safety, permit use, physical observation, verification,
and replay are tested against the real native device. Actual ONNX inference
remains outside the actuator-owner cycle and is not a V1 worker wire operation.

### `kinetra-supervisor`

A binary-only parent entry point linked only to core, protocol, and platform.
It cannot construct a runtime, simulator, model backend, or motion device.

## Future adapters and services

Additional model backends, ROS 2, Zenoh, shared memory, Python, C++, vendor
hardware, and multi-process daemons are introduced only behind adapters after
their contracts are validated. Kinetra APIs remain independent of each
adapter's native API.

The first semantic-runtime boundary is implemented under
[Proposal: 0.2 skill and capability spine](proposal-0.2-skills-capabilities.md).
The [0.2.1 bounded multi-intent plan](proposal-0.2.1-bounded-skill-plans.md)
is now implemented as an ordered, one-active-child coordinator. Parent
ownership never grants child capability authority: every child re-enters the
existing trusted path, and the next child remains blocked until trusted replay
proves safe physical settlement. Parent lease, deadline, cancellation,
progress, recovery, and terminal evidence are bounded and causally replayable.
Both semantic slices preserve the current crate graph and defer a generic platform crate until
a concrete deployment target creates a real dependency boundary.


### `kinetra-openai` — approved external model boundary

Approved 2026-10-04 in the real GPT autonomous simulation proposal. The adapter
may depend inward on core, protocol and agent only; only the supervisor composes
it. Its credential header, fixed provider endpoint, TLS/HTTP, provider JSON and
bounded continuation stay outside the control and Agent ownership boundaries.
Reqwest's blocking client contains an internal networking runtime; it is invoked
only from a dedicated ordinary non-control thread, never the control loop or an
async executor. Rustls is selected, default TLS features and redirects/retries
are disabled. Transitive third-party unsafe implementation is not claimed to be
absent; workspace-owned code continues to forbid unsafe.

Tool proposals are typed, allowlisted and bound to original public SDK state and
capability metadata. Local call identity/time budgets are supplied by the trusted
integration, not the model. Binding constructs an Agent request only; it does not
issue authority, prove current catalog/calibration/lease, dispatch or settle.
The persistent task owner/coordinator, full context assembler, task evidence and
real GPT acceptance remain separate implementation work under the approved
[stage A proposal](proposal-0.8-real-gpt-autonomous-simulation.md).
