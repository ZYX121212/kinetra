# Bounded XL330 profile readback before native owner readiness

The approved single-joint proposal includes vendor profile/owner implementations
inside `kinetra-hardware`. The new ordinary `dynamixel/profile.rs` implementation
stays under that existing vendor module, with core-only dependencies and no new
crate, transport, architecture layer or actuator writer. It provides readback
validation needed before native owner construction, not a completed native owner.

## Delivered contract

`Xl330Profile` binds an independently reviewed nonzero firmware pin, supported
baud, positive native current/speed ceilings, a representable watchdog duration
and the commissioned `JointLimits` envelope. Native ceilings cannot exceed the
independent physical ceilings. Profile construction performs no discovery and
cannot certify the firmware or installation. Firmware 51 in tests is synthetic
fixture data, not a qualified release or production default.

The fixed preset requires normal-direction velocity mode, no shadow ID/homing
offset, disabled startup torque, shutdown mask 53, a 70 C temperature ceiling and
voltage bounds of 3.7..6.0 V. These are explicit Kinetra candidate-preset choices,
not a claim that every factory device already has them. The
[ROBOTIS model manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
is the source for addresses/encoding, native ceilings and supported baud rates.
It documents the watchdog's 20 ms units, disabled/error states, status-return
policy and pending registered instructions. No configuration write, automatic
watchdog reset, reboot or torque enable is performed to force a preset match.

`Xl330Preflight` issues exactly seven sequential ping/read requests: initial
torque-off, identity, EEPROM, RAM, retained velocity goal, feedback, final
torque-off. One pending read is allowed; duplicate issuance, unexpected order,
ID or local request window closes the check. Each request and response checks
one total half-open deadline and a coherent local monotonic clock. No retry,
allocation, bus I/O or synchronous wait occurs inside this validator.

The checks include the exact model/firmware and preset, torque disabled, all-
instruction status return, no registered write, no hardware error, positive
matching watchdog, zero retained velocity goal and measured feedback inside the
independent position/current/environment envelope with zero raw velocity.
Position limits configured in the drive are not represented as velocity-mode
travel enforcement. Runtime command/feedback safety and physical commissioning
must still enforce the installed travel envelope.

Readback rejection preserves step/address/actual/expected bits. The first error
and last verified clock anchor freeze on closure, including later attempts to
resume or abort. A failed clock sample never becomes an inferred occurrence
stamp. I/O/framing/custody failures must be routed by the exclusive I/O owner to
`abort`; the validator cannot observe external I/O by itself.

After the final response, evidence is emitted once with start/completion samples,
expected profile/address and raw feedback plus its actual local reception sample.
Reception is separate from sensor acquisition. This historical evidence is not
an execution permit, physical receipt, ready flag or guarantee of future state.
Another check requires an explicitly new instance and independently requalified
session custody; no reconnect is performed by this implementation.

## Validation and remaining work

Five new contract tests cover the entire ordered read plan, one-shot evidence,
all checked-field mutations, immutable rejection, wrong same-length windows and
identity, deadline equality, regression/foreign clocks, duplicate pending reads,
explicit abort, unsafe/moving feedback and unrepresentable profile inputs.
The fixed fake endpoint produces independently specified register fixtures;
existing vendor golden-packet and real kernel PTY tests remain in the suite.

The adjacent codec/preflight test file is above 500 lines because it shares one
bounded wire-fixture family and covers that existing vendor boundary. The new
production profile implementation remains under 500 lines; no responsibility or
crate split is introduced solely because of line count.

Actual exclusive serial custody, same-shaped late-response containment, snapshot
atomicity, installation identity, firmware qualification, torque/zero-goal/readback
startup, session-liveness supervision, bounded ordinary/reserved Stop storage,
actual-write token checks and completion routing remain native-owner work. The
validator's local request metadata cannot supply an address echo that the vendor
protocol does not contain. Preflight success does not qualify physical movement,
measured stopping, process/cable loss, power cuts or independent watchdog timing.


Final qualification passed formatting, workspace/all-target compilation and
warnings-as-errors Clippy. Architecture metadata validation passed for all 12
crates. The complete workspace/all-target test run exited zero: 1,177 tests in
30 groups, zero failures/ignored tests and no native-backend skip notices. It
includes all 36 hardware library tests, three kernel PTY tests and 39 supervised-
process tests (8.34 seconds). Both native ONNX selectors used the previously
qualified macOS ARM64 runtime 1.23.2. Log: `/tmp/kinetra-xl330-preflight-final.log`.
No deadlines were relaxed, and these results do not establish that the previously
documented host startup-delay condition has been fixed. No physical device was
opened or qualified by this implementation/validation turn.

## Native read-only probe integration

The existing Unix `dynamixel_probe` now has an explicit `--preflight` mode. Every
profile parameter and the inspection clock ID is required; no firmware pin,
physical envelope or device setting is silently supplied. Argument/profile
validation happens before opening or configuring the named port. The original
three-transaction raw probe mode retains its behavior.

Command syntax (replace every uppercase argument with independently reviewed
installation values; no synthetic test firmware/profile is suggested):

```sh
cargo run -p kinetra-hardware --example dynamixel_probe -- --preflight \
  PORT ID BAUD FIRMWARE CURRENT_MA SPEED_UNITS WATCHDOG_MS \
  MIN_RAD MAX_RAD MAX_SPEED_RAD_S MAX_CURRENT_A CLOCK_ID
```

`CLOCK_ID` must be nonzero and unique to this inspection. It labels a new local
monotonic `Instant` clock; the tool cannot independently certify caller-supplied
identity uniqueness across machines or previous invocations. Output includes the
actual start/completion samples, raw feedback and its local reception sample,
plus all supplied profile expectations. The text expressly identifies historical
readback and grants no readiness, acquisition-time assertion or physical authority.

The same advisory/kernel-exclusive acquisition, raw serial setup, finite syscall
timeouts and rejection of observed startup traffic precede preflight. It performs
at most seven sequential transactions, each capped by the earlier of its existing
500 ms transaction budget and remaining total two-second inspection window.
The shared transaction path bounds byte storage and operation count. I/O/framing
failure closes the validator and returns a named diagnostic containing the step,
first fault, last verified clock anchor and original native source error. Readback
rejections retain their original typed cause. No retry, drain, reconnect or further
request follows return; the CLI drops the exclusive owner and closes the port.
The two-second window is a startup inspection budget, not a real-time guarantee
for kernel syscalls or host scheduling.

Four new tests cover actual kernel PTY requests and fragmented responses across
all seven steps, stopped transmission after a drive-watchdog readback refusal or
bad CRC, no continuation after a silent-peer timeout/late reply, and validation
before port open. These use independently specified register fixtures and assert
exact read addresses/instruction kinds on the peer side. Their firmware value
51 remains synthetic, not a recommended hardware release. Existing serial framing,
silent-peer and exclusive-open/release tests continue to pass.

The example is now above 500 lines because it contains the existing exclusive
Unix commissioning path plus its local kernel PTY fixtures; it remains one
read-only commissioning responsibility. No production-library serial dependency,
module relocation or new runtime boundary was introduced. macOS PTYs still do not
exercise physical USB baud configuration; the safe rustix raw-PTY setup tests the
kernel I/O path without pretending to qualify serial2 IOSSIOSPEED hardware setup.

No physical serial device was opened by these tests. This integration cannot
certify fresh-response causality across an earlier physical session, custody of
preexisting/privileged descriptors, installation identity or encoder acquisition
atomicity. The native actuator owner still requires bounded control handoff,
unique token checking at physical write, session-liveness supervision, explicit
trusted torque startup, completion evidence and real-device fault qualification.

The final integrated workspace/all-target run exited zero with 1,181 tests in
30 groups, no failures/ignored tests and no native-backend skip notices. All
seven probe tests passed (0.07 seconds), including four new integration cases;
all 36 hardware library and 39 supervised-process tests passed (8.84 seconds
for supervised qualification). Formatting, all-target compilation, warnings-as-
errors Clippy and architecture metadata for all 12 crates passed. Both native
ONNX selectors used the previously qualified macOS ARM64 runtime 1.23.2.
Log: `/tmp/kinetra-serial-preflight-final.log`. No deadlines were relaxed and
this result does not establish that previously observed host startup delays
have been fixed. Physical serial/actuator qualification remains unperformed.
