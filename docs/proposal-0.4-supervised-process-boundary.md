# V0.4 supervised process boundary proposal

Status: **approved on 2026-09-02 after reverse failure review**

## Decision

V0.4 introduces one local, versioned, supervised process boundary without
turning Kinetra into a distributed message graph. The boundary exists to keep
foreign runtimes and their fatal failures outside the long-lived supervisor
process while preserving the trusted execution spine inside the worker that
owns the device.

The milestone is split into evidence-complete releases:

```text
0.4.0  clock-instance identity + versioned local control protocol
       + supervised deterministic execution worker

0.4.1  process-isolated MuJoCo execution worker
       + cross-worker trusted-path parity
```

Bounded bulk-payload handles and Python/C++ SDKs remain separate V0.4.x
proposals. They are not prerequisites for the first process-isolated simulator
and are not authorized by this document.

## Why this is next

The V0.3.1 dependency gate established that the reviewed MuJoCo wrappers do not
turn every fatal native step failure into a recoverable Rust error. MuJoCo can
therefore terminate whichever process calls it. Input validation reduces that
risk but cannot provide the missing containment guarantee.

The process boundary also answers broader questions already present in the
Kinetra vision:

- which runtime instance and generation owned an execution;
- how a caller discovers and invokes a Skill without receiving internal
  authority or device objects;
- how process exit, protocol loss, evidence loss, and heartbeat expiry differ;
- how old messages are prevented from entering a restarted runtime;
- how incomplete evidence is reported without inventing a safe physical
  outcome;
- how a foreign runtime can fail without terminating the parent supervisor.

## Critical placement decision

The parent process must not host `MotionControlLoop` and call a child as a
synchronous remote `MotionDevice`:

```text
rejected:

parent control loop -> blocking IPC -> child physics/device
```

That would make the actuator path wait for another service and violate the
control-path invariant even if the IPC were local and fast.

Instead, the complete trusted execution loop and its device live together in
one worker:

```text
parent supervisor / agent edge
        |
        | bounded control protocol
        | Skill invocation / heartbeat / cancellation
        v
+--------------------------------------------------------+
| execution worker                                      |
|                                                        |
| protocol ingress -> bounded non-blocking mailbox       |
|                         |                              |
| Skill -> Intent -> Authority -> Intent Safety -> Policy|
|       -> Command Safety -> local MotionDevice          |
|       -> Verification -> Receipt                       |
|                         |                              |
| local recorder -> bounded evidence mailbox -> egress   |
+--------------------------------------------------------+
```

The worker creates every `InvocationId`, `IntentId`, `ExecutionId`, permit,
dispatch token, and device acknowledgement locally. No serialized message can
contain a permit, `DispatchableAction`, safety-approved action, device handle,
model handle, or actuator handle.

V0.4.0 uses one immutable worker-local `LocalAuthorityProfile` for the
simulation demonstration. The worker issues the connection's `SessionId` only
after handshake and evaluates the requested principal/capability/device scope
against that profile. The parent may carry identity and request data but cannot
construct or serialize an `AuthorityDecision`.

Optional ONNX inference also remains inside the worker process but outside the
actuator-owning control loop. It must finish and produce the existing validated
model receipt before motion admission; a stalled model can prevent readiness or
admission but cannot make an active control cycle wait for inference.

## Explicitly rejected alternatives

| Alternative | Reason rejected |
|---|---|
| Link MuJoCo into the supervisor process | A native fatal error can terminate the long-lived control plane |
| Parent-side control loop with a blocking remote HAL | Synchronously waits for another service in the control path |
| Parent-side control loop with a pre-acknowledging proxy HAL | Fabricates device acceptance before the device has accepted the action |
| Global MuJoCo error callback | Process-global interference and no safe returning error contract |
| Custom Rust FFI or `longjmp` recovery shim | Requires a new unsafe/native trust case forbidden by the current contract |
| gRPC, DDS, ROS 2, or Zenoh for the first local edge | Adds network/discovery/runtime semantics unrelated to crash containment |
| Opaque JSON command payloads | Weakens typed intent validation and schema evolution |
| Automatic transparent worker restart | Risks replaying stale authority or implying continuity across lost state |

## V0.4.0 scope

V0.4.0 proves the process contract with the existing deterministic
`SimMobileBase`. It does not add MuJoCo yet.

### 1. Clock-instance identity

The current `ClockDomain` enum distinguishes clock kinds but not clock
instances. Two processes can both claim `Monotonic`, and two simulators can
both claim `Simulation`, even when their epochs and progression are unrelated.
That is insufficient once evidence crosses a process boundary.

V0.4.0 makes clock identity explicit:

```text
ClockDomain = ClockKind + ClockId

ClockKind:
  Monotonic
  Realtime
  Simulation
  External
```

`Timestamp` continues to carry nanoseconds plus the complete domain. Time can
be compared only when both kind and identity match. `ClockId` becomes a stable
128-bit identity rather than a deployment-local integer.

This is an intentional pre-1.0 breaking migration and is the reason for the
`0.4.0` minor version. Existing constructors and tests are migrated explicitly;
there is no implicit default clock identifier.

The parent stamps process lifecycle and frame receipt with its own monotonic
clock. Worker-originated event time remains in the worker's declared clock.
The parent never estimates an offset and never rewrites a child timestamp to
make independent clocks appear comparable.

### 2. Runtime and generation identity

`kinetra-core` adds:

- `RuntimeId`: stable, non-zero 128-bit identity of one configured Kinetra
  runtime role;
- `RuntimeGenerationId`: opaque, non-zero 128-bit identity freshly sampled
  before every spawn.

Generation is part of every frame header. It is equality-only identity, not an
ordered counter. A counter that lives only in the parent could be reused after
the parent itself restarts; an opaque fresh identity avoids claiming an order
that the system did not persist. A message from any other generation is
rejected before body allocation or semantic admission, even if its request
identifiers are otherwise valid.

Existing domain identifiers such as `InvocationId`, `ExecutionId`, `SessionId`,
and `EventId` are unique within one runtime generation; they are not silently
promoted to globally unique process-spanning values. The worker initializes
checked, generation-local ID allocators before `Ready`, then performs only
bounded counter advancement on the control path. Counter exhaustion closes
admission before reuse. Parent-side evidence always retains the compound
provenance `(RuntimeId, RuntimeGenerationId, typed event/receipt)`, and replay
never joins two generations using an inner identifier alone.

