# V0.6 candidate cleanup ownership qualification

## Scope and ownership

This change closes the deterministic deployment manager's lost-candidate-owner
gap identified in the deployment-clock audit. If candidate load or validation
fails and automatic unload also fails, the manager now retains the runner in a
single fixed pending slot. It is never selected for inference, never becomes a
rollback revision, and exposes only immutable descriptor/lifecycle inspection.

New initial loads and upgrades are rejected before backend load while cleanup
is pending. Existing active inference and explicit active/rollback unload are
not blocked by the pending slot. Loaded backend ownership remains bounded to
at most two: active plus warm rollback, or active plus a candidate. There are
three optional storage fields, but admission prevents all three being occupied.

`retry_candidate_cleanup` makes one synchronous deployment-worker attempt under
a newly admitted exclusive coordinator lease. Backend failure retains ownership;
success clears the slot only after exact lease release and construction of a
committed receipt. A runner already unloaded but awaiting ownership finalization
is not unloaded twice. There is no automatic retry loop, new queue, actuator
handle, or control-path wait. Finishing managed recording is refused while any
selected or pending backend owner remains.

## Causal evidence and compatibility

`CleanupCandidate { target }` records cleanup independently from revision
selection. Both rejected and committed cleanup leave the selection unchanged,
and cannot name an active or rollback target. `CandidateCleanupFailed(code)`
preserves backend cleanup errors; `CandidateCleanupIncomplete` covers lifecycle
or time failures that cannot be represented as a backend code.

Bounded deployment history tracks a pending revision from a rejected candidate
attempt. Cleanup requires that exact prior obligation; rejection retains it and
commit clears it. New loads while pending, cleanup with no prior owner, wrong
revision cleanup, repeated cleanup after commit, and candidate ownership from
inadmissible load/upgrade states are rejected without mutating history. This is
recorded ownership evidence, not a live backend handle or restart authorization.

Deployment Protobuf adds action value **6** and failure value **16**, preserving
all earlier field and enum numbers. Pinned `libprotoc 35.1` regenerates the DTOs.
The new deployment schema SHA-256 is:

```text
7c3fb104d5883931b57560c97c99da9db6a85d54b571957731c7339adef1d86a
```

Sealed journal v1 and incremental stream v2 envelopes remain unchanged. Older
readers reject unknown new enum values; this does not claim binary forward
compatibility. Unfinished stream recovery retains the pending obligation but
cannot be converted into a complete journal. Complete journals can describe
pending cleanup at their capture point; a complete artifact is not proof of
successful backend shutdown. Historical receipts alone cannot recover owners
that earlier runtime implementations already dropped.

## Behavioral verification

Nine new tests cover ownership/drop counts, repeated failed cleanup followed by
success, pre-backend load blocking, re-admission after cleanup, continued active
inference and shutdown after failed upgrade, resource conflict, bad time, normal
validation failure with successful cleanup, causal history rejection, wire
validation, unfinished recovery, and actual background file recording. The file
test deliberately uses a one-receipt memory ring and recovers all three cleanup
receipts from the stream and then a sealed journal.

The final native-enabled workspace run passes **741 tests**, including all four
native ONNX-dependent cases. The qualified dylib SHA-256 remains
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API docs, the runtime compile-fail doctest, pinned DTO
generation, 11-crate architecture metadata, and offline dependency checks pass.
The excluded MuJoCo worker passes `DOCS_RS=1` Clippy, which is compile-only and
does not qualify native simulation or physical hardware.

An earlier full run overlapped another build/test run and failed the existing
`control_owner_early_error_fails_the_generation_instead_of_remaining_ready`
test during `Supervisor::spawn` with `HandshakeTimeout`, before its target
control-error scenario. Resource contention is a possible explanation, not a
proven diagnosis. The final full run passed all 34 supervision cases, and the
affected case then passed three independent exact-filter repetitions. Neither
timeouts nor assertions were relaxed. This records an intermittent timing
failure; it does not claim that test flakiness has been eliminated.

Logs, including the earlier failure, are retained under
`/tmp/kinetra-candidate-cleanup.yaLtlP/`; `final-tests.log` is the successful
741-test run and `handshake-recheck-1.log` through `handshake-recheck-3.log`
record the independent repetitions.

## Remaining boundary

These manager lifecycle and cleanup APIs still use explicit deterministic
timelines, including the existing zero-duration automatic cleanup timestamp.
They are not an observed-clock deployment implementation, a hard backend timeout,
or a native-resource reclamation guarantee. Actual observed cleanup duration,
clock-failure recovery, lease/cutover accounting, executable model bootstrap,
cross-process ownership recovery, and physical hardware qualification remain
open. Dropping the manager or losing its process does not execute a guaranteed
cleanup protocol. This change does not claim completion of the full product
vision or advance the workspace release version.

The Rust skill prompted review of the deployment implementation (over 1,300
lines) and core lifecycle file (over 1,000 lines). The former remains one local
lifecycle/inference
orchestration owner; the latter concentrates domain contracts and validation.
Duplicate release-failure handling was factored locally. No new production
module boundary, crate, dependency, or unsafe Rust was introduced; a structural
split remains subject to architecture approval.
