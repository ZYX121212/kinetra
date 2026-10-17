# Current Linux workspace and native supervised demonstration — 2026-10-02

## Scope and result

The current root workspace, including the latest World selection, payload
expiry and invalid-time tests, passed Linux arm64 workspace/all-targets check
and **1,363 tests across 31 groups**, zero failed/ignored. The five native ONNX
tests ran with the hash-qualified actual library; no native skip diagnostics
occurred. The previously reported 677-test package result is no longer the
latest Linux qualification; this is a complete current root workspace run.
It does not include excluded MuJoCo/Zenoh qualification workspaces.

Commands used locked/offline dependencies:

```sh
cargo check --workspace --all-targets --locked --offline
cargo test --workspace --all-targets --locked --offline -- --nocapture
cargo build -p kinetra-worker -p kinetra-supervisor --locked --offline
```

The actual compiled supervisor launched the compiled deterministic-sim-worker
with target 0.25 m and explicit native library, ONNX artifact, new Episode
archive and new model deployment recording destinations. The command exited
zero with 48 execution events, Verified outcome, observed position 0.255 m,
stationary final motion, Clean worker exit and `reaped=true`. The supervisor's
existing strict completion gate validated the sealed native model load/unload
history against accepted worker generation/clock and fixed bootstrap identities
before printing the recording success line.

Native model loading/validation is exercised here; motion execution uses the
supported rule-policy simulation profile. This does not enable the pending
supervised learned/host execution mode, prove native perception, or move a real
robot. Simulation archive evidence must not be described as physical bench
qualification. Deployment checksums provide corruption detection, not origin
authentication or a whole model supply-chain proof.

## Retained evidence

Logs: `/tmp/kinetra-current-linux-{check,tests,build,native}.log`.
Source manifest: `/tmp/kinetra-current-linux-source-manifest.json`, 296 inputs,
SHA-256 `6dba22744bfacd8a5137e716ff77b72fbd92a9f6ac0d9b33acb79be976a1b00b`.
The root Cargo files and crate Rust/proto/model/manifests were rehashed after
qualification; their complete inventory and hashes were unchanged during the
run. This establishes which source bytes were tested, not completeness of the
product vision.

Artifacts copied before container removal:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-current-linux-artifacts-dz91o3rj`.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| episode.pb | 11,330 | f440c488ed659363a67343a53a7813d2dbb60d7f936254c09a0316cd99d4a660 |
| deployment.stream | 972 | cad14e1896ca84173f467f2212f6f562b4cd474840bc7d0cb937f23e867d3869 |

## Isolation and toolchain

Pinned Linux arm64 Rust image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Native archive SHA-256:
`7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c`.
Native library SHA-256:
`648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.
Archive hash and installed library/archive-member byte hashes matched before
execution. Both native runtime environment variables pointed at that library.

Owned container `02bd731b8faaa8934e7f3c6e7f8c6f2273b96e808792b2cba8519a9f76cec209`
used network none/private IPC, no devices, privilege or published ports, and
only read-only repository/registry/native bind mounts. All child commands had
terminal successful results before shutdown. The container was stopped, removed
and its exact ID confirmed absent. Inspection snapshots:
`/tmp/kinetra-current-linux-container{,-stopped}.json`.
Existing Docker workloads were not modified.

Linux-native rustfmt/Clippy are unavailable in this image; no claim is made
that they ran. The latest macOS format/check/Clippy/workspace test gates passed
with 1,363 tests, as recorded in
[the payload expiry audit](audit-0.5-payload-expiry.md). No production source or
dependency changed in this follow-up. Both lockfiles remain unchanged.

## Remaining full-vision work

[World-bound motion](proposal-0.5-world-bound-motion.md) and
[host replay boundary](proposal-0.6-host-replay-boundary.md) structural proposals
still await explicit approval. Native camera/model/World/Agent/Skill integration,
complete sensor/model causal recording, physical bench/fault/safety acceptance,
production IPC/deployment and external SDK/ecosystem work remain incomplete.
No actual actuator was opened or commanded. The full goal remains active.
