# ONNX tensor reference validity at captured state time — 2026-10-02

## Reproduced gap

`OnnxStateTensorPayload::new` checked tensor kind, shape and element byte length,
but did not compare the bulk descriptor's acquisition/validity interval with
the captured state view time. The related core `BulkDataModelInput` already
requires descriptor freshness at request time. Without that check here, an
expired descriptor, a descriptor acquired in the future, or one using a foreign
clock could be attached to an otherwise fresh heterogeneous model state binding.

The new regression test constructed three individually coherent descriptors
with these mismatches. Before the fix, the first expired case was accepted and
the test failed with exit 101. Preserved log:
`/tmp/kinetra-onnx-reference-time-before.log`.

## Delivered change

After existing schema/length validation, tensor payload construction now calls
`BulkDataDescriptor::is_fresh_at(binding.at())`. Expiry returns the named
`ReferenceExpired` error; future observation or incompatible clock returns
`InvalidReferenceTime(TimeError)`, preserving its error source. Rejection happens
before a reader or native session can receive a constructed payload.

The successful payload remains immutable and handle-based. No bytes are read,
copied or mapped in the constructor. No acquisition time or validity is rewritten.
Existing schema-error priority and valid derived-tensor behavior are preserved:
a tensor may be derived after its source fields were observed, provided the bulk
reference is available at the captured view time. No universal equality between
a derived tensor's source/version and every heterogeneous input field is invented.

The reader documentation clarifies that this construction-time proof is not a
lease: the reader must validate its configured transport identity and reference
validity at the actual read time. This fix alone does not enforce a future read
clock inside arbitrary reader implementations or prove payload byte integrity.

## Verification

The regression now checks the exact typed expiry/time error families and error
sources. Existing valid payload, binding, wrong-kind/length, bounded reader,
state-backend error and native inference tests remain passing.

All required macOS Rust gates passed: format, workspace/all-targets check,
Clippy with warnings denied, and workspace/all-targets tests with locked/offline
dependencies. The complete run passed **1,357 tests in 31 groups**, zero
failed/ignored, native ONNX enabled and no native skip diagnostics. Architecture
metadata passed for 12 crates. Logs:
`/tmp/kinetra-onnx-reference-time-{fmt,check,clippy,tests,architecture}.log`.

Linux arm64 affected ONNX package/all-targets passed **13 tests in two groups**:
nine unit tests and four actual native ONNX tests, zero failed/ignored or native
skip diagnostics. Log: `/tmp/kinetra-onnx-reference-time-linux-tests.log`.
This is package qualification, not a new full Linux workspace run.

The cached native Linux archive was rehashed and its actual library bytes were
compared with the archive member before use. Archive SHA-256:
`7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c`.
Library SHA-256:
`648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.
Pinned Rust image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Owned container
`0bc67b7dab5006295f26812061efe28833036d27a69ec288082d5b8d47e2bc26`
used no network, private IPC, no privilege/devices/ports, and only read-only
repository/registry/native-library bind mounts. It was stopped after tests
completed, removed and confirmed absent. Inspection snapshots:
`/tmp/kinetra-onnx-reference-time-linux-container{,-stopped}.json`.

Only the existing ONNX state payload module changed in Rust. It has 538 lines,
with bounded metadata/read validation, named errors and its test fixtures; no
module/crate/directory boundary or dependency changed. Both lockfiles are
unchanged. Source SHA-256:
`4583be425012c5c2c40953146762f92f3b31bb3b718ea1b0bb86a3f2a5b0c301`.

## Remaining delivery

The current native ONNX state adapter still uses its reviewed fixed tensor
profile; these tests do not introduce a native vision detector or camera adapter.
Native image preprocessing, visual-model artifact/geometry qualification,
World-dependent skill admission and complete sensor-to-action causal recording
remain open. The prior World/Agent test outputs remain synthetic. No actuator
was opened or commanded. Pending host replay approval and bench inputs remain
pending; the original full product goal remains active.
