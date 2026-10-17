# DYNAMIXEL read-only commissioning boundary

Date: 2026-09-08. Candidate: XL330-M288-T; no physical device connected.

## Delivered behavior

The existing approved hardware adapter crate now contains a bounded Protocol
2.0 codec and a Unix commissioning example. Production library dependencies
remain core-only. The codec emits unicast ping/read only, accepts at most 64
payload bytes and retains at most 128 wire bytes. It validates header, identity,
length, CRC over stuffed data, mandatory byte stuffing, status instruction,
error/alert bits and exact response size. Failed/completed readers are closed;
there is no implicit resynchronization or repeated request.

The [vendor protocol specification](https://emanual.robotis.com/docs/en/dxl/protocol2/)
provides the independently copied ping/read golden packet fixtures. The codec
matches these exactly, including CRCs. Tests additionally cover every split
point, byte-by-byte delivery, literal stuffing patterns at all supported payload
sizes, corrupt packets, device errors, overflows, reserved IDs and trailing data.

The `dynamixel_probe` example opens an explicitly named Unix TTY, acquires an
advisory lock and kernel exclusive mode before configuration, and uses 8N1,
no flow control and finite read/write timeouts. Each transaction has an elapsed
budget and a fixed maximum operation count. It sends one request and exits on
failure, with no automatic retry/reconnect. It rejects observed startup traffic,
pings for identity, checks model 1200, requires torque disabled, then reads the
XL330 status block in vendor units. The
[model manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
is the source for model ID, addresses and raw field interpretation.

Run after connecting an independently torque-disabled commissioning fixture:

```sh
cargo run -p kinetra-hardware --example dynamixel_probe -- /dev/cu.YOUR_PORT 1 57600
```

Replace the path with the actual interface. This example does not scan arbitrary
ports, change torque, configure a watchdog, write motor goals or claim a
physical execution receipt. Even reads can feed the bus watchdog, so do not run
it alongside an actuator owner or on a mechanism relying on communication loss
to stop. A terminal fault report does not establish physical quiescence.

## Serial dependency review

Only Unix example/test dependencies were added using `cargo add`:

- `serial2 = 0.2.38`, defaults disabled: blocking timed I/O and safe owned-FD
  conversion. Its dual license includes Apache-2.0, already allowed by the
  repository policy. [Maintainer source](https://github.com/de-vri-es/serial2-rs).
- `rustix = 1.1.4`, defaults disabled, features `std`, `fs`, `termios`, `pty`:
  safe opening, advisory/exclusive locking and test PTY operations. This version
  already existed in the workspace lockfile. Its safe APIs prevent local raw-FD
  ownership reconstruction or unsafe syscall code.

The downloaded package source was reviewed for ownership conversion, timeout,
configuration and exclusive-mode behavior. Neither dependency is imported by
core/runtime or linked into the hardware library's normal dependency path.
`serialport 4.10.0` was inspected but not added because its MPL-2.0 license is
outside the current allowlist; no license-policy exception was made.

Native implementation internals in dependencies use platform unsafe code;
Kinetra continues to forbid unsafe source in every workspace crate. No serial
operation is presented as real-time-safe. The exclusive ioctl restricts later
unprivileged openers; it does not revoke preexisting or privileged descriptors.
Physical commissioning still requires exclusive custody of the interface.

On macOS, serial2's real-device configuration uses IOSSIOSPEED, unsupported by
PTYs. Tests therefore create/configure real kernel PTYs using rustix, then
exercise serial2 timed I/O and the same exclusive-acquisition path. Physical
USB baud configuration remains untested until the device is available. No test
is skipped to conceal the PTY difference.

## Remaining boundaries

Protocol 2.0 status packets do not echo request sequence or register address.
Expected ID/length plus CRC cannot disambiguate arbitrarily delayed same-shaped
replies. This single-owner commissioning probe has no replay/freshness claim.
A production bus owner must qualify transaction drain/timeout/restart behavior
and failure containment before exposing motion.

The current motion/gripper contracts do not model a standalone rotary joint.
Do not turn servo current into gripper force or angle into jaw width. Joint
intent, safety, policy, asynchronous I/O completion, verification and Episode
integration remain necessary before this candidate can move through Kinetra.
No actuator write or joint execution mode is shipped in this change.


## Joint feedback adaptation

Within the approved existing vendor codec, `DynamixelStatus` now retains the
local read request's register address. `xl330_feedback()` accepts only the exact
126/10 joint block or the original 120/27 commissioning block. Another request
with the same payload length cannot be reinterpreted as this joint block. This
metadata comes from the host request, not an echoed address in the response;
late same-shaped packets remain indistinguishable and require owner containment.

`Xl330JointFeedback` retains signed little-endian current, velocity and position
without clipping or turn wrapping. The
[XL330-M288-T manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
provides two's-complement encoding, 4096 pulses/revolution, 0.229 rpm per velocity
unit and 1 mA per current unit. Conversion returns the existing `JointObservation`
in radians, radians/second and amperes, preserving caller-supplied device and
acquisition timestamp. No measured current is converted into force/torque, no
encoder origin is silently reset and decode time is never substituted for
acquisition time. The commissioned domain must use the actual encoder frame;
mode/torque/reboot discontinuities require a new state source incarnation.

The torque-disabled Unix probe uses this typed decoder for its existing raw
joint fields, retaining its voltage/temperature output and same read-only
transaction sequence. No new crate, module boundary, dependency, instruction,
serial write or hardware motion was introduced. Library work stays fixed-storage
and bounded; the existing blocking probe remains an offline commissioning tool.

Three additional codec tests check negative full turns and measured current,
independent SI numeric expectations and exact acquisition identity, rejection of
other equal-size/wrong-size windows, equivalence of the two supported blocks,
and signed integer extremes without clipping or overflow. Existing vendor golden
packets, fragmentation, CRC/stuffing and real kernel PTY contracts remain covered.

This adapter cannot establish exact model/firmware, readiness/readback, feedback
snapshot atomicity, bus-response causality or freshness. It supplies a missing
unit boundary for the upcoming exclusive joint I/O owner; it does not implement
that owner or qualify physical execution. The original remaining-boundary section
above describes the historical read-only change; the approved joint domain,
runtime/simulator and replay path now exist, while native physical assembly is
still incomplete.


Final feedback-adapter qualification passed formatting, workspace/all-target
compilation, warnings-as-errors Clippy and all 12 architecture metadata checks.
The complete workspace/all-target test run exited zero with 1,172 tests in 30
groups, no failures/ignored tests and no native-backend skip notices. It includes
31 hardware library tests and all three real kernel PTY tests; supervised-process
qualification passed 39 tests in 8.57 seconds. Both native ONNX selectors used
the previously qualified macOS ARM64 runtime 1.23.2. Log:
`/tmp/kinetra-xl330-feedback-final.log`.

During this same run, the hardware test process remained alive without test
harness output; one process snapshot showed PID 9616 sleeping at 1:59 elapsed.
A subsequent attempted sample found that PID already exited, so there is no new
stack evidence identifying its wait. The original test run continued and passed
without restart or deadline changes. This observation does not establish that
the previously documented host startup-delay condition is resolved. No physical
serial device, model firmware, actuator motion or watchdog response was qualified.
