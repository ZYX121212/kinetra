# Deferred observation archive checkpoint — 2026-10-03

The preceding goal turn made progress: it qualified the complete watchdog Stop
profile and captured two macOS stress failures. The original 27-section Physical
AI vision remains the persistent objective; this checkpoint does not redefine
success around passing simulation tests.

## Preserve acquisition time through delayed arrival

The existing parent process predicate can accept a device observation delivered
after a heartbeat while retaining its original acquisition timestamp and exact
ACK join. Sealed and incremental archives previously permitted deferred evidence
only in joint traces. A parent-accepted ordinary motion could consequently fail
its offline envelope with EpisodeArchive Time.

Current version-2 sealed archives and version-4 incremental streams now permit
delayed Observed events in ordinary motion. Recording time must still increase,
clock mismatches still fail, and the original event/evidence timestamps remain
unchanged. Subsequent ordinary evidence is checked against the maximum previous
evidence time, so a delayed observation cannot lower the high-water mark and
hide a later time regression. Existing joint-specific deferral rules retain their
previous behavior. Sealed archive version 1 preserves its strict historical time
checks. The read-only version-3 stream recovery retains its previous rules and
does not acquire the new ordinary observation allowance.

These are structural envelopes, not proof of physical causality or authenticity.
Runtime causal replay and the parent profile must still join the observation to
its exact dispatch/ACK and validate physical outcomes. No authority, device access,
wire/schema version, dependency, crate or module boundary changes. The private
time helper stays in the existing archive boundary and runs outside control on
already bounded histories; it performs no blocking I/O or control-path work.

Two new behavioral tests cover sealed encode/reopen and incremental append/seal/
recover. Both preserve the exact original observation and reject subsequent
ordinary evidence below the retained high-water mark. The sealed test also
rejects observation clock substitution and the same delayed sequence rewrapped
as legacy version 1. Existing legacy and joint tests remain part of full gates.
The process failure assertion now retains up to all 64 bounded event payloads
instead of only four, so another rejection can expose its complete prefix.

## Rejected candidate repair

A candidate automatic recording-pressure guard was evaluated against a controlled
deadline-stop test. After correcting its timing setup, the same test passed with
the original guard restored. It therefore did not prove the candidate was needed
or that it explained the captured Profile rejection. The candidate guard and test
were removed before final qualification. The earlier commentary calling this a
confirmed cause was premature; this audit explicitly retracts that interpretation.
The ablation evidence remains at /tmp/kinetra-stop-reserve-ablation.log. No
acceptance relaxation or speculative control repair remains from that experiment.

## Qualification

Current-source macOS fmt, workspace/all-targets check, Clippy with warnings denied,
full tests, pinned generation and metadata passed. Linux locked/offline full check
and tests passed. Each platform passed 1,527 distinct tests in 37 groups, zero
ignored, with native ONNX enabled. Committed DTOs remain compiler-identical;
architecture metadata validates 12 crates. Native visual Agent (12) and vision
(11) suites passed on Linux. The independent native bootstrap produced 47 events,
Verified, stationary simulation feedback, Clean exit and a reaped child.

Both macOS and Linux additionally passed 20 repetitions of the 39-test supervised
process suite. macOS logs remain at /tmp/kinetra-deferred-observation-mac-stress-*.
These passing rounds do not close the still-causally-unresolved Profile rejection.
The manifest covers 510 current source/schema/model/training inputs and its final
independent comparison matches. The exact owned Linux qualification container was
stopped, removed and independently confirmed absent. Qualification logs remain at
/tmp/kinetra-deferred-qualified-*. Source did not change during the final gates.

## Remaining work

The captured macOS Profile/RecordingDegraded refusal is still causally unresolved.
A bounded set of passing repetitions does not prove its root cause is repaired.
The earlier native cleanup finding likewise remains open without causal evidence.
This change fixes and behaviorally qualifies the archive's ordinary deferred-
observation limitation; the original failed run was not preserved as a complete
source archive, so no claim is made that its exact trace has been replayed.

Engineering estimate remains approximately 62%. Independent calibration acceptance
history, retained raw-image handle archives and inference reruns, actual camera/
field calibration, physical bench/device safety, production IPC, SDK/deployment
and the complete original vision remain open. Software/simulation qualification
is not certified physical safety or a hard real-time claim. Goal active.
