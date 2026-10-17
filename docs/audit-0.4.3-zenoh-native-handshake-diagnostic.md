# Native SHM handshake permission diagnostic — 2026-10-02

## Observed failure and limits

The actual UID/GID 65534 subscriber trace identifies POSIX SHM open error 13
(EACCES) during native SHM `Recv InitAck`, at
`zenoh-shm-1.10.0/src/posix_shm/segment.rs:101`. The same subscriber then rejected
its sample with `LengthMismatch { expected: 4096, received: 6 }`.

This directly establishes failure to open the peer negotiation segment. It does
not prove that later payload data mapping was attempted and denied at that same
point, or identify what the six-byte representation contains. Kinetra did not
read/copy/dump that rejected content. The prior seven-byte length remains a
valid historical observation; short reported lengths vary and must not be
interpreted as a fixed format or zero bytes.

The native SHM/SHM pair returned subscriber/publisher statuses 1/0 with no
matching receipt. Subscriber-only copy, publisher-only copy and both-copy
profiles returned 0/0 with matching Copied receipts. The observer exits 1 with
`delivery_passed=false`. Production cross-UID SHM and automatic permission-error
fallback remain HOLD.

## Fixture-only implementation

The existing executable now calls `zenoh::try_init_log_from_env()` at startup,
using its already pinned dependency. Without RUST_LOG, no native logging
subscriber is installed. Runtime inspection confirmed that variable absent for
the default positive pair, which returned 0/0 and a matching SHM Borrowed receipt.
The diagnostic observer alone inherited narrowly scoped auth TRACE / universal
RX DEBUG filters. Existing external observers capture bounded logs.

This configures the vendor process logger only in the excluded experimental
fixture, not a production/control path. It adds no application global cache,
unsafe Kinetra code, new dependency, module or public protocol. Logging is not
allocation-free or timing qualification. The existing 1,069-line fixture retains
its reviewed two-process experiment and inline-test boundary. Source SHA-256:
`4efda5659fd3c870647adc53b3119856ab35058c98e3c257157a23da7e899485`.

## Correspondence with pinned primary source

`zenoh-transport` auth.rs:330 decodes InitAck, validates its challenge, then
opens the peer RXAuthSegment; the observed error branch returns without storing
that segment. `zenoh-shm` POSIX segment.rs:93 propagates the native open error,
with line 101 matching the captured trace. The universal RX implementation at
rx.rs:56 logs and drops messages when payload SHM conversion errors; reading
that source alone does not explain a short sample reaching application code.
`zenoh-util` log.rs:34 installs a subscriber only after parsing an environment
filter. Vendor code was read, not patched.

The installed registry lacks .cargo-checksum.json, so provenance checks instead
hashed all three cached crate archives against the nested Cargo.lock checksums
and compared the four inspected source files directly with their tar members.
All matched. Evidence: `/tmp/kinetra-zenoh-native-log-source-evidence.json`.
This binds unchanged locked source bytes, not signatures or source authenticity.

## Verification and retained artifacts

Root and separate qualification workspace each passed macOS format/check/
Clippy/tests, warnings denied and locked/offline compilation. Root passed 1,363
tests in 31 groups, zero failed/ignored, native ONNX enabled. The fixture passed
eight tests, zero failed/ignored. Architecture metadata checked 12 crates.
Logs: `/tmp/kinetra-zenoh-native-log-{root,zenoh}-{fmt,check,clippy,tests}.log`
and `/tmp/kinetra-zenoh-native-log-architecture.log`.

A fresh Linux arm64 build passed eight fixture tests, then actual default SHM
borrowing and the four diagnostic cross-UID profiles. The earlier 22-case native
matrix and 30 Python tests were not rerun in this logging-only follow-up; their
recorded artifact evidence remains historical. No Linux format/Clippy run is
claimed. Logs:
`/tmp/kinetra-zenoh-native-log-linux-{build,tests,default-pair,baseline-cleanup,cross-uid}.log`
and `/tmp/kinetra-zenoh-native-log-default-subscriber.log`.

Current artifact:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-native-log-artifact-z3pw_obh`.
Binary SHA-256:
`a2c417ef52a772d64eb187a12bacded1507ccf8dd53b65260282fbc017de371c`.
Manifest SHA-256:
`43e327cf055e25f5f0dc60c87b161bdde53221c728d8c03343eb99858a020b77`.
The complete 129-input inventory/current hashes, platform and pinned build image
were verified before native reuse and after completion. Earlier artifacts are
historical source snapshots, not current binaries.

Native trace, observations and all peer logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-native-log-cross-uid-pmv4vn3s`.

## Isolation and remaining scope

Build container: `f55f711ddaee41794b9e183c775c26bc9e3f08cd10891475dc43f5c81d04c825`.
Runtime container: `24149eda8330c22c34e830b6377a14b07bc44d8958aab584c8dcb2f88d52329e`.
The same pinned Rust/Python images as the prior audit used network none/private
IPC, no privilege/devices/ports, and only read-only binds. Native cleanup plus
independent empty-namespace checks separated default borrowing from cross-UID
observation. Final private SHM was empty. Both exact owned containers were
stopped, removed and confirmed absent after terminal child results and retained
evidence. Snapshots:
`/tmp/kinetra-zenoh-native-log-{build,runtime}-container{,-stopped}.json`.

No production source or lockfile changed; no physical hardware was opened or
commanded. Supported UID/access policy, observable failure/fallback and safe
application-scoped reclamation remain production gates. This does not authorize
a vendor patch, select a transport, or complete pending World-dependent Skill,
actual native camera/perception, host replay or physical bench work. The full
product goal remains active.
