# 0.6 bounded XL330 native feedback read audit

`Xl330ReadIo` now performs one fixed 126/10 read transaction on an owned qualified
nonblocking resource. It emits raw vendor feedback and explicit local reception
`Xl330ReadEvidence`, retaining independently assigned causal EventId, device,
control/owner session, first native offer sample and complete-status reception
sample. No transport handle is exposed. It does not publish State or Healthy
readiness, infer sensor acquisition time, or produce an actuator/Stop ACK.

## Bounded native progression

One poll performs at most one native read/write, two actual clock/gate queries
and existing bounded protocol validation. Each query occurs inside short owner
custody; the guard drops before native I/O. The request is fixed 14-byte READ,
with no actuator goal/torque instruction. Native positive counts are retained
before post-return sampling. Write errors including WouldBlock/Interrupted,
zero/oversize counts, EOF, other read errors and framing/status/CRC rejection
permanently close without retry. Read WouldBlock remains pending only within the
original response window anchored to the first byte offer. Timeout equality is
exclusive. No incomplete poll renews that deadline.

Storage is fixed request/response buffers and one decoder. No queue growth,
flush, drain, resynchronization, reconnect, implicit Stop or background thread is
added. Completed/faulted calls cannot touch clock, gate or transport again.
First fault, reported prefix, causal identity and last verified anchor remain
inspectable. Failure closes new admission; callers still must settle accepted
command custody and retire the owner as appropriate. No failure timestamp or
fresh state is invented when actual sampling fails.

## Read authority and evidence boundary

Reads feed the device watchdog and must be gated before and after native activity.
Wrong domain device or changed owner incarnation rejects before I/O. Loss of
control after receiving a complete status cannot publish feedback. In addition to
existing control/session/cache gates, native admission closure now denies both
background reads and previously taken Stop writes. Reserved Stop eligibility after
control-session/feedback inhibition remains distinct from permanent native bus
isolation. Failure settlement can still obtain a Denied decision's actual local
sample without performing native I/O.

The returned first-offer/reception interval is not a qualified acquisition interval.
Protocol status lacks sequence/address echo and raw registers carry no proven
sensor acquisition mapping here. Matching ID/length/CRC cannot establish freshness
against an earlier same-size response. Publishing a source/version/validity state
still requires independently qualified acquisition timing, native response
causality, commissioned encoder frame and physical limits. This primitive must
not relabel local reception as acquisition. It remains separate from integrated
command/feedback arbitration on the same persistent native owner.

## Behavioral validation and remaining work

Eight read tests verify partial request writes, fragmented valid response, exact
causal/device/session/local times, raw signed-unit fields, absence of automatic
state publication, finite timeout through pending WouldBlock reads, admission
closure, retained prefix after post-write clock failure, permanent native/count
failures without resend, malformed CRC/EOF/reset, post-read authority loss,
wrong device/session, invalid initialization/timeout/overflow, and a real
nonblocking Unix kernel stream/resource close. An additional exchange test proves
permanent native closure denies both watchdog-feeding reads and a previously
taken reserved Stop while retaining completion custody.

No new crate, dependency, wire schema, unsafe code or physical device operation
was added. Ordinary implementation/tests stay in the approved vendor owner module.
Generic Read/Write and kernel fixtures do not establish hard-real-time timing or
hardware readiness. Integrating command/feedback bus arbitration, qualifying
acquisition time/response causality, physical startup/commissioning, watchdog
containment and real-drive acceptance remain required.

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,271 passed across 30 groups, zero failures/ignored/native skips; hardware
library 126, read-only Unix probe 7, supervised process integration 39 (8.99 s).
Full output: `/tmp/kinetra-xl330-native-read-final.log`. No physical actuator
was opened or commanded; the kernel stream evidence is software qualification.
