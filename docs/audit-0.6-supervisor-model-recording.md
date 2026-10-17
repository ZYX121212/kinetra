# 0.6 Supervisor model recording completion gate

The optional model-bootstrap demonstration previously printed its deployment
recording path after a clean worker exit without reading the artifact. Clean
process exit alone did not establish that the file was sealed, belonged to the
current generation or retained committed cleanup.

The supervisor now validates the recording after shutdown/reaping, before
printing `model_deployment_recording`. It uses the existing bounded
`DeploymentStreamRecovery<4>` parser and sealed-journal conversion. Validation
requires the exact fresh worker generation, exactly two receipts, a committed
initial load followed by committed unload of the same revision, and an empty
final active/rollback snapshot. Protocol validation retains checksum-chain,
receipt identity, resource lease, source-count and legal-transition checks.
Missing, damaged, torn, unfinished, wrong-generation, rejected-bootstrap or
still-loaded artifacts fail the entrypoint. No recording is rewritten or
repaired. A requested physical archive may already have been saved; deployment
failure does not erase that independently retained physical evidence.

This is a private entrypoint check in `kinetra-supervisor/src/main.rs`. File I/O
occurs after control and model cleanup; no actuator or control thread waits for
it. The fixed bootstrap profile already performs one load and one unload; this
change does not generalize it to upgrades or learned selections. No dependency,
Cargo lockfile, module tree, public wire/API or architecture boundary changed.
The file remains 481 lines with narrow argument, entrypoint and test logic.

## Qualification on 2026-10-02

