# 0.6 XL330 Linux arm64 source and kernel qualification

The optional native serial resource, retained seven-step preflight and mandatory
public startup boundary now pass source qualification for
`aarch64-unknown-linux-gnu`. This checks the Linux-specific termios fields,
native rustix backend and all hardware test/example targets. The original cross-target checks did not execute those targets. The native Linux
qualification below now exercises kernel PTYs, but does not qualify physical
timing or establish actuator readiness.

## Completed checks

On 2026-10-01, the macOS host used Rust/Cargo 1.96.0, rustc commit
`ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96`, LLVM 22.1.2. The Linux arm64 standard
library was installed with `rustup target add aarch64-unknown-linux-gnu`.
All following commands completed with exit status zero, using the existing
locked dependencies offline:

```sh
cargo check --offline --locked -p kinetra-hardware --all-targets \
  --features xl330-serial --target aarch64-unknown-linux-gnu
cargo clippy --offline --locked -p kinetra-hardware --all-targets \
  --features xl330-serial --target aarch64-unknown-linux-gnu -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --offline --locked --no-deps \
  -p kinetra-hardware --features xl330-serial \
  --target aarch64-unknown-linux-gnu
```

Logs are `/tmp/kinetra-xl330-linux-target-check.log`,
`/tmp/kinetra-xl330-linux-target-clippy.log` and
`/tmp/kinetra-xl330-linux-target-doc.log`. Linux rustdoc is generated under
`target/aarch64-unknown-linux-gnu/doc/kinetra_hardware/index.html`.
No Rust source, dependency, Cargo lockfile, public contract, architecture boundary
or test expectation changed. The prior macOS 1,303-test workspace and 176-test
native-feature qualification remain the previous audit's evidence; neither count
is represented as a newly executed Linux suite.

## Initial execution attempt

Docker Desktop exposed a Linux arm64 engine (server 29.6.1) and cached image
`rust:1.96.0-slim-bookworm`, image ID
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
A minimal Rust container executed successfully after separately starting its
created resource. It reported `aarch64-unknown-linux-gnu` and Rust 1.96.0. This
establishes only that the minimal compiler process ran in Linux.

The hardware qualification attempt used a read-only repository and read-only
Cargo registry, disabled network and a container-local temporary target directory.
The foreground attach path stalled. A separate create using compatible API 1.44
and volume syntax succeeded, but the container remained Created at its last
successful inspection; subsequent starts and state queries stalled. A bounded
direct socket query also timed out without response. No hardware compilation or
PTY test output was obtained from the container, so Linux execution is unverified.
The different API and volume syntax were changed together; the evidence does not
identify which affected creation or explain the engine failure.

Only this qualification's hung client processes were terminated. Existing Docker
services were not restarted or modified. A bounded removal request for our named
container `kinetra-xl330-linux-qualification-api144` timed out; its final state
and cleanup are unconfirmed. Its ID is
`d25a4ab6a18e676b7b76a912b39214b18f4f325be0c282c8a4835828aa13d8a4`.
The other canceled create requested the name
`kinetra-xl330-linux-qualification-20261001` and did not return a container ID;
that request's final server outcome is also unconfirmed. The first foreground
hardware run did not return a resource ID either; its canceled server outcome
is unknown. None of these requests mounted a physical device, used privileged
mode or exposed a network port.

## Native Linux execution on 2026-10-02

The Docker engine recovered and returned server version 29.6.1. Inspection found
`kinetra-xl330-linux-qualification-20261001` in Created state with ID
`9ba00080c0373492be574862157078c292487bb7bfdd4aa54cff94b3cd8023bf`.
That exact retained resource was started, inspected through terminal exit status
zero, and its complete logs saved. Its actual kernel was
`Linux 6.12.76-linuxkit aarch64 GNU/Linux`; rustc was 1.96.0, commit
`ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96`, host
`aarch64-unknown-linux-gnu`, LLVM 22.1.2.

The cached image above ran with network disabled, repository and Cargo registry
mounted read-only, and `CARGO_TARGET_DIR=/tmp/kinetra-target` inside the container.
The following commands all completed with exit status zero:

```sh
cargo check --offline --locked -p kinetra-hardware --all-targets \
  --features xl330-serial
cargo test --offline --locked -p kinetra-hardware --all-targets \
  --features xl330-serial -- --nocapture
RUSTDOCFLAGS='-D warnings' cargo doc --offline --locked --no-deps \
  -p kinetra-hardware --features xl330-serial
```

The hardware library ran **189 tests**; the read-only probe example ran
**7 tests**. Both groups reported zero failed, ignored or filtered-out tests.
These include native serial configuration/custody, seven-step startup, immutable
startup deadline, raw joint and operational reads, retained first-offer failures,
Stop reservation and failure settlement. The probe covers kernel fragmentation,
silent-peer expiry and failed readback without continuing startup.
Full logs: `/tmp/kinetra-xl330-linux-native-hardware.log`.

A second isolated container, `kinetra-joint-linux-native-20261002`, ID
`f1c34b98af4059667f0f87f4c2c9c141bfb314f6a5cd28190484214dcd339b6f`,
used the same image, read-only mounts and disabled network. It ran:

```sh
cargo test --offline --locked -p kinetra-worker --test joint_native_owner \
  -- --nocapture
```

Its terminal exit status was zero. All **7 tests** passed, with zero failed,
ignored or filtered-out tests. Three use the public serial factory on kernel
PTYs and exercise startup through Skill-to-measured-receipt/replay, cancellation
with measured Stop, and corrupt-ACK physical uncertainty. Four exercise the same
owner/runtime spine through Unix streams. The fixture supplies independently
qualified synthetic execution feedback; this is not live sensor acquisition.
No model inference or production hardware worker mode was exercised.
Full logs: `/tmp/kinetra-xl330-linux-native-worker.log`.

These are **203 passing Linux test cases across three groups**, not a complete
Linux workspace suite. No test uses a physical serial device. Driver-dependent
`TIOCEXCL` behavior is not promoted to unconditional exclusion; cooperating-owner
locking remains checked. PTY responses do not prove real drive response lineage.
Cargo.lock SHA-256 remained
`cd3032a631b39238b7e20cedf36bcd3aa67191eb42d28df8e0c3b3e4923674b1`.
No Rust source, dependency, public API or architecture boundary changed.

The old `kinetra-xl330-linux-qualification-api144` resource was confirmed absent
by Docker inspection on 2026-10-02. The formerly unknown named create outcome is
now resolved by the retained resource inspection and successful execution above.
After saving logs and confirming both new qualification jobs had exited zero,
the two named qualification containers were removed; subsequent inspection
confirmed both exact IDs absent. Existing services were untouched.
The unnamed canceled foreground request's outcome remains unknown; no inference
about that resource is made from these successful runs.

## Remaining gates

Linux x86_64, a full native Linux workspace qualification, real terminal drivers,
actual drive timing/response lineage, trusted torque-on commissioning, production
worker assembly and independent hardware watchdog acceptance remain separate
gates. No physical actuator was opened or commanded. The full product vision
remains in progress.
