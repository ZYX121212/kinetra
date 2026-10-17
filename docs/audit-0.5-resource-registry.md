# V0.5 resource registry implementation audit

Status: **bounded atomic resource admission, full local model resource eligibility, and private evidence serialization implemented**  
Audit date: 2026-09-06

This slice turns the resource section of the remaining-vision proposal into a
portable domain/runtime contract. Motion and gripper worker admission now
reserve their actuator resource locally and bind the resulting lease into the
permit evidence. Managed model inference can now require arbiter-owned
CPU-thread, RAM or VRAM byte, and compute or accelerator execution-slot
resources, admit them as one atomic bundle, and retain their exact role-indexed
leases in model eligibility evidence. The subsequent local model-lifecycle
gate is recorded separately in the
[V0.6 model deployment audit](audit-0.6-model-deployment.md). Parallel physical
execution and cross-process arbitration remain separate gates.

## Implemented contracts

| Requirement | Evidence | Result |
|---|---|---|
| Typed identity and ownership | `ResourceId`, `ResourceOwnerId`, `ResourceDescriptor` | Proven |
| Explicit kind and sharing policy | `ResourceKind`, `ResourceShareMode` | Proven |
| Generation fencing | `ResourceGeneration` checked before admission | Proven |
| Fixed capacity | `ResourceRegistry<CAPACITY>` and per-resource lease slots | Proven |
| Immediate deterministic admission | `acquire` has no queue or wait | Proven |
| Atomic multi-resource admission | `acquire_bundle([ResourceRequest; N])` validates one coherent execution/window/priority and every resource before retaining any new lease | Proven locally |
| Exclusive writer rule | `Exclusive` rejects a live competing execution | Proven |
| Bounded shared readers | `SharedRead` accounts units across fixed lease slots | Proven |
| Lease ownership and expiry | `release` verifies exact lease and execution; `expire` is explicit | Proven |
| Atomic release | `release_bundle([ResourceLease; N])` validates the complete set before mutation; wrong owner or missing evidence cannot partially release another execution | Proven locally |
| Replay-ready evidence | Lease retains resource, generation, execution, priority, and interval | Proven |
| Permit binding | `ExecutionPermit::issue_with_resource` requires matching execution and full interval coverage; `PermitUsed` evidence retains the lease | Proven locally |
| Worker actuator reservation | Portable motion and gripper owners acquire an exclusive actuator lease before permit issuance | Proven locally |
| Replay validation | Causal replay rejects resource-lease execution or interval substitution in permit issuance or use evidence | Proven locally |
| Private wire retention | Protocol `1.2` serializes and reconstructs leases without dropping generation, owner execution, `u64` units, priority, or validity; an 8 GiB quantity round-trips exactly | Proven |
| Model resource requirements | `ModelResourceRequirement` binds exact identity, generation, and units to CPU-thread, RAM/VRAM-byte, or execution-slot roles in immutable metadata | Proven locally |
| Atomic per-inference model admission | `acquire_model_resources` validates resource kinds and admits every configured model role with one fixed-array all-or-nothing operation | Proven locally |
| Per-inference model eligibility | `run_with_resources` and `run_state_with_resources` reject missing, unexpected, stale, substituted, insufficient, or short-lived role evidence before backend inference | Proven locally |
| Model receipt retention | Successful motion-model eligibility retains the complete `ModelResourceLeaseSet`; reconstruction revalidates role, execution ownership, and full deadline coverage | Proven locally |

## Deliberate boundary

The registry stores reservation metadata only. A lease is not a device handle
and does not authorize an actuator write by itself. The portable permit API now
supports explicit lease binding, and both orchestrators retain that lease in
issuance and use evidence. Private protocol minor `1.2` preserves the binding
across encode/decode. The worker registry is intentionally local and fixed;
cross-process arbitration, fair priority ordering, and parallel admission need
a later deployment gate.

Fixed-array bundle admission now provides the proposal's all-or-nothing local
reservation primitive without adding a queue or allocator. All requests in a
bundle must share execution identity, request instant, exclusive expiry, and
priority, and duplicate resources are rejected. Single and bundle release both
validate ownership before mutation; an invalid caller cannot free another
execution's reservation.

The model slice now admits CPU-thread units, RAM or VRAM bytes, and a compute or
accelerator execution slot as one atomic local bundle. CPU reservations cannot
understate the declared logical-thread ceiling, memory reservations cannot
understate the declared byte ceiling, and registered resource kinds must match
their roles. Repeated roles and one resource identity reused across two model
roles are rejected while immutable requirements are built. Heterogeneous model
execution is fail-closed on the same lease rules, but its current typed result
is not yet a durable model receipt. Local exclusive
load/update/unload/rollback accounting is now implemented by the later V0.6
slice; cross-process model arbitration and fair priority remain open.

## Tests

The core/runtime tests cover exclusive conflict, generation and owner
substitution, expiry without waiting, two bounded shared readers with capacity
return after release, model lease absence/substitution/insufficient units,
execution mismatch, exclusive deadline coverage, clock mismatch, backend
non-invocation on rejection, exact receipt retention on success, atomic bundle
conflict rollback, bundle-shape rejection, mutation-free failed release,
byte-scale 8 GiB wire retention, model resource-kind rejection, full atomic
CPU/memory/execution admission, and complete receipt evidence retention.
