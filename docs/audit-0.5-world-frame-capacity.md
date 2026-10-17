# World frame validation bounded by catalog capacity

Date: 2026-10-02.

## Problem and behavior

`WorldEntityCatalog::validate_frame` previously walked the entire const-generic
input array, performing duplicate checks against each prefix, before comparing
new-entity count with available slots. An input larger than catalog capacity
could therefore perform quadratic duplicate work before inevitable rejection.
The model publication adapter also inspected result records before reaching the
catalog validation. Fixed retained storage alone did not bound this work by the
configured catalog capacity.

A private shared cardinality guard now rejects `COUNT > CAPACITY` with the
existing typed `CapacityExhausted` error before record inspection in both paths.
Ordinary publication and recorded publication share frame validation; model
publication applies the same guard before timing and provenance validation.
Accepted frame validation remains bounded by capacity (including quadratic
prefix duplicate comparison within that bound), rather than arbitrary input
array length. This is not a linear-time or hard-real-time claim. The caller's
construction/storage of its input array is outside this guard.

Oversized frames now prioritize the capacity error over per-record ownership,
duplicate, timestamp and model completion errors. Within-capacity validation
retains existing semantics. Empty input still returns `EmptyFrame`; replacement
capacity is not confused with free-slot count. No catalog value, scene revision,
recorder sequence, event history or loss counter changes on oversized rejection.

## Validation

The regression exercises all three public paths with an oversized frame that
also duplicates an existing entity and violates source ownership. The model
case additionally uses a recording time before completion. All reject at the
capacity boundary and preserve the initial entity, revision and empty recorder.
The existing timing/capacity test separately retains time-mismatch coverage at
sufficient capacity and capacity rejection at insufficient capacity.

19 targeted World catalog tests passed. Required macOS workspace gates passed:
format check, all-targets check, Clippy with denied warnings, and all-targets
tests. Full tests: **1,364 passed in 31 groups**, zero failed or ignored. Native
ONNX was enabled with the existing qualified local runtime library; tests are
not treated as production camera inference. Metadata validation passed 12 crates.

Logs: `/tmp/kinetra-world-frame-capacity-{targeted,fmt,check,clippy,test}.log`.
Source SHA-256 for `crates/kinetra-runtime/src/world_entities.rs`:
`c9d71c49dc4a6fb6dfd18443b7513680a530effdccd4d0513b8f349219c744c1`.
Only the existing runtime module changed; its size was assessed: retained
catalog validation/publication remains one responsibility, while most lines
are fixtures and behavioral tests. No module boundary, crate, dependency or
lockfile changed. No unsafe code or actuator access was added.

## Evidence freshness and remaining scope

This runtime change invalidates source-manifest reuse of the earlier Zenoh
native artifact (`23f21c9b...`) for a new current-source experiment. Its lifecycle
observations remain evidence for the exact source hashes recorded when run;
no retroactive current-source qualification is claimed. The prior Linux full
workspace result likewise predates this change; no Linux gate rerun is claimed.

This closes an existing bounded-work defect. It does not implement World-bound
Skill execution, native camera perception, geometry-complete Episode replay or
production SHM reclamation. The full product goal remains unfinished.
