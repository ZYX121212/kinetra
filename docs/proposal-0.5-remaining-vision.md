# Proposal: completing the remaining AI-native RobotOS design

Status: **implementation in progress; bounded local edge and lineage slices proven**  
Proposal date: 2026-09-04  
Depends on: V0.4.2 bounded bulk data, V0.4.0 supervised process boundary,
and the existing Skill -> Intent -> Authority -> Safety -> Policy -> Device
execution spine

## Decision requested

Approve the following design direction before adding more implementation:

1. make typed robot and world state the read model for skills, policies, and
   safety without introducing one global mutable cache;
2. make finite resource ownership and admission explicit before allowing
   parallel physical skills or competing model workloads;
3. expose a capability-limited agent edge whose public result is a skill
   receipt, never a device or actuator handle;
4. prove that the contracts generalize beyond planar motion with one bounded
   gripper vertical slice; and
5. define the production boundary for identity, deployment, hardware safety,
   observability, and long-running evidence.

This proposal is a design gate. It does not authorize a ROS 2 replacement, a
generic workflow engine, a universal tensor format, an unbounded state bus, or
any network dependency in the actuator-owning path.

## Product position after this proposal

The target remains:

```text
Agent / operator
        |
        v
Capability-limited edge
        |
        v
Skill invocation -> typed Intent
        |
        v
State + capability + resource admission
        |
        v
Authority -> Intent Safety -> Policy / Model
        |
        v
Command Safety -> Device owner -> Observation
        |
        v
Verification -> Receipt -> Episode / replay
```

The edge, state store, and resource arbiter are control-plane inputs. They may
be unavailable or stale; the runtime must still execute a bounded local stop
path for already admitted work.

## 1. State and World design

### 1.1 State planes

Kinetra will not expose a universal `topic -> cache` abstraction. State is
split into four bounded planes:

| Plane | Purpose | Writer | Reader contract |
|---|---|---|---|
| Control state | Compact values needed by policy and safety | one device or estimator owner per field | coherent snapshot with deadline |
| Robot state | Joint, base, battery, thermal, mode, contact summaries | named subsystem owners | typed field view plus provenance |
| World state | Objects, humans, obstacles, semantic map, task context | perception/semantic owners | eventually consistent, provenance-aware view |
| Bulk data | Images, point clouds, audio, tensors | adapter-owned bounded pool | opaque handle, lease, schema, digest |

`StateSnapshot<T>` remains the primitive. A state value is never considered
current without its `StateSourceId`, `StateVersion`, clocked observation time,
and half-open validity deadline.

### 1.2 Proposed domain contracts

The following are contracts, not a universal erased value container:

```text
StateFieldId                 typed identity for one logical field
StateSourceDescriptor        owner, revision, update period, capacity
RobotStateView               fixed set of typed control/robot fields
WorldEntityId                stable bounded semantic entity identity
WorldEntityRecord             class, pose/bounds, confidence, provenance
WorldStateView                bounded entity table plus scene revision
StateReadPolicy               required freshness and source constraints
StateReadOutcome              Fresh | Stale | Absent | Invalid | Conflict
```

`RobotStateView` and `WorldStateView` are immutable read views assembled from
fixed-capacity field/entity tables. They do not own a device, allocator, async
runtime, or bulk payload. A caller can ask for a coherent view at a requested
time, but cannot synchronously wait for a future observation.

State updates are accepted only when all of the following hold:

- source identity and field ownership match registration;
- version is strictly newer for that source/field;
- observation and validity times use the declared clock;
- payload is within the field's fixed byte bound;
- semantic validation succeeds before publication.

An update that fails validation is rejected with typed evidence and does not
replace the last good value. A stale field is distinct from an absent field;
neither is silently defaulted for safety decisions.

### 1.3 Runtime store

The first implementation should be a bounded `RobotStateStore` and
`WorldStateStore` in `kinetra-runtime`, backed by preallocated slots. The core
crate owns only the field/view contracts. A generic `Any`/reflection store is
not permitted on the control path.

The store API is deliberately synchronous and non-blocking:

