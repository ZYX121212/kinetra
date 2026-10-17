# V0.4.2 bounded bulk-data implementation audit

Date: 2026-09-04

Status: **implementation slice complete; cross-process transport remains out of scope**

The user-approved V0.4.2 slice adds the first Physical-AI data-plane contract
without changing the trusted actuator path or the V1 local IPC schema.

## Implemented

- Workspace and portable crates are version `0.4.2`.
- `kinetra-core` defines `BulkDataKind`, generation-checked opaque handles,
  bounded shapes, SHA-256 digest metadata, provenance, state version, frame,
  observation time, and exclusive validity.
- `kinetra-core` also defines the transport-neutral qualification boundary:
  `BulkDataNamespace`, `BulkDataPoolGeneration`,
  `BulkDataTransportReference` bound to `RuntimeGenerationId`, and replayable
  borrowed/copied/fallback transport receipts. These types carry metadata only
  and do not map bytes.
- `BulkDataModelInput` carries only an inference identity, descriptor, request
  time, and exclusive deadline. It contains no pool, lease, pointer, device, or
  actuator handle.
- `BulkDataModelReceipt` retains exact descriptor/digest lineage for either
  successful model-side consumption or a typed deterministic fallback, and
  supports exact-input replay checks without involving an actuator.
- `kinetra-runtime` provides a fixed `N × M` byte pool. All slots and byte
  storage are allocated during construction; capacity and conversions are
  checked.
- Slot ownership is explicit: `Free -> Writing -> Published -> Leased ->
  Free`. A published-but-unread slot is never overwritten. A full pool returns
  `BulkDataAcquireError::NoAvailableSlot`.
- Producers can publish only non-empty complete payloads. Publication computes
  the digest and validates descriptor timing before exposure.
- Readers receive an immutable, non-`Send` lease. Exact handle generation,
  source, kind, descriptor equality, freshness, and model deadline checks run
  before bytes are exposed. Multiple readers may share one publication; only
  the last lease drop releases the slot.
- `BulkDataModelSchema` and `copy_for_model` perform the adapter-side schema,
  shape, bounded-length, scratch-capacity, and post-copy digest checks before
  returning private model bytes.
- Deterministic tests cover digest publication, empty/oversized writes,
  exhaustion, generation recycling, stale descriptor rejection, model-side
  deadline rejection, descriptor-preserving reads, private scratch copying,
  schema mismatch, fallback receipt creation, and exact-input replay checks.

## Verification

The following gates pass for the portable workspace:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo deny --offline check
python3 tools/check_architecture_metadata.py
```

The excluded native MuJoCo worker remains governed by its existing
time-bounded advisory exception and native qualification process. V0.4.2 does
not add a native dependency or transport dependency.

## Deliberate non-claims

This audit does not claim hard real-time behavior, cross-process zero-copy,
shared-memory ownership, image decoding, tensor execution, or automatic
fallback orchestration. The new transport-neutral types are qualification
contracts only; platform adapters still require the approved V0.4.3 evidence
gate. The actuator-owning control path remains compact and does not wait for or
copy bulk payloads.
