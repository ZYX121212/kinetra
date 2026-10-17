# Bounded background deployment recording

The platform's existing process/OS boundary now provides
`spawn_deployment_recorder`, `DeploymentRecorder`, and `DeploymentRecordingTask`.
The implementation reuses the approved preallocated `rtrb` SPSC lane and the
protocol's v2 incremental writer. No new crate, dependency, transport, or schema
is introduced; core/runtime still do not depend on platform or file I/O.

## Ownership and handoff

Non-control startup supplies a new empty file, source episode/generation/model,
coordinator, queue capacity, and history capacity. It creates one single-owner
producer and one task handle. File cloning and thread creation are setup work;
the worker owns every header/receipt/footer write and file synchronization. Its
second private descriptor is used only for `sync_all`, never for concurrent writes.

`try_record(&receipt, source_count)` checks the next cumulative source count and
segment capacity, then attempts exactly one queue push. It allocates no storage,
waits for no worker, does no file I/O, and issues no wake-up syscall. The worker
polls its empty lane with a 1 ms sleep outside control execution. This is a
nonblocking handoff, not a hard-real-time scheduling or end-to-end latency claim.

Queue overflow, source-count mismatch, segment exhaustion, or worker abandonment
latches failure. The caller retains its receipt. No later submission or finish
can rehabilitate that segment; its accepted-but-unsynchronized queue entries may
also be lost. The local runtime's independent bounded evidence remains available.
The caller must handle the error and decide whether further deployment activity
is permitted; the recorder does not undo an already completed model operation or
issue any actuator command.

`finish` consumes admission, stores the final count, and returns immediately.
It needs no queue slot. After observing producer abandonment, the consumer checks
the queue again to avoid missing a final push racing with its earlier empty read.
It drains all admitted records before a normal footer and final synchronization.
Dropping admission without finish aborts and cannot silently seal the recording.

## Completion and failure semantics

`persisted_receipts` is a conservative cumulative count, advanced only after the
worker synchronizes a receipt. It is not a footer acknowledgment. `status` exposes
starting, recording, complete, or failed; a submission failure is visible before
blocked I/O returns. Outside control, `try_join` returns pending without waiting
for a running worker, or consumes its one final result. Only success confirms a
synchronized footer. An unwinding Rust worker panic is contained as a failed
recording, not reused as healthy writer state. Process abort, `panic=abort`, native
fatal faults, and machine loss require process-level recovery instead.

A file can contain readable footer bytes even if the last `sync_all` failed.
The structural recovery API may recognize those bytes as complete; that must not
be confused with the task's successful durability acknowledgment. File-system,
device, parent-directory publication, and machine power-loss limits still apply.

Dropping a task requests abort and never blocks to join. Ordinary blocking disk
I/O cannot be safely killed by a Rust thread, so a stalled sink can retain one
bounded worker until that operation returns. Applications must retain/poll tasks
and bound recorder creation; no thread pool, deadline-based I/O cancellation, or
automatic worker restart is claimed here.

## Integration

`ModelDeploymentReceiptSink` now lives in the existing core model contracts.
`DeploymentRecorder` implements it; runtime owns only that inward-facing
contract. The platform's existing `DeploymentRecordingSubmitError` name remains
a re-export of the core typed error, preserving its variants and import path.
No dependency edge, crate, wire version, or schema changed.

`ModelDeploymentManager::new_recorded` accepts ownership of a sink only while
constructing an empty manager, checks the model and full coordinator requirement,
and automatically submits each emitted receipt with the cumulative source count.
There is no late attachment or mutable access to the sink. Rejections are
submitted too; invalid call evidence that emits no receipt does not advance the
count. Submission occurs after the actual outcome and bounded ring retention,
before returning the receipt. Once a submit fails, the manager latches that
failure and does not retry missing evidence or submit later receipts to that
failed segment. The independent ring continues to reflect real model operations.

