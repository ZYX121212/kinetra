# Parent binding of deterministic gripper receipts

Date: 2026-09-08.

## Problem and change

The existing parent gripper success validator checked an event-kind skeleton,
some execution/device identities and the final observation, but did not bind the
receipt's permit and acknowledgement to their exact retained events. It also
accepted any nonnegative Open/Hold target and any Close target below the request.
Structurally valid substituted acknowledgements or verification metrics could
therefore pass the parent boundary.

The fixed-profile parent validator now joins request identity, authority,
intent-state evaluation, issued permit subject/scope/validity/state/resource,
policy and command action/state, finite remaining use count, exact used permit,
actual dispatch identity/time, exact acknowledgement and final verification
conclusion/time to the receipt. Dispatch remains inside the exclusive permit
window. These checks do not add a runtime dependency or change the wire format.

The qualified worker profile is explicit: Open targets 80 mm, Close uses its
80 mm maximum, and Hold retains the independent 40 mm fixture. Force limits
follow the reviewed demo policy (2 N for Open/Close, requested force capped at
10 N for Hold). Claimed force/velocity metrics must match the actual observation;
Verified requires the existing 0.01 mm/N/(mm/s) tolerances. This does not turn
those fixture constants into generic hardware policy. A different worker
fixture needs its own qualification and configuration contract.

## Evidence and fixture provenance

`crates/kinetra-platform/src/process/gripper_fixture.hex` contains the Protobuf
V1 ExecutionEventBatch body captured from a real supervisor/portable-worker
Open invocation after the independent initial-width change. It includes all
12 retained events and the separately transmitted receipt. The temporary
capture code was removed after producing the fixture; tests do not rewrite it
or access a network/device.

Two bounded mutation tests validate the original trace and reject substitutions
in request principal, authority identity, intent-state version, permit subject,
policy-state version, command action, remaining permit uses, dispatch device,
ACK action and verification conclusion. A second matrix constructs internally
valid replacement receipts with shifted ACK timestamps or falsified target,
force and velocity metrics and requires rejection. The actual supervised
worker tests separately exercise current runtime output, including timeout and
cancellation paths.

## Remaining boundary

This strengthens successful gripper receipt validation within the existing
fixed simulation profile; it is not full generic causal replay, authentication
or hardware qualification. The subsequent [terminal qualification](audit-0.6-gripper-parent-terminal.md)
adds cause/stop binding and adversarial tests for cancellation and deadline
outcomes; other failure shapes remain gated. Broad
host/model replay remains subject to its existing architecture proposal. No new
module tree, dependency, transport, unsafe Rust or control-path work is introduced;
validation stays in the parent evidence path. The large existing validation
module retains its profile responsibility and finite fixture mutation table.

## Repository qualification

Formatting, workspace all-target checking, warnings-denied Clippy, all 930
workspace tests across 28 groups (zero ignored), and 12-crate architecture
metadata passed. Full testing included the 38 supervised process cases and
used the previously qualified ONNX Runtime 1.23.2 library. Logs are retained at
`/tmp/kinetra-gripper-parent-tests.log`. No excluded native MuJoCo suite or
physical-hardware qualification was performed.

## Parent request context and heartbeat follow-up

The success validator now receives the actual parent-owned session and requested
budget, just like the qualified terminal path. An armed/renewed session cannot
substitute another identity. A success receipt must be recorded strictly before
the requested simulation deadline; exact expiry is rejected. These are parent
inputs rather than values inferred from the worker's receipt.

Optional heartbeat records no longer invalidate an otherwise complete success
stream merely by changing its length. Their full source-clock renewal chain is
validated before they are removed from the fixed execution-stage comparison;
all original sequence, identity and chronology checks still run on the complete
stream. Foreign sessions, expiry-boundary renewals and non-extending leases fail.

Two regression tests cover deadline-before/exact/after boundaries, foreign
parent session and coherent/invalid inserted heartbeats. A real supervised test
now also executes Close to 0 mm and Hold at 40 mm, verifies stationary target
feedback and completion before budget, round-trips both archives and reaps both
workers. This complements the existing Open, cancellation and deadline tests;
it does not add live scheduling or hardware qualification.

Final context/heartbeat follow-up checks passed formatting, workspace all-target
compilation, warnings-denied Clippy, all 938 tests in 28 groups (zero ignored),
and 12-crate architecture metadata. The run included 39 supervised process tests
and the previously qualified ONNX Runtime 1.23.2 library; its output is retained
at `/tmp/kinetra-gripper-success-context-tests.log`. The excluded native MuJoCo
suite and physical hardware were not tested.
