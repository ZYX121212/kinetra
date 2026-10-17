# 0.6 joint owner control-session liveness audit

The owner mailbox now supports an exact `SessionId` incarnation and positive
finite control-silence limit. `with_session` establishes the initial deadline
from an actual local startup sample. Plain `new` remains unsupervised storage;
its `io_allowed` rejects missing supervision and cannot grant bus liveness.
This extends the approved joint owner boundary without dependencies or unsafe code.

## Authority loss and bounded bus activity

Every admission, owner transfer, completion, heartbeat and explicit bus gate
checks a coherent local sample. Session validity is half-open. Reaching the old
deadline closes the session before considering renewal. Only the exact live
session can heartbeat at a strictly newer local sample; the caller cannot choose
a future deadline. The new deadline is that sample plus the commissioned silence
limit. Renewal never modifies accepted command cutoffs. Wrong incarnation and
duplicate heartbeat cannot extend liveness.

Expiry, explicit revocation and clock incoherence latch the immutable first
session fault. Expiry records the retained deadline and actual detection sample;
revocation records its actual local sample. Clock faults retain the original typed
error and last verified anchor, never an invented detection timestamp. Later
healthy time, read traffic or heartbeats cannot revive the session. Recommissioning
requires a new explicitly constructed owner/session incarnation.

Queued ordinary work is rejected once a trustworthy detection sample exists,
with its exact action identity and actual rejection time. Already taken work
retains custody and its completion responsibility. No fabricated supersession or
host-issued Stop receipt erases physical uncertainty. New ordinary submissions
are inhibited after session closure. Separately permitted, live reserved Stop
requests remain eligible; their original command/permit limits still apply.

`io_allowed` distinguishes active ordinary write/ACK progress, background reads
and an active reserved Stop. After control-authority loss, motion and background
reads are denied. Background traffic cannot renew the control session. Reserved
Stop eligibility does not create actuator authority: it still requires an active
unique Stop token and final native cutoff checks.

The native transaction executor now exposes `abort_for_authority_loss`, which
closes an unfinished transaction without bus I/O, timestamp creation or implicit
Stop. It retains known transferred bytes and the last qualified anchor. Existing
first faults and completed ACK evidence remain unchanged. Polling a closed
executor cannot read, write, sample time or reconnect.

## Integration limits

Native assembly must query this gate immediately before each bus operation and
abort denied unfinished ordinary transactions. This library slice does not
automatically gate arbitrary external ports or certify syscall timing. Owner
feedback guards, sole bus custody, response-causality isolation, explicit
completion reporting and reserved Stop execution must be assembled together.
Loss of a control process, owner process, cable or scheduling opportunity still
requires independently commissioned device/hardware watchdog containment.
Background reads must cease on authority loss; a register ACK is never proof of
measured stopping. Cross-thread endpoint/channel integration, serial startup
transitions and physical acceptance remain open.

The mailbox file remains a single owner-storage responsibility (admission,
selection, completion and their liveness binding), approximately 510 lines;
this review does not introduce or move an architectural boundary solely to
reduce line count.

## Behavioral qualification

Seven new tests cover deadline equality, queued rejection, denial of background
watchdog-feeding traffic, exact and late/duplicate renewal, immutable first fault,
retained command cutoff, separately authorized reserved Stop, explicit revocation,
active-request custody, foreign clocks with original anchors, missing supervision,
zero silence interval and deadline overflow. Executor tests cover authority-loss
abort preserving a partial prefix and prior native faults. A combined mailbox/
executor test starts a partial ordinary write, detects actual session expiry,
closes further I/O, reports the exact accepted action failure, and keeps background
traffic inhibited. Deterministic test clocks do not qualify hardware latency.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,210 passed across
  30 groups, zero failures or ignored tests. Hardware library: 65 passed;
  Unix read-only probe: 7 passed; supervised process integration: 39 passed.
- Architecture metadata: 12 crates passed, no dependency changes.

Both native ONNX runtime environment variables selected the qualified 1.23.2
library. No native tests were skipped. Full output is retained at
`/tmp/kinetra-joint-session-final.log`. No physical device was opened or commanded;
this qualification does not prove hardware stopping or hard real-time timing.
