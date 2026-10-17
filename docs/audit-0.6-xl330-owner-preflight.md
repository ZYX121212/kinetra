# 0.6 XL330 retained owner startup readback audit

The seven-step installed-profile checker previously ran only through the separate
read-only commissioning probe. The production serial resource remained owned by
the execution owner, with no way to perform that inspection on the same retained
resource. `Xl330OwnerIo::begin_preflight` now reserves a single read-only startup
check before other native work. It sends no bytes at reservation and transfers
the resource internally through all seven transactions without exposing a handle,
reopening a port, or granting a device capability to Agent/Skill/Model.

## Execution and evidence

The existing native read executor now has an internal bounded-request/status path.
Its public fixed feedback request and result contract are unchanged. Startup reuses
the existing parser, fixed buffers, owner/session checks, actual pre/post clock
gates and permanent failure rules. Every poll performs at most one native kernel
operation. An additional nonwaiting queued-work check happens before the native
step. No queue lock spans native I/O, and no poll waits, drains, flushes, retries,
reconnects or allocates. One quiet check precedes each new READ/PING.

Each step retains its first-offer response timeout, capped by the original
half-open total deadline. The total deadline also gates quiet checks and silent
response polls before and after native I/O. Delaying a first offer or completing
an earlier step cannot extend it; checked remaining time prevents arithmetic
overflow while capping a late offer. Reported positive prefixes remain retained
before fallible post-operation clock sampling.

Successful evidence binds the original inspection event, exact domain device,
owner session and reviewed profile to all seven ordered first-offer/reception
records and actual request prefixes. A fixed array holds these records; failed
checks preserve successfully inspected prior steps along with the original current
step, cause, prefix and last verified local anchor. Reception timestamps are never
reinterpreted as sensor acquisition, readiness or physical stopping evidence.

The owner retains one final readback record until it is taken once. This does not
block separately permitted Stop work, and cannot be used to restart inspection:
the pristine startup boundary is consumed by preflight or other native read work.
The same resource returns to the existing owner after successful inspection, with
the existing guarded quiet boundary required before the next actuator WRITE.

Invalid limits and busy start reject before native transfer. Native/gate/time,
framing or exact readback rejection retains the immutable first startup fault and
closes native admission. Queued command work discovered during startup similarly
isolates the unqualified session. Already accepted custody settles with separately
sampled failed completions and no unqualified actuator bytes, synthetic ACK, retry
or Stop receipt. The owner retains resource custody until Drop even after isolation.

## Qualification boundary

This result is historical torque-off installed-profile readback. It does not
publish a State snapshot, Healthy status, torque enable, zero-goal transition,
watchdog reset or physical readiness. Qualified acquisition timing, encoder/source
lineage after mode/torque transitions, response causality after failed sessions,
explicit trusted commissioning and independent physical safety remain prerequisites.
The instantaneous quiet checks cannot establish absence of later delayed status.
The generic constructor still accepts independently qualified native transports;
this new inspection method supplements that trusted startup contract.

No dependency, crate, directory, outward edge, wire schema, runtime vendor API,
unsafe Rust or physical actuator operation is added. Ordinary implementation and
test files remain inside the previously approved vendor owner boundary. The owner
entry file slightly exceeds 500 lines but still owns only resource progression
and settlement; startup progression lives in its own ordinary implementation file.

Behavioral tests cover complete seven-step readback followed by a separately
permitted Stop on the same resource; exact per-step times; invalid/busy/one-shot
starts; torque-enabled and corrupt-status rejection; delayed first-offer/silent
reply at the original total boundary; written request followed by clock failure;
pre-I/O clock failure preserving the actual queued-work time sample;
queued Stop custody settlement during unqualified startup; and later RAM rejection
with earlier step evidence preserved. A real kernel serial PTY repeats the seven
checks, proves exclusivity is retained at every step, progresses subsequent
Stop/ACK through that same resource, and observes ownership release on Drop.

Final qualification passed: formatting, all-target workspace compilation and
Clippy with warnings denied; hardware all-target serial-feature Clippy; native
feature rustdoc; and architecture metadata for all 12 crates. Both native ONNX
variables selected qualified 1.23.2 for the default all-target workspace suite:
1,303 tests passed across 31 groups, zero failures, ignored tests or native skips.
Hardware library passed 154, native joint composition 4, Unix read-only probe 7,
and supervised process integration 39 (5.61 s). Output:
`/tmp/kinetra-xl330-owner-preflight-workspace.log`.

Hardware all-target `xl330-serial` feature tests passed 171 tests across two groups
(library 164, read-only probe 7), including the real PTY startup/Stop transition.
Output: `/tmp/kinetra-xl330-owner-preflight-feature.log`. These totals overlap the
default suite; eight new default startup tests and one additional feature test
were introduced, not 171 additional distinct tests.

All four dependency gates passed with `cargo deny --offline --all-features check
advisories bans licenses sources`. The cached advisory database and online-update
limitation documented in the previous serial-resource audit remain unchanged;
no new dependency was added. The scoped native-MuJoCo exception remains valid
through 2026-12-31 as of 2026-10-01. No warning or exception was loosened.

Kernel qualification here is macOS PTY evidence; Linux build/execution, physical
serial timing and drive identity, torque/startup commissioning, acquisition-time
qualification, production worker assembly and independent watchdog acceptance
remain open. No physical actuator was opened or commanded.
