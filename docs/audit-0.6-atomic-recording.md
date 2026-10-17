# Atomic bounded event batches

Date: 2026-09-11

The existing recorder overwrites its oldest event at capacity and exposes loss.
That remains the single-event contract. `record_batch` adds a separate append
operation for already constructed evidence: validate the entire batch first,
then append without overwriting. Previously lossy history, insufficient unused
slots, another Episode, noncontiguous sequences, and exhausted sequences all
reject without changing any event, sequence, or loss counter. Empty batches are
no-ops. The final representable sequence remains usable exactly once.

`next_sequence` exposes the starting sequence for constructing a batch. Callers
must retain exclusive access through preparation and append; stale sequence
assignments are rejected. The operation allocates no storage, performs work
linear in batch length bounded by unused recorder capacity, and does not wait.
Single-event and batch commits share the same private storage operation.

Individual events must already pass `ExecutionEvent::new`. This API does not
validate the whole execution narrative, event-ID uniqueness, cross-event time
ordering, or physical success; those remain causal replay responsibilities.
Atomic means error-atomic within this in-memory recorder, not durable storage
or protection against process termination. It does not itself generate joint
events or capture runtime transitions.

## Qualification

- Formatting, workspace all-target check and warnings-as-errors Clippy passed.
- Architecture metadata check passed for all 12 declared crates.
- Workspace all-target tests: 1,033 passed in 28 groups; zero failed or ignored.
- Both native ONNX library variables selected the qualified 1.23.2 library;
  zero native skip notices. Test log: `/tmp/kinetra-atomic-recording-tests.log`.
- New tests exercise exact-capacity append after an ordinary event, unchanged
  storage address, late batch errors, preservation of existing history,
  sequence overflow with recovery, final sequence use, and existing loss.

The recorder file now has 623 lines including its unit tests. It still owns one
bounded in-memory recording responsibility; this change introduces no module,
crate, dependency, transport, or device ownership boundary.

## Remaining integration

Joint execution must emit preparation, dispatch, acknowledgement, observations,
arrival Stop and terminal evidence at their actual transitions. Retrospective
success-only synthesis is insufficient: accepted authority may predate request
admission, and a final lease snapshot cannot reproduce intermediate renewals.
The recording path must preserve these times and transitions, and recording
failure must not prevent the reserved physical Stop. Automatic joint recording,
fault-path replay, and actual hardware qualification remain unfinished.
