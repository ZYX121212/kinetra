# V0.3 managed model, learned policy, and simulation proposal

Status: **approved on 2026-09-02; V0.3.0 implemented; V0.3.1 stopped at its dependency gate**

## Decision

V0.3 makes `Model` a real Kinetra concept and proves one learned motion policy
without moving inference into the actuator-owning control path. It then proves
that the same trusted execution contracts work through MuJoCo.

The milestone is intentionally delivered in two evidence-complete releases:

```text
0.3.0  managed Model + CPU ONNX policy + deterministic SimMobileBase proof
0.3.1  MuJoCo MotionDevice adapter + cross-simulator contract parity
```

This was sequencing, not a reduction of the roadmap. The proposal defined full
V0.3.x completion only if both releases satisfied their acceptance criteria.
Because the conditional dependency gate failed, V0.3.x closes with V0.3.0 as
the qualified release and no V0.3.1 release claim; MuJoCo moves behind a future
process-boundary proposal.

## Why V0.3 is next

The current workspace has a strong trusted motion spine and completed Skill and
Capability contracts. It already has `ModelId` and `PolicyId`, but `ModelId` is
only an identifier. The following product questions from the vision still have
no executable answer:

- which exact model revision and artifact produced a candidate action;
- whether that model was loaded, validated, healthy, and eligible;
- what typed state and intent were used as inference input;
- whether inference completed before its exclusive deadline;
- whether an output was finite, shaped correctly, and within its semantic
  contract;
- why the runtime selected a model result or a deterministic fallback;
- whether replay can detect model, revision, input, result, or fallback
  substitution.

The existing `MotionExecutionOrchestrator` also owns a concrete
`MoveToPolicy`. Replacing it with a direct ONNX call would synchronously place a
foreign model runtime inside the control path and violate Kinetra's execution
invariants. V0.3 therefore introduces a completed-result handoff instead of a
blocking inference call.

`Resource` remains a V0.6 milestone. V0.3 declares bounded model runtime needs
and one configured execution target, but it does not schedule GPUs, arbitrate
accelerators, evict models, or admit competing workloads.

The previously listed serialized discovery schema is not a missing V0.2.2
runtime feature. It belongs with the agent-facing SDK and process boundary in
V0.4; freezing a wire representation before that ownership boundary exists
would make transport concerns drive the domain model.

## External-runtime findings

### ONNX Runtime

ONNX Runtime sessions expose model metadata and exact input/output type
information, so the adapter can validate names, element types, ranks, and fixed
dimensions when loading rather than trusting an application manifest alone.
Its execution-provider abstraction keeps the session API stable across CPU and
accelerators, but provider choice and priority are runtime configuration, not
domain semantics.

ONNX Runtime creates and manages thread pools, and its defaults can use one
worker per physical core. Therefore inference is not bounded control-loop work.
The first CPU adapter configures explicit thread counts and disables implicit
provider fallback. It uses fixed-shape, preallocated input/output storage and
I/O binding where supported.

Run termination is available, including from another thread, but it is treated
as best-effort resource cleanup rather than proof that a deadline was met.
Kinetra's authoritative rule is simpler: a result completed at or after the
exclusive deadline is late and can never become a policy candidate, even if
the backend eventually returns success.

Rust support is a community binding rather than an official Microsoft language
binding. V0.3.0 pins `ort 2.0.0-rc.10`, disables default download/copy features,
and enables only `std` plus explicit dynamic loading; it declares Rust 1.81 and
therefore preserves the workspace Rust 1.85 contract. The native macOS runtime
qualified in this review is ONNX Runtime 1.23.2. Version 1.22.0 completed the
fixture inference but aborted during process teardown on Apple Silicon/macOS 15,
matching upstream issue 25038, and is explicitly rejected for this deployment.
The newer runtime remains compatible with the binding's requested C API through
ONNX Runtime's append-only C API contract. Kinetra adapter code contains no
`unsafe`; raw C binding types do not appear in Kinetra public APIs, and builds
do not download a native runtime.

### MuJoCo

