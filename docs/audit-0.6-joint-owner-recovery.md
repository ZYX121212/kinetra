# Joint owner-failure recovery (private 1.18)

Timely accepted owner failures and unexpected pre-ACK supersessions no longer
freeze joint recording immediately. Supervision retains the exact completion,
its original reception time and the actual first-cause decision time using the
1.17 event contract. A new independent Stop keeps detection plus the configured
budget; an existing arrival Stop keeps its submission, deadline and goal.
Verified stopping produces a failed task (`Acknowledgement / DeviceFailed`),
never task success. Failed or timed-out stopping produces `FallbackFailed`
without physical verification. Late Stop ACKs remain evidence, not recovery of
an expired flight.

Replay retains the accepted failure before its supervision event, requires exact
completion/reception equality and rejects a cause selected at or after a stronger
holding/session boundary. A failure received before the primary deadline leaves
that flight Failed; later supervision cannot invent a new primary timeout.
Higher-priority holding and session expiry can therefore follow an already
accepted failure. A failure received at/after its flight deadline cannot establish
OwnerCompletion. An adopted failed Stop restores the original failure-reception
time for its unverified terminal without demanding a fabricated later timeout.

Real file-worker roundtrips cover six injected owner reports at supervision
times 1/100/200/300 ms, with real SimJoint Stop submission, ACK and measurement.
The report injection verifies runtime handling, not hardware failure
classification. Failed normal-arrival Stop adoption is checked at 99/100/300 ms;
no retry or deadline reset occurs. A separate Stop-timeout history seals after
retaining its late ACK and still has no physical-verification conclusion.
Malformed cause prefixes change action, reception, report content or detection
time and must fail the corresponding causal/timing check before Stop binding.
Rejected Stop submission retains the cause and fixed snapshot, exposes no Stop
binding or terminal claim and rejects complete-history export.

The changes stay in the existing bounded recording owner, offline replay owner
and reviewed test fixtures. The recording cause mapper is a private helper rather
than a new module or layer. Existing large replay/schema/test files retain their
single ownership responsibilities. No control-path allocation, blocking work,
dependency, crate or schema change was introduced. Private live protocol advances
to 1.18 because older replay cannot validate these histories; DTO bytes remain
those generated for 1.17.

Primary-completion-timeout recording, complete rejected-Stop-admission histories,
continuation segments, deployment-linked continuous recording, physical hardware
and storage power-cut qualification remain unfinished. The rejected-admission
test establishes honest partial evidence, not completion of that history type.

Qualification passed on the final source: formatting, workspace/all-target
compilation, warnings-as-errors Clippy, all 1,114 tests in 30 groups, architecture
metadata for 12 crates and byte-for-byte DTO regeneration with pinned libprotoc
35.1. The test run had zero failed or ignored tests and no native-backend skip
notices, including all 39 supervised-process tests. Both native-library selectors
used the previously qualified ONNX Runtime 1.23.2 library. Log:
`/tmp/kinetra-owner-recovery-qualified.log`. This qualification does not resolve
the previously observed macOS startup delay or qualify physical hardware and
the excluded native simulator workspace.
