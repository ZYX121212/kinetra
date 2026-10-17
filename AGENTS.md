# Kinetra engineering contract

This file applies to the entire repository. All implementation work must
preserve the product vision and architectural invariants below.

## Product boundary

Kinetra is an AI-native runtime for Physical AI. It is not a Rust rewrite of
ROS 2 and must not grow by cloning topic, node, service, discovery, networking,
or visualization systems that can be integrated behind adapters.

The long-term first-class concepts are:

```text
Device  State  Model  Policy  Skill  Intent
Capability  Resource  Safety  Episode
```

The first implementation spine is:

```text
Skill -> Intent -> Authority -> Intent Safety -> Policy
      -> Command Safety -> Device -> Verification -> Receipt
```

## Non-negotiable invariants

1. Agents and models never receive a device or actuator handle.
2. Skills produce typed intents and never bypass the trusted execution path.
3. Policy output is checked again before reaching a device.
4. The process that owns an actuator is its only writer.
5. Control paths never synchronously wait for AI, network, cloud, telemetry, or
   another service.
6. Real-time and soft-real-time paths use bounded queues, bounded work, and
   preallocated storage where applicable.
7. State used for a decision carries time, version, source, and validity.
8. Bulk sensor payloads are referenced by handles; they are not copied into a
   general-purpose state snapshot.
9. Every externally visible action has a timestamp and causal identifier.
10. Safety decisions and physical outcomes are observable and recordable.
11. Simulation and real hardware implement the same domain contracts.
12. Runtime safety complements rather than replaces certified hardware safety,
    safety PLCs, drive protection, mechanical limits, or emergency stops.
13. Avoid global mutable state and unbounded queues.
14. Unsafe Rust is forbidden unless this contract is explicitly amended with a
    reviewed safety case.
15. Public APIs require documentation and behavioral tests.

## Dependency direction

```text
kinetra-core <- kinetra-runtime
kinetra-core <- kinetra-sim
kinetra-core <- kinetra-onnx
kinetra-core <- kinetra-hardware
kinetra-core + kinetra-runtime + kinetra-sim + kinetra-onnx <- kinetra-cli
kinetra-core + kinetra-protocol + kinetra-runtime <- kinetra-agent
kinetra-agent <- kinetra-worker
kinetra-agent <- kinetra-supervisor
kinetra-core + kinetra-protocol + kinetra-agent <- kinetra-openai
kinetra-openai <- kinetra-supervisor
```

- `kinetra-core` contains domain contracts only. It must not depend on Tokio,
  simulation engines, model backends, transports, or vendor SDKs.
- `kinetra-runtime` orchestrates domain contracts. It must not depend on a
  concrete simulator, hardware vendor, ROS 2, or Zenoh.
- `kinetra-sim` implements simulation adapters and may depend on core contracts.
- `kinetra-onnx` adapts one reviewed native inference runtime to core model
  contracts. It must not depend on runtime, simulation, or a device API.
- `kinetra-hardware` owns physical-device adapter implementation and device-owner
  guards. It depends inward on core contracts, never runtime, simulation, or
  agent code. Vendor and transport dependencies require separate review.
- `kinetra-cli` is an entry point. Business and domain rules do not live there.
- `kinetra-agent` is the public Agent adapter. It may depend on protocol and
  runtime contracts but owns no authentication, transport socket, device, or
  actuator implementation.
- ROS 2, Zenoh, TensorRT, Python, and vendor integrations belong in future
  adapter crates and may depend inward; core crates never depend outward.

- The approved public visual Agent process proposal permits worker and supervisor
  to compose `kinetra-agent` at their entry points. Agent remains socket-,
  authentication-, backend- and device-free; platform remains core/protocol-only.
  This does not approve the separate CLI-to-Agent or supervisor-to-runtime edges.

Each crate declares machine-readable `package.metadata.kinetra` with its layer
and currently allowed Kinetra dependencies. Any dependency change must update
that declaration and be checked against this graph in the same review.

Do not create a new crate merely to mirror a conceptual noun. Split a crate
only when there is a real API, build-target, dependency, reuse, or ownership
boundary. Directory and crate changes require an approved architecture proposal.

## Rust rules

- Express domain concepts with structs, enums, and validated newtypes rather
  than primitive strings, integers, or booleans.
- Library/API errors are named and typed. Application entry points add context.
- Production paths do not use bare `unwrap()`.
- Keep module internals private and expose narrow stable interfaces.
- Synchronous blocking work never runs on an async executor thread.
- A dedicated thread on ordinary Linux is not automatically hard real-time;
  documentation and claims must be precise.
- New dependencies are added with `cargo add`, then reviewed for their place in
  the dependency graph and their effect on control paths.

Before handing off Rust changes, run:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

The approved real GPT autonomous simulation proposal permits `kinetra-openai`
as a non-control model adapter depending inward on core, protocol, and agent only,
and supervisor composition of that adapter. Provider HTTP/TLS, credentials and
JSON remain there; it owns no actuator, device, permit or local control loop.
Persistent autonomous simulation and bounded task/context extensions follow
`docs/proposal-0.8-real-gpt-autonomous-simulation.md`; approval is not live API,
Memory, physical-hardware, camera, or completion evidence.

The approved simulation-first autonomous learning proposal is
`docs/proposal-0.9-autonomous-learning-simulation.md`. It permits bounded
reference-linked candidates, existing-crate research/task interfaces, isolated
simulation trials, and scoped experience storage. It adds no crate or dependency
edge. New vendor dependencies, video backends, bodies, and training backends
still require their specified review. Candidate compilation, budget reservation,
and recorded reference metadata are not trial, execution, learning, or AGI evidence.

The approved Runifold adoption is specified in
`docs/proposal-0.10-runifold-brain.md`. It extends the existing model-adapter
boundary with provider-neutral Runifold model/provider dependencies and local
simulation composition, with no new Kinetra dependency edge. The model adapter and supervisor
declare Rust 1.88; domain/control crates retain Rust 1.85. Core, runtime, Agent and device owners never depend on Runifold.
