# Model-published World to Agent projection — 2026-10-02

## Delivered change

`RuntimeStateSource` previously collected every fresh World entity into a
`Vec` before `AgentWorldScene::new` rejected more than the public limit of 64.
A larger configured perception catalog could therefore allocate/copy a projection
that could never be returned to the Agent. The source now checks the fresh
view's length first and returns the existing typed `TooManyWorldEntities` error
before collecting entity records. It does not truncate or silently omit entities.

The catalog's existing all-fresh view validation still runs first, preserving
its stale/time error behavior. Its work remains bounded by configured catalog
capacity, not necessarily by the public projection limit. Accepted projections
still use bounded owned storage on the non-control Agent path. This change does
not claim that every Agent read is allocation-free.

## Integration evidence

The new `model_published_world_reaches_agent_wire_without_refreshing_evidence`
test joins these existing production interfaces:

1. Construct a typed model request bound to observation field 40, source 41,
   version 3, acquisition time 10, validity deadline 110, and request time 12.
2. Construct a two-entity model result completed at 15, then publish it using
   the guarded World frame interface at 16. Entity producer is source 2; the
   frame commits once with two compact Episode records for execution 44.
3. Read World at 20 through `read_from_session`, with session 1, principal 9 and
   a live lease ending at 200. No device or writer is exposed to the read source.
4. Encode and decode the actual `AgentFrameWriter`/`AgentFrameReader` response
   frame, bound to runtime 50, generation 2 and correlation 51. The complete
   decoded response equals the source response, including geometry, source,
   version, observation/validity times and scene revision 1.
5. Request World at the exclusive validity deadline 110 through the same live
   session. The read returns the typed stale-entity source error rather than
   another fresh projection. Episode records remain exactly two, loss-free,
   with acquisition evidence at 10 and publication recording at 16.

A second test accepts exactly 64 entities and rejects 65 using the explicit
count error, retaining all 65 records and the catalog revision. The tests prove
consumer behavior and value preservation. The absence of the oversize temporary
copy is established by the inspected pre-collection length guard; no unsafe
allocator instrumentation or memory-timing inference is used.

## Verification and scope

All required macOS Rust gates passed: format check, workspace/all-targets check,
Clippy with warnings denied, and workspace/all-targets tests with locked/offline
dependencies. The complete suite passed **1,353 tests across 31 groups**, zero
failed/ignored, native ONNX enabled and no native skip diagnostics. The 12-crate
architecture metadata check passed. Final logs:
`/tmp/kinetra-world-agent-{fmt,check,clippy,tests,architecture}-final.log`.

Linux arm64 ran the affected Agent package's all-targets tests: **48 passing
tests across four groups**, zero failed/ignored. This package run is not a new full Linux workspace
qualification. Log: `/tmp/kinetra-world-agent-linux-tests.log`.
Pinned Rust image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
The container used no network, private IPC, no privilege/devices/ports, and only
read-only repository/registry bind mounts. Owned container
`0b3fc90619e02521f5876a254a8e01e3e7735852c210ab9f829c640acabecf90`
was stopped after the command completed, removed and confirmed absent. Snapshots:
`/tmp/kinetra-world-agent-linux-container{,-stopped}.json`.

No dependency, crate, module tree or directory boundary changed. Size review:
`state.rs` has 1,361 lines with tests beginning at line 859. The production
change stays in the established read projection responsibility; new fixture
helpers and integration tests account for most added lines. No structural
migration is introduced. Root and candidate Zenoh lockfiles are unchanged.
State source SHA-256:
`6974ddfb0c9c0467a193b3e45e248340c0c8092ed20f63dc9d119aafacecd969`.
World catalog remains at SHA-256:
`24a0b759d0416e901a27620f329b43554fc6ed2cd2b405231dea765123d179af`.

## Remaining delivery

The model result in this integration fixture is constructed synthetically; it
is not produced by a camera or a visual native ONNX model. The existing model
and World contracts are connected to session-checked Agent reads and actual
wire framing, but native perception inference, authenticated remote ingress,
World-dependent skill admission and a supported camera-to-device demonstration
remain required. Typed stale source errors stay local under the current service
contract; this does not add a new public wire rejection classification.

No actuator was opened or commanded. The pending host replay proposal and
bench inputs remain pending. The original full product objective remains active.
