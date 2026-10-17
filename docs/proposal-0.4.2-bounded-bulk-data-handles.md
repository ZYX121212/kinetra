# Proposal: V0.4.2 bounded bulk-data handles

Status: **approved; portable implementation complete**  
Proposal date: 2026-09-04  
Depends on: approved V0.4.0 process boundary and V0.4.1 native qualification

Approval: **2026-09-04** (user-approved implementation slice)

## Decision requested

Authorize one domain-contract and runtime-storage slice for camera frames,
point clouds, audio blocks, and tensors. The slice introduces opaque,
generation-checked references to bounded payload slots. It does not introduce a
general shared-memory transport, an async runtime, a Python SDK, or a device
handle.

The intended first-slice path is:

```text
sensor adapter -> bounded slot owner -> BulkDataReference
                                  |
                                  +-> same-process model/perception request by reference
                                  +-> episode metadata and receipt lineage
```

Payload bytes never enter `StateSnapshot`, `ExecutionEvent`, a motion intent,
or a general-purpose IPC message. A model receives a typed reference plus
validated metadata and obtains bytes only through a capability-limited reader
owned by the adapter/runtime boundary.

## Problem and boundary

The current state contracts correctly carry provenance and freshness, but they
are intentionally scalar/compact. Physical-AI perception needs larger values
without making control-state copies, unbounded queues, or model/device handles
part of the public domain API. V0.4.2 therefore separates:

- **metadata**: typed, bounded, copyable, and safe to place in state/evidence;
- **payload**: fixed-capacity storage owned by one adapter/runtime component;
- **reference**: an opaque identity that cannot be dereferenced by agents or
  models without an explicitly granted, expiring read capability.

This is a data-plane contract, not a scheduler or transport abstraction.

## Proposed contracts

### `BulkDataKind` and metadata

Core defines a closed kind enum for the first slice: `Image`, `PointCloud`,
`Audio`, and `Tensor`. A `BulkDataDescriptor` contains:

- a typed `BulkDataHandle` (slot index plus nonzero generation);
- kind, format/schema revision, byte length, and bounded dimensions;
- source identity, observation timestamp, state version, and exclusive
  `valid_until`;
- content digest and an optional frame identity;
- no pointer, allocator, file path, socket address, or device/actuator handle.

Descriptors reject zero generations, non-finite or overflowed dimensions,
lengths above the configured maximum, mixed clock domains, invalid validity
intervals, and digest values with the wrong fixed length.

### Fixed slot ownership

The runtime exposes a fixed-capacity `BulkDataPool` behind a narrow trait. The
pool owns exactly `N` preallocated slots for one configured payload class and
returns a non-cloneable producer lease. Publication moves a completed payload
into a slot and returns a copyable descriptor/reference; publication is atomic
with respect to slot generation and metadata.

Readers receive an expiring `BulkDataReadLease`, not mutable storage. A lease
must match the handle generation, source, and validity window. Releasing the
last lease returns the slot to the bounded free list. A full pool returns a
typed `CapacityExhausted` error and never overwrites a live or unread slot.

The first implementation may use owned byte storage in the runtime crate for
portable tests. It must not use `unsafe`, a global mutable cache, or an
unbounded allocation. Shared memory and zero-copy OS mappings remain future
adapter work.

### Model/perception boundary

Model input contracts may contain `BulkDataDescriptor` values and exact
lineage. They may not contain a pool, read lease, device, actuator, or mutable
byte slice. In this first slice, the model runner and pool owner are in the
same soft-real-time process; an adapter-specific reader converts an eligible
descriptor into private backend input after checking handle generation, source,
state version, freshness, schema, length, and digest. A missing, stale,
replaced, or unreadable payload produces typed model evidence and invokes the
declared fallback; it never blocks the control loop waiting for a producer.

