# Explicit joint reception and comparison times (private 1.19)

Joint timeout recovery needs the actual time at which the execution owner
accepted a completion and compared feedback. Device ACK time, sensor acquisition
time and event recording time cannot substitute for those two instants. In
particular, moving only an event's recording timestamp later is not evidence
that the operation itself occurred late; delayed capture remains valid.

Automatic joint recording now emits `JointCompletionReceived` for every accepted
completion, including normal ACKs. The exact ACK and its reception are one event
instead of the previous Dispatched/Acknowledged pair. `JointObservationChecked`
adds explicit comparison time alongside the unchanged state acquisition,
source, version and validity. Core construction requires acquisition <= comparison
<= recording on one clock. Failed comparisons are not emitted as accepted checks.

Replay validates comparison >= ACK reception and comparison < the active flight's
exclusive completion deadline, then reruns the trusted verifier with that actual
comparison time. A final verification must identify that same comparison; it
cannot be backdated or silently retimed. Arrival Stop admission cannot predate
the accepted comparison. Historical Stop settlement, fault precedence and
observation succession use the comparison instant rather than acquisition time.
The new comparison event is an owner operation, not a deferred sensor timestamp.

Legacy Dispatched/Acknowledged and JointObserved events still decode, but do not
supply the missing operation times. They can be read as prefixes; they no longer
establish qualified joint completion or arrival Stop admission. Archive and
incremental-stream structural versions are unchanged, and structural recovery
still requires separate causal qualification. No missing time is fabricated from
the recording envelope. Private live peers require exact version 1.19.

Regression coverage permits delayed capture while rejecting later actual ACK
reception, a comparison at the deadline, a backdated final proof and removal of
either explicit operation time. A positive historical-Stop case acquires feedback
before ACK reception, compares it while valid, and preserves completion when
supervision and export happen after both lease and feedback expiry. Protocol
mutation tests cover absent state/time,
comparison before acquisition, mixed clocks and capture before comparison.
Existing real file-worker holding, cancellation, session-expiry, owner-failure,
adopted Stop and late-completion histories remain part of qualification.

Compact ACK recording reduces source event counts. Capacity tests now fill the
actual remaining slots before testing overflow; they still verify fixed-size
retention, physical supervision after capture failure, complete ACK retention and
atomic fallback-verification/terminal insertion. Admission's existing reserved
capacity requirements remain unchanged. No control-path allocation, blocking
operation, dependency, crate or architectural boundary was added. Existing event
declarations, wire mappings, replay and test fixtures retain their reviewed roles.

This supplies precise evidence needed for primary-completion-timeout recovery;
that full recovery history, complete rejected-Stop-admission histories, physical
hardware and excluded native simulator qualification remain unfinished.

## Qualification

Final source passed `cargo fmt --all -- --check`, workspace all-target check and
Clippy with warnings denied. Workspace all-target tests passed 1,116 tests in
30 groups, with zero failures, ignored tests or native-runtime skip notices;
this includes 39 supervised-process tests and the historical comparison case.
Both ONNX runtime library variables selected the qualified macOS ARM64 ONNX
Runtime 1.23.2 library. Full test output: 
`/tmp/kinetra-joint-control-times-final.log`.

Architecture metadata validation passed for all 12 declared crates across the
portable and excluded native workspaces. Pinned libprotoc 35.1 regeneration
verified all committed protocol DTOs byte-for-byte. Metadata validation does
not qualify the excluded native simulator or physical hardware.
