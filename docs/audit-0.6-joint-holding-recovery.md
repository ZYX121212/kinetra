# Replay holding-expiry recovery through verified stopping

Date: 2026-09-13

Holding expiry previously ended the formal joint stream immediately after its
cause. The independent Stop still ran, but its accepted physical evidence stayed
in the live flights and fault snapshot. This change qualifies the complete local
holding-recovery history when stopping is verified and both command results are
retained.

Private protocol 1.12 adds `JointFaultStopBound`. It binds the previously consumed
Stop permit to the fault, preserving exact action identities, original submission,
completion deadline and binding time. New submission must follow fault detection;
its deadline equals detection plus the independently configured Stop budget.
The separate submission clock sample can be later than detection without extending
that deadline. For an existing arrival Stop, replay requires its original exact
submission and deadline. Already expired adoption remains unverified.

The journal records holding cause, Stop binding, accepted owner results and
observations. A newly bound Stop uses its independently reserved dispatch window,
not the exhausted primary holding interval. Primary ACK or expiry can arrive
after the fault, even after Stop measurement. Replay validates that evidence
against the primary command and original holding/lease/proposal bounds without
changing the Stop phase. A primary completion must be retained before terminal
history is produced. Completed Stop measurement can predate delayed primary
reception; its original time remains independently validated.

On verified stopping, fallback verification and the failed-task terminal are
appended atomically. The terminal preserves Supervisor/DeadlineExceeded and the
original holding-detection time. It does not report task success or change the
requested target. Failure to capture the pair preserves physical Stop evidence
in the fixed snapshot and marks the journal incomplete. Repeated supervision
cannot issue another Stop, duplicate binding, or duplicate the terminal.

Tests cover a primary ACK before fault, delayed ACK, expiry before primary write,
a Stop ACK arriving before the primary result, a later Stop submission clock sample without a budget extension, and a journal
with room for only one of the terminal pair. Mutation tests reject wrong binding identities,
backdated admission, changed deadlines, missing binding, missing measured
verification, and fabricated success. Protocol tests cover actual protobuf bytes,
new/existing Stop binding, missing fields and incoherent identity/time.

No dependency, crate or module boundary changed. Joint recording remains one
bounded capture responsibility; its size slightly exceeds 500 lines because it
also declares read-only fixed snapshots. Offline replay's existing large state
machine was assessed: Stop installation is shared, fault admission and deferred
primary validation have private helpers, and no control-path scheduling or
adapter dependency was introduced.

Unverified Stop timeout/failure histories remain explicitly incomplete, as do
other cancellation/fault causes. Durable joint archive export, worker integration
and hardware qualification remain unfinished. The new complete local replay does
not claim those remaining end-to-end gates are satisfied.

Validation: formatting, all-target workspace compilation, warnings-as-errors
Clippy and 12-crate architecture metadata checks passed. Pinned protoc 35.1
regeneration matched all committed DTOs byte-for-byte. Workspace all-target tests
passed: 1,066 tests in 28 groups, zero failed or ignored, including all 39
supervised-process tests. Both native-library variables selected qualified ONNX
Runtime 1.23.2; zero native skip notices. Full log:
`/tmp/kinetra-joint-holding-recovery-qualified.log`.
After strengthening mutation assertions to examine the causal prefix before
unrelated downstream events, formatting/check/Clippy and all 11 focused holding
qualification tests passed again.

## Deferred primary evidence after an unverified Stop

The holding-recovery journal now remains writable after an accepted Stop
`Failed` or `Superseded` completion, including an intervening supervision check.
These owner outcomes already have a typed `JointCompletionReceived` event; they
must not freeze capture before the independent primary completion arrives.
Replay accepts that exact deferred primary result once while retaining
`JointCompletionEnded`, with no verification conclusion or terminal receipt.
Duplicate primary/Stop results and invented success remain invalid.

This is an evidence-prefix improvement, not complete failed-recovery terminal
support. A journal without an append failure is not necessarily a completed
execution. At that revision, completion timeouts still froze the journal with `FaultPath`;
the following private 1.13 increment removes that limitation for holding recovery. No protocol schema, dependency, device ownership,
or allocation boundary changes are involved.

The existing recording module remains a single bounded-capture responsibility;
the replay change belongs to its existing joint transition validation, and the
new behavioral test uses the existing instrumented joint adapter fixture.

