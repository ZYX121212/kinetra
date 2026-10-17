# Isolated Linux cross-UID access and cleanup observation

Date: 2026-10-02. Production selection remains **HOLD**.

## Actual finding

A normal root-UID candidate pair left three root-owned, mode 0600 SHM objects.
An independently owned permission probe ran as real/effective UID and GID 65534,
with no supplementary groups and zero effective capabilities. Each object's
read-only and read/write open attempts returned Linux `EACCES` (errno 13): six
denials in total. The probe did not read or modify payload bytes.

The native candidate cleanup process then ran with those same unprivileged
credentials. It exited zero and printed `cleanup scan_returned=true`, but all
three exact name/device/inode identities remained. Finally the same scan under
root credentials removed them; the namespace was empty before container cleanup.
This confirms the vendor scan return/exit status cannot prove reclamation when
permissions prevent access. A production adapter must observe cleanup results
and record failure/unavailability rather than fabricate success.

| Stage | Objects | Result |
|---|---:|---|
| Fresh private SHM namespace | 0 | baseline proved |
| Normal root pair reaped | 3 | SHM Borrowed receipt, statuses 0/0 |
| UID 65534 direct opens | same 3 | all six attempts EACCES |
| UID 65534 native cleanup | same 3 identities | process status 0; no reclamation |
| Root native cleanup | 0 | observed empty namespace |

Sizes were 12288, 1310720 and 16777216 bytes. No permission was loosened and
no manual unlink was performed by the observer. All native scans were in this
qualification's private disposable namespace, with no other service present.

## Implemented observer and verification

`observe_permissions.py` requires an explicitly confirmed isolated root Linux
container. Its unprivileged child uses Python's native Popen user/group settings,
clears supplementary groups, and reports credentials/capabilities alongside
each attempted mode and object name. Evidence validation rejects wrong
credentials, retained groups/capabilities, missing or duplicate mode coverage,
successful opens and errors such as ENOENT that cannot prove permission denial.
The probe admits at most 16 objects; logs and directory observation are bounded.

The existing single-child scan runner now shares its finite observation and
termination/reaping mechanism with this probe and accepts explicit user/group
settings. Its success only means the child returned normally; callers still
validate their own evidence and actual namespace changes. No Rust source,
dependency, lockfile, production adapter or interface changed in this slice.

Twenty-one Python behavioral regressions passed on macOS and Linux. The actual
Linux observation completed with exit code zero and result
`cross_uid_denial_and_cleanup_limitation_observed`. This is a completed
qualification observation, not a claim that unprivileged cleanup succeeded.

Command in the runtime container:

```text
python3 observe_permissions.py /workspace/tools/qualification/zenoh/target/debug/kinetra-zenoh-qualification --isolated-shm
```

## Environment and retained evidence

Same Linux 6.12.76-linuxkit arm64 configuration and cached Rust 1.96.0/Python
3.10.20 images as previous qualification. Read-only repository/registry mounts,
read-only runtime artifact, disabled network, no physical device, privileged
mode or host ports. The candidate was built offline; its SHA-256 remains:
`ec5e601e2c3512a4bf5e0ba13c5a26a41f2a8145e485327ff934d5df7f11d9a8`.

Build container:
`d326b61c08c82f644390630d8cd44efa97b7dd503862163d1c31d51b78b644eb`.
Runtime container:
`9128a34181fa6f1471c6cd5029db32d1442d4dfd1ab6a3baf73bf996209f218e`.
After all observation/test commands completed, both owned containers and their
anonymous build volume were removed. Final inspection confirmed those exact
IDs absent. Stopped-state evidence:
`/tmp/kinetra-zenoh-permissions-linux-containers-stopped.json`. Unrelated
services were untouched; the successful root scan's empty snapshot preceded
container destruction.

Retained evidence:

```text
/tmp/kinetra-zenoh-permissions-linux-build.log
/tmp/kinetra-zenoh-permissions-linux-artifact.log
/tmp/kinetra-zenoh-permissions-linux-observation.log
/tmp/kinetra-zenoh-permissions-linux-xlhrsoyg/observations.json
/tmp/kinetra-zenoh-permissions-linux-xlhrsoyg/access-probe.log
/tmp/kinetra-zenoh-permissions-linux-xlhrsoyg/unprivileged.cleanup.log
/tmp/kinetra-zenoh-permissions-linux-xlhrsoyg/root.cleanup.log
/tmp/kinetra-zenoh-permissions-python-tests.log
/tmp/kinetra-zenoh-permissions-linux-python-tests.log
/tmp/kinetra-zenoh-permissions-linux-containers.json
```

The Linux candidate binary was also retained at
`/tmp/kinetra-zenoh-linux-artifact.sbWtVB/kinetra-zenoh-qualification`, with a
`manifest.json` containing its SHA-256, build image, platform and fingerprints
of 129 fixture/core/runtime source inputs. Future qualification may reuse this
artifact only after verifying its binary hash and the complete current source
input set/hashes, including added or removed files. This is a test artifact
cache, not a production signing or authentication mechanism.

## Limits and next gate

Direct POSIX opens and the native scan were exercised on residual segments after
both data processes exited. This does not prove an end-to-end cross-UID Zenoh
subscriber's mapping/copy behavior, authenticated transport admission, permission
handling for a live publisher, other users/groups, namespaces or platforms.
Same-UID live-view behavior remains separate evidence from the previous audit.
Production permission and cleanup contracts remain unqualified and HOLD; the
global scan must stay outside the actuator path.
