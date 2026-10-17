# 0.6 joint first-publication source binding audit

The cached endpoint already rejects wrong source on cache read and rechecks it
before native traffic. However, when control configured its expected source
before the first owner publication, publication could accept an incompatible
source into the empty cache before that later check. Publication now compares
the first State source against configured feedback limits inside the same short
custody used for device identity and acquisition/version validation.

Wrong source immediately returns the existing typed Identity feedback error,
latches that first fault and leaves cached feedback absent. A corrected later
publication cannot reset this commissioned incarnation. Background watchdog
traffic and ordinary motion are inhibited even without a control cache read.
Separately permitted Stop eligibility remains unchanged; this is feedback
inhibition rather than permanent native transport isolation.

Two tests cover the first wrong-source publication after endpoint configuration.
One proves the shared cache stays empty, corrected publication retains the
original fault, background reads are denied before control observes the cache,
motion is rejected and a fresh reserved Stop remains allowed. A second runs the
native owner through raw READ, rejects publication with correct measurements
but wrong source, preserves the original causal raw record, then performs the
exact Stop WRITE/ACK/publication without fake feedback or a transport fault.

This closes software source binding for the configured first-publication order.
Publishing before endpoint configuration still preserves original source evidence;
the later endpoint must independently match it before accepting state. No source
is relabeled and no reset, readiness, physical timing or torque authority is
inferred. No new dependency, crate, unsafe code or physical device operation was
added. Actual serial owner assembly, startup and real-drive acceptance remain open.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. All-target
workspace tests passed with both native ONNX variables selecting qualified 1.23.2:
1,290 passing tests across 30 groups, zero failures/ignored/native skips; hardware
library 145, read-only Unix probe 7. Full output:
`/tmp/kinetra-xl330-source-binding-qualified.log`.
