# Zenoh candidate rebuilt against current source — 2026-10-02

## Artifact invalidation and refresh

The previously preserved binary manifest no longer matched five current source
files: core model inference/tests, runtime model runner/tests, and World catalog.
The old artifact was not reused or overwritten. Source mismatch inventory:
`/tmp/kinetra-zenoh-refresh-input-changes.json`.

A fresh isolated Linux arm64 build used the pinned Rust image and locked/offline
nested qualification workspace. It passed eight fixture Rust tests. The new
artifact and manifest are:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-current-artifact-fcp6u5lz`.
Binary SHA-256: `ffd12f0c25b24ff457fdd822534c24fcb3393317b1a26f9bcbdde80cd458728a`.
Manifest SHA-256: `8353c4d6f3321795cc7dd4ee6d12ebe5fcaa748430d8cff569229845bbf38a88`.

The manifest binds the complete 129-input file inventory, every source hash,
linux/arm64 platform and exact build image. Current inventory/hash comparison
and binary hash verification passed before runtime use and after the matrix.
The copied artifact does not replace production transport selection.

## Current runtime evidence

The pinned Python runtime image passed 30 qualification-tool tests. The actual
fresh binary then passed all 22 two-process native SHM/copy cases using
`qualify.sh --prebuilt-binary`, with exact expected publisher/subscriber exit
statuses. Cases covered borrowing, bounded copy, publisher loss, namespace,
runtime/pool generation, exclusive expiry, foreign clock, digest mismatch,
truncated/oversized payload and publisher/reader abort. Existing matrix checks
retain rejection-stage evidence for identity and length cases. Positive markers
alone cannot turn a mismatched child exit into a pass.

Logs: `/tmp/kinetra-zenoh-refresh-{build,tests,python-tests,matrix}.log`.
Per-case logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-current-matrix-0wu1kc4l`.
These counts are separate qualification fixtures and are not added to the
1,363-test root workspace result or used as product-completion percentages.

## Isolation and cleanup

Build image: `sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Runtime image:
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.
Build container:
`a7109481f310882f026bf1228908ec1059441114d97b4560a087cd4333b3f479`.
Runtime container:
`4bf269dfda02cb889f55583a59322427902aa2f8acbed297c60791bb501cff5f`.
Both used network none, private IPC, no devices/privilege/published ports and
only read-only bind mounts. Loopback TCP and private-namespace SHM belonged to
this fixture; no other Docker workloads were changed. All commands completed
before exact owned containers were stopped, removed and confirmed absent.
Inspection snapshots:
`/tmp/kinetra-zenoh-refresh-{build,runtime}-container{,-stopped}.json`.
No production Rust source, module, dependency or lockfile changed this turn.

## Production decision remains HOLD

This refresh qualifies current-source baseline integration, not installed SHM
permission or lifecycle correctness. Cross-UID, live-reader/stall and orphan
permission/reclamation observations remain historical results for their recorded
artifact. They were not rerun against this new binary. Earlier failures and
scope limitations remain in
[the cross-UID audit](audit-0.4.3-zenoh-cross-uid-transport.md).

Native namespace-wide cleanup is not safe application-scoped production
reclamation; private IPC is a fixture deployment assumption. No installed
cross-process camera data plane or hardware safety is proven here. Production
transport is still unselected. World-bound Skill/host replay architectural
approvals and real bench inputs remain pending. The full vision stays active.

## Follow-up: current-source cross-UID delivery and copy safety

The fresh artifact was subsequently used for native root-publisher / UID/GID
65534 subscriber observation, with subscriber supplementary groups cleared.
The executable was bound as one read-only file at `/qualifier` (mode 0755),
avoiding accidental denial from the host artifact directory's private mode.
Full source inventory, binary digest, platform and build image were validated
before execution and again after both observers completed.

| Subscriber configuration | Publisher configuration | Subscriber / publisher status | Receipt |
| --- | --- | --- | --- |
| SHM | SHM | 1 / 0 | None; LengthMismatch |
| Copy | SHM | 0 / 0 | Copied, bytes match |
| SHM | Copy | 0 / 0 | Copied, bytes match |
| Copy | Copy | 0 / 0 | Copied, bytes match |

The delivery observer exited 1 with `delivery_passed=false`, preserving the
failed baseline rather than treating observer completion as qualification success.
Every pair completed and root native cleanup independently left the private
namespace empty. Current-source evidence reproduces the earlier cross-UID HOLD.
The existing failure log still does not expose received length or exact native
mapping cause; no assertion of a specific permission-failure stage is added.

The publisher-copy safety profile additionally passed all 12 native cases:
matching delivery, namespace/runtime/pool-generation rejection, exclusive
expiry, foreign clock, truncated/oversized lengths, digest mismatch, publisher
loss and both peer aborts. The observer exited zero and required each exact
expected child status plus its rejection/copy-stage markers. Cleanup ran as
UID/GID 65534 without a root fallback in this profile; all cases ended empty,
including native reader-abort leftovers. This proves the fixture behavior for
this profile, not safe production namespace-wide cleanup.

Delivery logs/evidence:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-current-cross-uid-delivery-lm0a1no3`.
Copy safety logs/evidence:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-current-cross-uid-copy-safety-ieoel5g2`.
Command logs:
`/tmp/kinetra-zenoh-current-cross-uid-{delivery,copy-safety}.log`.

Owned runtime container
`c99332441442a66562e35250b468cffa600e9457663f25758f08db14dbc06198`
used the same pinned Python image, network none/private IPC, only read-only
repository/executable binds, no devices/privilege/ports. An independent final
`/dev/shm` check was empty. After both observer handles were terminal and evidence
copied out, the exact owned container was stopped, removed and confirmed absent.
Inspection: `/tmp/kinetra-zenoh-current-cross-uid-container{,-stopped}.json`.
No source, dependency or lockfile changed; no new Rust/Python test suite run is
claimed in this follow-up. Current-source live-reader stall and orphan-access
qualification still needs its own evidence. These transport findings neither
implement native camera perception nor authorize a pending execution architecture.
