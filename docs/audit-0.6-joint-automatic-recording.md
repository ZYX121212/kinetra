# Automatic bounded joint execution recording

Date: 2026-09-11

`JointExecution::start_recorded` now creates a dedicated episode before primary
submission and attaches capture to the actual execution methods. It records the
thirteen preparation events, accepted device dispatch/ACK pairs, every accepted
observation, every accepted lease renewal, normal-arrival Stop submission and
settled normal verification. Callers no longer manually assemble these normal
transitions. Repeated idle routing or completed supervision does not create extra
ACKs or terminal events. The original unrecorded entry point remains available.

The journal owns only preallocated event storage, identifiers and capture state;
there is no stored device handle, callback, service wait or transport. Capture
after startup allocates no storage. The setup API allocates the recorder and may
box a returned admission error. Each dispatch/ACK pair uses an atomic batch append.
Event IDs are sequence-derived and unique within this dedicated episode.

## Failure behavior

Startup rejects capacity below the shortest complete normal path: 17 events for
a primary Stop, 21 for a moving command and independent arrival Stop. Additional
observations and heartbeats require additional capacity. Capacity rejection
precedes device submission. Refused primary admission returns preparation history
alongside the original error and makes no physical dispatch claim.

No event is overwritten. The first recording failure freezes capture and must
accompany exported history. `successful_receipt` rejects an incomplete recording,
while completion routing, observations, supervision and explicit cancellation
remain operational. Tests exhaust storage before Stop submission and verify that
cancellation still physically stops the simulated joint. Another test leaves only
one slot for a Stop dispatch/ACK pair and confirms that neither event is appended.
A physical Stop receipt remains distinct from a successful recorded task.

Fault and cancellation event encoding is not complete. Such executions explicitly
latch `JointRecordingError::FaultPath`; they do not emit a normal successful
terminal event. Rejected completion operations similarly mark incomplete capture.
The underlying execution still retains its fault, completion and Stop evidence.
This change does not claim a replayable complete fault episode, durable recording,
worker integration or hardware qualification.

## Renewals and replay

Preparation previously reserved Stop authority only through initial lease plus
Stop budget, making every lease extension impossible through the prepared facade.
`with_stop_reservation_until` permits an explicit longer horizon. Preparation
requires at least the initial lease-plus-budget horizon and rejects an expiry
outside accepted authority. Renewal remains bounded by that reserve and never
extends the primary's original dispatch or holding deadline.

The automatic test retains two separate heartbeats before routing a delayed ACK,
then multiple acquired observations and the independent arrival Stop. Replay
accepts these original physical times without lowering its time high-water mark.
Deferred dispatch, ACK and verification handling is confined to typed joint
executions and retains action, permit, ACK and numerical outcome checks.
Consecutive joint observations must retain source, nondecreasing acquisition time
and version, with identical data for a repeated version. Mutated observation
versions/sources and mismatched dispatch/ACK times fail replay.

## Qualification

- Formatting, workspace all-target check and warnings-as-errors Clippy passed.
- Architecture metadata validation passed for 12 crates.
- Workspace all-target tests: 1,043 passed in 28 groups; zero failed or ignored.
- Both ONNX library variables selected the qualified native 1.23.2 library;
  no native skip notices. All 39 supervised process tests passed.
- Final log: `/tmp/kinetra-auto-joint-recording-final.log`.

The implementation is an ordinary private file inside the approved joint module;
no crate, dependency, transport or protocol schema changed. Production recording,
execution and preparation files are respectively 233, 327 and 414 lines. The shared
simulation Skill fixture/test file is 1,116 lines; its size was reviewed under the
skill's test-fixture exception. It remains tests of this single prepared execution
path, sharing the same trusted fixture and real simulated device.

Remaining work includes recording fault/cancellation transitions and rejected raw
completion evidence, automatic response to recording degradation, durable export,
full fault replay, hardware ownership/transport qualification and joint worker
integration. The broad project goal remains incomplete.