Before spawn, the supervisor side of `kinetra-platform` obtains the generation
ID, parent clock ID, and a 256-bit handshake challenge from the operating-system
random source. The worker obtains its own clock IDs before it constructs the
runtime or device. Supervisor entropy failure is a typed pre-spawn failure;
worker entropy failure is a typed pre-ready failure followed by reaping. An
all-zero value is rejected, and neither side falls back to a timestamp or PID.
Tests inject a deterministic identity source; production cannot select it.

Process identifiers are diagnostic OS data, not stable Kinetra identity. A PID
is never used for authority, replay, deduplication, or clock identity.

### 3. Versioned binary control protocol

The first wire schema uses binary Protocol Buffers. It is an adapter schema,
not a serialization derive added to domain types. `kinetra-core` remains free
of Protobuf, Serde, transport, and generated-code dependencies.

The protocol contains only:

```text
parent -> worker
  Hello
  DiscoveryRequest
  MoveToSkillInvocation
  SessionHeartbeat
  CancellationRequest
  EvidenceAck
  GracefulShutdown

worker -> parent
  HelloAccepted / HelloRejected
  DiscoverySnapshot
  InvocationAccepted / InvocationRejected
  ExecutionEventBatch
  WorkerHeartbeat
  WorkerDraining
```

The first invocation payload is the existing typed MoveTo request. There is no
`Any`, generic key/value map, embedded JSON, arbitrary command name, or raw
bytes escape hatch.

Every currently public execution-event payload that the worker can emit has an
explicit Protobuf representation. Conversions validate required presence,
identifier width, enum values, finite numbers, clock identity, frame identity,
list bounds, and causal construction rules before producing a domain value.
Debug strings are never treated as replay evidence.

### 4. Framing and limits

Protobuf does not define stream framing. It also applies last-one-wins semantics
when an encoded message repeats an `optional` field or carries multiple members
of one `oneof`. Therefore Kinetra does not use a Protobuf envelope for
safety-critical routing metadata.

Each socket frame instead uses one fixed 80-byte, big-endian Kinetra header
followed by exactly one concrete Protobuf body:

```text
offset  size  field
0       4     magic = "KTR4"
4       2     header version
6       2     header length = 80
8       2     protocol major
10      2     protocol minor
12      2     typed message kind
14      2     flags; all zero in V0.4.0
16      16    RuntimeId
32      16    RuntimeGenerationId
48      16    CorrelationId
64      8     ProtocolSequence
72      4     body length
76      4     reserved; all zero
80      N     concrete Protobuf body
```

The initial maximum body is 64 KiB; the total frame is at most 64 KiB plus the
fixed header. A reader fills a preallocated header array and validates magic,
header version/length, protocol version, known message kind, zero flags and
reserved bytes, non-zero identities, expected runtime/generation, non-zero
strictly consecutive sequence, non-zero correlation, and body length before it
reads or decodes the body. The body buffer is allocated once per I/O thread and
reused. Encoder code computes encoded body size first and refuses output above
the same limit.

Every message kind maps to exactly one generated body type; a body is never
selected by an in-body `oneof`, string, or dynamic type URL. The original
V0.4.0 protocol was exactly version 1.0 and performed no implicit downgrade.
Private protocol minor 1 is the first reviewed additive evolution: it
preserves resource-lease provenance in action evidence and defines typed
gripper Open/CloseToWidth/Hold requests, observations, and verification
receipts for the next supervised actuator path. A peer that cannot preserve
these fields must reject the exact version. A future version negotiation
mechanism requires its own reviewed bootstrap contract.

Within each concrete Proto3 body, scalars whose absence differs from a default
use explicit `optional` presence. Every enum has a zero `*_UNSPECIFIED` value
that domain conversion rejects. Repeated fields have explicit per-field count
and encoded-size limits. Unknown additive fields may be ignored for compatible
minor evolution, but unknown enum values that affect behavior are rejected.

Any header mismatch, absent required body field, unknown message kind or
security-relevant enum, duplicate or skipped sequence, oversized, truncated,
malformed, or trailing malformed body bytes closes the connection and makes the
generation unhealthy. Deleted Protobuf field numbers, names, enum numbers, and
enum names remain reserved. Protobuf bytes are never used as a canonical hash
or identity.

### 5. Local transport

V0.4.0 launches an exact executable path with `std::process::Command`. Each
generation communicates over one private Unix Domain Socket stream created by
the parent before spawn. The socket lives in a parent-owned runtime directory
with mode `0700`; the socket is restricted to mode `0600`, accepts one
connection, and is unlinked after the generation completes its handshake.

The runtime directory name contains only a short random generation component
and is created once with `DirBuilderExt::mode(0o700)`; Kinetra does not change
the process-global umask. An existing path is a collision error, not something
to delete or reuse. A platform-specific `SocketPath` constructor validates the
fully resolved byte length before bind so Linux/macOS path limits cannot become
a late or silently truncated address.

After a spawn failure or after the child is reaped, the parent removes only the
exact socket and empty runtime directory it created for that generation. A
cleanup failure is bounded diagnostic evidence and never changes the observed
process outcome. A new supervisor does not glob-delete, adopt, or reuse stale
runtime directories left by a crashed predecessor.

The control protocol deliberately does not use child stdout. MuJoCo and other
native libraries may print warnings or fatal diagnostics there, which would
corrupt a framed protocol stream. Child stdin is always null. Control-qualified
workers also send stdout and stderr to null so a native log write cannot wait on
a terminal, pipe reader, telemetry sink, or unbounded capture buffer.

A separate `BoundedDiagnosticCapture` mode is permitted only for explicitly
non-control development and qualification runs. It uses dedicated drain
threads, a fixed byte budget per stream, and saturating truncation counters; it
is declared in the handshake and is never parsed as domain evidence. Inherited
or unbounded stdout/stderr modes are forbidden.

The parent:

- never invokes a shell;
- canonicalizes and uses an absolute executable path before setting the child
  working directory;
- clears inherited environment variables and passes an explicit allowlist;
- sets an explicit working directory;
- passes the exact socket path plus expected runtime/generation identity as
  non-secret typed arguments, but no privileged Kinetra object;
