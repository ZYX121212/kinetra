# Automatically stop and settle a measured joint arrival

Date: 2026-09-11.

Joint supervision now handles normal arrival as well as failure stopping. When
the primary velocity flight has an exact ACK and retained fresh feedback within
the configured target tolerance, supervision rechecks that feedback with its own
verifier and submits the preauthorized independent Stop. Moving feedback can
trigger stopping, but never task completion. Position error is checked separately
because a moving mismatch can otherwise hide an out-of-target position.

The Stop retains the primary Arrive goal. Its completion deadline is the earliest
of the stop budget, primary completion deadline, session deadline and command
holding deadline. Only its distinct ACK and a new coherent stationary observation
within target tolerance can settle supervision as Completed. Settlement survives
later expiry and cancellation without another action. Repeated supervision while
stopping does not submit another token.

Normal-arrival failure preserves an explicit completion timeout or owner failure.
Cancellation during stopping remains cancelled after verified physical stopping;
it cannot become normal completion. An already missed arrival-stop deadline takes
precedence over later cancellation. The independent Stop may still physically
write under its longer reserved authorization after the normal completion deadline;
such a late ACK is retained without making the task successful. This deliberately
keeps a missed task deadline from disabling an already authorized safe Stop.

Five behavioral tests cover positive/negative arrivals, repeated supervision,
late settlement, overshoot, cancellation, stale target feedback and late Stop
completion. Stale target feedback cannot start normal arrival; the independent
holding watchdog remains active. A low-level physical receipt remains physical
evidence: callers must retain the supervision cause rather than report a cancelled
execution as successful solely because its Stop receipt is verified.

The transition logic is a private child of the existing joint watchdog module.
It remains allocation-free and does no polling, I/O waiting or scheduling. The
owner still supplies cadence, routes ACKs and feeds observations to flights. This
does not add the full Skill/admission/policy assembly, joint event replay, dwell
verification, physical braking qualification or a background control thread.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata and 1001 tests in 28 groups. Both native
library variables selected the qualified ONNX Runtime 1.23.2 dylib; no `skipped:`
diagnostics occur in the uncaptured log `/tmp/kinetra-joint-auto-arrival-tests.log`.
All 39 supervised-process cases passed. Excluded native workspaces and physical
hardware were not qualified.
