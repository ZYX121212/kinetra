# Zenoh cross-UID native delivery qualification — 2026-10-02

## Result

**HOLD for cross-UID SHM delivery and automatic copy fallback.** In two actual
Linux arm64 observations, a root publisher with SHM enabled and a subscriber
launched as UID/GID 65534 with supplementary groups cleared produced subscriber
status **1**, publisher status **0**, and `Error: LengthMismatch`. Neither a
Borrowed nor a Copied matching-payload receipt was produced. Explicit copy mode
on both peers produced **0/0** and `is_shm=false bytes_match=true outcome=Copied`.

This is end-to-end native delivery evidence, extending the earlier
[cross-UID permission audit](audit-0.4.3-zenoh-cross-uid.md). It does not establish
that the subscriber was denied at a particular native mapping step: the fixture
log reports only LengthMismatch, not the received length or the native cause.
The earlier direct EACCES evidence and this failure must not be collapsed into
an unsupported causal diagnosis. Automatic permission-error copy fallback is
not established. Explicit copy delivers across these UIDs, so POSIX permissions
are not transport authentication or authorization.

## Implementation and failure gate

`tools/qualification/zenoh/run_pair.py` accepts optional paired subscriber user
and group arguments, passes them through Popen, and clears supplementary groups.
Publisher credentials remain inherited. Partial credential specifications fail
before spawning. Both exact owned child handles retain the shared 35-second
observation budget, finite termination/reaping waits, and status checks.

`observe_cross_uid.py` requires a root Linux execution and the explicit private
SHM assertion. It starts with an empty namespace, records both cases and bounded
logs, runs native root cleanup after the peers are reaped, and independently
requires the namespace to become empty. Observation completion is not delivery
success: both statuses must be zero and exactly one matching-payload receipt
must exist. The final observer exits **1** with `delivery_passed=false`, retaining
the completed observation and the successful explicit-copy case. No fabricated
successful fallback or suppressed failed-peer status is used.

The evidence JSON records credentials requested through Popen, rather than
claiming self-reported native process credentials. The prior separate permission
probe verified actual dropped UID/GID, empty groups and zero effective
capabilities; this turn executes the native subscriber through the same OS
credential mechanism. The fixed qualification identity and loopback session are
not authenticated remote admission. No physical device or actuator was opened.

## Actual environment and evidence

The preserved Linux binary was reused only after checking the complete current
129-file input set (including additions/deletions), every input SHA-256, the
binary digest, linux/arm64 platform and pinned build-image identity:

- Artifact: `/tmp/kinetra-zenoh-linux-artifact.sbWtVB/kinetra-zenoh-qualification`.
- Binary SHA-256: `ec5e601e2c3512a4bf5e0ba13c5a26a41f2a8145e485327ff934d5df7f11d9a8`.
- Rust build image: `sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
- Python runtime image: `sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.

The owned runtime container used network none, private/default IPC, read-only
repository and a single read-only executable bind, no device mappings and no
host ports. Inspect evidence is retained in
`/tmp/kinetra-cross-uid-container.json` and
`/tmp/kinetra-cross-uid-container-stopped.json`.

First observations and individual logs were copied to
`/tmp/kinetra-zenoh-cross-uid-8ecuv1hz`; the final failure-gated observations and
individual logs to `/tmp/kinetra-zenoh-cross-uid-o6t4deci`.
Final command output: `/tmp/kinetra-cross-uid-linux-final.log`.
Each failed SHM pair left three root-owned mode-0600 objects (12,288, 1,310,720,
and 16,777,216 bytes); root scans subsequently emptied the namespace. Explicit
copy left no objects. A final independent check confirmed zero entries before
stopping the parent sleep container. The exact owned container
`dae24d11e260bec5a440a8e9e3b55961c013fedb9db808a299cf8dd60ac289aa`
was removed and inspection confirmed absence. Its parent sleep shutdown status
is not either native pair's exit status.

