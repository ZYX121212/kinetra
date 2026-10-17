# 0.6 bounded XL330 feedback release cadence audit

`Xl330FeedbackCadence` and `Xl330OwnerIo::poll_with_feedback` now reserve feedback
reads on a fixed monotonic release grid for one explicit device/session. Each
poll first advances existing owner work. Only idle, gated owner custody may
reserve one due READ; reservation itself performs no native operation. Subsequent
polls retain the original first-offer response deadline and causal event.

## Bounded scheduling and priority

The first release is the supplied actual startup sample. Later releases remain
on that original grid. Late polling skips obsolete releases with checked constant
arithmetic and starts at most one current transaction; there is no catch-up loop,
queue growth, sleep, thread, timer or implicit session heartbeat. Constructor
requires positive representable period/response timeout and monotonic startup.
Foreign/regressed samples or arithmetic overflow retain the first schedule fault
without creating a new release. Existing accepted command/Stop progression and
completion settlement remain available ahead of failed background scheduling.

Pending command publication, queued commands and retained raw evidence take
precedence over starting another read. A queued command can also overtake an
already reserved read before any READ byte was offered. Deferral returns the
original event and actual serialized local time, transfers only the unstarted
resource internally and requires quiet before the subsequent command. No native
I/O or raw acquisition is invented by deferral. Once READ bytes are offered, the
original bounded response must settle before another bus transaction; a queued
Stop cannot splice a WRITE into an incomplete frame.

Owner progression remains at most one native operation or one completion
publication per poll. An idle scheduled poll may make two short nonwaiting
exchange attempts; pre-offer read progression adds a bounded queued-work check
before the existing native pre/post gates. All guards drop before native I/O.
The caller supplies a fresh causal ID when a poll reserves work; ignored IDs do
not identify a started read. ID allocation and actual clock queries must be
bounded and local. There is no Agent/Model actuator handle or native transport
escape.

## Qualification and remaining acceptance

Six tests cover exact release boundaries, a long pause without backlog/drift,
invalid startup/limits, foreign/regressed/overflow clocks with first-fault
retention, deferred Stop priority through exact ACK publication, retained raw
feedback without additional native work, original response timeout despite
frequent scheduled polling and foreign schedules rejected before sampling.
They also verify a failed background grid does not starve an accepted Stop.

Period/timeout, native syscall latency and actual owner polling frequency still
require installation review; this API does not certify hard-real-time timing,
independent watchdog stopping, acquisition time, readiness or response freshness.
It does not publish State/Healthy, enable torque, reset/reconnect, or renew control
authority. Actual serial worker lifecycle, physical startup, stale/late response
qualification and real-drive acceptance remain open. No new dependency/crate,
unsafe code or physical device operation was added.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. All-target
workspace tests passed with both native ONNX variables selecting qualified 1.23.2:
1,288 passing tests across 30 groups, zero failures/ignored/native skips; hardware
library 143, read-only Unix probe 7, supervised process integration 39 (9.62 s).
Full output: `/tmp/kinetra-xl330-feedback-cadence-qualified.log`. An initial
targeted overflow fixture incorrectly chose a representable next grid timestamp;
the fixture was corrected to exercise actual overflow before final qualification.