MuJoCo separates immutable `mjModel` from mutable per-simulation `mjData` and
preallocates runtime working memory when those structures are created. A
simulation is serial over time; parallel sampling uses one mutable `mjData` per
thread while sharing a read-only model.

That ownership model maps cleanly to Kinetra: one `MujocoMotionDevice` owns one
mutable simulation state and is moved into one actuator-owning control loop.
The adapter writes controls explicitly before stepping. It does not install
MuJoCo's global control callback, because a global callback would weaken local
ownership and make multiple instances interfere.

MuJoCo can terminate the process on fatal native errors by default and assumes
compatible model/data pointers. The Rust binding spike must therefore prove
RAII ownership, error conversion, version compatibility, and non-fatal handling
for every operation Kinetra uses. The dependency audit also found that
`mujoco-rs 6.0.0+mj-3.12.0` requires Rust 1.95 and the 4.x/5.x releases require
Rust 1.88, all above the declared workspace MSRV. `rusty_mujoco 0.4.0` does not
publish an MSRV and has a different safety/maturity tradeoff. No MuJoCo binding
is selected by this proposal. If no reviewed safe wrapper satisfies both the
API and compatibility boundary, `0.3.1` stops at the proposal gate; Kinetra
will not add raw unsafe FFI, silently raise the core MSRV, or weaken the
repository invariant merely to claim MuJoCo support.

The V0.3.1 dependency audit reached that stop condition on 2026-09-02. Neither
reviewed wrapper provides a recoverable error result for `mj_step`, while
MuJoCo documents fatal native errors as process-terminating unless a non-returning
native recovery handler is installed. See the
[V0.3.1 MuJoCo dependency-gate audit](audit-0.3.1-mujoco-dependency-gate.md).

The adapter is headless. Rendering, a viewer, MJX training, environment suites,
and a general MJCF abstraction are out of scope.

## Architectural invariants added by V0.3

1. A model backend never receives a device, permit, authority grant, command
   safety object, or actuator handle.
2. Foreign inference never runs inside `MotionControlLoop::cycle` or another
   actuator-owning control call.
3. The control path may inspect only an already completed, bounded model result;
   it never waits for one.
4. A model result is bound to one inference identity, model revision, policy,
   intent, state source/version, input observation time, and exclusive
   deadline.
5. Late, malformed, non-finite, wrong-lineage, unavailable, or backend-failed
   inference can never produce a model policy action.
6. Every model action still passes command safety and permit authorization.
7. Model failure selects one declared deterministic fallback; it never retries
   automatically or silently changes execution provider.
8. Model load, validation, eligibility, inference, selection, rejection, and
   fallback are recordable and causally replayable.
9. Model health and lifecycle state have a single authoritative owner.
10. A simulator instance and its mutable state have exactly one writer.
11. Simulation and real hardware continue to implement the same domain HAL;
    no MuJoCo or ONNX type crosses into `kinetra-core`.
12. Backend cancellation may reclaim work, but only timestamped completion and
    validation evidence determines whether a result was eligible.

## V0.3.0 domain contracts

### Identity and immutable metadata

`kinetra-core` adds typed values rather than backend strings or unqualified
integers:

```text
InferenceId
ModelRevision                 non-zero monotonic release revision
ModelArtifactDigest           fixed 32-byte content digest
ModelBackendId                identity of a configured backend implementation
ModelExecutionTargetId        configured CPU/accelerator target identity
ModelDescriptor
ModelLatencyContract
ModelRuntimeRequirements
ModelFallback
```

`ModelDescriptor` binds:

- model identity and revision;
- immutable artifact digest;
- backend and configured execution-target identities;
- maximum input and output byte counts;
- maximum inference duration;
- a motion-policy contract revision;
- declared fallback policy identity.

`ModelRuntimeRequirements` is declarative evidence only in V0.3. It may state
fixed CPU-thread and memory ceilings plus an optional target identity. It does
not reserve or schedule those resources; `Resource` will turn declarations into
admission decisions in V0.6.

### No universal tensor API

Kinetra does not invent a tensor serialization format. The first model contract
is deliberately typed for the proven vertical slice:

```text
MotionModelInput
  inference_id
  intent_id + exact MotionIntent
  state_source + state_version
  observed_at + valid_until
  exact PlanarPose
  requested_at + exclusive deadline

MotionModelOutput
  inference_id
  completed_at
  candidate MotionAction
```

ONNX tensor names, shapes, element types, layout, normalization constants, and
buffer bindings belong to the ONNX adapter configuration. The adapter converts
only between that private schema and the typed motion contract.

### Lifecycle and eligibility

One model instance follows this bounded state machine:

```text
Registered -> Loading -> Loaded -> Validating -> Ready
                              \-> Failed
Ready -> Degraded -> Ready
Ready | Degraded | Failed -> Unloading -> Unloaded
```

`Ready` is the only state eligible to begin inference. `Degraded` may retain an
already loaded backend for diagnostics, but it cannot start new work until a
fresh successful health evaluation returns it to `Ready`. `Failed` and
`Unloaded` cannot be revived without a new load generation. No state transition
is inferred from elapsed wall time alone. The replayable readiness proof binds
the timestamped transition to health carrying source, version, observation
time, and validity.

Loading and validation happen outside control execution. Validation proves:

- artifact digest and descriptor revision;
- exact private ONNX input/output schema;
- fixed bounded buffer sizes;
- one known-answer test vector with finite output;
- configured backend and execution target;
- latency qualification evidence for the declared deployment class.

A known-answer test is correctness evidence, not a production latency
guarantee. Deployment latency qualification remains separately timestamped.

### Inference outcome

Every accepted inference request ends in exactly one typed receipt:

```text
Completed          finite, schema-valid output before deadline
DeadlineMissed     completion absent or at/after exclusive deadline
BackendFailed      backend returned a named adapter failure
InvalidOutput      shape/domain/non-finite validation failed
ModelUnavailable  lifecycle or health prohibited start
Cancelled          work cleanup requested before a usable result existed
```

`Cancelled` never means the model stopped instantaneously. It means no result
from that inference identity may be selected. A later backend return is retained
as discarded evidence where observable.

## V0.3.0 runtime split

### Soft-real-time inference side

`kinetra-runtime` adds a synchronous `MotionInferenceRunner<B>` generic over a
core inference-backend contract. The platform calls it on a model worker, not
on the actuator thread. It owns:

- one loaded backend session;
- fixed input/output buffers sized during validation;
- one active inference identity;
- model lifecycle and health state;
- bounded inference receipt storage.

It does not create a Tokio runtime, hidden worker pool, cloud call, scheduler,
or unbounded queue. ONNX Runtime may use its explicitly configured internal
CPU workers, which remain entirely on the inference side.

The core backend trait is intentionally narrow: load/validate/infer/cancel and
health observation over typed model inputs and outputs. Backend-specific errors
are converted to named adapter failures before entering runtime receipts.

### Control-side completed-result handoff

After motion admission, the orchestrator can produce a `MotionModelInput` and
record `ModelInferenceRequested`. Another platform-owned worker executes it.
The actuator side later receives one already completed `ModelInferenceReceipt`
through a bounded handoff supplied by deployment code.

The orchestrator gains a model-aware dispatch entry point that performs only
bounded local checks:

```text
completed receipt
  -> exact inference/model/revision/policy/intent/state lineage
  -> completed_at < inference_deadline
  -> result validity at policy-selection time
  -> finite typed MotionAction
  -> record model selection
  -> existing command safety
  -> existing permit use
  -> existing HAL dispatch
```

It does not call the backend. The existing rule-based `dispatch` remains
available and source-compatible.

### Deterministic fallback

The V0.3.0 learned motion policy declares the existing bounded
`MoveToPolicy` as its model fallback. Missing, late, failed, invalid, stale, or
wrong-lineage model evidence records the exact rejection and selects that
specific rule policy. The fallback output receives a fresh `ActionId`, uses the
same authoritative state snapshot, and still passes command safety.

If the rule policy or subsequent control stages fail, the existing verified
`ControlledStop` path remains authoritative. Model fallback does not consume an
extra permit use merely because inference failed; only the selected physical
action consumes authority.

There is no automatic model retry, alternate execution-provider search, or
reuse of a previous inference result.

## V0.3.0 ONNX adapter boundary

