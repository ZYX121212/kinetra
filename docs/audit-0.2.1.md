# V0.2.1 completion audit

Audit date: 2026-09-02

Status: **functional acceptance passed; repository release readiness pending**

V0.2.1 implements bounded ordered multi-intent skill plans without adding a
workflow engine, parallel physical execution, a scheduler, transport, async
runtime, external dependency, new crate, or dependency-direction change.

## Authoritative verification

The following commands pass against workspace version `0.2.1`:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```

The workspace has 265 tests: 4 CLI, 92 core, 148 runtime, 8 simulator unit,
2 bounded-plan physical integrations, 1 single-skill semantic integration, and
10 V0.1 vertical integration tests.

## Acceptance evidence

| Requirement | Implementation evidence | Result |
| --- | --- | --- |
| Separate planned-skill API | `PlannedSkill`, `SkillPlanningContext`, `MoveSequenceSkill`; existing `Skill` remains unchanged | Proven |
| Bounded plan storage | `SkillPlanBuilder` preallocates `Box<[Option<PlanStep<I>>]>`; the limit counts primary plus recovery children | Proven |
| Deterministic planning input | Planning context validates one clock-coherent, sorted, duplicate-free borrowed availability view | Proven |
| Atomic trusted binding | `BoundSkillPlan` validates exact primary/recovery order, count, root reuse, duplicate execution IDs, and duplicate intent IDs before construction | Proven |
| No inherited physical authority | Root identity and lease never produce a permit; every child becomes a fresh `IntentProposal` and re-enters the existing authority/safety path | Proven |
| One active child | `SkillPlanCoordinator` admits only the next legal primary or its declared recovery; no parallel or DAG API exists | Proven |
| Parent lifetime | Renewable half-open `SkillRunLease` plus immutable deadline close future admission and preserve typed terminal causes | Proven |
| Safe physical handoff | `MotionChildSettlementAdapter` classifies complete replay as verified success, capability-specific stationary failure, proven pre-dispatch failure, verified fallback, or uncertainty | Proven |
| Fail-closed uncertainty | Uncertain primary, recovery, or cancellation settlement always terminates `NeedsIntervention` and starts no later child | Proven |
| Exact progress and receipt | Monotonic progress versions, successful-primary-only counts, separate current/failed indices, and role-plus-status child ledger | Proven |
| Owner cancellation | Root, invocation, principal, live session/lease, descriptor support, and request time are checked before one-way propagation | Proven |
| Explicit recovery | One separately identified recovery passes fresh capability admission; success yields `FailedRecovered`, never `Succeeded`, and no later primary starts | Proven |
| Typed parent events | Copy payloads record plan declaration, exact motion step binding, lease, activation, settlement, cancellation, progress, and terminal outcome | Proven |
| Intent substitution defense | `BoundMotionPlanStepEvidence` contains exact `MotionIntent` and capability; `SkillCausalReplay` rejects a changed target even when every ID is unchanged | Proven |
| Adversarial replay | Tests reject child identity reuse, typed-intent replacement, and completion-count inflation; child settlement is re-derived from physical replay | Proven |
| Real physical sequence and recovery | `bounded_skill_plan` proves two independently admitted successful children and separately proves authority rejection before physical effect followed by a freshly admitted, physically verified recovery Stop and `FailedRecovered` parent receipt | Proven |

## Semantic module hardening

The approved
[semantic module hardening](proposal-0.2.1-semantic-module-hardening.md)
preserved the public API while separating plan construction, planning input,
execution evidence, trusted binding, parent lifetime, physical settlement,
coordination, and causal replay responsibilities. The previous 1,145-, 1,607-,
and 1,411-line production modules are now facades plus focused submodules; the
largest production module in this slice is the 876-line replay state machine.

Five focused runtime scenarios now explicitly prove deadline closure between
children, atomic rejection of wrong root/invocation/principal/session
cancellation identities, safely failed recovery, uncertain recovery, and
deadline precedence when deadline and lease expiry coincide. The original 260
tests remain green.

Existing V0.1 and V0.2.0 behavior remains green. The four-crate
`package.metadata.kinetra` graph and dependency declarations are unchanged.

## Deliberate boundary

V0.2.1 is a bounded ordered coordinator with at most one active physical child.
It does not implement parallel children, resource arbitration, a DAG, generic
behavior trees, automatic retry, transactional rollback, nested recovery,
remote actions, transport, model execution, or runtime-owned threads and
timers. Parallel physical admission remains blocked until the Resource
milestone defines conflicts, reservations, priorities, and ownership.

The parent coordinator owns no device handle, permit, policy implementation, or
actuator thread. Runtime safety evidence complements rather than replaces
hardware safety, drive limits, emergency stops, safety PLCs, and mechanical
constraints.

## Release-readiness note

At this audit date all repository paths appeared untracked, and the repository
had no selected license, hosted CI workflow, release tag, or package publication
metadata. V0.4.0 subsequently resolved the license and Cargo license-metadata
gaps. Source history, hosted CI, repository metadata, tagging, and publication
remain separate from functional acceptance of the `0.2.1` runtime contract.
