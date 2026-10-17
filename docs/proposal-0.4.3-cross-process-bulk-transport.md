# Proposal: V0.4.3 cross-process bulk transport boundary

Status: **approved for qualification-only phase**  
Proposal date: 2026-09-04  
Depends on: approved V0.4.2 bounded bulk-data contracts

Approval: **2026-09-04** (user-approved qualification phase; no dependency or
production transport implementation authorized)

## Decision requested

Authorize a qualification-only architecture slice for moving opaque bulk-data
references between a sensor/model process and a supervised runtime process.
This proposal does not authorize a dependency, implementation, or wire-schema
change yet. It authorizes the ownership, permission, cleanup, and fallback
questions to be answered before selecting an adapter.

The V0.4.2 in-process contract remains the semantic source of truth:

```text
BulkDataDescriptor + generation + schema + digest + validity
```

The V1 control/evidence IPC remains unchanged. Bulk bytes must never travel
through the actuator control lane.

## Candidate adapters

The two candidates are deliberately behind a Kinetra adapter boundary:

- **Zenoh SHM**: evaluate its immutable/mutable shared buffers, Rust API,
  reference-counted cleanup, macOS support, and explicit copy fallback. Kinetra
  must translate all of those outcomes into its own descriptor and receipt
  evidence rather than exposing `ZShm` as a domain capability.
- **iceoryx2**: evaluate its Rust-core shared-memory ownership model, typed
  shared-memory-safe payload restrictions, permissions, and platform support.
  Classic iceoryx remains a comparison point, not a default dependency.

Primary references are the [Zenoh SHM RFC](https://github.com/eclipse-zenoh/roadmap/blob/main/rfcs/ALL/SHM.md),
[iceoryx repository](https://github.com/eclipse-iceoryx/iceoryx), and
[iceoryx2 repository](https://github.com/eclipse-iceoryx/iceoryx2).

## Required Kinetra adapter contract

Any candidate must implement the following semantics without weakening the
V0.4.2 core contracts:

1. A publisher allocates only from a fixed, predeclared pool. Allocation,
   registration, and cleanup budgets are bounded and observable.
2. A cross-process reference contains a Kinetra namespace, pool generation,
   slot generation, byte bound, schema revision, source, timestamps, and digest.
   It is not a device, actuator, pointer, file path, or unrestricted transport
   token.
3. A receiver proves that the reference belongs to the expected runtime
   generation and namespace before mapping or exposing bytes.
4. Readers receive immutable views. A slot cannot be recycled until every
   reader lease is released or the ownership protocol proves that the reader
   process has terminated.
5. Process crash, orphaned segment, permission denial, mapping failure, and
   lease timeout become typed outcomes. Recovery never waits on the actuator
   owner and never fabricates a successful receipt.
6. A receiver outside the shared-memory domain uses an explicit bounded copy
   path. The receipt records whether bytes were borrowed, copied, stale, or
   unavailable.
7. Descriptor schema, length, shape, validity, and digest are checked again in
   the receiving adapter and before model input. A transport's own checksum is
   not a substitute for Kinetra digest lineage.
8. The actuator-owning process receives only compact metadata and commands. It
   never maps, copies, or synchronously waits for a bulk payload.

## Qualification matrix

Before implementation, the selected candidate must pass on every supported
platform:

| Area | Required evidence |
|---|---|
| Capacity | exact pool/segment limits, allocation-failure behavior, no unbounded queue |
| Ownership | publisher-only writes, immutable readers, last-lease release |
| Identity | namespace and process-generation mismatch rejected before mapping |
| Security | permissions, namespacing, stale-segment isolation, no inherited loader/path override |
| Loss | publisher crash, reader crash, timeout, and cleanup are typed and replayable |
| Fallback | copy/remote/unavailable outcomes are explicit and bounded |
| Timing | no allocation or blocking dependency in actuator control path |
| Replay | publication, mapping, validation, release, expiry, and fallback reproduce exactly |
| Platforms | Linux and macOS behavior is separately tested; unsupported permission semantics are a NO-GO |

## Non-goals

- no Zenoh, iceoryx, shared-memory, or OS-mapping dependency is added by this
  proposal;
- no change to the V1 local IPC frame or protobuf schema;
- no remote or cross-machine payload transport;
- no transparent fallback that hides a copy, stale value, or process loss;
- no claim that shared memory makes the ordinary process hard real-time;
- no bypass around authority, intent safety, command safety, verification, or
  receipt recording.

## Exit criteria

The proposal may move from draft to approved only when one candidate has a
reviewed adapter design, platform-specific permission evidence, a bounded
failure matrix, and a test plan that preserves every V0.4.2 descriptor and
receipt invariant. Until then, V0.4.2 remains the supported bulk-data boundary.