A new `kinetra-onnx` adapter crate is justified because it has a native model
runtime dependency, independent build/link requirements, and a reusable backend
API. Its dependency direction is:

```text
kinetra-core <- kinetra-onnx
kinetra-core <- kinetra-runtime
kinetra-core <- kinetra-sim

kinetra-core + kinetra-runtime + kinetra-sim + kinetra-onnx <- kinetra-cli
```

`kinetra-onnx` may depend on a reviewed safe Rust ONNX Runtime binding. It may
not depend on `kinetra-runtime`, own a device, create a permit, or expose ONNX
types outward. `package.metadata.kinetra` declares the adapter layer and only
`kinetra-core` as an allowed Kinetra dependency.

The first adapter supports:

- CPU execution only;
- one fixed-shape `f32` motion-policy input and output contract;
- explicit intra-op/inter-op thread settings;
- one session and one in-flight run per runner;
- preallocated input/output buffers and I/O binding where the selected binding
  proves safe reuse;
- exact schema and known-answer validation during load;
- best-effort run termination after cancellation/deadline;
- no custom operators, downloads, remote models, dynamic shapes, batching,
  provider fallback, GPU, TensorRT, or Python.

The model artifact used by tests is committed as a small deterministic fixture
with its digest, generator source, license/provenance note, input/output schema,
and known-answer vectors. A binary without reproducible provenance is rejected.

## V0.3.0 events and replay

Model readiness is not assigned a fake physical `ExecutionId`: loading occurs
before an execution exists. Instead, each eligible inference receipt embeds one
Copy `ModelEligibilityEvidence` value containing the exact descriptor,
`Validating -> Ready` generation transition, validation evidence, and
source/version/time-bounded health evidence. Execution-scoped Copy events then
record domain evidence, not backend objects:

```text
ModelInferenceRequested
ModelInferenceCompleted | ModelInferenceRejected
ModelPolicySelected | ModelFallbackSelected
```

The bounded model registry and runner expose registration, current lifecycle,
validation, and health to platform observability. Causal execution replay
validates the embedded readiness proof at the original request time. This
keeps global model lifecycle evidence out of the physical execution event
namespace while still making eligibility replayable.

The existing `PolicyProduced` event remains the join into command safety. For a
model-selected action, replay requires its `ActionId`, policy, state lineage,
and production time to match the preceding model-selection evidence. For a
fallback action, replay requires the declared fallback identity and exact model
rejection cause.

Replay rejects at least:

- model/revision/digest/backend/target substitution;
- inference identity reuse;
- changed intent or state source/version;
- request before model eligibility;
- completion before request or at/after the deadline;
- success after cancellation;
- malformed/non-finite output represented as completed;
- model selection from a failed, stale, late, or wrong-lineage receipt;
- fallback without a rejection cause or using an undeclared fallback policy;
- changed action between model selection, `PolicyProduced`, command safety,
  permit use, and dispatch;
- required retained-event loss.

Replay validates recorded causality. It does not rerun ONNX and does not claim
bit-identical inference across backends or hardware.

## V0.3.0 physical proof

The committed CPU ONNX fixture runs through the real adapter and existing
`SimMobileBase`:

```text
Skill -> Intent -> Authority -> Intent Safety
      -> ONNX inference outside control loop
      -> completed-result selection inside bounded control path
      -> Command Safety -> Permit -> SimMobileBase
      -> Observation -> Verification -> Receipt -> Replay
```

Separate physical integration tests prove:

1. an on-time valid model output moves and reaches a verified outcome;
2. an excessive model velocity is clamped by command safety before HAL;
3. a late model result is rejected and the declared rule policy is used;
4. malformed or non-finite output cannot become `PolicyProduced`;
5. backend failure selects the declared rule fallback;
6. stale or substituted state lineage rejects the model result;
7. a failed fallback still enters the existing verified controlled-stop path;
8. replay rejects model and action substitution.

## V0.3.1 MuJoCo adapter boundary

A separate `kinetra-mujoco` crate isolates native simulator linking and avoids
burdening the lightweight deterministic simulator. It depends only on
`kinetra-core` plus one reviewed safe MuJoCo wrapper.

