# Guard joint primary admission with the live session and safety horizon

Date: 2026-09-11.

`JointExecutionWatchdog::submit_primary` now binds queue admission to the exact
primary evidence reserved at watchdog construction. It validates device and
action identity, rejects settled/latched or repeated admission, and uses the
same actual owner-clock sample as `JointCommandFlight` submission checks. The
sample must be nonregressing and strictly before both session and holding expiry.
Already expired work therefore never reaches the device queue through this API.

The internal flight submission helper accepts a private admission check; public
low-level flight semantics remain unchanged for independent Stop and existing
callers. A watchdog that supervises an already submitted low-level primary also
records that admission has occurred, preventing later duplicate submission through
the guarded method. This is local ownership discipline, not a global action-ID
registry or authentication implementation.

Admission attempts consume the primary token, including clock or queue errors.
No primary token is reconstructed or automatically retried. The reserved Stop
token is not submitted or consumed by admission. A caller handling an admission
error must retain its failure; absence of an admitted flight is not evidence of
physical stopping. Recovery and the combined execution owner remain open.

Behavioral evidence includes both exclusive expiry boundaries, wrong identity,
last-live-millisecond admission, repeated submission, observation of an existing
flight, and an instrumented device proving one clock sample and no retry after
clock failure. Existing watchdog fixtures now use guarded primary submission.

This closes runtime queue admission only. In particular, a command accepted while
live can still wait across session expiry before physical dispatch. The physical
owner must carry and recheck that deadline at actual handoff; the current permitted
token carries permit expiry, not this session/holding admission window. Normal
arrival orchestration, bounded stop latency, typed joint replay and hardware
qualification are still incomplete.

Final qualification: formatting, workspace all-target check, Clippy with warnings
denied, architecture metadata for 12 crates and 993 tests in 28 groups passed.
Both native-library variables explicitly selected the qualified ONNX Runtime
1.23.2 dylib; no `skipped:` diagnostics appear in the uncaptured final log.
All 39 supervised-process cases passed. Log:
`/tmp/kinetra-joint-admission-final-tests.log`. Excluded native workspaces and
physical hardware were not qualified.

Follow-up: [queued dispatch-window enforcement](audit-0.6-joint-handoff.md) now
closes the runtime-to-simulated-owner deadline gap described above. Physical
hardware implementation and stopping-time qualification remain open.