```text
publish(field, snapshot) -> PublishOutcome
read_robot(policy, at) -> RobotStateView / StateReadError
read_world(policy, at) -> WorldStateView / StateReadError
latest_revision(source) -> StateVersion
```

Every accepted publication emits a compact episode event. Bulk publication
emits only descriptor/handle evidence; bytes stay in the bounded bulk pool.

### 1.4 State acceptance criteria

- two independent sources cannot overwrite one another's field;
- mixed clocks, regressed versions, invalid shape, and stale reads fail closed;
- a complete read view has a bounded maximum size and no heap growth;
- a model input records the exact state view revision and field lineage used;
  `ModelStateInput<8>` and `BoundModelStateInput` provide the bounded
  heterogeneous metadata/payload envelope without erasing typed values or
  copying bulk payloads;
- replay detects substituted state fields even when the final pose is equal.

## 2. Resource design

### 2.1 Ownership model

`Resource` is a finite owned capability, not a hint to a scheduler. Examples
include a motor bus, camera, force sensor, CPU budget, GPU/NPU execution slot,
memory pool, or a gripper actuator.

Proposed typed contracts:

```text
ResourceId
ResourceKind                 Actuator | Sensor | Compute | Memory | Bus
ResourceDescriptor           capacity, owner, share mode, safety class
ResourceRequest              execution, requirements, priority, deadline
ResourceLease                generation, owner, validity, bounded uses
ResourceDecision             Grant | Deny | PreemptForStop
ResourceLoss                 typed owner/process-loss evidence
```

The resource owner is explicit. A shared read-only sensor may have bounded
reader leases; an actuator or motor bus has exactly one writer. No lease grants
the holder a device handle. The runtime still injects only the narrow HAL
needed by the owning control loop.

### 2.2 Admission and conflict rules

The first arbiter is deterministic and bounded:

1. validate all requested resource identities and generations;
2. reject unknown, stale, or conflicting requests before authority evidence;
3. order eligible requests by explicit priority, then request timestamp, then
   typed execution identity;
4. grant only if every resource can be reserved for the declared interval;
5. bind the resulting `ResourceLease` into the execution permit and episode.

There is no implicit queue. A full admission table returns `Busy` without
reserving execution identity or authority. Physical preemption is allowed only
for the already-declared controlled-stop path; ordinary work is never silently
preempted or retried.

The local registry now supports fixed-array atomic bundle admission and
release. A bundle shares one execution, request instant, exclusive expiry, and
priority; duplicates or any individual conflict reject the complete bundle
without retaining a partial grant. Release validates every exact lease and its
owner before mutation, so invalid cleanup cannot free another execution's
resource. Cross-process arbitration and priority ordering across concurrent
requests remain separate deployment work.

### 2.3 Model resources

`ModelRuntimeRequirements` becomes admissible evidence rather than descriptive
metadata. A model may request bounded CPU threads, memory bytes, an execution
target, and an accelerator slot. The arbiter decides whether those resources
are available; it does not let a model backend self-schedule or evict another
owner.

Model unload, fallback, and rollback are lifecycle operations with their own
leases and receipts. A late or lost model cannot hold an actuator resource.

The local implementation now binds explicitly declared CPU-thread, RAM or VRAM
byte, and compute or accelerator execution-slot resources to each admitted
inference. Reservations cannot understate the descriptor's CPU or memory
ceilings, resource identities cannot be reused across roles, and registered
kinds must match their semantic roles. The local
arbiter grants every configured role as one fixed atomic bundle. Each lease
must match identity, generation, execution, minimum units, request-time
liveness, and the full inference deadline; rejection occurs before the backend
is called, and motion receipts retain the complete role-indexed lease set.
Private protocol `1.2` preserves `u64` resource quantities for byte-scale
memory. The local runtime now also owns model load, validated candidate update,
explicit unload, and warm rollback through one two-slot deployment manager.
Every lifecycle attempt is admitted through an exclusive compute coordinator,
uses monotonic transition times, and produces a causal bounded receipt;
candidate or resource failure leaves the selected revision unchanged.
Bounded journals now persist those receipts and reconstruct revision selection
with source-count, checksum, resource, and causal validation. Offline physical
Episode replay now attributes selected motion-model revisions to deployment
intervals. Incremental deployment streams now preserve per-operation receipts
and recover explicit incomplete prefixes after abrupt process exit. Unified
artifact correlation and deployment restart remain separate work. A bounded
platform recording worker now handles receipt handoff, overflow failure, and
file synchronization; enabling it in application bootstraps remains explicit.
Cross-process arbitration, durable heterogeneous receipts, fleet rollout, and
remote deployment recovery remain open.

