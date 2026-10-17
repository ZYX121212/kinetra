# Native asymmetric SHM negotiation evidence — 2026-10-02

## Actual peer-reported state

The fixture now samples Zenoh's existing session transport-info API after
publisher matching / subscriber metadata arrival, without reading payload bytes.
Each isolated peer reported its own transport SHM support flag:

| Native profile | Publisher API is_shm | Subscriber API is_shm | Subscriber / publisher status | Outcome |
| --- | --- | --- | --- | --- |
| Same UID, both configured SHM | true | true | 0 / 0 | Matching Borrowed |
| Root publisher / UID 65534 subscriber, both configured SHM | true | false | 1 / 0 | No matching receipt; length rejection |
| Subscriber explicitly copy | false | false | 0 / 0 | Matching Copied |
| Publisher explicitly copy | false | false | 0 / 0 | Matching Copied |
| Both explicitly copy | false | false | 0 / 0 | Matching Copied |

The failing subscriber also logged POSIX open error 13 at SHM InitAck, then
`LengthMismatch { expected: 4096, received: 6 }`. This establishes asymmetric
peer-reported SHM support in the failed native pair. It does not turn the
reported transport flag into proof of a completed bidirectional handshake or
successful payload mapping. The negative observer retains exit 1 and
`delivery_passed=false`; successful copy profiles do not override that result.

## Source-supported explanation, distinguished from observation

The pinned 1.10.0 source has these relevant paths:

1. SHM InitAck POSIX open failure returns without storing the peer RX segment.
2. `shm_init_result` constructs TransportShmConfig from a retained RX segment,
   while independently disabling link handoff if both leases are not present.
3. Sender mapping marks an existing SHM buffer as ShmPtr when the partner's
   transport configuration supports that protocol. The codec serializes
   ShmBufInfo rather than the original data bytes for such a slice.
4. The receiver reconstructs serialized ShmPtr slices inside its SHM mapping
   path; universal RX invokes that mapping only if its SHM context is present.

Taken together with actual true/false peer reports and short rejected sample,
these paths support the explanation that a native SHM descriptor can arrive at
an endpoint without a compatible reconstruction context. This is a
source-supported causal inference, not a decoded inspection of the six rejected
bytes or a complete instrumented wire trace. Variable six/seven-byte lengths
from earlier runs remain observations, not a fixed format assertion. No failed
payload was copied, resized, relabeled as normal data or accepted without digest
and reference checks. No vendor source was patched and no proposed fix was tested.

Eight inspected upstream source files in zenoh, zenoh-transport and zenoh-codec
matched their cached crate tar members; all three archives matched the nested
Cargo.lock package checksums. Machine-readable primary-source evidence:
`/tmp/kinetra-zenoh-negotiation-source-evidence.json`.

## Fixture-only refinement

`log_transport_state` is opt-in via RUST_LOG, uses the already enabled unstable
Zenoh transport-info API, and examines at most two iterator entries. Missing or
multiple transports return a fixture error; it never invents a peer state.
The fixed experiment has one peer, no multicast discovery and one loopback
endpoint. Vendor snapshot internals may allocate or lock; this is asynchronous
qualification diagnostics, not a control-path or bounded-work guarantee for an
installed runtime. Only role and SHM support are printed, not peer addresses,
payload data, device handles or authority.

Only `tools/qualification/zenoh/src/main.rs` changed in Rust. It remains a
1,094-line experimental fixture with inline tests and the same reviewed boundary.
No new crate/module/dependency/public protocol or production code changed.
Source SHA-256:
`879d04675d82a08737bb8b530704423384be10f8574b81a64527ebdc4258fca0`.

## Checks and retained native evidence

All required macOS Rust gates passed for root and separate fixture: format,
locked/offline check, Clippy with warnings denied, and tests. Root passed 1,363
tests in 31 groups, zero failed/ignored, native ONNX enabled. Fixture passed
eight tests, zero failed/ignored. Architecture metadata passed for 12 crates.
Logs: `/tmp/kinetra-zenoh-negotiation-{root,zenoh}-{fmt,check,clippy,tests}.log`
and `/tmp/kinetra-zenoh-negotiation-architecture.log`.

The new Linux artifact passed eight fixture tests, an actual same-UID SHM pair
and all four diagnostic cross-UID observations. The 22-case full native matrix
and 30 Python tests were not rerun for this metadata-only refinement; their
prior artifacts retain their historical scopes. No Linux format/Clippy is claimed.
Logs: `/tmp/kinetra-zenoh-negotiation-linux-{build,tests,same-uid,baseline-cleanup,cross-uid}.log`
and `/tmp/kinetra-zenoh-negotiation-same-{publisher,subscriber}.log`.

Native cross-UID observations and peer logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-negotiation-cross-uid-mxzd6ls1`.
Artifact:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-negotiation-artifact-6jhke6q2`.
Binary SHA-256:
`23f21c9b4b93932d3f949b0a3d82fd85d33613b172de8a47041b042589ed5613`.
Manifest SHA-256:
`5772976edbf6231bae4fa581b90459950ff2593c0d47c8d858a0c7eba1ae0563`.
Complete 129-input inventory/current hashes, binary, platform and pinned build
image were validated before native execution and after completion.

## Isolation, decision and remaining work

Build container: `bdb7dd2bf6cd5ba3b9823155ebddc0b04b9fb9f4067f6eef28200dcaf44034ba`.
Runtime container: `90b129c760b0ada9387ea302c0803c62547bd60d611571214ddc66764bb877bf`.
The pinned Rust/Python images from prior audits used network none/private IPC,
no privilege/devices/ports, only read-only binds. Native cleanup and independent
empty-namespace checks separated same-UID borrowing from cross-UID observation;
final private SHM was empty. Both owned containers were stopped, removed and
confirmed absent after terminal child results and saved evidence. Snapshots:
`/tmp/kinetra-zenoh-negotiation-{build,runtime}-container{,-stopped}.json`.
Both lockfiles remain unchanged; no physical hardware was opened or commanded.

Production cross-UID SHM remains HOLD. A vendor fix or a production adapter
failure/copy profile needs its own review and native acceptance; changing POSIX
permissions is not authentication. The pending World-bound execution / host
replay structural proposals and physical bench inputs remain pending. Actual
camera/perception, complete sensor/model/action causal recording, deployment
and SDK/ecosystem work still remain original requirements. The full goal is active.
