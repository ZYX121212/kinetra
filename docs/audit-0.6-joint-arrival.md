# Compose joint policy, safety, dispatch and measured arrival

Date: 2026-09-11.

The earlier simulated joint flight tests constructed approved commands directly.
The new arrival composition tests instead pass a typed target through the real
intent safety decision, bind its state evidence into a finite two-use execution
permit, run the position policy, independently check its command, and submit the
result to the simulated owner. Authority is a locally constructed grant fixture;
this does not qualify a public Skill or authenticated admission path.

Both positive and negative targets reach the requested angle while still moving.
That observation cannot produce a success receipt. The position policy then
generates an explicit Stop, independently checked and authorized with the second
permit use. The bounded router delivers its distinct actual-write ACK. Only fresh
feedback proving both target tolerance and zero velocity permits a receipt bound
to that Stop action. A third safe command still fails exhausted authorization.

A second test delays the Stop write in both directions. The joint stops outside
target tolerance, so neither physical stationarity nor its ACK produces success.
These are four deterministic scenarios in two behavioral tests, using the actual
existing policy/safety/permit/flight/router/verifier contracts.

The successful fixture writes Stop exactly at the configured holding boundary.
The delayed fixture deliberately exceeds that assumption and detects the outcome
mismatch; it does not prove that such overrun is prevented. A production execution
owner enforcing the holding deadline, normal arrival and session supervision as
one lifecycle is still required. No background control loop, Skill adapter,
joint event replay, physical braking model or hardware qualification is added.

Qualification: formatting, workspace all-target check, Clippy with warnings denied,
12-crate architecture validation and 987 tests in 28 groups passed. Both native
library environment variables explicitly selected the previously hash-qualified
ONNX Runtime 1.23.2 dylib. No `skipped:` diagnostics appear in the full uncaptured
log `/tmp/kinetra-joint-arrival-tests.log`; all 39 supervised-process cases passed.
Excluded native workspaces and physical hardware were not tested.