- selects null or explicitly bounded diagnostic output before spawn;
- permits no descendant-process spawning from the worker;
- keeps the OS `Child` handle private to one monitor/reaper thread until it has
  observed and reaped termination.

Rust's `Child` type does not wait in `Drop`. Consequently, no public object owns
or exposes it directly. Dropping the public `WorkerSession` closes its bounded
supervision channel; the internal monitor thread then requests graceful drain,
closes the protocol at its deadline, uses `Child::kill` only after that deadline,
and calls `wait`. An explicit `shutdown(self)` joins the monitor and returns the
final process/loss evidence. If a kill or wait operation itself fails, the
monitor retains ownership, reports `SupervisionIndeterminate`, and continues
bounded-rate observation instead of discarding the handle.

The monitor keeps `Child` outside the `catch_unwind` boundary around fallible
supervision logic. An injected monitor panic therefore becomes an internal
supervision failure while the outer guard still owns, terminates, and waits for
the child. A panic or unexpected return from any worker-critical control/I/O
thread fails the generation; the worker main thread may not continue advertising
health after losing its actuator owner or protocol endpoint. If the entire
supervisor process aborts, the separate parent-loss contract applies instead
and no parent receipt is invented.

There is no TCP/UDP port, public or persistent listener, service discovery,
remote connection, or network authentication in this slice. Agent/network
ingress remains outside this private parent-to-worker channel. The first
implementation supports Linux and macOS; a non-Unix platform returns an
explicit unsupported-platform error until a separately reviewed named-pipe
adapter exists.

The random challenge detects stale or miswired generations; it is not presented
as a cryptographic credential. Directory permissions and the same-user
deployment boundary protect the local endpoint. V0.4.0 is fault containment
for trusted worker code, not a hostile-code sandbox: it does not defend against
a malicious same-user process, executable replacement, resource exhaustion, or
kernel failure.

### 6. Bounded mailboxes

Blocking socket I/O occurs only on platform-owned I/O threads. It never runs on
the worker's actuator-owning control thread.

The child endpoint has separate preallocated SPSC lanes:

- critical lifecycle lane: cancellation and graceful shutdown; producer
  abandonment represents parent/protocol loss;
- lease lane: session heartbeat only;
- discovery lane: exactly one pre-ready capability-snapshot request;
- invocation lane: typed Skill requests;
- evidence-credit lane: validated cumulative parent acknowledgements to the
  egress owner;
- evidence-status lane: bounded egress health/credit snapshots back to the
  control owner;
- evidence lane: recorded events and receipts from control to egress.

These lanes intentionally do not form one combined FIFO. Every control cycle
checks critical-lane abandonment, local emergency state, and at most the
compiled per-cycle number of critical messages before lease and invocation
work. Heartbeat or evidence traffic therefore cannot queue ahead of
cancellation/parent loss, and draining a busy lane cannot make one control cycle
unbounded. Ingress stamps a heartbeat with worker-local receipt time; delayed
processing never rewrites that time or revives an expired lease.

V0.4.0 permits exactly one pending invocation per worker and one parent-side
outstanding invocation correlation. A parent may send session heartbeat or
cancellation only after receiving `InvocationAccepted`; an earlier message is a
protocol-state error and cannot be saved to affect a later invocation. Graceful
shutdown or parent loss invalidates the one not-yet-accepted invocation as
`Draining` without allocating invocation, intent, execution, authority, or
permit identity.

`rtrb 0.4.0` is the selected dependency candidate because its public SPSC API
allocates fixed capacity at construction and provides lock-free, wait-free
`push`/`pop` operations. Version 0.4.0 is required; earlier releases had a
documented synchronization regression with newer Rust compilers.

The dependency still requires a source, license, unsafe-implementation, and
loom/concurrency review before it is added. Kinetra code itself contains no
unsafe queue implementation.

Full invocation capacity returns a typed busy rejection before any invocation
identity or authority is reserved. Overflow or abandonment of the critical,
lease, or evidence-credit ingress lanes is a connection-loss
condition; dropping the critical producer is the non-blocking fallback signal
when even a lifecycle notification cannot be queued. Failure to publish a
bounded evidence-status update makes recording degraded and closes admission.
The control loop checks abandonment once per cycle and immediately stops
admission and enters its local controlled-stop path.

The evidence lane uses an explicit capacity budget rather than filling every
slot with ordinary progress:

```text
total evidence capacity
  = normal-progress watermark
  + maximum one-cycle event burst
  + maximum controlled-stop/terminal burst
  + one recording-degraded marker
```

Crossing the normal-progress watermark stops new admission and initiates a
controlled stop while the reserved tail is still empty. The worker may use the
reserve only for the already-active cycle, safety/fallback evidence, and
terminal settlement. Reaching the impossible-to-record state is a local
recording failure, ends further device dispatch, and makes the stream
incomplete; no old evidence is silently overwritten in the transport lane.

The egress thread tracks the next expected local `EventSequence`. If the
existing bounded runtime recorder reports that an unsent event was overwritten,
the stream becomes explicitly incomplete even when the socket later recovers.

Socket-write success is not evidence retention. Every `ExecutionEventBatch`
therefore remains charged against the worker's fixed evidence window until the
parent returns a cumulative `EvidenceAck` for its contiguous final event
sequence. The parent sends that acknowledgement only after validating and
copying the batch into its own preallocated generation store. An acknowledgement
that skips, regresses, exceeds a sent sequence, names another episode, or comes
from another generation is a protocol failure. There is no retransmission after
connection loss; unacknowledged evidence makes the generation incomplete.

The handshake binds a non-zero `GenerationInvocationBudget` and the per-
invocation event capacity. Their checked product must fit the parent's
preallocated store and the compiled maximum before spawn. `InvocationAccepted`
consumes one unit; the worker drains after the budget reaches zero. This makes a
generation finite and lets both sides prove the maximum evidence footprint
without an unbounded journal. Failure to retain/acknowledge a complete stream
crosses the worker watermark, closes admission, and activates the reserved
controlled-stop tail.

Even after an execution becomes locally terminal, the worker accepts no next
invocation until the parent has acknowledged that episode's terminal event and
all preceding events. Thus only one episode consumes the worker evidence window
at a time, while the parent store remains bounded by the full generation budget.

