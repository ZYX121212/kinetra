# Offline handoff evidence survives joint archive publication

The explicit local-retention mode could qualify complete non-success Stop
histories, but its Rust wrapper's exact external handoff error was lost when only
the events were archived. `JointExecution::export_degraded_capture_at` now retains
a typed `JointRecordingHandoffFailed` event before copying the complete source.
It carries Full/Closed, the first event not accepted by external handoff, and an
actual report time supplied by the trusted caller outside control. It does not
infer when the original queue fault began or returned its error.

An actual rejected `try_record` retains that event's exact sequence, including
the second event of an atomic local batch. An independently closed sink retains
the next local sequence when its failure is latched. Preparation failures still
block actuator admission. The report cannot reference a future sequence; causal
replay also rejects a boundary inside mandatory preparation.

Reporting explicitly closes local event admission. Its event consumes a unique
sequence in the same preallocated recorder. Repeated exports preserve the original
report instead of creating duplicate IDs or new timestamps. Future accepted owner
outcomes can still advance the physical flight and fixed diagnostic snapshot, but
attempted capture after closure latches `LocalCaptureClosed`. Re-export then rejects
the omitted new evidence. The earlier explicitly closed snapshot remains valid.
The failed external stream remains unsealable, and task success stays prohibited.

Replay accepts one report only after a joint non-success task terminal. It
exposes typed report evidence independently of the task termination and measured
Stop conclusion; it rejects any events after that explicit local boundary. Archive
v2 admits this final diagnostic after supported fault/refusal histories. Structural
archive reading remains distinct from causal qualification. Legacy unreported
capture remains readable and exposes no inferred handoff report.

Tests exercise real simulator/sink faults through new file publication, reopen,
exact event equality and causal replay for both Full and Closed. They verify
13/14 local-only boundaries, actual report time, idempotence, foreign/backdated
report rejection, preparation-boundary tampering, early/duplicate reports and
late owner evidence after closure. Codec tests reject zero/unknown reasons,
missing report time and future references. A full local buffer cannot silently
omit the report and export a supposedly complete new source.
Normal-arrival owner refusal also preserves the original handoff boundary and
task failure through archive reading and causal replay, without inferring a
physical Stop conclusion.

Private protocol 1.28 adds Protobuf tag 59. Pinned generated DTOs and the reviewed
schema digest are updated; archive v2 and stream v3 formats are unchanged. Core
contracts remain transport independent. No dependency, crate or module boundary,
control-path allocation, clock read or blocking work was added. Allocation/copy
and report creation occur through an explicitly documented offline API. The
existing recording module remains responsible for its single capture lifecycle;
replay's diagnostic handler is private within its existing causal-state module.

This closes persistence of the handoff facts when an intact local source is
deliberately published outside control. It does not recover memory lost before
that publication, qualify a genuinely lossy local history, certify physical
hardware, demonstrate storage survival under power cuts or qualify the excluded
native simulator.

## Qualification

The final workspace/all-target test run exited successfully: 1,150 passed in
30 groups, zero failures or ignored tests, and no native-backend skip notices.
It includes all 50 joint archive tests, 109 simulator unit tests, and all 39
supervised-process tests (8.21 seconds). Full log:
`/tmp/kinetra-handoff-report-qualified.log`. The targeted complete joint archive
suite also passed all 50 tests.

`cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, and
`cargo clippy --workspace --all-targets -- -D warnings` passed. Architecture
metadata validation passed for all 12 crates. Both native ONNX library selectors
used the qualified macOS ARM64 ONNX Runtime 1.23.2 library; pinned protoc 35.1
and prost-build 0.14.4 regenerated the four DTO files, which passed the generator's
byte comparison against the committed schema and generated sources.

An earlier full run failed three supervised-process fixtures during startup:
`stalled_child_times_out_after_last_real_progress_and_is_reaped`,
`unknown_worker_drain_reason_is_a_reaped_protocol_failure`, and the wrong-build
case in `challenge_runtime_role_build_and_session_mismatches_never_become_ready`.
All three returned `HandshakeTimeout` before their intended assertions; the other
36 tests in that group passed. Log: `/tmp/kinetra-handoff-report-final.log`.
These fixtures pass the current protocol minor to their compiled workers and use
the existing ten-second fixture handshake bound. Neither deadlines nor production
behavior were relaxed. Prior host startup-delay observations are documented in
`audit-0.6-joint-owner-fault-gap.md`; that evidence does not establish the root
cause of these three failures or demonstrate that startup reliability is fixed.
The final complete run passed these same three fixtures without relaxing their
deadlines; this successful rerun also does not establish a startup-delay fix.
