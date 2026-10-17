# MuJoCo Rust binding replacement review

Review date: 2026-09-04  
Scope: replacement candidates for the excluded `kinetra-mujoco-worker` only

## Decision

Do not switch the 0.4.1 native worker away from `mujoco-rs 6.0.0+mj-3.12.0`
at this time. Keep the exact wrapper, signed MuJoCo 3.12.0 framework, fixture,
and native process boundary already qualified. Track replacement work as a
separate supply-chain proposal rather than silently changing the ABI or the
native safety surface.

## Candidate comparison

| Candidate | Evidence | Why it does not replace the qualified worker now |
|---|---|---|
| `mujoco-rs 6.0.0+mj-3.12.0` | Latest upstream release; Rust 1.95; MuJoCo 3.12.0; high-level typed wrappers; exact fixture already qualified | Directly depends on unmaintained `paste 1.0.15`; covered only by the approved native-worker exception |
| `mujoco-rs 5.0.0+mj-3.9.0` | Signed upstream release; Rust 1.88; MuJoCo 3.9.0 | Its manifest still directly depends on `paste 1.0.15`; changing ABI and framework would require a new fixture and full native requalification |
| `rusty_mujoco 0.4.0` | Apache-2.0; low-level wrapper; no `paste`; exact `bindgen 0.72.1` and `cc 1.2.45` build dependencies | Upstream manifest does not pin a MuJoCo version; project README/main targets MuJoCo 3.10.0; it uses a different API and generated binding surface, so macOS 3.12.0 compatibility, fatal-error behavior, model validation, and all Kinetra tests remain unproven |
| `evomujoco 0.2.0` | MIT OR Apache-2.0 convenience wrapper | Depends on `mujoco-rs 2.2.2` with the viewer feature plus `image` and `nalgebra`; it inherits the older wrapper and expands the dependency surface |
| `mujoco-rs-sys 0.0.4` / `mujoco-sys 0.0.1` | Low-level FFI crates with bindgen or legacy MuJoCo-Rust origins | Old, unpinned native ABI/build assumptions and no evidence of the required 3.12.0 macOS process qualification; they would move more unsafe/FFI responsibility into a new adapter |

## Safety and maintenance assessment

The `paste` advisory is not equivalent to a memory-safety vulnerability, but
it is a supply-chain maintenance signal. The current exception is acceptable
only because the dependency is isolated in an excluded executable and the
worker is validated as a fixed native appliance. A replacement that removes
`paste` is not automatically safer: a low-level binding changes the ownership,
generated-FFI, panic/fatal-error, and ABI assumptions that the 0.4.1 audit
currently proves.

The next replacement review must require, at minimum:

1. exact supported MuJoCo ABI and macOS architectures;
2. reproducible source/archive and license hashes;
3. no new unreviewed native or build-script dependency paths;
4. model/data ownership and fatal-error behavior that can remain inside the
   worker process boundary;
5. the same fixed fixture, trusted execution spine, Stop behavior, replay, and
   crash-containment test matrix;
6. a fresh `cargo-deny` result without relying on the current exception.

## Primary sources

- [`mujoco-rs` releases](https://github.com/davidhozic/mujoco-rs/releases)
- [`mujoco-rs 6.0.0 manifest`](https://raw.githubusercontent.com/davidhozic/mujoco-rs/main/Cargo.toml)
- [`mujoco-rs 5.0.0 manifest`](https://raw.githubusercontent.com/davidhozic/mujoco-rs/5.0.0/Cargo.toml)
- [`rusty_mujoco manifest`](https://raw.githubusercontent.com/rust-control/rusty_mujoco/main/Cargo.toml)
- [`rusty_mujoco source repository`](https://github.com/rust-control/rusty_mujoco)
- [`RustSec RUSTSEC-2024-0436`](https://rustsec.org/advisories/RUSTSEC-2024-0436.html)

