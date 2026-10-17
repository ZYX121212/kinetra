# 0.6 XL330 retained operational-read qualification

The [operational codec](audit-0.6-xl330-operational-codec.md) is now reachable
through `Xl330OwnerIo::begin_operational_status`. It reserves exactly READ(64, 35)
inside the existing sole native owner. It shares the same fixed read transaction
slot, bounded framing, quiet check, actual pre/post-operation owner gates and
first-offer response deadline as joint feedback. Reserving performs no native
operation; a poll performs at most one native read/write. No transport handle,
thread, timer, automatic retry, drain, reconnect or reset is introduced.

One fixed `Xl330OperationalEvidence` slot retains the caller's causal event,
device, exclusive session, actual authorized first request-byte offer, complete
local reception sample and decoded vendor status. Offer and reception remain
distinct; neither is relabeled as acquisition time. Taking evidence is passive
and one-shot. The slot cannot publish State/Healthy, qualify encoder/source,
enable torque or prove atomic sampling with a separate joint read. A valid
reported fault such as watchdog Tripped is evidence for independent qualification,
not automatically a hardware-health certificate or a command result.

Operational/joint reservations reject busy custody and unconsumed evidence before
clock/native activity. Invalid finite bounds are rejected before resource
transfer. Queued commands/Stop overtake an unsent reservation, including after
its quiet check but before any request-byte offer; command execution requires a
new quiet check. After any request offer the bounded frame must finish or fail.
Retained evidence does not obstruct commands/Stop, and the feedback release grid
cannot overwrite it or release another read while it is retained. A later
explicit joint read uses the same resource and a separate causal/reception record.

Protocol/native/gate failures preserve the existing immutable read fault. A
semantically invalid completed operational frame also closes native admission,
retaining its exact register rejection, original read event, actual 14-byte READ
prefix and last qualified reception anchor. Accepted custody settles through the
existing command lane with real later samples and Transport failure; no implicit
Stop, new bus bytes, reset or fabricated ACK follows. Post-read clock failure
retains the prior real anchor, and repeated polls cannot extend the original
response deadline or replace first fault evidence.

Five behavioral tests exercise retained evidence and both direct/cadenced Stop
priority, deferral before/after quiet, completed-frame semantic isolation with
accepted Stop settlement, clock-failure/original-deadline evidence, and alternating
operational/joint custody with separate timestamps. A sixth test runs both valid
and invalid operational replies on a real macOS kernel PTY through the sole public
serial factory's full seven-step startup and fresh resource handoff. It checks
fragmented reception, exact READ and Stop bytes, valid-record retention without
creating cached state/health, and invalid-frame isolation without actuator bytes.
These PTY replies and ACKs are synthetic; they do not qualify an actual drive.

The changes add ordinary files within the existing approved owner/vendor boundary.
The main owner file exceeds 500 lines but remains one custody/progression state
machine with its public progress/errors; operational decoding/record handling and
tests remain separate existing-boundary files. No dependency, crate, directory,
architecture edge, wire schema, unsafe Rust or physical-device action was added.
The [ROBOTIS manufacturer semantics](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
reviewed for the codec remain the source for register interpretation. All traffic,
including reads that can feed the vendor watchdog, requires independent cadence
and installation review. Driver exclusivity, acquisition/response lineage, trusted
torque-on commissioning, production worker assembly, Linux kernel execution and
physical independent-watchdog acceptance remain open. The full vision remains in
progress.

## Final qualification

Formatting, all-target workspace compilation and Clippy with warnings denied,
native-feature rustdoc with warnings denied, Linux arm64 worker and native-feature
hardware all-target Clippy, and architecture metadata for all 12 crates passed.
The Linux hardware check includes the native test sources, but neither Linux
source check proves kernel execution. All four dependency gates passed with
`cargo deny --offline --all-features check advisories bans licenses sources`.
The scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-02; the previously recorded cached-advisory/online-fetch
limitation is unchanged. No expectation, lint, warning or exception was loosened.

Full all-target workspace tests selected qualified ONNX Runtime 1.23.2 through
both native variables and completed with exit status zero: 1,338 tests across
31 groups, zero failures, ignored tests or native skips. Hardware library: 186;
native joint composition: 7; supervised process integration: 39 (8.99 s).
The targeted 12 operational tests passed, including after the PTY health assertion
was extracted into a fixture helper to satisfy Clippy's function-size check.
Serial-feature-disabled targeted tests separately passed all 11 applicable cases.
These targeted cases overlap the workspace suite and are not added to its count.
The six new owner tests increase the prior qualified codec suite by six.

Logs: `/tmp/kinetra-xl330-operational-owner-workspace.log`,
`/tmp/kinetra-xl330-operational-owner-targeted.log`,
`/tmp/kinetra-xl330-operational-owner-default.log`,
`/tmp/kinetra-xl330-operational-owner-check.log`,
`/tmp/kinetra-xl330-operational-owner-clippy.log`,
`/tmp/kinetra-xl330-operational-owner-linux.log`,
`/tmp/kinetra-xl330-operational-owner-linux-hardware.log`,
`/tmp/kinetra-xl330-operational-owner-doc.log` and
`/tmp/kinetra-xl330-operational-owner-dependencies.log`.
