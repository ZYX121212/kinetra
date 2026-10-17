# Preserve fault evidence after normal journal capture freezes

Date: 2026-09-12

Normal joint event capture intentionally freezes on cancellation, capture failure
or an accepted owner failure. Previously, subsequent Stop acknowledgements,
timeouts and measured outcomes were available only in the live flight objects.
Retaining the journal alone lost that physical evidence.

`JointRecording::fault_snapshot` now exposes a separate fixed-storage snapshot.
It retains the watchdog's immutable first cause and the latest accepted evidence
for the primary and independently submitted Stop: exact command/permit and
physical dispatch cutoff, submission time, completion deadline, flight phase,
owner completion, its actual runtime reception time, first timeout and measured verification. It carries no device
handle or executable permit. No accepted Stop flight means `stop()` is `None`,
including when submission failed after the watchdog latched its cause.

Capture runs after supervision/cancellation and routing, and after both successful
and rejected flight observation attempts because a rejected observation can latch
a timeout. It continues independently of normal event capacity or first capture
failure. No allocation, queue, I/O, clock sampling or extra supervision was added.
The last watchdog check timestamp remains explicitly separate from later routed
or measured evidence; copying a snapshot preserves an immutable detached value.
Normal successful execution does not acquire a fault snapshot.

Reception time is stored only after a completion passes flight validation; rejected
or duplicate evidence cannot replace it. Later observations and watchdog checks
leave it unchanged. A test separates physical ACK at 1 ms, actual reception at
5 ms, moving feedback at 6 ms and observation-triggered timeout at 20 ms. Before
any subsequent watchdog check, the snapshot already holds the first timeout and
the prior accepted mismatch while preserving the 5 ms reception timestamp.

Tests cover cancellation followed by actual simulated Stop dispatch and feedback,
copying evidence before releasing the execution, late ACK after Stop timeout,
Stop submission rejection, and a completely exhausted normal journal. First cause,
first timeout and capture failure remain unchanged; accepted physical Stop proof
never turns the interrupted task into success. The existing normal replay test
also checks that its fault slot stays empty.

This is the latest accepted physical evidence, not a complete event history.
Earlier observations are not reconstructed, and event-only export does not include
this slot. Complete fault/cancellation event encoding, durable export and replay
remain unfinished. No wire schema, dependency, crate or module boundary changed.
The recording implementation remains below 500 lines; the expanded existing
simulation fixtures remain test-only. Real hardware qualification is unchanged.

Validation: formatting, all-target workspace compilation, warnings-as-errors
Clippy and 12-crate architecture metadata checks passed. Full workspace all-target
tests passed: 1,057 tests in 28 groups, zero failed or ignored, including all
39 supervised-process tests. Both native-library variables selected the qualified
ONNX Runtime 1.23.2 library; zero native skip notices. Log:
`/tmp/kinetra-joint-reception-time-qualified.log`.
