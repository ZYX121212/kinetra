# Preserve bounded worker diagnostics instead of discarding all content

Date: 2026-09-11.

The previous development diagnostic drain counted retained bytes without storing
any of them. Consequently a worker could print its fatal error and exit with code
2 while the parent retained only EOF and a truncation count. This was a confirmed
observability defect; it did not establish the cause of the intermittent motion
worker exit reported in the Stop-reservation audit.

Development capture now keeps the last requested bytes of each stream, with a
hard 64 KiB per-stream ceiling independent of an oversized requested limit. It
continues draining after saturation and counts every discarded byte. Zero capacity
retains no content. Interrupted reads retry; other read errors preserve the tail
and are reported. A panicked drain marks its counters incomplete. Disabled capture
still uses null streams and retains no content.

WorkerLossReceipt exposes raw stdout/stderr tails and read-error kinds. The bytes
are untrusted diagnostics, never execution or safety evidence; truncation may
split a UTF-8 sequence. The monitor attaches results after joining diagnostic
drains. No device/control path waits for diagnostics, and no queue/dependency or
new architectural boundary was introduced. This does not change the pre-existing
drain join behavior for processes that leak inherited output descriptors.

Unit tests verify exact binary tails, zero capacity, huge requested capacity,
truncation counts, interrupted reads and partial data before a read failure. The
cross-process flood test now verifies actual stdout/stderr contents as well as
counts. Target-termination tests enable a 4 KiB diagnostic tail and print it only
when their outcome assertion fails, providing evidence for future reproductions.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata, and 1025 tests across 28 groups, including
all 39 supervised-process cases. Both native-library variables selected qualified
ONNX Runtime 1.23.2; there were no failed/ignored tests or native skip diagnostics.
Full log: `/tmp/kinetra-worker-diagnostic-tail-tests.log`.

The previously failing target-termination case additionally passed 20 consecutive
exact runs with diagnostic capture enabled; log:
`/tmp/kinetra-unreached-target-diagnostic-repetitions.log`. Its intermittent early
exit did not reproduce, so the root cause remains unresolved. These results prove
the capture fix and observed runs, not the absence of the original process fault.
