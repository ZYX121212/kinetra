# Incremental execution stream and diagnostic recovery

The existing offline archive boundary now includes `EpisodeStreamWriter` and
`EpisodeStreamRecovery`. Their private implementation file stays under the
archive module's ownership. No crate, dependency or control/device boundary is
introduced. The implementation reuses standard length-delimited Protobuf,
existing Archive/SealedArchive DTOs and the deployment stream's chained SHA-256
record convention; it does not create a new message serializer.

## Contract

Independent stream version 3 is distinct from sealed archive version 2 and the
private live protocol version 1.14. A header fixes runtime, generation, episode
and execution identity. Every following data record carries one supported
execution-event DTO and its cumulative source count. An explicit empty footer
must match the final nonempty count and a terminal-shaped history. The schema
bytes and generated DTOs do not change.

A writer accepts only contiguous zero-based event sequences and unique nonzero
IDs, consistent identities and recording chronology. It permits the same deferred
joint evidence needed by archive version 2. A record is limited to 64 KiB event
bytes plus envelope allowance; retained history is capped at 4,096 events and the
whole stream at 16 MiB. Each append grows the file by one event, not another
full-history snapshot. Invalid domain/count input does not append bytes. Any
write, flush or file-sync failure permanently poisons continuation and sealing.
Source owners must treat rejected appends as incomplete recording, never supply
a truncated retained count as the complete source count.

These methods allocate and may block. They run outside control, with an explicit
file `sync_all` option. They do not imply directory publication durability. The
new interface still needs a bounded nonblocking submission connection to a
separate file worker before production joint control can continuously feed it.
Existing control remains independent of disk/network latency.

## Recovery

Recovery is read-only and reports `Complete`, `Unfinished`, or `TornTail`, together
with the exact last valid frame offset and recovered events. Missing/invalid
headers, complete corrupt frames, invalid chains, identity/count contradictions,
unsupported versions, exceeded bounds, trailing bytes after a footer and I/O
errors reject the artifact. Only actual EOF produces a diagnostic prefix.

Even a prefix containing a task terminal cannot become an `EpisodeArchive`
without a verified stream footer. A complete stream converts through the existing
archive validation. Neither framing nor a checksum proves physical outcome,
causal correctness, authenticity or the absence of later unrecorded events;
trusted runtime replay remains mandatory. Recovery never repairs files or
reissues physical commands. Unsupported control DTO variants (for example the
current generic StatePublished event) remain rejected, rather than silently lost.

The offline example can inspect supported motion or joint streams:

```text
cargo run -p kinetra-agent --example episode_archive -- --stream episode.stream
cargo run -p kinetra-agent --example episode_archive -- \
  --stream-joint episode.stream 1 -1 1 1 1 0.001 0 100 20
```

It reports stream completeness separately from replay phase and verification.
Header-only evidence reports unknown task/physical outcome. Learned-policy
selection still requires deployment-linked replay and is rejected by this
standalone inspection path.

## Verification scope

Protocol tests truncate a complete stream at every byte, verify the exact retained
prefix and status, reject complete corruption and trailing bytes, reseal malformed
identity/count/version/shape records to test semantic checks independently of
checksums, inject partial writes and flush failures, and ensure an I/O read error
is not mistaken for recoverable EOF.

A real SimJoint/Skill execution writes newly captured events between execution
steps to a file outside control. Reopening before terminal yields a replayable
running prefix; reopening after terminal but before footer remains incomplete;
only explicit finish and sync yield an archive with exactly the original events
and failed-task/verified-Stop conclusion. This qualifies incremental file records
and recovery, not an actuator-thread disk writer, unbounded logging, process
power-cut durability or complete coverage of every joint watchdog cause.

Final validation passed: formatting, all-target workspace compilation and Clippy,
pinned protoc byte-for-byte generation, 1,085 tests in 30 groups (zero failed,
ignored or native-skipped tests), and architecture metadata validation. Native
tests used qualified ONNX Runtime 1.23.2. Full log:
`/tmp/kinetra-episode-stream-qualified.log`.
