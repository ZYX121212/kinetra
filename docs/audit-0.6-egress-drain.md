# Preserve queued egress output after control-owner exit

Date: 2026-09-08.

The worker egress loop previously returned as soon as its response and evidence
producers were abandoned. Abandonment establishes producer lifetime, not queue
emptiness. If control queued a final drain response behind a heartbeat and
exited before egress consumed the heartbeat, egress could drop the drain and
close the connection. The supervisor then observed EOF while awaiting the
required `WorkerDraining` frame and classified the boundary as a protocol
failure despite previously retained terminal evidence.

The corrected loop samples producer closure **before** polling and exits only
after a cycle consumes no response or evidence from those closed producers.
Closure before the empty polls ensures no final publication can race between
the empty checks and the closure observation. Each iteration still consumes
at most one item per lane; storage and control-thread work remain bounded.
The normal explicit drain retains its existing outstanding-evidence check.
No protocol reason, evidence validation or supervisor exit rule is relaxed.

A deterministic regression queues acceptance, heartbeat and drain before
dropping both producers and starting egress. Before the fix the test fails with
`UnexpectedEof` after acceptance; afterward all three frames arrive in order,
followed by EOF. This proves an actual shutdown race independently of host
scheduling and covers a mechanism consistent with the previously observed
cancellation `ProtocolFailure`. It does not establish that every historical
intermittent evidence failure had the same cause.

Pre-fix reproduction log: `/tmp/kinetra-egress-regression-before.log`.

Validation passed: formatting, workspace all-target compilation, Clippy with
warnings denied and architecture metadata for all 12 portable/excluded-native
crates. The workspace suite passed 954 tests in 28 groups with no ignored tests
(`/tmp/kinetra-egress-drain-tests.log`). Three additional complete supervised
process suites each passed all 39 cases, including cancellation, target clamping,
parent-loss, automatic drain and forced reaping
(`/tmp/kinetra-egress-drain-process-repeat.log`). Native ONNX used the existing
qualified 1.23.2 library; no physical hardware or excluded MuJoCo run is claimed.

Native-coverage correction (2026-09-11): the native-execution claim above is
superseded by the [cancellation qualification audit](audit-0.6-joint-cancellation.md).
Supplying only `ORT_DYLIB_PATH` does not activate this repository's
`KINETRA_ONNXRUNTIME_LIBRARY`-gated tests. The historical Cargo counts alone
do not prove native execution; the replacement run explicitly sets the correct
gate and checks the uncaptured log for skip diagnostics.
