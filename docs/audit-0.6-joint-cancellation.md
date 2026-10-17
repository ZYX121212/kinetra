# Joint cancellation recording and replay (private 1.15)

Authorized joint cancellation now uses the existing CancellationRequested,
JointFaultStopBound, completion/observation and terminal events. Runtime records
the first authoritative cause. The reserved Stop is dispatched once or an already
submitted normal-arrival Stop is adopted with its original deadline and arrival
verification goal. Cancellation
does not extend holding, session, dispatch or Stop completion bounds.

After verified stopping and retained primary completion, the terminal is
Cancelled with the original reason and request time. A failed or timed-out Stop
retains FallbackFailed and no physical verification conclusion. A task terminal
does not prove file durability; explicit stream closure and the worker result
remain separate. Late completions can precede explicit closure without rewriting
the task terminal. Other watchdog causes remain explicitly incomplete unless
already supported by holding recovery.

Replay checks the cancellation handling decision against the current Stop
admission, rejects cancellation after earlier authoritative expiry or completion
failure, and refuses cancellation of an already physically completed Stop. A
fully verified primary Stop outcome settles before a later cancellation, so replay
also rejects a forged cancellation replacing that completion. Stop binding retains the
existing exact identity and finite budget checks; adoption also preserves the
original arrival goal, rather than reducing it to generic stopping. Deferred primary/Stop results
use the same validation as holding recovery. A cancelled task cannot become a
successful task receipt merely because its Stop was verified.

No crate, dependency, directory boundary or schema is introduced. Private live
protocol advances to 1.15 to prevent an older peer from claiming to understand the
new recovery sequence. Existing protobuf DTOs, archive version 2 and incremental
stream version 3 are reused. The fixed joint capture owner and offline replay
owner retain their existing responsibilities; test fixtures remain test-only.

Real SimJoint executions pass through the automatic bounded file worker, reopen
and replay exactly the source events. Cases cover a new cancellation Stop,
adoption of an arrival Stop, cancellation followed by observation timeout, and
holding expiry simultaneous with cancellation. Mutated cancellation disposition,
request time and reason must fail replay. Existing holding and late-result cases
continue to run alongside these tests.

Additional coverage cancels before the primary write and retains the superseded
primary plus verified Stop, without waiting for an AI or owner reply before
admitting the Stop. A longer-holding fixture explicitly verifies a primary Stop
within its configured position and stationary tolerances, then requests cancellation
after the original deadline. Runtime preserves Completed and replay rejects a
forged cancellation replacing that already verified outcome.
The shared integration fixture now exceeds 1,000 lines and was reviewed as a
test-only fixture exception: setup, scenario driving and replay assertions remain
separate helpers within the existing joint integration owner, with no production
layer or ownership change.

A paired replay mutation moves the Stop observation inside the device envelope
but outside the original target. A newly dispatched cancellation Stop may verify
there, while an adopted arrival Stop must reject it. This ensures replay preserves
the actual flight's goal as well as its deadline during holding/cancellation adoption.

Legacy simulation assertions that cancellation necessarily froze recording were
updated to require a cancelled terminal. The two existing frozen-journal snapshot
scenarios now inject a real bounded sink failure immediately after preparation;
they still verify continued Stop tracking, distinct ACK reception/measurement
and timeout evidence after capture freezes. This preserves failure-path coverage
rather than treating newly supported cancellation as a recording failure.

Final validation passed: formatting, all-target workspace compilation and
warning-denying Clippy, all 1,102 tests in 30 groups (zero failures, ignored tests
or native skips), architecture metadata for the portable/excluded native crate
graph, and byte-for-byte DTO generation with pinned protoc 35.1. Tests supplied
qualified ONNX Runtime 1.23.2 and include all 39 supervised-process integration
tests. Full test log: `/tmp/kinetra-cancellation-qualified.log`. Physical hardware
and excluded MuJoCo qualification remain outside this software validation.
