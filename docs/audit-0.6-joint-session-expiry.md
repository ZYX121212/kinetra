# Joint session-expiry evidence (private 1.16)

Joint recording now retains SessionExpired using the existing WatchdogExpired
message, followed by the exact independent Stop binding. Detection and handling
are the same joint owner-clock instant; a later submission sample does not reset
the Stop budget. Verified recovery emits Cancelled(SessionEnded) at the original
detection time. A failed/timed-out Stop retains FallbackFailed without a physical
verification conclusion. No AI, network or disk response is awaited by control.

Replay checks the bound session and the latest recorded lease deadline, including
renewal. Premature expiry, another session, a stale deadline or a different joint
handling instant are rejected. Lease expiry follows the runtime's first-cause
precedence at the actual supervision call; it does not relabel an already latched
fault. Existing Stop admission, deadline and verification goal remain unchanged
on adoption. An earlier observation timeout is retained even if fault binding is
recorded later. Late completions never revive a timed-out Stop.

An explicit Stop verified in its live window remains completed on later checks.
Replay rejects a fabricated expiry replacing that proof and now also rejects a
second observation after a verified Stop, matching JointCommandFlight's actual
state machine. Moving-command observations and not-yet-verified Stop observations
remain allowed; arrival measurement alone does not settle a moving command.

The existing preallocated journal and bounded file worker are reused. Stream
closure, task termination and physical verification remain separate. No schema,
crate, dependency or ownership boundary changes. Private live protocol advances
to 1.16 because older replay cannot validate these histories. The existing large
joint integration fixture remains a reviewed test-only fixture exception, with
setup, scenario and mutation helpers separated inside the same test owner.

Real SimJoint/file-worker roundtrips cover initial expiry, expiry after renewal,
a late Stop ACK after an unverified terminal, adoption after an earlier Stop
observation timeout, and a primary rejected at its physical dispatch cutoff.
Reopened events equal the original source and undergo causal replay. Mutations
exercise session identity, deadlines, premature detection and handling time.
The completed-Stop fixture rejects replacement by cancellation, holding expiry,
session expiry or later motion observation.

Owner-failure and primary-completion-deadline histories, failed Stop admission,
continuation segments, deployment-linked continuous recording, hardware and
storage power-cut qualification remain separate unfinished work.

Qualification: formatting, workspace/all-target checking, warnings-as-errors
Clippy and workspace/all-target tests passed. The final test run contains 1,107
passing tests in 30 groups, zero failed or ignored tests and no native-backend
skip notices, including all 39 supervised-process tests. Both native library
selectors pointed to the previously qualified ONNX Runtime 1.23.2 macOS ARM
library. The architecture metadata check passed for all 12 crates, and pinned
libprotoc 35.1 regenerated every committed DTO byte-for-byte. Test evidence is
retained locally at `/tmp/kinetra-session-expiry-qualified.log`. This qualification
does not cover the excluded native simulator workspace or physical hardware.
