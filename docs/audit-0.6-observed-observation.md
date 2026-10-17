# V0.6 actual acquisition time and deferred causal evidence

## Why this is required for live model execution

The shipped worker's deterministic simulation uses predeclared stage times.
The previous `observe(device, recorded_at)` API also required recording time
before the device read. A device that samples a fresh timestamp during that read
can therefore legitimately return an observation later than the caller's proposed
recording time. Substituting a predicted future timestamp would hide actual
delays; changing the source timestamp would lose provenance.

Separately, model dispatch recorded `ModelInferenceCompleted` at the backend's
completion time. An intervening local heartbeat could already have been recorded
later, so a valid asynchronous result failed local chronology on collection.
Replay likewise treated every evidence timestamp as one total order, incorrectly
rejecting a retained stopped observation acquired before a later cancellation.

These are prerequisites exposed by tracing the native inference handoff into
the actuator-owning execution path, not a claim that the whole clock integration
is now complete.

## Actual-time observation contract

`MotionExecutionOrchestrator::observe_observed` samples a caller-owned bounded,
nonblocking execution-clock callback before and after a synchronous device read.
Entry must follow the dispatch acknowledgement and latest local record. The
recorded event uses actual completion time; the `MotionObservation` and its source
timestamp remain unchanged. A foreign source clock is rejected rather than
retimestamped into the host domain.

The current `PendingDispatch` owns at most one fixed-size observation attempt,
including the original read's success/failure and acquisition start. If the
completion clock regresses or changes domain, no physical observation event is
invented and the attempt is retained. Both the fixed-time and new acquisition
APIs refuse another read while it is pending. `finish_observation_observed`
samples a fresh recording time and finalizes that exact result without a device
handle or second read. A failed read cannot become success merely because the
device has recovered by the time recording resumes.

A replacement fallback dispatch supersedes the old pending observation. Adopting
an already-dispatched stop for cancellation keeps its original observation and
verifies that same stop. Direct orchestration record/termination paths reject
timestamps earlier than an unrecorded acquisition start. Recorder failure instead
halts execution under the existing loss contract and clears active state; this
is not a clock-recoverable condition. A process crash before completion recording
still leaves physical evidence incomplete.

`MotionControlLoop::cycle_with_observed_observation` uses the existing mandatory
supervisor and phase dispatcher. It either acquires once or resumes the retained
completion. Emergency, watchdog and cadence triggers can preempt it without
calling the observation clock or device observer. Acquisition cannot start before
the current tick. The actual completion advances the local event-time floor but
does not move the supervisor tick forward: an overlong read is recorded honestly
and the next tick detects its cadence miss. Clock-error cycles restore the prior
cadence checkpoint while retaining the acquisition-time floor. There is no new
idle operation, wait, queue, backend handle, allocation or unbounded retry in
these control APIs. HAL reads must still be bounded; this does not make a blocking
sensor driver real-time safe. Supervisor fallback timestamps remain caller-supplied.

## Deferred event recording and replay

Model completion is now recorded at the supplied policy selection/collection time,
preserving the backend occurrence time inside its existing typed receipt. Wire
fields and schema bytes do not change. Older replay implementations that require
total evidence-time order can still reject these valid deferred streams; identical
schema bytes do not claim semantic compatibility with those older validators.

Replay permits only motion `Observed` and `ModelInferenceCompleted` events to
carry occurrence times earlier than unrelated prior evidence. It still enforces:

- globally ordered record times and unique/contiguous event identities;
- the exact replay phase, device identity and observation-after-ACK relation;
- exact model request/receipt identity, eligibility, completion-after-request and
  the exclusive inference deadline;
- the maximum previously observed evidence time for later control decisions.

Thus a delayed observation does not rewind the later verification floor, and a
deferred model receipt does not rewind the policy-selection floor. Cross-domain
comparisons continue to fail. Completion-before-request is now checked explicitly
against the retained input, including a forged output produced from an earlier
request reusing the same inference identity. Other evidence kinds retain their
existing ordering requirements; this is not a general reorder buffer or arbitrary
out-of-order event acceptance. Deployment replay still checks the active revision
over the entire request-to-selection interval.

## Qualification

Twenty added behavioral tests cover actual recording vs source occurrence,
entry/completion clock faults, read-once recovery of success and failure,
replacement vs adopted-stop cancellation, direct event-time fencing, recording
exhaustion, intervening heartbeats, supervisor priority, cadence after a long read,
deferred model selection with deployment-history replay, and forged causal times
and expired model results. The first adopted-stop replay test exposed the total-
order defect described above; the resulting targeted and complete runtime unit
suite passes all 354 tests. Initial compilation/lint diagnostics were corrected
before final qualification.

Final sequential qualification passes **820 workspace tests** across 26 groups,
including the existing seven native ONNX-dependent cases and all 37 supervised
process tests. Formatting, all-target compilation, warning-denied Clippy, Rust
1.85.0 compilation, warning-denied API documentation, the runtime compile-fail
doctest, byte-for-byte DTO regeneration with protoc 35.1, 11-crate architecture
metadata and offline dependency checks pass. The excluded MuJoCo worker passes
`DOCS_RS=1` Clippy only; this does not add native simulator or hardware qualification.
Logs are retained in `/tmp/kinetra-observed-observation.BuVHdl/`. The qualified
ONNX Runtime 1.23.2 macOS arm64 library was explicitly supplied to the full test
run; no additional native path is claimed beyond the cases actually executed.

## Remaining work and structural review

The executable still runs rule-driven motion on its deterministic simulation
timeline. These new observation tests use explicitly scripted execution-clock
samples, not a new native sensor or hard-real-time timing qualification. The
model thread already uses host observations; policy, safety, permit and dispatch
need an actual-time execution path and a coherent live simulation composition
before connecting the two. No clock offset is guessed and no simulation timestamp
is relabeled. Native crash isolation from a real actuator process, hardware
qualification and the broader Physical AI vision remain open.

The Rust skill triggered size and ownership review: the approximately 1,000-line
control-loop file still owns one actuator and one common phase/priority path.
The phase dispatcher is intentionally retained with an explicit lint rationale;
observed read/recovery helpers live in an ordinary private implementation file
inside existing orchestration. The large orchestrator reuses the same final
observation validation and state transitions for fixed and actual timing. Tests
are separate fixture files. No crate, dependency, transport, new architectural
layer, unsafe Rust or mutable global was introduced; restructuring existing
ownership boundaries still requires architecture approval.