```text
kinetra-core <- kinetra-mujoco
kinetra-core + kinetra-runtime + kinetra-mujoco <- integration tests / CLI
```

The initial adapter is one headless differential-drive mobile base, not a
general robotics framework. It:

- loads one reviewed MJCF fixture at initialization;
- validates actuator, joint, body, sensor, and frame mappings once;
- owns one immutable model and one mutable data instance;
- implements the existing `MotionDevice` contract;
- converts `DispatchableAction<MotionAction>` into explicit actuator control;
- steps only from its owning thread;
- emits `MotionObservation` in `ClockDomain::Simulation`;
- checks non-finite state, incompatible time, step failure, and acknowledgement
  causality without partial Kinetra state commits;
- exposes no raw model/data pointer and installs no global callback;
- performs no rendering, UI, networking, training, or policy inference.

Cross-simulator contract tests run the same scenario vector against
`SimMobileBase` and `MujocoMotionDevice`. They compare domain-level invariants,
not identical trajectories:

- same dispatch identity and acknowledgement ordering;
- motion after a permitted non-stop action;
- verified stationary outcome after Stop;
- stale/mismatched/expired authority rejected before simulator mutation;
- one writer and monotonic simulation time;
- cancellation, watchdog, deadline, and emergency fallback reach verified safe
  settlement;
- the same learned-policy selection and command-safety evidence reaches either
  simulator unchanged.

## Crate and metadata changes requiring approval

The workspace grows from four to six crates across V0.3.x:

```text
crates/kinetra-onnx       V0.3.0 model adapter
crates/kinetra-mujoco     V0.3.1 simulation adapter
```

The engineering contract, workspace members, CLI allowed dependencies, and
machine-readable Kinetra metadata must be updated in the same reviewed changes.
Neither adapter changes the inward dependency direction.

No generic `kinetra-model`, `kinetra-policy`, or `kinetra-resource` crate is
created. Model domain contracts remain in core; lifecycle and inference
orchestration remain in runtime; native backends remain adapters.

## Implementation order

### V0.3.0

1. Add core identities, immutable model metadata, typed motion input/output,
   lifecycle, health, inference deadline, receipt, and backend contracts.
2. Add bounded model registry and lifecycle coordinator with deterministic
   fake-backend tests.
3. Add model request/completion/selection/fallback events and adversarial replay.
4. Add the completed-result control-side handoff while preserving existing
   rule-policy APIs and tests.
5. Perform the `ort` dependency/linking/license/unsafe audit, then add
   `kinetra-onnx` with `cargo add` and exact machine-readable metadata.
6. Commit the reproducible ONNX fixture and implement the CPU adapter.
7. Prove valid, clamped, late, failed, malformed, stale-lineage, fallback, and
   replay scenarios against `SimMobileBase`.
8. Run full quality gates and publish the V0.3.0 audit.

### V0.3.1

1. Perform the MuJoCo wrapper/linking/license/error-boundary/unsafe audit.
2. Add `kinetra-mujoco` and one headless differential-drive MJCF fixture.
3. Implement exact action mapping, simulation clock, acknowledgement, and
   observation behind `MotionDevice`.
4. Run cross-simulator trusted-path, failure, fallback, and learned-policy
   parity tests.
5. Run full quality gates and publish the V0.3.1 audit.

## V0.3.0 acceptance criteria

1. Model identity, revision, digest, backend, target, timing, health, lifecycle,
   requirements, and fallback metadata are typed, documented, and validated.
2. Model input is bound to exact intent and state lineage; output is bounded,
   finite, timestamped, and tied to one inference identity.
3. Only `Ready` models begin inference and illegal lifecycle transitions fail
   without partial mutation.
4. Inference executes outside the actuator-owning control path; no control API
   waits for a backend, worker, queue, future, network, or cloud service.
5. Completion at the exclusive deadline is late. Late or cancelled work can
   never produce a candidate even if the backend later returns.
6. Every selected model action passes existing command safety, permit, HAL,
   observation, verification, receipt, and replay stages.
7. Every unusable model result selects exactly the declared deterministic rule
   fallback or enters a typed failure; there is no retry or silent provider
   fallback.
