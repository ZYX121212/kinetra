# Joint owner-failure recovery: evidence gap

The current implementation stops on an accepted failed or unexpectedly
superseded primary completion. It retains the typed completion and its receive
time, but `JointRecording::completion` then latches `FaultPath`. The fixed fault
snapshot continues updating; the event history cannot be exported as complete.
This is an unfinished recovery path, not a qualified durable Episode outcome.

The routing regression now exercises Transport, Timeout, Clock, Expired and
Rejected reports against four supervision times. Device detection at 0 ms,
reception at 1 ms and supervision at 1/100/200/300 ms remain distinct. Immediate
supervision retains OwnerCompletion. At the holding deadline, HoldingDeadline
wins; at the session deadline, SessionExpired wins. A primary already in Failed
does not manufacture a new completion timeout at its former deadline. Subsequent
cancellation preserves the first cause, Stop submission and original 20 ms
budget. Every case rejects both task success and complete-history export.

This uses the existing instrumented simulator test owner. The injected completion
does not qualify a vendor transport, real bus failure or physical stopping.
The existing large routing fixture remains test-only; no module, dependency,
schema or production API has changed.

Completing this path requires distinct recorded supervision evidence, including
the exact failed/suppressed action and the supervision instant. Reusing reception
time as detection would reset the budget incorrectly when supervision is delayed.
The replay machine currently enters JointCompletionEnded for the completion
prefix and does not retain its typed completion for a later fault decision.
It must retain that evidence and validate first-cause precedence before binding
the independent Stop. A failure is not a dispatch ACK, and must not be inferred
from the absence of an ACK.

The extension must also cover failed normal-arrival Stop adoption without a new
token, deadline or arrival goal; rejected Stop admission without a submission
claim; verified recovery with a failed task terminal; unverified recovery with
FallbackFailed; and late evidence that cannot revive a completed timeout.
Completion requires reopened file-worker roundtrips and malformed-history
mutations across these paths, plus explicit live-protocol versioning if semantics
or event shape changes. Removing the journal failure latch alone is insufficient.

The first qualification run passed 1,080 tests and failed 28 supervised-process
tests, predominantly during handshake. Log:
`/tmp/kinetra-owner-fault-matrix-qualified.log`. A separate live sample of the
supervision test executable 41 seconds after launch captured all 783 samples at
`_dyld_start`, before the test harness started, with a 96 KiB footprint. Sample:
`/tmp/kinetra-supervision-startup.sample.txt`. This establishes a startup delay
in this environment, not the root cause of every failed handshake. No deadlines
or production behavior were relaxed. The subsequent isolated supervised-process
run passed all 39 tests in 8.60 seconds; log:
`/tmp/kinetra-owner-fault-supervision-recheck.log`. The architecture metadata
check passed for all 12 crates. Formatting, workspace/all-target compilation and
warnings-as-errors Clippy also passed.

The final complete workspace/all-target rerun passed all 1,108 tests in 30
groups, zero failures or ignored tests and no native-backend skip notices,
including all 39 supervised-process tests. Log:
`/tmp/kinetra-owner-fault-matrix-recheck.log`. Both native-library selectors used
the previously qualified ONNX Runtime 1.23.2 library. This successful rerun does
not establish that the earlier startup-delay condition has been fixed. Excluded
native simulator and physical hardware qualification remain outstanding.

## Event contract implemented in private 1.17

`JointOwnerFailureDetected` now carries the exact failed/superseded completion,
the original routing timestamp and the supervision timestamp. Core construction
requires failure/supersession <= reception <= supervision <= recording, all on
one clock. ACKs return the named `InvalidJointOwnerFailure` error. The event's
authoritative time is supervision; it never substitutes that time for reception.
Protobuf tag 53 nests the existing completion message to retain its validated
reason/identity/time mapping without a second outcome representation.

Roundtrip coverage includes every failure reason and supersession, both immediate
and later supervision. Mutation coverage includes missing nested evidence,
unknown failure reasons, crossed clocks, reversed timing, recording before
supervision and an otherwise valid ACK smuggled into the new event. Core rejects
ACK construction directly as well as through decoding. These changes remain in
existing event/schema mapping and integration-test owners; their existing large
DTO/mapping/test-fixture roles do not introduce a new architectural boundary.

This event contract is a prerequisite, not completed owner-failure recovery:
the runtime journal still freezes on the owner completion, and causal replay
does not yet accept this new supervision event. The remaining integration and
file-worker acceptance requirements above still apply.

Event-contract qualification passed on the final source: formatting,
workspace/all-target compilation, warnings-as-errors Clippy, all 1,110 tests in
30 groups, and architecture metadata for 12 crates. There were zero failures,
ignored tests or native-backend skip notices, including all 39 supervised-process
tests. Both native-library selectors used the qualified ONNX Runtime 1.23.2
library. Pinned libprotoc 35.1 reproduced all committed DTOs byte-for-byte.
Test log: `/tmp/kinetra-owner-failure-event-qualified.log`. This run does not
resolve the previously sampled startup-delay condition, nor qualify excluded
native simulation or physical hardware.

The subsequent [1.18 recovery implementation](audit-0.6-joint-owner-recovery.md)
connects timely owner failures to recording and causal replay. The earlier freeze
descriptions above document the baseline and 1.17 intermediate state. Rejected
Stop admission and primary completion timeout remain explicit incomplete paths.
