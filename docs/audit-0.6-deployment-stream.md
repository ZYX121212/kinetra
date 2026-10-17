# Incremental deployment recording and interrupted-prefix recovery

`DeploymentStreamWriter` writes one receipt after each deployment operation,
before the source manager's bounded ring can overwrite it. A dedicated recording
worker owns file I/O; the deployment manager and actuator control do not acquire
file handles or wait for the recorder. The subsequent
[background recorder](audit-0.6-background-deployment-recording.md) now supplies
bounded handoff and a loss-latched overflow policy; application forwarding and
recording admission remain explicit integration work.

## Format and completion

The stream uses standard length-delimited Protobuf `SealedJournal` envelopes
and the existing `Journal`/`Receipt` DTOs. Its exact semantic version is **2**;
the independently sealed v1 format, frozen schema bytes, generated DTOs, and
private control protocol 1.2 are unchanged. V1 journal readers reject v2 bodies.

The canonical body of every record repeats episode, runtime generation, model,
and coordinator identity. Its checksum is SHA-256 of the previous checksum
concatenated with this body; the header's previous checksum is 32 zero bytes.
Both envelopes and bodies must reencode byte-for-byte canonically.

- Header: no receipts, count zero.
- Data: exactly one receipt, count exactly one greater than the preceding count.
- Footer: no receipts, exact nonzero source count, followed by EOF.

Domain history validation checks identities, ordering, time, resource evidence,
and before/after continuity. Deletion, duplication, reordering, identity changes,
and full-record corruption fail closed; the reader does not search past bad data.
The checksum detects corruption, not malicious replacement or authentication.
A valid footer proves only the declared recording, not absence of later activity.

## Bounded recovery

The reader checks length delimiters before body allocation. Limits are 16 KiB
per envelope, 4 MiB per stream, and at most 4096 receipts (or the caller's smaller
capacity). Repeated receipt counts are checked before DTO allocation. Records
are emitted once, rather than reserializing the entire history on every append.

`DeploymentStreamRecovery` distinguishes three outcomes:

- `Complete`: verified footer and EOF; conversion to the sealed-journal API is allowed.
- `Unfinished`: EOF at a record boundary, with no footer.
- `TornTail`: EOF inside a delimiter or body after a valid header.

Incomplete outcomes expose only fully validated receipts and `valid_bytes`, the
exact end of the valid prefix. `into_journal` rejects both incomplete outcomes.
Missing/torn headers, corrupt complete records, unsupported versions, invalid
evidence, excess bounds, trailing data after a footer, and I/O errors return
errors without a partial recovery object. EOF does not prove why a writer stopped.

## Writer ownership and durability

```rust,ignore
let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
let mut writer = DeploymentStreamWriter::<_, 4096>::new(
    file, episode, generation, model_id, coordinator,
)?;
// On the non-control recording worker, for every returned operation receipt:
writer.append(&receipt, manager.emitted_receipt_count())?;
writer.sync_all()?;
// At a deliberate end of the recording:
let file = writer.finish(manager.emitted_receipt_count())?;
file.sync_all()?;
```

Append and finish flush the sink but do not claim disk durability. The file
specialization provides `sync_all` for accepted records; the returned file must
also be synchronized after the final footer. Platform-specific parent-directory
publication, device power-loss guarantees, and hardware safety are not implied.
Any write, flush, or synchronization failure poisons further writes. Drop never
adds a footer. Domain/count rejection happens before emission and leaves a writer
usable for supplying the correct next receipt. No automatic retry, tail repair,
file truncation, resume, model reload, or actuator action occurs during recovery.

Inspect either a complete stream or its diagnostic prefix:

```bash
cargo run -p kinetra-agent --example deployment_journal -- --stream /absolute/path/log.pb
```

The inspector prints status, valid boundary, and recorded history. An incomplete
stream prints its diagnostic prefix but exits unsuccessfully; it does not present
the recorded selection as live health or a completed execution.

## Evidence and remaining work

Protocol tests cover every byte prefix, source-count gaps, duplicate receipts,
version/identity substitution with repaired checksums, record removal/reordering,
unknown/noncanonical fields, preallocation bounds, partial writes, flush failure,
poison state, failed reads, incomplete headers, and rejected empty completion.

Cross-layer file tests append and synchronize receipts while a capacity-one
manager overwrites its own ring, then finalize, reopen, and compare both receipts
and revision selection. A subprocess loads and upgrades a model, synchronizes
its incremental records, then exits with code 17 without running Rust destructors
or writing a footer. The parent recovers both records as `Unfinished`, checks the
active/rollback revisions, and verifies that journal conversion is prohibited.
This qualifies abrupt process exit, not a machine power cut or storage-device
failure; deterministic byte-prefix tests separately cover interrupted writes.

The inspector was also run against the abrupt-exit artifact: it printed both
receipts, `Unfinished`, and the 835-byte valid boundary, then exited with status
1 as required for incomplete evidence. Workspace formatting, all-target check,
Clippy with warnings denied, and the workspace test command passed. The run
reported 662 test cases; four optional native ONNX cases return early because
`KINETRA_ONNXRUNTIME_LIBRARY` is unset. The subprocess helper's standalone test
is inert, but its actual recording/exit behavior is exercised by its parent test.
Rust 1.85.0 compilation, warning-free API docs, the runtime ownership compile-fail
doctest, pinned byte-for-byte Protobuf generation, architecture metadata, offline
dependency checks, and the excluded MuJoCo worker's shared-feature Clippy build
(`DOCS_RS=1`, not native execution) also passed.

Unified physical/model Episode bundles, default application recorder wiring,
segmented long-running storage, recovery-to-new-generation policy,
artifact authentication, and production deployment qualification remain open.
