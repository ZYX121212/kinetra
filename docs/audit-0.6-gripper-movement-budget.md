# Independent gripper state and bounded execution budget

Date: 2026-09-08.

## Problem and resulting behavior

The portable gripper worker previously initialized the simulated jaw width from
its requested target. A successful Open or Close receipt therefore did not prove
movement. It also ignored the invocation budget when choosing permit expiry and
settlement timing.

The fixture now starts at 40 mm independently of Open, CloseToWidth or Hold.
Initial semantic admission completes within 12.5 ms of simulation time so even
the accepted 100 ms minimum budget can enter the trusted path. Normal dispatch
begins at 15 ms; its final dispatch sample is 18 ms. Permit/actuator-lease expiry
is the invocation budget plus a 100 ms stop-recovery reserve. The authority grant
covers that finite interval.

The deterministic device advances using its existing constant-speed dynamics
at a fixed observation boundary 20 ms before the execution deadline. This is
one bounded simulation update, not a sleep, repeated integration loop or host
clock relabeling. With a one-second budget, the 40 mm opening or closing movement
at 50 mm/s reaches the target before observation; Hold preserves 40 mm and
applies the requested bounded force. Verification is retained before the deadline.

If the observation still shows motion, the next cycle reaches the exact execution
deadline and enters controlled-stop recovery. The original moving observation
remains recorded. A new stop goes through command safety, finite permit use,
dispatch and acknowledgement, then receives its own stationary observation and
verification. Only then is a Policy/DeadlineExceeded failure retained. Physical
recovery can finish after the task budget, within the separate permit reserve;
that is not successful task completion or an extension of the requested task.

## Runtime boundary

`expire_observed_execution` operates only on an observed primary execution.
It validates that the deadline lies inside the permit with a nonempty recovery
window, detection follows the deadline, recovery follows detection, and local
causal time does not regress. It cannot replace an existing fallback. The method
uses existing DeadlineExceeded and controlled-stop evidence and shares the normal
fallback/observation/verification path. No public protocol fields or parent
validation rules were relaxed.

## Behavioral evidence

- Runtime tests prove exact-boundary timeout, physical stop dispatch, verified
  failed receipt and complete causal replay. Invalid, foreign-clock, premature
  and backdated boundaries preserve the original observation with no new event
  or device call. A deadline cannot supersede an existing stop.
- Worker-owner tests start all cases at 40 mm, prove Open reaches 80 mm, Close
  reaches 0 mm and Hold remains at 40 mm. A 100 ms Open request retains a moving
  partial-width observation, then a stationary stop observation and timeout.
- A real supervisor/worker test sends that short request, receives both
  observations and exact timeout evidence, runs full runtime causal replay,
  round-trips the episode archive and reaps the worker cleanly.
- Existing normal supervised gripper completion, cancellation and preallocated
  terminal-buffer ownership tests remain part of qualification.

## Limits and structural review

The simulator advances explicit virtual time in bounded steps and does not pace
physical hardware or implement a live control scheduler. The task budget is
simulation-domain time; the session still has its separately checked host-clock
lease. Hardware feedback, bus latency and independent stopping remain unqualified.
A real driver must not copy this simulated time jump or infer arrival from targets.

The worker assembly selects the demo timing and fixture. Deadline evidence,
permit checks, stop authorization and outcome semantics remain in runtime/core.
Implementation stays inside existing modules and dependencies. The large worker
and gripper runtime files retain their current owner boundaries; no structural
split was performed. This adds no unsafe Rust, control-path allocation, new
transport or actuator access for Agent/Skill/Model code.

## Repository qualification

Formatting, workspace all-target compilation, warnings-denied Clippy, all 928
workspace tests across 28 groups (zero ignored), runtime API documentation with
warnings denied, and 12-crate architecture metadata passed. Full testing included
38 supervised process cases and used the previously qualified ONNX Runtime
1.23.2 library. Logs are retained in `/tmp/kinetra-gripper-movement-tests.log`
and `/tmp/kinetra-gripper-movement-docs.log`. The excluded native MuJoCo suite
and physical hardware were not tested in this follow-up.
