# Nonrenewable joint command holding supervision

Date: 2026-09-11.

The joint execution watchdog previously supervised only the session lease and
the primary flight's completion deadline. Extending a live session could leave
an old velocity command running until that later flight deadline, independently
of the holding interval assumed by command safety.

Watchdog construction now requires a nonzero maximum holding duration matching
the safety policy. The immutable deadline starts at the primary command's safety
evaluation, rather than acknowledgement or lease renewal. Time spent before
authorization therefore consumes this duration; construction rejects an interval
already exhausted at authorization. Checked timestamp addition rejects overflow.
`JointSafetyRuntime::maximum_hold` exposes the policy setting for assembly.

On cadence, holding expiry independently requests the existing uniquely authorized
Stop, even if primary ACK traffic has not arrived and the session was renewed.
It records the configured deadline and actual detection time. Lease expiry and
primary completion timeout retain precedence when detected in the same check.
Once any cause is latched, later checks and renewals cannot erase it or submit a
second Stop. Successful stopping retains that original failure cause.

A primary explicit Stop settles successfully only if verified strictly before
both lease and holding expiry. Verification at the holding boundary cannot be
reclassified as completed by delayed supervision. The regression covers both
lease and holding boundaries, a renewed session with queued ACK, independent Stop
ACK/observation, zero duration and authorization after the holding window elapsed.

This implements bounded deadline detection and automatic Stop submission, not a
physical upper bound on stopping time. Cadence gaps, queued writes, bus latency
and braking remain separate owner/hardware obligations. The future combined
arrival owner must budget these delays inside the safety horizon and reject stale
primary admission at actual handoff. No hardware operation, background scheduler,
normal-arrival controller or typed joint replay is claimed here.

Qualification passed: formatting, workspace all-target compilation, Clippy with
warnings denied, 12-crate architecture metadata and 989 tests across 28 groups.
Both native-library environment variables selected the qualified ONNX Runtime
1.23.2 dylib; the uncaptured log contains no `skipped:` diagnostics. All 39
supervised-process tests passed. Log: `/tmp/kinetra-joint-holding-tests.log`.
Excluded native workspaces and physical hardware were not qualified.
