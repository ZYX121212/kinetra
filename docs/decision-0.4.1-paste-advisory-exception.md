# Decision: temporary MuJoCo `paste` advisory exception

Status: approved for the 0.4.1 native qualification candidate  
Decision date: 2026-09-04  
Review/remove-by date: 2026-12-31  
Scope owner: Kinetra maintainers

## Decision

Allow exactly `RUSTSEC-2024-0436` in the native worker's dedicated
`cargo-deny` configuration so the excluded `kinetra-mujoco-worker` can be built
and qualified against the current `mujoco-rs 6.0.0+mj-3.12.0` release. The
portable root configuration remains strict. The exception is intentionally
narrow:

- it applies to the single advisory ID, not to all unmaintained crates;
- it exists only in `crates/kinetra-mujoco-worker/deny.toml`, not the portable
  root workspace or production control crates;
- it does not allow vulnerabilities, unsoundness advisories, yanked packages,
  unknown sources, or license violations;
- it must be reviewed and removed by 2026-12-31, or renewed by an explicit
  decision with fresh dependency and native qualification evidence.

## Evidence and rationale

The reviewed `mujoco-rs` 6.0.0 wrapper unconditionally depends on
`paste 1.0.15`. The RustSec record classifies this as unmaintained, with no
patched version. The upstream 5.0.0 release and current upstream mainline
retain the same dependency, so switching versions would not remove the
advisory and would change the MuJoCo ABI/fixture qualification surface.

`paste` is a procedural macro dependency of the external wrapper. It is not
used by Kinetra source, is not present in the root lockfile, and is isolated in
the native worker process. The worker remains excluded from the root workspace
and continues to require the exact signed MuJoCo framework, fixture digest,
model validation, bounded control loop, process supervision, and fatal-error
containment tests.

## Exit criteria

Remove this exception when a maintained upstream wrapper removes or replaces
`paste`, or when a reviewed local patch/fork is accepted under a new
supply-chain proposal. Until then, every native qualification run must retain
the exact lockfile and framework hashes recorded in the 0.4.1 audit. The
qualification script must run `cargo deny --offline` with the native
configuration; the portable root `deny.toml` must remain free of this ignore.
It also runs `tools/check_native_advisory_exception.py`, which fails closed if
the exception appears in the root policy, if another RustSec ID is added to the
native policy, or if the removal date has passed.
