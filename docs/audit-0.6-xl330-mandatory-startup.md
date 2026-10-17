# 0.6 XL330 mandatory public serial startup boundary audit

Later [Linux arm64 source qualification](audit-0.6-xl330-linux-target.md) closes
the target compilation, Clippy and documentation gap for that architecture.
Linux behavioral execution and physical qualification remain open.

Later [immutable startup deadline qualification](audit-0.6-xl330-startup-deadline.md)
extends the original pre-open budget through configuration, readback and final
resource handoff. Completed polls and handoff cannot renew or exceed that cutoff.

The serial factory previously returned a full execution owner, making its
seven-step preflight optional for native callers. `Xl330SerialStartup::open` is
now the sole public producer of the opaque native serial resource. Direct owner
acquisition was renamed and restricted to the existing vendor module. The resource
has no public constructor, descriptor conversion, clone, or owner handle escape.
Generic externally qualified transports retain their existing constructor contract.

## Public factory and resource transition

`Xl330SerialStartupConfig` validates the reviewed profile and positive finite
nanosecond-representable ACK, total startup and per-read windows. `open` checks
the exact owner/device identity, actual session gate, clock kind and total deadline
arithmetic before opening a terminal, then takes a fresh actual sample and reserves
mandatory preflight after serial configuration. No device bytes are sent by opening.
Every preflight native step uses the same existing bounded owner/read executor.

The startup object exposes only progression and historical readback/fault inspection.
It cannot reserve ordinary feedback, execute an actuator command, borrow a transport,
or bypass unfinished profile checks. Early `try_finish` returns Incomplete without
sampling or losing custody. Complete readback alone cannot return an owner. Each
completed poll and handoff rechecks queued work and actual control/session eligibility
through bounded nonwaiting gates. Complete startup polls never progress actuator
work. No queue lock spans native I/O; a poll performs at most one native operation.

`try_finish` moves the exact retained resource once after a fresh successful gate.
The returned `Xl330SerialStartupHandoff` records original seven-step readback and
actual serialized handoff time separately. Native owner custody and terminal
exclusivity continue through subsequent separately permitted Stop/read execution.
The consumed startup cannot be polled or handed off again.

Queued command work before or after readback, owner gate denial, or gate/clock
failure permanently isolates native admission. Later startup polls settle accepted
work through the existing timestamped failed-completion path without actuator
bytes, retry or fabricated Stop ACK. The first fault retains the original event,
device/session, completed step records and last actual gate anchor. Failure of a
later clock query cannot erase an earlier valid gate sample or invent a new date.
Gate failures after readback have separate Handoff/HandoffDenied classifications;
the current handoff has zero READ/PING prefix and preserves all historical step
prefixes in the fixed record array. Readback remains available as historical
evidence even after a rejected handoff.

## Scope and compatibility

This intentionally closes the unreleased native factory's bypass: callers of the
old public `Xl330OwnerIo::open_serial` must migrate to startup open/poll/try_finish.
Existing qualified generic owner/read/write APIs, core/runtime contracts, protocol
and Agent schemas are unchanged. Serial transport/owner behavioral fixtures still
use private acquisition to exercise those lower-level contracts independently.
No new dependency, crate, directory, architecture boundary, unsafe Rust or physical
device operation was introduced. The added ordinary implementation/test files
stay inside the previously approved native vendor owner boundary.

Successful handoff is an inspected torque-off resource for trusted subsequent
commissioning and execution assembly. It does not enable torque, publish State or
Healthy, qualify acquisition/source lineage, certify response causality, establish
hardware readiness or imply certified physical safety. Linux build/execution,
production worker assembly and actual-drive/independent-watchdog acceptance remain
separate requirements. Opening and Drop stay outside control/async executor paths.

Real macOS kernel PTY tests verify mandatory complete readback, non-destructive
early handoff rejection, no premature actuator bytes, fresh one-shot handoff time,
exclusive custody through subsequent permitted Stop/ACK and release on Drop.
They reject/settle commands queued before and after readback, deny handoff after
control loss, retain actual gate time after clock failure, and reject invalid
windows, identity and deadline overflow before device opening.

Final qualification passed: formatting; all-target workspace compilation and
Clippy with warnings denied; hardware all-target native-feature Clippy; native
feature rustdoc; and architecture metadata for all 12 crates. Default all-target
workspace tests passed with both ONNX variables selecting qualified 1.23.2:
1,303 tests across 31 groups, zero failures, ignored tests or native skips; hardware
library 154, native joint composition 4, Unix read-only probe 7, supervised process
integration 39 (8.45 s). Output:
`/tmp/kinetra-xl330-mandatory-startup-workspace.log`.

Hardware all-target `xl330-serial` tests passed 176 tests across two groups (library
169, read-only probe 7), including five new mandatory-factory kernel tests. Output:
`/tmp/kinetra-xl330-mandatory-startup-feature.log`. These tests overlap the default
suite and are not 176 additional distinct tests.

All four dependency gates passed using `cargo deny --offline --all-features check
advisories bans licenses sources`; no dependencies changed. The cached advisory
database/online-update limitation in the serial-resource audit remains unchanged.
The existing scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-01. No warning or exception was loosened.

Evidence here is from macOS PTYs. Linux/native physical timing, trusted torque-on
commissioning, sensor acquisition/source lineage, production worker assembly and
actual-drive/independent-watchdog acceptance remain open. No physical actuator was
opened or commanded. The full product vision is not claimed complete by this gate.
