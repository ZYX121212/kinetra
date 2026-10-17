# 0.6 retained XL330 transport / continuous transaction audit

`Xl330WriteIo::begin_next_with_exchange` lets the trusted native owner begin a
fresh unique transaction after a successful register ACK while retaining sole
custody of the same native resource. No transport handle is exposed, returned,
cloned, reopened or shared with control/Agent/Model code. This fills the previous
single-transaction resource limitation; it is not yet the complete serial worker
scheduler or physical startup/commissioning implementation.

## Transition and native quiet boundary

The previous transaction must have completed without a native first fault.
An unfinished transaction returns Busy without replacing its current progress;
a faulted executor stays permanently closed. The next transaction must be
pristine, use a different action ID, retain the same qualified owner session
incarnation, and preserve device/bus mapping, the full
reviewed physical profile and ACK timeout. It must bind exact active exchange
custody. The fixed mailbox cannot take a new active request until the prior
completion settles, so transition cannot bypass completion responsibility.
Only the current and incoming fixed transaction storage are involved.

The transition performs at most one native read and two actual clock/gate
operations. Its guard drops before native I/O. WouldBlock is the only accepted
instantaneous quiet result. Any residual byte count is retained as typed
UnexpectedInput and closes without assigning it to the new action. EOF, other
native errors, failed authority/clock, or exclusive cutoff expiry also close.
There is no flush, drain, resynchronization, retry, reconnect or implicit Stop.
The quiet check consumes no dispatch authorization and emits no completion/ACK.
The next ordinary poll still checks the exact request, cached feedback, session
and live finite windows before its first physical byte offer. Its ACK deadline
starts at that new offer, with the same reviewed duration, not at preparation.

The native executor retains a clock anchor across transaction replacement; a
failed pre-transition sample cannot regress it to the new permit-use time.
An orphan response failure keeps the last qualified pre-read time anchor;
it does not invent a reception/failure timestamp. Unexpected bytes are bounded by
the existing 128-byte receive buffer. Subsequent calls cannot restart the resource
or overwrite the immutable first fault. Previous delivered ACK evidence remains
historical; it never becomes a physical stopping or arrival receipt.

This software quiet check cannot prove that another stale/duplicated frame will
not arrive later. Protocol status lacks sequence/address echo. Native response
freshness, line ownership, commissioning and watchdog containment must be
independently qualified before live execution. A generic Read/Write resource is
not proof of nonblocking behavior, hard-real-time timing or actuator readiness.

## Behavioral validation

Nine added tests cover two causal ACKs/completions on the same transport, no
quiet-check dispatch/ACK, bounded rejection of full old status or one residual
byte, EOF/native-error isolation, wrong active evidence, changed bus/profile/ACK
bound, retained cutoff equality and post-read clock failure, unfinished-request
Busy without resending, reused action or previously offered token rejection,
authority loss before a new ordinary transaction, wrong owner incarnation and
pre-transition clock failure retaining the original native anchor, and a real nonblocking kernel
stream retained across two transactions then closed on executor drop.

No new dependency, crate, wire schema, unsafe code or physical device operation
was introduced. Implementation/tests remain in the approved vendor owner module.
Remaining work includes the complete owner scheduler with bounded completion
publication and failure settlement, feedback acquisition, serial startup,
commissioning/readiness, watchdog containment and real-drive acceptance.

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,252 passed across 30 groups, zero failures/ignored/native skips; hardware
library 107, read-only Unix probe 7, supervised process integration 39 (9.58 s).
Full output: `/tmp/kinetra-xl330-continuous-transactions-qualified.log`.
The native executor remains one progression responsibility (503 lines including
public documentation/error declarations); transition tests have their own
adjacent module rather than enlarging the existing native I/O test module.
