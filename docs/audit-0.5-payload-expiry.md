# Bound payload expiry through inference and World publication — 2026-10-02

## Reproduced failures

The ONNX tensor constructor established freshness at captured view time, but
queued heterogeneous inference checked only state-field validity. A tensor with
exclusive deadline 15 and state deadline 100 was still read when inference
started at 15. The actual native regression failed before the runtime guard
with exit 101: `/tmp/kinetra-payload-expiry-native-before.log`.

Bound model publication also accepted a World entity with deadline 110 when
its payload evidence expired at 20. The regression failed before the publication
guard with exit 101: `/tmp/kinetra-payload-expiry-world-before.log`.

## Delivered behavior

`ModelStatePayload` exposes an optional additional exclusive data deadline.
Ordinary typed values retain the default of state-bound validity; bulk adapters
must report an earlier deadline. This is a bounded metadata query, not a byte
read or mapping operation. `BoundModelStateInput` captures the deadline once.
A behavioral test mutates adapter metadata to a later deadline and then None;
the bound request continues to expose its original deadline. Decomposing a
request with the existing `into_parts` discards this extra evidence, explicitly
documented; callers that need it must retain the bound request or retrieve it.

The ONNX adapter supplies its bulk descriptor deadline. Runtime request
validation checks its clock/order and expiry before backend invocation, including
again at observed inference entry after queuing. Failures use named
`InvalidPayloadValidity(TimeError)` and `PayloadExpired(Timestamp)` errors.
Existing lifecycle, model identity, state, resource and health gates remain.

World publication restricts entity validity to the minimum of state evidence and
the captured payload deadline. Foreign-clock payload evidence is rejected;
rejection leaves catalog revision, entities, recorder and next sequence intact.
A shorter entity deadline succeeds, a longer payload deadline cannot extend
state evidence, and extending either effective bound fails.

## Verification scope

The native test uses the actual pinned ONNX CPU backend and an instrumented
fixture reader. Entry at 14 succeeds with exactly one reader invocation; entry
at 15 or 16 returns typed payload expiry with zero reads. These are deterministic
logical clocks, not physical scheduling or latency qualification. Readers remain
responsible for actual transport identity, byte integrity and read-time validity;
the entry check alone cannot prevent a payload expiring during a later read.

All four required macOS Rust gates passed: `cargo fmt --all -- --check`,
workspace/all-targets check, Clippy with warnings denied, and workspace/all-targets
tests. Compilation/test commands used locked offline dependencies. The full
suite passed **1,361 tests across 31 groups**, zero failed/ignored, native ONNX
enabled with no native skip diagnostics. Architecture metadata passed for 12
crates. Logs: `/tmp/kinetra-payload-expiry-{fmt,check,clippy,tests,architecture}-final.log`.

Linux arm64 package/all-targets qualification passed **677 tests in nine groups**
for core, runtime, ONNX and Agent, zero failed/ignored and no native skip
diagnostics. Five tests executed the actual native ONNX library. This is an
affected-package run, not a new full Linux workspace qualification. Linux
format/Clippy are unavailable in the pinned image; those gates passed on macOS.
Log: `/tmp/kinetra-payload-expiry-linux-tests.log`.

The Linux native archive was rehashed and installed library bytes compared with
its archive member before use. Archive SHA-256:
`7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c`.
Library SHA-256:
`648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.
Pinned image: `sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Owned container `9968e939e7097e72801a736625a1bc954a79d2a2da6a1aab63a9a7506d83e31b`
used network none, private IPC, no privilege/devices/ports and read-only bind
mounts. Tests completed before it was stopped and removed; absence was verified.
Inspection: `/tmp/kinetra-payload-expiry-container{,-stopped}.json`.

## Boundaries and remaining delivery

Six existing Rust files changed, with no new dependency, crate, module or
directory architecture. Core inference remains domain contracts; runtime runner
remains model lifecycle/admission orchestration; World remains catalog validation
and atomic publication. Runner and World files exceed 1,000 lines and were
reviewed for boundaries: this change adds local guards to those existing
responsibilities; inline tests account for World fixture growth. Core tests are
a dedicated fixture module. No mechanical split or new architecture was made.
Both root and separate Zenoh lockfiles remain unchanged. Current core/runtime
source changes invalidate any previous cached Zenoh binary manifest; rebuild
and validate its source inventory before future reuse.

This closes expiry propagation, not the actual camera/perception pipeline.
Native vision artifact/preprocessing/geometry qualification, World-dependent
Skill admission retaining selection evidence, complete sensor/model/action causal
recording and the supported full closed-loop demonstration remain incomplete.
No actuator was opened or commanded. The full product goal remains active.

## Source fingerprints

- `crates/kinetra-core/src/model/inference.rs`: `957397fd162fe07ee8dab3d15e959216a310363704fd1a7146442e63a76d5ad7`
- `crates/kinetra-core/src/model/tests.rs`: `613d590592be45841b69544e10fb80b4e55841fca251b81ddf7b3f650678864d`
- `crates/kinetra-runtime/src/model/runner.rs`: `f8124900a6f0d81bb4c8f39a1af2067b41d89bd6d8f4be21f36391e8f4b471b1`
- `crates/kinetra-runtime/src/world_entities.rs`: `fd121e8c139b4fc26830bc96892771629a01d6db6496640a6531d124eea6afdf`
- `crates/kinetra-onnx/src/state_payload.rs`: `a2c962984fb5f4cb4507cc55bbaafdb76a3017a289931b0980cc5e4044c37524`
- `crates/kinetra-onnx/tests/native_motion.rs`: `9eea8979b3f8e43e30bbf004a2295254a385400a3488823f68d9b0cd73b8efea`

## Follow-up: invalid payload time admission

The runtime fixture now supplies optional adapter deadlines. Two public-behavior
tests exercise ordinary and observed state inference with a backend that panics
if called. A foreign-clock deadline returns the exact `ClockDomainMismatch`
wrapped by `InvalidPayloadValidity`; deadline 9 before request 10 returns the
exact `BeforeStart`. Both expose the original `TimeError` through `Error::source`.
A deadline equal to request 10 returns typed `PayloadExpired`, proving exclusive
validity even before any queuing. The default fixture deadline remains None so
existing ordinary payload/resource tests retain their previous contracts.

Only `crates/kinetra-runtime/src/model/tests.rs` changed in Rust for this
follow-up; production guards were already present. This dedicated fixture module
remains test-only, with no runtime allocation/dependency/module boundary change.
All four required macOS gates passed again, native ONNX enabled with no skip
diagnostics: **1,363 tests across 31 groups**, zero failed/ignored; architecture
metadata passed for 12 crates. Logs:
`/tmp/kinetra-payload-invalid-time-{fmt,check,clippy,tests,architecture}.log`.
Linux was not rerun for this test-only addition; the prior 677-test affected-package
qualification above remains historical and does not include these two tests.

Follow-up fixture SHA-256: `f670761731449e5838de831df7a10a69916bce997c652dbabef2714026df8a08`.
