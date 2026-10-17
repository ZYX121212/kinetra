# Isolated Linux explicit cleanup qualification

Date: 2026-10-02. Production selection remains **HOLD**.

## Implemented candidate behavior

The private candidate fixture accepts `cleanup --isolated-shm` on Linux. This
exact argument form is required; missing confirmation or extra options fail.
Non-Linux execution fails explicitly rather than reporting success from the
vendor's no-op implementation. The scan executes synchronously before creating
any Tokio runtime or Zenoh session, in a separate qualification-owned process.
It emits only `cleanup scan_returned=true`, because the vendor's void return
does not prove any object was removed.

The observer's optional `--explicit-cleanup` mode runs that process after the
publisher and subscriber have been reaped. A 35-second child observation limit
and finite one-second TERM/KILL reaping waits prevent an ordinary hung scan from
stalling the qualification indefinitely. Timeout, nonzero exit, missing marker
or remaining SHM objects fail the observation. Only directly owned child handles
are signaled. Uninterruptible kernel tasks and filesystem calls still cannot
be given a hard real-time bound.

The isolation flag is an operator assertion for this private test, not an OS
namespace attestation or a permission capability. All actual scans below used
fresh Docker-private SHM namespaces with no other service or device present.

## Actual Linux evidence

One independent root-UID Linux arm64 run completed all five pair scenarios:
clean, publisher abort, publisher restart, reader abort and reader restart.
Each pair checked exact statuses and a borrowed SHM receipt. The observer then
verified the directory after each of three separately owned cleanup processes.

| Cleanup point | Before scan | After scan |
|---|---:|---:|
| Normal pair shutdown | 3 objects | 0 |
| Publisher abort followed by normal restart/shutdown | 3 objects | 0 |
| Reader abort followed by normal restart/shutdown | 3 objects | 0 |

The prior unassisted behavior remains observable: two quiet seconds do not
remove crash residuals, and ordinary restart/shutdown leaves fresh objects.
The successful result depends on the explicit post-reap scan; it is not a fix
to default vendor shutdown behavior. All before/after identities, byte lengths,
permissions and monotonic observation times are retained in JSON. Completed
observation returned exit code zero with an empty final namespace.

Command in the runtime container:

```text
python3 observe_orphans.py /workspace/tools/qualification/zenoh/target/debug/kinetra-zenoh-qualification --isolated-shm --explicit-cleanup
```

Environment is Linux 6.12.76-linuxkit arm64 with the previously reviewed cached
Rust 1.96.0 and Python 3.10.20 images. The repository and registry were read-only;
runtime access to the target artifact was read-only, network disabled, no host
ports, privileged mode or hardware mounted. Current Linux artifact SHA-256:
`fa42a497a0435edad6611551db7243c71e3a88f54263c15fa89203f99250083e`.

Build container:
`89da729d2b262c56ba71ef8cd35ed19273c8a43ea79b43fc2f9f1378d2aee6ec`.
Runtime container:
`cab1e0caffb7507a0a202118d6b91994ef608e7976b1dc9b299d2f7cedd9418a`.
Test logs and JSON were copied before stopping/removing those owned containers
and their anonymous target volume. Container destruction is independent of the
already observed empty namespace after native cleanup.
Final Docker inspection confirmed both exact container IDs and the anonymous
target volume absent; unrelated services were untouched.

## Verification

- Root required format/check/Clippy `-D warnings`/all-target tests passed:
  1343 tests across 31 groups, no ignored tests, qualified native ONNX environment.
- Candidate formatting/check/Clippy/tests passed on macOS, with seven tests;
  Linux offline build and all seven tests passed.
- Sixteen Python behavioral regressions passed on macOS and Linux, including
  a scan that prints completion then fails, a missing marker, and a TERM-resistant
  hung scan which is killed, reaped and rejected.
- Actual macOS data matrix passed all 22 cases with terminal command status zero.
  `cleanup --isolated-shm` on macOS returned status 1 with the unsupported-platform
  error, without reporting scan completion.
- Architecture metadata check for 12 crates passed; dependencies/locks unchanged.

Retained evidence:

```text
/tmp/kinetra-zenoh-cleanup-fixture-check.log
/tmp/kinetra-zenoh-cleanup-fixture-clippy.log
/tmp/kinetra-zenoh-cleanup-fixture-tests.log
/tmp/kinetra-zenoh-cleanup-workspace-check.log
/tmp/kinetra-zenoh-cleanup-workspace-clippy.log
/tmp/kinetra-zenoh-cleanup-workspace-tests.log
/tmp/kinetra-zenoh-cleanup-linux-build-tests.log
/tmp/kinetra-zenoh-cleanup-linux-artifact.log
/tmp/kinetra-zenoh-cleanup-linux-observations.log
/tmp/kinetra-zenoh-cleanup-linux-13sol77n/observations.json
/tmp/kinetra-zenoh-cleanup-harness-tests.log
/tmp/kinetra-zenoh-cleanup-linux-python-tests.log
/tmp/kinetra-zenoh-cleanup-macos-matrix.log
/tmp/kinetra-zenoh-qualification.qacyiM/
/tmp/kinetra-zenoh-cleanup-macos-rejection.log
/tmp/kinetra-zenoh-cleanup-linux-containers.json
/tmp/kinetra-zenoh-cleanup-linux-containers-stopped.json
```

The 1032-line Rust file was reviewed against the Rust skill's size signal. It
remains a private, single-candidate qualification fixture with codec and fault
tests, an allowed fixture exception; no structural split or new public boundary
was introduced. The scope creates no production runtime dependency or API.

## Remaining gate

This proves post-reap cleanup in one isolated, same-UID Linux configuration.
It does not prove live-reader protection, cross-UID permissions, scan work bounds
across a shared namespace, stale-segment authority, failure replay or an automatic
production lifecycle policy. The vendor scan must never enter the actuator path.
macOS reclamation remains unsupported by that vendor routine. A production
adapter still needs separately reviewed ownership and cleanup contracts.
