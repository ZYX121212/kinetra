# Actual ACK reception for joint observation timeout (private 1.24)

A regression reproduced a qualified observation-timeout history even after the
Stop's `JointCompletionReceived` was replaced by legacy Dispatched/Acknowledged
records. The legacy ACK retained physical dispatch and acknowledgement times but
lost actual reception. Under holding, primary or session expiry, adoption could
then assume the Stop had progressed to awaiting observation. That phase cannot
be established without knowing whether reception preceded the Stop deadline.

Adopted Acknowledged/Observed Stop now requires explicit ACK reception. The
observation-timeout handler independently requires reception strictly before the
original exclusive completion deadline, on the same clock. Missing evidence
returns the named timing-contract error. No reception is inferred from physical
ACK time or the event recording envelope. Late replies continue through the
already qualified acknowledgement-timeout path without revival.

Regression coverage creates actual simulator arrival and Stop writes followed by
timely ACK and missing final observation under three higher-priority causes.
Moving capture of every event to a later time preserves the original qualified
failure result. Replacing only the Stop receipt with legacy records preserves
structural sealed-archive encode/decode, but causal replay rejects it with the
precise timing error. Thus structural readability and delayed capture remain
separate from outcome qualification.

The change stays within existing offline replay and integration-test owners.
No dependency, crate/module boundary, allocation or blocking control-path work
was added. Exact private live peer version is 1.24; wire DTOs and archive/stream
versions are unchanged. Rejected Stop admission, complete recording-degradation
histories, physical hardware and excluded native simulator qualification remain
unfinished.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,124 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 29 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Test output:
`/tmp/kinetra-timeout-reception-evidence.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified committed DTOs byte-for-byte. These checks do not qualify
physical hardware, storage power-cut behavior or the excluded native simulator.
