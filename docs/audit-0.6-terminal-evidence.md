# Executable terminal evidence qualification

## Root causes and corrected boundary

The initial Episode export probes found two independent transport problems:

- An unreachable 1 m target reaches the runtime's policy deadline and executes
  its local controlled stop, but `DeadlineExceeded` had no protocol event
  mapping. Egress failed while encoding the otherwise retained runtime trace.
- A 100 m target is **clamped**, not rejected, by workspace intent safety.
  `IntentClamped` also had no mapping, causing an earlier egress failure.
- After adding those mappings, the parent's terminal validator still admitted
  only supported cancellation streams. It rejected the complete deadline trace
  as `EvidenceInterrupted`. Local stopping and parent evidence acceptance are
  separate contracts; neither can be inferred from the other.

Private control protocol **1.3** now carries deadline, intent clamp/reject,
command clamp/reject/interrupt, resource lease expiry, emergency-stop latch,
and authority rejection events. The exact-match frame header rejects older
live peers before invocation. Resource quantities remain `u64`; no existing
field tags, message kinds, archive envelope, or public Agent schema changed.
The new control schema SHA-256 is
`002ba643533b834f864665d9406a39c50ebdd167e8a366e1283b63e4f35fba88`.
The four committed DTOs are verified with the existing pinned generator.

Mappings retain typed identifiers, stage/reason, safety findings, timestamps,
and resource generation. Decoding rejects absent fields, unknown enums,
zero resource generation, mixed clocks, and backwards fault timestamps.
Equality at a policy deadline is valid; stage-specific causal rules still
belong to runtime replay, not to an individual-event decoder.

The parent's newly supported terminal profile is deliberately narrow:
motion Skill admission, optional intent clamp, coherent ordinary control
cycles, a policy deadline tied to the proposed deadline, one controlled-stop
fallback, its command/permit/dispatch/acknowledgement/observation evidence,
verified stationary outcome, and an exact matching terminal receipt. It checks
permit use counts, state lineage, action/device identity, dispatch validity,
fallback cause, observation, and final evidence. Cancellation validation is
still independently gated by the caller/shutdown request. Unsupported terminal
shapes remain fail-closed. Platform does not gain a runtime dependency or pretend
to implement the general replay machine; offline inspection still runs that
machine independently.

## Admission handoff

Worker admission now returns a private typed `MotionStart` outcome: active
control or retained termination. The latter does not create an actuator-owning
control loop and no longer discards already-recorded events through `advanced`.
Its bounded evidence handoff waits until invocation acceptance is visible, and
drain waits for retention acknowledgement. Parent loss discards a pending
non-actuating admission outcome without waiting. Active execution retains its
existing local stop behavior. The native worker shares this implementation.

This qualifies **worker-side admission retention and handoff**, not every
early-admission terminal shape in the parent's public session API. For example,
an expired initial session lease produces a seven-event permit-stage failure;
the current parent profile does not yet accept that shape as evidence-complete.
It remains an explicit next qualification rather than silently weakening the
active-execution evidence validator.

Update: the [admission evidence qualification](audit-0.6-admission-evidence.md)
now closes this expired-initial-lease gap with an explicit cause event under
private protocol 1.4. The former seven-event trace is now eight events. Other
terminal shapes remain separately qualified rather than implicitly accepted.

## Executed checks

The actual supervisor commands below both exported 63-event archives, reported
`Failed { stage: Policy, reason: DeadlineExceeded, .. }`, and reaped the worker
with `exit=Clean`. Both commands intentionally exited with status **2**: a safe
stop is not successful completion of the requested move.

```bash
target/debug/kinetra-supervisor target/debug/kinetra-worker \
  deterministic-sim-worker 1 --archive /absolute/new/deadline.pb
target/debug/kinetra-supervisor target/debug/kinetra-worker \
  deterministic-sim-worker 100 --archive /absolute/new/clamped.pb
target/debug/examples/episode_archive /absolute/new/deadline.pb
target/debug/examples/episode_archive /absolute/new/clamped.pb
```

Independent inspector processes returned `replay=Terminal model_selections=0`.
The 100 m trace retained `IntentClamped` at sequence 5. Both traces retained
`DeadlineExceeded`, stop dispatch/acknowledgement, stationary observation,
`FallbackVerified`, and `Terminal`. No model deployment history was invented.

The hex fixture in `kinetra-platform/src/process/deadline_fixture.hex` is the
first command's complete sealed archive captured on 2026-09-07 and encoded with
`xxd -p -c 64`. It contains test-generated process identifiers, not credentials.
It allows deterministic parent-validator adversarial tests without adding a
simulator/runtime dependency to platform. Tests delete each non-heartbeat event
and renumber the remainder, then mutate deadline, trigger, permit use count,
device, stationary observation, and verification. Each mutation must be rejected.
Cross-process tests separately create and replay fresh deadline/clamp archives.

Additional tests cover all nine new event variants (including all authority
reasons), malformed fields, deadline equality, maximum resource generation,
worker admission retention, acceptance/retention gating, and parent loss.

Final portable verification passed: formatting, all-target `cargo check`,
Clippy with warnings denied, and all-target workspace tests (702 reported
passing cases; four optional native ONNX cases return early without the runtime
library). The pinned generator, 11-crate architecture metadata, offline
dependency audit, warning-free API docs, and runtime compile-fail doctest also
passed. Rust 1.85.0 compilation and the excluded MuJoCo shared-worker Clippy
check pass; `DOCS_RS=1` makes the latter compilation evidence only.

## Engineering and remaining scope

No crate, dependency edge, actuator API, or control-path I/O was added. Large
event DTOs remain explicitly mapped in the existing protocol boundary. The
existing process-validation and worker-loop files exceed 1,000 lines and were
reviewed for responsibility: this slice stays within their existing boundary,
extracts the pre-deadline cycle check, and adds colocated behavioral tests. A
larger module reorganization remains subject to the architecture approval gate;
no new architectural module or crate was introduced merely to move line counts.

This qualification does not prove arbitrary worker fault acceptance, physical
stream crash recovery, real model bootstrap, native inference/simulation,
hardware safety, or hard real-time timing. The full product vision remains open.
