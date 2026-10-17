# Gripper policy, safety and permit entry clocks

Date: 2026-09-08.

## Execution contract

`GripperExecutionOrchestrator::dispatch_observed` now samples a bounded,
nonblocking caller-owned execution clock at policy, command-safety and permit
entry. Each sample follows preceding event recording. The existing fixed-time
API and the observed API share one private dispatch implementation, including
policy, safety, finite permit consumption, device acknowledgement, observation,
verification and terminal evidence.

An optional session lease is rechecked at each sampled stage. Exclusive expiry
records `WatchdogExpired` and enters the existing controlled-stop fallback;
no primary command is dispatched. Mixed session/execution clock domains are
rejected before policy evaluation or the clock callback. The deterministic
fixed-time API retains its explicit external watchdog contract.

Fallbacks selected by session expiry, command interruption or permit reserve
sample their own command-safety and permit entry times. The HAL independently
samples actual dispatch time after permit-use recording and checks exclusive
permit expiry. Delayed safety therefore evaluates actual state freshness;
delayed permit use cannot use a previously supplied earlier instant. A foreign
or regressed stage clock retains a stage-specific failure at the last recorded
causal boundary, without inventing a new timestamp or dispatching a command.
Fallback clock or authorization failure remains `FallbackUnavailable`.

A direct fixed-time fallback also validates the local event/acquisition boundary
before clearing a pending observation attempt. Previously a rejected backdated
fallback could discard an unrecorded read before event chronology rejected it.
This fix preserves the attempt and avoids a second read or hidden result change.

## Behavioral evidence

Seven new tests cover exact sampled policy/safety/permit event times and completed
replay; foreign and regressed clocks at every normal stage; state becoming stale
between policy and safety; independently sampled stop stages; exact normal permit
expiry; failed fallback safety clock; fallback permit regression, foreign clock
and exact expiry; session expiry at each stage; and foreign-session rejection
without callback, policy, new event or device access. The existing pending-read
cancellation test now also calls the direct fallback API with a backdated start
and proves the attempt survives.

Normal and failure paths assert actual device call counts, exact terminal stage,
reason and time, plus causal replay. Successful session-stop tests observe and
verify the stop before retaining `SessionEnded` cancellation.

## Scope and architectural review

Samples are stage-entry evidence, not computation completion measurements.
This does not qualify a blocking HAL, native scheduling, bus latency, hardware
watchdog, physical stopping or hard real-time operation. Admission still uses
explicit supplied timing. Standalone cancellation/watchdog/resource-tick APIs
retain their fixed-time contracts. There is no new independently configured
policy soft deadline in this change. Executable gripper scheduling and live
hardware acceptance remain open.

No module tree, crate, dependency graph, public protocol or device ownership
boundary changed. The existing large gripper execution file retains one shared
normal/fallback path; new helpers only sample time and check the admitted local
session. All work and storage are bounded, with no backend wait, unsafe Rust,
control-path allocation or global mutable state. Further structural splitting
remains a separate architecture decision.

## Repository qualification

Formatting, all-target workspace checking, warnings-denied Clippy, all 923
workspace tests in 28 groups (zero ignored), warnings-denied runtime API
documentation and the 12-crate architecture metadata check passed. The test
run explicitly supplied the previously qualified ONNX Runtime 1.23.2 library.
Local logs are `/tmp/kinetra-gripper-stages-tests.log` and
`/tmp/kinetra-gripper-stages-docs.log`. The excluded MuJoCo suite and physical
hardware were not exercised in this qualification.
