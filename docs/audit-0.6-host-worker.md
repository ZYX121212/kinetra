# V0.6 host-clock executable motion composition — parent integration pending

## Implemented boundary

The existing worker motion application has a private host-clock implementation
of `ActiveMotion`. Its prepared simulator samples the same actual monotonic clock
as the dedicated native inference task. Admission, state, policy, safety,
permit-use, physical dispatch, observation and verification are no longer driven
by the demonstration's fabricated simulation schedule in this mode. Explicit
cancellation and verification currently record their entry times; these must not
be described as observed completion times or hard real-time guarantees.

Before announcing control readiness, the application prepares the clock-paced
device, allocates fixed event storage and transfers the unique inference client.
Host mode selects a 20 ms release period with the existing skipped-release
scheduler. The default deterministic demonstration retains its 1 ms host release
period and explicit virtual execution timeline. Native MuJoCo composition is
excluded from host mode.

One control step polls at most one paired model response and executes one
phase-matched runtime operation. Inference submission occurs only at an active
phase with current versioned state, at most once per 200 ms and one outstanding
request. Its selection budget is at most 50 ms, bounded by the original invocation
deadline. A result missing at the next policy boundary is locally abandoned in
favor of the rule policy, even if its model deadline has not expired. Control
does not wait for native completion. Late flights must be retired before a new
generation-local inference ID is submitted; abandoned output is not reused.

Selected model output still passes runtime lineage, eligibility, command safety,
permit and device-clock gates. Endpoint loss and manager errors request the
existing controlled shutdown, not a fabricated model failure result. The physical
shutdown decision is recorded; preserving the precise manager/transport fault as
additional durable diagnostic evidence remains an open integration requirement.
Native cleanup and deployment-recording seal remain outside control ownership.

## Finite budgets and compatibility

Host execution retains at most 256 events, has 64 permit uses, and preserves a
26-event terminal reserve. It requests a recording-degraded stop before normal
progress can consume that reserve. Per-cycle deltas remain bounded by 13, the
transport evidence window remains 64, and terminal capacity remains reserved.
This is a finite-invocation implementation, not indefinite streaming control.
The original invocation deadline is retained, with an additional one-second
permit/resource window reserved for stop recovery rather than policy motion.

The common terminal-storage backing array grows to 256 entries; deterministic
motion still instantiates a 64-event runtime recorder. Gripper storage remains
separately preallocated at 64 entries. No queue, crate dependency, protocol schema
or supported default profile changes. Ordinary cycle bodies do not allocate a
model request queue or synchronously call native inference.

## Qualification and discovered parent gap

Seven direct tests exercise the actual `ActiveMotion` host implementation:
missing output with normal completion; cancellation while inference is pending;
endpoint loss; recorder pressure; manager error; late-flight retirement before
replacement identity; and actual ONNX selection followed by stationary
verification and durable deployment-history replay. The recording-pressure
fixture uses a 1 ms test-harness period to reach the finite storage bound well
before its independent two-second execution deadline; other paced cases use
20 ms. Every terminal stream passes full runtime causal replay.

Native qualification explicitly supplies ONNX Runtime 1.23.2, SHA-256
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`,
and the checked-in model artifact, SHA-256
`12aaefeb373a15a23dcbff24f2dcdbdc37be0f3b65eab651b9058085e83d47b4`.
These hashes were rechecked for this slice. This is simulated actuation, not
hardware qualification. Native tests skip when the explicit qualification
environment variable is absent; the qualification run supplied it.

All four required Rust gates pass: formatting, all-target workspace check,
warning-denying all-target Clippy and the complete workspace test suite. The
final suite passes 887 tests across 26 groups (eight additional tests). The
Rust 1.85.0 all-target check, warning-denying rustdoc and runtime compile-fail
doctest pass as well. The
11-crate architecture metadata check and excluded shared MuJoCo all-target
Clippy also pass; `DOCS_RS=1` is compile-only qualification, not native MuJoCo
execution. The final test log is
`/tmp/kinetra-host-worker.IiQb3h/verified-workspace-tests.log`.

An earlier full run exposed a pre-existing parallel fixture race: nanosecond
formatting of `SystemTime` did not guarantee unique deployment-journal filenames.
The test helper now atomically reserves a new file with at most 16 attempts,
without overwriting a collision; an additional same-timestamp regression test
checks preservation of the first file. No production recording code changed.
The shared native build also identified a fixed-profile-only `unused_self`
lint; its narrow conditional review annotation leaves the host-profile check
active in the portable worker. Control readiness now follows fixed event-storage
and schedule initialization, rather than preceding those startup operations.

The experimental supervisor/worker host run did **not** pass: the parent reports
an unexpected EOF, and inspection also establishes that its fixed-simulation
validator rejects host clocks and model-event shapes. That diagnostic alone does
not establish the sole immediate cause of the failed process run. The reserved
failed archive and unfinished model stream remain in
`/tmp/kinetra-host-worker.IiQb3h/`; they are not successful execution evidence.
The experimental supervisor option was withdrawn and is now rejected during
argument parsing, before worker startup. Worker-side explicit host configuration
is internal integration work, not a supported supervised command.

Do not weaken the fixed-profile validator. The proposed next change is to inject
strict runtime replay from the supervisor entrypoint while preserving platform's
inward dependency boundary, invocation binding and finite transport checks. See
[the approval-gated proposal](proposal-0.6-host-replay-boundary.md). Actual
supervised native selection, archive/receipt matching, deployment joining and
clean process reaping must be qualified after approval and implementation.

## Ownership and Rust review

The Rust skill triggered review of the application module (approximately 1,900
lines) and shared motion module (approximately 760 lines). Host behavior stays
inside the existing private motion application boundary in a 425-line ordinary
implementation file; tests stay under the existing model-task test boundary.
No public API or new architecture layer was created. Startup ownership, bounded
phase execution, egress and post-control native cleanup remain distinct in the
existing application. Structural changes and the supervisor-to-runtime dependency
proposal are deferred until explicit approval, as required by the skill and
repository contract. Named project errors are retained without adding a logging
or error-framework dependency on the control path.
