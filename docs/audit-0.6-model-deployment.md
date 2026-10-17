# V0.6 local model deployment audit

Status: **bounded local load, update, unload, and rollback ownership implemented**  
Audit date: 2026-09-06

This slice turns model lifecycle accounting into executable domain and runtime
contracts without moving model work into an actuator owner. It adds one local,
two-slot deployment owner: one active revision and one distinct warm rollback
revision. Model backends remain private inference-worker objects, and agents,
skills, policies, and devices receive no backend or actuator handle.

## Implemented contracts

| Requirement | Evidence | Result |
|---|---|---|
| Explicit backend cleanup | `ModelInferenceBackend::unload` and runner `Unloading -> Unloaded/Failed` transitions | Proven locally |
| Monotonic lifecycle time | Runner transitions and the deployment owner reject backdated or cross-clock operations, including across rollback and receipt overwrite | Proven locally |
| Bounded deployment state | `ModelDeploymentManager<B, INFERENCE_RECEIPT_CAPACITY, DEPLOYMENT_RECEIPT_CAPACITY>` owns fixed active/rollback slots and a fixed receipt ring | Proven locally |
| Exclusive lifecycle admission | `acquire_model_deployment_resource` accepts only a registered exclusive `Compute` resource and never waits or queues | Proven locally |
| Ready-before-cutover update | Candidate load, immutable validation, and fresh health complete before the active slot changes | Proven locally |
| Failure atomicity | Resource conflict, model mismatch, stale revision, occupied rollback slot, candidate failure, and zero-length operation leave revision selection unchanged | Proven locally |
| Warm rollback | Successful update retains the prior active runner; rollback rechecks generation, validation, readiness, and health at admission and cutover before swapping | Proven locally |
| Lifecycle ownership | Read-only runner access and manager-owned motion/state inference prevent unloading or replacing a selected runner through a borrowed handle | Proven locally and by compile-fail test |
| Explicit unload | Active and rollback slots are released only after their private backend unload succeeds | Proven locally |
| Causal audit evidence | `ModelDeploymentReceipt` binds correlation, execution, action, before/after snapshot, operation interval, exact lease evidence, and typed outcome | Proven locally |
| Evidence consistency | Committed and post-admission rejected operations require a lease; pre-admission rejections forbid fabricated lease evidence | Proven locally |
| Public API quality | New public contracts have rustdoc and behavioral tests; no dependency, wire schema, crate layer, or unsafe Rust was added | Proven |

## State and failure semantics

An initial load selects nothing until its candidate reaches `Ready`. An update
must target a strictly newer immutable revision and is rejected while the warm
rollback slot is occupied. A failed candidate is explicitly unloaded; failure
does not replace the active revision. After cutover, a health failure can mark
the active runner ineligible, but restoration still requires a new exclusive
deployment admission. Rollback swaps the retained runners rather than
reconstructing metadata or reloading the old artifact.

The fallback must still have fresh health evidence at the rollback start and
completion instants. Health that expires exactly at cutover is insufficient.
The deployment owner retains its latest operation time independently of the
receipt ring, including inference completions and active health failures. A
new operation cannot begin before that time or use another clock domain.
This also prevents a restored older runner from reopening its earlier timeline.

Inference goes through the manager's resource-checked motion/state entry points.
`active_runner` exposes immutable inspection only, so lifecycle methods cannot
be called through the view. Both unload operations use one implementation and
retain their coordinator lease until the backend cleanup call has returned.

Backend unload failure keeps the named revision selected but failed, so callers
cannot infer through it or report a successful release. An empty operation
window is rejected before any backend or deployment-state mutation. The
deployment resource is reservation evidence and grants neither an inference
backend nor an actuator handle.

## Deliberate boundary

This is a local synchronous deployment-worker primitive, not an OTA or fleet
deployment service. It does not itself perform I/O, distribute or sign artifacts,
authenticate peers, arbitrate resources across processes, perform percentage
rollouts, retry indefinitely, or execute on an actuator control path. The
bounded receipt ring is authoritative only for its retained local window.
The [deployment-journal slice](audit-0.6-deployment-journal.md) now adds bounded
persistence, evidence-loss detection, selection replay, and an offline
single-model physical Episode cross-check. Live transport, unified artifact
bundles, and automatic deployment restart remain future work. The separate
[incremental stream](audit-0.6-deployment-stream.md) now qualifies recovery of
recorded prefixes after abrupt process exit, without resuming model execution.

The manager supports one warm fallback by design. A second update requires the
caller to unload the retained rollback slot explicitly. Unloading the active
revision does not silently promote the fallback. These constraints keep state
selection deterministic and make every mutation visible.

## Behavioral evidence

Focused tests prove successful initial load, exact lease release, candidate
artifact rejection without cutover, successful update with warm retention,
active failure followed by rollback, resource conflict without backend entry,
occupied rollback-slot rejection, explicit active and rollback unload,
backend-cleanup failure, zero-window rejection before mutation, fixed-ring
overwrite order, exclusive-share-mode enforcement, and forged/missing lease
evidence rejection. Follow-up regression tests cover rollback health expiry
before and exactly at cutover, deployment clock fencing across receipt
overwrite and health failure, backdated upgrade, lifecycle changes after
inference, and resource-checked motion and heterogeneous inference through the
deployment owner. A compile-fail doctest checks that a reader cannot unload the
selected runner.

Verification of this hardening: workspace formatting, all-target check, strict
Clippy, and all-target tests pass; Cargo reports 631 passing cases. Three ONNX
native tests return early because `KINETRA_ONNXRUNTIME_LIBRARY` is not set, so
this run does not qualify native inference. The runtime compile-fail doctest,
warnings-as-errors rustdoc, Rust 1.85 workspace check, and architecture metadata
validation also pass. No model backend or wire-format implementation changed
in this hardening slice.
