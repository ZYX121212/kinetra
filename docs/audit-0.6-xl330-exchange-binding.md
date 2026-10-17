# 0.6 XL330 native executor / exchange binding audit

`Xl330WriteIo::poll_with_exchange` now binds native transaction progression to
`JointIoExchange`. The owner gate compares the complete retained command evidence
and actual session liveness before and after each native operation. Each clock
query executes inside one short try-lock operation; the guard drops before the
executor calls native Read/Write. No native handle or mailbox guard escapes.

## Bounded execution and authority

One poll still performs at most one native operation and two actual local clock
queries/gates. There is no response wait, flush, drain, resend, reconnect or
internal retry. Contention/poison/request mismatch are typed authority errors,
not clock errors. Clock query/coherence errors retain their original source and
close the shared session at its last verified anchor. Denial permanently closes
this executor and preserves reported positive write progress. Later calls touch
neither exchange, clock nor transport. This binding does not publish a synthetic
completion; accepted outcomes remain the trusted owner's reporting responsibility.

The executor derives handoff state from its own unique dispatch transaction.
Queued Stop denies the first ordinary byte offer. After that offer has started,
a newly queued Stop cannot undo the frame, and the post-operation gate checks it
as Started. The original finite dispatch/ACK deadlines still apply. Authority
loss after receiving status cannot publish an ACK. A separately permitted live
reserved Stop remains eligible after control loss; its ACK establishes register
acceptance, never verified physical stopping.

The lock never covers native I/O. Standard try-lock semantics, callback bounds,
qualified nonblocking sole native custody and independent feedback safety remain
explicit requirements; this does not establish hard-real-time timing or remove
the small asynchronous authority-change interval after any gate returns. Physical
watchdog containment and hardware safety must independently cover peer loss.

## Behavioral verification

Eight added tests cover successful exact ACK/completion, control heartbeats from
inside native Write and Read (would fail on a held shared guard), Stop admission
during an ordinary write with continuation of the started frame, control loss
inside write with retained five-byte prefix, control loss inside read with no
ACK publication, deterministic OS-thread custody contention with no clock/native
call, injected poison without recovery, actual query and regressed-clock faults
with the original shared anchor, wrong complete evidence, queued Stop denying
unstarted motion, and reserved Stop continuation after control loss. Expected
panic injection is caught solely to inspect the resulting permanent poison.

These are software fixtures; existing native stream and thread tests remain in
the suite. No physical serial device was opened or commanded. Cached joint
observation/health endpoint assembly, serial worker lifecycle, current physical
commissioning, watchdog containment and real-drive acceptance remain open.

No new crate, dependency, transport, wire format or unsafe code was introduced.
Production changes remain in the approved native owner module; tests remain
adjacent to that progression boundary (one test responsibility, below 1,000 lines).

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,235 passed across 30 groups, zero failures/ignored/native skips; hardware
library 90, read-only Unix probe 7, supervised process integration 39 (8.44 s).
Full output: `/tmp/kinetra-xl330-exchange-binding-final.log`.

The first full-suite hardware-test launch was delayed before test output.
A live one-second sample of that same process observed all 791 main-thread
samples at `_dyld_start`, with no Rust test stack. Evidence:
`/tmp/kinetra-xl330-exchange-binding-startup.sample`. The same cargo process was
allowed to finish and exited successfully; no failed test was restarted or
deadline relaxed. This diagnoses that sampled startup delay only, not a general
physical/control timing guarantee.
