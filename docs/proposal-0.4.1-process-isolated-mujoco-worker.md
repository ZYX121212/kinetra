# V0.4.1 process-isolated MuJoCo worker proposal

Status: **approved for implementation on 2026-09-03**

Qualification outcome: **GO for the native qualification candidate under the
approved, time-bounded `paste` advisory exception**. See the [V0.4.1 audit](audit-0.4.1-mujoco-worker.md) and [decision record](decision-0.4.1-paste-advisory-exception.md).

Proposal date: 2026-09-03

## Decision requested

Authorize one fail-closed MuJoCo qualification slice as Kinetra `0.4.1`:

```text
supervisor
    |
    | existing bounded local V1 protocol
    v
kinetra-mujoco-worker process
    |
    | complete trusted execution spine and one local control owner
    v
fixed differential-drive MJCF -> one MuJoCo model -> one mutable data instance
```

This is not approval for an in-process MuJoCo library, arbitrary MJCF loading,
rendering, training, a generic simulator API, or a real-hardware safety claim.
It authorizes a binary-only simulated-device adapter whose native failure domain
is the already-qualified V0.4.0 worker process boundary.

The checkpoint remains fail-closed. If the exact dependency (including the
approved exception), fixed-bundle, failure-containment, trusted-path-parity,
or licensing gates below fail, V0.4.1 ends with a NO-GO audit and Kinetra
continues to use `SimMobileBase`.

## Current dependency decision

The V0.4 planning document named an earlier candidate. The current exact pair
to qualify is:

| Component | Exact candidate | Constraint |
|---|---|---|
| Cargo requirement | `mujoco-rs = "=6.0.0"` | `default-features = false`; exact core version |
| Resolved wrapper | `mujoco-rs 6.0.0+mj-3.12.0` | exact lockfile package identity |
| Native engine | MuJoCo `3.12.0` | official, digest-verified distribution |
| Native toolchain | Rust `1.95.0` | isolated from the Rust 1.85 root workspace |
| Wrapper license | `MIT OR Apache-2.0` | compatible with Kinetra's dual license |
| MuJoCo license | Apache-2.0 | notices and redistribution obligations recorded |

The inspected crates.io archive SHA-256 is:

```text
d666a32cb2b6563fc486e7ce3127be87e4fb13c26b898dbf10cb7f9723054d4e
```

With default features disabled, the wrapper's direct runtime dependencies are
`bytemuck`, `log`, and `paste`; Unix builds also use `pkg-config` as a build
dependency. The following wrapper features are forbidden in V0.4.1:

- `auto-download-mujoco`;
- `ffi-regenerate`;
- `renderer`, `renderer-winit-fallback`, `viewer`, and `viewer-ui`;
- `cpp-viewer`.

Cargo version requirements do not use SemVer build metadata to select a
package. `cargo add` therefore records the exact core requirement `=6.0.0`; the
separate native lockfile and an audit assertion must prove that it resolved to
the paired package `6.0.0+mj-3.12.0`, not merely assume that from the manifest.

The Cargo build must never download or select a native engine implicitly. The
official macOS 3.12.0 DMG was inspected and contains no static archive; it
provides a signed universal `mujoco.framework` with one x86_64/arm64 dynamic
library. Building MuJoCo from source would introduce a materially different
compiler and third-party dependency trust surface, so it is not an implicit
fallback.

The first macOS slice therefore uses one fixed application-relative bundle:

```text
KinetraMuJoCo/
  bin/kinetra-mujoco-worker
  Frameworks/mujoco.framework/
  licenses/LICENSE-MUJOCO
  licenses/THIRD_PARTY_NOTICES-MUJOCO
```

At build time an absolute `MUJOCO_DYNAMIC_LINK_DIR` points to a temporary link
directory derived from the already verified framework. The Kinetra package
adds exactly one fixed load path,
`@executable_path/../Frameworks`; the resulting Mach-O dependency remains the
framework's own versioned
`@rpath/mujoco.framework/Versions/A/libmujoco.3.12.0.dylib`. Runtime launch does
not receive `DYLD_LIBRARY_PATH`, `DYLD_FRAMEWORK_PATH`, or a caller-controlled
loader path.

