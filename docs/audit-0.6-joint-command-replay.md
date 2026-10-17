# Join joint commands to permit consumption and actual dispatch

Date: 2026-09-11.

Generic causal replay now retains the exact consumed `PermittedActionEvidence`
and accepts one `JointCommandPrepared` event after `PermitUsed` for a typed joint
proposal. The command record must match the retained permit evidence in full,
including action, execution, authority, scope, safety/state evidence, validity,
resource lease and use time. Each subsequent permit use resets this record.

A joint dispatch without this record fails. Duplicate records, records in a
non-joint execution, and mismatched permit uses fail. Actual dispatch must remain
inside both permit validity and the command's exclusive dispatch window. Existing
checks still bind action/device identity, permit consumption and ACK write time.
This stage does not re-evaluate the numerical policy output or physical outcome.

A delayed command record may retain a permit-use time preceding a later heartbeat.
Replay keeps its time high-water mark and validates the exact predecessor instead
of treating the copied permit-use timestamp as a new control operation. Foreign
clocks and out-of-phase records remain invalid.

Tests build the full Skill/capability/proposal/request/authority/intent-safety/
permit/policy/command-safety/use prefix. They verify a live dispatch, both the
exclusive boundary and later writes, missing and duplicated command records,
another action's genuinely issued evidence, and non-joint contexts. A separate
heartbeat test verifies deferred records without lowering the time high-water mark.
These are causal replay tests, not an automatic recorder or physical-device test.

Automatic joint event emission, numerical safety/outcome reconstruction, and
complete automatic-Stop/fault replay remain open. No public Agent command API,
dependency, crate or control-path allocation was added.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, and 1020 tests across 28 groups. Both
native-library variables selected qualified ONNX Runtime 1.23.2; no native skip
diagnostics occurred. All 39 supervised-process tests passed. Final log:
`/tmp/kinetra-joint-command-replay-qualified-tests.log`.

An earlier run overlapped further build/check work and reported eight process
handshake timeouts. After the final code changes and completion of other build
jobs, the independent full run passed without changing timeout thresholds. This
establishes the final run's result; it does not establish deadline robustness
under arbitrary host contention. Physical hardware remains unqualified.