#### Control scheduling

One named worker thread owns `MotionControlLoop` and the local `MotionDevice`
for their complete lifetimes. It advances against a validated fixed period and
one worker-local monotonic clock. The next target instant advances from the
previous target rather than from wake-up time so scheduler delay cannot silently
stretch the cadence; the existing supervisor contract records and handles an
overrun. Each cycle performs only the configured compile-time maxima of queue
work before the required safety/control operation.

V0.4.0 uses ordinary Rust/OS threads and makes a soft-real-time claim only. It
does not promise CPU isolation, affinity, elevated scheduling priority, bounded
kernel wake-up latency, or hard-real-time execution. Those platform controls
require measurements and a later qualification gate; their absence cannot
disable watchdog/cadence failure handling.

### 7. Protocol generation

The selected Rust codec candidate is exactly pinned `prost =0.14.4`, whose
declared MSRV is Rust 1.85 and license is Apache-2.0. `prost-build 0.14.4` is a
development/code-generation dependency only.

Normal Cargo builds do not run `protoc` and do not download tools. Generated
Rust is committed beside the `.proto` source. An explicit regeneration command
uses pinned `protoc 35.1` from a separately verified developer tool path and
writes into a temporary directory; the provisioning note records the upstream
archive digest for each supported host. CI compares generated output
byte-for-byte with the committed file. A separate schema digest check makes a
changed `.proto` with stale generated code fail immediately.

This keeps ordinary `cargo build` reproducible on Rust 1.85 without requiring a
system Protobuf compiler while preserving a language-neutral schema for future
Python and C++ SDKs.

## Worker handshake and lifecycle

One generation follows this state machine:

```text
Configured
    -> Spawning
    -> Handshaking
    -> Ready
    -> Draining
    -> Exited

Spawning / Handshaking / Ready / Draining
    -> Failed
    -> Terminating
    -> Exited
```

The parent obtains fresh generation, parent-clock, and challenge identities
before spawn. After the one socket connection is accepted, parent `Hello` binds
the challenge, exact protocol version, expected runtime/generation, worker role,
and configuration digest. `HelloAccepted` must echo the challenge and declare
the exact build, role, worker clocks, worker-issued session identity, protocol,
queue limits, diagnostic mode, and capability-snapshot digest. The parent then
sends exactly one `DiscoveryRequest`; the worker returns the matching typed
`DiscoverySnapshot`, and the parent verifies that its digest exactly matches
both the handshake declaration and the independently configured expected
capability manifest. A worker cannot establish its own trust anchor merely by
repeating the same unexpected digest twice. Only after that discovery barrier
does the generation become `Ready` and the parent unlink the socket path.

Neither side treats a Protobuf serialization as the configuration/capability
digest input. Each digest is SHA-256 over an explicitly versioned canonical byte
manifest whose field order and encoding are part of that manifest's contract.
The V1 capability manifest independently hashes at most 64 capability
descriptors, 64 skill descriptors, and 16 requirements per skill. It
canonicalizes descriptor order and binds capability/device identities,
required lifecycle and operating mode, configuration requirement, skill
identity and revision, cancellation support, and required capability IDs.
Duplicate identities, unknown dependencies, and over-limit collections fail
before a digest is produced.

During `Handshaking`, the worker accepts exactly one `DiscoveryRequest` and no
invocation, heartbeat, or cancellation. A duplicate request, mismatched or
missing snapshot, handshake timeout, mismatched challenge, wrong
role/build/runtime/generation, unsupported exact protocol, or early EOF fails
the generation. A failed first connection cannot retry the same generation.

Lifecycle state and health are distinct: a responsive worker can be `Ready`
but degraded because evidence egress is near capacity; a process can exist but
remain non-ready because handshake validation failed.

## Heartbeats, cancellation, and parent loss

Two liveness contracts remain separate:

1. `WorkerHeartbeat` lets the parent detect a stalled worker process or broken
   protocol endpoint.
2. `SessionHeartbeat` enters the worker's existing execution watchdog and
   protects an active physical/simulated execution lease.

Receiving bytes is not proof of a healthy control cycle. Worker heartbeat is
produced only after the local runtime scheduler has completed its required
health checkpoint. Invalid messages do not refresh either deadline.

If the parent socket closes, protocol validation fails, or the lifecycle
producer is abandoned, the worker detects that condition without waiting for a
new frame. On the next bounded control cycle it stops admitting requests and
enters `ParentLost` draining. An idle worker exits immediately. A potentially
moving local execution immediately enters the same trusted controlled-stop path
used by its session watchdog; it does not wait for the ordinary heartbeat lease
to expire first.

After verified settlement, the worker exits. If settlement cannot complete by
the configured exclusive parent-loss drain deadline, the worker records the
local failure when capacity remains and exits without claiming a verified stop.
This forced-exit rule is qualified only for simulation. A future physical worker
is inadmissible unless its independent hardware process-loss contract makes that
bounded exit safe. The worker may not spawn descendant processes that could
outlive this socket/ownership contract.

An emergency stop remains a local hardware/supervisory input, never an IPC
message.

At the exact exclusive heartbeat deadline, the lease is expired. A late
heartbeat cannot revive it.

## Process loss and evidence semantics

When the supervisor remains alive, it records a bounded `WorkerLossReceipt`
containing:

- runtime identity and generation;
- parent-observed loss time and parent clock;
- exit classification: clean, exit code, signal/abnormal, protocol failure,
  heartbeat timeout, graceful-shutdown timeout, forced termination, or
  supervision-indeterminate;
- last accepted inbound and outbound protocol sequence;
- last completely received frame kind and correlation identity;
- last completely received event sequence;
- last cumulatively retained/acknowledged event sequence;
- the one active execution identity, when known;
- whether the worker event stream was already complete before loss;
- whether OS termination was observed and the child was reaped;
- bounded diagnostic truncation counts when development capture was enabled.

This receipt does **not** claim that an action stopped, that a terminal receipt
existed inside the child, or that the final simulated/physical state is known.
If the trusted event stream did not already prove terminal settlement, replay
returns `EvidenceInterruptedByWorkerLoss` rather than manufacturing an
`ExecutionTerminalReceipt`.

