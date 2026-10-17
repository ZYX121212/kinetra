# V0.3.0 completion audit

Audit date: 2026-09-02

## Outcome

V0.3.0 makes `Model` executable without turning Kinetra into a model server or
placing foreign inference in the actuator-owning control path. The workspace
now contains five crates; `kinetra-onnx` is the only new adapter boundary.
The conditional V0.3.1 `kinetra-mujoco` work was subsequently stopped at its
approved dependency gate; see the
[MuJoCo dependency-gate audit](audit-0.3.1-mujoco-dependency-gate.md).

The implemented split is:

```text
external inference worker:
  typed input -> managed Ready model -> ONNX -> bounded receipt

actuator owner:
  completed receipt -> eligibility/lineage/deadline checks
  -> learned action or exact rule fallback
  -> command safety -> permit -> HAL -> observation -> verification -> receipt
```

The backend has no device, permit, authority, safety, or actuator handle. The
control-side model entry point has no backend, worker, queue, future, network,
or cloud handle.

## Evidence

| Contract | Evidence |
|---|---|
| Immutable model identity | Typed model/revision/digest/backend/target/policy/requirements/fallback descriptors and validation tests |
| Readiness | `Validating -> Ready`, known-answer validation, and versioned health are bound into `ModelEligibilityEvidence` carried by eligible receipts |
| Bounded inference side | Fixed receipt ring, one mutable backend owner, explicit CPU thread count, no hidden Kinetra worker or queue |
| Exact model input | Execution, intent identity and value, state source/version/value/time/validity, request time, and exclusive deadline |
| Fail-closed selection | Missing readiness, stale or substituted lineage, late completion, cancellation, invalid output, and backend failure cannot select a learned action |
| Deterministic fallback | One declared `MoveToPolicy`; no retry or provider search; rule-fallback failure enters verified `ControlledStop` |
| Safety spine | Model and fallback outputs both re-enter `PolicyProduced`, command safety, finite permit use, HAL, observation, verification, and receipt |
| Replay | Exact inference receipt, readiness, rejection, selected action/policy/state, and `PolicyProduced` join; adversarial action substitution is rejected |
| Real adapter | CPU-only fixed-shape ONNX session, explicit dynamic library, SHA-256, schema and known-answer validation, best-effort cancellation |
| Physical proof | The real ONNX fixture moves, is command-clamped, stops, verifies, and causally replays on `SimMobileBase` |
| Failure matrix | Runtime/native tests cover deadline boundary, backend failure, out-of-range private tensor input, receipt substitution, absent readiness, fallback failure, and replay tampering |

Lifecycle evidence is intentionally not assigned a fabricated physical
`ExecutionId` during model load. Instead, the eligible inference receipt embeds
the immutable descriptor, exact ready transition, validation, and health. The
execution replay verifies that proof at the original request timestamp.

## Dependency decision

`ort 2.0.0-rc.10` is exactly pinned with default features disabled and explicit
dynamic loading. The workspace Rust 1.85 minimum is unchanged. ONNX Runtime
1.23.2 is the qualified Apple Silicon/macOS 15 runtime; 1.22.0 is rejected for
that deployment. See the
[native dependency readiness audit](audit-0.3-native-dependency-readiness.md).

Machine-readable dependency metadata is checked against actual Cargo
dependencies by `tools/check_architecture_metadata.py`. The resulting inward
graph is:

```text
kinetra-core <- kinetra-runtime
kinetra-core <- kinetra-sim
kinetra-core <- kinetra-onnx
kinetra-core + kinetra-runtime + kinetra-sim + kinetra-onnx <- kinetra-cli
```

## Verification gates

The following gates pass for workspace version `0.3.0`:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo +1.85.0 check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
python3 tools/check_architecture_metadata.py
shasum -a 256 crates/kinetra-onnx/resources/motion_delta_v1.onnx
```

The portable workspace reports 288 passing test targets, including native test
functions that explicitly return as skipped when no runtime path is supplied.
Separate qualification with the audited ONNX Runtime 1.23.2 dylib executes two
native adapter tests and the real ONNX-to-`SimMobileBase` integration test.

## Boundary of the claim

V0.3.0 is not a training framework, universal tensor API, model scheduler,
remote inference system, GPU runtime, hard-real-time inference guarantee, or
functional-safety certification. ONNX Runtime may allocate and use native
threads on the external inference side. Certified hardware safety remains
outside and authoritative.

V0.3.0 remains the completed release claim. V0.3.1 did not become a release:
its dependency audit rejected the available in-process wrapper boundary, so no
MuJoCo adapter or cross-simulator parity claim was added.
