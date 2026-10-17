# V0.3 native dependency readiness audit

Audit date: 2026-09-02

## Decision

V0.3.0 accepts `ort = 2.0.0-rc.10` for the isolated `kinetra-onnx`
adapter, with default features disabled and only `std` and `load-dynamic`
enabled. It preserves the workspace Rust 1.85 minimum because both `ort` and
`ort-sys` declare Rust 1.81. `sha2 = 0.11.0` declares Rust 1.85.

The adapter does not download or bundle ONNX Runtime. A deployment supplies an
explicit native-library path. The locally qualified macOS artifact is ONNX
Runtime 1.23.2 arm64 from the official Python wheel:

```text
SHA-256 92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7
```

ONNX Runtime 1.22.0 is rejected for Apple Silicon/macOS 15: inference passed,
but process teardown aborted with the mutex failure tracked by upstream issue
[microsoft/onnxruntime#25038](https://github.com/microsoft/onnxruntime/issues/25038).
The adapter binding requests C API revision 22; the qualified newer runtime is
valid under ONNX Runtime's
[append-only C API compatibility rule](https://github.com/microsoft/onnxruntime/blob/main/docs/C_API_Guidelines.md).

## Dependency and trust boundary

`kinetra-onnx` depends inward only on `kinetra-core`. Its runtime dependency
closure adds `ort`, `ort-sys`, dynamic loading, ndarray support required by the
selected binding feature, and SHA-256 support. The adapter has no dependency on
`kinetra-runtime`, a simulator, Tokio, a transport, a vendor device SDK, or
Python. `kinetra-runtime` appears only as a development dependency for native
contract tests.

`ort`, `ort-sys`, and the native ONNX Runtime necessarily contain unsafe FFI.
Kinetra's own adapter, model core, and model runner contain no `unsafe`, and the
workspace continues to set `unsafe_code = "forbid"`. No `ort` or C API type is
part of a Kinetra public signature. This is an audited foreign-runtime boundary,
not a claim that the transitive native stack is memory-safe Rust.

Both `ort`/`ort-sys` and `sha2` declare `MIT OR Apache-2.0`. The native ONNX
Runtime distribution remains subject to its own upstream license and deployment
review.

## Execution behavior

- Dynamic initialization occurs only during explicit model load.
- Artifact SHA-256, fixed names/types/shapes, configured CPU target, and a known
  answer are validated before readiness.
- CPU intra-op threads come from typed runtime requirements; inter-op threads
  are fixed to one; no provider fallback is configured.
- Native allocation and worker activity remain on the inference side. The
  actuator control API never calls the backend or waits for it.
- Best-effort native termination is cleanup only. A Kinetra timestamp at or
  after the exclusive deadline is always late.
- `f64` domain values are range-checked before conversion to the private `f32`
  tensor schema; non-finite or out-of-range data becomes `InvalidOutput`.

## Reproducible fixture

The committed `motion_delta_v1.onnx` artifact is 260 bytes and has SHA-256:

```text
12aaefeb373a15a23dcbff24f2dcdbdc37be0f3b65eab651b9058085e83d47b4
```

Its generator, exact schema, known-answer vector, and provenance are retained
under `crates/kinetra-onnx/tools` and `crates/kinetra-onnx/resources`.

## Qualification commands

```bash
KINETRA_ONNXRUNTIME_LIBRARY=/absolute/path/to/libonnxruntime.1.23.2.dylib \
  cargo test -p kinetra-onnx --test native_motion

KINETRA_ONNXRUNTIME_LIBRARY=/absolute/path/to/libonnxruntime.1.23.2.dylib \
  cargo test -p kinetra-sim --test onnx_motion
```

Without that environment variable, portable workspace tests explicitly skip
native execution. They do not pretend that a native runtime was qualified.

Relevant upstream behavior is documented in ONNX Runtime's
[execution-provider](https://onnxruntime.ai/docs/execution-providers/),
[threading](https://onnxruntime.ai/docs/performance/tune-performance/threading.html),
and [run-termination](https://onnxruntime.ai/docs/api/c/struct_ort_1_1_run_options.html)
documentation.
