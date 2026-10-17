# Adopted Stop phase after late pre-fault replies (private 1.23)

A regression test reproduced a valid runtime history rejected by offline replay:
a normal-arrival Stop timed out while awaiting acknowledgement, its ACK was
received late, and a later holding check selected the higher-priority first
fault. Replay restored Acknowledged from the retained reply and then required
an observation-stage timeout. The flight had actually remained timed out in its
original awaiting-ACK phase. Late device failure reports had the analogous gap.

Existing Stop binding now restores the phase using actual completion reception
and the original exclusive Stop deadline. A reply received at or after that
deadline is retained while the timeout is checked in the original awaiting-ACK
phase. Timely replies preserve their existing phase, including timely failed
Stop settlement. A retained late reply is marked consumed, so a duplicate cannot
be accepted after terminal settlement. No flight, command or deadline is renewed.

The regression matrix covers holding expiry, primary completion expiry and
session expiry, each following a late ACK or injected transport-failure report.
Tests use actual simulated arrival measurements and physical Stop writes. They
verify the exact selected cause, unchanged Stop submission/deadline, first Stop
timeout occurrence, absence of a physical conclusion, and equivalent sealed-
archive roundtrip replay. Negative tests require precise rejection of a duplicate
reply received at the later terminal time and a changed observation-timeout stage.
The latter cannot pass merely by relying on event ordering or malformed metadata.

The fix is confined to the existing offline replay owner and test fixture. No
control-path work, allocation, dependency, crate or module boundary was added.
Private live peers require exact 1.23; wire DTOs and archive/stream versions are
unchanged. Rejected Stop admission, complete recording-degradation histories,
physical hardware and excluded native simulator qualification remain unfinished.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,123 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 28 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Test output:
`/tmp/kinetra-adopted-stop-late-replies.log`.

Architecture metadata checks passed for all 12 declared crates. Pinned
libprotoc 35.1 verified every committed DTO byte-for-byte. These checks do not
qualify physical hardware, storage power-cut behavior or the excluded native
simulator workspace.
