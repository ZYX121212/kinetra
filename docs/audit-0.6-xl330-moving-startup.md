# 0.6 XL330 startup movement-indicator qualification

Review of the current [ROBOTIS XL330-M288-T manufacturer manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/#moving122)
on 2026-10-02 identified a gap in stationary startup inspection. Moving(122)
reports detected movement and can also remain asserted during a position profile,
including when the reported Present Velocity is zero. The previous 120/27 startup
read inspected velocity, current, position, voltage and temperature but ignored
this already returned indicator.

The Feedback preflight step now requires the exact Moving register value to be
zero before accepting its other measurements. An asserted or invalid value is
rejected as typed Readback evidence with step Feedback, address 122, original
actual value and expected zero. A zero velocity value cannot override this
rejection. This is a conservative inspection prerequisite, not proof of physical
stationarity, sensor acquisition timing, atomic register sampling or readiness.
The profile remains velocity mode; no In-Position or Following Error flag is
interpreted as a valid position-mode outcome.

A real macOS PTY test reaches this check through the sole public serial factory.
It supplies complete valid earlier checks, then a zero-velocity feedback response
whose Moving value is 1, 2 or 255. Each case preserves five earlier successful
step records, the original inspection event/device/session, the actual 14-byte
READ request prefix and local reception anchor. The first fault remains immutable;
no final torque read, actuator WRITE, retry or implicit Stop follows. Historical
complete readback is absent and resource handoff rejects before another clock
query. Existing successful startup, cutoff, ownership-loss and fault cases remain
part of the same suite.

This adds one production predicate and one behavioral test in existing approved
vendor/profile and native-startup modules. The startup test file is above 500
lines but retains one responsibility: the public factory's progression, handoff
and rejection behavior, sharing the same PTY/profile fixtures. No dependency,
crate, directory, architecture edge, public type, wire schema, native operation,
unsafe Rust or physical-device action was introduced. State/Healthy publication
and subsequent independent safety gates are unchanged.

The Linux execution environment was rechecked with a bounded direct socket query
this turn and still timed out without a response. Container final state/cleanup
and Linux kernel execution therefore remain unconfirmed, as recorded in the
Linux source audit. The user was asked for actual bench model/firmware, host,
connection and mechanical-limit information; no hardware configuration or
acceptance result is assumed from lack of an answer.

Trusted torque-on commissioning, qualified acquisition/encoder and response
lineage, production worker assembly and actual-drive/independent-watchdog
acceptance remain open. No physical actuator was opened or commanded. The full
product vision remains in progress.

## Final qualification

Formatting, all-target workspace compilation and Clippy with warnings denied,
native-feature rustdoc with warnings denied, Linux arm64 worker all-target Clippy
and architecture metadata for all 12 crates passed. Linux checks qualify source
compilation only. All four dependency gates passed with
`cargo deny --offline --all-features check advisories bans licenses sources`.
The existing scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-02; the previously recorded cached advisory
database/online-fetch limitation remains unchanged. No expectation, lint,
warning or exception was loosened.

Full all-target workspace tests selected qualified ONNX Runtime 1.23.2 through
both native variables and completed with exit status zero: 1,326 tests across
31 groups, zero failures, ignored tests or native skips. Hardware library: 174;
native joint composition: 7; supervised process integration: 39 (7.06 s).
The one new test comprises three Moving values and increases the prior suite
total by one, not three. The targeted ten startup tests also passed and overlap
the workspace suite.

Logs: `/tmp/kinetra-xl330-moving-workspace.log`,
`/tmp/kinetra-xl330-moving-targeted.log`,
`/tmp/kinetra-xl330-moving-clippy.log`,
`/tmp/kinetra-xl330-moving-linux.log`,
`/tmp/kinetra-xl330-moving-doc.log` and
`/tmp/kinetra-xl330-moving-dependencies.log`.