Bundle assembly verifies the DMG digest, the framework library digest, both
architectures, the `3.12.0` install name, the Google Developer ID signature,
the final executable rpath, and the bundled licenses. Cargo never downloads,
copies, patches, or re-signs the framework.

The framework is loaded by macOS before worker code can validate its version or
hash. These checks therefore establish qualification provenance, not resistance
to an attacker who can modify the installed bundle. V0.4.1 requires the bundle
to be installed read-only for the runtime account and makes no code-signing,
notarization, sandbox, or hostile-local-filesystem claim. Those deployment
controls need a later security proposal.

The currently published official macOS universal distribution has SHA-256:

```text
8410882d724c3637b935dc0482b0de90efed44b17bbcfcb4a165ee46285a4865
```

The inspected signed framework library has SHA-256:

```text
9ce81586927bc230f33329e4938ff21c92abd6c22f465f191bc1d80d79b30ad3
```

Linux and Windows artifacts are not claimed by a macOS qualification. Each
supported target needs its own official artifact digest, loader/bundle design,
native tests, and completion-audit environment record.

## Why process isolation remains mandatory

`mujoco-rs 6.0.0` improves typed model-load and data-allocation failures, but
it does not make simulation stepping recoverable:

- `MjModel::from_xml_string` returns a typed load error but asserts that the
  linked native version matches the generated bindings;
- `MjData::try_new` reports a null allocation as `MjDataError`;
- `MjData::step(&mut self)` calls native `mj_step` and returns `()`;
- MuJoCo documents fatal log errors as process-terminating by default and says
  a recovering handler must not return;
- the wrapper exposes native global callbacks and raw FFI, but Kinetra will use
  neither.

Input validation lowers failure probability; it cannot convert `exit`, abort,
undefined behavior after a returning callback, or a native crash into a typed
in-process `MotionDevice` error. The safety boundary is therefore the child
process. The parent may report exact process loss and incomplete evidence, but
must never infer a physical terminal outcome from that loss.

## Repository and dependency boundary

Approval authorizes this new package:

```text
crates/kinetra-mujoco-worker/
  Cargo.toml
  Cargo.lock
  build.rs
  resources/differential_drive.xml
  src/main.rs
  src/app.rs
  src/device.rs
  src/mapping.rs
  src/simulation_time.rs
  tests/native_worker.rs
  tools/qualify_macos.sh
```

The package is an explicitly excluded nested Cargo workspace, not a root
workspace member. That is a real build-target, MSRV, native-link, and ownership
boundary rather than a crate created merely for a conceptual noun.

```text
root workspace (Rust 1.85, native-library-free)
  kinetra-core <- kinetra-runtime
  kinetra-core <- kinetra-onnx
  kinetra-core <- kinetra-protocol <- kinetra-platform

excluded native workspace (Rust 1.95)
  core + runtime + protocol + platform
       + exact mujoco-rs/bundled MuJoCo <- kinetra-mujoco-worker
```

The root manifest records the exact exclusion. The native package has its own
lockfile, duplicates the repository lint policy including
`unsafe_code = "forbid"`, declares `package.metadata.kinetra`, and exposes only
an executable. It has no library target and no reusable public MuJoCo API.

Its build script is limited to rejecting unsupported targets and emitting the
fixed macOS application-relative rpath. It cannot download, discover, copy,
generate, patch, execute, or select a native library. The qualification script
accepts an operator-supplied official DMG, works only in a private temporary
directory, verifies every pinned value before copying, and assembles the bundle
without modifying the source tree.

The architecture checker must inspect both workspaces and validate the native
leaf's allowed Kinetra dependencies. Root crates never depend on the native
package. `kinetra-supervisor` continues to receive only an executable path and
must retain the same native-free dependency tree.

## Worker contract

The worker reuses the V0.4.0 protocol and supervision contracts without adding
a new message type or privileged wire value. It performs these steps before
`Ready`:

1. validate the existing handshake, runtime generation, clock identity, build
   identity, and parent-anchored capability manifest;
