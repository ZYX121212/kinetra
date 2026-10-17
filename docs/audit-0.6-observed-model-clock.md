# V0.6 observed model operation timing

Audit date: 2026-09-07

## Scope and result

`MotionInferenceRunner` now offers `load_and_validate_observed`, `run_observed`,
`run_state_observed`, and `unload_observed`. These APIs sample a trusted host
clock around synchronous backend operations instead of requiring a caller to
predict their completion timestamps. The existing explicit-timestamp APIs
remain available for deterministic execution.

This is an inference-side prerequisite for live model bootstrap, not a claim
that the executable worker now deploys models. `ModelDeploymentManager` still
uses explicit operation timelines, and the default process profile still runs
the rule policy. Observed deployment lease accounting, worker bootstrap,
cross-process motion-model receipt transport, and end-to-end model-linked physical
Episodes remain follow-up work.

## Time and failure contract

- Load and unload sample after backend success or failure. Successful load
  returns the actual loading, loaded, validating, and ready timeline.
- Validation health starts at validation entry. Its fixed exclusive validity
  deadline must still cover actual readiness; consuming that window during
  loading or validation cannot produce a ready generation.
- Core eligibility now accepts same-generation health observed before the
  ready transition, provided its validity interval covers that transition.
  It preserves the original observation time, source, and version. Future,
  foreign-clock, expired, and wrong-generation health remains invalid. This
  replaces the old assumption that validation entry and readiness are the
  same instant; no wire fields or dependency edges change.
- Motion and heterogeneous requests check actual entry time, health, identity,
  bound state freshness, and exact resource evidence before calling the backend.
  Requests whose deadline or state validity expired in the queue never enter
  inference. State requests predating readiness cannot be admitted retroactively.
- Completion is sampled after inference returns. A successful backend result
  arriving at or beyond the exclusive deadline cannot become a usable output.
  Motion receipts retain actual outcome times in their existing bounded ring.
- Clock regression or a changed clock domain returns a typed error, not an
  action or a fabricated timestamped inference receipt. The host must report
  the clock failure separately and let the control-side deadline/fallback act.
- Clock failure during lifecycle work leaves the generation non-ready at its
  last trustworthy transition. Once the clock recovers, the owner can mark it
  failed and explicitly unload. Backend cleanup failures remain owned and
  retryable; they are not mistaken for released resources.

The clock callback is a trusted, nonblocking host dependency. These methods do
not interrupt a stuck native call, provide hard-real-time guarantees, renew
health, or move inference onto the actuator-owning thread. Control must continue
to enforce its own independent deadline and safety path.

## Verification

Fifteen runner tests use a backend that advances a shared test clock during
its operation, plus adversarial clock samples. This distinguishes pre-call
predictions from post-call observations without wall-clock sleeps. Coverage
includes successful motion and state inference, exact-deadline and late output,
queued expiry, stale health/state, missing and retained resource leases, load failure,
load/validation budget exhaustion, clock regression/domain changes, and cleanup
failure/recovery. A core behavioral test checks health/readiness interval
binding, including exclusive expiry and generation substitution.

The native motion qualification test now uses `Instant` around actual ONNX
load, inference, and explicit unload. It still requires an explicitly supplied
`KINETRA_ONNXRUNTIME_LIBRARY`. An absent native library is not execution proof;
portable tests retain the existing explicit early-return behavior for the four
native-dependent cases.

For this audit the native library was supplied separately in a temporary
directory, without installing Python packages or changing the system runtime.
The exact upstream [PyPI 1.23.2 distribution](https://pypi.org/project/onnxruntime/1.23.2/#files)
is `onnxruntime-1.23.2-cp312-cp312-macosx_13_0_arm64.whl`:

```text
wheel SHA-256  b8f029a6b98d3cf5be564d52802bb50a8489ab73409fa9db0bf583eabb7c2321
dylib SHA-256  92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7
```

The dylib matches the V0.3 native audit exactly; macOS signature verification
also passes. Other CPython wheel variants do not have the same dylib hash and
were not used for execution. The three native ONNX adapter tests pass, including
the revised actual-clock test and typed heterogeneous tensor inference. The
separate ONNX-driven simulation test also passes through movement, stop,
verification, and causal replay. Only the revised adapter test uses the new
observed-clock path; this is not a claim of a live model-driven process profile
or hardware qualification.

Full-suite qualification exposed a separate test-only race: parallel deployment
recording fixtures could obtain the same wall-clock nonce and collide under
`create_new`. The fixture now retries exclusive creation with a bounded suffix;
it never removes or overwrites another fixture's file. A deterministic regression
test supplies the same nonce twice and verifies the first file remains intact.

Qualification commands (the full native-enabled run additionally sets
`KINETRA_ONNXRUNTIME_LIBRARY` to the extracted, hash-verified dylib):

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo +1.85.0 check --workspace --all-targets
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo test -p kinetra-runtime --doc
python3 tools/check_architecture_metadata.py
cargo deny --offline check
DOCS_RS=1 cargo clippy --manifest-path crates/kinetra-mujoco-worker/Cargo.toml --all-targets -- -D warnings
```

Final native-enabled workspace qualification passes **724 tests**, with all four
native-dependent cases executing rather than returning early. Formatting,
all-target check, warning-denied Clippy, Rust 1.85.0 compilation, warning-free
API docs, the runtime compile-fail doctest, byte-for-byte pinned DTO generation,
11-crate architecture metadata, and offline dependency checks also pass.
The excluded MuJoCo worker passes `DOCS_RS=1` Clippy; that last check is
compile-only, not native simulator execution. Logs and the qualified native
library are retained in `/tmp/kinetra-observed-clock.zPJjLx/` for this session.

There are no new dependencies, crates, production module boundaries, unbounded
queues, control-path I/O, unsafe Rust, or actuator handles. The runner remains
within its existing lifecycle/inference orchestration responsibility; the
additional test fixture is colocated within the approved model test boundary.
The full Physical AI runtime vision remains open.
