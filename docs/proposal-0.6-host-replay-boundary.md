# Proposal: strict replay at the supervised host-execution boundary

Status: awaiting explicit approval; no dependency change authorized yet.

## Evidence and problem

The worker's host-clock motion implementation can use the existing bounded
single-flight model endpoint and clock-paced simulator. However,
`kinetra-platform` currently validates the demonstration's fixed simulation
profile: simulation clock, at most 64 retained events, ten permit uses, and
six-event rule-policy cycles. Host execution with model requests, selection,
command clamping and deferred completion evidence is outside that profile.
The experimental supervised host invocation has not passed qualification.

Do not remove those checks, relabel host time as simulation time, discard model
events before validation, or accept a worker-selected clock implicitly.

## Decision requested

Allow the `kinetra-supervisor` entrypoint to depend on `kinetra-runtime`, updating
its `package.metadata.kinetra.allowed-kinetra-dependencies` in the same change.
Add a narrow, read-only validation interface to `kinetra-platform` through which
that entrypoint supplies the existing runtime causal replay implementation.
`kinetra-platform` continues to depend only on core and protocol contracts;
runtime never depends on platform, protocol, the supervisor or a device adapter.
No crate or directory split is proposed.

## Required contract

- The trusted parent selects the validation profile before spawning a worker.
  Host execution is explicitly bound to the fresh handshake control clock and
  configured event bound; it cannot be inferred from the first received event.
- Platform retains transport, framing, invocation/generation identity, sequence,
  capacity, acknowledgement and process-lifecycle checks. A custom validator
  cannot bypass those checks or obtain a device handle.
- The injected validator reuses full `CausalReplay`, including model request,
  rejection/selection, command safety, permits, stop recovery and verification.
  No second hand-maintained copy of that state machine is introduced.
- Runtime replay alone is not sufficient: bind the admitted request, target,
  capability/session and final wire receipt to the invocation context and
  retained terminal evidence. Existing cancellation-origin constraints remain.
- Deployment-history joining remains a separate required qualification for
  native selections; an execution-only replay is not proof of native deployment.
- Evidence storage and validation work have explicit finite bounds. Validation
  runs in the parent evidence path, never on the actuator-owning control thread.
- Preserve the default fixed-simulation and gripper validation behavior.

## Acceptance tests before exposing host mode

Qualify actual supervisor/worker native execution with a model selection,
command-safety checking, stationary verified outcome, complete archive, sealed
deployment history and reaped worker. Also qualify missing/late model output,
model endpoint loss, cancellation and recorder pressure. Mutations of clock,
generation, sequence, model lineage, permits, requested target or terminal
receipt must fail closed. The existing deterministic and gripper suites must
remain green. Run architecture checks and all four workspace Rust gates.

Until approved and qualified, this is not a supported supervised host mode.


## Reviewable implementation scope (2026-10-02)

Current-state inspection locates the concrete mismatch in
`kinetra-platform/src/process/validation.rs`: `EvidenceBatchAccumulator` retains
at most 64 events, pins both evidence and recording timestamps to the fresh
simulation clock, and invokes the fixed deterministic terminal validators.
`kinetra-worker/src/app.rs::Arguments::event_capacity` already declares 256 events
for experimental host mode, with a separate 64-event outstanding-credit window.
`kinetra-supervisor/src/main.rs` still requests the 64-event deterministic
manifest and rejects `--motion-clock host` before spawn. These are distinct
contracts; increasing a queue alone cannot fix the semantic mismatch.

The proposed implementation uses the existing directories and keeps the
fixed-simulation default unchanged. There are no moved files, new crates or new
services. The changes to review are:

| Existing location | Intended change |
| --- | --- |
| `kinetra-platform/src/process/validation.rs` | Add public immutable host-motion validation configuration/context/terminal types and a read-only validator contract. Parameterize retention and clock checks by the parent's selected profile; preserve common batch and transport gates. |
| `kinetra-platform/src/process/supervisor.rs` | Add an explicit spawn variant accepting the trusted validation configuration; retain current spawn methods as fixed-simulation defaults. Transfer the profile once into the parent monitor. |
| `kinetra-platform/src/process/supervisor/invocation.rs` | Pass admitted request, cancellation origins, handshake context and decoded terminal evidence to common joins and the selected semantic validator before terminal acknowledgement. |
| `kinetra-platform/src/process.rs` | Re-export the narrow validation types through the existing process boundary. |
| `kinetra-supervisor/Cargo.toml` | Add inward `kinetra-runtime` via `cargo add`, and update machine-readable allowed dependencies in the same change. No transport or device dependency is added. |
| `kinetra-supervisor/src/main.rs` | Select host mode explicitly before spawn; install a runtime replay validator, pin the 256-event manifest, validate deployment after reaping, and report joined success only after all checks pass. |
| Existing platform/worker/supervisor test locations | Add behavioral and mutation coverage plus real executable qualification, preserving existing deterministic and gripper tests. |

The new types would be shaped as follows. This is an interface sketch for review,
not compiled source or approval to create a public API:

```rust
trait MotionEvidenceValidator: Send + Sync {
    fn validate(
        &self,
        context: &MotionValidationContext,
        events: &[RetainedExecutionEvent],
        terminal: MotionTerminalEvidence<'_>,
    ) -> Result<(), MotionEvidenceValidationError>;
}
```

`MotionValidationContext` exposes only immutable values: runtime/generation,
correlation/invocation/execution, handshake session and control/simulation clocks,
parent-pinned capability identity/digest, originally requested target and duration,
and whether caller cancellation or shutdown was actually sent. Terminal evidence
borrows an already decoded motion success or non-success receipt. The validator
receives no socket, ACK writer, monitor command, mutable accumulator, model client,
device or actuator. It returns only acceptance/rejection, never replacement events
or a fabricated receipt. A named typed error distinguishes semantic rejection
from protocol/framing failure without exposing mutable runtime state.

The trusted parent selects an immutable host-motion profile and installs its
validator before child creation. Only the completed fresh handshake supplies the
actual monotonic control clock. The worker cannot choose another execution clock
from its first event or opt itself into a less strict validator. Configuration
rejects inconsistent profiles before physical work; host motion does not silently
fall through to gripper or fixed-simulation validation.

Parent storage is allocated with a reviewed **256-event total retained bound**
for the initial host profile. Batch size remains at most 13 events. The worker's
**64-event outstanding-credit bound** remains separate. Checked arithmetic and
pre-push limits forbid growth beyond the configured total; sequence/episode and
clock validation remain mandatory. Every parent-side replay pass processes at
most that finite retained bound. This work never runs in the device-owning control
thread. Fixed simulation retains its existing 64-event bound and exact validators.

Common platform gates run before invoking any injected validator: frame identity,
correlation/generation, contiguous sequence, event/episode identity, selected
clock domain, bounded storage and mutually exclusive terminal receipt kind.
Common motion joins bind SkillInvoked/IntentProposed/Requested/admission capability
and session to the original request, and bind decoded wire receipt fields to
terminal event evidence. CallerRequested and Shutdown cancellation require actual
parent send evidence. An always-accepting test validator must still be unable to
bypass these checks. The injected runtime validator then runs the existing full
`CausalReplay::replay`; it must reach the corresponding complete terminal phase.
No parallel copy of the runtime causal state machine is introduced.

After child reaping, the supervisor uses the existing sealed-journal parser and
exact-generation model recording gate, then
`CausalReplay::replay_with_deployment_history` to join every native learned
selection to the complete deployment history. Execution stream completion is
kept distinct from deployment attribution. Missing, unfinished, corrupted or
foreign-generation deployment evidence cannot be reported as joined native
success. The currently qualified rule-only bootstrap remains supported.

## Rollout and review boundary

Approval covers this interface/dependency change and its software implementation,
not hardware commissioning, torque enabling or hard-real-time claims. Host mode
will be exposed only after the actual supervised executable succeeds with full
replay, verified stationary outcome, sealed deployment and archive, and clean
reaping. Missing/late results, endpoint loss, cancellation, recorder pressure and
all listed evidence mutations must fail closed. Run all four workspace Rust
gates and the architecture/dependency checks; verify actual native ONNX execution
on macOS and Linux arm64. Preserve deterministic/gripper acceptance behavior.

On 2026-10-02 this remains a **proposal awaiting explicit approval**. No new
validation interface, dependency change or host-mode exposure has been applied.
