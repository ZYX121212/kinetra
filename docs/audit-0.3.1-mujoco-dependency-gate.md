# V0.3.1 MuJoCo dependency-gate audit

Audit date: 2026-09-02

Status: **NO-GO at the approved proposal gate; no adapter was added**

## Outcome

The approved V0.3 proposal made the MuJoCo adapter conditional on finding a
reviewed Rust wrapper that provides compatible ownership, version, and
non-fatal error boundaries without unsafe Rust in Kinetra. Neither reviewed
candidate satisfies that complete boundary.

Kinetra therefore remains at version `0.3.0`. There is no
`kinetra-mujoco` crate, no MuJoCo dependency in `Cargo.lock`, and no claim of
MuJoCo support. This is the fail-closed result required by the approved
proposal, not an incomplete V0.3.1 implementation.

The decisive incompatibility is MuJoCo's fatal-error contract. The default
native handler terminates the process for fatal errors. Recovery requires a
handler that does not return, such as a native `longjmp` boundary. The reviewed
Rust wrappers expose `mj_step` as an infallible `fn step(&mut self)`/`fn
mj_step(...)` call and do not establish such a recoverable boundary. A Kinetra
adapter could validate its own inputs, but it could not convert every native
step failure into a typed `MotionDevice` error or guarantee that the owning
runtime survives.

Adding a global callback is also rejected: it would be process-global,
interfere across simulator instances, and still require unsafe non-local error
transfer. Writing a custom FFI recovery shim would add unsafe Rust/C++ and a
new native trust boundary that this proposal explicitly forbids.

## Candidates reviewed

| Candidate | Positive evidence | Blocking evidence | Decision |
|---|---|---|---|
| `mujoco-rs 5.0.0+mj-3.9.0` | `MjData<M>` owns its allocation and model reference; `try_new` reports allocation failure; default features are empty; MIT OR Apache-2.0 | Rust 1.88; version mismatch is an assertion; name conversion has documented panic cases; `step()` directly calls native `mj_step` and returns no `Result`; fatal native errors can end the process | Rejected for V0.3.1 |
| `rusty_mujoco 0.4.0` | RAII wrappers, typed object identifiers, Apache-2.0 | No declared MSRV; `mj_makeData` returns a wrapper directly and checks null only with a debug assertion; public safe-looking paths contain unchecked `unwrap`/`expect`; `mj_step` returns no `Result`; same fatal native boundary | Rejected |
| Raw MuJoCo FFI or custom recovery shim | Could theoretically install native recovery machinery | Requires unsafe code and callback/`longjmp` ownership design; violates the repository contract and the approved proposal | Forbidden |

The inspected crates.io archives were:

```text
mujoco-rs 5.0.0+mj-3.9.0
SHA-256 41caa96c0b5f41a695230a9f54a28a4196b03c4ae90990b3d653a35f729f8c40

rusty_mujoco 0.4.0
SHA-256 bf1e6a805358216f55e5c81c7230d251f10546be0ba3daebd36bfe5d48dbe281
```

The published `mujoco-rs` package does satisfy the desired one-model/one-data
ownership shape for normal operation, so ownership is not the rejection
reason. The error boundary is.

## Contract analysis

| Kinetra requirement | Result |
|---|---|
| One immutable model and one exclusively owned mutable data instance | Satisfied by `mujoco-rs` ownership shape |
| Explicit controls, no global control callback | Satisfiable |
| Headless operation | Satisfiable with default features disabled |
| Load and allocation failures are typed | Partially satisfiable |
| Version mismatch never panics | Not satisfied by the reviewed wrapper |
| Simulator step failure is typed and non-fatal | Not satisfied |
| No partial Kinetra commit on a failed step | Cannot be guaranteed if the process terminates inside `mj_step` |
| No unsafe Rust or custom native recovery layer in Kinetra | Satisfied only by declining the adapter |
| Core/runtime retain Rust 1.85 | Satisfiable only with an isolated adapter MSRV; not the decisive blocker |

Input validation, a fixed reviewed MJCF, finite control checks, and post-step
state checks reduce the likelihood of native failure. They do not turn a
process-terminating foreign call into a recoverable device contract. A smoke
test of a nominal fixture cannot prove the missing failure guarantee, because
the mismatch is visible in the public call signatures and the upstream fatal
error specification.

## Safe continuation

MuJoCo should be reconsidered only after the V0.4 process boundary exists. A
separate simulator worker can own the native library and its one mutable
`mjData`; the Kinetra runtime can then treat worker exit, timeout, malformed
output, or protocol loss as typed adapter failure and settle the physical
execution path safely. That design must still preserve:

- bounded IPC and bounded work;
- explicit simulation time and causal identities;
- no synchronous dependency on the simulator worker in a real actuator control
  path;
- one native state writer per worker;
- restart/health semantics owned by the supervisor;
- identical domain contracts for deterministic simulation and hardware.

This is a V0.4 architecture decision involving process supervision and IPC,
both explicitly outside the approved V0.3.1 scope. It requires a separate
proposal before implementation.

## Sources

- [MuJoCo simulation: errors, logging, and recovery](https://mujoco.readthedocs.io/en/3.9.0/programming/simulation.html#errors-warnings-logging)
- [MuJoCo global callbacks](https://mujoco.readthedocs.io/en/3.9.0/APIreference/APIglobals.html)
- [`mujoco-rs` crate documentation](https://docs.rs/mujoco-rs/5.0.0+mj-3.9.0/mujoco_rs/)
- [`mujoco-rs::MjData::step`](https://docs.rs/mujoco-rs/5.0.0+mj-3.9.0/mujoco_rs/wrappers/mj_data/struct.MjData.html#method.step)
- [`rusty_mujoco` repository](https://github.com/rust-control/rusty_mujoco)

## Repository impact

No product code, workspace member, dependency, fixture, API, or version was
changed. The deterministic `SimMobileBase` remains the fast and qualified
simulation implementation. Existing V0.3.0 gates must remain green.