### 2.4 Resource acceptance criteria

- resource exhaustion is observable and bounded;
- no parallel physical admission occurs without conflict evidence;
- lease loss closes admission and selects a declared local fallback;
- replay reconstructs resource generation, owner, interval, and release;
- a resource failure never fabricates a physical success receipt.

## 3. Agent-facing edge

### 3.1 Public surface

The edge exposes four capability-limited operations:

```text
get_capabilities() -> immutable CapabilitySnapshot
read_state(query) -> bounded Robot/World read view
invoke_skill(request) -> InvocationHandle
read_invocation(handle) -> progress | terminal SkillRunReceipt
```

The edge may be implemented first as a local Rust API, then as a Python SDK
and C ABI adapter. The public type set contains principals, sessions, skill
descriptors, typed invocation arguments, bounded progress, and receipts. It
contains no `Device`, `MotionDevice`, `ResourceLease`, `ExecutionPermit`, raw
pointer, transport object, or model backend handle.

The local implementation now has an `AgentSession` facade that fixes the
principal and session identity at construction, checks every invocation against
an exclusive `SessionLease`, and requires the invocation deadline to fit inside
that lease. Renewal is explicit and must strictly extend the same session. This
is the local contract that remote adapters must preserve. Its bounded
invocation ledger now accepts causally identified `SkillRunProgress` snapshots,
rejects version regression and same-version evidence substitution, and permits
settlement only after identity-checked progress or pending admission.

The local edge also now exposes a read-only `AgentStateSource` contract. Its
first bounded projections are planar robot kinematics (fresh pose and velocity
snapshots with exact two-field lineage), one fresh gripper telemetry snapshot
with field/source provenance, and an all-fresh semantic world scene (bounded
entities plus scene revision). A state request is session- and
half-open-lease-checked, and the returned projection must carry the exact
requested read instant. Sources cannot return a different query or timestamp,
and the edge never gives them a device, actuator, permit, or execution handle.
The first public state wire is now a deliberately narrow follow-up contract:
`StateRequest` selects `RobotKinematics`, `GripperState`, or `WorldScene`, while
`StateResponse` carries one bounded projection with explicit provenance and
freshness metadata. It is framed with the existing fixed runtime/generation
identity and sequence contract. This does not freeze a universal state bus:
heterogeneous field catalogs, bulk handles, shared-memory transport, and
remote authentication remain separate adapters. Deterministic lease and
request failures are projected as `StateRejected`; source faults remain local
typed errors rather than being presented as physical outcomes.

### 3.2 Invocation semantics

An invocation carries:

- `PrincipalId`, `SessionId`, correlation/causal ID, and client deadline;
- skill identity and immutable revision;
- typed arguments validated against the descriptor;
- requested orphan/cancellation behavior;
- an optional bounded state query and capability expectation.

The edge allocates no physical authority. The runtime derives execution and
intent identities only after capability, resource, authority, and freshness
checks pass. A second request received while the bounded admission slot is
occupied returns `Busy` without reserving identities.

The current local facade intentionally accepts one capability evidence item per
invocation and therefore rejects multi-capability skill descriptors. This is a
fail-closed MVP boundary; multi-capability admission requires a bounded,
identity-keyed evidence set so every declared requirement is checked before
authority allocation.

The first adapter crate, `kinetra-agent`, now bridges decoded versioned Agent
requests to this session. It requires an explicit finite skill-route table and
a local evidence source, verifies route kind and session identity, and returns
only accepted/rejected/progress/receipt projections. It does not own authentication or
transport sockets, and it never forwards runtime handles to the Agent side.

