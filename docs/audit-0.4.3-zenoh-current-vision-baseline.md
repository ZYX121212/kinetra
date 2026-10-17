# Current-source IPC candidate requalification — 2026-10-02

## Decision

Production Zenoh SHM remains **HOLD**. A freshly rebuilt current-source candidate
passes its bounded data-plane checks and specific same-UID/live-reader/explicit
private-namespace cleanup profiles. Root-publisher cross-UID delivery and automatic
exit reclamation fail their observed gates. Copy delivery works in specific
explicit-copy and automatically negotiated directions, not every role/permission
combination. These results do not authorize a production adapter or transport.

## Previous current-source checkpoint before the pressure probe

The preserved 129-input negotiation artifact differed from the current source in
21 files and omitted three newly introduced core/runtime source files. It was not
reused or overwritten. Exact drift inventory:
`/tmp/kinetra-current-ipc-source-drift.json`.

A new locked/offline linux/arm64 build used the existing pinned Rust image
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Artifact directory: `/tmp/kinetra-current-ipc-artifact-8tfmze45`.
Binary SHA-256:
`3de17dfec89259904673821283428d91db87189d03564ed64a87b2d9033f9318`.
Manifest SHA-256:
`c01c6ce6b64eb7471764b1371cffc64590e54e0ce8fd4f61a5b21743037e25fd`.

The manifest binds the complete current 132-input qualification/core/runtime
inventory, exact binary hash, platform and build image. Inventory/binary checks
passed before and after runtime use and against that checkpoint source. The
subsequent pressure-probe source and final artifact are recorded below; this
older artifact no longer binds the revised fixture. This is the
candidate's dependency scope, not the root workspace's separate 300-input scope.
The candidate is still the existing reviewed qualification-only Zenoh 1.10.0
nested workspace; no production source, dependency, lockfile or module changed.

## Actual tests and data plane

- Eight candidate Rust tests passed in the fresh Linux build.
- All 34 existing Python helper tests passed in the pinned runtime image.
- All 22 actual two-process SHM/copy matrix cases passed with exact expected peer
  statuses, including intentional abort status 134. A positive receipt marker
  alone was not used to override a wrong status.

The matrix covers borrowed/copy payloads, publisher loss, runtime/pool/namespace
substitution, exclusive expiry, foreign clocks, digest mismatch, payload bounds
and both abort roles. It does not prove actual sensor clock alignment, arbitrary
image/model workloads, hard real-time behavior or physical actuator performance.

Runtime image:
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.
Evidence: `/tmp/kinetra-current-ipc-lifecycle-5_9f5vg4`, including matrix peer logs,
34-test output, artifact manifest, helper hashes and per-container cleanup proof.

## Lifecycle and permissions

The live reader retained its actual native SHM view while its publisher was
reaped and an explicit native scan occurred, then produced a matching Borrowed
receipt. Verification/copy occurred after the live scan, not before it. Final
explicit cleanup independently left the tested private namespace empty.

Automatic clean/abort/restart observations completed but failed reclamation:
publisher-abort residual count stayed five through the quiet interval, reader-abort
count stayed three, and each restart left three current objects. Restart removed
old observed object identities but did not establish an empty namespace. Observer
exit 1 and `namespace_empty_after_restarts=false` are retained as failed evidence.
The quiet observation interval is not a claimed cleanup deadline.

A separate explicit-cleanup experiment passed independent empty-namespace checks.
Foreign-UID access to the tested root-owned mode-0600 objects was denied. Foreign
native cleanup returned without reclaiming those identities; root cleanup emptied
the tested namespace. Successful scan return is not proof of reclamation.
Native scans operate on the disposable namespace, not application-owned production
objects; they were not introduced into any actuator/control path.

## Cross-UID data and directional negotiation

Four root-publisher/UID-65534-subscriber combinations were rerun. Both peers
configured for SHM failed to deliver a matching receipt, with subscriber/publisher
statuses 1/0. Subscriber-copy, publisher-copy and both-copy delivered matching
Copied receipts. The complete default cross-UID observer retains exit 1 rather
than converting those three successes into an all-profile pass.

The existing publisher-copy safety cohort also passed all 12 cases, including
identity/time/digest/length rejection, publisher loss and peer abort. Evidence:
`/tmp/kinetra-current-ipc-cross-uid-zwj5avtm/{cross_uid,copy_safety}/native-logs`.

Actual native transport API reports, with both peers requesting SHM, confirm:

| Publisher UID | Subscriber UID | Publisher/subscriber negotiated SHM | Subscriber/publisher status | Receipt |
| --- | --- | --- | --- | --- |
| 0 | 0 | true/true | 0/0 | Borrowed |
| 0 | 65534 | true/false | 1/0 | None |
| 65534 | 0 | false/false | 0/0 | Copied |
| 65534 | 65533 | false/false | 0/0 | Copied |
| 65534 | 65534 | true/true | 0/0 | Borrowed |

All five directional cases completed; the whole observer retains exit 1 and
`delivery_passed=false`. Peer state comes from the native API, not CLI flags.
Requested UID/GID and cleared supplementary groups are recorded; this is not a
claim that every peer reported its full effective credentials/capabilities.
Evidence: `/tmp/kinetra-current-ipc-credentials-narrow-3clw8hw4`.

## Failed diagnostic attempts retained

The first credential-direction invocation was rejected before native observation
because its required diagnostic environment was absent. That failure is retained
in the original cross-UID driver's `credential_directions/observer.log`; the
successful earlier delivery/copy-safety runs retain their own observations. The
combined driver failed, so no complete successful driver result is claimed.

A subsequent broad `RUST_LOG=zenoh=debug` attempt exceeded the existing reader-log
capacity in the first case. It failed closed and did not establish a complete
credential matrix. Evidence: `/tmp/kinetra-current-ipc-credentials-g635ft8l`.
A fresh attempt restricted logs to `RUST_LOG=zenoh_shm=debug`, preserved the same
log bound, and completed the five native directional observations above. No helper
was changed and no evidence limit was widened to make the experiment pass.

## Ownership and remaining product gates

Each container used network none/private IPC, no devices, ports or privilege, and
read-only source/artifact mounts. The build additionally used a read-only registry.
All twelve exact owned containers were stopped/removed and independently inspected
absent, including failed diagnostic attempts. Unrelated Docker resources and host
SHM were not touched. Destroying a failed private namespace after recording its
residuals is not counted as native automatic reclamation.

Source, binary and helper hashes matched that checkpoint source after execution. No root Rust
source changed, so no new root fmt/check/Clippy/test run is claimed. Prior current
root qualification remains 1,461 tests per platform in the evidence-stage audit;
its counts are not added to the separate candidate/helper/native-case counts.

This replaces stale candidate evidence with current-source observed results and
preserves the unresolved production IPC gaps. It does not select a transport,
authenticate Agent admission, provide production object-scoped reclamation or
qualify cross-process camera/model/control deployment. Native visual architecture
approval, real perception/calibration, physical bench/safety, full SDK/deployment
and the rest of the original vision remain outstanding. No real actuator was
opened or commanded; the complete goal stays active without raising its approximate
60% engineering estimate from these test counts.


## Final bounded allocator-pressure checkpoint

The existing qualification fixture now supports publisher-only `--pressure-gc`.
It requires an unmodified SHM payload and a reader acknowledgement reporting an
actual native view before starting pressure. The reader keeps the original sample
and registry lease for eight seconds, without an application verification copy.
The acknowledgement is isolated-fixture synchronization, not authenticated admission.

The publisher retains additional 4096-byte native buffers in a fixed 16384-byte
provider. At most eight default `JustAlloc` attempts establish exhaustion; failure
to exhaust, unexpected native errors or observed calls over 100 ms reject the
probe. After releasing one extra buffer, native safe `GarbageCollect` must recover
one allocation while the original reader still holds its sample. No unsafe GC or
`BlockOn` allocation policy is used. Initial native provider/allocation and the
pressure probe run on blocking workers, outside async executor threads. These
finite fixture checks and measured call durations do not establish control-path
nonblocking behavior or hard real-time scheduling.

Final locked/offline Linux arm64 artifact:
`/tmp/kinetra-current-ipc-artifact-85g32a6h`.
Binary SHA-256:
`310d7469a5ba51cc65e8ec4286647892ed93ae243627775c102779b9c69e4621`.
Manifest SHA-256:
`009b951eb164483cb4d263ae30527041271f2502bbbe8b60adbc04d7774ad2f3`.
All 132 dependency inputs and observer-source hashes remained unchanged before
and after the final run. Intermediate pressure artifacts are not used as final
source qualification.

The final isolated Linux observation reported:

| Check | Actual result |
| --- | --- |
| Extra native buffers held before exhaustion | 2 |
| Longest observed allocation attempt | 19 microseconds |
| Safe allocation recovery | 13 microseconds |
| Publisher already reaped before live native scan | true |
| Reader alive throughout scan | true |
| Original 16384-byte payload segment identity retained | true |
| Reader byte/digest verification after pressure and scan | Borrowed, exit 0 |
| Final explicit cleanup namespace | empty |

