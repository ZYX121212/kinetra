# Bound observation-model output to World publication — 2026-10-02

## Product gap and delivered contract

The approved World catalog and heterogeneous model result contracts previously
had no publication entry point joining their time/source constraints. General
World publication cannot infer which observation a model consumed. A caller
could therefore replace a model result's acquisition time with its completion
time or extend its validity before passing it to that general interface.

`WorldEntityCatalog::publish_model_frame_with_recording` now accepts the existing
`BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>` contract. For a model
consuming one observation field, the publication path requires:

- every entity's source equals the trusted caller's configured producer,
  including entities not yet in the catalog;
- entity acquisition time equals the bound input field's observation time;
- entity validity does not exceed that input field's exclusive validity deadline;
- publication/recording time uses the same clock and follows model completion;
- every output entity is still fresh at publication;
- the entire frame passes existing ownership/version/time/capacity/revision
  validation and can be recorded without overwriting or losing history.

The method derives event execution identity from the model request and reuses
atomic frame publication/recording. Rejection leaves retained World values,
scene revision, Episode events, next sequence and loss counters unchanged.
It owns no model backend, device, actuator, socket or inference worker and makes
no blocking call or allocation. Both input metadata and output records remain
ordinary typed contracts; bulk bytes are not copied into Episode events.

This is a local extension in the already approved World catalog module. It adds
no dependency, module, crate or directory architecture. Size review: the current
file has 1,240 lines, with the test section starting at line 742. Production code
retains one catalog responsibility (publication/read validation and compact
recording); the remainder consists of fixtures and behavioral tests. No module
migration or new adapter ownership boundary is necessary for this change.

## Behavioral evidence

Three new tests cover acquisition-time and execution-identity preservation,
shortened validity with freshness changing at the exact exclusive boundary, and
six rejection cases: changed observation time, foreign producer on a previously
unowned entity, extended input validity, expired output, recording before
completion, and recording on another clock. Atomic rejection assertions include
retained values, scene revision, recorder sequence and loss counters. Existing
frame recording and catalog validation tests remain passing.

macOS required Rust gates passed with locked/offline dependencies:
`cargo fmt --all -- --check`, workspace/all-targets check, Clippy with warnings
denied, and workspace/all-targets tests. The complete test run passed **1,351
tests in 31 groups**, zero failed/ignored, with native ONNX enabled and no native
skip diagnostics. The 12-crate architecture metadata check passed. Final edits
after the broad run clarified enum documentation only; formatting was checked
again. Logs: `/tmp/kinetra-model-world-{fmt,check,clippy,tests,architecture}.log`.

Linux arm64 affected-runtime/all-targets tests passed **459 tests in two groups**,
zero failed/ignored. This does not requalify the whole Linux workspace. Test log:
`/tmp/kinetra-model-world-linux-runtime-tests.log`. Pinned Rust image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Network was disabled; IPC was private; no privileged mode, device or port was
assigned; repository and registry mounts were read-only. Owned container
`42d029143ddbe6a19785e122ced9a08185c38b390867840a0c6cf7b21e8e9e1d`
was stopped after its test command completed, removed, and independently confirmed
absent. Inspection snapshots:
`/tmp/kinetra-model-world-linux-container{,-stopped}.json`.

Root and candidate Zenoh lockfile hashes are unchanged. Current World module
SHA-256: `24a0b759d0416e901a27620f329b43554fc6ed2cd2b405231dea765123d179af`.
The previously cached Zenoh candidate manifest includes runtime source files and
remains invalid for the current source tree; rebuild before further reuse.

## Remaining requirements and limits

A bound result envelope proves its constructed metadata relationships, not
independent model authentication, backend execution or artifact identity. The
trusted inference owner must provide its qualified result and configured
producer. The new path is deliberately for one observation input; it does not
invent acquisition semantics for multi-camera or other fused observations.

Tests here use synthetic bound outputs, not a camera or a visual ONNX detector.
This API is not yet wired into a supported camera/model worker. The existing
Agent World read projection can read the catalog, but a new end-to-end native
camera-to-model-to-World-to-Agent-to-skill/device demonstration is still required.
Compact entity events do not carry the complete model envelope, inference ID,
geometry or frame-boundary marker; complete causal model/World reconstruction
remains open. In-process atomicity is not crash-safe persistent storage.

No physical actuator was opened or commanded. Host replay architecture approval
and bench identity/firmware/limits remain pending. The full product goal remains
active; this contract extension is not overall completion evidence.
