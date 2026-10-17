# 0.6 XL330 retained feedback publication binding audit

The native owner's State publication previously delegated cache checks without
binding the observation to its retained raw READ record. `Xl330OwnerIo::publish_feedback`
now requires that record and checks exact device/session, converted signed
position/velocity/current and acquisition clock before touching the shared cache.
Supplied acquisition must be no later than complete-status local reception.
It may precede the READ offer: the validator must not turn reception or request
time into a fabricated sensor acquisition instant.

Publication remains a trusted owner operation, never an Agent/Model actuator
interface. The supplied acquisition, encoder frame, health, source and native
response causality still require independent installation qualification. These
software checks reject contradictions; they cannot certify physical sampling or
prove that a same-size response came from the current request. No default lag,
calibration boolean, automatic Healthy value or torque/readiness grant is added.

## Custody and evidence

Successful publication clears the one raw slot and returns the exact original
`Xl330ReadEvidence` for recording, including causal EventId, device/session and
first-offer/reception samples. Source/version/acquisition/validity and health
checks remain in the fixed shared cache. The supplied acquisition is preserved.
Repeated publication without another native read is rejected before clock query.
Calling `take_feedback` first also prevents publishing that record through the
owner; taking raw evidence does not imply state publication.

Binding rejection leaves the raw record available and performs no clock query,
native I/O or cache mutation. Existing cache/clock/storage failures also retain
the raw slot; terminal shared clock faults are not reset. A later independent
owner/session must be commissioned rather than silently reviving a failed one.
Old cached evidence retains its original bounded validity and cannot be refreshed
by a failed publication. Queued commands and Stop arbitration keep their existing
behavior. No allocation, queue, transport handle or dependency is added.

## Behavioral qualification

Four added tests reject publication after raw take, wrong device/measurement,
future/foreign acquisition and duplicate publication. They verify raw retention
after a terminal publication clock error and successful cache publication with
an independently supplied acquisition before the READ offer. Success returns
the original event and frees the slot for a subsequent bounded read without
performing native I/O. The prior publication test now checks the returned causal
record and empty slot along with the preserved original acquisition.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. All-target
workspace tests passed with both native ONNX variables selecting qualified 1.23.2:
1,282 passing tests across 30 groups, zero failures/ignored/native skips; hardware
library 137, read-only Unix probe 7, supervised process integration 39 (8.72 s).
Full output: `/tmp/kinetra-xl330-feedback-binding-final.log`.

Physical timing, stale/late response causality, startup and real-drive acceptance
remain open. No physical device was opened or commanded.
