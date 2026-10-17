# Fault Stop admission refusal: recorded and replayed

A reserved Stop could be refused by the device owner while the recorder retained
only the selected fault and a fixed snapshot. The history then froze as
`FaultPath`, so it could not export a complete causal failure outcome. The
previous diagnostics change preserved actual owner-entry identity and time, but
entry precedes the call and cannot prove when refusal was observed.

On actual owner refusal the watchdog now performs one bounded owner-clock read
after return. It retains the first valid sample separately from the attempted
command and original deadline. A failed, foreign or regressed post-return sample
leaves it absent and continues to reject complete history export. The original
typed admission error is returned to the caller unchanged. No retry occurs.

For supported selected faults, the recorder retains the original cause followed
by `JointStopAdmissionRejected` and a failed terminal in an atomic two-event
batch. Refusal records the exact primary and reserved Stop identities, validated
entry, original intended completion deadline and post-return observation. Core
construction requires distinct identities, a future entry-relative deadline,
entry-before-observation and comparable recording time. It never emits
`JointFaultStopBound`, Stop completion or physical verification for refusal.

The terminal is `FallbackFailed` at `Supervisor`, occurring at the valid
post-return observation. It reports failure of the local stopping attempt,
without a physical stopping conclusion or successful task receipt. Execution
status is explicitly `StopRejected`; a complete failed history may finish its
bounded stream outside control. Missing timing/capture evidence still prevents
stream sealing. Later supervision preserves first cause and refusal without
resubmitting the consumed token.

Offline replay requires the original commissioned timing configuration, prior
selected cause, exact reserved identities, no accepted Stop, owner entry at or
after fault selection, entry before reserve expiry, and the unchanged deadline
of first cause-selection time plus Stop budget. Refusal cannot be substituted
for an already accepted arrival Stop. Late primary replies remain observable
once; a Stop ACK after refusal is rejected. Neither delayed capture nor late
primary evidence revives the task or manufactures physical proof.

Regression coverage exercises holding expiry, cancellation, session expiry,
primary completion timeout and owner failure. It checks real bounded simulator
admission refusal with a later post-return sample, sealed archive roundtrips,
late primary tails, altered identity/entry/deadline rejection and false Stop ACK
rejection. The actual file recorder seals and reopens a refused-Stop failure
history. Separate clock-failure coverage preserves fixed diagnostics without
refusal/terminal export. These are simulated refusal and transport faults, not
physical hardware qualification.

Private live peer version is 1.25. Protobuf tag 56 carries the new event; pinned
DTO generation and the exact control-schema digest are updated. Sealed archive
v2 and stream v3 formats remain unchanged. No new dependency, crate/module
boundary, heap allocation or blocking control-path operation was introduced.
The only added control work is a bounded clock read on actual Stop refusal.

Normal-arrival refusal before a selected fault and complete recording-degradation
histories remain unfinished. Physical hardware, power-cut storage behavior and
the excluded native simulator remain unqualified. Runtime stopping semantics
continue to complement independent hardware safety.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,131 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 33 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Final-source test output:
`/tmp/kinetra-rejected-stop-history-final.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified committed DTOs byte-for-byte. These checks do not qualify
physical hardware, storage power-cut behavior or the excluded native simulator.
