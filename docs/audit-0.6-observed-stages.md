# V0.6 observed decision-stage execution

## Contract and integration

The fixed `MotionCycleTiming` API remains appropriate for deterministic simulation.
It cannot measure time spent evaluating a policy, checking command safety or
recording preceding evidence. New observed APIs sample a bounded, caller-owned
clock at each decision-stage entry instead of requiring future timestamps:

- `MotionExecutionOrchestrator::dispatch_observed` evaluates a rule;
- `dispatch_model_observed` selects an already completed model receipt or rule;
- `MotionControlLoop::cycle_with_observed_dispatch` supervises rule execution;
- `cycle_with_observed_model_result` supervises available model selection;
- `cycle_observed_without_model_result` abandons pending selection locally and
  evaluates the current rule without a backend wait.

All paths use the same policy-selection, command-approval, finite-permit and HAL
implementations. The prior duplicated ordinary/model approval-to-dispatch flow is
consolidated; the fixed/observed parity test checks identical complete event
prefixes when timestamps agree. A private per-call clock enum owns no thread,
queue or backend and adds no allocation or global state.

The first sample is the policy evaluation/selection entry. `PolicyProduced` uses
that decision time, **not a claimed computation completion time**. After that
event is recorded, the next sample enters command safety. After its decision is
recorded, another sample precedes finite permit use. The adapter separately
samples its dispatch boundary and rechecks exclusive permit expiry. No model
completion or sensor observation timestamp is relabeled.

Observed execution rechecks session expiry and the configured policy deadline at
the command-safety and permit boundaries. Thus policy or safety work that crosses
those boundaries cannot continue the normal action. Watchdog expiry retains its
priority over simultaneous policy expiry. The existing typed trigger, controlled
stop and verification path handles these cases, rather than silently abandoning
physical state or treating absence of dispatch as a verified stop.

Physical fallback samples its own command-safety and permit entry times. This
applies to command interruption, permit reserve, model rule failure and observed
supervisor emergency/watchdog/cadence stops. A tick's fallback start is still a
lower bound; its prefilled later stage times are not used by the observed mode.
Those later stages are sampled. The original fixed APIs retain their scheduled
semantics, including explicit cancellation/degraded-recording APIs that do not
opt into the new observed dispatch methods.

The actuator-owning loop retains mandatory supervisor priority before model or
operation validation. It never feeds cadence with later stage completion/ACK
times. Actual recorded/ACK times advance the local event floor, while the supplied
tick remains the cadence anchor; a later tick detects an overlong cycle. No
additional backend call, wait, sleep or unbounded retry is introduced.

## Failures and replay

Clock samples must follow both their local lower bound and the latest evidence,
in the same domain. An invalid sample terminalizes without calling the device or
allowing a partially recorded candidate to retry. The terminal uses the last
recorded causal boundary, not an invented actual failure time. Policy, command
and permit faults use existing stage-specific failure receipts; stop-path faults
use `FallbackUnavailable`. Those existing wire reasons do not distinguish every
clock-fault subtype. Recorder failure prevents later stages and retains the
existing recording-failed halt contract.

The observed mode requires one execution/watchdog clock domain. Existing explicit
cross-domain lease support remains available through fixed/source-clock APIs;
this change neither estimates an offset nor silently reuses a one-time clearance
at later actual stages. Callers still own the authenticity/boundedness of their
clock and current state source.

Replay now accepts policy-deadline and watchdog-expiry triggers after policy
production or command approval, before permit use. These are newly observable
mid-cycle safety boundaries. The permission is specific to an uncommitted normal
candidate: it does not extend past permit use or allow a weaker policy deadline
to restart an already active stop. Trigger time/deadline checks, exact cause,
fallback identity, permit accounting, ACK, observation and terminal verification
remain required. Wire shapes and schema bytes are unchanged, but old replay
implementations can reject these new valid sequences.

## Qualification

Eighteen added tests cover separate stage samples, fixed/observed parity, state
expiry before command safety, deadline checks at both inter-stage boundaries,
watchdog priority, independently sampled stop/reserve use, expiry before HAL,
clock faults at all stages, recorder exhaustion, mixed-clock rejection, and
forged replay triggers after commit or within fallback. They also exercise all
five observed APIs, including real control-loop ownership, sampled supervisor
stops, unchanged cadence, deferred model occurrence time, model safety clamping,
local abandonment and emergency preemption of missing model state.

The focused runtime library suite passes 396 tests. The full workspace suite
passes 862 tests across 26 test groups, including the 18 added regressions.
Formatting, all-target workspace check, warning-denying Clippy, Rust 1.85.0
all-target check, warning-denying rustdoc, and the runtime compile-fail doctest
also pass. Protocol generation matches committed DTOs byte-for-byte using
libprotoc 35.1; architecture metadata validates all 11 crates; offline cargo-deny
checks pass. The excluded MuJoCo worker passes all-target Clippy with `DOCS_RS=1`;
this is compilation coverage, not native MuJoCo execution qualification.

The workspace test run used the previously qualified ONNX Runtime 1.23.2 native
library, whose SHA-256 was rechecked as
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
These new stage clocks and model results are deterministic fixtures, not new
live HAL/native inference timing qualification.
Logs: `/tmp/kinetra-observed-stages.94a9H9/`.

## Remaining vision and review

Decision entry is not computation completion or hardware acceptance. This API
does not make a blocking policy/clock/device safe, impose hard-real-time bounds,
or make dispatch atomic with the last check. Snapshot freshness is evaluated at
command safety; a complete action-validity/handoff contract must additionally
address expiry after that decision and before device acceptance. Source model
health and lifecycle eligibility also still need the full live composition.
Observation already has its separate sampled acquisition/recording API; final
verification/admission and explicit cancellation timing are not all converted
into automatically observed stages by this change.

The executable remains rule-driven on its deterministic simulation clock. Native
model work uses host observations on its separate bounded model task. The next
integration requires a coherent live-clock simulation/device adapter, scheduling
and real request/result wiring; predeclared simulation times must not be relabeled
as host time. The broader perception/Agent/hardware/resource/SDK/deployment vision
is not declared complete.

The Rust skill prompted size/ownership review of the 1,751-line orchestrator,
1,136-line control loop and 844-line fallback module. They remain the existing
execution-state-machine and supervisor boundaries; shared approval and fallback
implementations avoid a second set of safety rules. The 197-line observed helper
is an ordinary implementation file inside that boundary. Test fixtures remain
in the existing orchestration test modules. No crate, architectural directory,
dependency, transport, unsafe block or mutable global was introduced.