All **25 Python behavioral/regression tests passed** on both macOS and Linux,
including partial credential rejection, subscriber-only credential forwarding,
failed process status despite a success receipt, and absent/ambiguous receipts:
`/tmp/kinetra-cross-uid-python-final.log` and
`/tmp/kinetra-cross-uid-linux-tests.log`.
Architecture metadata passed for 12 crates. Rust source, dependencies, manifests
and both locks were unchanged; no new Rust gate run is claimed for Python-only
changes. Root workspace tests do not turn this negative native qualification
into a production pass.

## Remaining production obligations

The production adapter must establish supported UID/access policy and an
explicit, observable failure or fallback contract, with authenticated admission
outside POSIX object permissions. Cross-UID mapping diagnosis, live-reader
recycling/reuse, actual sensor clock/freshness, stalled participants, and macOS
cleanup remain separate obligations. This qualification does not select Zenoh
as a production adapter or amend core/runtime dependency boundaries.

## Follow-up: asymmetric explicit-copy negotiation — 2026-10-02

The observer now runs all four combinations of per-peer SHM configuration and
records the actual subscriber/publisher flags separately. It continues to
retain the failed baseline and exit 1 for the full matrix; successful mixed
profiles do not silently reclassify the full cross-UID qualification as passed.

| Subscriber SHM | Publisher SHM | Subscriber/publisher status | Actual subscriber receipt | Objects after peers exit, before root scan |
| --- | --- | --- | --- | --- |
| Enabled | Enabled | 1/0 | None; LengthMismatch | 3 root-owned mode-0600 objects |
| Disabled | Enabled | 0/0 | Copied, matching 4,096-byte payload | 2 root-owned mode-0600 objects |
| Enabled | Disabled | 0/0 | Copied, matching 4,096-byte payload | 0 |
| Disabled | Disabled | 0/0 | Copied, matching 4,096-byte payload | 0 |

The publisher log in the subscriber-only copy case reports
`payload_len=4096 payload_is_shm=true`, while the subscriber reports
`shared_memory=false is_shm=false bytes_match=true outcome=Copied`. Thus an
explicitly SHM-disabled receiver successfully receives a copied payload from an
SHM-enabled sender in this fixture. This does not prove permission-error
fallback when both advertise SHM: that case still fails. In the publisher-only
copy case the sender reports `payload_is_shm=false`, and an SHM-enabled receiver
reports a matching Copied receipt.

These cases make a future explicit copy-only access profile concrete and
reviewable without adding a production adapter. Publisher-side disabling avoids
the observed residuals in these runs. Receiver-side disabling alone does not:
the two residual objects were 12,288 and 1,310,720 bytes, root-owned, mode 0600.
Each case's separate native root scan and namespace snapshot established zero
remaining objects before the next case. Session negotiation is neither remote
identity authentication nor permission to perform a robot action. No timing,
throughput, installed sensor freshness, or memory-allocation bound is inferred
from a 4,096-byte qualification payload and synthetic timestamp.

The unchanged cached binary and its complete 129-input manifest were revalidated
before reuse. The same pinned runtime image was used with network none, private
IPC, read-only mounts, no device mappings or host ports. Actual individual logs
and JSON are retained in `/tmp/kinetra-zenoh-cross-uid-nl3q5vki`, command output in
`/tmp/kinetra-cross-uid-mixed-linux.log`. The final observer exit status was **1**,
with `delivery_passed=false` and three individually successful copy cases.

**26 Python tests passed on macOS and Linux**, including a new observer-level
regression that verifies all asymmetric flag combinations reach the correct
peer, credentials remain subscriber-only, four cleanup scans occur, and a
failed baseline remains failure despite matching receipt text. Logs:
`/tmp/kinetra-cross-uid-mixed-python.log` and
`/tmp/kinetra-cross-uid-mixed-linux-tests.log`. Architecture metadata passed for
12 crates. No Rust source, dependency or lock change was made.

