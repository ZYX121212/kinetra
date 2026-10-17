# V0.6 observed selected-model shutdown and rollback qualification

## Selection and shutdown contracts

`unload_active_observed` and `unload_rollback_observed` use a trusted,
nonblocking host clock around synchronous backend unload and after exact
coordinator release. A deadline is admission authority, never a predicted
completion timestamp. A committed receipt is constructed before removing the
selected owner. Active unload cannot implicitly promote rollback; rollback
unload cannot remove or replace active selection.

Backend success at or beyond the exclusive admission deadline records
`OperationDeadlineExceeded`, including actual finalization time. The selected
runner remains owned but `Unloaded`, so inference is closed. A separately
admitted unload can finalize ownership without another backend call. The
deterministic unload API also recognizes this already-closed state. A coherent
backend failure records `UnloadBackend`; only a fresh admitted retry can call
that failed backend again.

`rollback_observed` checks rollback readiness before admission and again before
and after coordinator release. Only a healthy, in-deadline finalization can
construct the committed swap. Pre-admission unavailable health records
`RollbackUnavailable` without a lease; health expiry after admission records
`CandidateUnhealthy` with the original lease. Missing slots are typed API
errors. Resource conflict records rejection without touching backend or
selection. Equal host samples are valid; admission duration must be positive.

## Clock recovery and exact ownership

An incoherent clock retains one fixed-size selected-operation record: original
action, before-selection, causal identifiers, admission, release state and any
coherently observed backend result. No invented completion receipt is emitted.
Ordinary inference and deployment operations are fenced until
`complete_selected_operation_observed` finishes the original attempt. Local
active-health failure reporting remains available with monotonic validation.

If the backend returned before its completion clock failed, the runner retains
the exact success/failure result. Recovery cannot execute unload twice, including
after a local health transition. If the finalization clock failed after release,
the manager retains the outcome and release state; recovery cannot release a
new owner's lease. If the original lease was reassigned while still recorded
as held, exact release fails, records `ResourceReleaseFailed`, preserves the
closed selected owner and leaves the new owner untouched.

Interrupted rollback never resumes promotion: recovery releases the original
coordinator when needed and records `CandidateTime`, or preserves a rejection
already observed before the clock fault. A new explicitly admitted rollback may
subsequently swap healthy selection. Repeated backward or foreign-domain clock
samples preserve the latest trustworthy fence and pending operation.

Recovery completion means coherent host finalization, not the unknown timestamp
of an earlier backend return. Rejected shutdown keeps a selected ownership
obligation; recording cannot be sealed until that owner is explicitly finalized.

## Evidence and qualification

Thirteen new runtime tests exercise both slots, exclusive deadline boundaries,
backend success/failure retention at both unload clock boundaries, retries,
reassigned leases, foreign clocks and monotonic fences, coarse clocks, missing
slots, rollback health checks, conflict admission, non-promoting recovery and
health notification while selected evidence is pending.

The file-recorder integration now executes observed loading, upgrade, rollback,
rollback unload and active unload, then reopens their exact ordered receipts
despite a one-entry manager receipt ring. An additional recording test recovers
an interrupted unload under its original identifiers, records late rejection,
requires fresh ownership finalization, and reopens the complete three-receipt
history. Native ONNX integration now explicitly unloads the selected model with
live host observations and validates load/shutdown history instead of relying
on backend drop at test exit.

The final sequential run passes **775 workspace tests** across 26 test groups,
including all five native ONNX-dependent cases and all 34 process-supervision
cases. This is 14 added tests over the prior 761-test baseline; the existing
successful recorder and native lifecycle tests were expanded in place.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0
compilation, warning-free API documentation, the runtime compile-fail doctest,
byte-for-byte DTO generation with pinned protoc 35.1, 11-crate architecture
metadata and offline dependency checks all pass. The excluded MuJoCo worker
passes `DOCS_RS=1` Clippy; that is compilation only, not native simulator or
hardware qualification.

The native dylib SHA-256 is
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
Final logs are retained under `/tmp/kinetra-observed-selection-final.M79JiA/`.
An earlier lint-only run under `/tmp/kinetra-observed-selection.tvGVm0/`
reported two style diagnostics (explicit unit pattern and trailing semicolon);
both were corrected before this complete passing run. No behavioral test
failed in either the focused tests or the final full qualification.

No schema bytes, enum values, public Agent/control messages, crate dependencies
or envelope versions changed. The deployment schema SHA-256 remains
`7c3fb104d5883931b57560c97c99da9db6a85d54b571957731c7339adef1d86a`.

## Scope and structural review

The Rust skill triggered another size review of the 2,546-line deployment file.
It still implements one bounded lifecycle owner, not transport, storage or
hardware rules. Observed load and selected operations share clock, lease-state
and receipt construction; backend caching stays in the runner. Tests reuse the
existing load fixture in a test-only file. No production architecture boundary
was created or moved; a structural split still requires architecture approval.
No dependency, unsafe Rust, mutable global, unbounded queue or control-path
backend wait was introduced.

This closes observed selected-slot lifecycle APIs, not the whole Physical AI
vision. Native unload remains synchronous and non-preemptible once entered;
it belongs on the deployment worker, never actuator control. Default executable
model bootstrap, process-isolated inference, multi-model scheduling, per-stage
fault events, deployment-state restart and physical hardware qualification remain
open. Recovered history describes evidence; it cannot recreate live native
backend ownership after process death. This is not a release-version promotion
or a claim of certified hardware safety.
