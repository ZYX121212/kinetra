# Bounded joint event handoff to a file worker

This increment connects automatic joint capture to the existing platform-owned
recording boundary. It introduces no crate, dependency, transport, actuator owner,
or architecture layer. The ordinary private episode_recording implementation
parallels deployment recording inside platform process ownership. Core only
contains the typed ExecutionEventSink contract; runtime never depends on platform
or protocol. The ~700-line joint capture file remains one fixed-journal owner;
the larger joint archive integration fixture remains test-only.

## Admission, failure and persistence

spawn_episode_recorder creates one preallocated SPSC queue and one file-writing
thread during non-control setup. The producer makes one bounded push per event;
it does not encode, touch storage, wait, retry, allocate, or wake the thread.
Identity, contiguous source count and capacity are checked before handoff.
The worker encodes the existing version-3 event stream and synchronizes each
header/event/footer. No schema or private live protocol version changes.

JointExecution::start_streamed attaches a sink before preparation capture and
primary admission. Identity mismatch or preparation loss rejects admission. Local
capture retains atomic event pairs before the sink receives them individually;
a rejected second handoff retains the local pair but latches incomplete recording.
Subsequent journal capture freezes. First failure and fixed fault snapshots remain
available. Supervision checks asynchronous sink failure even without a new event,
and uses the existing recording-degraded independent Stop path. This path does
not yet have a complete replayable fault history and must not produce task success.

Queue admission is not a persistence acknowledgement. Task.persisted_events is
only a lower bound on synchronized event frames. finish_recording is an explicit
non-control operation after Completed, Stopped or UnverifiedStop status and a
retained task terminal; it does not automatically run on a task terminal. It requests
a footer after the admitted queue drains, without reserving a queue slot. The
caller must retain the separate task and collect successful completion. A footer
visible in readable bytes can still have failed synchronization. After finish,
worker errors are reported by that task; the consumed sink is no longer polled
through the joint journal. Subsequent attempted event capture fails rather than
silently extending an already sealed history. Unverified Stop terminals can also
close the stream: this is a recording boundary, not evidence of physical stopping.
A still-pending Stop or missing terminal continues to reject finish.

Dropping either owner aborts without joining. Blocking storage cannot be forcibly
cancelled; a stalled write can retain one bounded worker until I/O returns. This
is ordinary OS-thread scheduling, not hard real time. File synchronization does
not publish/synchronize a directory entry or qualify actual power-cut behavior.
Use a newly created empty file; publication/recovery remain separate boundaries.

## Behavioral coverage

Platform tests gate header synchronization to deterministically saturate the
queue, verify immediate failure and no seal after loss, drain a full queue on
explicit finish, reject count/identity/capacity mistakes, detect abandonment,
inject synchronization failure at header/each event/footer and worker panic,
exercise 100 final-push/producer-abandonment races, and reject nonterminal finish.

Real SimJoint integration uses automatic capture with no caller event-copy loop,
collects the file worker, reopens the stream, compares every event with the local
journal and replays the failed-task/verified-Stop outcome. Controlled sink tests
prove identity/preparation failures submit no primary, asynchronous failure is
observed without new events, and loss of the second ACK-pair handoff retains both
local events while triggering the recording-degraded Stop.

Initial worker validation: 1,093 tests in 30 groups passed with zero failures, ignored tests or
native skips, including all 39 supervised-process integration tests. Native
coverage used the qualified ONNX Runtime 1.23.2 library. Architecture metadata
validation passed and pinned protoc 35.1 reproduced every committed DTO byte for
byte. Test log: `/tmp/kinetra-event-worker-qualified.log`. Formatting, all-target
workspace compilation and warning-denying Clippy also passed on the final source.

## Unverified terminal closure

The original finish gate required physically settled status. That prevented a
fully recorded failed task from closing its stream when the reserved Stop had
missed its acknowledgement or observation deadline. The gate now also accepts
UnverifiedStop, while requiring a retained terminal and no recording failure.
No protocol/schema or dependency change is needed: the existing stream/archive
format and replay already distinguish task termination from physical verification.

Real file-worker tests cover missing ACKs with sealing before owner replies,
including both late replies before sealing, and an acknowledged Stop with missing
observation. Each replays to Terminal with no verification conclusion and remains
ineligible for a successful task receipt. Pending Stop still rejects finish.
After early seal, late replies continue to update the separate fixed fault
snapshot and supervision; attempts to append them report Closed, retain the
sealed event count, and prohibit exporting the live journal as complete. The
previously sealed segment's successful file-worker result remains historical and
does not describe subsequent evidence. This change does not implement continuation
segments or replayable cancellation/session-loss/owner-failure histories.

Unverified-terminal closure validation passed: formatting, all-target workspace
compilation, warning-denying Clippy, architecture metadata, and 1,096 tests in 30
groups with zero failed, ignored or native-skipped tests. This includes all 39
supervised-process integration tests and the three new real-file closure cases.
Qualified ONNX Runtime 1.23.2 was supplied. Full log:
`/tmp/kinetra-unverified-stream-qualified.log`.
