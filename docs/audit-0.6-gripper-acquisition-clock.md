# Gripper acquisition clock and retained completion

Date: 2026-09-08.

## Contract

`GripperExecutionOrchestrator::observe_observed` now samples a caller-owned,
bounded, nonblocking execution clock before and after one bounded HAL read.
The observation retains its device timestamp; recording uses the completion
sample. The entry instant must follow both the device acknowledgement and the
latest locally recorded event.

An incoherent completion clock retains a fixed-size attempt containing acquisition
start and the exact read result, including failure. Both observation entry APIs
refuse another read while this attempt exists. `finish_observation_observed`
requires no device handle and records that retained result after clock recovery.
It cannot convert an original read failure into success because the device later
recovers. `pending_observation_started_at` exposes the retained causal boundary,
not a physical outcome or safety claim.

Every gripper event now follows the latest local record and any unrecorded
acquisition start. Thus backdated cancellation cannot overwrite an outstanding
attempt. A valid replacement fallback dispatch supersedes it and requires a
new observation of the stop. Verification cannot backdate itself before the
actual observation record merely because sensor source time was earlier.

Replay accepts delayed `GripperObserved` occurrence times across intervening
heartbeats while preserving globally ordered record times and the evidence
high-water mark. Device identity, observation-after-ACK, event scope and phase
remain enforced. Schema bytes are unchanged; older validators that imposed total
source-time order may reject these now-supported deferred streams.

## Behavioral evidence

Four new regression tests cover:

- Entry-clock regression and foreign clocks without any HAL read; absent
  completion without any clock callback.
- Successful and failed reads retained across regressed or foreign completion
  clocks, repeated recovery rejection, both duplicate-read entry points, exact
  original source time, and terminal/completed causal replay.
- Backdated cancellation rejection, retained-attempt preservation, replacement
  stop dispatch, a new physical observation and terminal cancellation replay.
- An intervening session heartbeat, rejection of recovery before that heartbeat,
  deferred recording of the earlier observation, and rejection of verification
  that attempts to rewind the local clock.

Existing fixed-time invalid-source and normal/fallback dispatch tests continue
to exercise the common observation validator. No alternative safety or receipt
path is introduced.

## Scope and remaining qualification

This adds host-clock integration points, tested with deterministic callbacks.
It does not qualify a live gripper driver, bus transfer latency, physical stopping,
host scheduling, hard real-time behavior, or recovery from process death. The HAL
must remain bounded; this API does not make blocking device I/O safe for control.
Policy/safety/permit stage sampling was subsequently added in the
[stage clock qualification](audit-0.6-gripper-stage-clock.md); executable
gripper scheduling remains open.
Recording loss retains its existing explicit bounded-history semantics and is
not certified persistent storage.

The implementation stays within the existing gripper execution and replay
modules, with no crate, module-tree or dependency changes, no unsafe code,
unbounded retry, allocation on acquisition, device access for agents or models,
or new transport. The existing large execution module was reviewed: these
methods share its one pending-dispatch owner and common finalization path;
structural decomposition remains a separate architecture decision.

## Repository qualification

Formatting, all-target workspace compilation, warnings-denied Clippy, all
916 workspace tests across 28 groups (zero ignored), warnings-denied runtime API
documentation and 12-crate architecture metadata checks passed on this host.
The workspace test run explicitly used the previously qualified ONNX Runtime
1.23.2 native library. Logs are retained at
`/tmp/kinetra-gripper-acquisition-tests.log` and
`/tmp/kinetra-gripper-acquisition-docs.log`. The excluded native MuJoCo suite and
physical hardware were not tested by this change.
