# V0.6 deployment recording and replay

The model-deployment owner now exports evidence to seal, persist, reopen, and
reconstruct its recorded revision selection. This implements the recorded
model-upgrade-history portion of the Physical AI vision.

## Data and ownership

`ModelDeploymentHistory<CAPACITY>` in core validates one model and one exact
coordinator registration. It starts from empty model slots and rejects resource
or model substitution, duplicate execution/correlation identities, regressed or
cross-clock times, and discontinuous before/after selections. Failed append
leaves history unchanged. Storage and duplicate checks are capacity-bounded.

`ModelDeploymentJournal<CAPACITY>` in protocol adds episode, source runtime
generation, exact artifact version, receipt count, and SHA-256 over canonical
Protobuf. The manager's `emitted_receipt_count()` includes overwritten ring
entries; sealing compares that value against the collected history. This catches
lost rejected operations even when both model slots remained empty. Collect
returned receipts as operations occur when the manager ring is too small; do not
replace the cumulative source count with its retained ring count.

The independent v1 format is `proto/deployment.proto`. Timestamps, leases, and
backend codes reuse the control schema; private worker protocol stays at 1.2.
Pinned Protobuf 35.1 generation checks all three committed DTO files. No new
crate or dependency edge is introduced.

## Persistence and inspection

Outside actuator control, construct history from the deployment owner's returned
receipts, then seal and save it:

```rust,ignore
let journal = ModelDeploymentJournal::new(
    episode_id, runtime_generation, history, deployment.emitted_receipt_count(),
)?;
let mut file = std::fs::OpenOptions::new()
    .write(true).create_new(true).open(path)?;
journal.write_to(&mut file)?;
file.sync_all()?;
```

The writer flushes the sink; generic `Write` cannot guarantee disk durability.
File owners call `sync_all`, as the end-to-end test does. Crash-safe publication
of new paths can also require platform-specific parent-directory synchronization;
the generic writer does not implement that policy. Partial writes and failed
flushes return typed errors without retries or successful-persistence claims.

Inspect an artifact without loading a model or device:

```bash
cargo run -p kinetra-agent --example deployment_journal -- /absolute/path/to/log.pb
```

The inspector validates the complete artifact before printing its episode,
generation, model, causal timeline, outcomes, and reconstructed selection. It
uses the adapter's existing dependency boundary. The ordinary `kinetra replay`
physical-demo command has not been expanded to read these independent artifacts.

## Bounds and limitations

- Artifacts are bounded to 4 MiB and 4096 receipts, or a smaller caller capacity.
- The reader checks repeated-message counts before Protobuf allocates receipt
  DTOs, preventing empty-message allocation amplification.
- Checksum and canonical reencoding reject corruption, unknown/duplicate fields,
  concatenated artifacts, and trailing/noncanonical bytes.
- Receipt decoding reenters domain validation. Unknown versions/enums, missing
  fields, invalid lease evidence, and discontinuous history fail even if the
  checksum is recomputed. No partial replay object escapes.
- Replay reconstructs recorded selection; it never reacquires resources, loads
  a model, or writes an actuator.

The checksum detects accidental corruption, not malicious replacement of an
artifact and checksum together. Source/storage trust remains the caller's
responsibility. This v1 artifact is a finalized bounded recording, not a
write-ahead log. A separate [v2 incremental stream](audit-0.6-deployment-stream.md)
now records individual receipts and recovers explicitly incomplete prefixes.
Health notifications and inference payloads are not deployment selection
receipts. Automatic restart, durable heterogeneous output receipts, and
cross-process arbitration remain open work.

## Linking a physical Episode

`CausalReplay::replay_with_deployment_history` now cross-validates one physical
execution against one complete model deployment history. It first runs ordinary
causal replay, checks the declared episode identity and cumulative receipt count,
then attributes each selected motion-model result to the revision active from
inference request through policy selection. Delayed recorder timestamps do not
shift that interval. The returned summary preserves the actual physical replay
phase and reports the number of linked selections; zero does not prove deployment.

```rust,ignore
let summary = CausalReplay::replay_with_deployment_history(
    execution_id, &events, event_loss, journal.episode_id(),
    journal.history(), source_emitted_receipts,
)?;
```

Capture the source count and history after all selections being checked. After
decoding a sealed journal, its validated history length is its recorded source
count, but that does not prove the artifact covers later activity. The caller
must also establish that both artifacts came from the same source runtime
generation: bare execution events do not themselves carry a runtime-generation
envelope. Episode and clock equality are consistency checks, not authentication.

Core's allocation-free `validate_active_interval` returns the exact initial
load, upgrade, or rollback receipt that activated a revision. For this strict
single-owner qualification, lifecycle work must complete by inference start or
start strictly after selection; even a rejected operation overlapping that
inclusive interval is rejected. A rollback does not authorize an inference that
spans the intervening upgrade. A retired model's old output cannot be attributed
as a current selection simply because it completed before retirement.

This joins recorded model/revision selection, not deployment artifact digests,
health-change notifications, or heterogeneous model outputs. Fallback and rejected
model results retain ordinary causal validation but are not counted as learned
selections. Multiple model histories, unified on-disk Episode bundles, automatic
CLI correlation, and live cutover invalidation remain separate implementation work.

## Evidence

Protocol tests round-trip all five actions and every failure/backend code,
including 8 GiB resource units. They reject forged evidence, every truncated
byte prefix, checksum changes, unknown fields, wrong versions, missing counts,
excess empty nested messages, and source/partial-write/flush failures. An
oversized source test proves the reader consumes at most the byte limit plus
one sentinel byte, instead of draining an arbitrarily large source.

The cross-layer test in `kinetra-agent/tests/model_deployment_journal.rs` runs a
real deployment manager with a deterministic model backend through initial
load, rejected candidate, upgrade, failure, rollback, and explicit unload. It
writes, synchronizes, closes, and reopens a file, then compares every receipt
and final selection. A second case verifies that overwritten no-op failures
cannot be sealed as a complete recording.
The reopened history also attributes a real manager-produced inference after
rollback to the rollback operation, rather than to the original load.
Protocol tests cover attribution before load, during load, across upgrade and
rollback, after unload, with the wrong revision/model/clock, and at exact interval
boundaries. Runtime orchestration tests join a learned command clamped by command
safety to deployment evidence; mismatched episode/count, overlapping or missing
load, and forged physical selections fail. Rule fallback reports zero links.

Qualification also covers workspace formatting, all-target compilation and
Clippy with warnings denied, workspace tests, Rust 1.85.0 compilation, the
runtime ownership compile-fail doctest, warning-free API documentation, pinned
Protobuf regeneration, architecture metadata, and offline dependency checks.
The excluded MuJoCo worker passes the shared-transport Clippy build with
`DOCS_RS=1`; that is a compilation check, not a native simulator execution.
Three optional native ONNX adapter tests and the native ONNX-to-simulation
integration test return early because
`KINETRA_ONNXRUNTIME_LIBRARY` is unset in this environment; their native behavior
is not qualified by this run.