Validation of this follow-up: formatting, all-target workspace check and Clippy,
all-target workspace tests (1,067 passed in 28 groups; zero failed, ignored, or
native skips with the qualified ONNX 1.23.2 library), and architecture metadata
validation passed. Test log: `/tmp/kinetra-joint-failed-stop-prefix.log`.


## Explicit Stop timeouts (private 1.13)

Holding recovery now reuses `DeadlineExceeded`, causally scoped by the preceding
`JointFaultStopBound`. The event retains the exact Stop completion deadline,
first actual detection time, and Acknowledgement or Observation stage. Capture
runs for supervision, routing and rejected late observation; a late accepted
owner completion is recorded after the timeout that its reception detected.
No new schema fields, dependencies or allocation boundaries are introduced.

Replay checks the independently derived Stop deadline and outstanding stage.
An adopted arrival Stop whose original deadline has expired requires a timeout
before further progress. A late ACK/failure/supersession remains evidence only:
it never changes `JointCompletionEnded` into a verified outcome. Duplicate
completion/timeout evidence and invented success remain invalid. Unverified
recovery prefixes still have no terminal receipt; other watchdog causes and
full archive integration remain separate work.

Behavioral tests exercise missing-ACK supervision, timeout first detected by
late ACK reception, timeout first detected by late feedback, exact first-time
retention across later supervision, adopted arrival Stop deadlines, and
mutations of deadline/detection/stage. Existing module responsibilities remain
unchanged: bounded capture and causal joint replay, with adapter behavioral
tests in the established fixture module.

Final private 1.13 validation: formatting, workspace all-target compilation and
Clippy, 1,069 tests in 28 groups (zero failures, ignored tests or native skips),
and architecture metadata validation passed. The pinned protoc 35.1 generator
verified all committed DTOs byte-for-byte; schema bytes are unchanged. Native
tests used the previously qualified ONNX Runtime 1.23.2 library. Final log:
`/tmp/kinetra-stop-timeout-final-qualified.log`. The added deferred-detection
test preserves detection at 100ms while recording after fault binding at 101ms.


## Unverified holding-recovery task terminals (private 1.14)

A supervision call now records a failed task when the reserved Stop has failed,
been superseded, or timed out. It reuses `ExecutionTerminalReceipt` with
`FallbackFailed`; owner failure/supersession is authoritative at accepted
reception in the Acknowledgement stage. A latched timeout takes precedence,
retaining its original Acknowledgement or Observation stage and detection time.
The original holding interruption remains in its separate causal event.

The task terminal does not wait for either owner completion. It is not proof of
physical stopping, and replay retains no verification conclusion. The exact
still-pending primary result and a still-pending timed-out Stop result may arrive
after the terminal. They remain subject to identity, physical-write, chronology
and duplicate checks, and cannot revise the immutable task terminal. Repeated
supervision records no second terminal. This changes private protocol semantics,
so exact-match peers move to 1.14; schema bytes and generated DTOs are unchanged.

`JointRecording::terminal_receipt()` exposes only a successfully retained
non-success task receipt. An exhausted journal does not expose a phantom terminal;
the existing fault snapshot still retains the physical evidence and timeout.
Later recording failure must still accompany exported history. There is no new
device access, allocation, queue, dependency or module ownership boundary.

Behavioral coverage includes failure and supersession with deferred primary ACKs,
missing ACK and feedback timeouts, task termination before either owner result,
late ACK/transport failure without outcome revision, wrong terminal intent/stage/
reason/time, and storage exhaustion before terminal append. The existing bounded
recording module remains one capture responsibility; the replay helper remains
part of the joint state machine. Large adapter fixture files remain tests, not
new architectural boundaries. Other watchdog causes and durable joint fault
archive integration remain unqualified.

Private 1.14 validation passed: formatting, all-target workspace compilation and
Clippy, pinned protoc byte-for-byte generation, all-target workspace tests
(1,071 passed in 28 groups; zero failed, ignored or native-skipped tests), and
architecture metadata validation. Native tests used qualified ONNX Runtime
1.23.2. Log: `/tmp/kinetra-joint-failed-terminal-qualified.log`.

## Offline joint archive integration (archive version 2)

`JointRecording::export_events()` copies a complete terminal snapshot outside
control. It rejects capture failures and histories without retained terminal
evidence, rather than dropping the error marker and exporting a plausible prefix.
It includes owner results accepted after a failed task terminal. The returned
snapshot length is its complete source count; later live evidence belongs to a
later snapshot. This allocates and does not close the device owner.