The exact owned runtime container
`0f6e0b80e0d6c83068bbd2373f0fa468931bd3be59b6f96b03c6b1ca764b4184`
was stopped and removed after all observation/test exec handles terminated and
an independent final check found zero SHM entries. Inspection confirmed absence.
Inspect snapshots are `/tmp/kinetra-cross-uid-mixed-container.json` and
`/tmp/kinetra-cross-uid-mixed-container-stopped.json`. Production SHM selection
remains HOLD pending its separate obligations.

## Follow-up: copy profile domain rejection and fault outcomes — 2026-10-02

The optional `--copy-safety` observer mode qualifies the previously successful
publisher-copy profile with a root publisher and UID/GID-65534 subscriber,
supplementary groups cleared. Publisher SHM is explicitly disabled; subscriber
SHM remains enabled, matching the asymmetric profile rather than changing both
peers to copy mode. Twelve actual native cases passed their expected statuses
and bounded stage-specific log gates:

| Case | Expected subscriber/publisher status | Required evidence |
| --- | --- | --- |
| Matching payload | 0/0 | is_shm=false, matching bytes, Copied receipt |
| Foreign namespace | 0/0 | NamespaceMismatch, payload not inspected, reader not retained |
| Foreign runtime generation | 0/0 | RuntimeGenerationMismatch, payload not inspected, reader not retained |
| Foreign pool generation | 0/0 | PoolGenerationMismatch, payload not inspected, reader not retained |
| Expired reference | 0/0 | Expired, payload not inspected, reader not retained |
| Foreign clock | 0/0 | ClockDomainMismatch, payload not inspected, reader not retained |
| Truncated payload | 0/0 | LengthMismatch, no byte inspection/copy, reader released |
| Oversized payload | 0/0 | LengthMismatch, no byte inspection/copy, reader released |
| Tampered digest | 0/0 | Payload inspected, explicit DigestMismatch fallback |
| Publisher omits payload | 0/0 | PublisherLost fallback after bounded receive timeout |
| Publisher aborts after publication | 0/134 | Matching Copied receipt before abort |
| Reader aborts after receipt | 134/0 | Matching Copied receipt before abort |

Expected rejection is a successful qualification case, not successful payload
consumption. The checker requires all case markers and exact peer statuses;
rejection/fallback cases cannot pass with a contradictory Copied or Borrowed
success. This fixture-level check does not prove the native transport avoided
mapping/allocation before the Kinetra application gate. Length rejection gates
precede the fixture's payload byte collection and hashing; digest mismatch
necessarily inspects bytes. The publisher-loss case actually reports
`registry_state=CleanupUnavailable` and a Fallback receipt, preserving uncertainty
rather than asserting native cleanup succeeded.

**New crash evidence:** the reader-abort case left two UID-65534, mode-0600
objects (12,288 and 1,310,720 bytes) before the root scan, while the other eleven
cases had zero. Therefore the earlier observation
that publisher-side copy had no residuals during normal completion is not a
crash cleanup guarantee. Every scan was independently followed by an empty
namespace snapshot; the final namespace check was also empty before container
shutdown. The application registry's CleanupUnavailable and the later explicit
root namespace scan are separate evidence, not interchangeable outcomes.

The actual command exited **0**, with twelve cases and `checks_passed=true`.
All individual logs and JSON are retained in
`/tmp/kinetra-zenoh-cross-uid-m4bafwev`; aggregate output is
`/tmp/kinetra-cross-uid-safety-linux.log`. The receipt timestamps remain synthetic
fixture clock values; this does not qualify installed sensor age, real restart
identity, throughput, hard-real-time execution or a production model/control
path. No robot action or physical device is involved.

All **28 Python tests passed** on macOS and Linux, including new negative gates
for missing stage markers, contradictory success, failed peers and exact
expected abort statuses. Logs are `/tmp/kinetra-cross-uid-safety-python.log` and
`/tmp/kinetra-cross-uid-safety-linux-tests.log`. Architecture metadata passed for
12 crates, and the complete 129-input Linux artifact manifest was revalidated
before using the unchanged binary. Rust source, dependencies and lock files
were unchanged; no fresh Rust gate run is claimed.

