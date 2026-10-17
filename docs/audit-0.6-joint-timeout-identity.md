# Bind each joint timeout to its command

Date: 2026-09-12

`JointFlightTimeout` previously retained only deadline, detection time and phase.
Different primary/Stop flights with coincident values therefore produced equal
records. A detached watchdog completion-deadline cause could not identify its
command without comparing against mutable execution context. That is inadequate
for causal failure recording.

Timeout creation now captures the action ID directly from the flight's immutable
permitted command. The public `action_id` accessor exposes this binding, and
equality distinguishes different command timeouts. No caller supplies or infers
the ID at detection time. Subsequent checks and late completions preserve the
entire first timeout, including this identity. Scheduling, stopping and timeout
threshold behavior are unchanged.

A test creates primary and Stop flights with identical deadlines, detection times
and pending phases. Their timeout IDs remain distinct when a real simulated
primary supersession and late Stop ACK arrive. Both flights remain timed out and
later checks return their original records. Existing watchdog tests now verify
that primary completion failure names the primary action, while normal-arrival
Stop timeout names the independently reserved Stop.

Formatting, all-target workspace compilation, warnings-as-errors Clippy and
12-crate architecture metadata validation passed. Workspace all-target tests:
1,047 passed in 28 groups, zero failed or ignored. Both native-library variables
selected the qualified ONNX Runtime 1.23.2 library; zero native skip notices.
All 39 supervised-process tests passed. Log:
`/tmp/kinetra-joint-timeout-identity-qualified.log`.

No dependency, crate, module or wire schema changed. This repairs a causal data
gap before typed joint fault-event encoding; it does not yet serialize timeout
causes or implement complete fault replay. Complete fault/cancellation recording,
durable export, worker integration and hardware qualification remain unfinished.
