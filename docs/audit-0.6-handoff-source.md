# Offline handoff recovery checks its original source

An intact local capture could be archived with its exact handoff report, but a
recovery tool had no reusable check joining that capture to the original failed
external stream. `EpisodeStreamRecovery::validate_handoff_capture` now checks
runtime, generation, episode and execution identities and exact equality of every
persisted prefix event, including causal IDs, payloads and recording timestamps.
It requires the capture's final explicit handoff report and rejects an original
stream that already has a complete footer.

The persisted prefix must end before the first local-only/rejected sequence.
It may be shorter than the accepted handoff prefix: a recording worker can lose
queued events before writing them. The check does not equate handoff acceptance
with persistence, or synthesize missing original frames. Unfinished and torn-tail
sources are both supported after their complete frames have passed ordinary
stream checksum, identity and count validation. Complete corrupt frames remain
errors under the existing reader.

This is a bounded, allocation-free comparison on already decoded sources. It
checks source consistency, not authority, authentication, causal legality,
physical stopping or storage durability. Independent causal replay with trusted
joint limits/timing is still required. The original stream remains unfinished;
its status and bytes are never changed or implicitly sealed.

The existing offline tool now supports:

```bash
cargo run -p kinetra-agent --example episode_archive -- \
  --recover-handoff original.stream local-capture.pb new-archive.pb \
  1 -1 1 1 1 0.001 0 100 20
```

The nine numeric arguments retain the existing independent device, limits,
verification tolerances, holding and Stop timing contract. The tool first checks
source consistency, then causally replays the capture, and only then publishes
through `new-archive.pb.pending` to a new, non-overwritten destination using the
existing synchronized staged publication path. It never actuates a device.

Tests build a real simulated recording-degradation execution with verified Stop
and a failed task terminal. They encode and reopen its reported archive, compare
empty, shorter and exact handoff prefixes under unfinished and torn status, and
independently replay the result. Rejection tests cover all four identity fields,
a changed event ID, a persisted event beyond the handoff boundary, missing reports
and sealed originals. Original prefixes still cannot convert to complete archives
after a successful comparison.

No schema, protocol version, dependency, crate or module boundary changed. The
existing incremental-stream module owns this source consistency check; the
existing example owns argument adaptation and publication orchestration.
Process loss before exporting local memory, authentication, genuine hardware,
storage-device power cuts and the excluded native simulator remain unqualified.

## Qualification

The workspace/all-target run exited successfully: 1,152 tests passed in 30 groups,
zero failures or ignored tests and no native-backend skip notices. It includes
all 52 joint archive tests and 39 supervised-process tests (8.43 seconds). Log:
`/tmp/kinetra-handoff-source-qualified.log`. Both new source-consistency tests
also passed in isolation. The final example after extracting its private recovery
helper passed both example tests. The new protocol source-consistency API is
exercised by real simulator/stream/archive integration tests, rather than inferred
from the example's argument tests. The complete new command invocation and publication sequence were not separately
run against fixture files in that initial qualification. Subsequent file-command
qualification is recorded below.

Final formatting, workspace/all-target compilation and warnings-as-errors Clippy
passed. Architecture metadata validation passed for all 12 crates. Pinned protoc
35.1 verified all committed DTOs byte-for-byte. The native test run used both
library selectors for the qualified macOS ARM64 ONNX Runtime 1.23.2 library.
No handshake deadlines or control behavior were relaxed; passing this run does
not resolve the previously documented host startup-delay observations.


## File-command qualification

`tools/qualify_handoff_command.py` builds the ordinary executable and generates
new fixture files through a real simulator recording-degradation execution. The
fixture test writes only into its newly created owned directory, verifies source
statuses and causal outcomes, and cleans up by default. Setting
`KINETRA_HANDOFF_FIXTURE_DIRECTORY` explicitly retains the files for this command
qualification; an existing directory is rejected rather than overwritten.

The script invokes the ordinary `episode_archive` executable against ten cases:
exact, shorter and torn prefixes; an overrun prefix; a sealed original; a
structurally valid capture with an impossible preparation handoff boundary;
wrong-device replay configuration; missing timing parameters; an existing
destination; and existing staging. Successful publications must exactly equal
the capture bytes, remove staging, show a failed task terminal with independently
verified Stop, and pass a separate reopened `--joint` invocation. Every input
file's SHA-256 must remain unchanged through all cases.

Source and causal rejection must occur before either output or staging creation.
An existing destination is preserved; the publication failure retains the exact
synchronized capture staging under the existing explicit-recovery contract.
Existing unrelated staging remains byte-identical and cannot be overwritten.
This tests ordinary file operations and failure ordering, not storage survival
under physical power loss.

All ten ordinary command cases passed. The JSON records exact exit codes,
stdout, stderr and original input hashes. Fixtures, successful outputs and the
JSON report were retained in `tmp/qualified-handoff-command-lx2zfndk/`.
Three successful commands exited zero and passed independent reopened replay;
seven negative cases exited nonzero with the required file-preservation behavior.
The first harness invocation incorrectly required absent staging after a
destination collision. Inspection of the existing publication contract showed
that synchronized staging is deliberately retained; the harness was corrected,
without changing production publication behavior, and the complete ten-case run
then passed.

Final workspace/all-target tests passed 1,153 tests in 30 groups, with zero
failures or ignored tests and no native-backend skip notices. This includes all
53 joint archive tests and all 39 supervised-process tests (8.43 seconds). Log:
`/tmp/kinetra-handoff-command-qualified.log`. Final formatting, compilation and
warnings-as-errors Clippy passed, as did metadata validation for all 12 crates.
Both native selectors used the previously qualified ONNX Runtime 1.23.2 library.
No dependencies, schema, public APIs, control paths or module boundaries changed
in this qualification follow-up. Startup reliability, memory loss before local
export, physical hardware and storage-device power-cut durability remain open.
