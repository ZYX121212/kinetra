# V0.5 heterogeneous model-state wire audit

Status: **metadata wire, bounded Episode integration, and the first ONNX state backend implemented**

## Scope

This slice carries a bounded heterogeneous model request and its terminal
result across a KTR/Protobuf process boundary. It deliberately carries no
state values, tensor bytes, device handle, actuator authority, or erased
`Any` value.

## Evidence

| Requirement | Implementation | Evidence |
|---|---|---|
| Bounded lineage | `ModelStateTransportLineage` accepts at most 8 ordered fields and validates ownership-independent provenance, clocks, validity, duplicates, and freshness | Core transport tests |
| Causal request identity | `ModelStateTransportInput` carries model/revision, inference, execution, request time, deadline, and lineage | Core transport tests |
| Typed result status | `ModelStateTransportReceipt` distinguishes completed, backend failure, deadline miss, and unavailable outcomes | Core transport tests |
| Dedicated wire schema | `ModelStateInferenceRequest`, `ModelStateInferenceResult`, and dedicated `MessageKind` values 16/17 | Protocol contract tests |
| Strict conversion | Missing fields, malformed identifiers/timestamps, duplicate or excessive lineage, invalid backend codes, and late completion fail closed | Protocol conversion tests |
| Schema provenance | `src/wire.rs` is regenerated with exactly `protoc 35.1`; `CONTROL_V1_SCHEMA_SHA256` matches the reviewed proto bytes | Generator check and schema digest test |
| Concrete adapter payload | `OnnxStateTensorPayload` binds a fixed tensor kind/shape/element width and immutable bulk reference to `StateViewBinding`; `OnnxTensorReader` copies only into a caller-owned bounded buffer (maximum 16 MiB) | ONNX adapter contract tests |
| Concrete backend execution | `OnnxFixedStateBackend` validates `[1,6]` `Float32`, reads a bounded tensor, delegates the reviewed ONNX session, and returns a finite fixed 3-value output | Native fixture test when runtime is supplied; fail-closed unit tests |

## Current boundary

The wire transports metadata evidence only. The first concrete adapter payload
contract is now present in `kinetra-onnx`: it carries a generation-bound tensor
reference, exact shape, element type, and state lineage, while the bytes remain
in the bulk pool. The first fixed-shape state-model backend executes this
payload through the reviewed ONNX session and emits a finite typed output. The
remaining gate is broadening this contract to independently reviewed shapes
and output schemas without allowing the model worker to acquire actuator
authority.

## Quality gate

The full workspace gate passes after this state-backend contract change:

```text
cargo fmt --all -- --check       pass
cargo check --workspace --all-targets  pass
cargo clippy --workspace --all-targets -- -D warnings  pass
cargo test --workspace --all-targets  pass
architecture metadata check       pass
cargo deny --offline check        pass
```
