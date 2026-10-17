# V0.2.1 semantic module hardening proposal

Status: **approved and implemented on 2026-09-02**

This proposal records the completion-audit hardening approved after V0.2.1.
It changes source ownership and test evidence only. It does not add product
scope or alter the bounded ordered-plan contract.

## Why this hardening is required

The first implementation kept related behavior together while its invariants
were still being discovered. The completed files now expose stable seams, but
three production modules exceed the repository's normal architectural review
threshold:

| Module | Lines before hardening | Mixed responsibilities |
| --- | ---: | --- |
| `kinetra-core/src/semantic/plan.rs` | 1,145 | plan construction, planning input, child evidence, run state, receipts |
| `kinetra-runtime/src/semantic/plan.rs` | 1,607 | binding, lease, cancellation, settlement, coordination |
| `kinetra-runtime/src/semantic/plan_replay.rs` | 1,411 | stream validation, replay model, transition machine, tests |

Leaving these boundaries implicit makes safety review harder: unrelated
changes touch the same file, private invariants are difficult to locate, and
the acceptance matrix can appear broader than its explicit scenario tests.

## Authorized structure

The existing module paths remain facades. Rust's `foo.rs` plus `foo/`
submodule layout is used; no crate or conceptual-noun crate is added.

```text
kinetra-core/src/semantic/
  plan.rs                     public facade and re-exports
  plan/
    construction.rs           limits, steps, recovery, plan builder
    planning.rs               immutable planning context and PlannedSkill
    execution.rs              child evidence, progress, phases, receipts

kinetra-runtime/src/semantic/
  plan.rs                     public facade and re-exports
  plan/
    binding.rs                exact child identity and typed plan binding
    lifetime.rs               parent lease and owner cancellation request
    settlement.rs             replay-derived physical child settlement
    coordinator.rs            single-active-child state machine
  plan_replay.rs              public replay facade and re-exports
  plan_replay/
    machine.rs                causal transition reconstruction
```

Tests stay beside the responsibility they prove. A submodule may remain above
500 lines when most of that size is focused behavioral tests, but no production
module may remain above 1,000 lines without a new reviewed justification.

## Compatibility contract

The hardening must preserve all of the following:

1. Every public type, method, trait, error, and re-export remains reachable at
   the same crate path.
2. Event variants, payload fields, ordering rules, replay decisions, terminal
   outcomes, and half-open time semantics remain unchanged.
3. The four-crate dependency direction and every
   `package.metadata.kinetra` declaration remain unchanged.
4. No dependency, crate, feature, async runtime, allocator-facing control API,
   transport, or device authority is added.
5. Workspace version remains `0.2.1`; this is internal hardening, not a new
   feature release.
6. The original 260 tests remain behaviorally unchanged and green; focused
   hardening tests may increase the total.

## Evidence hardening

The approved V0.2.1 proposal names more failure scenarios than the two physical
integration tests alone demonstrate. Existing unit and vertical tests prove
most individual mechanisms, but this hardening adds focused coordinator or
replay tests for the most safety-significant combinations where evidence is
currently indirect:

- immutable deadline arrival between children;
- cancellation identity/owner rejection without state mutation;
- safely failed recovery producing `RecoveryFailed`;
- uncertain recovery producing `NeedsIntervention`;
- lease/deadline/cancellation stop causes retaining deterministic precedence.

Simulator evidence is required where a claim depends on a physical outcome.
Pure parent-state transitions may remain deterministic runtime tests because
the coordinator owns no device or simulator contract.

## Migration sequence

1. Split core construction, planning, and execution contracts while preserving
   facade re-exports.
2. Split runtime binding, lifetime, settlement, and coordination behavior.
3. Isolate the replay state machine behind its existing public facade.
4. Add the missing focused failure-path tests.
5. Recount modules, review public exports, and run the complete Rust gate.
6. Amend the V0.2.1 audit with the hardened test count and precise evidence
   scope.

## Acceptance criteria

This hardening is complete only when:

1. no production source module in this slice exceeds 1,000 lines;
2. each new submodule has one primary reason to change;
3. public crate paths and documented behavior remain stable;
4. no dependency, metadata, version, event-schema, or product-scope change is
   present;
5. the named failure-path tests are explicit and pass;
6. formatting, workspace checks, Clippy with warnings denied, all tests, and
   rustdoc with warnings denied pass.

## Explicitly out of scope

This approval does not authorize parallel child execution, resource
arbitration, DAGs, behavior trees, retries, nested recovery, transactional
rollback, remote actions, transports, model execution, vendor integration, a
new crate, or dependency changes.
