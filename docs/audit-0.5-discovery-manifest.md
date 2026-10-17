# V0.5 semantic discovery-manifest audit

Status: **canonical capability/skill publication and verification implemented**

## Why this slice exists

An AI-native edge must let an Agent ask what a robot can do without exposing a
device object, actuator handle, or transport primitive. A digest alone proves
identity but is not a usable semantic surface. This slice therefore keeps the
digest as the handshake trust anchor and adds an explicit, bounded descriptor
snapshot after the handshake.

## Contract

- `CapabilityManifestSnapshot` stores at most 64 capabilities, 64 skills, and
  16 requirements per skill in deterministic ID order.
- `DiscoverySnapshot` carries the digest plus typed capability and skill
  descriptors. IDs are exactly 16-byte big-endian values; lifecycle, mode,
  revision, and cancellation fields are validated before admission.
- The parent recomputes the canonical digest from the received descriptors and
  rejects a missing, substituted, duplicated, oversized, or malformed surface.
- The local single-evidence invocation facade rejects a skill whose descriptor
  declares multiple capabilities instead of silently checking only one. A
  future multi-capability adapter must carry a bounded evidence set and prove
  every declared requirement before admission.
- `WorkerSession::capability_manifest()` returns only the validated semantic
  snapshot. Device IDs remain descriptive identities; no device or actuator
  handle crosses the API boundary.
- The internal `AgentSkillRequest` retained for the trusted execution adapter
  is no longer exposed through the public `AgentSession` API; callers receive
  only opaque invocation handles, bounded progress, and receipts. Progress is
  accepted only for the matching invocation/root execution pair; versions are
  monotonic, same-version evidence is idempotent only when byte-for-byte
  equivalent, and terminal invocations reject further updates.
- The existing compact `CapabilitySnapshot` digest remains available for
  readiness checks and compatibility with callers that only need identity.

## Evidence

| Requirement | Evidence |
|---|---|
| Deterministic ordering and bounded collections | `CapabilityManifestSnapshot` construction and protocol unit tests |
| Typed wire publication | `DiscoverySnapshot`, `CapabilityDescriptor`, and `SkillDescriptor` in `control.proto`; generated-wire check |
| Fail-closed decoding | malformed identity, enum, revision, requirement, duplicate, and digest-substitution tests |
| Cross-process availability | supervised worker handshake test inspects the validated manifest through `WorkerSession` |
| No actuator authority leak | snapshot contains semantic descriptors only; session API exposes no device or permit handle |

## Remaining boundary

This is the private worker-edge manifest, not yet a stable public Python/C ABI
or network protocol. The local `AgentSession` now defines the session/lease
contract; remote adapters still need to preserve it, add authentication and a
bounded request schema, and qualify transport-level disconnect detection. The
local adapter now revokes a session idempotently and exports a bounded active-
invocation snapshot; the trusted executor, not the adapter, must perform
cancellation/fallback and produce physical settlement evidence. The manifest
is intentionally metadata-only; tensor and sensor bulk data remain on their
separate bounded handle/data planes. Public Agent frames now reuse the fixed
runtime/generation header and bounded reader/writer; authentication and socket
ownership remain transport responsibilities.

## Public Agent schema slice

The first public-facing schema is now versioned independently of the private
worker protocol in `proto/kinetra/agent/v1/agent.proto`. It covers the
bounded session lifecycle needed by adapters (`OpenSession`,
`SessionAccepted`, `CapabilityRequest`, `CapabilitySnapshot`, and
`SessionHeartbeat`) plus typed invocation arguments and bounded accepted,
progress, and terminal-receipt envelopes.

The conversion layer projects private capability descriptors into an
Agent-safe form and deliberately omits device identities. It also strictly
converts the initial Motion and Gripper invocation arguments, including pose,
unit, identity, revision, and deadline validation. Accepted, progress, and
terminal results have separate public projections: progress phases hide child
execution scope, while receipts omit the internal child ledger. Both generated
schemas are committed and checked by the generator; each has a pinned SHA-256
contract test so a stale generated file cannot silently pass review.

Peer authentication and encryption, concrete socket/RPC ownership, and the
deployment service that turns these envelopes into `AgentSession` calls remain
open. The local `LocalAgentService` now turns capability, heartbeat, and typed
invocation envelopes into bounded session calls and correlated progress/receipt
polls. `AgentIngressGuard` applies the finite generation-scoped nonce replay
check before session admission. The reusable frame codec supplies the bounded
fixed-header framing;
protocol conversion preserves monotonic progress versions and
session/invocation/execution identity, and it must not expose execution permits
or device scope.