The first integration test found that the journal assigned event ID zero to its
first event, which the protocol decoder rejects. IDs now use widened sequence
plus one, preserving zero-based contiguous event sequences and nonzero unique
IDs without u64 overflow.

The independent offline archive writer now emits version 2. It permits deferred
joint evidence and completion-only tails after a joint fault terminal. Recording
timestamps, identity, event count, bounds and checksums remain validated; actual
causality still requires runtime replay. Version 1 decoding preserves its original
strict time/terminal rules and canonical bytes. No schema field, private live
protocol version, dependency or architectural boundary changed.

The worker integration test uses real `SimJoint`, Skill preparation, bounded
recording and causal replay through a newly created file, file-content sync,
close, reopen and decode. Cases cover unverified timeout terminals with late
owner results, verified stopping after holding interruption, and a timeout
observed before later fault binding. Replayed summaries and every event must
match the source exactly. A storage-exhausted journal cannot export. This proves
the offline file roundtrip, not crash-safe directory publication, ongoing stream
checkpointing, authenticity or real-hardware qualification.

The existing offline example accepts independently supplied joint validation
parameters (device ID; position bounds, speed/current ceilings; position and
stationary tolerances; hold and Stop budget in milliseconds):

```text
cargo run -p kinetra-agent --example episode_archive -- \
  --joint episode.pb 1 -1 1 1 1 0.001 0 100 20
```

Output separates task replay phase from joint verification. Archive contents
cannot provide their own trusted validation limits. Joint archives carrying a
model deployment journal remain rejected by this entry point until that combined
replay path is qualified. Auxiliary snapshots for unsupported faults and rejected
raw handoffs still need their own archive representation.

Archive integration validation passed: formatting, all-target workspace check and
Clippy, pinned protoc byte-for-byte generation, 1,075 tests in 29 groups (zero
failed, ignored or native-skipped tests), and architecture metadata checks.
Qualified ONNX Runtime 1.23.2 was used for native tests. Full test log:
`/tmp/kinetra-joint-archive-qualified.log`.

## Non-overwriting Unix archive publication and staging recovery

The archive now exposes `publish_new(destination, staging)` and
`publish_staged(destination, staging)` outside control execution. Names must be
distinct children of the same trusted, exclusively managed parent. New staging
uses create-new and mode 0600; complete bytes and the staging directory are
synchronized before a hard link atomically introduces the destination without
replacing an existing entry. The destination directory is then synchronized,
staging removed, and cleanup synchronized. Filesystem sync acknowledgement is
not a universal storage-device power-loss guarantee.

Recovery first compares bounded staging bytes against the caller's validated
canonical archive. A truncated/different file, symlink, or nonregular staging
entry is rejected. If a previous attempt already created a destination hard link
to the same inode, recovery finishes sync/cleanup. An unrelated destination is
never replaced, even if its bytes match. No failed operation removes the final
name. Typed errors retain operation stage and the last state confirmed by this
call: not confirmed published, linked but directory sync unconfirmed, or file and
destination directory sync acknowledged with cleanup potentially incomplete.
An existing destination from a prior attempt is not ruled out by the first state.

The offline `--join` path now publishes through `<output>.pending`. After causal
validation, the recovery entry points are:

```text
cargo run -p kinetra-agent --example episode_archive -- \
  --recover episode.pb.pending episode.pb
cargo run -p kinetra-agent --example episode_archive -- \
  --recover-joint episode.pb.pending episode.pb 1 -1 1 1 1 0.001 0 100 20
```

Tests model interruption before linking and after linking/before cleanup, reject
partial staging and symlink/path substitutions, preserve pre-existing staging
and destination contents, and race two publishers against one destination.
Actual joint fault file roundtrips now use this publication API. These are
filesystem cut-point and concurrency tests, not a power-cut test of physical
storage. Directory replacement by another actor is outside the explicitly
exclusive-directory contract; continuous event streaming and other joint fault
histories remain unfinished. The existing offline archive module still owns
serialization and its bounded file I/O; no dependency, schema or crate boundary
was introduced.

Publication qualification passed: formatting, all-target workspace compilation
and Clippy, 1,078 tests in 29 groups (zero failed, ignored or native-skipped
tests), and architecture metadata validation. Native tests used qualified ONNX
Runtime 1.23.2. Log: `/tmp/kinetra-archive-publication-qualified.log`.