2. hash the embedded MJCF bytes and compare them to a reviewed constant;
3. load only that embedded model; no caller supplies a path, XML, asset, or
   plugin;
4. verify the linked MuJoCo version is exactly `3.12.0` before readiness can be
   observed;
5. validate expected model dimensions, positive finite timestep, memory and
   solver limits, actuator/control ranges, joint/body/sensor names, IDs,
   addresses, widths, and reference frames;
6. allocate exactly one `MjData` with the fallible API and validate initial
   time, pose, velocity, controls, sensors, warnings, and all finite values;
7. construct the existing worker-local authority, safety, policy, recorder,
   runtime, and control-loop owners;
8. publish `Ready` only after every previous check succeeds.

A wrapper assertion, native error, panic, or exit before step 8 is a typed
pre-ready child failure at the parent. It never becomes readiness.

After readiness, one control thread exclusively owns the model-bound mutable
data. No clone, `Arc`, global variable, callback, background simulator thread,
or second writer is permitted. Although the wrapper internally declares native
types `Send`/`Sync`, Kinetra does not rely on or exercise those implementations.

Every cycle is bounded:

- read at most one already-admitted local control operation;
- validate finite command values and Kinetra command-safety limits;
- convert planar linear/angular velocity into exactly two bounded wheel
  controls using validated fixture constants;
- write the two controls explicitly and perform a fixed configured number of
  native steps;
- read only the prevalidated pose, velocity, time, and sensor slices;
- reject non-finite or non-monotonic observations before domain conversion;
- emit the existing acknowledgement, observation, verification, and receipt
  evidence through preallocated bounded worker lanes.

The Kinetra portion of the cycle performs no file, socket, telemetry, model
inference, or other service call and introduces no per-cycle heap growth beyond
the already-qualified runtime path. MuJoCo owns its native preallocated
simulation storage; native fatal exhaustion or internal failure is contained as
worker loss, not treated as a normal device error. Ordinary desktop scheduling
is soft real-time only.

ONNX selection remains a pre-admission operation outside the actuator-owning
cycle, exactly as in V0.4.0. An agent, Skill, or model never receives the
MuJoCo object, mutable data, actuator indices, `MotionDevice`, permit, or
dispatchable action.

Implementation clarification: the V1 worker wire protocol has no model-receipt
message. V0.4.1 therefore proves the already-established external inference
boundary by injecting an eligible, already-completed model receipt directly
into the actuator-side runtime contract and running its selected Stop through
the real MuJoCo device. Actual ONNX Runtime execution remains the separately
qualified V0.3 external-inference evidence; it is not moved into this child or
its bundle, and V0.4.1 does not claim an ONNX end-to-end wire path.

## Model and mapping freeze

The first fixture is a minimal headless differential-drive model with no mesh,
texture, external asset, plugin, camera, renderer, or viewer dependency. Its
review freezes:

- the complete MJCF bytes and SHA-256;
- body, wheel-joint, actuator, and sensor names;
- `nq`, `nv`, `nu`, `na`, `nsensor`, and `nsensordata`;
- joint and sensor address ranges;
- wheel radius, track width, control ranges, timestep, solver, and memory
  bounds;
- initial pose/state and the Kinetra planar-frame convention;
- the exact mapping from Kinetra velocity commands to actuator inputs and from
  MuJoCo state/sensors to `MotionObservation`.

Changing any frozen value changes the fixture digest and requires review. The
worker has no generic name lookup or index supplied by a caller after readiness.
The implemented values and empirical direction/settling evidence are recorded
in [the fixed-fixture qualification record](research-0.4.1-mujoco-fixture.md).

## Failure semantics

| Failure | Required result |
|---|---|
| Missing/wrong native library or ABI version | Worker never becomes ready; parent reaps it |
| Fixture digest or mapping mismatch | Typed pre-ready rejection; no simulation step |
| Invalid timestep, dimension, range, or non-finite initial state | Typed pre-ready rejection |
| Invalid intent/authority/stale state | Existing trusted path rejects before device mutation |
| Command outside finite or safety limits | Existing command safety rejects or clamps before control write |
| Non-finite/non-monotonic observation | Admission closes; verified fallback is attempted only while the worker remains alive |
| Wrapper panic, `mju_error`, abort, signal, or native crash | Parent survives and reaps child; stream is incomplete unless terminal evidence was already retained |
| Child loss during motion | Indeterminate physical outcome; no fabricated Stop, verification, or terminal receipt |
| Parent/protocol/heartbeat loss | Existing worker-local bounded controlled-stop path, followed by exit |
| Restart | Fresh generation, clocks, authority, model, and data; no invocation replay |

