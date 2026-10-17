# V0.5 state-store implementation audit

Status: **bounded field store, world-entity catalog, aggregate read views, publication evidence, and core lineage contract implemented**  
Audit date: 2026-09-04

## Scope

This audit records the first code slice from the
[remaining-vision proposal](proposal-0.5-remaining-vision.md): a bounded
single-writer store for typed state fields. It intentionally does not claim
that the full heterogeneous RobotState/WorldState read model is complete;
the local agent edge is audited separately in the semantic runtime tests.

## Implemented contracts

| Requirement | Evidence | Result |
|---|---|---|
| Typed field identity | `kinetra-core::StateFieldId` | Proven |
| Explicit field owner | `StateFieldDescriptor { field_id, source }` | Proven |
| Fixed capacity | `BoundedStateStore<T, CAPACITY>` preallocates descriptor/value slots | Proven |
| Single-writer enforcement | Publication rejects a snapshot from another `StateSourceId` | Proven |
| Monotonic lineage | Equal or regressed `StateVersion` is rejected | Proven |
| Freshness semantics | Reads return `Fresh` or `Stale`; clock errors are typed | Proven |
| Missing values | Registered-but-unpublished fields return `Absent` | Proven |
| Unknown values | Unregistered fields return `UnknownField` | Proven |
| Robot/world separation | `RobotStateStore` and `WorldStateStore` wrappers expose distinct APIs | Proven |
| Bounded aggregate views | `StateViewPolicy`, `RobotStateView`, `WorldStateView` validate fixed field lists | Proven |
| Fresh coherent read | A view rejects absent, stale, duplicate, and incomparable-clock fields | Proven |
| Exact view lineage | Core `StateViewLineage` retains ordered field, source, version, observation, and validity evidence | Proven |
| Heterogeneous lineage validation | `StateViewLineage::validate_at` rejects duplicate fields, mixed clocks, invalid validity, and stale context | Proven locally |
| Model/policy context binding | `StateViewBinding<8>`, `ModelStateInput<8>`, `BoundModelStateInput`, and `PolicyOutput::with_state_context` carry bounded multi-field lineage; adapter payloads must match the exact binding | Proven locally |
| Heterogeneous inference worker | `ModelStateInferenceBackend` and `MotionInferenceRunner::run_state` gate typed payload inference on ready lifecycle, health, model identity, and an exclusive completion deadline | Proven locally |
| Heterogeneous model transport evidence | `ModelStateTransportLineage`, `ModelStateTransportInput`, and `ModelStateTransportReceipt` preserve bounded lineage, causal identities, and deadline outcomes without copying payload bytes | Proven locally |
| Episode publication evidence | Recording-aware accepted robot/world publications append `StatePublished` metadata without copying state or bulk bytes | Proven locally |
| Semantic world entities | `WorldEntityRecord` validates class, geometry, confidence, provenance, version, and freshness | Proven locally |
| Bounded world scene | `WorldEntityCatalog` enforces one retained owner per entity, capacity, monotonic scene revision, all-fresh views, and atomic fixed-size perception-frame commits | Proven locally |
| World-entity Episode evidence | Accepted entity publications append `WorldEntityPublished` metadata without copying geometry or bulk bytes | Proven locally |
| Model input lineage binding | `MotionModelInput::new_with_lineage` carries and validates exact view lineage | Proven locally |
| Policy output lineage binding | `MoveToPolicy::evaluate_with_lineage` carries and validates exact view lineage | Proven locally |
| Agent-facing semantic edge | Bounded local invocation ledger exposes typed Motion/Gripper requests and receipts without device handles | Proven locally |
| Control-path boundedness | Publish/read use fixed arrays and no waits or external dependencies | Proven by code review |

## Tests

The runtime unit tests cover:

- owner mismatch and version regression;
- fresh versus stale reads at the exclusive validity boundary;
- absent versus unknown fields;
- fixed registration capacity and zero-capacity construction.
- exact ordered field lineage returned by a fresh aggregate view.
- `ModelStateInput<8>` binds all heterogeneous field lineage to one request
  instant and rejects time substitution or an empty inference window.
- `BoundModelStateInput` rejects a typed payload whose state binding was
  substituted after the view was captured.
- transport lineage envelopes reject sparse, duplicate, stale, and
  mixed-clock metadata; result receipts reject completions at the exclusive
  deadline and preserve terminal causal times.
- perception frames reject empty input, duplicate entities, mixed observation
  instants, and capacity exhaustion without partially changing the catalog.
- accepted publication provenance is recorded without copying the state value.

The complete workspace quality gate passes:

```text
cargo fmt --all -- --check       pass
cargo check --workspace --all-targets  pass
cargo clippy --workspace --all-targets -- -D warnings  pass
cargo test --workspace --all-targets  pass (all targets, 0 failed)
```

## Deliberate limitations

- The current store is homogeneous per instance (`T`); it is a bounded field
  store primitive, not a heterogeneous reflection map.
- The robot/world field stores remain homogeneous per instance; a
  heterogeneous field schema/catalog is not implemented yet.
- The existing motion backend wire still consumes the fixed one-field model
  input. `ModelStateInput<8>` and `BoundModelStateInput` now define and verify
  the metadata/payload binding for a heterogeneous adapter, and
  `MotionInferenceRunner::run_state` applies the same lifecycle/health/deadline
  gate as motion inference. The transport-neutral metadata contract now
  preserves bounded lineage and terminal deadline evidence. Dedicated KTR
  message kinds and Protobuf conversion now carry the envelope; adapter-
  backend execution/output schemas remain an explicit next gate; metadata-only
  model request/result Episode events are now bounded and replay-validated,
  with the first ONNX tensor payload contract in the adapter layer.
- No resource lease or parallel admission is inferred from state publication.

These limitations are explicit. They prevent the foundation from being
mistaken for a completed world model and leave the next architecture gate
focused on binding typed values/bulk handles to the validated model envelope
and its cross-process evidence.

## Next Gate A work

1. Add a concrete backend-facing heterogeneous adapter and map its payload
   schema onto the reviewed request/result evidence wire.
2. Extend the local world-entity catalog to heterogeneous field schemas and
   cross-process Episode wire; the bounded semantic entity path is implemented
   and locally replay-recordable.
