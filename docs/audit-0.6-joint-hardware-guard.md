# Independent joint hardware admission and state guard

The approved single-joint proposal reserves profile/owner implementations inside
`kinetra-hardware`. Its new ordinary `joint.rs` implementation and adjacent tests
add the same core-only inward boundary as the existing gripper guard; no crate,
dependency, transport or vendor writer is added. The joint guard owns a
nonblocking `JointDevice` endpoint without exposing its handle. It is an
admission/state guard, not the missing native serial owner or proof of physical
commissioning.

A commissioned `JointLimits` envelope and positive age bounds are independent of
policy output. Velocity admission checks token/endpoint identity, live command
window, signed speed, cached position/speed/current magnitude, outward movement
at a position boundary, source freshness and owner health. It samples time again
after local checks and rechecks feedback age before endpoint transfer. No bus
read, allocation, wait or reconnect runs in these checks.

The retained physical-write deadline for velocity is the earlier of the original
cutoff and permit-use time plus the command-age bound. It cannot extend an
existing deadline. A pre-reserved Stop retains its original live dispatch/permit
window: applying ordinary movement preparation age to it would disable recovery
after a later fault. The wrapped owner must still recheck and consume the unique
permit at actual write, own bounded ordinary/Stop storage and produce exact
completion evidence. The guard does not supply those driver mechanics or
validate asynchronous ACKs in place of runtime flights.

Accepting Stop establishes an admission watermark. A velocity token authorized
at or before that instant cannot restart movement after Stop, including equal
clock samples. A deliberately new authorization after the watermark is eligible
only if every other guard check passes. Velocity authorization predating the
owner startup anchor is also rejected even with newly acquired feedback.
Endpoint, clock, feedback and failed-
completion faults inhibit movement until explicit new-owner commissioning;
healthy feedback or Stop ACK cannot clear the latch. Stop remains eligible without
feedback, but never without a valid token and current coherent clock. Returned
errors/completions remain available for the caller's existing recording path.

The guard publishes `JointState` with an explicitly supplied owner-incarnation
source ID, source-local version, unchanged acquisition time and half-open
validity derived from that acquisition. Repeated identical measurements retain
the same version and deadline. Strictly later acquisitions advance version;
regression, changed values at the same acquisition instant and version exhaustion
reject publication and inhibit movement. Feedback predating the startup anchor
cannot be relabeled as this new owner. Recommissioning requires a new source ID;
software construction cannot certify that a caller supplies globally unique
source identities or that the physical drive did not change state lineage.

Thirteen new behavioral tests cover deadline shortening and expiry, reserved Stop
age exemption without deadline extension, stale/future/foreign/pre-startup
feedback, signed limits, outward travel, health/fault latching, Stop watermark,
state version/validity preservation, conflicting frames, version exhaustion and
pre-startup velocity rejection while preserving eligible reserved Stop.
Instrumented nonblocking endpoints verify rejection before acceptance and
preservation of the forwarded deadline and raw completion. No physical bus,
serial write or real actuator is exercised.

## First-fault diagnostics

The guard now retains an immutable `JointHardwareFault` in one fixed cell instead
of an uninformative boolean latch. Read-only inspection returns commissioned
device/source identities, the classified rejecting stage, and the last verified
local clock anchor. Submission refusal includes the exact action ID; failed
completion retains the raw action/detection/reason evidence. No driver handle,
allocation, clock query, retry or queue is exposed by `fault()`.

The anchor is explicitly not a fault occurrence or reception timestamp. Polling
for a completion does not sample the clock or rewrite the endpoint's evidence.
Even a foreign-clock raw failure is forwarded exactly once and retained as
unvalidated evidence; runtime flight validation remains mandatory. Original
adapter and feedback errors stay on the rejecting call; the fixed diagnostic
classifies their stage rather than storing generic error objects. First-fault
retention is intentionally not a complete event journal or an Episode export.

Health inspection of an inhibited owner samples its nonblocking execution clock
and reports Unhealthy at that actual verified read-time sample. If that sample
fails, it returns Unknown with the last verified anchor, explicitly indicating
that no current timestamped health observation is available. Movement remains
inhibited in both cases. Later samples, healthy feedback, failed completions and
eligible Stop cannot erase or replace the original diagnostic.

Three additional behavioral tests cover the immutable anchor and source identity,
clock-unavailable health, raw foreign completion preservation, exact submission
identity, classified polling/health/feedback faults and non-latching rejection of
an expired command. The adjacent test file exceeds 500 lines because it contains
one shared bounded fake endpoint and guard contract cases; its responsibility and
approved module boundary remain unchanged. The production guard remains below
500 lines with no dependency or wire-format change.

## Qualification

The complete workspace/all-target test run after first-fault diagnostics exited
successfully: 1,169 tests passed in 30 groups, zero failures or ignored tests and
no native-backend skip notices. It includes all 28 hardware library tests (16
joint guard tests), 53 joint archive tests and 39 supervised-process tests (8.81
seconds). Log: `/tmp/kinetra-joint-first-fault-final.log`. The initial guard
qualification passed 1,166 tests before the three diagnostic contract cases.

Final formatting, workspace/all-target compilation and warnings-as-errors Clippy
passed. Architecture metadata validation passed for all 12 crates. Both native
selectors used the previously qualified macOS ARM64 ONNX Runtime 1.23.2 library.
No deadlines were relaxed; this run does not establish that the previously
documented host startup-delay condition has been fixed.

The new guard still requires a qualified native single-writer endpoint, actual
commissioning/readback, runtime/worker assembly, generation-scoped state
publication and device/bus/process-loss tests. Hardware motion, independent
watchdog behavior, actual write timing, stale-response handling and power-cut
qualification remain open. Ordinary dedicated threads are not automatically
hard real-time, and software Stop is not certified physical safety.
