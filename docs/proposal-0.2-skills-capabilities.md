# Proposal: 0.2 skill and capability spine

Status: **approved and implemented on 2026-09-01**

This proposal is the architecture gate for adding the first semantic-runtime
modules. It does not authorize a new crate or change the current dependency
graph.

## Problem

V0.1 proves the trusted path from an already-typed motion intent to a verified
physical outcome. It intentionally starts below the agent-facing boundary. The
next vertical slice must prove the missing part of the product thesis:

```text
Skill invocation -> typed intent -> existing trusted execution -> receipt
```

The solution must make skills and capabilities first-class without introducing
nodes, topics, services, remote discovery, scripting, or a generic plugin
system.

## External validation

The proposal was checked against current primary-source designs on 2026-09-01:

- [Microduck's architecture](https://github.com/pollen-robotics/microduck/blob/main/docs/design/architecture.md)
  demonstrates a production-shaped Rust robot without ROS: one `robotd` owns
  the 50 Hz loop and motor bus, clients send intents, safety decides what is
  executable, transport processes own no robot authority, and the control loop
  never blocks on another service. This directly supports Kinetra's single
  writer, intent boundary, and transport-adapter principles.
- [Copper](https://github.com/copper-project/copper-rs) already provides a
  compile-time static task graph, generated deterministic scheduler,
  zero-allocation hot path, recording, and deterministic replay from Linux to
  bare metal. Kinetra should interoperate with or sit above systems in this
  category, not build a competing task-graph scheduler.
- [ROS 2 managed-node design](https://design.ros2.org/articles/node_lifecycle.html)
  shows the value of explicit lifecycle evidence and externally observable
  transitions. Kinetra uses lifecycle as one input to capability availability;
  it does not make a node or its management services the semantic capability.
- [Zenoh-Flow](https://github.com/eclipse-zenoh-flow/zenoh-flow) explicitly
  targets distributed data-flow computation over communication middleware.
  That validates keeping graph deployment and transport outside this semantic
  milestone.

These comparisons sharpen the product boundary: Kinetra owns typed semantic
proposals, authority, bounded physical execution, verification, and causal
evidence. It does not own a general computation graph, broker, executor, or
distributed deployment fabric.

## Decision

Add narrow semantic contracts to `kinetra-core` and bounded local registries to
`kinetra-runtime`. Keep the existing four-crate workspace and dependency
direction unchanged.

The first slice separates three concerns:

1. A **skill definition** performs a typed, side-effect-free transformation
   from one invocation value into one typed intent proposal in 0.2.0.
2. A **skill descriptor registry** exposes stable identity and declared
   capability requirements without storing actuator handles.
3. A **capability registry** derives a timestamped availability snapshot from
   local health, lifecycle, configuration, and mode evidence.

Authority, safety, permits, policy, HAL dispatch, verification, and receipts
remain exclusively in the existing trusted execution path. Registration or
discovery never grants physical authority.

## Proposed contracts

The exact Rust names may be refined during implementation, but these semantic
boundaries are normative.

### Skill definition

A statically typed skill contract has an invocation type and an intent type. It
does not use `Any`, primitive string dispatch, or a device trait object. Core
domain code does not interpret serialized maps; future Python, ROS, Zenoh, or
local-IPC adapters may serialize the same typed contract at the edge.

```rust,ignore
pub trait Skill {
    type Invocation;
    type Intent;
    type Error;

    fn descriptor(&self) -> &SkillDescriptor;

    fn propose(
        &self,
        invocation: &Self::Invocation,
        context: SkillContext,
    ) -> Result<IntentProposal<Self::Intent>, Self::Error>;
}
```

`SkillContext` carries immutable identity, deadline, and capability-availability
evidence only. It does not expose a runtime, policy, permit, device, queue,
network client, or arbitrary service locator.

The initial concrete proof is one motion skill that produces `MotionIntent` and
then enters the already-tested V0.1 orchestrator. A skill cannot directly
produce `MotionAction`.

### Skill descriptor

`SkillDescriptor` contains stable typed metadata:

- `SkillId` and a validated revision;
- an immutable, construction-bounded list of required `CapabilityId` values;
- whether cancellation is supported;
- no executable callback, device handle, transport address, or opaque JSON.

Descriptors are discovery metadata, not authority evidence.

### Intent proposal

`IntentProposal<I>` binds a typed intent to:

- one invocation identity;
- one `SkillId` and revision;
- one `IntentId`;
- the principal and owning session;
- the requested `CapabilityId`;
- proposal time and deadline.

The existing motion request path must consume this evidence without allowing
the caller to substitute capability, principal, session, or intent identity.
Authority still decides whether the proposal may proceed.

### Capability descriptor and availability

A capability descriptor names one semantic effect and its static constraints.
It may reference device identities but never exposes their handles.

Availability is a timestamped evaluation, not a mutable boolean:

```text
CapabilityAvailability
├── capability id
├── evaluated_at
├── status: Available | Unavailable(reason)
├── device health evidence
├── lifecycle evidence
├── operating-mode evidence
└── configuration revision
```

Initial unavailability reasons are closed and typed: unknown capability,
unhealthy device, invalid lifecycle state, operating-mode restriction, missing
configuration, and stale evidence. Resource exhaustion is reserved for the
resource milestone and must not be guessed in 0.2.0.

## Bounded registry behavior

Both registries allocate fixed capacity during construction and never grow
while serving discovery or resolving a skill invocation. Registration rejects:

- zero capacity;
- duplicate IDs;
- descriptors whose bounded requirements exceed configured limits;
- a skill that references an unknown capability;
- capacity exhaustion.

Lookups are local and synchronous. The first implementation may use linear
search over a small preallocated slice; it must not add a hash-map dependency
or claim scale that has not been measured.

Discovery snapshots are deterministically ordered by typed ID rather than by
registration race or hash iteration. Registration is configuration-plane work,
so bounded insertion cost is preferable to unstable externally visible order.

Registry mutation is configuration-plane work. The actuator-owning control loop
receives an immutable availability snapshot and never waits for registry locks,
network discovery, or skill execution.

## 0.2.0 slice versus later 0.2.x work

The first implementation deliberately admits one invocation to one typed intent
proposal. That is the smallest complete proof of the missing semantic boundary,
not a claim that every real skill contains one physical step.

Bounded multi-intent coordination, progress, cancellation across child
executions, and recovery remain required later in 0.2.x. Their design must be
based on evidence from the single-intent path and must define parent/child
identity, partial completion, and cancellation authority before adding a batch
or workflow API. The 0.2.0 trait must not expose an unbounded iterator or `Vec`
as a shortcut to that future design.

## Event and replay boundary

The end-to-end 0.2 slice has an explicit semantic prefix:

```text
SkillInvoked
    -> CapabilityEvaluated
    -> IntentProposed
    -> existing Requested / Authority / Safety / ... path
```

The invocation reserves its `ExecutionId` and `IntentId` before evaluation so a
failed semantic attempt remains causally addressable without claiming that an
intent was accepted.

Capability unavailability and skill failure are not authority or intent-safety
rejections. The approved implementation therefore adds distinct `Skill` and
`Capability` execution stages plus typed `SkillFailed` and
`CapabilityUnavailable` failure reasons. An unavailable capability records its
evaluation and a matching terminal receipt without emitting `IntentProposed` or
`Requested`; a skill transformation failure records no request either.

Replay must bind the request to the selected skill, invocation, exact
capability-availability evidence, and intent proposal rather than merely
accepting a later request with matching IDs. It must also reject a semantic
terminal receipt whose stage, reason, or authoritative occurrence time differs
from the preceding failure evidence.

These events extend causal evidence; they do not turn replay into skill
re-execution. Deterministic skill replay is a later capability and would require
capturing every skill input and versioned dependency.

## Crate and dependency impact

If approved, implementation adds modules inside existing crates:

- `kinetra-core`: semantic skill, invocation, intent-proposal, capability, and
  availability contracts;
- `kinetra-runtime`: fixed-capacity skill/capability registries and the bridge
  into motion admission;
- `kinetra-sim`: only end-to-end proof using existing simulated hardware;
- `kinetra-cli`: optional inspection output, with no domain rules.

No external dependency, async runtime, transport, macro framework, dynamic
library loader, or new crate is proposed.

## Why a platform crate is deferred

The current synchronous `MotionControlLoop` already states the platform
boundary: deployment code must own its thread, clock reads, wake-up mechanism,
priority, affinity, snapshots, and HAL. There is not yet a concrete Linux or
hardware target with an SDK, build target, or ownership boundary that justifies
a new crate.

Creating a generic `kinetra-platform` now would mostly wrap `std::thread`, time,
and queues, encouraging a scheduler or middleware subsystem before requirements
exist. A future concrete adapter crate is justified only when it has a real OS,
vendor SDK, integration test target, and failure contract. It will depend
inward on core/runtime and will not move platform abstractions into them.

## Rejected alternatives

- **Generic string/JSON skill API:** loses compile-time intent boundaries and
  makes actuator-level values easy to smuggle through metadata when used as the
  domain contract. Serialization remains valid in a future edge adapter.
- **A heterogeneous `Any` registry:** makes discovery and invocation dependent
  on downcasts rather than domain contracts.
- **Async skill execution inside the control loop:** violates bounded local
  execution and makes safe behavior depend on external latency.
- **Capability availability as a boolean:** discards time, source, freshness,
  and the reason a capability cannot be used.
- **A new crate per primitive:** mirrors conceptual nouns without a dependency
  or ownership boundary.
- **A generic platform crate now:** creates framework surface without a concrete
  deployment target.

## Acceptance criteria

The first approved implementation is complete only when all of the following
are demonstrated:

1. A fixed-capacity registry rejects duplicates, unknown dependencies, and
   exhaustion without partial mutation.
2. Capability availability changes from typed local health/lifecycle/mode
   evidence and carries freshness information.
3. An unavailable or stale capability cannot produce an admissible intent
   request or any permit evidence, and its receipt remains distinct from an
   authority or safety rejection.
4. A concrete skill produces a typed `MotionIntent` without receiving a device,
   policy, permit, or runtime handle.
5. One integration test runs `skill invocation -> intent proposal -> authority
   -> safety -> policy -> HAL -> verification -> receipt` against
   `SimMobileBase`.
6. Causal replay rejects substitution of skill, invocation, capability, or
   proposal identity and rejects mismatched semantic terminal evidence.
7. Registry service paths are bounded, local, synchronous, and dependency-free.
8. Discovery order is deterministic regardless of registration order.
9. Public contracts are documented, behavior-tested, formatted, checked,
   lint-clean with warnings denied, and rustdoc-clean.

## Approval requested

Approval of this proposal authorizes the semantic modules described above. It
does not authorize a new crate, platform scheduler, transport, model runtime,
resource scheduler, or ROS/Zenoh integration.
