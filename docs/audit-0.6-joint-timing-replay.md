# Reconstruct joint holding and Stop completion budgets

Date: 2026-09-11.

`JointReplayConfig` binds independent commissioned verifier limits to nonzero
holding and Stop budgets. `CausalReplay::replay_joint_with_timing` uses this
configuration; the recorded stream cannot choose its own budgets. A normal arrival
Stop cannot activate through the older verifier-only entry point without timing
configuration. That entry point still supports isolated numerical outcome checks.

Holding expiry is reconstructed from the original primary command-safety time,
not the latest observation, lease renewal or Stop submission. The recorded arrival
Stop completion deadline must exactly equal the minimum of submission plus Stop
budget, holding expiry, original proposal deadline and current recorded session
expiry. Overflow, foreign clock or missing lease evidence fails. The reservation
must also cover session expiry plus the independently configured Stop budget.

Configured replay rejects primary writes at or beyond holding, session or proposal
expiry. Normal verified completion cannot cross holding or session expiry, including
an execution whose primary command is already Stop. The independently reserved
Stop keeps its separate physical-write window; a missed movement deadline does
not disable a legitimate stopping action. Its late completion still cannot be
reported as timely success.

The complete two-command replay test now supplies independent timing and includes
incorrect holding/Stop budgets and a primary write exactly at holding expiry.
A verifier-only replay rejects normal Stop activation. Zero budgets are rejected
at construction. Existing target, lineage, ACK and completion-window cases remain.

This does not yet persist commissioned setup in the episode or automatically emit
the entire execution stream. Callers must supply the actual trusted configuration;
wrong externally supplied limits are not authenticated by this API. Full fault and
cancellation replay, hardware qualification and the intermittent worker early-exit
root cause remain open. No protocol schema or dependency changed.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, and 1028 tests in 28 groups. Both
native-library variables selected qualified ONNX Runtime 1.23.2; no tests failed
or were ignored, and no native skip diagnostics occurred. All 39 supervised-process
tests passed. Log: `/tmp/kinetra-joint-timing-replay-tests.log`.
