# 0.6 XL330 permitted velocity transaction audit

This slice implements a fixed-storage vendor transaction inside the approved
single-joint hardware boundary. It does not implement a native actuator owner or
qualify a physical drive. The Unix inspection example remains read-only.

## Authorization and bounded work

`Xl330WriteTransaction` owns one non-cloneable `PermittedAction<JointAction>`.
Construction checks its device scope and retained command/cutoff evidence.
The first byte offer consumes the unique dispatch authorization at the caller's
immediate pre-write monotonic sample. The transaction exposes only a fixed
16-byte Goal Velocity WRITE packet; there is no arbitrary register or torque
writer. Each offered suffix requires a positive actual transferred count before
another offer. Invalid ordering, zero progress, transport failure, time failure
or deadline expiry permanently closes the transaction.

Velocity is checked against independent physical and commissioned native limits.
At most eleven comparisons round magnitude toward zero, without float-to-integer
casts or saturation. A nonzero request below one vendor quantum is rejected;
`JointAction::Stop` explicitly encodes zero Goal Velocity. Software Stop is not
torque-off or evidence of a mechanically stopped joint.

The packet and response storage are fixed. Successful write progress permits at
most sixteen offers. CRC and status framing reuse the bounded Protocol 2.0
codec. The response must contain the exact device ID, empty parameter payload,
successful status and valid framing/CRC. Trailing bytes and device alerts fail
closed. The ACK window begins at the first offer and never extends with progress
or fragments. All write progress must also finish before the retained write
cutoff. A full write completed within that cutoff can receive its ACK later,
provided the independent ACK deadline remains live.

## Physical uncertainty and owner obligations

A post-return clock rejection cannot undo bytes already transferred. Therefore
`record_write` retains the actual reported prefix before checking that sample.
The immutable first fault and last verified clock anchor remain available; no
fault timestamp, rollback or ACK is invented. Native errors may have transferred
more bytes than the reported prefix. A completed transaction emits one ACK with
the original execution, intent, action and first-handoff identities. This proves
register acceptance only, not measured stopping or action outcome.

The qualified native owner must enforce current commissioning, sole bus custody,
session liveness, independent feedback safety and reserved Stop capacity. It must
pass the guard's shortened cutoff, sample immediately before each kernel write,
use each offered slice once, and report the actual count or abort. A borrowed
slice can still be copied or reused by an incorrect caller; this codec does not
certify syscall timing, exclusive native ownership or hardware behavior.

Protocol 2.0 status packets echo neither the written address nor a transaction
sequence. Matching ID, payload length and CRC cannot prove freshness. Native
owner assembly must qualify response causality and isolate an uncertain bus
session before further dispatch. No automatic retry, reconnect or recovery is
provided here. Actuator-owning worker integration, bounded ordinary/reserved
queues, watchdog containment, startup transitions and physical fault testing
remain open.

## Behavioral qualification

Eight transaction tests cover signed/Stop golden packets, all 4,095 native signed
values, conservative quantization and sub-quantum rejection, partial progress,
foreign/regressed/late samples, duplicate offers, native abort, half-open write
and ACK windows, fragmented ACKs, corrupted/mismatched/error/extra status,
identity and permit-window rejection, and one-shot causal acknowledgement.
Shared CRC is additionally checked against the vendor's independent published
WRITE fixture. Existing read request/status and kernel PTY preflight tests
continue to exercise the shared reader.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,189 passed across
  30 groups, zero failures or ignored tests; hardware library 44, Unix read-only
  probe 7, supervised process integration 39.
- Architecture metadata validation: 12 crates, no dependency changes.

Both native ONNX runtime environment variables pointed to the qualified 1.23.2
library; no native-runtime tests were skipped. Full test output is retained in
`/tmp/kinetra-xl330-write-final.log`. This is software qualification, not a
physical-drive or hard-real-time claim.

## Primary vendor sources

- [ROBOTIS Protocol 2.0](https://emanual.robotis.com/docs/en/dxl/protocol2/):
  WRITE layout, CRC, byte stuffing, empty successful status and published packets.
- [ROBOTIS XL330-M288](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/):
  Goal Velocity address 104, signed four-byte representation, 0.229 rpm units,
  Velocity Limit and velocity-mode behavior.
