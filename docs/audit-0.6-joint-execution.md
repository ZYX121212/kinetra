# One goal-bound joint execution facade and successful-task receipt boundary

Date: 2026-09-11.

`JointExecution::start` consumes a prepared Skill request and derives the Arrive
goal and primary completion deadline directly from its retained proposal. The
prepared token/Stop decomposition is now private to the joint module. Callers
cannot substitute another goal or mutate either flight through this facade.

The execution owns its request, primary flight, watchdog, completion router and
last successful supervision status, with fixed storage and no device handle. It
provides bounded operations for supervision, one completion route, actual-clock
observation, session renewal and cancellation. Read-only evidence and pending
completion transfer remain available for the trusted owner's recorder/error path.
Observation checks the device identity before sampling its clock and routes state
to the independent Stop once stopping has begun.

`successful_receipt` requires fault-free Completed supervision. A verified
physical Stop receipt following cancellation is explicitly insufficient. Likewise,
even normal Stop verification must be followed by successful supervision before
the task receipt is available. This preserves the distinction between physical
evidence and semantic execution outcome.

The assembled Skill integration now uses the facade rather than manually choosing
the target or mutating flights. Coverage includes both directions, original intent
and target retention, delayed terminal queries, cancelled-but-physically-verified
stopping, already-at-target primary Stop, foreign observation owner and expired
startup without a queue write. Existing preparation rejection cases remain active.

The owner still supplies bounded cadence, acquired feedback, routing-error handling,
authentication, invocation deduplication and exclusive resources. This facade is
not a scheduler, Agent socket, recorder or hardware driver. Errors do not imply
physical stopping; retained completion evidence must not be silently discarded.
Typed joint episode recording/replay and physical hardware qualification remain
open. Existing lower-level runtime contracts remain available for trusted adapters.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata and 1010 tests in 28 groups. Both native
library variables selected the qualified ONNX Runtime 1.23.2 dylib; no `skipped:`
diagnostics occur in the uncaptured log `/tmp/kinetra-joint-execution-tests.log`.
All 39 supervised-process cases passed. Excluded native workspaces and physical
hardware were not qualified.