No global MuJoCo error/log/control callback is installed. Kinetra does not add
FFI, raw pointers, `longjmp`, a C/C++ shim, or unsafe Rust. If a future wrapper
requires any of these, this proposal automatically becomes NO-GO under the
current engineering contract.

## Qualification plan

### Portable root workspace

The existing V0.4.0 gates remain byte-for-byte meaningful and native-free:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps

cargo +1.85.0 check --workspace --all-targets
cargo +1.85.0 clippy --workspace --all-targets --all-features -- -D warnings
cargo +1.85.0 test --workspace --all-targets
```

The root lockfile must not contain `mujoco-rs` or MuJoCo build dependencies.
The normal and all-feature `kinetra-supervisor` trees must remain identical and
native-free.

### Native workspace

With an absolute temporary link directory produced from the reviewed framework:

```bash
cargo +1.95.0 fmt --manifest-path crates/kinetra-mujoco-worker/Cargo.toml -- --check
MUJOCO_DYNAMIC_LINK_DIR=/absolute/verified-link-directory \
  cargo +1.95.0 check --manifest-path crates/kinetra-mujoco-worker/Cargo.toml --all-targets --locked
MUJOCO_DYNAMIC_LINK_DIR=/absolute/verified-link-directory \
  cargo +1.95.0 clippy --manifest-path crates/kinetra-mujoco-worker/Cargo.toml --all-targets -- -D warnings
MUJOCO_DYNAMIC_LINK_DIR=/absolute/verified-link-directory \
  cargo +1.95.0 test --manifest-path crates/kinetra-mujoco-worker/Cargo.toml --all-targets --locked