The parent and child evidence streams retain their own clocks and sequences.
Parent receive time links the streams but does not impose a fabricated total
order between incomparable clocks.

If the supervisor process itself dies, it cannot create a trustworthy
post-mortem parent receipt. The worker still follows its local `ParentLost`
contract, but V0.4.0 makes no durability claim for evidence that existed only in
either process. Durable journals and crash-recovery reconciliation require a
separate proposal. A replacement supervisor always treats the prior physical or
simulated outcome as unknown rather than inferring safety from the missing
process.

## Restart contract

V0.4.0 has no transparent automatic retry. An explicit restart:

- is allowed only after the previous child has exited and been reaped;
- creates a new random `RuntimeGenerationId`, challenge, protocol sequences,
  clock identities, session, invocation, intent, execution, authority, and
  permit state;
- never resends an in-flight invocation automatically;
- never reuses a previous simulation world while claiming continuity;
- retains the previous generation's loss evidence.

Generation identity is never compared with greater-than/less-than and does not
depend on a parent-local counter surviving a crash. The parent may expose a
bounded restart-attempt count as diagnostics, but it has no authority meaning.

The first implementation permits at most one configured restart in a test/demo
supervisor. General restart budgets, backoff, fleets, rolling update, and
resource placement remain later work.

## Real-hardware boundary

V0.4.0 and V0.4.1 are qualified only for simulated devices. They do not prove
that killing a process stops a physical actuator.

A future hardware worker must present an admission-time process-loss contract,
such as a drive watchdog, safety PLC, motor-bus timeout, or independently owned
hardware stop channel. If process death can leave the last command active, the
runtime must reject motion admission. Parent-side process supervision does not
replace certified or lower-level safety.

## Proposed crate graph

The current graph remains:

```text
kinetra-core <- kinetra-runtime
kinetra-core <- kinetra-sim
kinetra-core <- kinetra-onnx
core + runtime + sim + onnx <- kinetra-cli
```

V0.4.0 proposes four real boundaries:

```text
kinetra-core <- kinetra-protocol
kinetra-core + kinetra-protocol <- kinetra-platform
kinetra-core + kinetra-runtime + kinetra-sim + kinetra-onnx
             + kinetra-protocol + kinetra-platform <- kinetra-worker

kinetra-core + kinetra-protocol + kinetra-platform <- kinetra-supervisor
```

- `kinetra-protocol` owns the versioned wire DTOs, framing codec, and explicit
  domain conversion. It contains no process spawning, device, policy, or
  authority implementation.
- `kinetra-platform` owns local process configuration, I/O threads, handshake,
  lifecycle supervision, bounded worker-loss evidence, and child reaping. It
  contains no simulator or device implementation.
- `kinetra-worker` is a thin executable entrypoint that composes the existing
  runtime, `SimMobileBase`, and optional reviewed ONNX backend with the platform
  worker endpoint. It exposes no library API and never runs in the supervisor
  process.
- `kinetra-supervisor` is a thin executable entrypoint for the parent side. It
  links no runtime, simulator, ONNX/native model backend, or device crate. The
  existing `kinetra-cli` remains a local demo binary and is not relabeled as the
  isolated supervisor merely because it can spawn a process.

V0.4.1 then proposes one additional binary-only package:

```text
kinetra-core + kinetra-runtime + kinetra-onnx
             + kinetra-protocol + kinetra-platform
             + mujoco-rs/native MuJoCo <- kinetra-mujoco-worker
```

There is deliberately no reusable in-process `kinetra-mujoco` library crate.
The package exposes only an executable so normal Kinetra crates cannot
accidentally construct the fatal native adapter in the supervisor process.

## Proposed repository structure

Approval of this proposal authorizes the following new boundaries for V0.4.0:

```text
crates/kinetra-protocol/
  proto/kinetra/control/v1/control.proto
  src/lib.rs
  src/header.rs
  src/framing.rs
  src/wire.rs                 committed generated DTOs
  src/conversion.rs
  examples/generate.rs
  tests/protocol_contract.rs

crates/kinetra-platform/
  src/lib.rs
  src/process.rs
  src/process/config.rs
  src/process/diagnostics.rs
  src/process/evidence.rs
  src/process/endpoint.rs
  src/process/identity.rs
  src/process/state.rs
  src/process/supervisor.rs
  tests/process_failure.rs

crates/kinetra-worker/
  src/main.rs
  src/app.rs
  tests/supervised_sim.rs

crates/kinetra-supervisor/
  src/main.rs
  src/app.rs
  tests/supervisor_contract.rs
```

V0.4.1 requires a second approval checkpoint before creating:

```text
crates/kinetra-mujoco-worker/
  resources/differential_drive.xml
  src/main.rs
  src/app.rs
  src/device.rs
  src/mapping.rs
  src/simulation_time.rs
  tests/native_worker.rs
```

File boundaries may be adjusted during implementation when line count and
responsibility justify it, but crate responsibilities and dependency direction
may not change without another decision.

## Dependency gate

Dependencies must be added with `cargo add`, exact Kinetra metadata, default
features reviewed, and licenses recorded.

V0.4.0 candidates:

| Dependency | Intended use | Initial finding | Required gate |
|---|---|---|---|
| `prost =0.14.4` | Binary Protobuf codec and derives | Apache-2.0, Rust 1.85 | Pin version/features; generated-code and malformed-input review |
| `prost-build =0.14.4` | Explicit developer code generation only | Apache-2.0, Rust 1.85, requires `protoc` | No normal-build codegen; pin compiler and verify generated diff |
| `rtrb =0.4.0` | Worker-local SPSC lanes | MIT OR Apache-2.0, Rust 1.38, fixed-capacity lock/wait-free API | Audit unsafe internals, fixed abandonment and panic-safety issues, and only use `push`/`pop`; stress and saturation tests |
| `getrandom =0.4.3` | Fresh generation, clock, and handshake identities in `kinetra-platform` | MIT OR Apache-2.0, Rust 1.85, no default features | Audit platform backends/transitives; call only before spawn/control ownership; inject deterministic test source |
| `sha2 =0.11.0`, default features disabled | Canonical configuration/capability/schema SHA-256 digests | MIT OR Apache-2.0, Rust 1.85; already used by `kinetra-onnx` | Re-audit platform feature/transitive set; known-answer canonical-manifest tests; never hash Protobuf wire bytes |