Two new tests validate successful completion, wrong generation, sealed loaded-only
and rejected-bootstrap histories, every truncation of a valid recording, missing
bytes and a corrupted footer. The targeted supervisor group passed all five
tests. All required workspace gates completed with exit status zero:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline -- --nocapture
python3 tools/check_architecture_metadata.py
```

The full workspace passed **1,343 tests across 31 groups**, zero failed/ignored,
with no native model skips. Rust/Cargo 1.96.0 on macOS used isolated
`CARGO_TARGET_DIR=/tmp/kinetra-read-offer-qualification`. Both native runtime
variables pointed at the qualified ONNX Runtime 1.23.2 library. Architecture
metadata validation covered 12 crates including the separately excluded native
workspace. No dependency changed, so prior dependency review remains applicable.

Logs are `/tmp/kinetra-supervisor-model-recording-targeted.log`,
`/tmp/kinetra-supervisor-model-recording-check.log`,
`/tmp/kinetra-supervisor-model-recording-clippy.log` and
`/tmp/kinetra-supervisor-model-recording-workspace.log`.

An actual compiled supervisor/worker invocation with explicit native library,
model artifact, physical archive and deployment stream paths also exited zero.
It retained 48 execution events, a stationary Verified outcome, Clean exit and
`reaped=true`. It wrote an 11,330-byte physical archive and a 972-byte deployment
stream under `/tmp/kinetra-supervisor-recording-9q4oyxcc`; the new validation gate
completed before the model recording success line was printed. CLI log:
`/tmp/kinetra-supervisor-model-recording-cli.log`.

Cargo.lock SHA-256 remained
`cd3032a631b39238b7e20cedf36bcd3aa67191eb42d28df8e0c3b3e4923674b1`.

## Linux arm64 follow-up

The changed workspace also ran on Linux 6.12.76-linuxkit aarch64 with the same
Rust 1.96.0 image and hash-qualified ONNX Runtime 1.23.2 library described in
[the Linux workspace audit](audit-0.6-linux-workspace.md). The exact container ID
was `2c5239eca9c04024d055a1eadfa82cb5fde6de8ad2224efb0e5b6383728df0d4`.
Network was disabled; repository, Cargo registry and native library were mounted
read-only. `cargo test --offline --locked --workspace --all-targets -- --nocapture`
finished with terminal exit code zero, **1,343 passing tests across 31 groups**,
zero failed/ignored and no native-model skips. This includes both new supervisor
artifact validation tests. No Linux-native Clippy/format execution is claimed.

Full log: `/tmp/kinetra-supervisor-model-recording-linux.log`;
terminal snapshot: `/tmp/kinetra-supervisor-model-recording-linux-container.json`.
After saving evidence, the stopped container was removed and its exact ID was
confirmed absent. Existing Docker services were untouched.

## Remaining scope

The stream's checksum is corruption detection, not authentication. This gate
binds bootstrap evidence to the configured run; it does not prove native model
artifact provenance or join learned policy selections to deployment history.
The supported supervised demonstration still executes a rule policy. Exposing
supervised host/model execution retains the pending replay-boundary proposal.
Real sensor acquisition, production hardware worker assembly and physical device
fault acceptance remain incomplete. No physical actuator was opened or commanded.
The full product vision remains in progress.

## Follow-up: reject coherent foreign bootstrap profiles — 2026-10-02

The earlier gate pinned the fresh generation and complete load/unload history,
but did not compare the episode, model, coordinator resource or revision against
the fixed worker bootstrap profile. A fully sealed, internally consistent stream
for another episode in the same generation passed. A new behavioral regression
reproduced this before the fix; terminal status was 101 and the assertion was
`foreign episode/model/resource/revision accepted`. Evidence:
`/tmp/kinetra-supervisor-identity-before.log`.

The private supervisor validation function now additionally pins the same
qualified values used by `kinetra-worker/src/motion.rs` and
`kinetra-worker/src/model_bootstrap.rs`: episode 8, model 0xf000, resource 0xf003,
resource generation 1, capacity 1, and loaded/unloaded revision 1. The new test
constructs six different, correctly sealed and protocol-valid replacement
histories: foreign episode, model, resource ID, resource generation, resource
capacity and revision. Each retains the expected runtime generation and valid
committed load/unload. All six are now rejected; the pinned valid history still
passes. This checks requested-profile binding independently of corruption
checking, without adding another replay state machine or altering protocol APIs.

The qualified profile is currently fixed rather than configurable. Constants
are intentionally checked against the existing worker implementation; future
profile changes must update both sides and their end-to-end qualification.
Checksum and known identity values are not authentication, and this does not
establish artifact provenance or join native learned selections with history.
Those remain outside this bootstrap check and the pending host-replay boundary.

Only the existing supervisor implementation/tests changed. No crate, directory,
module tree, dependency or public API was added. The file is now 567 lines,
including the expanded fixture and behavioral tests; its boundary was reviewed
under the Rust skill's size guidance, and no mechanical split is warranted.
The read still occurs after worker shutdown and control/model cleanup, never on
an actuator/control path. Invalid deployment evidence cannot erase a separately
saved physical archive. No physical actuator was opened or commanded.

All four required Rust gates passed on **macOS**, using locked/offline Cargo and
`CARGO_TARGET_DIR=/tmp/kinetra-read-offer-qualification`: format check, workspace
all-target check, workspace all-target Clippy with warnings denied, and workspace
all-target tests. The suite passed **1,344 tests across 31 groups**, zero failed
or ignored, including the new supervisor test. Both native runtime environment
variables pointed to the qualified ONNX Runtime 1.23.2 library. Logs:
`/tmp/kinetra-supervisor-identity-check.log`,
`/tmp/kinetra-supervisor-identity-clippy.log`, and
`/tmp/kinetra-supervisor-identity-tests.log`. Architecture metadata passed for
12 crates. Root and nested Zenoh lock hashes remained unchanged. The historical
1,343-test Linux result above predates this fix; no fresh Linux run is claimed.

The newly built actual supervisor and worker also ran with explicit native
library, model artifact, archive and stream destinations. The command exited 0,
retained **48 events**, produced stationary **Verified**, and reported **Clean**
worker exit and `reaped=true`. The tightened gate completed before printing the
model recording success path. Native CLI log:
`/tmp/kinetra-supervisor-identity-native.log`; build log:
`/tmp/kinetra-supervisor-identity-build.log`.

Artifacts are retained under
`/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-supervisor-identity-native-0k6x2rc5`:

- `episode.pb`: 11,330 bytes, SHA-256 `ecb1cc09579947042a14af1e63450e9c6181414de9286bd1f8af66dcd5950680`.
- `deployment.stream`: 972 bytes, SHA-256 `9def4aea7a57e87a82b2c555a7bc9bf36fa86fce2ce3ea81cd44eb203628753f`.

This advances trustworthy model lifecycle evidence within the supported
rule-policy demonstration. Full supervised learned execution, real sensors,
hardware qualification, external SDKs and production deployment remain open.

## Follow-up: bootstrap identity fix on Linux arm64 — 2026-10-02

The current 567-line supervisor source, SHA-256
`6733fcf5b39ceb62d226655e794db2414b06bc67d0becbc7eb82cafc5b0b56cd`,
was subsequently compiled and executed on Linux arm64. Both
`cargo check --locked --offline --workspace --all-targets` and
`cargo test --locked --offline --workspace --all-targets -- --nocapture`
completed with status **0**. The suite passed **1,344 tests across 31 groups**,
zero failed, ignored or filtered; no native-model skip diagnostics occurred.
This includes the six coherent foreign-profile mutations in the new supervisor
behavioral test. Logs are `/tmp/kinetra-supervisor-identity-linux-check.log` and
`/tmp/kinetra-supervisor-identity-linux-tests.log`.

The unchanged pinned Rust image was
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`,
with Rust 1.96.0, host aarch64-unknown-linux-gnu, LLVM 22.1.2 and kernel
6.12.76-linuxkit. Source, Cargo registry and native library were mounted
read-only; network was none, IPC private, privileged false, no device mappings
and no host ports. `CARGO_TARGET_DIR=/tmp/kinetra-target` kept Linux artifacts in
the owned container. The image has no rustfmt or Clippy; those gates remain the
prior macOS executions, not newly claimed Linux gates.

