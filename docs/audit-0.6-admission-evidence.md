# Evidence-complete rejection before control admission

## Implemented contract

An expired initial session lease now records `AdmissionLeaseExpired` before the
permit-stage terminal receipt. The event retains the session, last trusted
receipt/heartbeat, exclusive validity boundary, lease check instant, and the
execution-clock rejection instant. Control-clock timestamps may have much larger
numeric values than execution timestamps; no cross-clock subtraction is used.

The runtime records this cause only when the initial lease check detects expiry.
It publishes no permit, activates no control loop, and sends no device command.
Recording failure still fails closed. The existing fixed-size admission batch
holds the eight-event Skill trace without changing any queue or storage bound.
Direct motion admission without a Skill prefix records the same cause event.

Private control protocol **1.4** adds one event variant (tag 44) without changing
other field numbers, message kinds, archive envelopes, or the public Agent
schema. Exact-match framing rejects older live peers. The control schema hash is
`d225db1603b822afda39030e5bae408d97af2e8a6bd5c09abccf0b4471e15623`.
Committed DTOs are produced by the existing pinned Protobuf compiler.

Decoding requires a nonempty lease interval on one clock and a check at or after
its exclusive expiry. The generation-bound parent additionally requires the
declared control and simulation clocks. Its supported expired-admission profile
is exactly:

```text
SkillInvoked -> CapabilityEvaluated -> IntentProposed -> Requested
  -> AuthorityAllowed -> IntentAllowed/IntentClamped
  -> AdmissionLeaseExpired -> Terminal
```

The session, invocation, execution, intent, principal, capability, authority
scope, original target, and cause/terminal occurrence must match their evidence.
Permit publication, dispatch, missing cause, or another termination stage cannot
be substituted into this profile. The result is a **rejected admission**, not
a verified physical stop or successful move. Prior robot motion or hardware
quiescence cannot be inferred from the absence of commands in this execution.

Runtime replay accepts the new event only after intent safety and before permit
publication; it validates lease timing and the semantic session, then requires
the matching terminal cause/time. The inspection also found and closed a
session-binding gap: `begin_skill` now rejects another session's lease before
recording any events, and replay rejects a watchdog armed for another Skill
session. Session renewal behavior and active-execution stop paths are unchanged.

## Evidence

- A real actuator-owner thread receives a deliberately stale trusted ingress
  timestamp via its existing bounded lane. The test backdates its clock origin
  rather than sleeping or changing production TTLs. It receives acceptance,
  publishes eight typed events, waits for their retention acknowledgement, and
  drains/exits cleanly with no permit publication or device dispatch. The parent
  test thread seals/reopens the archive and replays it to `Terminal`.
- Worker admission tests verify all recorded lease fields, independent clocks,
  absence of actuation, and replay rejection of a false expiry or other session.
- Parent tests encode/decode the actual boundary DTOs and retain them using the
  generation-clock checks. Wrong clock, session, lease interval/check, cause,
  missing evidence, and inserted dispatch are rejected. This parent fixture is
  explicitly synthetic, built from a captured valid semantic prefix; it is not
  claimed as another end-to-end OS process capture.
- Protocol tests prove exact-expiry acceptance and reject pre-expiry checks,
  empty validity, absent fields, zero session identity, and mixed lease clocks.
- Simulation tests prove foreign-session admission leaves an empty recorder,
  a correct lease can subsequently admit the same runtime, and a substituted
  watchdog session cannot replay. The normal motion proof remains intact.

The final workspace run reports 707 passing tests. Four optional native ONNX
cases return early without the runtime library; these are not native execution
proofs. Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API docs, the runtime compile-fail doctest, pinned DTO
generation, 11-crate dependency metadata, and offline dependency checks pass.
The excluded MuJoCo worker also passes Clippy with `DOCS_RS=1`; this checks shared
code compatibility, not native simulator execution or hardware safety.

## Remaining scope

This closes the previously documented expired-initial-lease evidence gap. It
does not make every possible admission failure or active terminal shape a
supported public process profile. Authority denial, unavailable capability,
state rejection, and other failures retain their own domain contracts and must
be qualified explicitly when exposed by an executable profile.

There are no new dependencies, crates, module boundaries, unbounded queues,
control-path I/O, or actuator handles. Existing validation/worker files remain
large but stay within their approved responsibilities; broader structural
reorganization is still an architecture approval item. Real model bootstrap,
heterogeneous deployment, physical streaming recovery, hardware qualification,
and the rest of the full product vision remain open.
