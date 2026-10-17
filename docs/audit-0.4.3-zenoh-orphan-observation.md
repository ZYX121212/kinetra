# Linux orphan observation: restart reclaim and exit residuals

Date: 2026-10-02. Qualification status: **HOLD**.

## Finding

The isolated Linux candidate does not leave an empty SHM namespace after all
tested processes exit, including a normal non-aborting pair. Subsequent process
startup removes previously observed object identities, but that pair's exit
leaves three new objects. A completed data receipt or normal child exit does
not prove cleanup completion.

The initial observation expected an empty namespace after a clean pair. It
failed that assertion and retained its exact evidence. The completed observation
collects the remaining stages without relabeling cleanup as passed: it returns
exit status 1 when objects remain after the final restart/shutdown.

## Actual sequence

All pair children were directly owned and reaped by the bounded `run_pair`
helper before snapshots. Each subscriber emitted a borrowed SHM receipt with
matching bytes. Exact process statuses were independently checked.

| Stage | SHM objects | Pair statuses |
|---|---:|---|
| Fresh isolated namespace | 0 | — |
| Normal pair shutdown | 3 | 0 / 0 |
| Publisher abort, peer reaped | 5 | 0 / 134 |
| Two seconds without a new pair | same 5 identities | — |
| Normal restart/shutdown | 3 new identities; previous 5 absent | 0 / 0 |
| Reader abort, peer reaped | 3 | 134 / 0 |
| Two seconds without a new pair | same 3 identities | — |
| Normal restart/shutdown | 3 new identities; previous 3 absent | 0 / 0 |

The final three objects are 12288, 1310720 and 16777216 bytes, root-owned with
mode 0600. Observation records name, device, inode, byte size, UID, mode and
monotonic observation time. Identity comparison uses name/device/inode rather
than file count alone. This demonstrates disappearance of the previous names
and inodes after a new pair, not a bound on automatic cleanup or cross-UID safety.

## Reproducible observer and source review

`tools/qualification/zenoh/observe_orphans.py` requires Linux and explicit
`--isolated-shm`. It refuses a nonempty initial namespace or unrelated entries,
limits directory observation to 128 entries and never unlinks an object.
It observes the candidate's own normal startup/exit behavior. Logs and JSON are
retained on failure as well as completed observation. Run it only in a private
disposable IPC namespace: the vendor library's implicit cleanup scans the
whole namespace, not a Kinetra-specific ownership set.

```text
python3 observe_orphans.py /workspace/tools/qualification/zenoh/target/debug/kinetra-zenoh-qualification --isolated-shm
```

Reviewed exact installed sources:

```text
zenoh-shm-1.10.0/src/api/cleanup.rs
zenoh-shm-1.10.0/src/posix_shm/cleanup.rs
zenoh-shm-1.10.0/src/shm/unix.rs
```

They implement Linux scanning of numeric `.zenoh` names, with a nonblocking
exclusive advisory lock used to decide whether a segment is dangling. Default
triggers are first POSIX SHM creation and normal program exit; the exposed
cleanup call can be expensive and returns no per-object cleanup outcome. The
non-Linux scan is a no-op. Source review explains which recovery triggers to
exercise; it does not override the observed exit residuals or prove their cause.

## Environment and retained evidence

Same Linux 6.12.76-linuxkit arm64 configuration and cached Rust/Python images as
[the Linux candidate audit](audit-0.4.3-zenoh-linux-candidate.md). Repository and
registry mounts were read-only, network disabled, no physical device or host
port exposed. A newly built candidate had the same SHA-256 as the prior run:
`341300bb223d74b38564113ce337277958a389b98b597876cd68c66a3e19c0f4`.
No Rust source, dependency or lockfile was changed.

Retained evidence:

```text
/tmp/kinetra-zenoh-orphan-linux-build.log
/tmp/kinetra-zenoh-orphan-linux-environment.log
/tmp/kinetra-zenoh-orphan-linux-observations.log
/tmp/kinetra-zenoh-orphan-linux-observations-complete.log
/tmp/kinetra-zenoh-orphans-initial-0exywp7y/observations.json
/tmp/kinetra-zenoh-orphans-linux-nov915ll/observations.json
/tmp/kinetra-zenoh-orphan-harness-tests.log
/tmp/kinetra-zenoh-orphan-harness-tests-final.log
/tmp/kinetra-zenoh-orphan-linux-python-tests.log
/tmp/kinetra-zenoh-orphan-linux-containers.json
```

Fourteen Python regressions passed on both macOS and Linux, including bounded
snapshot capacity, rejection of unrelated entries, object identity preservation
and the existing owned-process fault tests. The complete actual observation
returned 1, correctly preserving HOLD despite successful payload receipts.

The build and two runtime containers belonged only to this qualification.
Their IDs are retained in the inspection JSON. Container destruction is cleanup
of this test environment and must not be reported as transport reclamation.
After terminal observation and test commands, all three owned containers were
stopped and removed; the build container's anonymous target volume was removed.
Final Docker inspection confirmed those exact IDs and volume absent. The stopped
inspection snapshot is `/tmp/kinetra-zenoh-orphan-linux-containers-stopped.json`.

## Remaining work

Production qualification needs an explicit, bounded and observable reclamation
policy, live-reader protection, namespace/permission guarantees, and reviewed
behavior when cleanup is unavailable or fails. Simply calling the vendor's
global scan in an actuator path would violate Kinetra's bounded-work and
nonblocking-control requirements. The candidate is not selected for production.