`recording_status()` separates `Disabled`, `Recording`, `Failed(error)`, and
`FinishRequested`. It observes asynchronous adapter failure even if no later
model operation occurs. A post-commit recording failure does not turn a successful
model operation into a rejected receipt, roll back the model, or suppress cleanup.
It also does not automatically gate later upgrades: the application must decide
its audit-loss admission policy, while rollback and unload remain available.
Detailed I/O failures and final durability remain on the separately owned task.

`finish_recording()` first requires both model slots to be empty, so unload
outcomes cannot be omitted from the sealed manager lifecycle. A premature request
with live slots leaves admission open for cleanup. On an empty recorded manager,
finish closes future deployment operations permanently, including when sealing
fails; a sealed prefix cannot subsequently be represented as the whole source
history. There is no live-model checkpoint, sink replacement, or segment rotation
in this API. `FinishRequested` is never promoted to durable success by the manager;
the caller must collect the task. Dropping without finish aborts the producer.
Unrecorded managers retain their previous behavior.

```rust,ignore
let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
let (recorder, mut task) = spawn_deployment_recorder::<4096>(
    file, LaneCapacity::new(64)?, episode, generation, model, coordinator,
)?;
let mut manager = ModelDeploymentManager::<Backend, 16, 64>::new_recorded(
    model, coordinator, Box::new(recorder),
)?;
// Use normal load/upgrade/rollback/unload operations; receipts forward themselves.
// Observe manager.recording_status() independently from each operation outcome.
// After both slots have been explicitly unloaded:
manager.finish_recording()?;
// From the non-control supervisor, on later polls:
if let Some(persisted_count) = task.try_join()? {
    // This segment's footer synchronization is now acknowledged.
}
```

This opt-in API connects automatic manager handoff to actual background file
writing. Existing executable bootstraps have not been changed to enable
recording by default or select a filesystem destination. Direct manual producer
use remains available for standalone callers. Unified physical/model Episode bundles, recorder admission
policy, authenticated artifacts, segment rotation, and production soak tests
remain separate work. A subsequent [Episode archive increment](audit-0.6-episode-archive.md)
now bundles one execution with optional identity-matched deployment history and
adds an explicit supervised physical export, but does not yet wire a model
deployment bootstrap into the executable worker.

The manager implementation was reviewed at its 1,000-line threshold. It remains
the existing two-slot lifecycle owner; recording state and forwarding are kept
in a small private implementation file within the approved model boundary, with
no transport, I/O, or new architectural layer in runtime. Behavioral tests have
their own implementation file, reusing the existing runtime fixtures.

## Behavioral evidence

Tests gate the worker inside header synchronization while filling the producer
lane, proving submission/finish do not wait for disk and that overflow never
overwrites or leads to a successful seal. Further cases cover producer/task drop,
source gaps, segment limits, bad final counts, asynchronous domain validation,
header/receipt/footer synchronization failures, panic, one-shot result collection,
and 100 final-push/producer-abandonment races. A real-file worker finalizes,
synchronizes, closes, and reopens a stream whose receipts match exactly.

Six manager tests additionally cover success/rejection forwarding, ring overwrite,
identity binding, asynchronous failure observation, failed handoff with preserved
commit and available cleanup, invalid operation evidence, and terminal finish.
Four worker integration tests exercise the actual manager/recorder/file
composition: exact load/upgrade/rollback/unload history and rollback attribution,
finite segment exhaustion preserving a successful upgrade, manager abandonment
yielding an unfinished prefix, and task abandonment becoming immediately visible.
The integration uses deterministic model backends, not native inference or hardware.

Reproduce the new targeted checks with:

```bash
cargo test -p kinetra-runtime recording_tests
cargo test -p kinetra-worker --test deployment_recording
```

Workspace formatting, all-target compilation, Clippy with warnings denied, and
the full workspace test command passed. The run reported 682 test cases; four
optional native ONNX cases returned early because the runtime library is not
configured. Rust 1.85.0 compilation, warning-free API documentation, the runtime
ownership compile-fail doctest, architecture metadata, and offline dependency
checks also passed. The excluded MuJoCo shared-worker Clippy build passed with
`DOCS_RS=1`; this is compilation evidence, not native simulator execution.
