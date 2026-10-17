# Bounded asynchronous joint command flights

Date: 2026-09-08. Implements the command/ACK/observation part of the approved
[single-joint boundary](proposal-0.6-single-joint.md).

`JointCommandFlight` consumes one unique permitted action and submits it once
through `JointDevice`. It checks bound device/verifier identity, goal envelope,
the actual owner clock against permit use, and exclusive expiry before queue
entry. Submission remains distinct from physical write; the owner must still
recheck its unique token at actual handoff. A queue refusal creates no flight.

The execution owner routes each bounded copyable completion to its action's
flight. ACK validation joins device, execution, intent and action identity,
submission/dispatch/ACK/reception order and exclusive physical dispatch expiry.
Failures and suppression retain their actual typed owner evidence and never
produce successful receipts. A rejected completion leaves the flight unchanged;
the caller retains the completion for clock recovery or fault recording instead
of consuming another queue item. This helper itself never polls or waits.

After the exact ACK, observation requires the command's source and a non-regressing
version. Accepted feedback cannot be replaced with conflicting same-version
data or older acquisition time. Fresh coherent mismatches are retained while
awaiting observation. Only an **explicit Stop flight** with a matching fresh
physical outcome enters Verified and forms a causal receipt. A velocity flight
cannot claim terminal success merely because a device watchdog, limit or other
cause made its measured velocity zero. A reserved Stop is independently tracked,
including the old ordinary flight's separate suppression evidence.

Six new simulator behavioral tests cover queue entry and finite refusal, exact
ACK routing, invalid-ACK recovery without resubmission, delayed/foreign times,
physical expiry, reserved-stop suppression, evolving feedback lineage,
arrival-while-moving, separate measured Stop receipt and device-watchdog stopping
without a runtime Stop ACK. Existing domain and simulator tests remain in place.

This fixed-storage component owns no device handle after submission and adds no
dependency or new crate. It does not yet implement Skill/authority admission,
session/holding-time supervision, bounded multi-flight completion routing or
typed joint event replay. Those remain necessary to assemble the complete
execution spine. In particular it does not independently enforce the safety
policy's maximum holding interval or qualify serial latency/braking. Public
Agent/wire exposure and physical commissioning remain closed.

Final checks passed: formatting, workspace all-target compilation, Clippy with
warnings denied, 12-crate architecture metadata and 960 workspace tests in 28
groups with no ignored tests. This includes all 39 supervised-process tests and
the explicit-Stop/watchdog distinction. Final log:
`/tmp/kinetra-joint-flight-final-tests.log`. Native ONNX used the existing
qualified 1.23.2 library; excluded MuJoCo and physical hardware were not run.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