8. ONNX schema, fixed buffer bounds, digest, known-answer vector, and execution
   target are validated before readiness.
9. Kinetra's ONNX adapter contains no unsafe Rust and leaks no ONNX type into
   core or runtime APIs.
10. Events and replay prove lifecycle, eligibility, inference lineage,
    selection, rejection, fallback, and final physical action without rerunning
    the model.
11. Real CPU ONNX integration proves all eight physical scenarios above on
    `SimMobileBase`.
12. Existing V0.1 and V0.2.1 APIs and 265 tests remain green.
13. Every service path has bounded storage and work appropriate to its execution
    zone; backend allocation/threading is confined to the inference side and
    explicitly documented.
14. Formatting, workspace checks, Clippy with warnings denied, all tests,
    rustdoc with warnings denied, model-fixture provenance verification, and the
    architecture metadata checker pass.

## V0.3.1 acceptance criteria

1. `MujocoMotionDevice` implements the existing HAL without public MuJoCo types.
2. One adapter instance exclusively owns one mutable simulation state; there is
   no global callback or shared writer.
3. Model load, mapping, native-version, and error behavior are validated before
   the device becomes available.
4. Simulation time is explicit and monotonic; mixed/backdated clocks fail before
   device mutation.
5. Cross-simulator contract tests prove the domain invariants listed above,
   including verified Stop for cancellation and runtime triggers.
6. The learned ONNX policy traverses the identical trusted execution path on
   MuJoCo without model or simulator handles entering the control contract.
7. Kinetra's MuJoCo adapter contains no unsafe Rust and leaks no MuJoCo type
   inward.
8. Existing deterministic simulation remains the fast default test path.
9. Full Rust gates and native-adapter integration tests pass on a documented,
   reproducible MuJoCo environment.
10. The core/runtime MSRV remains 1.85 unless a separate compatibility decision
    is approved; an adapter-specific higher MSRV must be explicit and must not
    be misrepresented as whole-workspace 1.85 support.

## Explicitly out of scope

- training, fine-tuning, gradients, replay-buffer learning, or model export;
- a universal tensor type or tensor serialization protocol;
- perception models, images, point clouds, audio, or bulk-data transport;
- GPU/NPU scheduling, model eviction, batching, dynamic shapes, or concurrent
  inference;
- TensorRT, CUDA, CoreML, OpenVINO, remote inference, Python, or custom ONNX ops;
- a generic simulation world, renderer, viewer, Gym API, MJX, or mass-parallel
  environments;
- automatic model retry, provider search, silent CPU fallback, or hot update;
- resource arbitration, process supervision, shared memory, ROS 2, or Zenoh;
- real hardware support or functional-safety certification.

## Research sources

- [ONNX Runtime execution providers](https://onnxruntime.ai/docs/execution-providers/)
- [ONNX Runtime C API and session metadata](https://onnxruntime.ai/docs/api/c/struct_ort_api.html)
- [ONNX Runtime thread management](https://onnxruntime.ai/docs/performance/tune-performance/threading.html)
- [ONNX Runtime I/O binding](https://onnxruntime.ai/docs/performance/tune-performance/iobinding.html)
- [ONNX Runtime run termination](https://onnxruntime.ai/docs/api/c/struct_ort_1_1_run_options.html)
- [Community Rust `ort` session API](https://docs.rs/ort/latest/ort/session/struct.Session.html)
- [`ort` crate release metadata](https://crates.io/crates/ort)
- [MuJoCo simulation and ownership model](https://mujoco.readthedocs.io/en/stable/programming/simulation.html)
- [MuJoCo model/data overview](https://mujoco.readthedocs.io/en/stable/overview.html)
- [MuJoCo runtime types](https://mujoco.readthedocs.io/en/stable/APIreference/APItypes.html)
- [`mujoco-rs` crate release metadata](https://crates.io/crates/mujoco-rs)

## Approval boundary

Approval authorizes the V0.3.x architecture, the two adapter crates, inward
metadata changes, and the implementation sequence above. It does not authorize
any excluded feature, an unsafe exception, a resource scheduler, or moving
foreign inference into the control path.
