# Offline replay exposes task and handoff diagnostics

The offline archive tool previously discarded most of its validated replay
summary and printed only the causal phase and physical verification conclusion.
Its event listing named the handoff report but omitted Full/Closed, the original
local-only boundary and the actual report time. An operator could not directly
inspect these facts after recovery or distinguish the failed task from a
successfully verified physical Stop.

The tool now retains the validated `ReplaySummary` through its existing private
validation helpers and displays `task_termination` independently of physical
verification. Archive reading, recovery publication and nonempty incremental
stream inspection also display either `recording_handoff=None` or the exact
typed reason, first local sequence, original clock domain and report nanoseconds.
None means no report was retained in that source; it does not prove that handoff
succeeded. Empty streams still display unknown task/physical outcome.

These fields come from causal replay after the source has been decoded and,
where applicable, matched against its original external stream. No timestamp is
inferred from invocation time, sensor feedback, file modification time or a new
clock sample. Reopening a recovered archive displays the same evidence. Existing
runtime/generation/episode/execution identities, event listings and verification
fields remain visible. These are human-readable diagnostic fields, not a newly
versioned public wire format or a device-control interface.

The real-file qualification script now exercises both Full and Closed captures,
with boundaries 13 and 14 and actual report time 50,000,000 nanoseconds. It
checks both publication output and a separate reopened invocation for exact
reason, boundary and report time alongside `Failed(RecordingDegraded)` and a
verified Stop. A legacy capture without the final report must show None and no
invented report timestamp; an unfinished prefix must remain unfinished and
also report no inferred handoff failure. The existing rejection and
non-overwriting publication cases remain part of the same script.

No schema, dependency, public Rust API, control path or module boundary changed.
The existing example owns presentation; runtime continues to own causal
validation. Physical hardware, power-cut durability and local memory lost before
export remain unqualified.

## Qualification

All 13 real command cases passed, including exact reopened Full/Closed metadata,
legacy absence and unfinished inspection. Inputs remained byte-identical. The
report and fixtures are retained in
`tmp/qualified-handoff-diagnostics-w27y263p/qualification.json`. Direct inspection
also confirms that both reports preserve the Simulation clock and original clock
ID instead of relabeling them as a host clock.

Final formatting, workspace/all-target compilation and warnings-as-errors Clippy
passed. Architecture metadata validation passed for all 12 crates. The initial
workspace run passed all 53 joint archive tests but failed 13 of 39 supervised
process tests: 12 explicitly reported `HandshakeTimeout`; the exit-before-
handshake test failed its expected EOF assertion without printing the returned
error. Log: `/tmp/kinetra-handoff-diagnostics-qualified.log`. No handshake or
control deadlines were changed. Earlier sampled host startup-delay evidence
does not establish the root cause of each failure here.

The final complete workspace/all-target rerun exited successfully: 1,153 tests
passed in 30 groups, zero failures or ignored tests and no native-backend skip
notices. All 53 joint archive tests and 39 supervised-process tests (8.59 seconds)
passed. Log: `/tmp/kinetra-handoff-diagnostics-final.log`. Both native selectors
used the previously qualified macOS ARM64 ONNX Runtime 1.23.2 library. This
successful rerun does not establish that the earlier startup failures are fixed.
