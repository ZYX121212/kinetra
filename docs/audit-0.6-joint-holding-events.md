# Record and independently replay joint holding expiry

Date: 2026-09-13

A joint watchdog holding expiry previously froze event capture without retaining
its cause in the stream. The independent fault snapshot preserved it, but an
export of the event prefix alone could not explain why execution stopped.

`JointHoldingDeadlineReached` now carries the original primary action identity,
its nonrenewable holding deadline and actual detection time. Event construction
requires detection at or after the deadline on the same clock, then recording
at or after detection. The private protocol is exactly 1.11; tag 51 represents
this event explicitly. Missing timestamps, malformed identity, early detection,
foreign clocks and recording before detection fail domain decoding.

The joint journal appends this event when the watchdog first selects holding
expiry, before retaining the existing `FaultPath` incompleteness marker. Further
supervision does not duplicate it. If recording had already failed, no earlier
evidence is overwritten; the independent fault snapshot remains available.

Replay requires the actual typed joint command and its Stop reservation, plus
independently supplied timing configuration. It recomputes the deadline from
the original command-safety evaluation and maximum holding interval, binds the
primary action even after arrival Stop activation, and rejects detection at or
after the higher-priority session or primary completion deadline. Already verified
normal Stop observations cannot be relabelled as holding expiry. The resulting
`JointHoldingExpired` phase has no conclusion or terminal receipt and rejects
fabricated success or other continuation. This is a validated interrupted prefix,
not yet a complete recovery history.

Tests cover actual simulation expiry and automatic capture, protobuf byte
roundtrip, malformed input, action/deadline mutations, missing independent timing,
higher-priority deadlines, primary identity after arrival Stop activation,
repeated supervision, fabricated success and an
already verified Stop. No dependency, crate or module boundary changed. Existing
central event declarations, protocol mapping and offline replay responsibilities
remain in their established files; simulation fixtures are test-only.

Complete fault/cancellation Stop histories, durable joint fault export, worker
integration and hardware qualification remain unfinished. The runtime still
requires its owner to supervise and route the independent Stop after this event.

Validation: formatting, all-target workspace compilation, warnings-as-errors
Clippy and 12-crate architecture metadata checks passed. Pinned protoc 35.1
regeneration matched every committed DTO byte-for-byte. All-target workspace
tests passed: 1,061 tests in 28 groups, zero failed or ignored, including all
39 supervised-process tests. Both native-library variables selected qualified
ONNX Runtime 1.23.2; zero native skip notices. Log:
`/tmp/kinetra-joint-holding-events-qualified.log`.