### 3.3 Schema and transport

The agent schema is versioned separately from the private worker protocol. A
canonical manifest includes ordered skill/capability descriptors, requirement
limits, supported argument revisions, and an overall digest. Unknown fields,
duplicate identities, stale revisions, and oversized payloads fail before
semantic admission.

Transport adapters may use a local socket, Python extension, ROS 2 bridge, or
Zenoh in later milestones. None may become a domain dependency or carry bulk
bytes through the actuator lane. Remote loss becomes a session/lease event;
the local runtime owns fallback and settlement.

The first bounded schema slice is implemented in
`proto/kinetra/agent/v1/agent.proto`: session open/acceptance/rejection, capability
projection, heartbeat renewal, typed Motion/Gripper invocation arguments, and
bounded accepted/rejected/progress/terminal envelopes. Its conversion layer
pins field presence, identifier width, nonce and scalar bounds, timestamp
windows, and the capability digest; invocation request correlation is bound
to the fixed frame header. The local adapter now wires monotonic progress/receipt
conversion and idempotent disconnect revocation: revocation closes new
admission and exports a bounded active-invocation set, while
cancellation/fallback and physical settlement remain exclusively in the
trusted executor. A reusable Agent frame codec now binds these DTOs to the
existing fixed runtime/generation header, sequence, and body-size contract
without adding a new serialization format; peer authentication and socket
ownership remain outside the codec. `LocalAgentService` now provides a
bounded local dispatch lifecycle on top of the codec, preserving correlation
IDs for admission and polling progress/receipts without owning transport or
actuator resources. `AgentIngressGuard` composes the codec with a bounded
generation-scoped nonce table so repeated session-open frames fail closed
before admission. This is still a local protocol foundation, not a network
server or SDK; authenticated transport wiring and deployment qualification
remain open.

### 3.4 Edge acceptance criteria

- an untrusted client can discover and invoke skills without obtaining device
  or actuator access;
- malformed, duplicated, replayed, or oversized requests fail closed;
- client disconnect cannot synchronously block the actuator owner;
- every accepted invocation has a bounded progress and terminal receipt;
- the same invocation schema works for local and remote adapters.

## 4. Second non-motion vertical slice: gripper

To prove that Kinetra is not a motion-specific framework, the next physical
slice should be a single-jaw or parallel-jaw gripper in simulation first.

### 4.1 Domain contracts

Add to `kinetra-core` only the narrow contracts needed by the slice:

```text
GripperIntent   Open | CloseToWidth | Hold
GripperAction   target width/force/velocity with bounded units
GripperDevice   dispatch + acknowledgement + observation
GripperObservation  width, force, velocity, contact, observed_at
```

`GripperDevice` follows the same single-writer rule as `MotionDevice`. The
device trait does not expose a vendor SDK or actuator handle to a skill.

### 4.2 Runtime path

The gripper path reuses authority, permits, state lineage, episode evidence,
and replay. It gets its own small policy and safety rules:

- maximum width, force, and closing velocity;
- contact/force limit and stale-observation interruption;
- a physically verified open or hold fallback;
- verification of final width, settled velocity, and bounded force.

Do not create a generic mega-orchestrator before this slice exists. First prove
the contracts with a focused `GripperExecutionOrchestrator`; then extract only
the shared admission/evidence machinery demonstrated by both slices.

### 4.3 Gripper acceptance criteria

- a skill proposes `GripperIntent` without a device handle;
- intent and command safety are independently re-evaluated;
- simulated close/open produces a verified receipt and causal replay;
- stale force/width state enters a physically observed fallback;
- motion and gripper executions cannot accidentally share actuator authority.

## 5. Production boundary

### 5.1 Identity and security

The runtime distinguishes `PrincipalId` (who asks), `SessionId` (which lease),
and `RuntimeGenerationId` (which process generation). An edge adapter must
authenticate the principal and bind each request to a fresh session or a
renewed lease. Authentication and authorization happen before semantic
admission; cryptography, certificate stores, and network clients stay outside
`kinetra-core` and outside the actuator loop.

