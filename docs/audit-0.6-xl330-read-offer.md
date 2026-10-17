# 0.6 XL330 failed-read first-offer evidence qualification

Review of the retained owner read paths found an observability gap: successful
READ/PING evidence preserved the authorized first byte-offer sample, but read
faults exposed only the reported request prefix and a later local anchor. Those
fields cannot reconstruct the original offer after native failure. Reads can
affect the manufacturer's watchdog; a zero known prefix must not be treated as
proof that no native operation or device effect was possible.

`Xl330ReadIo::first_offer_at()` now passively exposes its original optional offer
sample, including after failure or closure. The sample was already captured
immediately before the first native write; no timing or control behavior changes.
`Xl330OwnerReadFault` and `Xl330OwnerPreflightFault` retain that optional sample
separately from prefix and last verified anchor. Both joint and operational reads
preserve it on native/gate/protocol errors; completed operational semantic
rejection also preserves it. Startup retains it through native failure, complete
frame rejection and later polling without modifying earlier step records.

None means no authorized offer of the reported request, not absence of earlier
completed startup reads. A boundary/handoff failure has no new READ/PING offer and
therefore records None, retaining all completed steps with their original offer
and reception times. Some records authorization before the native operation,
never transferred bytes, register acceptance, acquisition, watchdog renewal or
physical outcome. Partial writes and native errors cannot renew or erase this
sample. Later settlement/publication and failure anchors remain separate.

Three new behavioral tests cover pre-offer clock rejection, native errors with
zero known prefix, invalid zero progress, partial writes followed by failure, and
post-offer clock failure. The two owner tests exercise each behavior through joint,
operational and startup reservations, checking exact causal event, prefix, first
offer, retained local anchor, no further native offers and immutable first faults.
Existing response/quiet and kernel PTY tests gain assertions for semantic rejection,
pre-offer residual-input failure, original startup deadline, post-write startup
clock failure and completed-startup handoff denial. They do not infer physical
effects from synthetic native results or PTY responses.

No new native operation, retry, heap storage, queue, dependency, crate, directory,
architecture edge, wire schema, unsafe Rust, reset, readiness promotion or physical
device action is introduced. This adds passive evidence and ordinary tests inside
the existing approved vendor owner boundary. Source acquisition/response causality,
trusted torque-on commissioning, production worker assembly, Linux kernel execution
and actual-drive/independent-watchdog acceptance remain open. The full vision
remains in progress.

## Final qualification

Formatting, all-target workspace compilation and Clippy with warnings denied,
native-feature rustdoc with warnings denied, Linux arm64 worker/hardware all-target
Clippy and architecture metadata for all 12 crates passed. The Linux check includes
native test source compilation, not kernel execution. All four dependency gates
passed with `cargo deny --offline --all-features check advisories bans licenses sources`.
The scoped RUSTSEC-2024-0436 native-MuJoCo exception remains valid through
2026-12-31 as of 2026-10-02; the prior cached-advisory/online-fetch limitation
remains unchanged. No expectation, lint, warning or exception was loosened.

The first full-workspace attempt exited 101 during compilation: Cargo reported
missing `.fingerprint` paths while writing several dependencies' build records.
It did not run tests. The underlying cause was not established; other live checks
were left running and later completed successfully. Only after that test process
was authoritatively terminal was the full suite rerun with a separate
`CARGO_TARGET_DIR=/tmp/kinetra-read-offer-qualification`, `--locked --offline`
and the same qualified ONNX Runtime 1.23.2 library selected through both native
variables. No shared build cache was deleted or dependency changed for recovery.
Cargo.lock SHA-256 remained
`cd3032a631b39238b7e20cedf36bcd3aa67191eb42d28df8e0c3b3e4923674b1`.

The isolated full all-target suite completed with exit zero: 1,341 tests across
31 groups, zero failures, ignored tests or native skips. Hardware library: 189;
native joint composition: 7; supervised process integration: 39 (8.49 s).
Five targeted first-offer tests also passed and overlap the workspace suite.
Three are new behavioral tests; the other two already covered original finite
response/startup windows. Existing augmented semantic and PTY assertions are
covered by the final full suite.

Logs: `/tmp/kinetra-xl330-read-offer-workspace-isolated.log` (successful suite),
`/tmp/kinetra-xl330-read-offer-workspace.log` (failed build attempt),
`/tmp/kinetra-xl330-read-offer-targeted.log`,
`/tmp/kinetra-xl330-read-offer-check.log`,
`/tmp/kinetra-xl330-read-offer-clippy.log`,
`/tmp/kinetra-xl330-read-offer-linux.log`,
`/tmp/kinetra-xl330-read-offer-doc.log` and
`/tmp/kinetra-xl330-read-offer-dependencies.log`.
