# 0.6 XL330 authority-guarded native progression audit

`Xl330WriteIo::poll_guarded` couples the trusted owner's bounded control-session
check directly to each native operation. This extends the existing approved
vendor execution implementation; no crate, dependency, transport or unsafe code
was added. The unguarded `poll` remains a primitive for isolated executor use;
production owner assembly must use the guarded path with the exact active
request/session. Neither callback nor a permissive gate can establish hardware
commissioning or certified timing.

## Execution behavior

Before each write/read the executor samples the actual local clock, validates
coherence against the retained anchor and invokes the authority callback. Denial
or a typed callback error closes permanently before touching the transport.
Before-write denial cannot consume the dispatch token or report transmitted bytes.
The first qualified sample remains available as a clock anchor.

Positive write progress is retained before the fallible post-return clock query.
Coherence and retained write/ACK deadlines are checked, then the authority gate
checks the actual post-return sample. If session validity ended while the native
operation ran, the executor retains that prefix and anchor and prohibits further
bus work. It does not erase physical effects or generate a Stop receipt.

For status reads the post-return sample is checked and authority evaluated before
constructing a causal ACK. A denied read remains physical uncertainty even if
status bytes arrived; it cannot return success or retry the bus. This conservative
behavior does not assert that the device rejected a previously dispatched write.
`WouldBlock` read progress uses the same original deadlines and gate, never lease
renewal or deadline extension. Native errors retain the existing first fault;
no retry/drain/reconnect path was introduced.

Each call still performs at most one native operation, two clock queries and two
bounded gate calls. The callback must perform only trusted fixed local checks,
without device/network I/O, allocation or waits. Once completed or faulted, later
calls invoke neither native transport, clock nor authority callbacks. Original
typed gate failures remain available through `Xl330IoError::Authority`; explicit
denial uses `AuthorityLost`. Both classify the first native fault as authority
loss, rather than incorrectly labelling policy denial as clock sampling failure.

## Verification and limits

Five new behavioral tests cover denial/source failure before write with zero bus
operations; denial after partial write with preserved count/time; denial before
and after ACK read without success; direct mailbox-session expiry during native
progress without manually calling abort; and successful exact one-shot ACK with
no callback after closure. The existing nonblocking Unix kernel-stream test now
uses the guarded path for partial writes, pending reads and fragmented status.
Its clock and gate are deterministic test fixtures, not hardware latency evidence.

Native owner assembly must bind the callback to its actual active ordinary or
reserved Stop lane, enforce independent feedback safety and retain failure
completion evidence. Sole serial custody, response freshness, hardware watchdog
behavior, cross-thread control exchange and real-drive commissioning/stopping
qualification remain open. Guarded library progression is not a complete native
`JointDevice` or a hard-real-time claim.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,215 passed across
  30 groups, zero failures or ignored tests. Hardware library: 70 passed;
  Unix read-only probe: 7 passed; supervised process integration: 39 passed.
- Architecture metadata: 12 crates passed, no dependency changes.

Both native ONNX runtime environment variables selected the qualified 1.23.2
library; no native tests were skipped. Full output is retained at
`/tmp/kinetra-xl330-guarded-io-final.log`. No physical device was opened or
commanded. Software/kernel-stream qualification does not establish physical
stopping, serial timing or real hardware readiness.
