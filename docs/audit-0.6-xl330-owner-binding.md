# 0.6 XL330 exact owner-request binding audit

`Xl330WriteIo::poll_with_owner` binds native progression directly to a supervised
`JointOwnerMailbox` and its exact taken request. This completes the local
connection between owner custody evidence and the existing before/after I/O
session gate. It does not assemble the cross-thread endpoint or serial process.

## Exact binding

Both the native transaction and owner active record retain the original validated
`JointCommandEvidence`. The mailbox compares complete typed action, permit
identity/scope/safety/time evidence and the effective retained dispatch cutoff.
Matching only action ID or a lane is insufficient. Even a same-ID command with a
different velocity, zero Velocity versus explicit Stop, authorization-use sample,
or cutoff is rejected before bus I/O. This evidence remains copyable diagnostics;
physical dispatch still consumes the original unique permit token.

The direct executor method derives ordinary versus reserved Stop from the stored
command rather than accepting a caller-selected operation class. Before and after
each native operation it invokes `io_allowed_for` with that exact evidence and the
actual sampled time. Absent active custody, wrong command, missing supervision,
clock failure or session expiry closes native progression through the existing
immutable authority-fault path. A rejected command cannot steal the active
request, overwrite its completion or dispatch bytes for it.

If a reserved Stop arrives after ordinary custody transfer but before the first
byte offer, the direct binding denies starting that old motion. The active record
still requires its exact failure completion; it is not silently erased. Once
physical handoff has started, a queued Stop does not retroactively supersede that
transaction: bounded framing/deadlines and independent session-fault checks still
apply. A new behavioral case verifies zero writes for the unstarted case and
preserved five-byte progress for the already-started case.

An exact active Stop remains independently eligible after session loss, subject
to its original permit/cutoff and ACK window. Ordinary partial progress is retained
if authority expires after native return; no further I/O or manufactured ACK is
allowed. The caller must still report accepted-request failure with a real
qualified detection sample and preserve physical uncertainty. This method neither
creates a Stop token nor claims that the joint physically stopped.

Native clock query or coherence failure also latches the owner's session fault,
using its last verified time anchor and the original typed clock error. A failed
native clock check cannot leave another background-reader path feeding the
watchdog under an apparently live owner. This does not create a new failure time
or erase the active completion responsibility. A further test covers both
post-write clock-query failure and regressed sampling with retained five-byte
progress, followed by denial of other owner bus traffic.

## Verification

Five new tests cover action/zero-velocity/Stop mutations, changed retained cutoff,
changed action ID and changed authorization-use evidence; wrong native action or
extended cutoff with zero write/read calls; absent owner custody; and direct
session expiry after a known five-byte native prefix. Rejected binding leaves
active custody and completion storage intact. The existing nonblocking Unix
kernel-stream Stop test now uses the direct owner method for exact zero Goal
Velocity dispatch, device status and causal completion slots.

No dependencies, crate boundaries, wire formats or device handle exposure were
changed. The owner mailbox remains one fixed-storage admission/completion/liveness
responsibility (approximately 546 lines); native test fixtures remain adjacent
at approximately 634 lines. Their size was reviewed without a structural move.

The owner must still commission physical identity/limits, maintain independent
feedback safety, qualify nonblocking sole serial custody and status causality,
assemble bounded cross-thread control exchange, and validate device watchdog and
real-drive stop/fault behavior. Custom bounded feedback gates can use
`poll_guarded`; a permissive callback cannot prove those external requirements.
The direct method's clock callback returns the original typed `TimeError` and
must query the actual local clock. No software check certifies syscall timing.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,220 passed across
  30 groups, zero failures or ignored tests. Hardware library: 75 passed;
  Unix read-only probe: 7 passed; supervised process integration: 39 passed.
- Architecture metadata: all 12 crates passed, no dependency changes.

Both native ONNX runtime environment variables selected the qualified 1.23.2
library; no native tests were skipped. Full output is retained at
`/tmp/kinetra-xl330-owner-binding-final.log`. No physical serial device was
opened or commanded. Software/kernel-stream checks do not establish real-drive
readiness, measured stopping or hard real-time timing.
