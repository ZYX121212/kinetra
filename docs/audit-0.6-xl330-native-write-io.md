# 0.6 XL330 owned native I/O progression audit

This implementation extends the approved hardware vendor-owner boundary with
`Xl330WriteIo<T>`. It takes custody of a transport and a pristine unique permitted
write transaction, exposes no raw handle or byte slices, and returns one causal
register-acceptance ACK. It is not yet a complete `JointDevice`, actuator process,
serial commissioning routine or physical qualification.

## Bounded execution and fault isolation

Each poll performs at most one native write or read and two actual local clock
samples. It never loops for a complete response, flushes, drains, reconnects or
resends a failed write. The receive buffer is fixed at 128 bytes. Write progress
uses the existing fixed 16-byte velocity packet, token and retained cutoff.
The first pre-write sample consumes the unique dispatch authorization; positive
actual transferred counts are retained before the fallible post-return clock
query. A clock query failure cannot erase that known prefix or generate an ACK.
Foreign, regressed and expired post-write samples also preserve known progress.

Write errors, including WouldBlock and Interrupted, permanently close the
transaction. Read WouldBlock remains pending only inside the original anchored
ACK deadline. EOF, other read errors, malformed/error status, invalid sequence
and time failure close permanently. Later polls return Closed without sampling
or accessing the transport. The executor retains a fixed immutable first-fault
classification, known byte count and last verified time anchor; the first failing
call returns the original typed clock/native/transaction source. Native errors
can leave more physical effects than the known prefix indicates.

Transport ownership is retained until executor drop; a failed executor cannot
be reused to continue another transaction. A successful executor also emits
exactly one ACK and cannot be polled again. Generic drop is not a physical stop.

## Contract limits

The supplied transport must be independently configured and qualified
nonblocking, exclusively owned inside the actuator process, and mapped to the
commissioned device. Standard Read/Write traits cannot prove these properties.
A blocking implementation remains blocking. This executor belongs on a dedicated
I/O owner; control submission must not call it synchronously or await serial
responses. No native dependency, vendor SDK, unsafe code or outward hardware
crate dependency was introduced.

Read-only preflight, independent feedback guarding and write transaction rules
continue to apply. Response causality remains an owner commissioning obligation:
Protocol 2.0 status does not echo an action sequence or register address. ACK is
register acceptance, not stationary outcome. Queued ordinary/reserved Stop
storage, control-session liveness, complete serial-owner assembly, commissioned
startup transitions, watchdog containment and actual-drive stopping/fault tests
remain required before real hardware execution readiness.

## Verification

Seven behavioral tests cover:

- Real nonblocking Unix kernel stream with six partial writes, pending read,
  fragmented status, exact packet bytes, dispatch/ACK identity, one-shot
  completion and native closure on drop.
- Post-write clock query failure with preserved five-byte prefix and no further
  I/O/clock access; foreign/regressed/expired post-return samples preserve it too.
- Write WouldBlock/Interrupted/BrokenPipe, zero and oversized counts close without
  resending. Read WouldBlock cannot extend the ACK deadline.
- EOF, native read errors, bad CRC and late post-read sample cannot acknowledge.
- Previously used transaction cannot be adopted; an expired first handoff
  performs no write.

A Unix kernel stream checks real syscall progression, not serial baud control,
half-duplex bus turnaround, USB latency or device behavior. Existing PTY tests
continue to qualify the separate read-only serial probe.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,196 passed across
  30 groups, zero failures or ignored tests. Hardware library: 51 passed;
  read-only Unix probe: 7 passed; supervised process integration: 39 passed.
- Architecture metadata: 12 crates passed; no dependency changes.

Both native ONNX runtime environment variables selected the qualified 1.23.2
library. No native tests were skipped. Full output is retained at
`/tmp/kinetra-xl330-native-io-final.log`. This is software and kernel-stream
qualification; no physical serial drive was opened or commanded.
