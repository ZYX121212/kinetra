# Terminal rejection diagnostics checkpoint — 2026-10-03

The complete original Physical AI vision remains the persistent objective. The
previous goal turn added a local complete-history recording reserve, qualified
its bounded stationary Stop and parent failure joins, and fixed concurrent test
archive naming. It retained an occasional macOS clamped-motion terminal rejection
and an older native cleanup failure as unresolved findings.

## Observable rejected claims

A non-success simulator motion receipt formerly returned EvidenceInterrupted
when its complete profile failed. The invocation error now contains a documented,
typed TerminalEvidenceRejection with the first failed preflight stage and exact
claimed ExecutionTermination. Named stages distinguish stream/clock/identity
ordering, semantic identity/target, admission, watchdog renewal history, expired
admission, and remaining complete-profile joins. Profile is a diagnostic category,
not a precise root-cause determination or a new accepted terminal kind.

A rejected claim is explicitly untrusted. It is neither a physical outcome nor
a live authority and contains no device/actuator handle. The existing cancellation,
deadline, RecordingDegraded and expired-admission acceptance predicates remain
unchanged. This change does not accept new terminal paths or weaken safety joins.
Unqualified watchdog expiry or other unsupported failure profiles can still be
rejected; diagnosing them does not establish profile qualification.

The error has a standard Error::source chain. Its bounded claim is boxed once on
parent-side failure reporting so large termination enums do not inflate every
invocation Result. Classification examines at most the already bounded 64 retained
events. This executes outside control ownership, performs no I/O/logging, and
never waits for model, recorder, another service, or physical hardware.

The public API change is a new InvocationError::TerminalEvidenceRejected variant
for rejected non-success simulator motion receipts. Callers that classified these
as EvidenceInterrupted should handle the new variant as rejected, untrusted
evidence. EvidenceInterrupted remains for the existing gripper profile. Protocol
schemas, descriptor hash and wire compatibility are unchanged.

## Behavioral evidence

The regression starts from the existing captured sealed deadline trace and uses
the actual parent receipt accumulator. The complete receipt remains accepted.
Empty history gives Stream, target substitution gives Semantic, a missing terminal
predecessor gives Profile, and a substituted watchdog session gives Watchdog.
Every rejected case returns an error with the original untrusted claimed terminal,
never an accepted receipt, and preserves the standard error source.

No new crate, module boundary, transport/native dependency, global mutable state,
unsafe Rust, device command or deployment is introduced. The additions stay in the
existing process validation boundary. The large existing validation file mixes
its complete profiles with tests; no unrelated module restructuring is undertaken.

## Qualification

Current-source macOS formatting, full workspace/all-targets check, Clippy with
warnings denied, full tests, pinned protocol generation and architecture metadata
checks passed. Linux locked/offline full workspace/all-targets check and tests
passed with native ONNX enabled. Each platform passed **1,524 tests in 37 groups,
zero ignored**. Four generated DTOs remain compiler-identical; metadata validates
12 crates. No dependency direction or protocol shape/version changed.

Linux separately passed 12 native visual Agent tests and 11 native vision tests.
The independent native bootstrap/archive regression reported 48 events, Verified,
stationary simulation feedback, Clean exit and a reaped child. A new manifest
covers 510 source/schema/model/training inputs; an independent final hash check
matches the current source. The exact owned Linux qualification container was
stopped, removed and independently confirmed absent. All started driver handles
reached terminal status. No temporary library printing remains.

On this same final source, macOS and Linux each passed all 39 process tests in
20 repetitions with native ONNX enabled. These are repeated behavior checks, not
additional distinct requirements or proof of all possible scheduler interleavings.
The intermittent terminal refusal and older native cleanup failure did not recur;
their causes therefore remain unresolved. They are not closed by passing reruns,
and no cross-clock watchdog/failure profile is approved by this diagnostic change.

Final logs are /tmp/kinetra-terminal-diagnostic-qualified-final-*.log and
/tmp/kinetra-terminal-diagnostic-qualified-linux-*.log. The manifest is
/tmp/kinetra-terminal-diagnostic-qualified-linux-source-manifest.json; repetition
logs use terminal-diagnostic-qualified-mac-stress-* and
terminal-diagnostic-qualified-linux-stress-*. Original failure logs and historical
qualification checkpoints remain preserved.

Overall engineering estimate remains approximately 62%; real camera/calibration/
hardware, production transport/SDK/deployment and all remaining original scope
stay open. The full original persistent goal remains active.
