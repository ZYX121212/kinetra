# V0.4.1 process-isolated MuJoCo worker audit

Audit date: 2026-09-04

## Outcome

**GO for the 0.4.1 native qualification candidate under an approved,
time-bounded dependency exception.**

The approved candidate was implemented and its architecture, native behavior,
process containment, fixed bundle, portable workspace gates, and native
dependency checks pass. Exact `mujoco-rs 6.0.0+mj-3.12.0` unconditionally
depends on `paste 1.0.15`, reported as unmaintained by
`RUSTSEC-2024-0436`. The approved exception is recorded in the
[decision record](decision-0.4.1-paste-advisory-exception.md), is limited to
that single advisory and the excluded native worker, and must be reviewed and
removed by 2026-12-31.

This is an informational unmaintained advisory, not a reported vulnerability.
The candidate bundle remains excluded from the portable root workspace and
`SimMobileBase` remains the default accepted device. No other advisory,
source, license, or yanked-package policy is relaxed.

## Implemented boundary

The repository contains an explicitly excluded nested workspace at
`crates/kinetra-mujoco-worker`. It is executable-only, requires Rust 1.95, owns
its own lockfile, and is the only Kinetra package that depends on
`mujoco-rs`. Root workspace crates and the supervisor remain native-free.

The candidate uses the existing V1 protocol and shares the deterministic
worker's bounded endpoint/control-owner source. Only private support is
substituted:

```text
fixed MJCF -> pre-ready MuJoCo validation -> one model + one mutable MjData
           -> differential-drive mapping -> existing MotionDevice contract
           -> observation -> verification -> receipt
```

Model/data construction occurs on the eventual control thread before
discovery readiness. That thread retains the unique mutable native data for
the generation. There is no generic model path, renderer, callback, raw FFI,
unsafe Kinetra code, public MuJoCo type, shared simulator object, or root
dependency edge.

## Exact candidate inputs and outputs

| Artifact | SHA-256 |
|---|---|
| Official MuJoCo 3.12.0 universal macOS DMG | `8410882d724c3637b935dc0482b0de90efed44b17bbcfcb4a165ee46285a4865` |
| `mujoco-rs 6.0.0` crates.io archive | `d666a32cb2b6563fc486e7ce3127be87e4fb13c26b898dbf10cb7f9723054d4e` |
| Official framework dylib | `9ce81586927bc230f33329e4938ff21c92abd6c22f465f191bc1d80d79b30ad3` |
| Fixed MJCF | `0cd97622ac45c42966a1b7df9baa6793e29a97920c0f44726574eaf8d6012294` |
| Candidate native lockfile | `7e70d0b59835276e46d58f19d33020650c8fcb00591a68829c83e8d63165fd24` |
| Candidate release worker | `25cf46adbc5968a74286ae88bf184cb1a5fa77abd1ad17bd311224f8c46575ef` |
| Portable root lockfile | `8ef00952e9a5a53ffed9cbfbaea2b487c92ef8c8f42fa9d6143852f9c2aa4c12` |

The final candidate lock resolves exactly
`mujoco-rs 6.0.0+mj-3.12.0`. Default wrapper features are disabled. Its only
direct runtime dependencies are `bytemuck 1.25.2`, `log 0.4.34`, and
`paste 1.0.15`; `pkg-config 0.3.34` is build-only on Unix. The final native
worker does not depend on `kinetra-onnx`; actual ONNX execution remains the
separate V0.3 external-inference boundary.

The qualification script assembled this non-release candidate at:

```text
/private/tmp/KinetraMuJoCo-v0.4.1-candidate-clean
```

The bundle contains only the worker, the unchanged signed framework, the
MuJoCo license, and third-party notices. The framework is universal
`x86_64/arm64`, has Team Identifier `EQHXZ8M8AV`, carries hardened-runtime
flags, and passed strict signature validation. The worker has exactly one
qualified MuJoCo install name and one rpath:

```text
@rpath/mujoco.framework/Versions/A/libmujoco.3.12.0.dylib
@executable_path/../Frameworks
```

Its other direct dynamic dependencies are the same audited macOS system
libraries used by the existing process binaries: `libSystem.B.dylib` and
`libiconv.2.dylib`. Runtime uses no `DYLD_LIBRARY_PATH` or
`DYLD_FRAMEWORK_PATH`.

## Behavioral evidence

The native qualification passed:

- 35 native unit/contract tests, including pre-ready version/digest/shape
  validation, mapping rejection, actual straight/turn/Stop physics, an eligible
  external model-receipt selection through command safety, and a 20,000-step
  fixed-storage/time/warning soak;
- two process tests proving a verified 0.10 m Skill execution and a causally
  replayable cancellation with verified physical Stop;
