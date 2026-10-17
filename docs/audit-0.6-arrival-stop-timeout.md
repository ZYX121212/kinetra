# Normal-arrival Stop timeout recovery (private 1.22)

The recorder now accepts a timeout whose exact action is the existing arrival
Stop. It retains the original awaiting phase, completion deadline and immutable
first detection separately from the watchdog's first cause-selection time.
The same Stop is bound to the fault; no retry, new command or deadline extension
is created. A timed-out Stop produces FallbackFailed with its own stage and first
detection time, without a physical success conclusion.

Replay requires the reserved Stop action and exact existing admission deadline.
Supervision must precede session expiry, the primary completion deadline and the
holding deadline, matching the runtime's first-cause priority. A prior timely
verified Stop prevents a fabricated timeout. A timely owner failure cannot be
reclassified as timeout. A known late ACK/failure requires acknowledgement-stage
timeout with first detection no later than its actual reception; timely ACK
requires observation-stage timeout.

When a late reply was already recorded before cause selection, replay retains
that reply and restores the original awaiting-ACK phase only for checking the
immutable timeout. This does not revive execution or permit a duplicate reply.
Post-settlement replies remain evidence without a physical conclusion. The
existing fault binding and DeadlineExceeded event verify the same Stop again;
coincident primary/Stop times continue to retain distinct action identities.

End-to-end tests use actual simulator arrival feedback and physical Stop writes.
They cover missing Stop ACK followed by a late post-settlement reply, timely Stop
ACK without final observation, late ACK before delayed supervision, and an injected device failure received
after the deadline while preserving actual simulator Stop I/O. Each
complete history survives sealed-archive encoding/decoding and identical causal
replay. Negative prefixes reject changed action/deadline and supervision at the
higher-priority primary deadline.

The changes remain in existing bounded recording and offline replay owners. No
new crate, module boundary, dependency, allocation or blocking control operation
was added. Private live peers require exact 1.22. The wire schema and archive /
stream versions remain unchanged. Rejected Stop admission, complete recording-
degradation histories, physical hardware and excluded native simulator
qualification remain unfinished.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,122 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 27 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Test output is
`/tmp/kinetra-arrival-stop-timeout.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified committed DTOs byte-for-byte. These checks do not qualify
physical hardware, storage power-cut behavior or the excluded native simulator.
Late replies received before selection of a different higher-priority fault
were outside this first-cause matrix; the subsequent
[1.23 adopted-Stop qualification](audit-0.6-adopted-stop-late-replies.md) covers them.
