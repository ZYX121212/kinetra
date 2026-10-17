# 0.6 XL330 native owner / completion settlement audit

`Xl330OwnerIo` owns the non-cloneable I/O exchange and the same sole native
resource across command transactions. It automatically takes one accepted request,
constructs its reviewed unique transaction, advances at most one native operation,
retains the exact ACK, and publishes it through the fixed completion lane before
beginning another transaction. Neither a native handle nor owner role escapes.
This implements command-owner progression, not feedback acquisition or a complete
commissioned physical worker service.

## Fixed progression and exact completion custody

The actor has one pending completion, one undated action/failure pair and one
immutable first-fault snapshot. All storage is fixed; no poll grows a queue or
allocates a box for progress. Progress carries an action ID, while the retained
fault preserves complete original command evidence, actual reported prefix and
last verified anchor. Preparation constructs one fixed native transaction.
Ordinary native polling uses at most two actual clock/gates; a next-transaction
poll may use one take-next sample plus two quiet-boundary samples. Each poll does
at most one native operation or one completion publication, never both. Native
I/O is outside all exchange guards. No response wait, flush, drain, retry loop,
reconnect, reset or implicit Stop is introduced.

A pending ACK cannot be replaced by another request or retimed on contention or
clock error. A later explicit poll can publish that same evidence; no native bytes
are repeated. This is result publication, not actuator retry. The current unique
request remains active until mailbox completion validation succeeds. The original
ACK still establishes register acceptance only. No queue-acceptance ACK or measured
arrival/stopping receipt is synthesized.

## Native isolation and undated physical uncertainty

Native/preparation failure closes new admission immediately without clock sampling.
Admission state is separate from owner lifetime/settlement. Submission/heartbeat
check it before and again after obtaining short custody. An operation already in
custody may finish; any accepted race remains in fixed storage for settlement.
Completion polling stays live (None while no result is available) until all
previously accepted work settles, rather than prematurely reporting owner loss.
The control health endpoint stops returning cached Healthy on admission closure.

The first native fault, prefix and original anchor remain unchanged. Failure has
no invented occurrence timestamp. A subsequent successful actual serialized local
sample dates the failure observation; further clock failure leaves it undated.
Exact dated failure evidence is retained until published. Already queued requests
are settled without further native activity; a still-live reserved Stop on an
isolated bus receives explicit Transport failure, never an implicit stopping ACK.
The mailbox may separately expire queued tokens at their actual next sample.
After active/pending/queued custody settles, polling exposes Closed and retained
completions remain drainable once. The owner cannot restart the retained resource.

Failure classification preserves physical uncertainty: authority loss or expiry
before any byte is distinct from loss after positive progress. Partial progress
cannot be reported as a pre-write rejection/expiry. Clock faults remain Clock;
ACK deadline remains Timeout. Constructor rejects mismatched exchange/device or
zero ACK timeout before native activity.

## Behavior and remaining work

Nine added owner tests cover exact ACK retention through clock-error/contended
publication, sequential reuse with a quiet-boundary-only poll, positive-prefix
native failure without resend, undated failure through clock outage, actual later
failure timestamp, settlement of previously queued Stop after bus isolation,
preparation rejection, idle/expired work without native calls, clock error after
positive write, authority loss before versus after write, invalid constructor
configuration, and a dedicated real OS thread/native kernel stream with one-shot
ACK delivery and resource closure. A further exchange test proves admission
closure remains distinct from completion lifetime until settlement finishes.

No crate, dependency, wire schema, unsafe code or physical device operation was
added. Public types/docs/tests remain within the approved hardware owner boundary.
Production scheduling cadence, serial startup, current physical commissioning,
feedback acquisition/time qualification, response freshness, independent watchdog
containment and real-drive acceptance remain open. Generic Read/Write, software
fixtures and a dedicated thread do not establish hard-real-time timing or readiness.

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,262 passed across 30 groups, zero failures/ignored/native skips; hardware
library 117, read-only Unix probe 7, supervised process integration 39 (8.81 s).
Full output: `/tmp/kinetra-xl330-owner-settlement-final.log`. No physical actuator
was opened or commanded; the real thread/stream evidence is software qualification.
