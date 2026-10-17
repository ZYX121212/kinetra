# Linux execution of the Zenoh candidate qualification

Date: 2026-10-02

## Environment and artifact lineage

The current candidate was compiled and tested offline on Linux arm64 using the
cached Rust 1.96.0 image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Kernel: Linux 6.12.76-linuxkit, aarch64. Compiler host:
`aarch64-unknown-linux-gnu`. Build container ID:
`0a78ff94ec2a3aaeae69aec0ad9f79f01a9713af978785eb03ef913af1a16616`.
Repository and cached Cargo registry mounts were read-only. Only this
qualification's anonymous target volume was writable. No devices, host ports,
privileged mode or network access were provided.

The cached Rust image has no Python interpreter. The same built artifact was
therefore run in the cached Python 3.10.20 Linux arm64 image, using a read-only
mount of that exact target volume:
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.
Its libc is Debian GLIBC 2.41. Runtime container ID:
`63fb232643850614cf55a361b1563f7fe3f57b9ac8b45f8c2452fc9b9590fc00`.
This runtime also had a read-only repository mount and no network/devices/ports.
It exercises actual Linux process and SHM behavior, not cross-compilation alone.

Artifact SHA-256 was checked independently in both containers:
`341300bb223d74b38564113ce337277958a389b98b597876cd68c66a3e19c0f4`.
Candidate `src/main.rs` SHA-256:
`e4c9a9855a6519182d0961622c9edab0814277df87c6b9ac79922dd655835909`.
Candidate Cargo.lock SHA-256:
`eed01d39905de2f54663e2894800d77027f7c4c08e10542f7abd8413b173a792`.

## Runtime-only harness mode

`qualify.sh --prebuilt-binary EXECUTABLE` now explicitly runs an already-built
candidate without invoking Cargo. This supports environments with the runtime
dependencies but no compiler. The normal no-argument mode still builds the
candidate first. The selected artifact path is printed in the matrix log; a
missing or non-executable artifact is rejected. Exit/evidence/deadline checks
remain identical in both modes. Two added regression tests verify invalid input
rejection and nonzero child rejection without any Cargo call.

The prebuilt path is an explicit qualification operator input, not an
authenticated artifact selection API or a production model loader. Reproducible
qualification must retain its separately verified build and artifact hash.

## Executed checks

Build container commands completed with exit code zero:

```text
cargo test --locked --offline --all-targets
cargo build --locked --offline
```

All six candidate Rust behavioral tests passed. Both macOS and Linux Python
harness regression runs passed all eleven tests, including real process timeout,
TERM-resistant peers, forced kill/reaping, partial startup and runner interruption.
The Linux runtime's matrix command is:

```text
sh qualify.sh --prebuilt-binary /workspace/tools/qualification/zenoh/target/debug/kinetra-zenoh-qualification
```

The actual 22-case Linux matrix completed with command exit status zero.
The borrowed case explicitly reported `is_shm=true` and `outcome=Borrowed`;
the copy case reported `is_shm=false` and `outcome=Copied`. Exact expected
process statuses, typed rejection keywords and negative payload/reader markers
passed, including both intentional abort cases. Per-process logs were copied
from the container to `/tmp/kinetra-zenoh-linux-cE7tZV` before cleanup.

The post-matrix `/dev/shm` snapshot still contained three `.zenoh` files
(12288, 16777216 and 1310720 bytes), all owned by root with mode 0600. This is a
direct observation after the final reader-abort case, not proof of persistent
leakage or eventual reclamation. It leaves orphan cleanup qualification open.
The snapshot is retained in `/tmp/kinetra-zenoh-linux-shm-after.log`.

Container inspection snapshots were retained in
`/tmp/kinetra-zenoh-linux-containers.json` and
`/tmp/kinetra-zenoh-linux-containers-stopped.json`. After all test commands were
terminal, both owned containers were stopped and removed, and the build
container's anonymous target volume was removed. Their parent sleep process
shutdown is separate from the successfully completed qualification commands.
Final Docker inspection confirmed both exact container IDs and the exact
anonymous volume absent. No existing application container was changed.

Retained host evidence:

```text
/tmp/kinetra-zenoh-linux-tests.log
/tmp/kinetra-zenoh-linux-build.log
/tmp/kinetra-zenoh-linux-runtime-environment.log
/tmp/kinetra-zenoh-linux-python-tests.log
/tmp/kinetra-zenoh-linux-harness-tests.log
/tmp/kinetra-zenoh-linux-matrix.log
```

## Limits

This is one containerized arm64 Linux configuration, not every Linux host,
architecture or IPC namespace. It does not qualify cross-UID permissions,
production SHM capacity or orphan reclamation. Container removal cannot prove
the transport reclaims orphan segments itself. The temporal cases still use a
deterministic independent fixture clock, not physical sensor timestamps.
No Rust source or dependency changed in this slice; the root's prior four-gate
1343-test run remains separate evidence. Linux Clippy/rustfmt are not claimed
because that cached Rust image does not include those components. Production
transport selection and real hardware validation remain open.
