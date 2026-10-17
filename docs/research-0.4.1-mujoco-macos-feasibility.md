# V0.4.1 MuJoCo macOS feasibility record

Research date: 2026-09-03

Status: **repository-external feasibility proven; product implementation not
authorized or started**

## Purpose

This record tests the native assumptions in the draft
[V0.4.1 process-isolated MuJoCo worker proposal](proposal-0.4.1-process-isolated-mujoco-worker.md).
It is not a completion audit and proves no Kinetra worker acceptance criterion.

The probe and downloaded artifacts lived in a private temporary directory. No
crate, dependency, lockfile entry, native binary, model, or product code was
added to the repository.

## Environment

```text
macOS 26.6.2 (25G83), arm64
rustc 1.95.0 (59807616e 2026-04-14)
cargo 1.95.0 (f2d3ce0bd 2026-03-21)
```

Rust 1.95.0 with `rustfmt` and `clippy` was installed through `rustup` to test
the wrapper's declared MSRV directly.

## Exact inputs

| Artifact | SHA-256 |
|---|---|
| Official `mujoco-3.12.0-macos-universal2.dmg` | `8410882d724c3637b935dc0482b0de90efed44b17bbcfcb4a165ee46285a4865` |
| `mujoco-rs 6.0.0+mj-3.12.0` crates.io archive | `d666a32cb2b6563fc486e7ce3127be87e4fb13c26b898dbf10cb7f9723054d4e` |
| Framework `libmujoco.3.12.0.dylib` | `9ce81586927bc230f33329e4938ff21c92abd6c22f465f191bc1d80d79b30ad3` |
| Framework `mujoco.h` | `c7378e471cb951f4ff4bd4801139be41495a3df82c5ae643c4134ded850fb7ef` |
| DMG `LICENSE` | `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30` |
| DMG `THIRD_PARTY_NOTICES` | `8bd5b2f8c48a3b42f2a24338eca58302c92b0a297a02fa0ae679a5828790d252` |

## Static-link assumption rejected

The mounted official DMG contained no `.a` archive. It supplied
`mujoco.framework`, whose 9.3 MiB native library is universal x86_64/arm64.
Building MuJoCo from source would add a separate compiler, C/C++ dependency,
and provenance review, so it was not treated as an equivalent fallback.

The framework inspection reported:

```text
install name:
  @rpath/mujoco.framework/Versions/A/libmujoco.3.12.0.dylib

native dependencies:
  /usr/lib/libSystem.B.dylib
  /usr/lib/libc++.1.dylib

signature:
  Developer ID Application: Google LLC (EQHXZ8M8AV)
  hardened runtime
  strict codesign verification passed
```

This contradicts the draft's original static-link requirement and caused the
proposal to be revised before approval.

## Minimal wrapper graph

The probe dependency was added with Cargo rather than editing its manifest:

```toml
mujoco-rs = { version = "=6.0.0", default-features = false }
```

Cargo strips SemVer build metadata from the exact manifest requirement. The
generated lockfile resolved the required paired package
`mujoco-rs 6.0.0+mj-3.12.0`. Its normal/build graph was:

```text
probe
└── mujoco-rs 6.0.0+mj-3.12.0
    ├── bytemuck 1.25.2
    ├── log 0.4.34
    ├── paste 1.0.15 (proc-macro)
    └── pkg-config 0.3.34 (build only)
```

No auto-download, FFI regeneration, renderer, viewer, UI, or C++ viewer feature
was enabled. Rust 1.95 format, check, Clippy with warnings denied, and build all
passed.

## Relocatable bundle probe

The probe was linked against the verified framework through an explicit
temporary `MUJOCO_DYNAMIC_LINK_DIR`. Its only custom Mach-O rpath was:

```text
@executable_path/../Frameworks
```

The executable and unchanged framework were copied into:

```text
bundle/
  bin/kinetra-mujoco-probe-1.95
  Frameworks/mujoco.framework/
```

The DMG was then detached. With an entirely empty process environment, the
relocated bundle completed one native step:

```text
mujoco_version=3.12.0 simulation_time=0.001000
```

The executable dependency remained exactly the versioned framework install
name plus macOS `libSystem`. No `DYLD_LIBRARY_PATH` or
`DYLD_FRAMEWORK_PATH` was needed.

## Fatal-error containment probe

The same executable called the wrapper's safe `log_error` entry point, which
reaches MuJoCo's fatal log path. The observing shell remained alive and saw:

```text
parent_alive=true child_status=1
ERROR: kinetra containment probe
```

The result was repeated with an empty child environment and the same exit
status. It confirms the upstream documented process-termination behavior and
basic process containment. It does not prove Kinetra supervision, reaping,
evidence classification, or physical outcome semantics.

## Resulting decision

The official macOS binary distribution supports a narrow dynamic bundle, not
the proposed static link. The revised candidate therefore uses:

- the exact official signed framework copied unchanged;
- one fixed application-relative rpath;
- no runtime loader environment override;
- no Cargo download or implicit native discovery;
- pre-ready version and model validation;
- process loss as the only recovery boundary for native fatal errors.

This still has an explicit limitation: macOS loads the dylib before worker code
can hash it. The digest and signature checks prove qualification provenance,
not resistance to an attacker who can modify the installed bundle. V0.4.1 makes
no code-signing/notarization or hostile-filesystem claim.

## Sources

- [mujoco-rs 6.0.0 release](https://github.com/davidhozic/mujoco-rs/releases/tag/6.0.0)
- [mujoco-rs 6.0.0 manifest](https://github.com/davidhozic/mujoco-rs/blob/6.0.0/Cargo.toml)
- [MuJoCo 3.12.0 release](https://github.com/google-deepmind/mujoco/releases/tag/3.12.0)
- [MuJoCo error handling](https://mujoco.readthedocs.io/en/3.12.0/programming/simulation.html#errors-and-warnings)
- [MuJoCo Apache-2.0 license](https://github.com/google-deepmind/mujoco/blob/3.12.0/LICENSE)
