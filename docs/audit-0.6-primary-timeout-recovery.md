# Recorded primary joint timeout recovery (private 1.21)

Automatic recording now captures the primary flight's immutable timeout with
its exact action, original deadline and awaiting-ACK/observation stage. The
watchdog retains the first cause-selection time separately from its latest check
and later Stop admission. The recorded supervision time therefore cannot shift
when a device advances its clock during admission or supervision runs again.

Replay checks the primary action and proposal deadline, original awaiting phase,
first detection no later than an already received late completion, detection <=
supervision and supervision before session expiry. A timely explicit Stop proof
prevents a fabricated timeout cause. Session expiry keeps priority; primary
completion timeout keeps priority over holding expiry. A received timely owner
failure cannot be reclassified as a primary completion timeout.

A new independent Stop uses supervision plus the original configured budget.
An existing arrival Stop is adopted with its original goal, submission time and
completion deadline. Coincident primary and Stop timeout timestamps never merge
action identities. The task retains its original timeout stage and first
occurrence time when stopping is independently verified. Unverified Stop
settlement records FallbackFailed with the Stop's own failed stage/time and no
physical conclusion. Late owner replies cannot revive the task or extend Stop.

Regression coverage exercises missing primary ACK, timely primary ACK followed
by missing verification, late primary ACK before later supervision, independent
Stop ACK and observation timeouts, and coincident timeouts with an existing
arrival Stop. Timely stopping is measured from the simulator. Positive histories
serialize through the sealed archive and replay identically. Negative prefixes
reject changed action, stage, original deadline, first detection after known
late ACK reception and supervision after lease expiry.

The change stays within existing execution, watchdog, recording and replay
owners. It adds one fixed optional timestamp, no crate/module boundary,
dependency, allocation or blocking control operation. Test fixtures remain in the
existing joint archive integration suite. Private peers require exact 1.21;
the event schema and archive/stream versions remain unchanged from 1.20.

Normal-arrival Stop completion timeout selected before primary timeout,
rejected Stop admission, complete recording-degradation histories, physical
hardware and excluded native simulator qualification remain unfinished.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,121 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 39 supervised-process tests.
Both ONNX library variables selected the qualified macOS ARM64 ONNX Runtime
1.23.2 library. Test output: `/tmp/kinetra-primary-timeout-recovery.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified every committed protocol DTO byte-for-byte. This does
not qualify physical hardware, storage power-cut behavior or the excluded
native simulator workspace.
