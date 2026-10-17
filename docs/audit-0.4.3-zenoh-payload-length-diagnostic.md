# Native cross-UID payload length diagnostic — 2026-10-02

## New observed fact

With root publisher and UID/GID 65534 subscriber, both SHM-enabled, the native
subscriber now reports:

```text
Error: LengthMismatch { expected: 4096, received: 7 }
```

`expected` is the validated Kinetra bulk descriptor length; `received` is the
Zenoh sample payload's reported `len()`. This does not establish that seven
application bytes were mapped or inspected, nor that they represent a particular
serialized native descriptor. No payload content is dumped or copied on this
rejection path. The specific native permission/mapping/decoding cause remains
unproven. A received length of zero is not the observed result and must not be
used as a diagnosis.

The SHM pair statuses remain subscriber 1 / publisher 0, with neither matching
Borrowed nor Copied receipt. Subscriber-only copy, publisher-only copy and both
copy profiles all produced 0 / 0 and matching Copied receipts. The complete
delivery observer deliberately exits 1 with `delivery_passed=false`.
Production cross-UID SHM and automatic permission-error fallback remain HOLD.

## Change

Only the existing isolated `tools/qualification/zenoh/src/main.rs` changed in
Rust. The private `PayloadBoundsError::LengthMismatch` now retains expected
`u64` and received `usize` lengths instead of discarding them. Existing zero,
truncated, oversized and maximum-usize tests assert the exact retained metadata.
Capacity validation still precedes length comparison; a wrong-length sample is
rejected and its registry reader released before byte copy/digest inspection.
No success receipt, transport policy, control behavior or public protocol changed.

The fixture remains 1,066 lines. Its existing two-process qualification and
inline tests form the reviewed fixture boundary; this local error refinement
requires no new module or crate. SHA-256:
`b049891ef1bdb7f3f27bc0eb8367df924f8d3e4dc4a0fd6e28015658f6142196`.
Both root and nested lockfiles remain unchanged.

## Required checks and actual native qualification

All four macOS Rust gates passed for both root workspace/all-targets and the
separate Zenoh fixture: format, locked/offline check, Clippy with warnings denied,
and tests. Root tests passed 1,363 in 31 groups, zero failed/ignored, native ONNX
enabled with no skipped native tests. Zenoh fixture tests passed eight, zero
failed/ignored. Architecture metadata passed for 12 crates. Logs:
`/tmp/kinetra-zenoh-length-{root,zenoh}-{fmt,check,clippy,tests}.log` and
`/tmp/kinetra-zenoh-length-architecture.log`.

A new Linux arm64 artifact was built and passed eight fixture tests. It then
passed 30 Python qualification-tool tests and all 22 actual native SHM/copy
matrix cases, with the updated diagnostic retaining expected child status and
pre-copy rejection checks. Logs:
`/tmp/kinetra-zenoh-length-linux-{build,tests,python-tests,matrix}.log`.
No Linux format/Clippy run is claimed.

Artifact:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-length-artifact-bbc7iyqg`.
Binary SHA-256:
`4ac9d73e02703a8b0b1b3057939367b60335c2a4e41e2653ac80f5c38ec28f4f`.
Manifest SHA-256:
`848b4857a447270ad88fe703c625a736e66222512b7cbcf3ab1892ebcd4e971c`.
The manifest binds the complete 129-input inventory, current source hashes,
linux/arm64 platform and pinned Rust build image. Inputs and binary were checked
before reuse; all recorded input hashes still matched after qualification.
Previous artifacts are historical, not current-source binaries.

Native matrix logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-length-matrix-0cs5t5tt`.

## Preserved setup rejection and corrected isolation

The first attempt to run the cross-UID observer after the full native matrix
was rejected at baseline because matrix peer-abort cases had left private SHM
objects. The observer did not run cross-UID delivery. Preserved failure:
`/tmp/kinetra-zenoh-length-linux-cross-uid.log`.
This is a setup rejection, not evidence of a native cross-UID delivery outcome.
The orchestrating command ended with its failed assertion and the exact owned
container was removed. No failed native positive case was retried into a pass.

Cross-UID observation was then run alone in a new private IPC container whose
empty `/dev/shm` baseline was checked independently. This run completed all four
pairs, retained the expected failing SHM delivery, and required empty private
SHM after native root cleanup. Log:
`/tmp/kinetra-zenoh-length-linux-cross-uid-isolated.log`.
Evidence and peer logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-length-cross-uid-isolated-kev9cum2`.

## Owned containers and boundaries

Build container: `2ff63f567c347d422d4e35f35b9f1e3dcff65690465a4551f6b40543ad9c84bc`.
Matrix container: `ae0e9f7e7298c145522e02bdff278c9adb0fcc4de15bbe300d40425abd8510fe`.
Isolated cross-UID container: `54a827efbb0a9c8c39799f32520468baf43031036266805f22696cc23809a800`.
All used network none/private IPC, no privilege/devices/ports, and only read-only
binds. Every exact owned container was stopped, removed and confirmed absent;
no host IPC or other Docker workload was used. Inspection snapshots:
`/tmp/kinetra-zenoh-length-{build,runtime,cross-uid}-container{,-stopped}.json`.
Pinned build/runtime image identities are the same as
[the current-source audit](audit-0.4.3-zenoh-current-source.md).

This improves failure evidence rather than establishing a production mapping
solution. No physical device was opened or commanded. World-bound execution,
actual camera/native perception integration, approved host replay boundary,
physical bench and production transport/deployment still remain open. The full
vision remains active.
