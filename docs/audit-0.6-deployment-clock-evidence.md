# V0.6 managed inference clocks and deployment overrun evidence

Audit date: 2026-09-07

## Implemented

`ModelDeploymentManager::run_observed` and `run_state_observed` now connect the
selected, manager-owned runner to the host-clock APIs. They preserve exact
resource, model, state, health, and deadline checks without exposing a mutable
runner. The last coherent entry/completion sample advances the manager's time
fence, including on rejection or error. A regressed or foreign-clock completion
cannot replace the last valid observation. Missing selection and requests
predating prior operations are rejected before reading the clock or backend.

The deployment evidence contract now distinguishes *admission evidence* from
*authority to complete successfully*. `ModelDeploymentLeaseEvidence::new_attempt`
validates the exact coordinator registration, generation, owner, units, live
admission, and coherent actual operation interval. It can retain a completion
after the lease expires. The original `new` constructor still requires complete
lease coverage, and `ModelDeploymentReceipt::new` independently applies that
coverage check to every commit, including evidence made with `new_attempt`.

An admitted failure can therefore retain both the original lease and actual
late completion; it must not change revision selection. The new
`OperationDeadlineExceeded` reason requires a lease and an actual completion at
or beyond its deadline. A fabricated pre-deadline timeout, missing lease,
changed owner, or expired-lease commit is rejected. The existing coverage
convention permits an operation interval to end exactly at lease expiry;
callers enforcing an exclusive cutover deadline must reject equality themselves,
as observed runner health readiness already does. This change does not silently
redefine historical committed operation windows.

## Persistence and compatibility

Deployment Protobuf adds failure enum value **15** without changing existing
field numbers or enum values. The decoder reconstructs admission evidence first
and then applies outcome-specific domain checks. Sealed journal format remains
v1 and incremental stream format remains v2; the private control protocol and
public Agent schema are unchanged. Existing artifacts remain readable. Older
readers that reject unknown failure values reject the new reason; this is not a
claim that old binaries understand overrun evidence. Late existing backend or
cleanup failures likewise require a reader with the new admission/completion
distinction.

The schema is regenerated with pinned `libprotoc 35.1`; its reviewed SHA-256 is:

```text
421305066a8f14583e8f126bafeb38761956a715cae47e314b97784cdc21d34c
```

The earlier incremental-recording audit's statement that schema bytes were
unchanged describes that earlier change, not this additive enum revision.

## Tests and boundaries

Eight new behavioral tests cover manager time fences after success, deadline
failure and clock failure; pre-backend admission rejection; exact admission and
late completion; refusal to convert overrun evidence into a commit; false
timeout and ownership substitution; sealed journal round-trip; and streamed
recovery followed by sealed conversion. Tests verify that failed deployment
selection remains empty and actual completion is not clamped to the lease end.

Final qualification passes **732 workspace tests**, including all four native
ONNX-dependent cases with the previously audited dylib (SHA-256
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`).
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API docs, the runtime compile-fail doctest, pinned DTO
generation, 11-crate architecture metadata, and offline dependency checks pass.
The excluded MuJoCo worker passes `DOCS_RS=1` Clippy; that is compile-only, not
native simulator or hardware qualification. Session logs are retained under
`/tmp/kinetra-deployment-clock.kJhI69/`.

This is not yet an observed `load_initial`/`upgrade`/`unload` implementation.
Those manager APIs still use explicit timelines. Inspection also confirms that
failed candidate cleanup currently returns an error category rather than
retaining a separately addressable candidate for a later cleanup attempt. Live
bootstrap must resolve candidate cleanup ownership, zero-duration observed
operation semantics, and actual cutover/lease accounting before opening a model
profile in the executable worker. These requirements have not been replaced by
the easier successful-load case. The full Physical AI vision remains active.

No new dependencies, crates, production module boundaries, actuator handles,
control-path waits, or unsafe Rust were introduced. The existing deployment
module is large but continues to own only local model lifecycle/inference
orchestration; a structural split still requires architecture approval.
