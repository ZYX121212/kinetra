# 0.6 XL330 operational-register codec qualification

The existing joint read supplies signed current, velocity and position, but does
not include torque, response configuration, registered-instruction, hardware
error or watchdog evidence. A combined address-64-through-135 read would require
72 bytes and exceed the reviewed 64-byte parameter bound. This implementation
adds a separate exact READ(64, 35) decoder within the existing vendor adapter;
neither the bound nor fixed frame storage is widened.

The [ROBOTIS XL330-M288-T manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
was reviewed on 2026-10-02. Torque Enable(64), Status Return Level(68), Registered
Instruction(69) and Bus Watchdog(98) receive typed interpretations. Undefined
discrete values return `RegisterValue` with the original address and byte.
Hardware Error Status(70) is retained without masking unknown bits. Watchdog zero,
positive 1..=127 periods and the signed -1 fault byte are distinct; only the
private validated period value can represent a configured interval. The period
conversion does not promise actual device supervision or host timing.

Only the exact request address and parameter count are accepted. Other
same-length register reads, shorter/longer blocks and joint-feedback blocks are
rejected as `OperationalWindow`. Existing framing still checks device ID, CRC,
stuffing, exact response length and protocol status errors/alerts before decoding.
The new codec does not relax rejection of the hardware-alert bit to obtain error
registers. Successful operational decoding cannot be reinterpreted as joint
feedback.

Six behavioral tests cover all defined discrete-state combinations, every
undefined discrete byte, all watchdog intervals and fault/disabled boundaries,
all 256 hardware-error bytes, wrong request windows, every response split with
literal stuffed bytes, and unchanged protocol error/alert rejection. These are
codec tests, not native resource, scheduling or physical-drive acceptance tests.

The public API documents that evidence is not State, Healthy, acquisition time,
commissioning, readiness, physical outcome or authority to energize. Separate
operational and joint reads cannot be treated as an atomic snapshot. Protocol
framing and request-window retention cannot prove model identity or delayed
response causality. Reads themselves can affect the manufacturer's bus watchdog;
future native reads must remain inside the existing exclusive owner.

This slice adds ordinary implementation/test files inside the approved vendor
module and typed public exports/errors. It adds no dependency, crate, directory,
architecture edge, wire schema, native operation, unsafe Rust or physical-device
action. At this codec qualification, startup checks and native-owner progression
remained unchanged. Wiring the decoder into the same retained owner was the next
step and is now separately qualified in the [operational-owner audit](audit-0.6-xl330-operational-owner.md).
Torque-on
commissioning, production worker assembly, actual sensor/encoder qualification,
Linux kernel execution and physical watchdog acceptance remain open. The full
product vision remains in progress.

## Final qualification

Formatting, all-target workspace compilation and Clippy with warnings denied,
native-feature rustdoc with warnings denied, Linux arm64 worker all-target Clippy
and architecture metadata for all 12 crates passed. Linux checks qualify source
compilation only. All four dependency gates passed with
`cargo deny --offline --all-features check advisories bans licenses sources`.
The existing scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-02. Advisory checks use the previously recorded cached
database, with the online-fetch limitation unchanged. No expectation, lint,
warning or exception was loosened.

Full all-target workspace tests selected qualified ONNX Runtime 1.23.2 through
both native variables and completed with exit status zero: 1,332 tests across
31 groups, zero failures, ignored tests or native skips. Hardware library: 180;
native joint composition: 7; supervised process integration: 39 (7.11 s).
The targeted six codec tests also passed and overlap the workspace suite; they
were separately run with the hardware crate's serial feature disabled.

Logs: `/tmp/kinetra-xl330-operational-workspace.log`,
`/tmp/kinetra-xl330-operational-targeted.log`,
`/tmp/kinetra-xl330-operational-clippy.log`,
`/tmp/kinetra-xl330-operational-linux.log`,
`/tmp/kinetra-xl330-operational-doc.log` and
`/tmp/kinetra-xl330-operational-dependencies.log`.
