# Joint session watchdog with an automatic reserved Stop

Date: 2026-09-08. Continues the approved single-joint slice using existing
session leases, command flights, deadline evidence and bounded completion routing.

`JointExecutionWatchdog` is prepared before primary submission with the exact
primary permit evidence and one unique, already command-approved Stop token.
Subject, scope, device, distinct action identity and ControlledStop behavior
must agree. A nonzero stop completion budget and finite authorization covering
the initial lease plus that budget are required. No authority is created here.

On a bounded supervision call, actual device-owner time drives lease checking
and the primary completion deadline. Session expiry, a missed primary deadline,
or an exact failed/suppressed primary owner completion latches the first cause
and automatically submits the reserved Stop once. The Stop has an independent
completion deadline. Queue submission is not completion: only its own routed
ACK and fresh verified observation lead to `Stopped`. The original failure
remains available even after a successful physical stop receipt.

Live session renewal reuses `SessionLease::renewed`, checks local chronology,
and refuses extension beyond the preauthorized Stop reserve. A latched fault
cannot be renewed away. A failed initial supervision-clock sample does not
invent a detection timestamp or consume the reserve. The token is consumed when
Stop submission is attempted; failure of its own clock/queue checks, or expired
authorization after severely overdue supervision, never recreates or retries
that token. The owner must handle that unverified state through its independent
device/hardware safety path.

Eight simulator behavioral tests exercise actual moving state, automatic Stop
submission at exclusive lease expiry, delayed physical write, routed Stop ACK,
fresh stationary verification, retained original cause and absence of repeated
Stop writes. They also cover missing ACK traffic at the primary deadline, late
ACK retention, bounded renewal and resurrection rejection, a separate Stop
timeout, exhausted reserve, invalid binding/configuration, exact owner failure
before either deadline, and foreign owner-clock recovery without losing reserve.

This component stores no device handle and does not poll, wait or allocate.
The trusted local owner still supplies cadence, routes completions and observes
the Stop flight. It is not the complete Skill admission or execution lifecycle:
primary admission must independently require a live session at actual entry;
normal target arrival, cancellation/emergency-stop arbitration, holding-time
supervision, typed joint event replay and physical commissioning remain open.
The caller must record any supervision error instead of treating it as a stop.

Validation passed: formatting, workspace all-target compilation, Clippy with
warnings denied, 12-crate architecture metadata and 980 workspace tests in 28
groups with no ignored tests. All 39 supervised-process cases passed. Log:
`/tmp/kinetra-joint-watchdog-tests.log`. Native ONNX used the existing qualified
1.23.2 library; excluded MuJoCo and physical hardware were not qualified here.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
