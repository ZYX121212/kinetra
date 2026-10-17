# Calibration acceptance domain contract checkpoint — 2026-10-03

The preceding goal turn made verified progress on interrupted recording Stop
validation. The active objective remains the original complete 27-section Physical
AI vision. This checkpoint starts independent calibration acceptance history within
the owner-approved vision module; it does not complete that source/replay feature.

## Independent typed acceptance timeline

The core vision domain now exposes CalibrationAcceptance, CalibrationAcceptanceChange,
CalibrationInvalidationReason and CalibrationAcceptanceHistory with named errors.
Each transition retains a nonzero accepting owner source, independent owner
revision, original acceptance timestamp and either the exact immutable accepted
calibration or an explicit invalidation reason. The owner identity is separate
from the producer retained in PlanarImageCalibration. Metadata is neither proof
of authenticity/accuracy nor actuator authority.

A calibration must be fresh at its acceptance time in its original clock. The
history binds one trusted owner and retains at most 64 inline transitions, with
no allocation, eviction, I/O, model/backend/device access or global mutable state.
Owner revisions and acceptance times must strictly increase. Same-time transitions
are rejected rather than making earlier decision ordering ambiguous. Invalidation
does not erase a calibration identity's producer/version floor; reacceptance of
that identity requires the original producer, a strictly newer calibration version
and non-regressing original observation time. Different calibration identities
remain explicit independent owner transitions, not implicit version resets.

The decision-time query returns unknown before any accepted transition and a
retained explicit invalidation after withdrawal. It selects only transitions whose
acceptance time is at or before the queried time, so a later acceptance does not
retroactively alter an earlier decision. Incomparable clocks are rejected. A
retained Accepted result does not establish freshness at a later query or renew
calibration validity; the actual decision still needs its freshness check.

Failures leave the complete old history unchanged, including capacity exhaustion.
The fixed-size change enum deliberately keeps its calibration inline, with a
localized documented Clippy large-enum exception to avoid heap indirection in
preallocated storage. Public APIs have documentation and behavioral tests. No
crate/module boundary, dependency, unsafe Rust or existing live control behavior
changed. The existing vision file remains one domain-contract responsibility with
its colocated tests; no unapproved structural split is introduced.

## Behavioral and build evidence

Three new tests cover unknown/accepted/withdrawn/recovered time queries; future
acceptance preserving past selections; atomic rejection of stale owner revisions,
wrong owners, producer substitution, acceptance regression and equality,
calibration rollback after withdrawal, observation-time regression and capacity
exhaustion; original exclusive validity, zero identities and bounded capacities;
and incomparable decision clocks and typed error sources.

Current-source macOS fmt, workspace/all-targets check, Clippy with warnings denied,
full tests, pinned protocol generation and architecture metadata passed. Linux
locked/offline full check and tests passed. Each platform passed 1,531 distinct
tests in 37 groups, zero ignored, with native ONNX enabled. Generation confirms
all committed DTOs byte-for-byte; architecture metadata validates 12 crates.
Linux additionally passed 12 native visual Agent tests, 11 native vision tests and
independent native bootstrap/archive with 47 events, Verified, stationary simulated
feedback, Clean exit and a reaped child. Qualification logs remain under
/tmp/kinetra-calibration-history-qualified-*.

The final 510-input source/schema/model/training manifest independently matches
current source. Only core lib.rs and vision.rs changed relative to the previous
qualified source. The exact owned Linux container was stopped, removed and
independently confirmed absent. No additional stress repetition groups were run
for this isolated domain-contract change; the previous checkpoint's repetitions
and failures remain historical evidence, not current-source stress qualification.

## Explicit next work and original scope

The existing runtime accept_visual_calibration setter does not yet consume this
history. No calibration transition event, wire field/version, source archive or
replay acceptance witness has been added. Existing native tests therefore still
qualify the prior snapshot checks, not independent owner acceptance history.
The next implementation must record owner transitions atomically before making
current calibration visible, retain initial acceptance and explicit invalidation,
bind them to the source archive, and verify decision-time snapshots against that
independent accepted source on admission, command and final verification. Stop
must remain available when history recording or calibration acceptance fails.

The independent history feature remains incomplete until that integration and
actual native positive/negative source-join evidence pass. Raw image retention and
rerun, actual camera/field calibration, physical safety/device acceptance,
production communications, SDK/deployment and the remaining original vision are
still open. Earlier sporadic Profile, native cleanup and handshake-timeout causes
remain unresolved. The engineering estimate stays approximately 62%; qualification
is software/simulation only, with no certified-safety or hard real-time claim.
The complete goal remains active.
