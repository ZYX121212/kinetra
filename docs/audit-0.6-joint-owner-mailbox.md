# 0.6 joint owner reserved Stop storage audit

`JointOwnerMailbox` supplies owner-side fixed admission and completion storage
inside the approved hardware joint module. It has two request slots, two
completion slots, and one active owner-custody record. It performs no allocation,
locking, waits or device I/O. It is not a cross-thread channel or a complete
`JointDevice`; control/owner exchange and serial-owner assembly remain open.

## Admission and completion contract

Every admission retains the unique permit, typed command evidence and effective
physical handoff cutoff. Device scope, command-window coherence, actual monotonic
admission time and half-open deadline are checked before acceptance. At most one
ordinary request is accepted. A separate Stop lane stays available while ordinary
work or its completion occupies ordinary storage. Outstanding action identities
cannot be duplicated across queued, active or retained completion records.
Global uniqueness after completion retirement remains the issuer's responsibility.

Stop admission suppresses queued motion and stores exactly one Superseded result
at the actual suppression sample. It establishes a Stop watermark; velocity
tokens authorized at or before that sample cannot restart motion. Motion already
taken by the owner is not retroactively erased. Stop waits for that request's
completion, then receives transfer priority independently of ordinary completion
backpressure. Each lane remains occupied until its accepted work completes and
its result is polled; no result is silently overwritten to admit more work.

Taking a request transfers unique custody, not physical dispatch authorization.
The executor must consume the token at actual handoff and recheck the retained
cutoff. Queued expiry produces an exact Expired completion without transferring
that token to a writer. Selection examines at most the two slots. Clock-domain
or regression rejection retains work and cannot fabricate a completion time.

An active request accepts only its exact action result. ACK device, execution,
intent, physical dispatch window and acknowledgement/detection time must agree
with the active request and actual completion sample. Fabricated supersession
for a taken request is rejected. Invalid completion leaves custody intact, and
accepted completion is returned once. ACK proves register acceptance only;
physical stopping must still be independently observed and verified.

## Assembly obligations

The queue intentionally has no device handle. The native owner owns all bus
traffic, independently commissioned feedback/limits and watchdog/session policy.
An uncertain native transport cannot be reused merely because this storage can
return the next Stop token; response-causality isolation and physical fail-stop
containment are still required. Dropping a taken token does not silently clear
its active record or let another request bypass its completion responsibility.
An unavailable clock cannot manufacture failure evidence; owner failure must
remain observable through the existing fault/uncertainty path.

A dedicated owner/channel integration, control-session loss handling, serial
commissioning/startup transitions, independent watchdog validation and real-drive
fault/stopping tests remain open. These types do not claim hard real-time behavior
or physical-device readiness.

## Behavioral verification

Seven tests cover ordinary-slot saturation with reserved Stop admission,
Superseded identity/time, Stop watermark and fresh authorization, active-motion
custody preservation, independent completion capacity, queued half-open expiry,
wrong/future/backdated/mismatched ACK and failure rejection, clock-fault retention,
and outstanding duplicate identities. A native nonblocking Unix kernel stream
test connects the reserved Stop token to the actual I/O executor, exact zero
Goal Velocity packet, device status ACK and mailbox completion slots. Its clock
is a deterministic test fixture; it does not qualify hardware or syscall latency.

Final qualification passed:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --all-targets -- --nocapture`: 1,203 passed across
  30 groups, zero failures or ignored tests. Hardware library: 58 passed;
  Unix read-only probe: 7 passed; supervised process integration: 39 passed.
- Architecture metadata: all 12 crates passed; no dependency changes.

Both native ONNX runtime environment variables selected the qualified 1.23.2
library; no native tests were skipped. Full output is retained at
`/tmp/kinetra-joint-mailbox-final.log`. This is software qualification; no
physical serial device was opened or commanded.