The same pinned images, private IPC, network none and read-only bindings were
used as the prior observations. The exact owned container
`d19d42d805b3c7b41ed70a2b9daa1b8e910d6b54b927d4f1f0e4009af86c8c70`
was stopped and removed after all test/observation exec handles completed and
logs were copied; inspection confirmed absence. Inspect snapshots are
`/tmp/kinetra-cross-uid-safety-container.json` and
`/tmp/kinetra-cross-uid-safety-container-stopped.json`.

This establishes the software fixture's rejection/failure behavior on one
explicit copy profile. The separate both-enabled cross-UID SHM failure remains
HOLD, as do production authentication, crash ownership/reclamation policy,
clock qualification and the other unresolved production obligations.

## Follow-up: same-UID cleanup without privileged retry — 2026-10-02

The `--copy-safety --subscriber-cleanup` mode now runs each native cleanup child
as UID/GID 65534 with supplementary groups cleared. It never retries as root.
JSON records the cleanup UID and both before/after object snapshots; the
observer requires the latter to be empty, independently of the native scan
return marker. This option is rejected unless `--copy-safety` is supplied, so
the both-enabled/root-object matrix cannot silently adopt this cleanup profile.
The parent observer and publisher remain root in this qualification; this is a
claim about cleanup-child privilege, not a wholly unprivileged deployment.

Actual Linux arm64 execution passed all **12** copy-profile cases with
`checks_passed=true`, `cleanup_uid=65534` and observer status **0**. The reader
abort still produced **134/0** and left two UID-65534 mode-0600 objects, sized
12,288 and 1,310,720 bytes. The directly owned peers were reaped before the
same-UID scan. That scan returned status 0 with its marker, and the independently
recorded snapshot proved **2 objects -> 0 objects**. All other eleven cases had
zero objects before and after their scans. A separate final namespace check
also confirmed zero entries before parent-container shutdown.

This supplies positive evidence for a same-UID reaper on the explicit
publisher-copy profile. It does not overturn the earlier foreign-UID denial of
root-owned objects, establish automatic background cleanup, or authorize a
production global namespace scan. The reviewed native source
`zenoh-shm-1.10.0/src/posix_shm/cleanup.rs` scans numeric `.zenoh` entries in the
whole namespace and does not filter by Kinetra episode/runtime ownership; its
iteration has no fixture entry bound. A production same-UID service may share
objects with other applications. Dedicated namespace/ownership policy and a
reviewed non-control-path cleanup boundary remain necessary. No scan is added
to a control loop, runtime, Agent or physical-device path here.

Complete native logs and before/after JSON are retained in
`/tmp/kinetra-zenoh-cross-uid-kwktvfp_`; aggregate output is
`/tmp/kinetra-cross-uid-reaper-linux.log`. The cached Linux binary was used only
after full 129-input-set/hash, artifact hash, platform and build-image validation.
No Rust source, manifest, dependency or lock changed.

All **30 Python tests passed** on macOS and Linux, including new observer-level
regressions that verify same-UID cleanup credentials, absence of root retry,
correct privilege labels, and failure when a normally returning scan leaves
objects. Test logs are `/tmp/kinetra-cross-uid-reaper-python.log` and
`/tmp/kinetra-cross-uid-reaper-linux-tests.log`. Architecture metadata passed for
12 crates. No fresh Rust gate run is inferred from Python-only changes.

The pinned runtime image used network none, private IPC, read-only repository
and executable mounts, no device mappings or host ports. The exact owned
container `7110160a0806f7256a440d47b648a7b445341f9da0826d3ec85ef2bcff87945c`
was removed after all observation/test exec handles completed and logs were
copied; inspection confirmed absence. Before/stopped inspect evidence is in
`/tmp/kinetra-cross-uid-reaper-container.json` and
`/tmp/kinetra-cross-uid-reaper-container-stopped.json`.

Production transport selection remains HOLD for the separate unresolved
cross-UID SHM, ownership/isolation, authentication, freshness and timing scopes.
