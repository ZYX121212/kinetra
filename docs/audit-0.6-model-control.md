# V0.6 actuator-owning model-result boundary

## Runtime integration

`MotionControlLoop` previously exposed only ordinary rule-policy dispatch.
Platform composition had to leave exclusive loop ownership to reach the
orchestrator's model request/selection APIs. It now offers three control-side
operations without exposing a mutable orchestrator or actuator:

- `request_model_inference` binds one typed request to the admitted execution,
  approved intent, exact snapshot and optional fixed state-view lineage. It
  records the request without calling a backend or feeding supervisor cadence.
- `cycle_with_model_result` accepts an already available typed receipt. The
  mandatory supervisor tick runs before selection; command safety, finite permit
  use, HAL authorization and dispatch remain the existing orchestrator path.
- `cycle_without_model_result` explicitly cancels selection of the pending
  request and uses its configured rule fallback. This neither waits for a model
  nor claims a backend failure, timeout or successful native cancellation.

The platform still owes the next supervised cycle after submitting a request.
It must not use request submission as a heartbeat or introduce a blocking wait
for a result. At a decision boundary it may take an available result or choose
local rule fallback. There is still at most one pending request and no idle
operation that silently disables motion observation, verification or supervision.
The platform must independently retire any abandoned worker result and preserve
unique inference identities; local selection cancellation does not stop native
work or replace a worker cancellation protocol.

## Priority and evidence rules

Supervisor emergency/watchdog/cadence triggers preempt model operation validation
and dispatch. Explicit execution cancellation and recording-degraded operations
ignore a supplied model result and preserve the existing controlled-stop path.
Model receipts cannot accompany observation or verification operations. Invalid
normal operations and missing/future results do not feed supervisor cadence;
the prior cadence checkpoint is restored using the existing loop error contract.

Model requests cannot predate the latest local event, including heartbeats, or
cross clock domains. Optional state-view provenance must match the snapshot
before recording. Completed outputs still require exact request/descriptor/state
lineage and eligibility evidence. A result that proposes excessive velocity is
clamped before HAL dispatch, exactly as in the existing model orchestrator.

Missing-result fallback records a `Cancelled` inference outcome at the local
decision time, including when the inference deadline has not expired. It does
not fabricate `DeadlineMissed` or `BackendFailed`. Existing unusable-receipt
classification remains authoritative if state or lineage is invalid. A late
response cannot replace the action that was already dispatched for the retired
pending request.

Review also found that `dispatch_model` could accept a substituted descriptor
whose fallback policy differed from the policy configured at request admission.
The actual rule implementation stayed unchanged, but its selection evidence
could be mislabeled. Dispatch now rejects `ModelFallbackMismatch` after urgent
cycle guards and before selection or HAL work; the original pending request can
still be resolved with its correct descriptor. This uses an existing typed error
and does not change wire failure enums or schema bytes.

## Qualification

Ten new behavioral tests cover immutable request provenance, single pending
ownership, non-feeding requests and failures, foreign/regressed clocks, unavailable
results before and after the deadline, explicit cancellation, emergency priority,
mandatory observation, descriptor substitution, command clamping and causal
replay. A learned-selection prefix is also joined to an active deployment
history and validates exactly one selected revision. These are deterministic
control-contract tests, not evidence of learned execution in the shipped worker.

Final sequential qualification passes **794 workspace tests** across 26 groups,
including the existing six native ONNX-dependent cases and 37 worker process
tests. Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API documentation, the runtime compile-fail doctest,
byte-for-byte DTO generation with protoc 35.1, 11-crate architecture metadata
and offline dependency checks all pass. The excluded MuJoCo worker passes
`DOCS_RS=1` Clippy only; native simulator/hardware qualification is not claimed.
Logs are retained under `/tmp/kinetra-model-control.ozAId2/`. Initial compile/lint
diagnostics were corrected before the final run; focused and full behavioral
tests passed without failures. No additional native worker policy path was
exercised by the newly added deterministic tests.

## Remaining integration and structural review

The executable still uses rule policy while its optional native model is
resident. Its physical event/state timeline is a deterministic simulation clock;
the observed model deployment manager uses the worker's monotonic host clock.
Passing one clock's timestamps as the other would lose provenance and misrepresent
native deadlines. Live handoff must preserve both meanings explicitly or place
model-enabled execution and inference on a coherent observed timeline. This turn
does not silently relabel simulated times or weaken the core clock checks.

Bounded worker request/result transport, live policy scheduling, native-worker
cancellation, default executable integration, physical hardware qualification
and the rest of the Physical AI vision remain open. No new thread, backend,
queue or wait is introduced on the actuator control path by these APIs.

The Rust skill prompted a size and ownership review. The existing control-loop
module remains responsible for the same single actuator owner; ordinary and model
cycles share one supervisor/phase/timing implementation. The existing large
orchestrator receives only the fallback-identity guard. Tests use a separate
test-only file with existing fixtures. No production module boundary, crate,
dependency, unsafe Rust or mutable global was added or moved. Structural splitting
of existing large files still requires architecture approval.
