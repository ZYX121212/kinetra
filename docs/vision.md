# Vision

## Definition

Kinetra is a production-oriented, AI-native runtime for intelligent machines,
implemented with a trusted Rust core and polyglot integration edges.

The runtime answers questions that are not naturally expressed by a generic
message graph:

- What body and devices does this machine own?
- What is known about the robot and its world, and how fresh is that knowledge?
- What models and policies are active, healthy, and eligible to run?
- What capabilities and skills can an agent invoke?
- What physical outcome is the agent requesting?
- Is the request authorized and safe in the current state?
- Which component owns each scarce resource and actuator?
- What happens when an agent, policy, model, process, or network fails?
- What command was issued, what physically happened, and can it be replayed?

## First-class concepts

### Device

A physical or simulated source of observations or physical effects. Device
ownership is explicit, and actuator access is never exposed to agents or skills.

### State

Versioned, timestamped knowledge about the robot, task, and world. State is not
an unqualified global cache and does not contain copied bulk sensor streams.

### Model

A managed inference component with identity, version, backend, device placement,
resource needs, latency contract, health, and fallback metadata.

### Policy

A bounded transformation from state plus an approved intent to a candidate
action. A policy declares timing, resource, priority, and fallback contracts.

### Skill

An agent-facing capability that interprets a high-level invocation and produces
one or more typed intents. A skill cannot own or directly command hardware.

### Intent

A structured proposal describing a desired physical outcome. It describes what
is wanted, not actuator-level implementation details.

### Capability

A discoverable statement of what the robot can currently do, including
requirements and constraints. Capability availability may change with health,
configuration, resources, and operating mode.

### Resource

An owned or scheduled finite resource such as CPU, GPU, NPU, memory, a camera,
or a motor bus. Resource management is a later milestone, not a V0.1 feature.

### Safety

Layered runtime guards that can allow, clamp, reject, interrupt, or fail closed.
They complement lower-level certified and physical safety systems.

### Episode

The causal record of a task: observations, state versions, model and policy
versions, invocations, intents, safety decisions, actions, acknowledgements,
physical observations, errors, recovery, and outcomes.

## Product principle

```text
AI proposes. Kinetra authorizes, bounds, executes, verifies, and records.
```

Rust is an implementation tool for the trusted boundary, not the product
definition. Python, C++, CUDA, TensorRT, ONNX Runtime, ROS 2, Zenoh, and vendor
SDKs are expected integration surfaces.


## Autonomous embodied intelligence

The long-term goal is a robot that observes, plans, invokes skills, checks physical
results, and revises its plan within bounded task and safety constraints. External
GPT integration, context assembly, task/long-term/experience memory, and a real
robot qualification path are specified in
[the embodied-intelligence vision and implementation goals](embodied-intelligence-vision.md).
That document preserves the original concept and distinguishes future capability
from current implementation. The trusted execution chain and dependency rules
remain authoritative; this vision does not approve new crates or deployment edges.

## Simulation-first autonomous learning

The next requested capability is reference-driven skill creation: understand a
goal such as "dance", research relevant material, adapt it to the available body,
trial a bounded candidate in simulation, revise it from measured feedback,
execute through the trusted path, and retain evidence for later tasks.
The initial proposed body reuses the simulated mobile base; video understanding
and other bodies retain separate milestones. This direction targets progressively
broader embodied intelligence; a dance demonstration is not evidence of AGI.

The [autonomous-learning simulation proposal](proposal-0.9-autonomous-learning-simulation.md)
defines the proposed boundaries, implementation order, and acceptance criteria.
Its architecture was approved on 2026-10-05. The starter text-to-planar-simulation
loop is implemented as described below; memory, video imitation and broader
learning retain separate acceptance criteria.


### Reference-driven planar learning checkpoint (2026-10-05)

The approved learning spine now has a local simulation implementation: real model
research tools fetch bounded public text; the model submits reference-bound timed
candidates; an independent trial produces actual feedback; revisions consume the
same original budget; only the exact passed candidate can enter the trusted formal
simulation execution path. Successful episodes are persisted and reopened for
causal replay before declaring completion. Live DeepSeek execution and controlled
candidate rejection/revision have been observed.

This closes the starter text-to-planar-simulation loop, not general intelligence
or arbitrary dance mastery. Video/pose imitation, music timing, collision-aware
choreography, durable failure episodes, restart, cross-task experience admission
and physical commissioning remain explicit implementation goals. See the
[current checkpoint](audit-0.9-reference-learning-simulation.md) for limits and evidence.
