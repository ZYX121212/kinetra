# Parent binding of gripper cancellation and deadline outcomes

Date: 2026-09-08.

## Problem and accepted profile

The parent formerly accepted a gripper terminal stream if it ended in any
Terminal event and either contained a cancellation marker or had no parent
cancellation/shutdown request. That did not establish correspondence between
the separately transmitted receipt, cause, permit, stop or physical observation.

The validator now accepts the qualified deterministic cancellation and execution-
deadline shapes only. It joins the exact terminal receipt to the last retained
event; all events and the receipt must refer to the requested execution. Admission
binds request principal/intent/capability/device, authority, intent safety, scoped
permit, validity, state and resource lineage. The armed session and renewals must
match the parent-owned session identity.

A cancellation requires the exact reason and occurrence time from one controlled-
stop cancellation marker and the corresponding actual parent cancellation or
shutdown request. A deadline failure requires Policy/DeadlineExceeded, the exact
parent-requested simulation budget, coherent detection inside a recoverable
permit contract and the recorded primary observation. A caller request arriving
after a deadline cannot rewrite the already established deadline outcome.

The optional primary command and mandatory stop each bind policy/fallback action,
command safety, exact permit contract, finite remaining uses, device dispatch
inside exclusive permit expiry, matching ACK and device observation. Stop action
identity cannot reuse a primary action. Final evidence must verify that same
stop, contain an exactly stationary simulated gripper observation and precede
the receipt. No software failure is converted into physical stopping proof.

An inbound batch may contain at most one of motion, gripper or non-success
terminal receipt representations. Conflicting representations are rejected before
retaining any of that batch's events.

## Qualification evidence

`gripper_cancel_fixture.hex` and `gripper_deadline_fixture.hex`, beside the existing
platform validation fixtures, are actual supervisor/portable-worker episode
archives. The cancellation trace covers pre-dispatch stopping; the deadline trace
contains the moving primary observation, stopped observation and an intervening
heartbeat. Temporary fixture-capture code was removed after capture.

Five tests accept the real fixtures and exercise:

- Removal and renumbering of every required execution stage. Optional heartbeats
  are not mandatory execution stages; present renewal chains are validated.
- A separately substituted terminal receipt, a matching but uncaused forged
  terminal event, and false parent cancellation/shutdown origin.
- Changed permit counts, fallback cause, dispatched device, ACK action, stopped
  velocity and fallback verification conclusion.
- Wrong parent session and changed requested deadline.
- Contradictory gripper-success and failure receipts in one batch, with no events
  retained from the rejected batch.

The current supervised normal, cancellation and timeout tests also run against
real processes, preserving stream completeness, archive round-trip and reaping.

## Scope and remaining gates

This is a fixed-profile evidence gate, not a replacement for generic runtime
causal replay. Unknown terminal shapes, including failures before a stop can be
verified, are reported as unqualified/incomplete evidence rather than accepted
as settled gripper outcomes. They require separate failure-shape qualification.
It does not prove hardware stopping or authenticate physical feedback. The
existing host/model replay proposal remains a separate dependency/interface gate.

No protocol/schema, crate, module-tree or dependency changes were made. The new
checks run on the parent evidence path over a maximum of 64 records, not on the
actuator control thread. Existing validation ownership remains intact; helpers
separate admission, one bounded action cycle and terminal-cause matching within
that module. No unsafe Rust or global mutable state was introduced.

## Repository checks

Formatting, workspace all-target checking, warnings-denied Clippy, all 935 tests
across 28 groups (zero ignored), and 12-crate architecture metadata passed.
The full run included 38 supervised process cases and used the previously
qualified ONNX Runtime 1.23.2 library. Output is retained locally at
`/tmp/kinetra-gripper-terminal-tests.log`. Neither the excluded native MuJoCo
suite nor physical hardware was tested in this follow-up.