- three additional clean process repetitions, each with exact endpoint cleanup
  and reaping;
- one qualification-feature test invoking the real safe MuJoCo fatal-log path:
  only the child exited with code 1, the parent survived and reaped it, the
  event stream remained incomplete, and no terminal physical evidence was
  fabricated;
- an invocation against the assembled bundle with 48 retained events,
  `Verified`, requested `x = 0.100000 m`, observed `x = 0.097202 m`, stationary
  velocity, clean exit, and successful reap.

The model-selection test deliberately consumes an already-completed eligible
receipt at the established actuator-side boundary. V1 has no model-receipt wire
message, so this audit does not claim that ONNX inference ran inside the worker
or traversed V1. Actual ONNX Runtime inference remains the V0.3 qualification.

## Gate results

Portable workspace gates passed on both the installed toolchain and Rust 1.85:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets                  # 409 passed
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo +1.85.0 check --workspace --all-targets
cargo +1.85.0 clippy --workspace --all-targets --all-features -- -D warnings
cargo +1.85.0 test --workspace --all-targets           # 409 passed
python3 tools/check_architecture_metadata.py            # 10 Kinetra crates
cargo deny --config deny.toml --offline check           # passed; root stays strict
```

The normal and all-feature `kinetra-supervisor` dependency trees are identical,
contain no MuJoCo, ONNX, runtime, simulator, or worker dependency, and hash to
`3cb89a2b414b419d82931fb9c90c8ebd0588e15fc3314c855fa65da051839ab3`.
The root lockfile contains no `mujoco-rs`, `bytemuck`, or `paste` package.

The fixed-bundle script passed Rust 1.95 fmt, locked check, warnings-denied
clippy, all native tests, repeated process tests, fatal injection, release
build, and Mach-O/bundle checks. An additional all-feature Rust 1.95 clippy run
also passed.

The release-blocking command is:

```text
cargo deny --config crates/kinetra-mujoco-worker/deny.toml \
  --manifest-path crates/kinetra-mujoco-worker/Cargo.toml --offline check
```

It reports:

```text
RUSTSEC-2024-0436: paste 1.0.15 - no longer maintained
no patched versions
paste -> mujoco-rs -> kinetra-mujoco-worker
advisories FAILED
```

The root configuration stays strict because the native candidate is excluded;
the native command opts into its dedicated configuration containing only the
approved single-advisory exception.
A later online refresh attempt hit an external Git/HTTP2 transport error; an
offline recheck against the already refreshed local advisory database passed
for the root and reproduced the same native failure.

## Acceptance disposition

| Criterion | Result |
|---|---|
| Exact wrapper/native version, confinement, licenses | Passed except the denied unmaintained transitive dependency |
| Official digest-pinned fixed bundle and loader rules | Passed |
| Portable root baseline remains native-free | Passed; 406-test baseline preserved and 3 differential-policy tests added |
| Executable-only excluded package | Passed |
| Pre-ready fixed-model validation | Passed |
| One process/generation/control owner/model/data | Passed |
| No unsafe/raw FFI/public MuJoCo in Kinetra source | Passed |
| Trusted path, both safety stages, model selection, observation, verification, Stop | Passed with the documented external-ONNX boundary |
| Actual native fatal containment without fabricated receipt | Passed |
| All root and native release gates | Passed with the approved, time-bounded `paste` advisory exception |

The technical qualification is now **GO for the 0.4.1 native qualification
candidate**, subject to the exception's review/remove-by date and the existing
process-isolation boundary. This is not a blanket release of unreviewed native
dependencies: the candidate remains excluded from the portable root workspace.

## Required decision for any continuation

The following decision was approved on 2026-09-04:

1. allow only `RUSTSEC-2024-0436` for the excluded native worker, with review
   and removal by 2026-12-31;
2. keep all other advisory, source, license, and yanked-package policies
   unchanged;
3. repeat the exact dependency and native qualification if the exception is
   renewed or removed.

See [the decision record](decision-0.4.1-paste-advisory-exception.md). The
candidate must not be promoted into the root workspace or production hardware
path without a fresh architecture and supply-chain review.

## Environment

```text
macOS 26.6.2 (25G83), arm64
root MSRV: Rust 1.85.0
native toolchain: Cargo/Rust 1.95.0
installed validation toolchain: Rust 1.96.0
cargo-deny 0.20.2
MuJoCo 3.12.0 official signed universal framework
```

Primary dependency evidence:

- [RustSec RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html)
- [mujoco-rs 6.0.0 manifest](https://github.com/davidhozic/mujoco-rs/blob/6.0.0/Cargo.toml)
- [Fixed fixture record](research-0.4.1-mujoco-fixture.md)
- [Approved V0.4.1 proposal](proposal-0.4.1-process-isolated-mujoco-worker.md)
