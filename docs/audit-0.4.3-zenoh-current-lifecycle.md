# Current-source native SHM lifecycle qualification

Date: 2026-10-02. Production candidate remains **HOLD**.

## Findings

Four fresh Linux arm64 private IPC namespaces exercised the current source-bound
native artifact. These replace historical-artifact assumptions for these fixed
lifecycle scenarios; they do not qualify a production camera data plane.

| Scenario | Observer exit | Observed outcome |
|---|---:|---|
| Live borrowed reader across native cleanup | 0 | Reader stayed alive; delayed bytes/digest matched; final explicit scan emptied namespace |
| Clean/aborted peers and restarts, automatic cleanup | 1 | Old identities removed at restart, but three new residual objects remained after final exit |
| Same sequence with explicit root cleanup | 0 | Independent empty-namespace check passed after each explicit scan |
| Foreign UID access and cleanup | 0 | Access denial and ineffective foreign cleanup observed; root scan emptied namespace |

The automatic observer completed its observations but failed its cleanup gate.
Its exit 1 is retained. Both abort roles produced the expected status 134 while
the surviving peer exited 0 and retained a correct Borrowed receipt. Publisher
abort left five objects through a two-second quiet window; reader abort left
three. Restart removed all observed old name/device/inode identities, then left
three new residual objects. Two seconds is an observation window, not a claimed
reclamation deadline. Explicit native cleanup subsequently emptied each tested
namespace before container destruction in the separate explicit experiment.

The live reader held its native view for eight seconds before verification.
With publisher reaped, cleanup changed the object count from six to four while
retaining four exact identities, including the 16,384-byte payload segment.
Reader exit was zero with `is_shm=true bytes_match=true outcome=Borrowed`.
One residual remained after reader release; final explicit cleanup removed it.
The bounded verification copy occurs after the live scan, so a previously copied
buffer cannot substitute for native-view survival. This does not prove TTL,
sensor clock alignment, pool exhaustion or arbitrary concurrent reader safety.

Three root-owned mode-0600 residuals remained in the permissions experiment.
The access probe independently reported UID/EUID/GID/EGID 65534, no supplementary
groups and zero effective capabilities. All six read/read-write opens returned
EACCES (13). The foreign-UID native cleanup returned zero with its scan marker,
but all three exact object identities remained. Root cleanup left zero objects.
A successful void native scan is therefore insufficient evidence of reclamation.
POSIX object permissions do not supply authenticated Agent admission.

## Evidence and artifact binding

Evidence directory:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-current-shm-lifecycle-tnjthim5`.
Each scenario retains native observations JSON, peer/cleanup logs, observer
stdout/status, owned container ID, creation/stopped inspection and removal proof.
`results.json` records the four independent observer outcomes.

Artifact:
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-zenoh-negotiation-artifact-6jhke6q2`.
Binary SHA-256:
`23f21c9b4b93932d3f949b0a3d82fd85d33613b172de8a47041b042589ed5613`.
The complete 129-input inventory and hashes, binary hash, platform and pinned
build image matched before and after execution. The four Python observer/helper
hashes also matched after execution and are retained in `observer-source.json`.
The Python runtime image was
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`.

Each container used network none/private IPC, no privilege/devices/ports, and
exactly two read-only bind mounts (repository and executable). Each owned
container was stopped after terminal observer results, inspected stopped,
removed and independently confirmed absent. No unrelated Docker resource was
changed. The automatic-failure namespace was destroyed only after its residual
objects were recorded; its destruction is not counted as native reclamation.

No production source, dependency, lockfile or Rust code changed. Existing
observers were exercised, so no new Rust or Python unit-test run is claimed.
The experiment driver is retained at `/tmp/kinetra-current-lifecycle.py`.

## Product implication

The candidate supports this fixed same-UID borrowed-view survival and explicit
root reclamation profile. Automatic exit reclamation and cross-UID cleanup remain
unqualified for production, in addition to the separately demonstrated asymmetric
cross-UID delivery failure. Native cleanup scans the disposable namespace rather
than application-owned objects and must not be adopted as a production actuator
control operation. No vendor fix or production adapter was introduced.

Real camera/perception integration, World-bound execution and complete sensor,
model and action Episode reconstruction remain unfinished. The full product
vision remains active; these qualification cases are not percentage coverage.
