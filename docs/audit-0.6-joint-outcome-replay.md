# Recompute joint outcome evidence with independent verifier configuration

Date: 2026-09-11.

`CausalReplay::replay_joint` accepts commissioned `JointVerifier` configuration
from its caller, outside the event stream. It retains the exact acknowledged
command and observed joint state, and recomputes `VerificationCompleted` from
the original typed target. It uses the same numerical verifier as live execution.
The log cannot supply more permissive tolerances to validate itself.

The reconstructed conclusion must match the recorded conclusion. Success also
requires an explicit Stop command and verification before the original proposal
deadline. Zero velocity does not substitute for Stop. Source and minimum state
version remain bound to the command-safety evidence. The verifier checks device
identity, ACK/observation/verification chronology, exclusive state validity,
travel limits, electrical current, stationarity and target tolerance. Correctly
recorded outcome mismatches remain mismatches rather than becoming successes.

The ordinary unconfigured replay entry point now rejects joint outcome completion
instead of trusting its conclusion. The configured entry point rejects non-joint
streams. Fallback outcome comparison uses a stationary goal and the existing
fallback causal checks; this does not yet qualify the complete asynchronous joint
fault/automatic-Stop event sequence.

Behavior tests run through the public stream validator using a full semantic and
trusted-command prefix. Cases include a valid arrival, a genuine target mismatch,
false success for wrong position/motion/overcurrent, source/version substitution,
stale feedback, zero-velocity masquerading as Stop, proposal expiry, a false
mismatch conclusion, absent verifier configuration and wrong configured device.

Remaining work: automatic recording from JointExecution, complete two-flight
arrival/fault replay, and retention of the execution's holding/completion contract
for independent deadline reconstruction. Current numerical comparison proves one
fresh sample only, not a dwell interval, braking distance or certified safety.
No protocol schema, dependency or device API changed. Physical hardware remains
unqualified.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, and 1021 tests in 28 groups with zero
failures or ignored tests. Both native-library variables selected qualified
ONNX Runtime 1.23.2; no native skip diagnostics occurred. All 39 supervised-process
tests passed. Log: `/tmp/kinetra-joint-outcome-replay-tests.log`.
