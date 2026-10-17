# Joint measured outcome and causal receipt foundation

Date: 2026-09-08. Continues the approved
[single-joint slice](proposal-0.6-single-joint.md) after its
[two-stage safety foundation](audit-0.6-joint-safety.md).

`JointVerifier` now compares a typed arrival/stop goal with a device ACK and
fresh `JointState`. Arrival requires position tolerance **and** stationary
velocity; Stop omits the target comparison but still requires in-range position,
bounded electrical current and stationary velocity. Signed speed/current use
magnitude. Current is not torque or contact force. Invalid identity, clocks,
pre-ACK measurement, exclusive-expiry state, invalid targets and arithmetic
overflow return typed errors rather than a fabricated physical conclusion.

`JointVerification` retains the exact ACK, goal, observation lineage, validity,
configuration, verification time and first mismatch. Its receipt method reuses
that exact ACK and observation and checks permit/action identity and chronology
through the core receipt constructor. It cannot substitute unrelated observation
data while forming the receipt. An outcome mismatch remains a mismatch.

The bounded simulator test queues a velocity command, demonstrates no ACK at
submission, acquires actual movement feedback at the target, rejects that
feedback as still moving, submits and acknowledges a separate Stop, rejects
the old pre-stop feedback, and uses a new stationary observation for a receipt.
It also rejects a substituted permitted action and a backdated receipt time.
Runtime tests cover signed boundaries, state lineage/configuration retention,
foreign device/clock evidence, future and stale state, invalid tolerances,
target mismatch and finite-input overflow.

The first workspace run exposed two pre-existing supervised-process test
failures: a cancellation ending with `ProtocolFailure`, and a successful motion
whose optional watchdog renewals numbered two rather than a hardcoded three.
The latter test now asserts the exact 45-event execution spine, at least one
renewal, full archive replay, contiguous sequence numbers, and agreement between
the observed final sequence and the retained/acknowledged shutdown boundaries.
It no longer requires wall-clock scheduling to produce exact transport frame
or heartbeat counts. Production validation is unchanged. The cancellation
exit-class failure remains unexplained and must not be treated as fixed by
this change. Initial log: `/tmp/kinetra-joint-verification-tests.log`.

A subsequent [egress drain audit](audit-0.6-egress-drain.md) deterministically
reproduces and fixes queued drain loss after control-owner exit, a concrete
mechanism consistent with that failure. Historical failures without a captured
frame trace are not all attributed to it.

Final validation: formatting, workspace all-target compilation, Clippy with
warnings denied and 12-crate architecture metadata checks passed. The final
workspace suite passed 953 tests in 28 groups, including all 39 supervised
process tests, with no ignored tests. Log:
`/tmp/kinetra-joint-verification-final-tests.log`. Native ONNX used the existing
qualified 1.23.2 library; this run does not qualify excluded native MuJoCo or
physical hardware.

These are local evidence contracts, not yet the whole joint execution spine.
The simulator uses instantaneous velocity response and zero modeled current;
one sample proves only instantaneous stationarity within tolerance, not a dwell
interval, torque-off or hardware braking. Joint Skill/authority orchestration,
supervision, typed event replay, public wire exposure and the commissioned
physical owner remain open. No dependency, transport or protocol change occurs.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
