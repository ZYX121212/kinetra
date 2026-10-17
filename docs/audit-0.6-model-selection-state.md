# V0.6 selection-time state for model-to-rule fallback

## Defect and change

The model request carries a view read at request time. Rule fallback passed that
view unchanged to `MoveToPolicy::evaluate_with_lineage`, which requires a view at
policy decision time. Asynchronous completion therefore caused a lineage mismatch
even with unchanged, still-fresh state. The runtime recorded selection of a rule,
but its evaluation failed and dispatched a physical stop. Earlier tests asserted
selection and one device call without distinguishing a rule motion from that stop.
The existing backend-failure regression now asserts actual rule motion and absence
of a physical fallback event.

The trusted orchestrator now constructs a selection-time view from its supplied
current snapshot before evaluating the rule. It uses the field identity retained
in the **expected request**, never one supplied by a returned/substituted receipt.
The snapshot must retain the request's owner and cannot regress its version or
observation time. The same version must have exactly the same pose, observation
time and validity deadline. A newer owned version may carry a newly observed pose
and deadline. Only the view's read/decision time is new: source observation time
and freshness deadline are copied unchanged from the trusted current snapshot.
The fixed one-field lineage must validate as fresh at selection. Without an
explicit view, the same continuity checks precede ordinary rule evaluation,
which retains its existing motion freshness and state-independent Stop semantics.

This does not reuse or retimestamp a learned output. Model acceptance still
requires the original request version and value. A completed old action is
rejected when state advances; a rule computes a new action using current state.
The old request/receipt remains immutable recorded evidence. Expired request
state does not prevent fallback if a newer fresh observation is now available.
Invalid rule context still enters the existing controlled-stop failure path;
unrelated sources or regressed permit lineage can also make that stop unavailable.
No physical safety outcome is inferred from a failed/absent dispatch.

The public `dispatch_model` contract documents these rules. The existing
actuator-owning control loop uses them for both available model results and
local abandonment of pending selection. Nothing waits for inference, replaces
the single-flight result-retirement contract, or claims to cancel native work.

## Replay

Replay previously required both learned and rule-selected policy events to use
the request's exact state version. It now distinguishes them: a recorded model
rejection permits the selected **rule** to use a non-regressing version from the
same owner; a learned selection must still match exactly. Action and policy IDs
remain exact. The resulting policy state is still joined to command-safety and
permit evidence through the existing state machine. No field/source aliasing or
general learned-state rebinding is introduced.

Replay also now follows the runtime's rejection precedence. A changed/expired
state can reject a failed or locally abandoned result, not only a completed one.
Expiry still requires the actual recorded rejection time to reach the request's
exclusive state deadline. Completed output with missing/ineligible model evidence,
or an output inference ID different from its enclosing request, can legitimately
select the rule; replay checks those exact causes. Conversely, an eligible valid
completion cannot be relabeled unavailable. Request substitution retains its
separate existing checks.

Wire shapes and schema bytes do not change. Older replay implementations can
reject new valid rule/version-advance streams; this is not a semantic compatibility
claim. Policy events record owner/version and join command evidence, but do not
archive the full new pose or selection view. These tests prove the runtime's
state validation and execution-event joins, not independent reconstruction of
all sensor values from an episode that never retained those payloads.

## Qualification

Fifteen new tests cover unchanged fresh views, new owner versions, old-request
expiry with fresh current state, same-version mutation, source/version/time
regression, foreign and future clocks, stale-state verified stop, substituted
receipt field identity, learned-vs-rule replay joins, false rejection causes and
missing/mismatched completion evidence. One test composes a bounded
`RobotStateStore` with the real `MotionControlLoop`: it publishes an update while
inference is pending and verifies rule motion from the new pose for both an
available old result and local abandonment. Model outcomes and clock instants in
these tests are fixtures; this is not a new native inference/actuator timing test.

The focused runtime library suite passes **378 tests**. Final sequential
qualification passes **844 workspace tests across 26 groups**, including the
native ONNX-dependent cases and all 37 supervised process tests. Formatting,
all-target compilation, warning-denied Clippy, Rust 1.85.0 compilation,
warning-denied API documentation, the runtime compile-fail doctest, byte-for-byte
DTO regeneration with protoc 35.1, 11-crate architecture metadata and offline
dependency checks pass. The excluded MuJoCo worker passes `DOCS_RS=1` Clippy only;
no new native simulator or hardware qualification is claimed. Initial test API,
fixture and lint errors were corrected before this final qualification run.

The complete suite explicitly used ONNX Runtime 1.23.2 macOS arm64 at
`/tmp/kinetra-observed-clock.zPJjLx/qualified/onnxruntime/capi/libonnxruntime.1.23.2.dylib`.
Its SHA-256 was rechecked as
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Logs: `/tmp/kinetra-model-selection-state.6OZn64/`.

## Architectural review and remaining vision

The Rust skill triggered ownership review of the large existing orchestration and
replay state machines. This change keeps their responsibilities: one private fixed-
size view-construction helper, one rule-join branch, and rejection-cause validation.
No new crate, architectural directory, dependency, transport, wire field, unsafe
block, mutable global or control-path allocation was added. The new test file and
existing 500-line control/model fixture suites remain within the existing approved
orchestration test boundary rather than creating another application layer.

Default executable motion remains rule-driven deterministic simulation. The live
policy/safety/permit timing path, coherent host-clock adapter/scheduler and native
model-policy composition remain open, alongside the broader perception/Agent,
hardware, resource, SDK and deployment vision. This removes a concrete state
handoff defect; it does not declare that vision complete.
