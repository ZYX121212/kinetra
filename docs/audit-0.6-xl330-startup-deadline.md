# 0.6 immutable public serial startup deadline audit

The public serial factory previously validated deadline arithmetic before opening
the terminal, but discarded that cutoff. Profile inspection instead restarted a
full budget after configuration. After successful readback, completed polls and
resource handoff checked owner/session eligibility without checking any startup
cutoff. A delayed configuration or delayed handoff could therefore extend startup
beyond its configured total window while the control session was still alive.

## Resulting behavior

`Xl330SerialStartup::open` now retains one exclusive cutoff from its actual
pre-open owner gate plus the validated total budget. Exclusive open/configuration
consumes that original window. A fresh post-configuration gate reserves preflight
with only the remaining duration and the same absolute cutoff. Configuration
returning at or after the cutoff rejects before any READ/PING byte offer and
releases resource custody through the existing RAII path. This does not bound
the duration of an individual startup-only OS call or make opening hard real time.

The private preflight window representation distinguishes the public factory's
absolute cutoff from the generic owner's existing relative inspection budget.
Both use the same bounded seven-step executor. The generic public
`begin_preflight` contract remains unchanged. Each public factory native step
and per-response window remains capped by the original pre-open deadline;
configuration delay cannot shift that cap.

After readback, both locally serialized handoff samples must precede the same
original cutoff: the queued-work sample and the subsequent owner/session gate.
Reaching equality at either sample rejects handoff. Repeated completed polls
cannot renew the cutoff, and those polls never progress actuator execution.
Queued work retains its original rejection precedence; a denied session gate
remains a denied gate. No lock spans native I/O and no internal wait or retry was
introduced.

Handoff expiry permanently closes native admission and preserves the existing
failed-custody settlement path. Its named `HandoffExpired` error/cause retains
the original inspection event, device/session, all successful step records,
zero current native prefix and the last actual qualified sample. Historical
readback stays inspectable after failure. An isolated startup cannot later escape
through `try_finish`, even before a further clock query. No Stop/ACK, detection
date, sensor acquisition or physical outcome is fabricated.

`deadline()` returns the original cutoff without sampling or I/O, including after
isolation/handoff. Successful `Xl330SerialStartupHandoff` now records
`handoff_before` separately from actual `handed_off_at` and original readback
times. This is startup/resource-handoff evidence, not the expiry of subsequent
actuator permits, a ready-state lifetime or physical qualification.

## Behavioral coverage

Four additional kernel PTY tests cover:

- Configuration sampled at 3 ns then returning at 20 ns retains the original
  73 ns deadline. A first quiet check at 72 ns succeeds, but a READ offer at
  73 ns is refused with zero request prefix and no native bytes.
- Configuration returning at 73 ns or 74 ns rejects before probe bytes; separate
  PTY-only reacquisition verifies descriptor/lock release. It does not establish
  that reconnecting a failed physical session is safe.
- Complete historical readback can hand off at 72 ns, but first-gate equality,
  second-gate crossing from 72 ns to 73 ns, and late first gates reject. Failure
  retains all seven original step records and actual gate anchors.
- A successful completed poll at 72 ns cannot extend startup through a poll at
  73 ns. Expiry remains immutable through later closure and rejects handoff
  before another clock query, with no actuator bytes or watchdog traffic.

The nine targeted mandatory-startup tests initially passed. Final workspace
qualification also covers the generic preflight contract and the public
serial/runtime composition, whose handoff assertion now checks the original
50 ms cutoff. The clocks in these PTY fixtures are deterministic test samples;
they do not measure physical latency or actual drive response timing.

## Scope and remaining work

Changes stay inside the approved native vendor owner implementation and its
existing tests, plus the existing worker composition fixture. No dependency,
crate, directory, architecture edge, protocol schema or Agent API changed.
Public native startup evidence gains one documented cutoff field and accessor;
these unreleased native contracts still expose no transport/device handle.
No unsafe Rust, production bare unwrap, torque enable, auto-reconnect or physical
actuator operation was added.

Successful startup remains torque-off inspection. Trusted torque-on commissioning,
qualified encoder/acquisition and response lineage, production worker assembly,
Linux kernel execution, actual-drive fault acceptance and independent hardware
watchdog behavior remain open. The full product vision remains in progress.

## Final qualification

Formatting, all-target workspace compilation, all-target workspace Clippy with
warnings denied, hardware all-target Clippy without the optional native feature,
and native-feature rustdoc with warnings denied all passed. Linux arm64 worker
all-target Clippy also passed, covering native startup and its composition fixture
as source qualification; no Linux behavioral execution is inferred.
Architecture metadata passed for all 12 crates. All four cached dependency gates
passed with `cargo deny --offline --all-features check advisories bans licenses
sources`. The existing RUSTSEC-2024-0436 native-MuJoCo exception was rechecked as
of 2026-10-02 and remains scoped and valid through 2026-12-31. The previously
recorded cached advisory database/online-update limitation remains unchanged.

Full all-target workspace tests completed with exit status zero using both ONNX
variables selecting qualified Runtime 1.23.2: 1,325 tests across 31 groups, zero
failures, ignored tests or native skips. Hardware library: 173; read-only probe:
7; native joint composition: 7; supervised process integration: 39 (8.42 s).
The total increases by the four new deadline cases from the preceding 1,321-test
suite. The nine targeted startup cases overlap this full suite.

Logs:

- `/tmp/kinetra-xl330-startup-deadline-workspace.log`
- `/tmp/kinetra-xl330-startup-deadline-targeted.log`
- `/tmp/kinetra-xl330-startup-deadline-workspace-clippy.log`
- `/tmp/kinetra-xl330-startup-deadline-portable.log`
- `/tmp/kinetra-xl330-startup-deadline-linux.log`
- `/tmp/kinetra-xl330-startup-deadline-doc.log`
- `/tmp/kinetra-xl330-startup-deadline-dependencies.log`

An initial compilation caught an incorrect clock-error variant spelling; the
implementation now preserves the actual typed ClockDomainMismatch with its
original domains. A targeted Clippy rejection of `ok().expect()` was corrected
to direct Result expectation in the test. No check, test or lint was suppressed.
Final qualification above covers the corrected source and public cutoff evidence.
