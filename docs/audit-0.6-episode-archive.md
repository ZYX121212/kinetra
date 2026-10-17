# Offline Episode archive and executable recording

## Implemented boundary

The existing protocol adapter now provides `EpisodeArchive<EVENTS, DEPLOYMENTS>`:
one physical execution's typed events and an optional complete model deployment
journal in one checksum-sealed Protobuf file. Runtime, generation, episode, and
execution identities are retained. An embedded deployment journal must match
the physical episode and runtime generation; a caller cannot silently join a
journal from another generation merely because a model revision number matches.

The independent `episode.proto` v1 schema and generated DTO are pinned alongside
the existing control, Agent, and deployment DTOs. Its SHA-256 is
`ed42cd5e3dd86cbc7839fbc5f558640d0c9cc230e74bfbe88c267ac4d27a8d96`.
No dependency, crate, live message kind, or existing protocol schema changed.
Domain/runtime crates still have no filesystem or protocol dependency.

The envelope is limited to 16 MiB, 4,096 events, and 64 KiB per encoded event.
The reader checks repeated-entry count and per-event size before decoding nested
event DTOs. Events use canonical control DTOs (introduced with 1.2 and now
extended with additive 1.3 fault variants); bulk
payloads remain handles. Construction/decoding checks the exact supplied source
count, sequence from zero, duplicate event identities, common execution/episode,
ordered recording and authoritative times, and a final verification or terminal
event. The model journal retains its own bounds, checksum, and causal validation.
Malformed, truncated, noncanonical, wrong-version, or identity-mixed files never
return a partial archive. Source count must come from complete trusted retention,
not be fabricated from a truncated ring.

An archive is an integrity envelope, **not a causal or physical success proof**.
The offline inspector runs `CausalReplay` before printing a validated timeline.
With model history it also runs deployment-linked replay and reports the exact
number of attributed learned selections. Without history it refuses to validate
learned-policy selections; rule-only executions correctly report zero. A checksum
does not establish authenticity, the origin of a claimed generation, artifact
provenance, current health, or permission to execute an action.

## Executable paths

The supervisor now accepts an explicit destination after the existing role and
target arguments. It reserves a new file before spawning the worker, never
overwrites earlier evidence, and saves only after invocation settlement and
worker shutdown. This synchronous final write and `sync_all` cannot block an
actuator control thread. It is a completed-run export, not a streaming durability
acknowledgement or crash recorder. Worker/process failure before export leaves
the reserved file invalid and must not be reported as successful recording.

```bash
cargo build -p kinetra-supervisor -p kinetra-worker
cargo build -p kinetra-agent --example episode_archive
target/debug/kinetra-supervisor target/debug/kinetra-worker \
  deterministic-sim-worker 0.25 --archive /absolute/new/episode.pb
target/debug/examples/episode_archive /absolute/new/episode.pb
```

The worker has completed and been reaped before the second command runs; replay
loads neither a model nor a simulator and sends no device commands. A retained
non-success terminal result is exported too, while the supervisor still exits
nonzero and reports its actual termination rather than claiming success.

An explicitly captured complete deployment stream can be joined into a new file:

```bash
target/debug/examples/episode_archive --join \
  /absolute/episode.pb /absolute/deployment-stream.pb /absolute/new/bundle.pb
```

Joining rejects unfinished/torn streams, mismatched identity, an already-embedded
journal, causal replay failure, and an existing output destination. Validation
precedes creating the new output. Both source files remain untouched. The output
contains a complete canonical deployment journal, not the original stream bytes.
No filesystem paths are followed from archive content. File synchronization does
not prove parent-directory publication or machine power-loss durability.

The actual command run exposed an outdated supervisor capability pin: the
portable worker now declares motion plus gripper, but the entrypoint still
expected motion only. It now pins the exact portable two-capability manifest;
native motion-only roles retain their existing smaller pin. Discovery checks
were not disabled or changed to accept arbitrary peer digests.

## Verification and remaining gaps

- Eight protocol tests cover roundtrip, frozen schema, identity/generation joins,
  source loss, sequences, clocks, nonterminal prefixes, every byte truncation,
  corruption, version/unknown/duplicate fields, nested tampering, repeated-entry
  allocation bounds, maximum read size, and I/O failure.
- An inspector test proves that an integrity-valid envelope with a fabricated
  verification event fails actual causal replay.
- Existing cross-process tests now roundtrip and replay real retained motion,
  gripper, and cancellation-terminal event streams through the archive.
- A real supervisor command completed the 0.25 m deterministic task, exported
  48 events, exited cleanly with the worker reaped, and a separate inspector
  process replayed it to `Completed` with `model_selections=0`. Reusing the same
  destination failed before worker startup and preserved the original file.
- The full portable gates passed and reported 692 tests (four native ONNX cases
  returned early without their runtime library). The generator verifies all four
  committed DTO files; architecture metadata and offline dependency checks pass.

The broader vision is not complete. In particular:

- Executable workers still use rule policies; the model manager/recorder is
  opt-in and not yet installed as a real model worker bootstrap. No model
  deployment evidence was invented for the rule-only command demonstration.
- These are single-execution/single-model archives, not multi-model/multi-child
  Episode datasets, sensor payload storage, authenticated bundles, rotation,
  incremental physical crash recovery, or automatic deployment restart.
- Native inference, native simulation, hardware safety, and production soak
  behavior are not proven by deterministic archive tests.
- The original 100 m and 1 m probes exposed missing wire event mappings, not
  failed local stopping: 100 m is clamped by workspace safety, while 1 m exceeds
  the policy deadline. These paths are now requalified under private protocol
  1.3 with 63-event terminal archives and independent replay. The worker also
  retains early admission termination without creating active control. This
  does not qualify all admission/active failure shapes in the parent validator.
  See the [terminal evidence audit](audit-0.6-terminal-evidence.md).
