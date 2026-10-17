# Atomic world perception-frame recording — 2026-10-02

## Delivered behavior

The approved local World state scope already supported atomic fixed-size
perception-frame updates, but recorded publication accepted only one entity.
Calling that interface repeatedly advanced the scene revision repeatedly and
could not commit all frame provenance together without overwriting history.

`WorldEntityCatalog::publish_frame_with_recording` now accepts fixed-size arrays
of records and event identifiers. It validates the entire frame against retained
ownership, versions, observation clocks, uniqueness, capacity and scene revision,
then constructs compact typed provenance events. The existing recorder batch
contract rejects existing loss, insufficient free capacity and exhausted event
sequences. Recording time validation also completes before any mutation.

After a successful batch append, an infallible local commit replaces/inserts the
already validated records and advances the scene revision exactly once. There
is no device access, async wait, transport call, new dependency, module or crate.
Temporary event storage is fixed by the caller's compile-time frame size;
validation work is bounded by that size and catalog capacity. Geometry and bulk
sensor data are not copied into Episode events. Ordinary unrecorded frame
publication reuses the same validation and commit routines.

## Behavioral evidence

Three new tests cover two successive recorded frames and contiguous, correctly
identified provenance; failure with insufficient recording capacity or already
lossy history; and rejection of a foreign entity owner or backdated recording.
Failure assertions compare retained entities, scene revision, all prior events,
next sequence and loss counters. Existing empty/duplicate/time/capacity frame
tests continue to exercise the shared validation path.

An initial full test run exposed a changed error priority caused by an added
capacity shortcut: an oversized mixed-time frame returned capacity exhaustion
before its established time-mismatch error. The shortcut was removed rather
than changing the existing expectation. The failing run remains in
`/tmp/kinetra-world-frame-tests-validation-order.log`.

## Verification

All four required Rust gates passed on macOS with locked/offline dependencies:
format, workspace/all-targets check, Clippy with warnings denied, and the complete
workspace/all-targets test suite. The final suite passed **1,348 tests in 31
groups**, zero failed or ignored, with the qualified native ONNX library enabled
and no native skip diagnostics. The 12-crate architecture metadata check passed.
Logs are `/tmp/kinetra-world-frame-{fmt,check,clippy,tests,architecture}-final.log`.

Linux arm64 ran the affected runtime package's complete all-targets tests:
**456 tests in two groups**, zero failed or ignored. This is a package test run,
not a new full Linux workspace qualification. The previous full Linux workspace
run covered 1,345 tests before this change. The cached Linux image does not
include rustfmt or Clippy; those gates ran on macOS.

Linux used pinned Rust image
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`,
network disabled, private IPC, no privilege or devices, and only read-only bind
mounts. Test log: `/tmp/kinetra-world-frame-linux-runtime-tests.log`.
Container `e4d504a3f33408921c7eac668d58b8b74339ad17b139e0167311c019763c1396`
was stopped after tests finished and removed. Independent inspection confirmed
absence. The first cleanup assertion failed only because it matched a
capitalized diagnostic while Docker emitted lowercase `no such object`;
test execution had already succeeded and removal had already completed.
Before/after inspection snapshots are in
`/tmp/kinetra-world-frame-linux-container{,-stopped}.json`.

Both root and Zenoh lockfile hashes remain unchanged. Runtime source hash:
`7c0457328c342de606e13eb70cbd0e4dba003d43910a97a0513166c5ea695b0d`.
The cached Zenoh candidate's manifest includes runtime files, so it is invalid
for this source tree and must be rebuilt before any further candidate reuse.

## Limits and remaining delivery

Atomicity here is in-process publication/recording atomicity, not crash-safe
persistent storage. Compact `WorldEntityPublished` events do not encode explicit
frame boundaries, geometry or scene revision; this does not establish complete
World scene reconstruction or a recorded camera-to-Agent-to-device demonstration.
Those remain delivery requirements. No physical actuator was opened or commanded.
The pending host-replay architecture proposal and real-device bench inputs
remain pending. The full product goal remains active.
