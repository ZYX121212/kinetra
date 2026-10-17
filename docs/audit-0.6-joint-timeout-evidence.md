# Joint timeout evidence contract (private 1.20)

The execution watchdog already has an immutable `JointFlightTimeout` containing
an exact action, original deadline, first detection and prior flight phase.
Detection can happen during completion routing or feedback checking, before a
later supervision call chooses recovery. `DeadlineExceeded` alone cannot express
both instants and the timed-out action. Inferring them from the recording
stamp would lose causal evidence and risk changing the Stop budget origin.

`JointCompletionDeadlineReached` now preserves action identity, acknowledgement
or observation stage, deadline, first detection and subsequent supervision time.
Its authoritative event time is supervision; earlier detection remains explicit.
Core construction requires deadline <= detection <= supervision <= recording on
one clock. Only acknowledgement and observation stages are accepted. Equality is
valid at the exclusive deadline. This event describes a timeout, never physical
stopping or successful task completion.

The existing core event declaration and protocol mapping own this contract. No
crate, module boundary, dependency, device access or control-path allocation was
added. Protocol tag 55 and exact live peer version 1.20 prevent old peers from
silently dropping the added evidence. Archive and stream versions are unchanged.

Protocol tests cover two distinct actions, both valid stages, immediate and
delayed detection/supervision, and thirteen malformed cases: missing identity,
unknown or inappropriate stage, missing timestamps, reversed ordering, capture
before supervision, and a foreign clock at each operation.

At private 1.20 timeout recovery export remained fail-closed. The subsequent
[1.21 primary timeout recovery](audit-0.6-primary-timeout-recovery.md) qualifies
primary recovery. The integration requirements identified at 1.20 were:
automatic recording must emit the immutable timeout plus actual supervision,
and replay must validate fault precedence, original flight phase, late owner
completions, new versus adopted Stop, unchanged Stop deadlines and independently
measured physical outcomes. No complete timeout recovery or hardware qualification
is claimed by this contract alone.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,118 tests in 30 groups passed, with zero failures, ignored
tests or runtime skip notices, including 39 supervised-process tests. Both ONNX
library variables selected the qualified macOS ARM64 ONNX Runtime 1.23.2 library.
Test output is `/tmp/kinetra-joint-timeout-evidence.log`.

Architecture metadata checks passed for all 12 declared crates. Pinned libprotoc
35.1 verified committed DTOs byte-for-byte. These checks do not qualify physical
hardware or the excluded native simulator workspace.
