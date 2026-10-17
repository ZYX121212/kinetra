# Bulk-data transport options for a future process boundary

Review date: 2026-09-04 (rechecked after V0.4.2 portable implementation)  
Scope: future cross-process bulk-data adapter; not part of V0.4.2

## Package snapshot

On 2026-09-04, a read-only `cargo info` check reported `zenoh` `1.10.0` as
the latest crates.io release and `iceoryx2` `0.9.3` as the available Rust
package. Both advertise a Rust toolchain compatible with this workspace's
minimum Rust `1.85`, but neither has been added to the workspace. These
versions are qualification inputs only; the eventual adapter must pin and
review an exact version before implementation.

The package snapshot is recorded from the local Cargo index; it is not a
successful platform build. A temporary Zenoh manifest resolved its feature
selection but could not finish offline because `advisory-lock` was not cached,
and no dependency was copied into Kinetra as a workaround.

## Decision

Do not add a shared-memory dependency to V0.4.2. The portable first slice is
now complete in-process and remains metadata-only on the V1 socket. The
opaque-handle, multi-lease, schema, digest, fallback, and replay contracts now
provide the precondition for a separate transport proposal; they do not grant
permission to add Zenoh or iceoryx to the workspace.

## Evidence-based comparison

| Option | Relevant capability | Kinetra implication |
|---|---|---|
| Zenoh SHM | Official RFC describes immutable/mutable shared buffers, Rust/C/C++/Python APIs, macOS support, and copy fallback outside the SHM domain | A plausible later adapter, but its lease/lifetime, resource discovery, permissions, garbage collection, and fallback semantics must be wrapped by Kinetra contracts rather than exposed directly |
| iceoryx / iceoryx2 | True zero-copy shared-memory IPC with publisher-owned chunks, per-subscriber queues, reference counting, and configurable memory pools; iceoryx2 has a Rust core | Strong bounded-data concepts, but the classic iceoryx platform table still marks macOS shared-memory access rights unavailable/not planned; iceoryx2 compatibility, permissions, and API maturity need a separate qualification |
| Existing V1 Unix socket | Fixed bounded frames and already-qualified process supervision | Correct for control/evidence metadata; intentionally unsuitable for copying camera or point-cloud payloads through the control boundary |

Zenoh's documented copy fallback is useful for heterogeneous deployments, but
Kinetra must not treat that fallback as transparent safety evidence: the
descriptor must state whether the payload was borrowed, copied, stale, or
unavailable. Likewise, a zero-copy reference must never be interpreted as an
actuator or device capability.

The upstream qualification surface also includes invalidation under receiver
stall: a current Zenoh SHM issue records an invalidated buffer after a paused
receiver and a wait until the query timeout. This makes “receiver stall,
buffer invalidation, and bounded recovery” a mandatory Kinetra fixture rather
than an optional performance test. See the upstream
[SHM invalidation issue](https://github.com/eclipse-zenoh/zenoh/issues/2628).

The inspected `zenoh-shm 1.10.0` source makes the macOS cleanup gap concrete:
its orphan-segment enumeration routine is implemented only on Linux and is a
no-op on non-Linux targets. Normal `Drop` cleanup is not sufficient evidence
for abnormal process termination. The macOS Zenoh candidate is therefore HOLD
until Kinetra can prove a bounded supervised cleanup strategy without weakening
its no-unsafe and process-isolation rules. See the upstream
[cleanup implementation](https://github.com/eclipse-zenoh/zenoh/blob/main/commons/zenoh-shm/src/posix_shm/cleanup.rs).

For iceoryx2, the upstream FAQ states that shared-memory payloads must be
self-contained, have a uniform representation, avoid pointers and `Drop`, and
that cleanup after a dead process can fail when permissions are insufficient.
Those constraints reinforce keeping Kinetra's domain payload as opaque bytes
plus validated metadata, rather than exposing a transport-native typed payload.
See the [iceoryx2 FAQ](https://github.com/eclipse-iceoryx/iceoryx2/blob/main/FAQ.md).

## Required future adapter gate

Any shared-memory implementation must prove:

1. fixed segment/pool capacity and bounded allocation behavior;
2. generation-safe handles that cannot be reused while a reader lease is live;
3. producer ownership, immutable reader views, explicit release, and cleanup
   after process loss;
4. permissions and namespace isolation on every supported operating system;
5. copy fallback and remote transport behavior as explicit typed outcomes;
6. no blocking or allocation on the actuator-owning control path;
7. replayable publication, lease, expiry, and release evidence;
8. the same payload digest and schema validation as the in-process pool;
9. receiver stall, invalidation, timeout, and recovery without actuator-path
   blocking.

## Primary sources

- [Zenoh Shared Memory RFC](https://github.com/eclipse-zenoh/roadmap/blob/main/rfcs/ALL/SHM.md)
- [Eclipse iceoryx repository](https://github.com/eclipse-iceoryx/iceoryx)
- [Eclipse iceoryx zero-copy overview](https://github.com/eclipse-iceoryx/iceoryx/wiki/Eclipse-iceoryx-in-1000-words)
