# Single-joint policy and two-stage safety foundation

Date: 2026-09-08. Implements part of the approved
[single-joint module boundary](proposal-0.6-single-joint.md).

`kinetra-runtime::JointSafetyRuntime` now binds an exact device, typed joint
limits, one safety rule and a nonzero command holding interval. It owns no
device handle, queue, thread or external dependency. Its work and storage are
constant and allocation-free.

Intent safety rejects foreign devices, future/foreign-clock or expired state,
out-of-range measured position, excessive signed speed/current magnitude, and
out-of-range semantic targets. Findings retain the actual evaluation timestamp,
source and version. Electrical-current excess is a `DeviceUnhealthy` finding;
it does not imply measured torque or contact force.

The position-seeking rule policy produces symmetric bounded velocity from
target error and the holding interval. An exact target produces explicit Stop,
including when measured velocity is nonzero. This is a command candidate, not
proof of arrival. Arithmetic overflow in target subtraction fails closed.

Command safety independently checks feedback and candidate speed. Travel
lookahead includes the initial position and both candidate and measured velocity
over the full holding interval. Acquisition age expands every tested endpoint
by maximum-speed times age in both directions. This prevents inward commands
from masking an uncertain out-of-range initial position or continued outward
motion. Non-finite projections fail closed.

Explicit Stop can pass with stale/unhealthy feedback from the bound device;
zero-velocity ordinary candidates do not bypass state validation. Stop still
requires a coherent evaluation clock, authority, finite permit use and eventual
measured outcome. No submission, ACK or stop completion is fabricated here.

## Evidence and remaining qualification

Nine runtime behavioral tests cover signed policy output, exact-target stopping,
target rejection, both signs of measured health violations, policy-output
rechecking, outward momentum, acquisition-age uncertainty, exclusive freshness,
foreign clocks/devices, zero holding interval and extreme finite arithmetic.

`cargo fmt --all -- --check`, workspace all-target check and Clippy with denied
warnings, and architecture metadata validation passed. The initial workspace
test run reported `EvidenceInterrupted` / `ProtocolFailure` in the existing
`workspace_clamping_retains_terminal_evidence_across_the_process_boundary`
test. Its standalone rerun, all 39 supervised process tests and a subsequent
full workspace run passed. This intermittent failure is not fixed or explained
by this joint foundation; retain it for process/terminal-evidence investigation.
Logs: `/tmp/kinetra-joint-safety-tests.log`,
`/tmp/kinetra-joint-safety-clamping-recheck.log`,
`/tmp/kinetra-joint-safety-process-recheck.log`, and
`/tmp/kinetra-joint-safety-tests-recheck.log`.

The lookahead is a software envelope calculation. It assumes commissioned
maximum speed bounds movement since acquisition and that the execution/device
owner enforces the configured holding interval. Acceleration, braking distance,
serial handoff latency and physical stopping remain unqualified. The joint
orchestrator, Skill/authority assembly, stop/ACK/verification phases, typed
event replay and hardware owner integration remain to be implemented. Neither
the wire protocol nor the public Agent adapter exposes this new helper.
