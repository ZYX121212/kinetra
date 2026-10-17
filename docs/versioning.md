# Versioning

Kinetra uses Semantic Versioning with the full `MAJOR.MINOR.PATCH` form required
by Cargo.

```text
0.0.0
0.1.0
0.2.0
...
0.9.0
0.10.0
0.11.0
1.0.0
```

Version components are integers, not decimal digits. Therefore `0.10.0` is the
minor release after `0.9.0`, and `0.11.0` follows `0.10.0`.

## Before 1.0

- `0.MINOR.0` introduces a milestone or a meaningful contract evolution.
- `0.MINOR.PATCH` contains compatible fixes and small improvements within that
  milestone.
- Breaking changes are permitted between `0.MINOR.0` releases, but they must be
  documented with a migration note rather than made silently.
- A crate that is not independently released uses the workspace version.

Examples:

```text
0.1.0  first intent-to-safe-action vertical slice
0.1.1  compatible stale-state detection fix
0.2.0  skill and capability contracts, with documented API migration
0.2.1  bounded ordered multi-intent plans within the 0.2 milestone
0.3.0  managed models and a CPU ONNX policy outside the actuator control path
0.4.0  supervised local process boundary and isolated deterministic worker
0.4.1  process-isolated MuJoCo qualification candidate
0.4.2  bounded bulk-data handles and same-process soft-real-time data access
0.5.0  bounded semantic state views, model lineage, and metadata transport
```

The `0.4.2` entry is an approved implementation checkpoint. Its portable
descriptor and bounded-pool contracts do not freeze the later shared-memory
transport schema. The approved V0.4.3 cross-process transport qualification
phase is intentionally not a release yet; the version remains `0.4.2` until a
candidate adapter passes its platform and failure-evidence gate.

The 0.5 contracts are being implemented while the workspace remains on the
0.4.2 package version. Bounded metadata-only Episode integration, the first
ONNX tensor payload contract, a fixed-shape ONNX state backend, private wire
publication/verification of the canonical capability/skill manifest, and the
first versioned public Agent session/invocation envelopes are now qualified.
The first `kinetra-agent` local adapter also bridges decoded requests through
finite skill routes and evidence validation. It now provides idempotent session
revocation with bounded active-invocation evidence; the trusted executor owns
cancellation/fallback and physical settlement. Public Agent DTOs now also have
a reusable fixed-header frame codec and a generation-scoped bounded nonce
replay table. `LocalAgentService` now dispatches that local frame lifecycle and
polls correlated progress/receipt projections; typed invocation-admission
rejections are also part of the public envelope, and request-body correlation
is bound to the fixed frame header. `AgentIngressGuard` rejects repeated
session-open nonces per runtime generation. Peer authentication and
socket ownership remain outside Kinetra.
Broader heterogeneous backend schemas, public remote edge behavior, progress/
receipt adapter failure evidence, and their deployment qualification remain
the release gate. The release moves to `0.5.0` only after those adapter paths
are qualified; metadata-only wire messages do not by themselves claim that
milestone is released.

The first V0.6 local model-deployment contract is also implemented without a
package-version claim: exclusive lifecycle admission, ready-before-cutover
update, one warm rollback slot, explicit unload, and bounded causal deployment
receipts are portable runtime behavior. Bounded finalized journals now support
persistence and selection replay; v2 incremental streams additionally recover
explicitly incomplete prefixes after process exit. Automatic restart, cross-process
arbitration, artifact distribution, and fleet rollout remain later release gates.

The unreleased deployment API now replaces `active_runner_mut()` with
read-only `active_runner()`. Callers execute through the manager's
`run_with_resources` or `run_state_with_resources`; this closes a lifecycle
ownership bypass and preserves the deployment time fence. Rollback requires
fresh health through cutover. No published wire format changes with this fix.

The private process protocol currently uses exact version `1.2`. Minor `1`
introduced finite resource-lease provenance in `PermittedActionEvidence` and
typed gripper invocation plus observation/verification evidence. Minor `2`
widens resource quantities to `u64`, preserving byte-scale RAM and VRAM leases
beyond 4 GiB. It is not silently downgraded because dropping or truncating any
of these evidence surfaces would weaken replay and admission validation.

## At 1.0

`1.0.0` marks a supported public contract. After that point:

- incompatible public API or wire-contract changes increment `MAJOR`;
- backward-compatible features increment `MINOR`;
- backward-compatible fixes increment `PATCH`.

Release readiness is based on contract stability and operational evidence, not
on interpreting `0.x` as a percentage of completion.
