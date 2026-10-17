# Carry the primary dispatch window through the device queue

Date: 2026-09-11.

Guarded admission previously checked a live session and command holding window
but discarded those deadlines before the device queue. A queued command could
therefore cross the session boundary and still write under its longer permit.

The joint device contract now requires `submit_before`, retaining an additional
exclusive dispatch deadline alongside the unique permitted token. The ordinary
`submit` convenience method supplies permit expiry. Guarded primary admission
supplies the earlier session/holding deadline. The flight retains that same
deadline and independently rejects ACKs claiming a write at or beyond it.

`SimJoint` stores the deadline in its existing fixed ordinary/Stop slots. At
actual simulated handoff it checks the deadline before consuming dispatch
authorization or changing velocity/watchdog age. Expired queued work produces
one exact `Expired` completion. Existing permit checks still apply, even if a
caller supplies a later additional deadline. Lease renewal cannot mutate an
already queued action. The Stop reserve uses its independent authorization and
is not accidentally tied to the expired primary window.

Tests cover dispatch immediately before, exactly at and after expiry, separate
lease versus holding limits, renewal while queued, independent verified Stop
after rejection, forged out-of-window ACK rejection without loss of the actual
failure, invalid/foreign deadline admission and unchanged watchdog age when an
expired Stop is rejected. The latter deliberately preserves moving uncertainty
until the independent drive watchdog trips; no Stop ACK is fabricated.

This is a domain/runtime/simulation handoff guarantee. The physical joint adapter
must implement the same mandatory method before it can implement `JointDevice`.
There is still no claim of real hardware qualification, cancellation of a write
already in progress, full normal-arrival execution, joint replay, or a physical
stopping deadline after a timely write.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata and 996 tests in 28 groups. Both native
library variables selected the qualified ONNX Runtime 1.23.2 dylib; no `skipped:`
diagnostics occur in the uncaptured log `/tmp/kinetra-joint-handoff-tests.log`.
All 39 supervised-process cases passed. Excluded native workspaces and physical
hardware were not qualified.
