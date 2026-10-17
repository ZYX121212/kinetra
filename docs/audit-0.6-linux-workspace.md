# 0.6 Native Linux arm64 workspace qualification

On 2026-10-02, the existing locked workspace was compiled and executed inside a
Linux arm64 container. Both commands completed with exit status zero:

```sh
cargo check --offline --locked --workspace --all-targets
cargo test --offline --locked --workspace --all-targets -- --nocapture
```

The complete suite reported **1,341 passing tests across 31 groups**, zero failed,
zero ignored and zero filtered-out tests. No native-model skip messages occurred.
The supervised simulation group ran 39 tests; the native joint owner integration
group ran 7. This is execution evidence, not cross-target compilation alone.

## Environment and retained evidence

- Kernel: `Linux 6.12.76-linuxkit aarch64 GNU/Linux`.
- Rust/Cargo: 1.96.0, rustc commit
  `ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96`, LLVM 22.1.2.
- Compiler host: `aarch64-unknown-linux-gnu`.
- Docker engine: 29.6.1; cached image `rust:1.96.0-slim-bookworm`, ID
  `sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
- Exact qualification container ID:
  `7f525e167e14a5e135253cc0c04379a7c5850d0b96ae072738b7b067f5a7aa17`,
  named `kinetra-workspace-linux-20261002`.
- Terminal container state: Exited, exit code 0, no OOM kill or engine error.
- Full log: `/tmp/kinetra-linux-workspace-native.log`.
- Final environment/state snapshot: `/tmp/kinetra-linux-workspace-container.json`.
- After evidence retention, the stopped qualification container was removed and
  inspection confirmed its exact ID absent.
- Cargo.lock SHA-256 before and after qualification:
  `cd3032a631b39238b7e20cedf36bcd3aa67191eb42d28df8e0c3b3e4923674b1`.

The container mounted the repository, cached Cargo registry and reviewed native
library read-only. Network was disabled throughout compilation and testing.
`CARGO_HOME=/usr/local/cargo`; `CARGO_TARGET_DIR=/tmp/kinetra-target` isolated
Linux build artifacts inside the container. Test-created sockets, child process
fixtures and archives lived in the container's writable temporary storage.
No physical device was mounted, no privileged mode was used, and no host port
was published. Existing Docker services were untouched.

## Native model library

The Linux arm64 library came from Microsoft's
[ONNX Runtime 1.23.2 release](https://github.com/microsoft/onnxruntime/releases/tag/v1.23.2).
The official release API identified asset
`onnxruntime-linux-aarch64-1.23.2.tgz`, size 7,254,068 bytes and SHA-256
`7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c`.
The downloaded archive's computed digest matched before extraction. Host copy:
`/tmp/kinetra-linux-ort-1.23.2/onnxruntime-linux-aarch64-1.23.2.tgz`.
This supplies the Linux build of the already selected runtime version; it adds
no Cargo dependency or version change.

Both `KINETRA_ONNXRUNTIME_LIBRARY` and `ORT_DYLIB_PATH` were set to
`/native/onnxruntime-linux-aarch64-1.23.2/lib/libonnxruntime.so.1.23.2`.
The following tests ran successfully rather than returning through their
missing-library skip paths:

- CPU model inference producing a typed motion delta.
- Bulk-bound tensor state inference and schema validation.
- Actual observed native deployment load/unload finalization.
- Host-clock model selection, local safety/device execution, stationary
  verification and deployment replay in existing local fixtures.
- Worker bootstrap durability before discovery and unload after control exits.

Supervised tests also exercised invalid handshakes, entropy failures, stalled
and malformed children, abort/panic classification, deadline kill/reap,
transport evidence and terminal target/budget validation.

## Scope and remaining gates

This qualifies the root workspace's current default-feature all-target test
configuration on this Linux arm64 kernel. Feature unification includes the
worker's test-only native serial dependency. It is not an all-features run,
Linux x86_64 qualification or a qualification of the separately excluded
`kinetra-mujoco-worker` build. The hardware-specific native-feature example
qualification remains separately recorded in
[the XL330 Linux audit](audit-0.6-xl330-linux-target.md).

The image contains Cargo, rustc and rust-std, but not Clippy or rustfmt, as
confirmed by `rustup component list --installed`. Linux-native format and
Clippy gates were not run in this environment. Existing macOS workspace format,
Clippy and source cross-target checks remain their own evidence; they are not
reported as Linux-native executions here. No Rust code was changed this turn.

The native joint fixture still supplies independently qualified synthetic
execution feedback. PTY responses and successful native inference do not prove
physical acquisition time, encoder continuity, real-drive response causality,
mechanical stopping or independent hardware watchdog behavior. Production
hardware worker assembly and supervised host replay exposure remain incomplete;
the latter retains its separate pending architecture proposal. No torque was
enabled and no physical actuator was opened or commanded. The full product
vision remains in progress.


## Subsequent changed-source qualification

After adding the supervisor model recording gate, the full Linux workspace suite
was rerun on 2026-10-02 with the same native library and isolated configuration.
All **1,343 tests across 31 groups** passed without failure, ignored tests or
native-model skips; terminal exit status was zero. See
[the model recording audit](audit-0.6-supervisor-model-recording.md) for the exact
container, logs and cleanup evidence. The 1,341-test run above remains the earlier
source qualification, rather than being relabeled as this later run.

The later bootstrap identity-binding fix was also compiled and executed on Linux
arm64: **1,344 tests across 31 groups** passed, zero failed/ignored/filtered and
no native-model skip diagnostics. The actual native supervisor/worker invocation
also exited 0 with 48 events, stationary Verified, Clean and reaped=true. See the
Linux identity-fix follow-up in the model recording audit for hashes, exact
container, copied artifacts, logs and removal evidence. This result supersedes
the historical source counts above for the current default-feature workspace.
