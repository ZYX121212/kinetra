# 0.6 cached joint HAL endpoint audit

`JointExchangeDevice` implements the existing `Device`/`JointDevice` contracts
using the non-cloneable control role. It owns no native transport or I/O-owner
handle. `JointIoExchange::publish_feedback` publishes one already-acquired
`JointState` and timestamped Health into fixed shared storage. Publication and
control access each use one nonwaiting lock attempt, with actual local clock
queries inside short custody. The existing native binding releases custody
before every Read/Write. No production thread or physical port is created here.

## Evidence, freshness and first faults

Cached state preserves device, acquisition time, source, version and original
exclusive validity. Health preserves its independently acquired time. Publication
rejects foreign/future/regressed/pre-startup times, changed sources, changed state
at equal acquisition, non-increasing versions at later acquisition, changed health
at equal health time and expired state. Equal acquisitions cannot renew validity.
Later versions may skip numbers; missed acquisition samples are not fabricated.
Invalid publication retains previous evidence and its immutable first failure.
A valid non-Healthy health report is retained and inhibits further ordinary and
watchdog-feeding I/O; new publication cannot silently recover the incarnation.

Endpoint construction registers its reviewed source and positive finite state/
health age limits under the same short custody used to sample startup. Trusted
assembly must do this before starting the native owner loop. Control reads check
original validity and both independently bounded ages with exclusive equality.
The owner checks those same configured limits again at actual native pre/post
samples, including after queue delay. A detected fault permanently inhibits
ordinary writes and watchdog-feeding reads, preserving started-frame uncertainty.
Initial background acquisition remains allowed while no feedback exists; missing
feedback never enables motion and is not itself a permanent startup fault.

Heartbeat renews only the exact live session, never cache validity or accepted
command deadlines. Observation/health polling does not renew the session. Stop
uses its separately reserved live-token path despite feedback inhibition. Neither
Stop admission nor its register ACK clears a fault or proves physical stopping.
Queued/taken/completed custody and one-shot completion behavior stay intact.

On contention, owner disappearance or actual clock-query failure, health reports
Unknown at the last qualified anchor instead of returning cached Healthy or
inventing an occurrence time. Detected feedback inhibition reports Unhealthy at
an actual qualified local sample. The original session fault remains inspectable
without sampling. A failed completion poll never manufactures a physical outcome.

## Validation and remaining work

Eight added behavioral tests exercise source/version/validity preservation,
initial missing feedback, no queue-acceptance ACK, exact owner transfer, heartbeat
without freshness extension, independently aged state and health, exclusive
expiry, first-fault retention, equal-acquisition validity-extension rejection,
source/version/time mutations, control clock failure with original session anchor,
contention without relabeled health, owner disappearance, Stop eligibility after
feedback inhibition, and native owner rechecking expiry without control polling.
Existing native executor, OS-thread, kernel serial and runtime tests remain.

No new dependency, crate, wire schema or unsafe code was added. This implements
an ordinary endpoint inside the approved hardware joint-owner boundary. It must
be wrapped by `JointHardware` for independently commissioned physical limits;
source IDs/versions describe software evidence, not proof of physical readiness.
No physical drive was opened or commanded. Production serial worker lifecycle,
trusted current commissioning/startup, timestamp-qualified acquisition, response
freshness, watchdog containment and real-drive acceptance remain required.

Final qualification passed: formatting, all-target workspace check and Clippy
with warnings denied, architecture metadata for 12 crates, and all-target
workspace tests with both native ONNX variables selecting qualified 1.23.2.
Tests: 1,243 passed across 30 groups, zero failures/ignored/native skips; hardware
library 98, read-only Unix probe 7, supervised process integration 39 (8.41 s).
Full output: `/tmp/kinetra-joint-cached-endpoint-final.log`. The preceding targeted
hardware-library run also passed all 98 tests; final whole-workspace evidence
covers the subsequent single-critical-section constructor consolidation.