```

The native qualification additionally records:

- exact wrapper archive, native distribution, fixture, lockfile, and final
  binary hashes;
- complete normal and test dependency trees, features, licenses, advisories,
  and third-party unsafe inventory;
- binary linkage inspection proving the single exact framework dependency and
  fixed application-relative rpath, with no loader environment variable;
- normal, cancellation, watchdog, deadline, E-stop, eligible external
  model-receipt selection, fallback,
  restart, and cross-worker parity tests;
- a native fatal-error injection compiled only for qualification, proving the
  supervisor survives, distinguishes pre-terminal evidence, and reaps the
  exact worker without inventing a physical receipt;
- repeated process tests and a bounded-duration nominal soak with event-count,
  queue-watermark, timing, and resource-growth evidence.

Fault injection is unavailable in the production worker build. It may be
compiled only behind a test-only feature and must not add a production protocol
message or remotely invocable failure command.

### Repository-external feasibility evidence

On 2026-09-03 an external macOS ARM64 probe used the official DMG without
changing this repository. The observed facts were:

- the DMG SHA-256 matched the official release digest;
- no `.a` static library existed in the mounted distribution;
- the framework dylib was universal x86_64/arm64, carried install name
  `@rpath/mujoco.framework/Versions/A/libmujoco.3.12.0.dylib`, depended only on
  macOS `libSystem` and `libc++`, and passed strict code-signature validation as
  `Developer ID Application: Google LLC (EQHXZ8M8AV)`;
- exact `mujoco-rs 6.0.0+mj-3.12.0` with default features disabled compiled on
  Rust 1.95.0 using only `bytemuck`, `log`, `paste`, and build-only
  `pkg-config`;
- after the DMG was detached, the copied probe plus framework bundle ran with
  no loader environment override and reported
  `mujoco_version=3.12.0 simulation_time=0.001000`;
- its Mach-O contained only the fixed
  `@executable_path/../Frameworks` rpath;
- invoking the wrapper's safe fatal-log path ended the child with status 1
  while its shell parent remained alive.

This is feasibility evidence, not V0.4.1 acceptance. It does not yet prove the
Kinetra fixture, trusted-path parity, supervisor evidence, bounded control
behavior, or repeated worker cleanup.

## Acceptance criteria

1. The manifest requires exact `mujoco-rs = "=6.0.0"`; the separate lockfile
   resolves exactly `6.0.0+mj-3.12.0`, with default features disabled, licenses
   audited, and the dependency confined to the native worker workspace.
2. MuJoCo `3.12.0` is obtained from an official digest-pinned distribution and
   copied unchanged into the fixed macOS bundle; Cargo performs no native
   download or implicit discovery, and runtime uses no loader-path environment
   override.
3. The root workspace, lockfile, Rust 1.85 gates, supervisor dependency tree,
   deterministic worker, and 406-test V0.4.0 baseline remain native-free.
4. The new package is executable-only, has no library target, and no root crate
   depends on it.
5. The fixed fixture, native version, model shape, mapping, timestep, controls,
   storage limits, and finite initial state are validated before `Ready`.
6. One process/generation/control owner/model-bound mutable data instance is
   preserved; there are no global callbacks or shared simulator objects.
7. Kinetra source contains no unsafe Rust, raw native pointers, FFI calls, or
   public MuJoCo types.
8. The native worker proves the same Skill-to-receipt domain path as the
   deterministic worker, including two safety checks, externally completed
   model-selection evidence, observation, verification, and verified Stop.
   Actual ONNX inference remains the V0.3 external-worker qualification and is
   not claimed as a V1 worker wire operation.
9. An actual native fatal path terminates only the worker; the parent survives,
   reaps it, records exact process loss, and fabricates no terminal evidence.
10. Root and native gates pass, and a V0.4.1 completion audit records all exact
    sources, hashes, licenses, features, environments, limitations, and
    cross-worker results.

## Explicitly out of scope

- changing the V1 wire schema or adding a remote `MotionDevice`;
- linking MuJoCo into core, runtime, protocol, platform, supervisor, CLI,
  deterministic worker, or any reusable Kinetra library;
- arbitrary/user-provided MJCF, MJB, assets, paths, plugins, or model editing;
- rendering, viewer UI, OpenGL, cameras, image payloads, Gym, MJX, or training;
- global callbacks, custom FFI, raw pointers, C/C++ glue, `longjmp`, or Kinetra
  unsafe Rust;
- source-built/static MuJoCo, patched or re-signed framework binaries, arbitrary
  rpaths, `DYLD_*` runtime overrides, or a custom loader;
- real actuator control, hardware safety certification, hard-real-time claims,
  automatic invocation retry, or transparent execution migration;
- Linux or Windows support without a target-specific qualification audit.

## Primary evidence

- [mujoco-rs 6.0.0 release](https://github.com/davidhozic/mujoco-rs/releases/tag/6.0.0)
- [mujoco-rs 6.0.0 manifest](https://github.com/davidhozic/mujoco-rs/blob/6.0.0/Cargo.toml)
- [MuJoCo 3.12.0 release](https://github.com/google-deepmind/mujoco/releases/tag/3.12.0)
- [MuJoCo 3.12.0 Apache-2.0 license](https://github.com/google-deepmind/mujoco/blob/3.12.0/LICENSE)
- [MuJoCo 3.12 error handling](https://mujoco.readthedocs.io/en/3.12.0/programming/simulation.html#errors-and-warnings)
- [macOS feasibility record](research-0.4.1-mujoco-macos-feasibility.md)
- [Historical V0.3.1 dependency-gate audit](audit-0.3.1-mujoco-dependency-gate.md)
- [V0.4 supervised process boundary](proposal-0.4-supervised-process-boundary.md)

## Approval record

Approved by the project owner on 2026-09-03. Approval authorizes only the
package boundary, exact candidate dependency,
fixed fixture, fixed macOS bundle qualification, tests, documentation, and `0.4.1`
version work described above. Any expansion of dependency direction, native
surface, model loading, protocol, hardware scope, or recovery mechanism needs a
new proposal.