The portable implementation realizes this boundary with `BulkDataModelSchema`
and `BulkDataPool::copy_for_model`: the adapter supplies preallocated scratch
space, receives only a private immutable byte view, and can retain a
`BulkDataModelReceipt` containing exact descriptor/digest lineage for replay.

`kinetra-protocol` and the V1 local IPC schema remain unchanged. A descriptor
must not be sent to another process until a later shared-memory or transport
proposal defines how the receiving process proves ownership, lifetime, digest,
and cleanup. This keeps V0.4.2 from implying that an in-process borrow is a
cross-process data-plane capability.

The future transport review is recorded separately in the [bulk-data transport
options](research-0.4.2-bulk-transport-options.md); it does not authorize a
Zenoh, iceoryx, or shared-memory dependency in this proposal.

## Non-goals

- no generic byte-buffer API exposed from `kinetra-core`;
- no payload copies inside `StateSnapshot`, events, or motion commands;
- no shared-memory transport or cross-machine data plane in this slice;
- no compression, image decoding, point-cloud geometry library, audio DSP, or
  tensor framework in core/runtime;
- no retention guarantee beyond the explicit read lease and validity interval;
- no automatic eviction of live data and no overwrite of an unacknowledged
  slot;
- no claim that bounded storage alone provides hard real-time behavior.

## Acceptance criteria

1. Core contracts compile without transport, simulator, model-backend, or async
   dependencies and have public documentation and behavioral tests.
2. A pool with capacity `N` never allocates beyond its configured slot storage,
   overwrites a live slot, or returns the same handle generation twice.
3. Handles from an old generation, wrong source, wrong kind, stale validity,
   altered length, altered dimensions, or altered digest are rejected before
   bytes are exposed.
4. A producer cannot publish partial data; a reader cannot obtain mutable bytes;
   leases expire at the exact exclusive deadline.
5. Pool exhaustion, lease expiry, and producer/reader loss are observable typed
   outcomes and do not synchronously wait on AI, network, cloud, telemetry, or
   another service.
6. Same-process model input and receipt lineage preserve the exact descriptor
   and digest, while state/event payloads contain metadata only; the V1 wire
   schema remains byte-for-byte unchanged.
7. A deterministic image/tensor fixture runs through descriptor publication,
   model-side validation, declared stale/missing fallback, and replay without
   touching the actuator handle or control owner.
8. The existing root and native process qualification gates remain green; no
   native dependency or crate is added.

## Dependency and ownership impact

The preferred implementation adds a private module to `kinetra-core` for
validated identifiers/descriptors and a bounded pool in `kinetra-runtime`.
It does not create a new crate. If a future shared-memory adapter needs a new
crate or platform mapping, that change requires a separate approved proposal.

The pool owner is the only writer. Models and agents see descriptors and
read-only, capability-limited leases only. The actuator-owning control thread
continues to receive compact state and commands; it never waits on or copies a
bulk payload.

## Recommended initial resolution

The implementation recommendation is now explicit:

- use one independently configured pool per payload kind, with fixed slot count
  `N` and fixed maximum payload size `M`; total storage is bounded by `N × M`
  and all multiplication/size conversions are checked;
- use the existing core representation of a SHA-256 digest as an exact
  `[u8; 32]` value, without adding a hashing dependency to `kinetra-core`;
- make the portable read lease borrow the pool and remain non-`Send`; the model
  adapter validates it and copies into private backend memory for one
  synchronous inference call, then drops the lease;
- reserve cross-thread, zero-copy leases for a later shared-memory adapter with
  its own proposal and ownership proof.

The bounded lifecycle is:

```text
Free -> Writing -> Published -> Leased -> Free
                       |          |
                       +----------+-- expired/rejected -> Free
```

`Writing` is private to the producer owner, `Published` is immutable metadata,
and `Leased` exposes only an immutable byte slice. There is no overwrite edge
from a live slot to a new generation. These defaults remove the open design
choices without expanding the safety boundary.
