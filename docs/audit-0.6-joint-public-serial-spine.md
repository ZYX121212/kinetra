# 0.6 public serial startup/runtime composition audit

The worker's joint composition fixture now exercises the public mandatory native
serial factory through a real kernel PTY before running the existing trusted
execution spine. It retains the same opaque serial owner through profile checks,
handoff, independently bound feedback, permitted velocity/Stop, ACK handling,
measured verification, recording and causal replay. No physical drive is opened.

## Composition and behavioral scope

The fixture opens `Xl330SerialStartup`, rejects premature handoff without sampling,
and completes exactly seven ordered read/PING transactions. The peer checks the
exact opcodes, register addresses/counts and CRCs. Each quiet step has no emitted
bytes. Completed readback still leaves the control facade with Missing feedback
and Unknown health; it cannot silently publish State or Healthy. Handoff retains
the exact original device, session, inspection event and reviewed profile. There
is no transport extraction, reopen or substitute owner at the transition.

Execution samples are supplied separately by the synthetic peer, with their
explicit fixture acquisition, source, version and validity. The original runtime
checks are reused across both UnixStream and native serial transports:

- Skill, semantic Intent, Authority, Intent Safety, rule Policy and Command Safety
  precede the independent hardware guard and finite native command admission.
- Register ACK alone cannot produce successful task completion. Arrival while
  moving is rejected; zero-velocity Stop ACK still requires measured stationary
  feedback before successful Receipt and causal replay.
- Cancellation verifies its measured Stop without promoting it to task success.
- Corrupt ACK after the actual complete command write retains its original
  authorized handoff and known prefix, isolates native admission, dates failed
  completion from later fixture samples and rejects fallback Stop admission.
  Recording/replay retain physical uncertainty without implicit resend, later
  READ, invented Stop ACK or successful task receipt.

The shared fixture helpers are generic over their already nonblocking transport
and peer. Original UnixStream success, cancellation, response EOF and corrupt-ACK
cases retain their assertions. The three new native serial cases use the same
runtime/receipt/replay assertions, avoiding an alternative execution shortcut.
Closing a PTY slave is checked as EOF or native EIO, separately from UnixStream
EOF. Startup uses a deterministic clock at its origin; it does not measure kernel
latency or demonstrate a physical deadline. The prior mandatory-factory tests
remain the separate proof of distinct readback and fresh handoff samples.

## Ownership qualification correction

The first PTY run exposed an overstatement in the native resource documentation:
this macOS PTY driver admits an additional raw descriptor after successful
TIOCEXCL under the unprivileged host account. The fixture checks both possible
kernel behaviors: an open rejected with EBUSY, or an admitted descriptor whose
nonwaiting exclusive flock is rejected with EWOULDBLOCK. No candidate descriptor
configures or writes the terminal. Cooperating-owner exclusion is checked at each
startup step and after the native owner handoff.

The resource documentation now states that kernel terminal exclusivity is
requested and driver/privilege dependent. This does not weaken the cooperating
owner lock or add an escape API. It removes an unsupported claim. Deployment
access rights, actual installed-driver validation, protection against previously
opened/privileged descriptors and the actuator process's sole-writer arrangement
remain necessary. PTY evidence does not certify arbitrary terminal drivers.

## Dependencies and boundaries

`cargo add` enabled the existing hardware dev-dependency's `xl330-serial` feature
and added `rustix =1.1.4` as a Linux/macOS-only worker dev-dependency, requesting
only std/fs/termios/pty. This reuses the already pinned, reviewed native syscall
backend and lockfile version. It provides kernel PTY fixture operations; it adds
no production transport, timed readiness poll or vendor SDK. No version was
upgraded. Worker normal dependencies remain core/onnx/platform/protocol/runtime/sim;
hardware remains test-only. Existing machine-readable metadata already permits
that test edge. Hardware production still depends inward on core and the reviewed
optional native backend. Core/runtime gain no external dependency.

Feature unification now includes hardware's native serial tests in default
all-target workspace tests. This changes the test count, not worker production
assembly or supported command-line modes. The ordinary fixture file is inside
the existing tests/fixtures directory and the approved single-joint native owner
boundary. No crate, directory, domain interface, wire schema or Agent API changed.
No unsafe Rust or physical-device operation was introduced.

## Remaining product requirements

This qualifies software composition and synthetic response behavior on macOS
kernel PTYs. Successful startup is torque-off inspection; the fixture's subsequent
execution samples model the domain contract independently. No torque-on path,
physical readiness, real sensor acquisition lineage or response causality is
inferred. Trusted torque-on commissioning, production worker assembly/scheduling,
Linux kernel execution, actual-drive fault acceptance and independent hardware
watchdog behavior remain open. The Docker execution/cleanup limitation in the
Linux source audit remained unchanged on this turn's bounded recheck.

The complete product vision remains in progress.

## Final qualification

Formatting, all-target workspace compilation and all-target workspace Clippy
with warnings denied passed. Final hardware native-feature rustdoc also passed
with warnings denied. Architecture metadata passed for all 12 portable/excluded
native crates. All four dependency gates passed with
`cargo deny --offline --all-features check advisories bans licenses sources`.
The existing scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-01; no warning, expectation or exception was loosened.
The previously recorded cached advisory database/online-fetch limitation remains.

Full all-target workspace tests selected qualified ONNX Runtime 1.23.2 through
both `KINETRA_ONNXRUNTIME_LIBRARY` and `ORT_DYLIB_PATH` and completed with exit
status zero: 1,321 tests across 31 groups, zero failures, ignored tests or native
skips. Hardware library: 169; read-only probe: 7; joint native composition: 7;
supervised process integration: 39 (8.55 s). Log:
`/tmp/kinetra-joint-public-serial-workspace.log`.

The increase from the previous 1,303 default-workspace total comprises three new
serial composition tests and 15 existing native-feature hardware tests now
activated by feature unification. It is not 18 newly authored cases. Final
targeted composition tests after the shared-helper extraction also completed
with exit status zero: seven passed, zero failures/ignored. That run overlaps
the workspace suite. Log:
`/tmp/kinetra-joint-public-serial-final-targeted.log`.

Linux arm64 worker all-target source qualification passed via
`cargo clippy --offline --locked -p kinetra-worker --all-targets
--target aarch64-unknown-linux-gnu -- -D warnings`, covering the new PTY fixture
and native-feature hardware dependency. It completed with exit status zero and
is compilation evidence only. Log:
`/tmp/kinetra-joint-public-serial-linux-clippy.log`.
Other logs: `/tmp/kinetra-joint-public-serial-clippy.log`,
`/tmp/kinetra-joint-public-serial-doc.log` and
`/tmp/kinetra-joint-public-serial-dependencies.log`.

The first targeted attempt correctly failed on the unsupported blanket PTY
open-exclusion assumption. The corrected test verifies kernel EBUSY or actual
nonwaiting cooperating-lock rejection, with no weakening of that ownership
requirement. A Clippy function-length rejection was resolved by extracting the
ordered readback helper; no lint suppression was added. Final checks above cover
the corrected fixture and documentation.