### Preliminary source and feature audit

A repository-external audit crate compiled and ran the exact candidate feature
set on Rust 1.85/macOS. Its runtime graph contained:

- `rtrb 0.4.0` with `std` and no runtime dependencies;
- `prost 0.14.4` with `derive,std`, `bytes`, and the derive proc-macro graph;
- `getrandom 0.4.3` with no crate features, plus `cfg-if` and platform `libc`;
- `sha2 0.11.0` with no crate features, plus `digest`, `cpufeatures`, and their
  fixed-size support graph.

`prost-build 0.14.4` was compiled only as a development dependency with default
features disabled. It still has a materially larger code-generation-only graph,
including `prost-types`, `petgraph`, `regex`, and `tempfile`; none may enter a
runtime package.

The audit found third-party unsafe implementation across the low-level
candidates. `rtrb` has no dependencies but itself owns raw queue storage,
manual drop, unsafe `Send`, and Acquire/Release synchronization; `prost` uses
unchecked varint and validated String decoding fast paths; `getrandom` uses
platform FFI and initialized-buffer conversion; `sha2`/`cpufeatures` use
architecture detection and accelerated compression paths. This does not alter
Kinetra's `unsafe_code = "forbid"`, but it means the completion audit must pin
the resolved lockfile and record this trust surface rather than claiming the
dependency graph is safe Rust only.

Kinetra restricts `rtrb` to validated non-zero, compile-time-capped capacities
and `push`, `pop`, `slots`, and `is_abandoned`. It does not use peek, slice, or
chunk APIs. Queue values have no user-defined/panicking destructor. This keeps
the previously affected chunk panic-safety path outside the adapter while still
requiring saturation, abandonment, drop-order, long-run wraparound, Miri where
available, and cross-thread stress tests. The restored 0.4 Acquire/Release
abandonment synchronization is a release gate.

For `prost`, Kinetra keeps the default recursion limit, defines no recursive
schema/map/`Any`, validates the 64 KiB body before decode, and fuzzes every
concrete body conversion. For `getrandom` and `sha2`, calls occur only during
configuration/readiness or non-control tooling. The final `Cargo.lock`, normal
and all-feature `cargo tree`, licenses, source checksums, and Rust 1.85 result are
completion-audit artifacts.

`cargo audit 0.22.2` scanned the temporary 49-package lockfile against 1,236
loaded RustSec advisories on 2026-09-02 and returned success. This is dated
evidence only; it must be repeated against the repository's eventual lockfile
at implementation and release time.

No Tokio, async executor, gRPC, `tonic`, network transport, shared-memory crate,
process-control FFI, or shell-command dependency is authorized.

## V0.4.0 implementation order

1. Migrate `ClockDomain`/`Timestamp` to explicit clock-instance identity and
   run every existing boundary test.
2. Add runtime/generation/correlation/protocol identity types, an injectable
   identity source, zero-value rejection, and sequence-overflow tests.
3. Complete the Prost/rtrb/getrandom/sha2 dependency, license, unsafe, feature,
   and MSRV audit.
4. Add `kinetra-protocol`, the fixed 80-byte header, first `.proto`, committed
   generated DTOs, bounded framing, and bidirectional conversion tests.
5. Add the pure worker lifecycle state machine and loss receipt before any
   OS process driver.
6. Add `kinetra-platform` process spawning, isolated environment, private Unix
   socket I/O, handshake, heartbeat, shutdown, abnormal-exit detection, and
   private child ownership with tested normal/forced reaping and typed OS
   uncertainty.
7. Add worker-local bounded lifecycle/invocation/evidence lanes, prove the
   evidence reserve calculation, and connect recorder-overwrite evidence.
8. Add the `kinetra-worker` deterministic simulation entrypoint.
9. Add the dependency-minimal `kinetra-supervisor` entrypoint and verify its
   resolved dependency graph contains no runtime/sim/model/device adapter.
10. Prove normal execution, cancellation, parent loss while idle/moving, child
   panic/abort, public-session drop, graceful-shutdown timeout, protocol
   corruption, saturation, evidence interruption, and explicit fresh restart.
11. Update architecture metadata, docs, supervised demo, and the V0.4.0 audit;
    run all Rust and protocol-generation gates.

## V0.4.0 failure matrix