Result: `live_view_and_final_cleanup_verified`, with structured allocator metrics.
Missing/ambiguous reports, invalid buffer counts and excess measured latency are
rejected by the observer. Evidence:
`/tmp/kinetra-pressure-runtime-a189salp/pressure/native-logs`, including peer logs,
cleanup logs and `observations.json`. This is one same-UID finite-pool configuration;
it does not qualify arbitrary workloads, slot-reuse races or automatic orphan
reclamation. The native global scan remains restricted to a disposable private IPC
namespace and stays outside the production runtime.

Validation of final source:

- Candidate fmt/check/Clippy `-D warnings` and nine Rust tests pass on macOS;
  fresh locked/offline Linux build and all nine candidate tests pass.
- All 35 Python helper tests and all 22 actual SHM/copy matrix cases pass in the
  pinned private Linux runtime, with exact expected child statuses.
- Required root fmt/check/Clippy/workspace all-targets tests pass on macOS;
  Linux locked/offline workspace check/tests pass. Each platform has 1,461 tests
  across 32 groups, zero failed/ignored, with native ONNX enabled.
- DTO generation and all 12 architecture metadata declarations pass. Three extra
  Linux supervised cohorts each pass all 39 cases. The native-bootstrap coordinate
  regression records 48 events, Verified, stationary, Clean and reaped. It remains
  a coordinate/model-bootstrap demonstration, not native visual World inference.
- Linux root inventory binds 300 unchanged inputs. Root logs:
  `/tmp/kinetra-pressure-root-final-{fmt,check,clippy,test,generation,metadata}.log`,
  `/tmp/kinetra-pressure-root-linux-{check,test,build,native}.log` and
  `/tmp/kinetra-pressure-root-linux-supervised-repeat-{1,2,3}.log`.
  Candidate logs: `/tmp/kinetra-pressure-nested-{fmt,check,clippy,test}.log`.

The build, three runtime containers and root Linux container were stopped/removed
and independently inspected absent by exact owned IDs. Final empty SHM evidence
was recorded before container destruction. No host SHM, unrelated containers or
physical devices were touched.

Only the existing candidate Rust fixture and two existing Python helper/test files
changed; no production dependency, lockfile, schema, crate or module-tree change.
Earlier cross-UID/automatic-cleanup failures remain recorded against their explicit
checkpoint artifact; this new pressure run does not rerun or resolve those gates.
Production IPC remains HOLD. Pending native-visual/host-replay architecture, real
perception/calibration, physical bench/safety and full SDK/deployment remain open.
The original full goal stays active at an approximate 60% engineering estimate.


## Two held readers, one killed before the live scan

The existing observer gained optional `--kill-held-reader`. It starts exactly two
native sample holders, requires both pre-copy SHM markers and a reaped publisher,
then kills and reaps exactly one owned reader before the native orphan scan. The
survivor must remain alive through that scan and subsequently verify original
bytes/digest. The killed reader is explicitly unverified; no receipt is fabricated.
The three owned children share the existing finite observation/cleanup budgets.

Actual Linux combined-pressure fault observation passed with the same checkpoint
artifact `85g32a6h`: killed reader status -9, survivor status 0 and Borrowed receipt;
two extra native allocations, longest observed call 62 microseconds and safe
recovery 21 microseconds. Objects were 10 before the fault, 10 after fault/before
scan, 5 after the live scan, 1 after survivor release and 0 after final explicit
cleanup. The original 16384-byte payload region survived the live scan. This does
not prove automatic reclamation, every interleaving or arbitrary reader counts.

All 35 Python helper tests passed. A separate ordinary one-reader/default-mode
observation also passed after the observer change. Evidence:
`/tmp/kinetra-surviving-reader-runtime-8jk8r2h4`,
`/tmp/kinetra-surviving-reader-default-1yh5j5ao`.
All three exact owned runtime containers were stopped/removed and independently
inspected absent. Source/helper manifests bind the observation checkpoint. No Rust
or production transport changes were made for this fault observer.

Subsequent approved V0.7 core/ONNX visual-input modules change the source inventory;
this IPC artifact is historical checkpoint evidence, not a binary qualified against
those later inputs. Production IPC remains HOLD; that source change does not
resolve the retained cross-UID and automatic-cleanup failures.
