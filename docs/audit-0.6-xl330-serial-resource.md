# 0.6 XL330 sole native serial resource audit

The original public `Xl330OwnerIo::open_serial` entry described below has been
superseded by the mandatory `Xl330SerialStartup::open` boundary; see
[mandatory startup audit](audit-0.6-xl330-mandatory-startup.md). Direct serial owner
acquisition is now crate-private and the resource implementation remains unchanged.

Later [public serial/runtime composition](audit-0.6-joint-public-serial-spine.md)
qualifies the exclusivity wording: macOS PTYs can admit additional raw opens
despite a successful TIOCEXCL request. Cooperating-owner flock rejection is
verified separately; deployment access rights and actual-driver qualification
remain necessary.

The hardware crate now supplies an optional `xl330-serial` feature on Linux and
macOS. `Xl330OwnerIo::open_serial` validates the exact owner/device identity and
positive ACK window before attempting an open. It owns the terminal descriptor
privately through command, feedback and Stop transitions. The public resource
type has no public constructor, descriptor conversion, clone, or handle-returning
operation. Agent, Skill, Model and runtime APIs acquire no device handle.

## Dependency and implementation review

The approved single-joint proposal places vendor serial ownership inside the
existing hardware boundary. No crate, directory, new domain boundary, wire schema
or Kinetra dependency edge is introduced. `rustix =1.1.4`, already reviewed and
locked for Unix commissioning tests, was added with `cargo add` as a target-scoped
optional normal dependency with only std/fs/termios requested. PTY remains a test
feature; `serial2 =0.2.38` remains dev-only. Normal hardware dependencies with the
feature enabled are core and rustix; core/runtime gain no native dependency.

The pinned source review found serial2's Unix read/write invokes timed `poll`
before the kernel operation. That startup probe behavior is unsuitable for the
native execution step. The new transport calls rustix read/write directly once,
without readiness polling, loops, retries, waiting, allocation, flushing, draining
or a second syscall. Partial counts and original OS errors are preserved. The
owner's existing finite deadlines, pre/post custody gates and failure settlement
remain responsible for progression. No application unsafe Rust was added.

Opening uses RDWR/NOCTTY/NONBLOCK/CLOEXEC, a nonwaiting advisory exclusive lock,
then terminal exclusivity before configuration. Settings clear all inherited
translation, local and flow-control bits, including unnamed BSD modem flow bits;
the fixed preset is CS8/CREAD/CLOCAL, VMIN=1, VTIME=0, and the profile's exact
commissioned baud. Immediate termios application never drains or discards input.
Readback checks both rates, all mode bits (normalizing only baud encoding), timer
settings, nonblocking and close-on-exec flags; Linux requires the normal terminal
line discipline. Unsupported or mismatched settings fail without rate fallback.

The resource enters RAII custody immediately after successful exclusivity, so
later startup rejection clears exclusivity best-effort and closes the descriptor
and advisory lock. Drop does not send a device command or restore old settings.
`Write::flush` explicitly returns Unsupported without a terminal operation.
The typed startup error retains the operation and original OS error; mismatched
readback has its own classification. Profile baud is exposed as the original
validated installation expectation, without implying measured throughput.

## First-command response boundary

Generic owner construction still accepts independently qualified transports.
The native serial constructor additionally requires a guarded nonblocking quiet
read before its first command. Existing input is retained through configuration;
any residual bytes isolate admission before WRITE, preserving the first fault,
zero known command prefix and no authorized handoff. No old ACK is consumed as a
new command result. Subsequent command/read transitions use the same existing
quiet gates and same descriptor, retaining pending ACKs and raw read evidence.

This instantaneous empty read cannot prove absence of delayed same-size status
after a previous failed session. There is no automatic reconnect, reset, watchdog
rearm, torque enable, physical health declaration or relabeled acquisition time.
Terminal exclusivity cannot revoke earlier or privileged descriptors; deployment
access rights and cooperating-owner locks remain necessary. Opening may change
electrical modem lines through the OS driver. Startup and Drop run outside control
and async executor paths. Actual USB latency, physical baud, acquisition timing,
independent watchdog stopping and real-drive qualification remain separate gates.

## Behavioral qualification

Real kernel PTYs exercise exact raw binary bytes, empty-input WouldBlock, exclusive
second-open rejection without changing the first owner's baud, release after Drop,
failed-readback cleanup, nonterminal staged errors, exact profile rates, and
readback rejection for baud/flow/stop-bit/timer/minimum-input mutations. The native
serial owner runs WRITE/ACK -> READ -> Stop/ACK through one retained exclusive
resource; retained feedback does not block Stop. A buffered stale ACK survives
configuration and isolates the first command with zero WRITE and no handoff.
Wrong identity or zero ACK timeout is rejected before a nonexistent path is opened.

The implementation file stays within the approved vendor module. Its production
portion has one resource/configuration responsibility; the remaining bulk is
kernel behavioral fixtures. This is not a new architecture split.

Qualification passed: `cargo fmt --all -- --check`, all-target workspace check
and Clippy with warnings denied, hardware feature all-target check/Clippy, and
feature rustdoc generation. Architecture metadata passed for all 12 crates.
Default all-target workspace tests passed with both native ONNX variables pointing
to qualified 1.23.2: 1,295 passing tests across 31 groups, zero failures, ignored
tests or native skips; supervised process integration 39 tests (9.02 s). Output:
`/tmp/kinetra-xl330-serial-workspace.log`. Hardware all-target feature tests passed
162 tests across two groups (library 155, read-only probe 7), including nine new
serial tests. Output: `/tmp/kinetra-xl330-serial-feature.log`. These feature counts
overlap the default workspace suite and are not an additional 162 distinct tests.

`cargo deny --offline --all-features check advisories bans licenses sources`
passed all four gates against the cached RustSec database commit
`3461c0d8f85d084552dd999c58d97c7123a9e0fd`, dated
2026-10-01T09:31:41+02:00. Two online update attempts failed because GitHub port 443
was unreachable; the latest online advisory state remains unverified. The existing
scoped RUSTSEC-2024-0436 native-MuJoCo exception remains unchanged, checked valid
through 2026-12-31 as of 2026-10-01. No exception or warning was loosened.

Kernel evidence in this turn is from macOS PTYs. Linux source is provided but
was not built or exercised in this macOS-only target environment. Physical serial
baud, commissioning, response lineage, acquisition-time qualification, production
worker scheduling and independent-watchdog acceptance remain open. No physical
actuator has been opened or commanded.