| Scenario | Required result |
|---|---|
| Supervisor entropy failure or all-zero identity | Typed pre-spawn failure; no timestamp/PID fallback and no child |
| Worker clock-identity entropy failure | Typed pre-ready failure, child exits and is reaped |
| Generation-local ID counter exhaustion | Admission closes before any identifier can be reused |
| Socket path too long or runtime directory collision | Typed pre-bind failure; never shortens/reuses a path silently |
| Exact socket/runtime-directory cleanup fails | Process outcome preserved; bounded cleanup diagnostic retained |
| Invocation/event budget product overflows or exceeds maximum | Typed pre-spawn configuration failure |
| Missing executable | Typed spawn failure; no generation becomes ready |
| Child exits before handshake | Typed start failure and reaped child |
| Wrong challenge/runtime/role/build/capability manifest | Handshake rejection before discovery or invocation |
| Unsupported protocol major | Fail closed; no downgrade by assumption |
| Wrong magic/header length/flags/reserved bytes | Connection failure before body allocation |
| Duplicate/skipped/exhausted sequence | Connection failure; message never reaches semantic admission |
| Unknown header message kind | Rejected before body decode; no dynamic fallback |
| Header kind and concrete body disagree | Typed decode/conversion failure; no alternate interpretation |
| Oversized/truncated/malformed frame | Bounded failure without size-directed unbounded allocation |
| Missing/unknown required body value | Rejected; no default or opaque fallback interpretation |
| Full invocation lane | Busy before identity reservation and authority evaluation |
| Heartbeat/cancel before `InvocationAccepted` | Protocol-state error; cannot affect a later invocation |
| Shutdown overtakes one pending invocation | `Draining` rejection with no execution identities or authority created |
| Next invocation arrives before prior terminal evidence ACK | Busy; no new identities or authority created |
| Critical lane overflow/abandonment | Producer drops; next control cycle enters `ParentLost` without waiting |
| Lease/evidence-credit lane overflow | Connection fails closed; critical producer abandonment stops admission |
| Evidence-status lane cannot publish | Recording degraded; admission closes before further dispatch |
| Evidence crosses normal watermark | Admission closes and controlled stop begins with terminal reserve intact |
| Evidence reserve is exhausted | No more dispatch; stream explicitly incomplete; no fabricated settlement |
| Unsent runtime event is overwritten | Stream explicitly incomplete even if transport later recovers |
| Evidence ACK skips/regresses/exceeds sent range | Protocol failure; no credit is released |
| Parent cannot retain or stops acknowledging evidence | Worker watermark closes admission and initiates controlled stop |
| Worker heartbeat at exclusive deadline | Parent declares worker unhealthy |
| Session heartbeat at exclusive deadline | Child watchdog enters verified controlled stop |
| Parent exits while worker idle | EOF/lane abandonment causes bounded worker exit |
| Parent exits during simulated motion | Immediate local controlled stop, then bounded worker exit |
| Child panic or abort | Parent survives, records loss, reaps child, fabricates no terminal outcome |
| Parent monitor logic panics | Outer guard retains `Child`, records internal failure, terminates and waits |
| Worker control/I/O thread panics or returns early | Generation fails; process cannot remain falsely ready |
| Child ignores graceful shutdown | Deadline, forced-termination evidence, `kill`, then `wait`; no fake terminal outcome |
| Public `WorkerSession` is dropped | Private monitor retains `Child`, drains/terminates, and reaps it |
| OS kill/wait call fails | Monitor retains ownership and reports supervision indeterminate |
| Worker exits after complete terminal event | Loss receipt marks event stream complete |
| Worker exits before terminal event | Replay reports interrupted evidence |
| Supervisor itself dies | Worker self-stops/exits; no post-mortem parent receipt is invented |
| Restart after failure or supervisor replacement | Random new generation/clocks; old message rejected by equality |
| Saturated/blocked egress | Control loop does not block on socket I/O; bounded failure policy fires |
| Native diagnostic flood | Control mode discards it; development mode truncates with bounded counters |
| Mixed/backdated clocks | Rejected before causal state mutation |

## V0.4.0 acceptance criteria

1. The `kinetra-supervisor` resolved dependency graph contains no runtime,
   simulator, ONNX/native model backend, or device adapter, and the process
   never owns a motion HAL.
2. The worker process owns the trusted loop and its one simulated device on the
   same local control thread.
3. No control cycle synchronously reads or writes a pipe, socket, network,
   async task, model inference, or another service.
4. Only typed Skill invocations, heartbeats, cancellation, discovery, lifecycle,
   and evidence cross the protocol; no authority decision, permit, dispatchable
   action, model/device handle, or other privileged execution token crosses.
5. Clock kind and instance identity are explicit, and incomparable clocks never
   gain a fabricated ordering.
6. Parent evidence carries runtime/generation provenance, and replay cannot join
   generations by an inner invocation/execution/event identity alone.
7. Every header/body, repeated field, string, queue, event batch, diagnostic
   capture, invocation budget, evidence store, and restart count is bounded and
   tested at its exact limit.
8. Header version/length, protocol, message kind, runtime, random generation,
   sequence, correlation, challenge, and concrete body are validated in that
   order before domain conversion.
9. Child panic/abort, malformed protocol, heartbeat loss, forced termination,
   parent loss, and supervision uncertainty are distinguishable whenever the
   observing process remains alive.
10. A child loss without terminal evidence remains indeterminate; the parent
   never claims verified Stop or completion.
11. The OS `Child` is never public or dropped: normal, failed-handshake, panic,
    monitor-panic, forced-shutdown, and public-session-drop tests all observe
    and reap it; an OS kill/wait failure retains a live monitor and yields typed
    uncertainty.
12. Restart always creates fresh random generation, clock, challenge, and
    authority state, compares generation by equality only, and never
    automatically replays an invocation.
13. Deterministic `SimMobileBase` proves the complete Skill-to-receipt path in
    the worker, verified Stop after session loss, and bounded stop/exit after
    parent loss.
14. Evidence-ACK and watermark tests prove the parent acknowledges only retained
    contiguous events and the reserved tail can retain the maximum active-cycle
    plus controlled-stop terminal burst under blocked egress.
15. Control-qualified stdout/stderr are null; development capture has exact
    byte limits and observable truncation without becoming replay evidence.
16. Kinetra source contains no unsafe Rust; third-party unsafe is audited at the
    adapter boundary.
17. Core/runtime remain Rust 1.85 and free of process, Protobuf, queue, and OS
    dependencies except for the intentional clock/runtime domain contracts;
    `cargo tree -p kinetra-supervisor` is stored in the completion audit.
18. All existing tests plus format, workspace check, Rust 1.85 check, Clippy,
    rustdoc, schema regeneration/digest, architecture metadata, and process
    integration tests pass.

## V0.4.1 MuJoCo worker

> Historical planning note: this section records the candidate available when
> the V0.4 boundary was approved. Upstream versions and the build-isolation
> decision have since changed. The independent
> [V0.4.1 process-isolated MuJoCo worker proposal](proposal-0.4.1-process-isolated-mujoco-worker.md)
> supersedes the candidate-specific details and acceptance criteria below. It
> still requires separate approval; V0.4.0 approval does not authorize it.

V0.4.1 re-runs the native dependency gate under the new containment model. The
initial candidate is exactly `mujoco-rs 5.0.0+mj-3.9.0`, default features
disabled, linked to an explicitly supplied MuJoCo 3.9.0 library. The package
declares its adapter-specific Rust 1.88 MSRV; core, runtime, protocol, platform,
and deterministic worker remain Rust 1.85.

The binary loads only the reviewed, digest-pinned differential-drive fixture,
validates version and all body/joint/actuator/sensor/frame mappings before
`Ready`, owns one immutable model and one mutable data instance, installs no
global callback, and performs explicit control writes before stepping.

Within the child, `MujocoMotionDevice` still implements the existing local
`MotionDevice` trait. No MuJoCo type crosses into core, runtime, protocol, or
the parent process. A fatal step may terminate this worker, but the parent
contains and records that process loss under the V0.4.0 contract.

Cross-worker tests send the same typed scenario vector to the deterministic and
MuJoCo worker executables. They compare domain evidence, not identical
trajectories:

- invocation, intent, authority, safety, policy, dispatch, acknowledgement,
  observation, verification, and receipt ordering;
- motion after a permitted command;
- verified stationary Stop;
- invalid authority and stale state rejected before device mutation;
- cancellation, watchdog, deadline, and local emergency fallback;
- learned ONNX selection and deterministic fallback evidence;
- monotonic per-instance simulation time;
- child abort containment and evidence-interruption semantics.

## V0.4.1 acceptance criteria

1. MuJoCo is linked only into `kinetra-mujoco-worker`, never the supervisor,
   CLI library graph, core, runtime, protocol, platform, or deterministic worker.
2. The worker is binary-only and exposes no reusable in-process MuJoCo API.
3. Model load, digest, version, mapping, dimensions, timestep, finite state, and
   control limits are validated before `Ready`.
4. One process, one runtime generation, one local control owner, one model, and
   one mutable `mjData` are maintained.
5. No Kinetra source uses unsafe Rust, raw native pointers, global callbacks, or
   public MuJoCo types.
6. A normal native run proves the same trusted domain path as the deterministic
   worker, including ONNX evidence and verified Stop.
7. An induced fatal child exit leaves the parent alive, reaps the worker,
   records exact loss evidence, and does not fabricate a physical terminal
   receipt.
8. Default workspace tests remain native-library-free and fast; native tests
   run under a separate documented MuJoCo 3.9.0 qualification command.
9. The adapter-specific Rust 1.88 requirement is explicit; Rust 1.85 gates still
   cover core, runtime, protocol, platform, deterministic simulation, and CLI.
10. All V0.4.0 and native gates pass and a V0.4.1 completion audit records the
    exact wrapper, native library, fixture, licenses, hashes, and environment.

## Explicitly out of scope

- remote networking, TLS, public/persistent socket listeners, ROS 2, DDS, or
  Zenoh;
- generic pub/sub, arbitrary services, graph discovery, or a broker;
- a remote `MotionDevice` or remote actuator writer;
- real hardware admission or a claim that process death makes hardware safe;
- automatic retry of an invocation or transparent execution migration;
- more than one active physical execution per worker;
- process pools, fleets, placement, cgroups, containers, seccomp, namespaces,
  privilege dropping, or a general init system;
- shared-memory bulk payloads, images, point clouds, audio, or tensors;
- Python/C++ SDK implementation;
- arbitrary MJCF loading, rendering, viewer UI, training, MJX, or Gym APIs;
- schema reflection, dynamic `Any`, JSON commands, or user-defined message
  plugins;
- hard-real-time claims for ordinary desktop/Linux scheduling.

## Research evidence

A Rust 1.85 containment spike launched the same executable as a child, validated
a bounded length-prefixed handshake over a temporary stdio pipe, deliberately
aborted the child after readiness, and polled/reaped it through
`Child::try_wait`. On macOS the parent completed with:

```text
parent_alive=true handshake=ready:generation=7 child_success=false child_code=None
```

A second Rust 1.85 spike used a private Unix stream and the proposed 80-byte
header shape. In one scenario the worker sent readiness and aborted; the parent
observed EOF, survived, and waited/reaped it. In another, a nested supervisor
aborted after readiness; the worker observed peer EOF, wrote a marker, and
exited rather than remaining an idle orphan. It completed with:

```text
abort_contained=true payload=ready eof=true child_success=false child_code=None
parent_loss_contained=true supervisor_success=false supervisor_code=None
handshake=ready child_pid=31301 payload=ready
marker=worker_observed_parent_eof_and_exited
```

Both spikes live outside the repository and change no repository source. They
prove only basic macOS/Rust 1.85 process and Unix-stream mechanics. They do not
prove mailbox timing, controlled-stop settlement, diagnostic behavior,
production cleanup, Linux parity, or any V0.4 acceptance criterion.

Primary references:

- [Rust `std::process::Command`](https://doc.rust-lang.org/std/process/struct.Command.html)
- [Rust `std::process::Child`](https://doc.rust-lang.org/std/process/struct.Child.html)
- [Rust `std::os::unix::net::UnixListener`](https://doc.rust-lang.org/std/os/unix/net/struct.UnixListener.html)
- [Rust `std::os::unix::net::UnixStream`](https://doc.rust-lang.org/std/os/unix/net/struct.UnixStream.html)
- [Protocol Buffers proto3 evolution rules](https://protobuf.dev/programming-guides/proto3/#updating)
- [Protocol Buffers field-presence and duplicate-field semantics](https://protobuf.dev/programming-guides/field_presence/)
- [Protocol Buffers best practices](https://protobuf.dev/best-practices/dos-donts/)
- [Protocol Buffer size guidance](https://protobuf.dev/programming-guides/proto-limits/#total-size-of-the-message)
- [Protocol Buffer serialization is not canonical](https://protobuf.dev/programming-guides/serialization-not-canonical/)
- [`prost` 0.14.4](https://docs.rs/prost/0.14.4/prost/)
- [`prost-build` 0.14.4 and external `protoc`](https://docs.rs/prost-build/0.14.4/prost_build/)
- [`getrandom` 0.4.3 source and feature metadata](https://docs.rs/crate/getrandom/0.4.3/source/Cargo.toml.orig)
- [`sha2` 0.11.0 source metadata](https://docs.rs/crate/sha2/0.11.0/source/Cargo.toml)
- [`rtrb` 0.4.0](https://docs.rs/rtrb/0.4.0/rtrb/)
- [`rtrb` synchronization regression fixed for 0.4](https://github.com/mgeier/rtrb/issues/114)
- [`rtrb` panic-safety issue and fixed releases](https://github.com/RustSec/advisory-db/pull/3158)
- [MuJoCo error handling](https://mujoco.readthedocs.io/en/3.9.0/programming/simulation.html#errors-and-warnings)
- [V0.3.1 MuJoCo dependency-gate audit](audit-0.3.1-mujoco-dependency-gate.md)

## Approval requested

Approval of this proposal authorizes only the V0.4.0 directories, crate graph,
clock/runtime identity migration, exact process/protocol scope, and dependency
gates described above. `kinetra-mujoco-worker` remains behind the explicit
V0.4.1 checkpoint after V0.4.0 passes its audit.