Replay protection uses generation-scoped nonces or monotonic request sequence
values. A process restart invalidates all prior sessions, permits, resource
leases, and model results.

### 5.2 Deployment and hardware safety

The platform boundary owns thread creation, clock reads, priority, affinity,
wake-up, process limits, and child reaping. Kinetra documents these as
deployment obligations; ordinary Linux is not claimed to be hard real-time.

Hardware adapters must provide an explicit physical safety contract for the
declared fallback: E-stop input, hold position, safe stand, torque off, or
operator takeover. Software never claims to replace certified safety PLCs,
drive limits, mechanical stops, or emergency-stop hardware.

### 5.3 Evidence and operations

Production deployments add bounded exporters for health, event windows,
replay bundles, resource pressure, and process-loss diagnostics. Export failure
must not block control; local bounded evidence remains authoritative. Long-run
qualification must cover restart, brownout/transport loss, sensor staleness,
model rollback, resource exhaustion, and repeated fallback cycles.

## 6. Implementation sequence and gates

### Gate A — semantic state (V0.5 design-to-code)

- implement bounded robot/world state views and publication rules;
- bind model and policy inputs to exact state-view lineage;
- add read-only local edge API and canonical discovery manifest;
- no remote transport or ROS dependency yet.

Current evidence: fixed-field state views, metadata-only Episode publication
evidence, bounded semantic world-entity records/catalog, validated bounded
multi-field state context binding for policy outputs, `ModelStateInput<8>` /
`BoundModelStateInput` metadata-payload envelopes, a ready/health/deadline-
gated heterogeneous model runner, transport-neutral bounded model request /
result evidence, and atomic fixed-size world perception-frame commits,
one-field motion model lineage binding, and a bounded local
Agent edge for typed Motion/Gripper skill invocations are implemented.
The local Agent edge now additionally provides the lease-checked,
transport-neutral `RobotKinematics` / `GripperState` / `WorldScene` read
projections with exact freshness and lineage validation. The bounded public `StateRequest` /
`StateResponse` / `StateRejected` schema and fixed frame kinds are implemented
and tested; a remote transport, authentication, heterogeneous fields, and
bulk-data references remain open.
The private worker edge now publishes and verifies a bounded canonical wire
manifest; `WorkerSession::capability_manifest()` exposes only the validated
semantic descriptors. The versioned public Agent schema now covers bounded
session open/acceptance/rejection, capability projection, heartbeat renewal, and typed
Motion/Gripper invocation envelopes. The local adapter now validates and
projects accepted, monotonic progress, terminal receipts, and idempotent
disconnect revocation while keeping internal child ledgers private. A stable
public remote edge transport, authentication, and Python/C ABI remain open.
The ONNX adapter now
supplies a bounded tensor payload contract bound to exact state lineage and a
fixed-shape state backend; metadata-only heterogeneous model request/result
events are part of the bounded Episode stream and causal replay. Broader
state-model schemas and remote edge failure evidence remain open.

### Gate B — non-motion parity (V0.5)

- implement simulated gripper contracts and one skill;
- prove safety, fallback, verification, receipt, and replay;
- extract shared execution machinery only after parity evidence.

### Gate C — resources (V0.6)

- implement deterministic resource registry and leases;
- bind resource leases to permits and model eligibility;
- prove bounded conflict, loss, cleanup, and replay behavior.

### Gate D — edge adapters and hardware (V0.6/V0.7)

- publish Python SDK and C ABI from the agent-edge contract;
- qualify one real hardware adapter and hardware E-stop path;
- add long-running evidence and deployment manifests.

### Gate E — ecosystem integration (after the above)

- add ROS 2 state/event and skill bridge;
- add Zenoh/SHM adapters behind the already-qualified bulk contract;
- add remote security, observability, and migration policy.

## Non-goals reaffirmed

- no Linux/RTOS replacement;
- no generic pub/sub or workflow engine;
- no unconstrained state cache or unbounded queue;
- no device access from agents, models, or skills;
- no parallel physical execution before resource ownership is proven;
- no claim of functional-safety certification from this software design alone.
