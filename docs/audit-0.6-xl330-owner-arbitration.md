# 0.6 retained XL330 command/feedback arbitration audit

`Xl330OwnerIo` now retains one sole qualified nonblocking native resource across
command → feedback READ → command transactions. Successful executors transfer
custody internally; no public transport extraction or actuator handle is added.
Feedback start uses the same bounded exchange custody and actual local sample to
reject queued/active command work. A new read cannot replace retained raw evidence.

## Arbitration and bounded progression

Each poll still performs at most one native operation. Starting feedback performs
no native operation. The following poll first checks for residual input with one
bounded read; WouldBlock establishes only instantaneous quiet. Positive residual
bytes close admission without sending another request. Transaction transitions
between command and feedback apply this same check. No flushing, draining,
resynchronization, retry, reconnect, additional queue or background thread is added.

An already started READ response finishes under its original finite deadline;
queuing Stop does not interleave a WRITE into that response. At the settled frame
boundary queued Stop takes priority. The one retained raw feedback record does
not block commands or overwrite evidence; it blocks only the next feedback read.
ReadingFeedback reports the exact event and actual READ prefix without claiming
an idle bus. Pending command results retain their existing publication priority.

Actual serialized command take time is retained separately from admission and
physical dispatch. It anchors a fresh command executor after read resource
transfer, including failures before the next successful clock query. This does
not change the original permit cutoff or manufacture dispatch/failure time.

## Fault and acquisition boundary

First read fault retains its original event, cause, READ request prefix and last
verified local time independently of command faults. Native isolation prevents
further reads or writes. Previously accepted command custody is settled through
the original fixed completion lane with an actual timestamp, without fake Stop
ACKs or pretending a READ prefix is actuator command progress.

Raw first-offer and complete-status reception times remain local observations.
Explicit state publication delegates existing source/version/acquisition/validity
checks; caller-supplied acquisition is preserved. It cannot derive acquisition,
readiness, encoder frame or response freshness from local reception. A quiet
boundary cannot rule out a delayed same-size response: native protocol lacks
transaction sequence/address echo. Physical acquisition and response-causality
qualification remain required before using hardware feedback for decisions.

## Behavioral evidence and limits

Seven new tests cover queued Stop during READ, completion publication before
reading, retained raw evidence while commands execute, qualified cache publication
preserving original acquisition, first CRC fault with queued command settlement,
residual input before any READ offer, and clock failure after actual command take.
A real nonblocking Unix kernel stream remains the same resource through command,
read and command before closing. Fixed scripted and kernel fixtures establish
software behavior, not serial timing, hard real time or physical-drive acceptance.

No crate, dependency, wire schema, unsafe code or physical device operation was
added. Implementation stays within the approved native owner boundary. Background
cadence, qualified sensor acquisition, physical startup/commissioning, independent
watchdog containment and real-drive acceptance remain open.

Final qualification passed: formatting, all-target workspace check, Clippy with
warnings denied, architecture metadata for 12 crates and all-target workspace
tests with both native ONNX variables selecting qualified 1.23.2. There were
1,278 passing tests across 30 groups, zero failures/ignored/native skips; hardware
library 133, read-only Unix probe 7, supervised process integration 39 (8.55 s).
Full output: `/tmp/kinetra-xl330-owner-arbitration-final.log`. No physical actuator
was opened or commanded.
