# V0.4.3 Zenoh cross-process generation rejection

On 2026-10-02 the approved qualification-only candidate was extended to send
foreign runtime-generation and pool-generation metadata between actual Zenoh
publisher/subscriber processes. Previously the executable matrix covered only
namespace substitution. Core contract tests alone could not establish that the
candidate preserves these other identities through its own metadata codec.

## Implemented fixture boundary

`tools/qualification/zenoh/src/main.rs` now uses a private `ReferenceTamper` enum
for None, Namespace, RuntimeGeneration and PoolGeneration. Publisher options
`--tamper-runtime-generation` and `--tamper-pool-generation` change exactly one
identity in the advertised reference. The original descriptor, handle, bytes,
shape, source, acquisition/expiry timestamps, state version and digest are
unchanged. Existing `--tamper-namespace` is preserved. Duplicate or conflicting
reference mutation flags are rejected rather than silently overriding each other.

The subscriber still binds namespace and both generations to its independently
configured fixture values through the existing core `validate_at` contract.
Mismatch is handled before creating the application registry, retaining a reader,
receiving/examining the application payload or emitting a borrowed/copied success
receipt. Its retained rejection log now explicitly states
`payload_inspected=false reader_retained=false`. Asking for rejection when a
reference is actually accepted is itself a fixture failure at that same boundary.

This is an application validation order, not a claim that Zenoh's transport
cannot internally receive or map a payload before application code checks its
metadata. No production mapping/permission/authentication contract is inferred.
All new values are private fixture configuration; no domain/wire/public API or
production adapter boundary changes.

## Actual transport qualification

The revised shell matrix checks the exact typed rejection, both expected child
exit statuses and both pre-payload/reader markers. It now runs 14 scenarios:

- SHM borrowed and explicit copy success.
- Publisher loss in SHM and copy paths.
- Namespace substitution in SHM and copy paths.
- Runtime-generation substitution in SHM and copy paths.
- Pool-generation substitution in SHM and copy paths.
- Digest mismatch in SHM and copy paths.
- Intentional publisher abort and intentional reader abort.

`CARGO_NET_OFFLINE=true sh tools/qualification/zenoh/qualify.sh` completed with
terminal exit code zero. All 14 cases passed. The six identity rejection logs
report exactly `NamespaceMismatch`, `RuntimeGenerationMismatch` or
`PoolGenerationMismatch`, together with both false markers. Ordinary rejection
pairs exited 0/0; intentional abort pairs retained their explicitly expected
0/134 or 134/0 statuses. Each child was waited on before the matrix returned.

Full summary: `/tmp/kinetra-zenoh-generation-matrix.log`;
per-process logs: `/tmp/kinetra-zenoh-qualification.J6MTm0`.
The actual execution was on macOS with the existing locked Zenoh 1.10.0 candidate.

Two new Rust fixture tests verify metadata roundtrip with the unchanged
descriptor and exact rejection taxonomy, plus unambiguous argument parsing.
Both passed. The two Python shell-status regression tests also passed.

## Engineering qualification

The candidate's own nested workspace passed format, all-target compilation,
Clippy with warnings denied and all-target tests, all locked/offline where
applicable. Its 759-line main file remains a single qualification fixture with
private metadata codec and publisher/subscriber roles. Its size was reviewed as
fixture code; no new module/crate/directory boundary was introduced.

The portable root workspace also passed all four required Rust gates:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline -- --nocapture
```

The root suite ran **1,343 tests across 31 groups**, zero failed/ignored and no
native-model skips, with both runtime-library variables set to the qualified
ONNX Runtime 1.23.2 library. Builds used the existing isolated macOS root target
directory; the nested candidate used its separate target. Architecture metadata
validation passed for 12 crates. No dependency or source-selection change occurred.

Logs: `/tmp/kinetra-zenoh-generation-targeted.log`,
`/tmp/kinetra-zenoh-generation-fixture-check.log`,
`/tmp/kinetra-zenoh-generation-fixture-clippy.log`,
`/tmp/kinetra-zenoh-generation-workspace-check.log`,
`/tmp/kinetra-zenoh-generation-workspace-clippy.log` and
`/tmp/kinetra-zenoh-generation-workspace-tests.log`.
Root Cargo.lock SHA-256 remained
`cd3032a631b39238b7e20cedf36bcd3aa67191eb42d28df8e0c3b3e4923674b1`;
candidate Cargo.lock SHA-256 remained
`eed01d39905de2f54663e2894800d77027f7c4c08e10542f7abd8413b173a792`.

## Remaining gates

These are controlled foreign-reference mutations under fixed fixture identities,
not actual process restart or stale OS-segment reclamation. They do not prove
publisher authentication, slot-generation mapping, real permissions, pool
exhaustion, bounded stalled-reader cleanup or actuator timing. Zenoh remains a
qualification candidate; production adapter selection is still pending. The
host replay interface and installed hardware qualification remain separate
requirements. No physical actuator was opened or commanded, and the full product
vision remains incomplete.
