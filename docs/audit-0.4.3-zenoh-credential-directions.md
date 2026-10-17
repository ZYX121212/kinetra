# Native credential-direction qualification — 2026-10-02

## Result and scope refinement

Five actual Linux publisher/subscriber configurations ran with both peers
configured for SHM, no explicit copy flag, using the current source-bound native
artifact and diagnostic transport-info API. Results:

| Publisher UID/GID | Subscriber UID/GID | Publisher / subscriber API SHM support | Subscriber / publisher exit | Matching receipt |
| --- | --- | --- | --- | --- |
| 0 / 0 | 0 / 0 | true / true | 0 / 0 | Borrowed |
| 0 / 0 | 65534 / 65534 | true / false | 1 / 0 | None |
| 65534 / 65534 | 0 / 0 | false / false | 0 / 0 | Copied |
| 65534 / 65534 | 65533 / 65533 | false / false | 0 / 0 | Copied |
| 65534 / 65534 | 65534 / 65534 | true / true | 0 / 0 | Borrowed |

The root-publisher / unprivileged-subscriber case retains the failed asymmetric
negotiation and length rejection. Reverse direction and two different
unprivileged UIDs converge on non-SHM transport and successfully copy matching
payload, even though both requested SHM. This refines the prior conclusion:
automatic copied delivery exists for these particular native profiles; it is
not reliable for every permission/role combination. Production root-publisher
cross-UID SHM and a general automatic permission-error fallback remain HOLD.

The observer completed all five cases, retained `delivery_passed=false` and
exited 1. Four successful profiles do not convert the failed full matrix into
qualification success. Native support flags are actual peer reports, not
inferred from the requested configuration. Popen UID/GID values and cleared
supplementary groups are recorded as requested OS credentials; this does not
claim each native process printed its full effective capability set.

## Implementation and tests

`run_pair` now accepts optional publisher credentials independently of subscriber
credentials. Each user/group pair must be complete before any process/log starts;
each credentialed peer clears supplementary groups. Existing timing, exact owned
child handles, bounded termination/reaping and status handling remain unchanged.

The existing cross-UID observer gains a `--credential-directions` mode requiring
native RUST_LOG diagnostics and rejecting conflicting copy-safety options.
Every profile records one actual report per role, both statuses, matching
Borrowed/Copied receipts and post-pair objects. Missing, repeated, ambiguous or
wrong-role native reports fail rather than substituting configuration flags.
Root native cleanup plus independent empty-namespace checks occur after each
reaped pair. This qualification-only global scan is not a production cleanup API.

Four existing Python files changed: run_pair.py, test_run_pair.py,
observe_cross_uid.py and test_cross_uid.py. No new module/directory, production
source, Rust code, dependency or lockfile changed. New behavioral tests cover
publisher-only and separate per-peer credential forwarding, both partial
credential pairs, mandatory unique native state reports and failed child status
despite claimed matching receipt. All **34 Python tests passed** on macOS and
Linux. The earlier intermediate test run predates final observer tests and is
not used as final evidence. Architecture metadata passed for 12 crates.

Logs: `/tmp/kinetra-zenoh-credential-directions-macos-final-tests.log`,
`/tmp/kinetra-zenoh-credential-directions-linux-tests.log` and
`/tmp/kinetra-zenoh-credential-directions-native.log`.
Python input hashes:
`/tmp/kinetra-zenoh-credential-directions-python-manifest.json`.
Rust was unchanged, so no new Rust gate run is claimed; prior gates are recorded
in [the asymmetric negotiation audit](audit-0.4.3-zenoh-asymmetric-negotiation.md).

## Artifact binding and retained native evidence

The existing current binary was reused only after validating the complete
129-input inventory/hashes, its binary hash, linux/arm64 platform and pinned
Rust build image. Those checks and the four Python input hashes matched again
after execution. Artifact:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-negotiation-artifact-6jhke6q2`.
Binary SHA-256:
`23f21c9b4b93932d3f949b0a3d82fd85d33613b172de8a47041b042589ed5613`.
Native evidence JSON and peer logs:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-credential-directions-qre3_99w`.

Owned container:
`bf1915756eee2b8aece6f2c5a2d8debf466ffbae6f635f061efaf27b119ec40c`.
Pinned Python image:
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.
It used network none/private IPC, no devices/privilege/ports, read-only repository
and executable binds. The baseline and final private SHM namespace were
independently empty; every case's native root cleanup was verified empty.
After terminal tests/observer results and retained evidence, the exact owned
container was stopped, removed and confirmed absent. Snapshots:
`/tmp/kinetra-zenoh-credential-directions-container{,-stopped}.json`.

## Remaining delivery

These are fixed local native experiments, not authenticated transport, installed
sensor timing, application-scoped reclamation or physical device qualification.
The asymmetric root-publisher failure remains unresolved; no vendor patch or
production adapter was created. World-bound Skill and host replay structural
approvals, real camera/perception integration and physical bench inputs remain
pending. No actual actuator was opened or commanded; the full vision remains active.