The ONNX Runtime 1.23.2 release archive was revalidated against SHA-256
`7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c`.
The mounted library was also compared directly against the archive's library
member, not merely accepted because it existed. Both runtime environment
variables selected `/native/onnxruntime-linux-aarch64-1.23.2/lib/libonnxruntime.so.1.23.2`;
its digest is `648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.
No runtime version or dependency changed.

The newly built Linux supervisor/worker ran with explicit model paths and new
archive/recording destinations. It exited **0**, emitted **48 events**, reported
stationary **Verified**, **Clean** and `reaped=true`, and passed the stricter
profile gate before printing the model deployment recording path. Build and
actual CLI logs are `/tmp/kinetra-supervisor-identity-linux-build.log` and
`/tmp/kinetra-supervisor-identity-linux-native.log`. This remains the supported
rule-policy/native-bootstrap demonstration, not supervised learned execution.

Artifacts were copied before cleanup to
`/tmp/kinetra-supervisor-identity-linux-artifacts-5n7n84w9`:

- `episode.pb`: 11,330 bytes, SHA-256 `4248c1b2d0943d27d6eb684c8f51d5f49ac251e329a36371fe04bc9b322a21cf`.
- `deployment.stream`: 972 bytes, SHA-256 `7c1972955c3e3fd2a8bde7bdff24cf6decfac1d92a84b1cc60c5f01d9aaf232a`.

After all test/check/build/native-execution handles were terminal, the exact
owned container `4eda4f71d0e1f16388f347e4dfedcd1ff0b29336497100f54eda160521520eb9`
was stopped and removed; inspection confirmed absence. Inspect snapshots are
`/tmp/kinetra-supervisor-identity-linux-container.json` and
`/tmp/kinetra-supervisor-identity-linux-container-stopped.json`. No anonymous
volume was present in its mount inventory. The parent sleep shutdown is not the
successful test or native invocation exit status. Existing services were untouched.

No Rust code changed during this follow-up; root/nested lock digests remained
unchanged. The full vision, real-device acceptance and pending host-replay
boundary remain incomplete. No physical actuator was opened or commanded.

## Follow-up: bind deployment time to the handshake control clock — 2026-10-02

A new regression exposed another internally coherent replacement: a complete
stream with the expected generation/profile but simulation-clock deployment
receipts passed the native bootstrap gate. The before-fix test failed with
`native bootstrap accepted a coherent simulation-clock deployment stream`;
`/tmp/kinetra-supervisor-clock-before.log` retains the evidence.

The existing public `WorkerSession` now retains the control clock already
accepted by the fresh handshake and exposes its immutable identity through the
documented `worker_control_clock_id()` getter. The supervisor captures this
value before shutdown and requires both start and completion timestamps of
every deployment receipt to use that exact **Monotonic** domain. It does not
infer the expected clock from the file, substitute the parent lifecycle clock,
or compare numeric values across domains. The new regression constructs valid
sealed streams with a simulation clock and a different monotonic clock; both
are rejected. Existing native bootstrap integration now checks the actual
load/unload receipt domains against the session getter, and the explicit restart
test checks that the getter matches fresh watchdog provenance.

This is a read-only identity addition within the existing supervision token,
not a new motion validator/adapter, dependency edge or host-execution profile.
It neither supplies an actuator handle nor enables the pending host replay
proposal. Recording I/O remains after control shutdown. The model success line
still requires Clean shutdown and complete, profile-matching deployment
history. Clock equality establishes this provenance check, not authentication,
clock synchronization, sensor freshness or certified real-time behavior.

During Linux validation, the existing gripper cancellation test failed because
it asserted that a queued request must always win against deterministic worker
completion. Its original log is retained at
`/tmp/kinetra-supervisor-clock-linux-tests.log`. Inspection confirmed that the
public cancellation method promises nonblocking queue acceptance, not physical
cancellation acknowledgement. The test now checks both legal race outcomes:
VerifiedGripper completion must have valid archive/verification and no
CancellationRequested or FallbackStarted event; a cancellation termination must
retain CallerRequested and controlled-stop fallback evidence. Both outcomes
must finish the stream and cleanly reap the worker. The API documentation now
states this distinction. The deterministic actuator-owner cancellation test in
`kinetra-worker/src/gripper.rs` remains unchanged, so actual cancellation/stop
coverage is retained. No retry loop, skipped test or weakened receipt validation
was added to hide the failure.

All required macOS Rust gates passed (format, workspace all-target check,
workspace all-target Clippy with warnings denied, and workspace all-target
native tests). Both macOS and Linux arm64 full suites passed **1,345 tests across
31 groups**, zero failed/ignored, without native-model skip diagnostics. After
the final explicit enum-arm cleanup, the complete 39-test supervised-worker
group was also rerun on both platforms and passed. Counts are not added together.
Logs are `/tmp/kinetra-supervisor-clock-check-final.log`,
`/tmp/kinetra-supervisor-clock-clippy-final.log`,
`/tmp/kinetra-supervisor-clock-tests-final.log`,
`/tmp/kinetra-supervisor-clock-linux-check.log`,
`/tmp/kinetra-supervisor-clock-linux-tests-final.log`,
`/tmp/kinetra-supervisor-clock-worker-final.log` and
`/tmp/kinetra-supervisor-clock-linux-worker-final.log`.
Architecture metadata passed for 12 crates; both lock digests were unchanged.
Linux rustfmt/Clippy remain unavailable in the pinned cached image, rather than
being reported as executed.

Actual native supervisor/worker commands passed the tightened time-domain gate
on both platforms. macOS retained **47** events and Linux **48**; both reported
stationary Verified, Clean and `reaped=true`. These actual counts are preserved,
not normalized. CLI logs: `/tmp/kinetra-supervisor-clock-native.log` and
`/tmp/kinetra-supervisor-clock-linux-native.log`. Build logs use the corresponding
`/tmp/kinetra-supervisor-clock-build.log` and `-linux-build.log` names.
Artifacts are `/tmp/kinetra-supervisor-clock-native-5ul76wd7` (macOS archive
11,139 bytes and stream 972 bytes), and
`/tmp/kinetra-supervisor-clock-linux-artifacts-qc6okrum` (Linux archive 11,330
bytes and stream 972 bytes).

The same pinned Rust/Linux/ONNX environment as above was used. The Linux native
library was re-compared directly to the library member in the hash-qualified
release archive. Source, registry and native library were read-only, network
none, IPC private, privileged false, no device/port mappings. After every exec
handle was terminal and logs/artifacts were retained, exact owned container
`e48e54c23b9336db20162d3593940cba12f6c81d4619d97510fa2ca6bf9fe6b7`
was stopped and removed; inspection confirmed absence. Snapshots are
`/tmp/kinetra-supervisor-clock-linux-container.json` and
`/tmp/kinetra-supervisor-clock-linux-container-stopped.json`.

The supervisor remains a 650-line private entrypoint plus tests. The existing
1,177-line platform supervisor gained one immutable field handoff; its existing
process ownership boundary was reviewed, not mechanically split. The 2,243-line
supervised-worker file remains a test fixture under the Rust skill's exception.
No module tree or crate arrangement changed. Physical hardware, supervised
learned execution and the rest of the full vision remain incomplete.
