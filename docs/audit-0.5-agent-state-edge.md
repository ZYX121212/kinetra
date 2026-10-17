# V0.5 Agent state-edge audit

Status: **lease-checked, bounded local and framed read projections implemented**  
Audit date: 2026-09-05

## Scope

This audit records the Gate A read-only state slice in `kinetra-agent`. It
connects the public Agent session boundary to already-retained local state
evidence without introducing a state bus, a reflection map, or a transport
dependency. The three semantic projections now have an explicit bounded
Protobuf body and fixed-header frame kind; the codec remains an adapter and
does not own sockets or authentication.

## Implemented contracts

| Requirement | Evidence | Result |
|---|---|---|
| Session-bound read request | `AgentStateRequest { session, query, at }` | Proven |
| Explicit semantic query family | `RobotKinematics`, `GripperState`, and `WorldScene` | Proven |
| Robot values remain typed | `StateSnapshot<PlanarPose>` and `StateSnapshot<PlanarVelocity>` | Proven |
| Exact robot lineage | `StateViewBinding<2>` preserves field/source/version/time order | Proven |
| Freshness before projection | Robot snapshots and the gripper snapshot require freshness at the requested instant | Proven |
| Bounded world projection | `MAX_AGENT_WORLD_ENTITIES = 64`, owned `Box<[WorldEntityRecord]>` | Proven |
| World identity integrity | Duplicate entity IDs are rejected | Proven |
| World freshness | Every entity must be fresh at the requested instant | Proven |
| Query integrity | Response query must match the returned projection family | Proven |
| Read-time integrity | Response time must equal the requested read instant | Proven |
| Session lease boundary | Reads reject revoked, expired, or incomparable lease times | Proven |
| Runtime store bridge | `RuntimeStateSource` borrows typed robot stores, optional gripper store, and the bounded world catalog | Proven |
| No actuator access | Source receives only `(query, at)` and returns semantic values | Proven |
| Non-blocking local contract | Source must read retained local state and cannot wait for future data | Proven by API contract |
| Versioned state request/response schema | `StateRequest` / `StateResponse` with explicit query and projection oneof, including gripper telemetry | Proven |
| Wire provenance retention | Pose/velocity/gripper snapshots and world entities carry source, version, observed-at, valid-until | Proven |
| Framed state transport | Message kinds 29/30/31 use the fixed runtime/generation/sequence/body-bound codec | Proven |
| State service dispatch | `LocalAgentService::handle_state` preserves request correlation and lease checks | Proven |
| Deterministic read rejection | `StateRejected` carries correlation-bound session, code, and authoritative time; source faults stay typed/local | Proven |

## Deliberate limitations

- The first public projections are planar kinematics, one gripper telemetry
  snapshot, and semantic entities; they do not pretend to be a universal
  heterogeneous robot schema.
- `AgentStateSource` is transport-neutral and local. It does not own sockets,
  authentication, model calls, device handles, or bulk-data leases.
- The first state wire is intentionally narrow: planar kinematics, one gripper
  telemetry snapshot, and a bounded semantic entity table only. Heterogeneous
  field catalogs, bulk sensor payload handles, shared memory, remote
  authentication, and transport ownership remain separate adapter work.
- This slice does not grant a caller a mutable state-store writer or a way to
  synchronously wait for a newer observation.

## Tests

The local Agent crate covers:

- exact pose/velocity field lineage and typed value retention;
- stale and mixed-clock robot reads;
- bounded, duplicate-free world scenes;
- query and requested-time substitution rejection; and
- session-checked source reads through the local session boundary;
- request/response Protobuf round trips for all three projection families;
- malformed identifiers, missing values, stale lineage, and oversized scenes;
- fixed-header frame round trips and correlated local state dispatch.

The full workspace gates remain the authoritative completion check.
