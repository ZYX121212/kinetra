# 0.6 joint control/I/O-owner exchange audit

`joint_owner_exchange` now creates separate non-cloneable control and I/O-owner
roles around the approved fixed mailbox. The control role can transfer unique
permitted requests, renew its exact session, poll completions and read the first
session fault. It has no native transport, actuator or owner handle. The owner
role can take requests, report exact completions and check native/background
eligibility. This is a local exchange component, not yet a complete `JointDevice`
or a serial worker process.

## Bounded exchange

Shared storage is allocated once at startup. Requests/completions retain the
existing one ordinary lane and independent reserved Stop lane. No method grows
queues, spins, retries, waits on a condition variable or calls a native device.
Every method attempts `Mutex::try_lock` once and returns typed Contended on
competition. No guard escapes. Native I/O must occur after the method returns;
the API supplies no native transport to callbacks. Clock callbacks must never
perform I/O while custody is held.

Clock callbacks execute only after obtaining access. With independently sampled
clocks before a cross-thread lock, otherwise valid local samples could be applied
in reverse order and incorrectly look regressed. Sampling inside the short
serialized operation avoids that ordering error. Callbacks must be actual bounded
local clock queries without waits, device I/O or panics. The implementation cannot
make an arbitrary blocking callback safe. This uses standard try-lock semantics;
it is not lock-free or a hard-real-time timing guarantee. Contention can reject a
Stop submission despite reserved storage capacity; the caller must treat that
rejection as failure without assuming Stop execution or silently retrying.

`check_io` binds complete active command evidence, session liveness and supplied
actual native handoff state. A queued Stop denies unstarted ordinary motion,
while a started transaction retains its framing/completion responsibility.
`check_background` separately inhibits watchdog-feeding reads after authority loss.
Each decision retains its actual sampled time and cannot authorize a physical
write without the unique token and final native checks.

## Peer loss and failures

Each role publishes its lifetime through an atomic flag without acquiring the
mutex in Drop. Control-role loss is observed by the owner at its next actual
sample, revoking the session and rejecting queued motion at that detection time.
Separately permitted live Stop work remains eligible. No process-loss timestamp
or host-issued stopping receipt is inferred from the atomic flag.

Owner-role loss makes later control submission/heartbeat reject without sampling.
Retained completions can still be drained exactly once. After those are drained,
Closed explicitly identifies the missing owner; a taken action without completion
remains physically uncertain. Owner drop does not fabricate a timed failure or
session-fault record. Clock query failure latches the existing session's original
clock error at the last verified anchor. Mutex poison is a permanent explicit
error; no guard recovery, reconnection or resubmission path exists.

## Behavioral verification

Seven tests verify real OS-thread transfer of a unique reserved Stop and its exact
ACK, ordinary saturation with independent Stop acceptance, Superseded ordering,
completion draining after owner loss, contention without clock queries or token
acceptance, control loss with actual-sample queued rejection/background denial,
reserved Stop eligibility after control loss, injected custody panic/poison,
clock-failure inhibition, and disappearance after active custody without a
synthetic result. The injected panic is expected and joined as test evidence;
no test failure is suppressed.

Thread/clock/device status here are deterministic software fixtures. The exchange
does not spawn a production thread, open serial hardware, perform physical
commissioning or prove stop latency. Native executor/exchange integration must
preserve these short critical sections and gate every bus operation without
holding shared custody through I/O. Cached observation/health endpoint assembly,
serial startup, watchdog containment and real-drive acceptance remain open.

No new dependency, crate, wire format, unsafe code or Agent/Model device handle
was introduced. Ordinary implementation/tests remain inside the already approved
hardware joint-owner boundary.

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,227 passed across 30 groups, zero failures/ignored/native skips; hardware
library 82, read-only Unix probe 7, supervised process integration 39.
Full output: `/tmp/kinetra-joint-exchange-final.log`. No physical drive was opened
or commanded; this is software/thread qualification.
