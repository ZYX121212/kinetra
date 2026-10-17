# Linux live reader across explicit orphan cleanup

Date: 2026-10-02. Production selection remains **HOLD**.

## Implemented qualification

The subscriber-only `--hold-reader` fixture flag retains the received SHM
sample and Kinetra reader lease for eight seconds before copying payload bytes
for verification. Duplicate flags or a publisher using that flag fail parsing.
The ready marker explicitly reports SHM and `payload_copied=false`.

`observe_live_reader.py` runs in an explicitly confirmed private Linux SHM
namespace. It requires an empty baseline, owns both fixture subprocess handles,
and waits for the ready marker and the publisher's reaped zero exit status.
Only then does it run the separately owned explicit vendor scan. Reader liveness
is checked both before and after that scan. At least one exact name/device/inode
identity must remain, followed by the reader's zero exit and a correct borrowed
SHM byte/digest receipt. Final post-reader cleanup must leave no named objects.

Reader readiness and completion share a 35-second observation deadline.
Separately owned scans have finite observation and TERM/KILL reaping waits;
the final scan has its own 35-second allowance. Logs and directory collection
are bounded. Interruption/failure attempts termination and reaping only of owned
children and preserves observation JSON. These are test observation budgets,
not hard real-time guarantees for native/kernel/filesystem work.

## Actual execution

The fresh root-UID Linux arm64 runtime had zero baseline objects. With the
publisher already reaped and the subscriber still holding its native view before
any application byte copy, the following directory states were recorded:

| Stage | Objects | Evidence |
|---|---:|---|
| Reader holding view before scan | 6 | publisher reaped, reader alive |
| After live scan | 4 | four exact identities retained, including 16384-byte payload segment |
| Reader released and reaped | 1 | original bytes and digest matched; Borrowed receipt |
| Final explicit scan | 0 | empty namespace before container destruction |

The subscriber's first payload byte copy and digest verification occur after
the live scan. Thus a previously copied Vec cannot substitute for a surviving
native view. The fixture still performs a bounded copy to verify bytes; this is
not a claim that the entire application verification is zero-copy.

The actual observation completed with exit status zero and result
`live_view_and_final_cleanup_verified`. The observer records the object
identities and checks liveness and exact outcomes, rather than accepting a scan
return marker alone. This supports immutable-view survival in this one
same-UID/native-adapter configuration, not every slot recycling or crash race.

## Environment and validation

Linux 6.12.76-linuxkit arm64, cached Rust 1.96.0 build image and Python 3.10.20
runtime image from the previous Linux qualification. Repository/registry mounts
were read-only; runtime artifact mount read-only; network disabled; no physical
device, privileged mode or host port. Artifact SHA-256:
`ec5e601e2c3512a4bf5e0ba13c5a26a41f2a8145e485327ff934d5df7f11d9a8`.

Build container:
`8fb9cdc62a0662d04d4bf4602378e49891820545dc55e1df4cda2d75d73c3c0d`.
Runtime container:
`143d86b4dea7cf22190699f65cf14e4f2c35adce2f63c577bbdd91c07b91e397`.
After all observation and test commands were terminal, logs were retained and
both owned containers and the build's anonymous volume were removed. Final
inspection confirmed their exact IDs absent. The zero-object cleanup snapshot
preceded container destruction; unrelated services were untouched.

Root required formatting/check/Clippy `-D warnings`/workspace all-target tests
passed, with 1343 tests across 31 groups, no ignored tests and the qualified
native ONNX Runtime environment. Candidate formatting/check/Clippy and eight
tests passed on macOS; Linux offline build and all eight tests passed. Eighteen
Python regressions passed on macOS and Linux, including bounded log inspection
and rejection of same-name/new-inode identity substitution. Architecture
metadata check passed for all 12 crates. No dependency or lockfile changed.

Command in the isolated runtime:

```text
python3 observe_live_reader.py /workspace/tools/qualification/zenoh/target/debug/kinetra-zenoh-qualification --isolated-shm
```

Retained evidence:

```text
/tmp/kinetra-zenoh-live-linux-build-tests.log
/tmp/kinetra-zenoh-live-linux-artifact.log
/tmp/kinetra-zenoh-live-linux-observation.log
/tmp/kinetra-zenoh-live-linux-dod7_ty0/observations.json
/tmp/kinetra-zenoh-live-linux-dod7_ty0/subscriber.log
/tmp/kinetra-zenoh-live-linux-dod7_ty0/live.cleanup.log
/tmp/kinetra-zenoh-live-linux-dod7_ty0/final.cleanup.log
/tmp/kinetra-zenoh-live-python-tests.log
/tmp/kinetra-zenoh-live-linux-python-tests.log
/tmp/kinetra-zenoh-live-fixture-check.log
/tmp/kinetra-zenoh-live-fixture-clippy.log
/tmp/kinetra-zenoh-live-fixture-tests.log
/tmp/kinetra-zenoh-live-workspace-check.log
/tmp/kinetra-zenoh-live-workspace-clippy.log
/tmp/kinetra-zenoh-live-workspace-tests.log
/tmp/kinetra-zenoh-live-linux-containers.json
/tmp/kinetra-zenoh-live-linux-containers-stopped.json
```

The 1066-line private Rust fixture remains a single candidate test responsibility,
with codec and fault-test content; its size was reviewed under the Rust skill's
fixture exception. No new Rust module, crate or production interface is created.

## Open qualifications

The fixed independent fixture timestamp is still synthetic; the eight-second
hold does not qualify physical sensor expiry or clock synchronization. Cross-UID
permissions, reuse while a reader is alive, concurrent reader death/cleanup,
bounded cleanup work in a shared namespace, production lifecycle policy and
macOS orphan reclamation remain open. The global scan stays outside the actuator
path and this slice does not select a production transport.


## Later finite-pool pressure qualification

The later current-source pressure checkpoint in
`docs/audit-0.4.3-zenoh-current-vision-baseline.md` adds an optional
`--pressure-gc` mode to this same observer. In a disposable private Linux namespace:

```text
python3 observe_live_reader.py /qualifier --isolated-shm --pressure-gc
```

This mode requires native exhaustion and safe recovery metrics while the reader
holds its original sample, then still requires the existing post-scan bytes/digest
and empty final-cleanup checks. It qualifies one fixed same-UID pressure profile;
arbitrary slot recycling, concurrent reader death, cross-UID permissions and
production object-scoped cleanup remain open. Earlier artifact/test counts above
are historical and are superseded for current source by the linked checkpoint.
