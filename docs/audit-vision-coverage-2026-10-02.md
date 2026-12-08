# Product vision coverage audit — 2026-10-02

The full user-provided Physical AI runtime vision remains the objective. This
record maps its numbered sections to current evidence and outstanding delivery;
it does not redefine success as the already implemented subset. The input is the
pasted RobotOS vision, whose SHA-256 is `9406d085858cf980dbf828044bfb239bdd319901866d95b6baebdaadc99dd1a5`.

A passing test suite establishes only the behavior it executes. The prior 60%
progress report was an engineering estimate, not measured requirement coverage.
This audit does not assign equal weights to essay sections, count example
backends as completed integrations, or add overlapping test counts together.

## Numbered vision coverage

| Vision section | Current evidence | Outstanding scope / conclusion |
| --- | --- | --- |
| 1. AI-native runtime and layered product | Core/runtime/adapter/entrypoint crates and machine-readable metadata | Production-grade deployment is incomplete; no kernel replacement is proposed. |
| 2. Domain concepts over language identity | Core Device, State, Model, Policy, Skill, Intent, Capability, Resource and Episode contracts | These are implemented domain contracts; broader installed robot capabilities remain unqualified. |
| 3. State/intent/safety execution | Motion, gripper and joint semantic/runtime paths | Proven local slices; not a generalized production robot World model. |
| 4. Device | `core/device.rs`, motion/gripper/joint contracts; `hardware/lib.rs` native serial exports | Camera, IMU, lidar, force, audio and battery physical drivers are not qualified here. |
| 5. Robot/World State | `runtime/state_store.rs`, `world_entities.rs`, core lineage/validity contracts, Agent read projections | Real sensor acquisition, encoder continuity and broader fields remain open. |
| 6. First-class Model | `runtime/model/`, core descriptors/history/resources, ONNX adapter and actual native tests | Production model distribution/provenance and additional inference backends remain open. |
| 7. Policy scheduling contract | Bounded motion/joint policies, deadline/safety/fallback evidence; host model owner fixture | Supported supervised host/model mode awaits its interface gate; installed timing is unqualified. |
| 8. Skill-facing behavior | Bounded semantic plans and typed motion/gripper/joint skills | Arbitrary walk/pick/navigation demonstrations and external SDKs are not delivered by these slices. |
| 9. Intent and local authority | Two-stage safety and finite permits; Agent has no actuator handle | Real hardware production composition and remotely authenticated admission remain open. |
| 10. Safety kernel | Limits, permit/lease checks, local watchdog, cancellation and explicit uncertainty/replay | Collision/fall/human-distance coverage and installed hardware stopping are not established. |
| 11. Resource | `core/resource.rs`, `runtime/resource.rs`, model lease/reservation eligibility | Logical admission does not prove physical GPU/NPU capacity enforcement or an installed workload scheduler. |
| 12. Episode | Bounded event/recording paths, hash-chained streams, archives and causal/deployment replay | Full live sensor capture, training dataset export and evaluation loop remain open. |
| 13. Complete architecture with observability/config/OTA | Process lifecycle, local evidence, bootstrap and resource contracts | Production configuration migration, OTA, health exporters and operations deployment remain open. |
| 14. Rust core with Python/C++/external ecosystems | Rust adapter contracts and versioned Agent protocol | Published Python SDK, C/C++ access, ROS/CUDA/TensorRT integrations remain open; safe inward boundaries must be retained. |
| 15. Real-time/soft-real-time/async separation | Dedicated control owner, one-slot inference lanes, bounded work and nonblocking owner I/O | CPU affinity/priority and installed latency qualification are deployment obligations; no hard-RT proof. |
| 16. Control/data planes | Unix control plane, bulk handle/descriptor/pool/registry contracts; Zenoh candidate fixture | Production cross-process SHM mapping, permissions and orphan/stall qualification remain open. |
| 17. ROS coexistence | Inward adapter policy, no core ROS dependency | ROS bridge implementation and parity/failure acceptance remain open. |
| 18. Repository boundaries | 12-crate metadata checker passes, separate native/qualification workspaces | Illustrative noun-per-crate layout is not copied; further boundary changes require reviewed proposals. |
| 19. First runtime/state/device/skill/safety/replay demo with model | Native ONNX execution and local motion/gripper/joint whole-path fixtures | Real camera-to-world-to-Agent pipeline and supported supervised learned execution are incomplete. |
| 20. Simulation then hardware parity | Shared domain contracts, deterministic simulator and excluded MuJoCo candidate; kernel PTY joint fixture | PTYs are not drive qualification; current full Linux root suite does not cover the excluded MuJoCo build. |
| 21. Skill Hello World and capability discovery | CLI/Agent semantic interfaces, validated discovery manifests and replayable receipts | External SDK packaging and the illustrative arm-wave physical skill remain open. |
| 22. Agent capabilities rather than motor inventory | `agent/lib.rs` finite routes and session-bound capability/state projections | Authenticated remote edge and joint public exposure remain incomplete. |
| 23. Hostile/failing Agent/model/network/upgrade and accident replay | Deadline, disconnect, process abort/panic, rollback, malformed evidence and causal replay tests | These establish software fixture behavior; installed power/cable loss and physical safety acceptance remain open. |
| 24. Avoid kernel/DDS/RViz/LLM control-loop duplication | Current dependencies and separated execution paths comply within reviewed scope | No incompatible replacement is proposed; future integration must preserve this boundary. |
| 25. Unified ownership/state/models/capability/safety/resources/failure/replay semantics | Domain and runtime contracts address these questions locally | Their production answer still requires real hardware, remote identity and ecosystem integration. |
| 26. Ecosystem positioning | Architectural coexistence policy | External strategic/news statements are motivation, not implementation evidence or release criteria. |
| 27. Product identity/slogan and architecture-first principles | README product boundary and approved milestone proposals | Marketing wording does not establish completion; full delivery remains incomplete. |

## Four principles and engineering invariants

The current Agent exports decoded/session-bound semantic operations; its crate
owns no socket, authentication or actuator implementation. Core does not depend
on Tokio, transport, a vendor SDK or a native model backend. Runtime exports
orchestration and depends inward. Hardware owns native serial custody; the public
factory retains mandatory read-only seven-step startup before a one-shot handoff.
The model thread owns inference independently of bounded control lanes. These
are evidence for AI proposing intents while trusted runtime/device owners decide.

Time/version/source/validity appear in state and model input lineage contracts.
Bulk bytes live behind handles/pools rather than ordinary state snapshots.
Actions, safety and verification use causal event identities and typed receipts.
No startup/read decoder promotes raw evidence into State/Healthy or proves an
unknown physical outcome. `Cargo.toml` forbids unsafe Kinetra Rust. Public API
behavior is covered in the current suites, within each fixture's explicit scope.
Metadata checks are evidence for declared dependency direction, not physical
single-writer exclusion or a whole-program real-time proof.

The installed-system portion of invariants 4–6, 10–12 remains incomplete:
actual terminal-driver exclusivity, physical cadence, sole installed actuator
writer, measured outcomes, simulation/hardware acceptance and independent
hardware protection must still be qualified. Tests on ordinary macOS/Linux and
PTYs cannot replace that evidence. No physical actuator has been commanded in
these qualification turns.

## Current qualification and next actions

The latest [bound payload expiry qualification](audit-0.5-payload-expiry.md)
passed all four required macOS Rust gates with **1,363 tests across 31 groups**,
zero failed/ignored, and native ONNX enabled. Architecture metadata passed for
12 crates. The [current Linux workspace qualification](audit-0.5-linux-current.md)
passed the same 1,363 tests in 31 groups with native ONNX enabled, plus
workspace/all-targets check and an actual supervised rule-policy simulation
run with native model bootstrap, verified stationary arrival, sealed load/unload
recording, Clean exit and confirmed child reaping. This supersedes prior
677-test package / 1,345-test full-root Linux results; counts are not added.
Excluded MuJoCo/Zenoh workspaces were not qualified by this root run. Linux
format/Clippy remain unavailable in the cached image; those gates passed on macOS.

The [atomic World frame recording contract](audit-0.5-world-frame-recording.md)
and bound model publication now preserve acquisition time, producer and finite
validity. A synthetic-result integration test reaches session-checked Agent
reads and actual protocol framing, retaining the World values and rejecting
stale reads. Decoded selections can now be checked against current scene revision,
complete entity evidence and decision-time freshness. A supported native camera/model worker, World-dependent skill
admission and the complete camera-to-Agent-to-device demonstration remain open.

Excluded MuJoCo and out-of-workspace Zenoh evidence are separate; their historical
qualification cannot be inferred from the root test total.

The next production software integration is the
[host replay interface proposal](proposal-0.6-host-replay-boundary.md), which is
reviewable and awaiting human approval. The real-device path additionally needs
bench identity, firmware, sensor/encoder/response qualification, mechanical
limits, torque commissioning and independent watchdog acceptance. Existing
questions for these inputs remain pending; elapsed time is not an answer.

Meanwhile the explicitly approved Zenoh qualification phase permits work on its
existing candidate fixture without selecting a production transport. This audit
identified a false-PASS risk in its shell matrix; that was corrected and verified
in [the process-status audit](audit-0.4.3-zenoh-process-status.md). Further real
permission, orphan-cleanup and stalled-reader evidence remains necessary before
production selection. No new crate, adapter or SDK boundary is authorized by this
audit itself.

## Next complete World-to-Skill execution slice

The [World-bound motion proposal](proposal-0.5-world-bound-motion.md) records the
reviewed current gap and coordinated implementation scope. Current coordinate
MoveTo drops World selection evidence; the executor has no World precondition;
compact publication events cannot reconstruct selected geometry. These are
incomplete behaviors, not a proven closed loop.

The proposed distinct World Skill retains one complete selection, uses
owner-local projection checks at admission/each command/final verification,
settles invalidation through existing bounded stop, and records sufficient
geometry/revision/check evidence for causal replay. The acceptance gate includes
framed Agent read/invocation and simulated device outcomes; native camera/model
and physical safety qualification remain original outstanding requirements.
Three new runtime modules require explicit structural approval, now requested.
No modules or protocol semantics have been changed under this proposal yet.

## Current-source candidate transport refresh

[Zenoh baseline qualification](audit-0.4.3-zenoh-current-source.md) now uses a
fresh Linux artifact bound to the complete current 129-input inventory rather
than the invalidated old cache. Eight Rust fixture tests, 30 Python tool tests
and 22 actual native SHM/copy cases passed. This is separate from root workspace
qualification and does not remove production cross-UID/reader-stall/reclamation
obligations or select a production transport.

The fresh Zenoh artifact now also reproduces native cross-UID SHM delivery
failure while confirming the three explicit-copy configurations. Twelve
publisher-copy safety cases passed with subscriber-UID native cleanup and
independently empty private SHM. The current-source negative delivery result
keeps production SHM and automatic permission-error fallback at HOLD; it is
not converted into a passing product gate by the successful copy profile.

[Native payload length diagnostics](audit-0.4.3-zenoh-payload-length-diagnostic.md)
now identify the current cross-UID SHM mismatch as descriptor 4,096 bytes versus
Zenoh payload length 7. They do not prove what the seven-byte representation
contains or the underlying mapping cause. The new current-source artifact passed
all 22 native baseline cases and preserves the failing cross-UID gate. Production
SHM remains HOLD; this evidence is not a completed camera data plane.

[Native handshake logging](audit-0.4.3-zenoh-native-handshake-diagnostic.md)
now directly observes POSIX SHM open error 13 at cross-UID InitAck. The rejected
payload length was six in that run, versus seven previously; short lengths are
not fixed. This proves a peer negotiation-segment access failure, not the full
later payload conversion cause or automatic fallback. Default same-UID borrowing
and three explicit-copy profiles succeeded; production cross-UID SHM stays HOLD.

[Asymmetric negotiation diagnostics](audit-0.4.3-zenoh-asymmetric-negotiation.md)
now observe publisher true / subscriber false SHM support in the failing native
cross-UID pair. Same-UID borrowing is true/true; three explicit-copy profiles
are false/false and succeed. Pinned source supports a native-descriptor/context
mismatch explanation, explicitly distinguished from observed peer states. No
vendor fix or production adapter has been implemented or qualified by this work.

[Credential-direction qualification](audit-0.4.3-zenoh-credential-directions.md)
refines the native failure scope: same-UID root/unprivileged profiles borrow;
root publisher to unprivileged subscriber fails with asymmetric support; reverse
direction and two different unprivileged UIDs copy successfully with false/false
support despite both requesting SHM. Copied fallback is proven for those fixed
profiles, not universally. The full five-case observer remains failed and
production cross-UID SHM/automatic fallback remains HOLD for the failing profile.


[Current-source lifecycle qualification](audit-0.4.3-zenoh-current-lifecycle.md)
now verifies borrowed-view survival across a native scan and independent empty
namespaces after explicit root cleanup using the current artifact. Automatic
restart observations still exit 1: old identities disappear, but three new exit
residuals remain. A capability-free foreign UID receives EACCES and its native
scan returns without removing root objects. Production reclamation remains HOLD;
these fixed experiments do not complete camera integration or production IPC.


[World frame cardinality guard](audit-0.5-world-frame-capacity.md) now rejects
oversized perception/model frames before per-record and duplicate work, bounding
accepted validation by configured catalog capacity and preserving catalog and
recorder state on rejection. macOS full gates passed with 1,364 tests. Earlier
Linux and Zenoh artifact evidence predates this runtime change and is not reused
as current-source verification without requalification. World-bound execution,
real camera integration and geometry-complete replay are still unfinished.


The project owner has now explicitly approved the
[World-bound motion proposal](proposal-0.5-world-bound-motion.md). Its
[implementation audit](audit-0.5-world-bound-motion.md) records the first domain
and owner-local precondition contracts, with 1,368 macOS workspace tests passing.
The prior statements that this proposal awaits approval are historical. Skill,
protocol, owner command/verification gates and World replay remain unfinished;
no successful World execution interface is yet exposed. Host replay approval
and physical bench inputs remain separate outstanding requirements.


The approved [World implementation](audit-0.5-world-bound-motion.md) now has
complete World event wire encoding (private protocol 1.29, tags 60/61), derived
check validation on decode, stream version 4 and a separate explicit version-3
read-only diagnostic reader that rejects new World events. All macOS gates and
1,379 tests passed; DTO generation matched the pinned compiler byte-for-byte.
These prove representation/version handling. World causal replay, command gating,
Agent invocation and the actual perception-to-action demonstration remain pending.


### World exact command witness, 2026-10-02

Private protocol 1.30 and `WorldCommandPrepared` now preserve actual Stop/velocity,
the World target, preparation time and intent/action identities. This closes a
recording representation gap; it does not complete execution or causal replay.
Different World/device frames are retained, and explicit legacy version-3
read-only recovery rejects the new event even under forged old framing.
Required macOS gates passed: 1,381 tests / 31 groups, zero failed/ignored, native
ONNX enabled; all four generated DTOs matched pinned libprotoc 35.1 and metadata
passed for 12 crates. Evidence and limits are in
`docs/audit-0.5-world-bound-motion.md`; gate logs use
`/tmp/kinetra-world-command-{fmt,check,clippy,test,generation,metadata}.log`.
No Linux, production transport, camera or physical drive qualification follows.
World replay joins, actual command gating, failure/Stop settlement, public Agent
invocation and complete simulation demonstration remain required work. The full
vision goal remains active; test count is not a product completion percentage.


### World replay and causal producer ordering, 2026-10-02

The approved World replay module now joins complete proposals, externally trusted
profiles, admission/command/final checks, exact targets, consumed permit/action
identities, dispatch and measured ACK/observation. Denial is sticky; actual Stop
verification cannot become success for the invalidated task. Protocol 1.31 adds
explicit World invalidation fallback/failure reasons and explicit legacy version-3
read-only rejection of these values inside old event variants. Nine synthetic
replay tests exercise normal/fault histories and tampering; they do not establish
actual owner dispatch or a complete World execution interface.

Actual producer review then corrected the admission batch from four events to
five, preserving original Requested before the later World check. Real producer
outputs, including allowed/denied and bounded-capacity cases, now pass World
causal prefix validation. Current macOS required gates: 1,390 tests / 31 groups,
zero failed/ignored, qualified native ONNX enabled; metadata passed 12 crates.
Current Linux affected core/runtime/protocol locked/offline check and 761 tests /
10 groups passed, source inventory unchanged and exact owned container removed.
Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-admission-{fmt,check,clippy,test,metadata}.log` and
`/tmp/kinetra-world-admission-linux-{check,test}.log`. The earlier separate protocol
1.31 DTO byte-for-byte generation gate remains valid (schemas/DTOs unchanged by
the producer fix).

World owner movement/Stop/final-outcome integration and public Agent/complete
simulation remain next required delivery. Native camera/perception, physical
bench/fault/safety qualification, production IPC and broader SDK/deployment work
remain original vision gaps. This is progress in recording/replay and semantic
admission, not completion of those other requirements or the full goal.

### Actual World owner execution and local measured simulation, 2026-10-02

The approved World owner now retains the exact selection through authority,
intent safety, finite permit, policy, command safety, actual dispatch time,
measured feedback and final World/physical verification. Changed targets from
intent clamping are rejected. Scene/record invalidation, selection/task expiry
and bounded journal pressure settle through Stop. Finite Stop permit and journal
reserve cover arrival races and repeated cancellation. Public World requests do
not expose a coordinate escape or mutable inner executor.

Twelve actual-call tests plus two deterministic mobile-base integrations pass.
The normal simulation moves to 0.25 m, observes arrival, stops and verifies; a
scene change after movement stops and preserves failure. Actual producer logs
pass World causal replay. Latest required macOS checks and Linux full-workspace
locked/offline check/tests pass **1,404 tests / 31 groups each**, no failed/ignored,
native ONNX enabled. Architecture metadata passes 12 crates. Linux also rebuilds
worker/supervisor and passes the existing 48-event native-bootstrap/rule-policy
simulation regression (Verified, stationary, Clean, reaped). Source inventory
contains 299 unchanged inputs, including the model fixture; owned container
cleanup was verified. Detailed scope/evidence:
`docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-owner-final-{fmt,check,clippy,test,metadata}.log`,
`/tmp/kinetra-world-owner-linux-{check,test,build,native}.log`.

Public Agent World discovery/invocation and the actual framed Agent-to-World
simulation remain next approved delivery. The supervised native regression uses
the existing coordinate profile, not the new World Agent interface. Native
camera/perception, physical bench qualification, production IPC and wider
SDK/deployment requirements remain open. No real actuator was commanded. Test
counts describe verification scope and do not establish product completeness;
the full vision goal remains active.

### Session-bound World request and trusted single-owner handoff, 2026-10-02

The bounded Agent session/edge now admit a distinct World Skill request retaining
full selection/provenance, runtime-derived scope and immutable deadlines. Invalid
admission consumes no table slot or execution/intent identity. The World owner
can begin the exact retained request through a crate-private handoff, checking
current session revocation/expiry, exact lease, request family and status. A
recorded admission claims the invocation once, preventing another owner start;
an error before any writes remains retryable. Agents receive no device handle
or execution authority from semantic admission.

Ten added behavioral tests pass, including actual retained-request dispatch,
measured stationary completion and World replay. Latest required macOS gates
and Linux full-workspace locked/offline check/tests pass **1,414 tests / 31 groups
each**, zero failed/ignored, native ONNX enabled. Architecture metadata passes
12 crates. Linux native bootstrap/coordinate simulation rebuild/regression also
passes; 299 source inputs remain unchanged and the owned container was removed.
Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-agent-owner-final-{fmt,check,clippy,test,metadata}.log`,
`/tmp/kinetra-world-agent-owner-final-linux-{check,test,build,native}.log`.

Public Agent World protobuf arguments, trusted routes and complete framed
Agent-to-World-simulation verification remain required. This local semantic
handoff does not establish those wire contracts, native perception or physical
bench success. Full vision scope and the active goal remain unchanged.

### Public World invocation and actual framed simulation, 2026-10-02

Protocol 1.32 adds a distinct public World selection oneof retaining complete
record/revision/geometry/provenance/validity. Trusted route registration fixes
frame/confidence limits outside Agent arguments; coordinate substitution,
corrupt/stale/extended evidence and older frames reject before admission. The
service transfers the retained request to the independent World owner and
respects revocation and single-owner claim. No Agent device handle is exposed.

Four actual `SimMobileBase` integrations connect synthetic model-bound World
publication, framed state read, framed invocation/acceptance, trusted owner,
actual movement/Stop feedback, measured receipt, checksum-sealed owner Episode,
independent World replay and receipt frame. Scene change/expiry after movement
stops and returns failure; preactivation invalidation issues no permit/dispatch.
The synthetic publication recorder is separate from the owner Episode; unified
camera/model/Agent recording and actual native perception remain unqualified.
The existing simulator is a reviewed test-only Agent dependency; production
ownership/dependency direction is unchanged.

Current required macOS checks and Linux full-workspace locked/offline check/tests:
**1,428 tests / 32 groups each**, zero failed/ignored, native ONNX enabled. Pinned
DTO generation matches all four files; metadata passes 12 crates. Linux source
inventory contains 300 unchanged inputs; rebuilt native-bootstrap/coordinate
supervision regression is Verified, stationary, Clean, reaped. Owned container
was removed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-agent-wire-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-agent-wire-linux-{check,test,build,native}.log`.

World argument/profile discovery metadata and unified Episode evidence remain
next approved work. Native camera/perception, physical bench/safety qualification,
production IPC and wider SDK/deployment remain original gaps. No real actuator
was commanded. The full goal remains active; simulation and test count are not
proof of complete product delivery.


### Trusted Skill argument/profile discovery, 2026-10-02

Protocol 1.33 adds an explicit public argument-profile oneof. World Skill
metadata advertises its point-landmark family, exact control frame and finite
confidence threshold. Service construction derives these descriptions from
actual immutable trusted routes, overrides supplied metadata and rejects stale
skill registries, unknown routes or invalid profiles. Missing metadata describes
an unrouted skill; it does not imply coordinate substitution. Device and permit
handles remain private. The private capability-manifest digest retains its
previous scope and does not cover local route limits.

The actual framed Agent/simulator acceptance fixture now discovers the World
Skill before state read and uses its advertised ID/revision/profile for the
complete selection. Successful arrival and all three existing invalidation
scenarios still qualify observed physical simulation and sealed owner replay.
Six new behavioral tests cover mapping/strict validation/configuration binding.
The synthetic publication recorder remains separate from the owner Episode.

Latest required macOS gates and Linux locked/offline full-workspace check/tests
pass: **1,434 tests / 32 groups each**, zero failed/ignored, native ONNX enabled.
All four generated DTO files match pinned generation; metadata passes 12 crates.
Linux inventory is 300 unchanged source inputs, rechecked after qualification.
Rebuilt native-bootstrap/coordinate supervision regression is Verified,
stationary, Clean and reaped. Exact owned container removed. Evidence:
`docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-discovery-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-discovery-linux-{check,test,build,native}.log`.

Discovery is now qualified. Unified model/publication/execution Episode remains
next approved work; native camera/perception, physical safety/bench tests,
production IPC and wider SDK/deployment remain original gaps. No physical
actuator was commanded. The full goal remains active; the previous approximate
60% overall engineering estimate is not increased simply because more tests pass.


### Model publication / selected-entity provenance join, 2026-10-02

A complete validated `WorldModelPublication` now retains entity geometry, scene,
model/inference/execution IDs, bounded input observation lineage and unmodified
completion/publication/expiry times. Catalog publication returns fixed-size
witnesses only after atomic acceptance. A trusted World owner binds one witness
and writes it before admission into its consuming execution Episode after exact
selection/time and extra journal-capacity preflight. Its root motion execution
and nested original inference execution identities remain distinct and intact.
Public Agent invocations still carry no witness, authority or device handle.

World replay can require this provenance contract independently of the archive.
All four framed simulator scenarios seal the witness with owner execution and
observed receipts. Missing, duplicate and substituted evidence fail the exact
publication join; mismatch/insufficient space leave no history and no Agent claim.
Protocol 1.34 adds private event 63 and strict legacy refusal. No dependency or
module boundary changes; all four generated DTOs match pinned output.

Latest macOS gates and Linux locked/offline full-workspace checks/tests:
**1,440 tests / 32 groups each**, zero failed/ignored, native ONNX enabled.
Metadata passes 12 crates; Linux source inventory retains 300 unchanged inputs.
Rebuilt native bootstrap/coordinate regression is Verified, stationary, Clean,
reaped; the exact owned qualification container was removed. Evidence:
`docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-publication-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-publication-linux-{check,test,build,native}.log`.

The consumer now contains full selected-entity model provenance. The synthetic
source publisher still uses a separate compact Episode; a complete unified camera,
native model lifecycle, whole-scene updates and Agent lifecycle timeline remains
unfinished. Real perception/bench safety, production IPC and full SDK/deployment
remain original requirements. No actuator was commanded. Full goal remains active;
this evidence does not by itself justify raising the approximate 60% overall
engineering estimate or declaring unified sensor-to-physical delivery complete.


### Atomic full World source frames and catalog reconstruction, 2026-10-02

World source publication now records complete bounded entries and an explicit
matching commit before the scene advances. It validates identities, 1..64 count,
ordinal, freshness, consecutive revision and full capacity; failures preserve
both catalog and recorder. The model path shares the original provenance checks
and returns unchanged complete selection witnesses. No bulk bytes, waits or new
production dependency are introduced.

A bounded independent catalog replay reconstructs incremental whole-frame updates,
retains untouched entities and rejects partial/duplicate/reordered/mixed histories,
ownership/version contradictions and events beyond a 4,096-event horizon. The
actual framed simulator fixture serializes/reopens its initial and replacement
source frames and proves the reconstructed scene equals the catalog used for
public World reads and execution checks. That source prefix remains explicitly
Unfinished; it is not falsely sealed as physical success. The consumer still seals
its separately replayed actual measured execution. Protocol 1.35 adds private
frame events 64/65 with strict validation and legacy refusal.

Latest macOS gates and Linux locked/offline full-workspace checks/tests:
**1,449 tests / 32 groups each**, zero failed/ignored, native ONNX enabled. All four
DTOs match pinned generation; metadata passes 12 crates. Linux source inventory
is 300 unchanged inputs, rechecked after qualification. Rebuilt native bootstrap /
coordinate regression is Verified, stationary, Clean and reaped; exact owned
container removed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-frame-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-frame-linux-{check,test,build,native}.log`.

Source frames and consumer execution are still separate Episodes and lack an
automatic complete-source-history join to every World check. Native camera/model
lifecycle, Agent lifecycle and bulk references still require a complete unified
replay timeline. Native perception, physical safety/bench qualification, production
IPC and full SDK/deployment remain original gaps. No real actuator was commanded.
The full goal remains active; more passing tests do not raise the prior approximate
60% overall engineering estimate or qualify the full original vision.


### Source-linked World execution replay, 2026-10-02

The replay boundary now joins a producer-count-bound loss-free full source prefix
with World execution. It validates both supplied histories, then incrementally
applies committed frames at each relevant instant. Model publication joins source
execution, complete selection and exact commit/publication time; Skill selection
joins invocation-time scene; every World admission/command/final check joins the
actual reconstructed revision and complete entity/absence. Safety and observed
physical outcome replay remain required. Future updates do not affect past checks.

All four framed actual-simulator cases now require this join from decoded owner
archive plus reopened source prefix before measured receipt acceptance. Three new
behavioral tests cover source count/loss/bounds, independently valid conflicting
same-instant scene/owner histories, and a future update preserving earlier verified
completion. Corruptions also cover source geometry/execution/publication time,
foreign clocks, partial frames and omitted replacement projections.

The source is the accepted **owner-local catalog history**, not an upstream remote
publisher with unrecorded delivery delay. Commit-time equality is inclusively
conservative and does not infer missing inter-actor causal ordering. This is
consistency evidence, not source authenticity or certified/native perception.
No schema/version/dependency/module changes; protocol remains 1.35.

Latest macOS gates and Linux locked/offline full-workspace checks/tests:
**1,452 tests / 32 groups each**, zero failed/ignored, native ONNX enabled. All four
DTOs match pinned generation; metadata passes 12 crates. Linux inventory is 300
unchanged inputs rechecked after qualification. Rebuilt native-bootstrap /
coordinate regression is Verified, stationary, Clean and reaped; exact owned
container removed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-joined-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-joined-linux-{check,test,build,native}.log`.

The local automatic projection join is qualified. A sealed source/consumer bundle,
complete camera/model/Agent/bulk timeline and cross-process delivery/consumption
remain unfinished. Actual native perception, physical bench safety, production IPC
and full SDK/deployment remain original requirements. No actuator was commanded;
full vision goal remains active without increasing the approximate 60% overall
engineering estimate solely from these test counts.


### Sealed World source/consumer bundle, 2026-10-02

World source and physical consumer evidence can now be saved in one bounded,
canonical, independently versioned corruption-sealed bundle. Each member retains
its own Episode/execution/header; runtime generation must match, Episodes must be
distinct and the consumer must contain a World proposal. The source is an exact
producer-count-bound complete-frame prefix without a false physical terminal.
Container checks remain structural; runtime source-linked safety/physical replay
is mandatory for validated results and uses the accepted owner-local history.

All four actual framed simulator paths now reopen both sealed members and require
source-linked replay before measured receipt acceptance. An actual file is created,
synchronized, closed, independently reopened and replayed in a new acceptance
scenario. Corruption/truncation, runtime/generation, count/tail/identity/sequence,
noncanonical fields, versions and oversized nested members are rejected. No new
control wait, device access, dependency, module or crate boundary was introduced.
Independent offline World schema version 1 was added; existing archive 2, stream 4,
shared framing 1.35 and public Agent schema 1.33 remain unchanged.

Latest macOS required gates and Linux locked/offline full-workspace checks/tests:
**1,457 tests / 32 groups each**, zero failed/ignored, native ONNX enabled. All four
DTOs match pinned generation; metadata passes 12 crates. Linux source inventory
retains 300 unchanged inputs, rechecked after qualification. Native-bootstrap
coordinate regression is Verified, stationary, Clean and reaped; the exact owned
container was removed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-bundle-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-bundle-linux-{check,test,build,native}.log`.

The sealed local evidence-bundle gap is qualified. Full native camera/model/Agent/
bulk and cross-process owner consumption replay remain unfinished, alongside
native World perception, physical bench safety, production IPC and full SDK/
deployment. No actuator was commanded. Full original vision goal remains active;
the approximate 60% overall engineering estimate is unchanged by test count.


### Explicit ONNX planar-landmark decoder, 2026-10-02

The existing native state adapter now converts a reviewed `[x_m, y_m, confidence]`
output into a model-bound point Landmark with configured typed model/revision,
entity/frame/producer. It preserves the entire original request and opaque payload,
acquisition/version and completion, shortens validity to the input/bulk minimum,
rejects exclusive expiry and wrong model/frame/confidence, and preserves zero
confidence. It performs no inference, bulk read, coordinate transform or control
wait. A trusted owner must bind this explicit interpretation to the actual reviewed
artifact and a stable ordered source stream; ID equality is not authentication.

Three behavioral tests and the actual native CPU arithmetic test verify conversion,
full World source publication and independent frame reconstruction. The unchanged
motion-delta numerical fixture is explicitly a test-only interpretation with zero
confidence, not a learned camera detector or production perception registration.
No native World-motion success or complete camera-to-actuator claim is made.
No dependencies, schema versions, module or crate boundaries changed.

Final macOS gates and final Linux locked/offline full-workspace/all-targets checks /
tests pass: **1,460 tests / 32 groups each**, zero failed/ignored, native ONNX enabled.
DTO generation and metadata pass; Linux inventory is 300 unchanged inputs. Rebuilt
native-bootstrap coordinate regression is Verified, stationary, Clean and reaped;
owned containers removed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-decoder-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-decoder-rerun-linux-{check,test,build,native}.log`.
The initial Linux run's existing supervised execution test interrupted once; its
failure log is retained, final full rerun passes, and root cause remains unconfirmed.

Actual camera/learned World perception and full measured Agent/Skill execution,
unified native lifecycle/bulk/consumption replay, real bench safety, production IPC
and full SDK/deployment remain original requirements. No actuator was commanded.
Full goal stays active; approximate 60% overall progress remains unchanged.


### Immutable landmark input-stream binding, 2026-10-02

Landmark decoding now requires immutable typed input field/source configuration.
Bound field identity, its acquisition source and bulk tensor source must match;
zero configuration and different valid streams are rejected before any World
record is produced. A behavioral test uses higher version 2 on contradictory
streams to prove they cannot masquerade as advancement of the configured producer.
The correct stream can advance; catalog/version/safety gates remain required.
No dependency, schema, module or crate changes were introduced. Source equality
still does not authenticate input bytes, and the arithmetic native fixture remains
explicitly test-only, zero confidence, without a real camera or learned detector.

Final macOS gates and Linux locked/offline full-workspace/all-targets checks/tests:
**1,461 tests / 32 groups each**, zero failed/ignored; native ONNX enabled. DTOs and
12-crate metadata pass; Linux manifest retains 300 unchanged inputs. Rebuilt native
bootstrap coordinate regression is Verified, stationary, Clean and reaped; owned
container removed. The full 39-case supervised test cohort also passed three Linux
repetitions. Prior interruption was not reproduced, but its cause remains unknown;
no supervisor fix is claimed. Evidence: `docs/audit-0.5-world-bound-motion.md`,
`/tmp/kinetra-world-stream-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-world-stream-linux-{check,test,build,native}.log`,
`/tmp/kinetra-world-stream-linux-supervised-repeat-{1,2,3}.log`.

Actual native camera-to-measured-World-motion delivery, unified model/Agent/bulk/
consumption replay, physical bench safety, production IPC and full SDK/deployment
remain unfinished. No actuator was commanded. Original full goal remains active;
approximate engineering progress stays 60% rather than increasing by test count.


### Native visual architecture review prepared, 2026-10-02

`docs/proposal-0.7-native-visual-landmark.md` now provides the concrete next
architecture proposal: six narrowly scoped modules in existing core/ONNX/runtime/
protocol crates, explicit image/preparation lineage, two-role image/calibration
input, trained bounded RGB marker perception, bounded candidate extraction,
calibrated metric projection, trusted owner checks, wire evidence and linked replay.
The actual native-model-to-Agent/Skill/measured-simulator path is an acceptance gate.
Real camera/domain samples/calibration and physical execution remain separate
required original gates; a synthetic trained image model does not qualify them.
No new crate or native runtime is proposed; Agent's ONNX dependency would be
reviewed test-only with Cargo metadata. Production dependency direction is retained.

The proposal is saved and an architecture approval request has been submitted.
It is not an approval record. No proposed module, learned artifact or structural
migration was implemented. The current 300 qualified source/schema/artifact inputs
still match the prior manifest; implementation/test baseline remains 1,461 tests
per platform. The repository contract requires an approved proposal for directory
changes, and the Rust skill explicitly requires acknowledgement before changing
the module tree. The earlier World-motion approval does not establish this new
vision/calibration structure's approval. The original complete goal remains active;
no completion or progress-percentage increase follows from preparing this review.


### Verified simulator evidence rejection diagnostics, 2026-10-02

While native-visual architecture approval remains pending, the already authorized
process boundary now reports seven named verified-motion rejection stages instead
of one undifferentiated `EvidenceInterrupted`. Existing exact simulator-profile
validation rules and bounds remain unchanged; the nested typed error survives the
public invocation error. Non-success/gripper paths retain their old diagnostics.
The public diagnostic function is explicitly an existing fixed profile, not
universal replay or new hardware acceptance. Actual worker evidence/receipt now
covers successful validation and seven independent offline corruption cases in
the existing integration fixture; no live commands were changed.

Final macOS gates and Linux locked/offline workspace/all-targets checks/tests pass:
**1,461 tests / 32 groups each**, zero failed/ignored; native ONNX enabled. The full
39-case supervised cohort passed three additional Linux runs. DTO generation and
12-crate metadata pass; Linux manifest records 300 unchanged qualified inputs.
Native-bootstrap coordinate regression is Verified, stationary, Clean, reaped;
owned container removed. Evidence: `docs/audit-0.4.0-progress.md`,
`/tmp/kinetra-evidence-stage-final-{fmt,check,clippy,test,generation,metadata}.log`,
`/tmp/kinetra-evidence-stage-linux-{check,test,build,native}.log`,
`/tmp/kinetra-evidence-stage-linux-supervised-repeat-{1,2,3}.log`.

This improves future rejection observability. The previous isolated interruption
has not been reproduced and its root cause remains unproven; its old log cannot
be retroactively assigned a new stage. No schema, dependency or module-tree change
was made, and the pending host replay/native vision proposals remain untouched.
No real actuator was commanded. Original full goal stays active with native
perception, real bench safety, production IPC and full SDK/deployment unfinished;
approximate 60% engineering estimate is unchanged by assertions/test counts.


### Current-source native IPC evidence refresh, 2026-10-02

Remaining-scope review identified stale approved qualification evidence: the old
129-input Zenoh candidate differed in 21 files and omitted three current sources.
A new locked/offline Linux arm64 artifact binds all 132 current dependency inputs;
its source/binary/helper hashes match final source. Eight candidate Rust tests,
34 Python helper tests and the 22-case actual native SHM/copy matrix passed.
Live-reader and explicit disposable-namespace cleanup observations passed. Automatic
reclamation and root-publisher cross-UID SHM still failed their observed gates.
The 12-case explicit-copy safety cohort passed; all five native credential directions
were observed, with the entire directional matrix still exit 1 due to the asymmetric
root-publisher failure. No production transport decision or adapter was introduced.

Initial diagnostic setup and excess-log failures were preserved; a narrower native
logging selector completed the directional observations without relaxing any
capacity. All twelve exact owned containers were cleaned and independently absent.
No production source/dependency/module changed, so root Rust gates were not rerun
or added to these separate qualification counts. Evidence:
`docs/audit-0.4.3-zenoh-current-vision-baseline.md`,
`/tmp/kinetra-current-ipc-artifact-8tfmze45`,
`/tmp/kinetra-current-ipc-lifecycle-5_9f5vg4`,
`/tmp/kinetra-current-ipc-cross-uid-zwj5avtm`,
`/tmp/kinetra-current-ipc-credentials-narrow-3clw8hw4`.

This is actual progress in the original control/data-plane qualification scope,
not a replacement for native perception or physical execution. Production IPC
remains HOLD. Native visual modules still await the submitted architecture decision;
real sensors/bench safety, SDK/deployment and remaining original gates are unfinished.
No actuator was commanded. Full goal stays active; approximate overall estimate
remains 60% with no completion claim.


### Bounded native allocator pressure with a retained reader, 2026-10-02

The existing approved IPC qualification fixture now establishes finite-pool
exhaustion and safe native allocation recovery while a remote reader retains its
original SHM sample before copying bytes. Native allocation work runs on blocking
workers; no `BlockOn` or unsafe reclamation policy is used. The fixed eight-attempt
horizon, reader acknowledgement, bounded evidence parser and external process
deadline reject missing or excessive observations.

Final current-source artifact binds 132 inputs. Actual Linux pressure retained two
extra buffers, observed a longest allocation call of 19 microseconds and safe
recovery of 13 microseconds. After publisher exit and a live orphan scan, the reader
verified original bytes/digest with a Borrowed receipt; final explicit cleanup was
empty. These are observed timings and one finite same-UID configuration, not a
hard real-time or production cross-UID/reclamation guarantee.

Nine candidate Rust tests, 35 Python tests and all 22 actual SHM/copy matrix cases
pass. Root macOS required gates and Linux locked/offline check/tests pass with
1,461 tests / 32 groups on each platform, zero failed/ignored and native ONNX
enabled. DTO/12-crate metadata and three extra 39-case supervised cohorts pass.
The coordinate native-bootstrap remains Verified/stationary/Clean/reaped; it does
not establish learned camera perception. All exact owned containers are absent.
Evidence and limits are recorded in
`docs/audit-0.4.3-zenoh-current-vision-baseline.md`,
`/tmp/kinetra-current-ipc-artifact-85g32a6h`,
`/tmp/kinetra-pressure-runtime-a189salp`,
`/tmp/kinetra-pressure-root-final-*` and `/tmp/kinetra-pressure-root-linux-*`.

No production transport, new module/crate or real actuator was introduced. Earlier
cross-UID and automatic reclamation failures retain their checkpoint identity and
are not claimed resolved by this run. Native vision and host replay proposals
remain pending. The full original goal stays active; overall engineering estimate
remains approximately 60% while real perception, bench safety and SDK/deployment
are unfinished.


### V0.7 architecture approved; image/preparation/calibration inputs implemented

The owner explicitly confirmed “视觉模块完成了架构认可。” in the current chat.
This supersedes the earlier pending-native-visual state; the V0.7 six-module scope
and coordinated interfaces are now authorized. Host replay, physical actions,
vendor SDKs and deployment are still outside that approval.

The first two approved modules now implement fixed RGB8 image evidence, immutable
original/prepared provenance and calibrated pixel-to-metric projection, plus a
strict two-state-role ONNX payload. Original source/version/time/expiry/frame and
independent calibration remain explicit. Uncorrected distortion, degenerate
matrix/horizon, wrong roles or producers, aliased preparation and renewed freshness
are rejected. Actual byte reads verify both digests and recompute every normalized
NCHW value; coherent but fabricated tensor metadata cannot replace original image
content. This is actual input infrastructure, not a learned perception claim.

Nine new core and five new adapter behavioral tests pass. Final macOS required
Rust gates and Linux locked/offline check/tests pass with **1,475 tests / 32 groups
per platform**, zero failed/ignored. Existing native ONNX tests are enabled;
image-native inference is not implemented yet. DTO generation/12-crate metadata
pass; Linux inventory binds 302 unchanged source inputs. The coordinate native
bootstrap remains Verified/stationary/Clean/reaped. Initial test/Clippy failures
and the interrupted pre-final repeat are preserved separately; only the final
fresh completed run is qualification evidence. All exact owned containers absent.

Evidence and scope: `docs/audit-0.7-visual-input-contracts.md`,
`/tmp/kinetra-visual-input-final-*`, `/tmp/kinetra-visual-input-linux-*`.
No dependency, protocol schema, unsafe code or real-device command was introduced.
Next work is the approved learned RGB model, native Session, bounded extraction,
calibrated World publication, framed Agent execution and complete causal replay.
Real camera/bench safety, production IPC, SDK/deployment and the original full
vision remain unfinished. The goal stays active, approximate overall estimate 60%.

### V0.7 trained model and actual native image inference

The third approved module now loads a separate fixed CPU RGB Session and guards
schema, artifact, readiness, cancellation, original/prepared bytes and output.
An original trained synthetic red-marker model, 64 training and 32 disjoint
held-out images are frozen; independent reproduction matches all 197 assets.
Actual native inference matches all 131,072 validation mask pixels at threshold
0.8. These are synthetic-domain measurements, not real-camera accuracy.

Final macOS required gates and Linux locked/offline check/tests pass with 1,483
tests / 33 groups each, zero failed/ignored and native ONNX enabled. Actual-clock
managed inference completes within its deadline; expired retry makes no new bulk
reads. DTO generation and all 12 architecture declarations pass. Linux binds 503
unchanged source inputs; all exact owned containers are absent. See
`docs/audit-0.7-trained-native-vision.md` for timings, hashes, logs and limitations.

Bounded extraction, visual World publication, Agent execution and joint replay
remain in progress within the existing approval. The full goal remains active;
overall engineering estimate stays approximately 60% pending complete visual
execution, real-camera/bench safety, production IPC, SDK and deployment acceptance.

### V0.7 bounded extraction and calibrated native visual records

The fourth approved module and typed pixel detection now enforce fixed bounded
four-connected traversal, one complete candidate, area/mean-probability limits
and trusted model/source-role/calibration interpretation. Records retain exact
bound input, inference completion, actual processing time and the shortest
original input deadline. Actual native segmentation/projected records accept
9 single markers and reject all 23 absent/multiple/truncated validation images.
Full image/border/diagonal/row-wrap/checkerboard cases exercise bounded storage;
wrong interpretation, stale time and partially uncalibrated regions reject.

Final macOS required gates and Linux locked/offline check/tests pass with
**1,491 tests / 34 groups each**, zero failed/ignored, native ONNX enabled. All
nine Linux native image tests execute, including observed-clock projection.
505 source/artifact inputs remain unchanged; DTO/12-crate metadata pass and the
exact owned container is independently absent. Evidence and retained initial
fixture expectation failures: `docs/audit-0.7-visual-landmark-extraction.md`.

The next boundary is checked visual World publication, explicit disappearance,
owner-local calibration checks, versioned wire evidence, actual framed Agent
execution and joint replay. Those steps, real-camera/bench safety, production
IPC, SDKs and deployment remain unfinished. This checkpoint does not qualify
physical visual motion. The original goal stays active; overall estimate remains
approximately 60% and is an engineering estimate, not a test-count percentage.

### V0.7 visual World source publication and wire, 2026-10-03

Shared core projection/publication contracts now retain original preparation,
independent calibration, pixel evidence, metric record, trusted artifact and
exact two-field causal request. Runtime compares the result to its bound payload
and independent profile, then atomically records visual witness/full entry/commit
before visibility. The old one-field publication remains strict. Actual native
learned-image output publishes and reconstructs that source catalog. Missing
visual evidence, stale/changed interpretation and seven publication rejection
cases preserve bounded ownership and journal state.

Private event tag 66 and exact live frame minor 36 serialize the small complete
witness; image/tensor/probability bytes stay external. Five wire tests cover full
roundtrip, bounded/malformed input, altered pixel/metric/preparation/calibration,
no validity renewal and a resealed old-stream refusal. Current source prefix
remains unfinished, never a fabricated successful motion Episode. Visual source
replay uses an independent trusted profile and requires a visual witness for
every committed frame; numerical consistency does not prove native rerun or
physical execution.

Final macOS required gates and Linux locked/offline check/tests each pass 1,498
tests / 35 groups, zero failed/ignored, native ONNX enabled. All 11 Linux native
image tests run; 508 inputs remain unchanged. DTO/12-crate metadata pass, owned
container is absent. See `docs/audit-0.7-visual-world-publication.md` for evidence,
inline journal storage review and limits. Consuming Agent/owner calibration checks,
explicit disappearance/Stop, joint execution replay, actual cameras/physical
safety, production IPC, SDKs and deployment remain incomplete. Full goal stays
active; overall engineering estimate approximately 60%.

## 2026-10-03 current-source native visual Agent execution checkpoint

The approved visual execution spine now runs actual trained RGB native CPU ONNX
inference before public Agent discovery/World read/invocation, trusted authority,
both Safety stages, finite permits and a sole simulated device owner. Measured
movement, stationary Stop, final verification and public receipt are joined with
the exact original visual source witness. Trusted owner-local calibration is
checked at admission, policy selection, actual handoff and final verification.
Missing/changed/expired calibration fails explicitly; prior movement remains in
the journal and Stop settlement remains available. Journal pressure preserves a
measured Stop with no movement dispatch or event loss.

All six new native Agent scenarios save, synchronize and independently reopen
joint source/execution archives before trusted-config physical/source replay.
Omission of any calibration check or publication, wrong profile and forged wire
decision are rejected. Private protocol 1.37 retains complete bounded calibration
checks; legacy resealing cannot make them valid old evidence. Agent ONNX is an
approved test-only dependency; production dependency direction is unchanged.

Final macOS required gates, regenerated DTO check and 12-crate metadata pass.
Locked/offline Linux all-target check/tests and explicit native cases pass.
Each platform passes 1,506 tests / 36 groups, zero failed/ignored; 509 qualified
source inputs are unchanged and the exact owned Linux container is independently
absent. See `docs/audit-0.7-native-visual-motion.md` for terminal evidence and limits.

Overall engineering estimate: approximately 62%, not a test-count completion
measure. The full goal remains active. This checkpoint qualifies frozen synthetic
RGB images, simulated control times and measured simulated motion; real capture/
correction, field calibration/real-domain accuracy and physical device acceptance
remain open. Retained-image model rerun and separate calibration acceptance/source
history, disappearance/mixed source histories, current production IPC artifact
qualification, SDK/deployment/operations and the remaining original vision remain
open. Earlier transport HOLD and pending host-replay dependency review still apply.

## 2026-10-03 accepted visual owner-source updates

Visual joined replay now accepts explicitly recorded ordinary World updates in
accepted owner-local history while preserving the original visual witness and
pure visual producer validator. Native Agent cases prove movement then target
change -> measured Stop/failed receipt; a later source update cannot change past
success, and a decision-time source update rejects old physical projections.
Missing original visual provenance and partial frames are still rejected.

Current macOS required gates, rebuilt DTO check, 12-crate metadata and locked /
offline Linux gates pass: each platform 1,509 tests / 36 groups, zero failed or
ignored. All nine native Agent and 11 native image scenarios explicitly run on
Linux. The 509 source inputs remain unchanged and exact owned container is
independently absent; see `docs/audit-0.7-visual-owner-source-history.md`.
Full vision engineering estimate stays approximately 62%; explicit disappearance,
independent calibration acceptance history, physical camera/bench capability and
the remaining original production/SDK/deployment vision remain open. Goal active.

## Explicit World absence checkpoint — 2026-10-03

Owner-accepted typed absence, atomic durable evidence, sticky catalog identity,
same-source/version/time recovery and visual action admission/stop/failure joins
are implemented. Actual native negative RGB inference refuses to renew a target;
explicit owner absence is replayed independently. Protocol minor 1.38 and sealed
source archives retain the full previous selection and invalidation reason.
Current macOS/Linux suites each pass 1,521 tests across 37 groups; an independent
510-input source manifest matches the final source. This remains software and
simulation qualification. Stress-repeat recording-capacity/cleanup failures are
retained and unresolved, even though the final full gates passed. See
`audit-0.7-explicit-world-invalidation.md` for exact evidence and limits.
Overall estimate remains approximately 62%; all original remaining scope stays
within the active persistent goal.

## Local recording reserve checkpoint — 2026-10-03

The deterministic owner now protects complete local history independently of
transport ACK credit, bounds accepted heartbeat renewal evidence, and preserves a
recorded stationary controlled Stop before another normal action can consume its
reserved terminal space. The parent's existing qualified profile accepts the
complete exact RecordingDegraded failure chain. Two new behavioral tests cover
renewal flooding and complete/rejected terminal cause joins. Concurrent native
visual archive scratch names include thread identity to prevent timestamp ties.
Current macOS/Linux suites each pass 1,523 tests across 37 groups; 510 current
source inputs match the qualification manifest. A macOS clamped terminal refusal
and earlier native cleanup failure remain causally unresolved despite successful
process repetitions. See `audit-0.7-local-recording-reserve.md`; overall estimate
remains approximately 62%, with all original remaining scope still active.

## Rejected terminal observability checkpoint — 2026-10-03

The parent process boundary now returns documented typed terminal rejection
stages and the exact explicitly untrusted claimed termination through its normal
error source chain. Existing acceptance predicates remain unchanged. Current
macOS/Linux suites each pass 1,524 tests / 37 groups, plus 20 repetitions of the
39-test process suite per platform; 510 source inputs match the final manifest.
The intermittent terminal refusal and earlier native cleanup cause remain
unresolved because these runs did not reproduce them. See
`audit-0.7-terminal-rejection-diagnostics.md`. The engineering estimate remains
approximately 62%; the original full scope and persistent goal remain active.

## Watchdog terminal profile checkpoint — 2026-10-03

The parent now joins exact source-clock expiry to execution-clock controlled Stop,
stationary observation and verified cancelled receipt, including a normal command
whose observation has not yet arrived. Heartbeats cannot renew once fallback is
irrevocable. Four actual-owner phases, wire roundtrip, causal replay and forged or
missing evidence are covered. Full macOS/Linux suites each pass 1,525 tests / 37
groups; all 510 current source inputs match. Linux process stress passes 20 rounds
and native checks pass. macOS stress passes five rounds then reproduces archive
Time and typed Profile/RecordingDegraded refusal in round index 5. These failures
remain open; full gates do not establish stress reliability. See
`audit-0.7-watchdog-terminal-profile.md` for retained logs and candidate follow-up
checks. Overall estimate remains approximately 62%; full vision and goal active.

## Deferred observation archive checkpoint — 2026-10-03

Sealed and incremental ordinary-motion archives now preserve delayed device
observations without lowering the previous evidence high-water mark. Recording
time, clocks, legacy sealed rules and existing joint contracts remain checked.
Two new positive/negative roundtrip tests cover both envelope forms. A candidate
recording-pressure control repair failed to prove its need in ablation and was
removed; the captured Profile refusal remains causally open. Current macOS/Linux
full gates each pass 1,527 tests / 37 groups, and each passes 20 process repetitions.
Native Linux checks pass and all 510 current source inputs match the manifest.
See `audit-0.7-deferred-observation-archive.md`. Estimate remains approximately
62%; full original vision and persistent goal remain active.

## Interrupted recording Stop checkpoint — 2026-10-03

An actual-owner command interrupted after ACK but before its normal observation
produces a stationary verified RecordingDegraded Stop accepted by causal replay
but formerly rejected by the parent. The recording-failure parent predicate now
accepts this exact five-event unfinished prefix while preserving all command,
permit-use and Stop joins. Resequenced missing evidence and forged use counts fail.
Current macOS/Linux full gates each pass 1,528 tests / 37 groups; Linux passes 20
process repetitions and native checks. Initial macOS stress fails round 1 with
HandshakeTimeout; a separate 20-round recheck passes without threshold changes.
The timeout and earlier intermittent failure causes remain open. All 510 current
source inputs match. See `audit-0.7-interrupted-recording-stop.md`. Full original
vision, approximately 62% estimate and persistent goal remain active.

## Calibration acceptance domain checkpoint — 2026-10-03

The core vision contract now has independent owner-stamped acceptance and explicit
invalidation records in a preallocated 64-transition history. It rejects producer/
version substitution, owner/revision/time rollback, same-time ambiguity and history
eviction, and preserves original validity and decision-time selection. Three new
behavioral tests cover the contract. Runtime setter, wire events, source archive
and independent replay joins are not yet integrated, so this does not complete
owner acceptance history. Current macOS/Linux full gates each pass 1,531 tests /
37 groups; native Linux checks pass and all 510 source inputs match. See
`audit-0.7-calibration-acceptance-contract.md`. Original scope, open reliability
findings, approximately 62% estimate and persistent goal remain active.

## Calibration acceptance event checkpoint — 2026-10-03

The owner acceptance/explicit invalidation contract now has typed execution event
69 and strict private protocol 1.39 conversion, preserving the original owner,
revision, clock/time and full calibration. Current envelopes roundtrip it; old
sealed and incremental formats reject forged legacy labels. Three new tests and
an extended legacy-stream case cover this representation. Actual owner emission,
source archive and decision-time independent replay remain incomplete. Current
macOS/Linux full gates each pass 1,534 tests / 37 groups; native Linux checks pass
and all 510 source inputs match. See `audit-0.7-calibration-acceptance-event.md`.
The original full scope, open reliability findings and approximately 62% estimate
remain within the active persistent goal.

## Independent calibration source archive checkpoint — 2026-10-03

The separate bounded calibration source archive now preserves accepted, withdrawn
and recovered owner history across actual file close/reopen. Decode uses an
independently supplied trusted owner and rejects loss relative to declared count,
wrong identity/order/version/payload, capacity overflow and bounded I/O failures.
Four new tests qualify this offline contract. Actual runtime record-before-apply
and motion replay's independent calibration join remain incomplete. Current
macOS/Linux full suites each pass 1,538 tests / 37 groups, zero ignored; pinned DTO
generation, architecture metadata and native Linux checks pass. All 510 source
inputs match, with exactly five protocol files changed. No new stress repetitions
were run. See `audit-0.7-calibration-source-archive.md`. Open reliability findings,
approximately 62% estimate and the complete original vision remain active.

## Owner calibration recording checkpoint — 2026-10-03

The actual World motion owner now accepts only typed independently configured
calibration transitions recorded before apply. Visual publication binding requires
matching source acceptance; exact decision-time checks reject future or retroactive
substitution. Exhaustion leaves history unchanged and produces measured recording-
degraded Stop before movement, after movement or at final assessment. Source files
from actual native owners are saved/reopened and compared against every motion
check in tests. Production replay's independent calibration join and combined
physical/World/calibration archive remain unfinished. Current macOS/Linux gates
each pass 1,543 tests / 37 groups, zero ignored; native Linux passes 16 visual Agent
and 11 vision tests. All 510 inputs match, with exactly five source files changed.
See `audit-0.7-calibration-owner-recording.md`. No additional process stress loops
were run; open reliability findings, approximately 62% engineering estimate and
the full original goal remain active.

## Independent calibration-linked replay checkpoint — 2026-10-03

The production joint replay API now checks bound visual publications and actual
motion decisions against independently validated owner calibration history, in
addition to World-source and physical outcome contracts. It rejects substitution,
unknown acceptance, late recording and removal of an actual withdrawal even with
a substituted source count. The owner now shares the recording-time availability
rule. Native saved-motion consumers use the new API; older World-only replay keeps
its documented narrower contract. A combined archive and outer runtime/generation
join remain incomplete. Current macOS/Linux gates each pass 1,546 tests / 37 groups,
zero ignored; native Linux passes 19 visual Agent and 11 vision tests. All 510
inputs match; five source files changed. See `audit-0.7-calibration-source-replay.md`.
No process stress loops were added. The full original vision, open reliability
findings and approximately 62% engineering estimate remain active.

## Three-stream visual archive checkpoint — 2026-10-03

The new bounded offline visual envelope persists physical motion, World frames and
independent calibration history in one file. Construction/decode joins exact
runtime/generation, requires distinct Episodes and a visual publication, and uses
separately configured trusted calibration owner identity. Native consumers now
save/reopen this file before production joint replay. Nested size, canonical seal,
version, epoch/identity, wrong owner, legacy input and I/O rejection tests pass.
macOS/Linux full gates each pass 1,548 tests / 37 groups, zero ignored; native Linux
passes 20 visual Agent and 11 vision tests. All 510 inputs match, with six source
files changed. See `audit-0.7-visual-episode-archive.md`. CLI/SDK consumer routing,
raw sensor retention/rerun and all remaining original scope are still incomplete.
No new process stress loops were run; open reliability findings, approximately
62% engineering estimate and full persistent goal remain active.

## Trusted SDK visual reader checkpoint — 2026-10-03

The Agent SDK reader now consumes three-stream artifacts using independently
configured expected runtime/generation and calibration owner. It rejects an
internally valid foreign archive and retains nested owner errors. Native save/
reopen consumers use it before existing independent-profile joint replay; reading
itself does not claim an outcome. macOS/Linux gates each pass 1,549 tests / 37 groups,
zero ignored; native Linux passes 21 visual Agent and 11 vision tests. All 510
inputs match, with three Agent source files changed. See
`audit-0.7-sdk-visual-reader.md`. Main CLI dependency/profile routing is proposed in
`proposal-0.7-cli-visual-archive.md`, not yet implemented or approved. The separate
host-clock proposal, remaining full scope, open reliability findings and
approximately 62% estimate remain active.

## SDK independent replay profile and preserved pressure Stop — 2026-10-03

VisualEpisodeReader now exposes production joint replay using an immutable,
independently supplied World/physical/visual profile. It rechecks external
runtime/generation/owner and preserves named nested domain failures; native saved
three-stream consumers use it. A native regression rejects a foreign already
decoded archive and changed trusted calibration profile.

The full macOS failure trace exposed local recording Stop being replaced by a
later transport-pressure Stop. A valid deterministic actual-owner regression
fails the old code with two markers. Both worker advance paths now preserve the
already active fallback and complete measured settlement. Strict runtime and
parent predicates are unchanged. A separate shutdown test now accepts a legal
interleaved heartbeat with exact correlation/increasing cycle checks, while
retaining complete causal evidence and requested drain acceptance.

Final macOS/Linux full gates each pass 1,552 tests / 37 groups, zero ignored;
Linux separately passes 22 native visual Agent and 11 vision tests plus a
47-event Verified/stationary/Clean/reaped native archive. All 510 inputs match,
eight existing source files changed; exact owned Linux container is absent.
See `audit-0.7-sdk-visual-profile.md` for original failure logs, deterministic
before/after evidence and separately recorded process repetitions. Historical
four-tail Profile captures, independent cleanup and handshake findings are not
causally closed by this repair. CLI trusted-file routing remains proposed with
no dependency change; raw retention/rerun, real camera/hardware, deployment and
other full vision scope remain open. Overall estimate stays approximately 62%
and the original persistent goal remains active.

Post-gate macOS process repetition passed all ten rounds of 39 tests (390 repeated
executions), separately counted from distinct tests. This strengthens the current
repair qualification without closing unrelated historical reliability findings.

## Independent visual trust file checkpoint — 2026-10-03

The SDK now validates and reads immutable independent configuration before episode
reading. The separate bounded 8 KiB Protobuf file preserves expected runtime/
generation/owner, complete model/resources, visual/calibration configuration,
World limits and explicit physical tolerances. It rejects absent/defaulted limits,
invalid profiles, malformed/canonical/oversized data and I/O failures without
turning bytes or an archive into authenticated trust. Native consumers save/sync/
close/reopen reviewed config before three-stream replay. See
`audit-0.7-visual-trust-file.md` for scope and source evidence.

Final macOS/Linux gates each pass 1,558 distinct tests / 37 groups, zero ignored;
Linux separately passes 24 native visual Agent and 11 vision tests, plus Verified/
stationary/Clean/reaped 47-event bootstrap archive. All 510 inputs independently
match; eight source files changed, no dependency/module boundary change. The exact
owned Linux container is absent. No new process stress runs were added. Main CLI
routing remains proposed, with configuration codec now concrete; separate host
replay dependency approval and remaining full vision scope are unchanged. Overall
engineering estimate remains approximately 62%, and the full goal stays active.

## Actual visual replay tool and final drain preservation — 2026-10-03

The existing Agent artifact example now reads an independently reviewed trust
file and actual visual episode, performs SDK joint replay, and distinguishes
Completed/Terminal from physical verification. Actual subprocess tests cover
saved native success/Stop plus invalid arguments, config-first failure, wrong
identity/profile, resealed removed source frame with substituted count and
corruption. The main CLI dependency proposal remains separate and pending.

A Linux full-suite failure exposed OS exit racing final drain-frame delivery.
An actual decoder plus one-slot test-only gate deterministically reproduces the
old inbound-2 versus expected-3 behavior. Shutdown now retains the same bounded
reader and original deadline, waiting for the valid frame; missing drain can
never turn successful OS exit into Clean protocol shutdown. No physical domain,
actuator control or timeout was relaxed. See `audit-0.7-visual-replay-entry.md`.

Final macOS/Linux gates each pass 1,561 distinct tests / 37 groups, zero ignored;
both additionally pass ten repetitions of 39 process tests. Linux separately
passes 25 native visual Agent / 11 vision tests, 26 actual successful offline
command invocations and the rejection matrix, plus 47-event Verified/stationary/
Clean/reaped bootstrap. All 510 inputs match; four existing source files changed
and the exact owned Linux container is absent. A separately exported durable
visual demo/archive trust pair replays directly without native-runtime env:
34 physical, 3 World and 1 calibration events, Completed/Verified. Source hashes
are rechecked. Remaining full scope, independent historical reliability findings,
main CLI/host proposals and approximately 62% estimate remain active.


## Fixed visual raw retention and native file rerun — 2026-10-03

The approved ONNX payload boundary now captures fixed RGB/tensor bytes, saves/
flushes caller-selected streams, and verifies exact lengths, both SHA-256 values,
preprocessing and original time before returning a retained reader. Complete
request, causal identity and reference/calibration lineage stay immutable. A new
native test writes/syncs/closes both files, drops original memory/backend, reopens
them and compares all 4,096 rerun outputs exactly; corruption and stale rerun fail.
Caller-supplied original typed metadata remains required. Episode-managed payload
association, persisted request index and user-facing rerun remain open.

Linux full qualification exposed a pre-existing cancellation test that assumed
queue acceptance meant worker-applied cancellation. The documented bounded queue
permits complete execution to win that race. The test now requires separate
strict causal/physical proof for Verified versus caller-cancelled outcomes and
rejects missing evidence, another device's success or unrelated termination.
The actual owner applied-cancellation behavioral test remains mandatory. No
production safety/physical predicate or timeout changed. Move docs now state the
same queue-acceptance boundary as gripper docs. See
`audit-0.7-visual-raw-retention.md` for original failures and final evidence.

Final macOS/Linux gates each pass 1,566 distinct tests / 37 groups / zero ignored;
Linux additionally passes 25 native visual Agent and 12 vision tests, plus native
Verified/stationary/Clean/reaped bootstrap. Both pass ten targeted cancellation
race repetitions, separately counted. All 510 independently collected input
hashes match; five existing source files changed; exact owned Linux container is
absent. No new dependency, module, crate or serialization format was introduced.
Original full vision goal stays active at approximately 62%; remaining full scope
and independent historical findings/CLI and host proposals are unchanged.


## Archived visual request and digest-file native join — 2026-10-03

The ONNX retention adapter now restores the original typed request directly from
archived visual publication metadata after independent profile validation,
preserving field order, source/version/time/TTL and all original causal identity.
It writes/syncs exclusive digest-named raw files and resolves the episode's exact
references in a selected existing directory, with time/profile checks before
file opening and full length/hash/preprocessing checks before returning a reader.
No duplicate request codec, schema, dependency or module boundary is added.

Every actual saved native visual scenario now reopens its jointly replayed
three-stream archive and raw files, restores the request, independently validates
a fresh native backend and reruns the frozen model. Complete detection/calibration/
preparation/metric projection equals the archive, including stopped tasks without
promoting them to success. A new negative test covers original reversed field
order, four profile substitutions before I/O, no overwrite, exclusive request
deadline before I/O and changed raw bytes. See
`audit-0.7-visual-archive-raw-join.md`.

Final macOS/Linux gates each pass 1,567 distinct tests / 37 groups / zero ignored.
Linux additionally passes 26 native Agent tests and 26 actual archive/raw/native
joins, 12 native vision tests and 47-event Verified/stationary/Clean/reaped
bootstrap. All 510 independent hashes match; only two existing source inputs
changed; exact owned container is absent. Capture-time journal, multi-input/output
retention/service integration, user-facing native rerun, pending CLI/host proposals,
physical devices and original full vision scope remain open. Overall estimate
stays approximately 62% and the full goal remains active.


## Complete native visual output retention — 2026-10-03

The fixed ONNX probability output now has bounded exact raw f32 serialization,
SHA-256 verification, finite/range checks and a named bit-exact rerun mismatch.
A separate bounded sealed offline Protobuf metadata object binds output digest to
exact runtime/generation/physical episode/execution and original visual publication.
Consumer validation rejects foreign identities or a publication absent from the
selected archive. Decode, integrity and a recorded digest alone grant no trust;
existing independent joint replay and actual native comparison remain mandatory.

Every existing native saved visual scenario now writes/syncs/closes/reopens both
output metadata and all 4,096 native probabilities, validates exact episode/
publication association, and compares every f32 bit with actual rerun over reopened
raw inputs before the existing complete projection comparison. Success and Stop
cases both execute. New unit/codec negatives cover finite changed pixels, signed
zero, malformed/short/oversized/corrupt/coherently invalid maps, metadata version/
canonical integrity/missing identities or fields/bounds and I/O sources. See
`audit-0.7-complete-visual-output.md`.

Final macOS/Linux gates each pass 1,572 distinct tests / 37 groups / zero ignored.
Linux additionally passes 26 native Agent tests and 26 complete-output file joins,
12 native vision tests and 47-event Verified/stationary/Clean/reaped bootstrap.
All 510 independent input hashes match; eight existing source inputs change; the
exact owned container is absent. No new dependency, module, crate or live message
is added. Complete output retention is now concrete for the fixed visual task;
capture-time input journal, production recorder integration, all-input multi-model
retention, user-facing rerun, pending CLI/host proposals and physical devices remain
open. Original full goal stays active at approximately 62% engineering coverage.


## Public SDK output capture and replay-first binding — 2026-10-03

The Agent artifact SDK now provides a preallocated 1..64-slot output metadata
recorder and immutable exact-episode output set. Record reuses core profile checks,
is allocation/I/O free, and handles identical repeats idempotently. Conflict/full
loss is latched; seal cannot claim a complete prefix. Invalid profile leaves prior
valid data intact. Seal requires every physical visual publication to have an
exact output and every retained entry to belong to selected physical evidence.

The public output reader first performs configured identity and independent
World/calibration/physical joint replay, then reads bounded output metadata and
validates exact episode/publication binding. Physical replay and raw-output digest
remain distinct; raw bytes/native rerun require their existing separate adapters.
Actual native production records metadata before control, then saves/reopens and
uses both new public hooks before full 4,096-bit-pattern native comparison. New
checks cover zero output I/O on foreign identity/owner/profile, valid foreign
metadata, nested I/O source, recorder capacity/idempotency/profile atomicity/loss,
missing/extra publication and inclusive maximum capacity. See
`audit-0.7-sdk-output-recording.md`.

Final macOS/Linux each pass 1,572 distinct tests / 37 groups / zero ignored. Linux
additionally passes 26 native Agent tests with 26 actual new SDK/recording/native
joins, 12 vision tests and 47-event Verified/stationary/Clean/reaped bootstrap.
All 510 independent hashes match; three existing Agent source files change; owned
container is absent. No dependency/module/schema/live message change is made.
Production visual worker/storage service, input journaling, all-inference retention,
user-facing rerun, pending dependency proposals and physical devices remain open.
Full original goal remains active at approximately 62% engineering coverage.

## Actual offline output metadata command — 2026-10-03

The existing Agent archive example accepts an optional explicit output metadata
file after independent configuration and World/calibration/physical joint replay.
It rejects corrupt or foreign output binding before success stdout and prints the
bound digest separately from raw-output/native-rerun scope. Each of 26 native
saved/reopened episodes invokes the actual binary, including missing/corrupt/
foreign metadata and configuration/identity/profile-before-output-open failures.
See `audit-0.7-visual-output-command.md`.

Final Mac/Linux suites each pass 1,572 distinct tests / 37 groups / zero ignored;
separate native runs prove 26 actual output command matrices on each platform.
Linux additionally passes 12 native vision tests and 47-event existing motion
bootstrap with Verified/stationary/Clean/reaped. All 510 source hashes match and
the owned container is independently absent. Two existing implementation files
change without dependencies/modules/schema/live protocol changes. The actual
visual worker integration proposal is pending architecture recognition; native
rerun CLI, camera/hardware and the full vision remain incomplete. Overall
engineering estimate stays approximately 62%; original goal remains active.

## Current-source process reliability review — 2026-10-03

On the unchanged output-command source, macOS passes 20 consecutive full rounds
of the 39-test actual supervised process suite with native ONNX enabled: 780
repeated executions, separate from distinct-test counts. A receipt preserves
all log hashes and 510 source hashes; no production/test/timeout changes are made.
See `audit-0.7-reliability-current-ledger.md` for the distinction between proven
repairs and unresolved four-tail Profile, native ProtocolFailure and pre-readiness
HandshakeTimeout observations. None is closed solely by passing repetitions.
No new Linux stress, new full Rust gate run or production visual process capability
is claimed. The complete vision goal remains active.

## Persisted original visual input-retention time — 2026-10-03

A separate bounded 512-byte offline Protobuf record now preserves the original
input-retention timestamp and complete canonical publication SHA with all four
physical episode identities. Consumers validate identity, exact publication and
preparation/request/retention/completion clock order before raw-file access. All
26 saved native episode joins export/sync/close/reopen that record and use its
historical time to restore raw input, then retain the full native output/projection
comparison. Three protocol behavior tests cover canonicality, malformed/temporal/
publication substitution, bounded input and original I/O causes. See
`audit-0.7-visual-input-capture.md`.

Final Mac/Linux each pass 1,575 distinct tests / 37 groups / zero ignored. Separate
native runs prove 26 capture/raw/native joins on each platform; Linux also passes
12 vision tests and existing 47-event Verified/stationary/Clean/reaped motion
bootstrap. All 510 hashes match; six existing inputs change; the owned container
is independently absent. No module/dependency/live control change is made.
This is accepted-publication metadata export after an episode, not durable
pre-inference/all-failure input journaling or production visual worker storage.
The full original goal and approximately 62% engineering estimate remain active.

## Public adapter for full native visual reproduction — 2026-10-03

The existing ONNX adapter now provides replay_recorded and private-field typed
reproduction evidence. It validates independently reviewed profile, exact loaded
descriptor/retained request and original capture/completion order before inference,
compares every probability bit, and recomputes complete calibrated projection.
Existing actual archive/raw consumers use this operation rather than manually
copying orchestration. All 26 cases reject unloaded/unvalidated state, wrong
profile, reordered request, one changed output pixel, early completion and changed
component area despite identical coordinates. Named nested causes remain intact.
See `audit-0.7-public-native-visual-replay.md`.

Final Mac/Linux each pass 1,575 distinct tests / 37 groups / zero ignored. Separate
native runs confirm 26 adapter matrices per platform; Linux also passes 12 vision
tests and 47-event Verified/stationary/Clean/reaped existing motion bootstrap.
All 510 hashes match; three existing inputs change without dependencies/modules/
schema/live-control changes; owned container is independently absent. This is an
adapter API, not completion of the still-pending user-facing native command,
production visual worker or real camera/hardware qualification. Complete original
goal and approximately 62% engineering estimate remain active.


## Visual process integration approval and native startup — 2026-10-03

The owner confirmed the visual architecture; the pending visual-worker integration
proposal is now authorized. Three proposed worker modules and the existing entrypoint
implement a check-only native model lifecycle on a dedicated thread. Complete absolute
paths, bounded independent configuration, role/frame/identity/CPU checks, actual artifact
and schema validation, full frozen known answer, observed startup deadline and explicit
unload precede success. Timeout/panic/disconnection cannot claim clean native teardown.
This mode creates no actuator/endpoint/capability/World publication or resource lease.

Mac/Linux each pass 1,580 tests / 37 groups / zero ignored; actual native startup succeeds
on both. Mac rejects four invalid command cases without success output. Independent
verification confirms all 514 inputs match and the sole Linux container is absent.
See audit-0.7-visual-worker-startup.md, including separately scoped excluded MuJoCo
requalification completed before these edits. No new dependency or live protocol change.

The new vision_task is a check-only lifecycle, not yet a serving inference task. Bounded
input/output retention, durable publication handoff, World owner, invocation protocol,
recording and supervised visual process composition remain required. Full original goal
stays active; engineering coverage remains approximately 62%.


## Bounded native visual task and finite unpublished journal — 2026-10-03

The actual worker model task now serves single-flight fixed-metadata requests on its
own native thread. It freezes model/roles/calibration, gates causal identity/readiness/
entry deadline/resource evidence, retains checked original input before inference,
records complete successful native output and completion, and rejects late/failed
candidates. A three-work-plus-one-reserved-failure journal never overwrites or grows.
Queued response and client-loss are distinct; cancellation cannot block on native code.
Explicit unload and bounded shutdown preserve failure rather than invent Clean.

Mac/Linux each pass 1,591 tests / 37 groups / zero ignored and separately execute all
ten native task matrices within 16 visual tests. Expired/duplicate/pre-Ready, wrong
profile, missing lease/identity, corrupt input, failed extraction, real late completion,
parked-reader cancellation and in-flight client loss have actual evidence. Independent
verification matches all 515 current source/asset/config hashes; the sole owned Linux
container is absent. Existing check mode remains non-actuating and passes on both.
See audit-0.7-bounded-visual-task.md.

The new journal is in-memory and candidates are unpublished. No durable confirmation,
resource allocation, World owner, invocation protocol or visual supervisor composition
is claimed. Native tests use explicitly configured frozen-file simulation inputs, not
physical cameras. Full original goal stays active at approximately 62% engineering
coverage; the remaining approved integration continues.


### Visual attempt persistence checkpoint (2026-10-03)

The approved worker integration now saves independent, bounded offline attempt metadata
before inference, syncs/closes original input files before native entry, and retains
complete actual output plus candidate/rejection stages before responding. New-file
exclusivity, partial-I/O failures and fixed four-slot lifetime prevent overwriting or
silent continuation. MemoryOnly, Confirmed and Failed remain explicit. Delivery rechecks
original request and source/calibration/tensor/candidate TTL after disk work; no deadline
renewal, device handle or publication authority is introduced. Queued handoff is not a
consumer receipt. Final downstream response/World/physical outcomes still need joint
recording. --vision-check remains execution=unavailable with no external visual call.

Final Mac/Linux qualification independently matches all 516 source/asset/config hashes,
with 1,598 tests / 37 groups / zero ignored each and all 15 native task/persistence
markers in 20 visual tests each. Full input preprocessing/digests and all 4,096 output
bits survive save/close/reopen; late output remains rejected. Existing native Agent26,
ONNX vision12 and supervised normal-motion proof are requalified on Linux. The exact
owned final container is independently absent. See audit-0.7-visual-attempt-persistence.md.

The original full vision and approximate 62% engineering estimate remain active. Actual
resource owner composition, finite file input invocation, World execution, full three
streams and visual supervised-process replay remain the next authorized implementation
boundary; real camera and physical qualification are not supplied by these fixtures.


### Bounded native response to World handoff (2026-10-03)

Actual worker responses now preserve original transport input, leases, capture and
native completion, instead of substituting delivery time. Production candidate
handoff performs bounded metadata-only durability, pairing, source/profile/resource
and current-time checks. A real native cross-thread consumer test records a World
visual frame and binds independently accepted calibration to the existing World
motion orchestrator while leaving authority/physical action inactive. Missing, foreign,
expired, cancelled or contradictory responses cannot form the consumer output.

Final Mac/Linux evidence: 1,599 tests / 37 groups / zero ignored each, all 16 native
handoff/recording markers within 21 visual tests, 516 identical current source inputs,
existing check mode unchanged and exact owned Linux container independently absent.
See audit-0.7-visual-world-handoff.md. Source/calibration persistence acknowledgement,
sole simulated actuator composition, external World invocation and supervised complete
visual archives remain required. The original complete goal and approximate 62%
engineering estimate remain active, with all original unfinished scope retained.


### Finite file acquisition and prepared-frame ownership (2026-10-03)

The existing ONNX input boundary now supports exact bounded RGB8 acquisition,
actual acquisition/preparation clocks, complete normalization/digests, immutable
owned image/tensor buffers and actual-time local reference checks. Four public
behavior tests cover size/I/O, configuration-before-read, clocks/calibration,
foreign references and exclusive expiry without renewal. A real worker native
composition acquires in a non-control thread, transfers the reader to the model
thread, matches independent frozen RGB/tensor hashes, and reopens original metadata
and all 4,096 output bits. No camera/device/session handle reaches control metadata.

Mac/Linux each qualify 1,604 tests / 37 groups / zero ignored and all 17 native
worker input/handoff/recording markers within 22 filtered tests. All 517 current
source inputs match; exact final Linux container is independently absent.
The original full vision remains active at approximately 62% engineering coverage.
Actual resource budgets/reservations, explicit input/World invocation entrypoints,
sole simulated actuator composition and complete three-stream supervision remain
required. See audit-0.7-visual-file-capture.md for evidence and scope.


第六视觉实施检查点（2026-10-03）：worker 已有显式 --vision-sim-file-check
单帧入口，native 验证后由模型线程读取/准备固定 RGB，保存原模板与显式
新仿真配置，真实推理后卸载并重开完整输入/输出。两端各 1,608 项测试、
518 个源指纹、26 项视觉过滤与 20 组原生/记录标记一致。详见
[有限文件入口验收](audit-0.7-visual-file-entry.md)。
这是 execution=unavailable 的输入检查：资源 owner、独占仿真动作、三流
持久化和完整监督闭环继续实施，原始愿景仍 active、整体估计约 62%。


资源生命周期检查点（2026-10-03）：已将原始租约授权期限与 native 工作
占用分离。固定三角色可在进入工作前原子保留，expiry 不回收仍占用的 slot；
模型部署协调资源默认要求显式 owner 释放。两端各 1,612 项测试、518 个源
指纹和原有 20 组视觉原生/记录标记一致。详见[资源保留验收](audit-0.7-retained-model-resources.md)。
这是有界 reservation metadata 的安全修复；独立视觉驻留预算、资源 owner、
独占仿真动作及三流进程闭环继续推进，整体仍估计约 62%，原始目标 active。


视觉驻留检查点（2026-10-03）：模型线程已接入独立固定预算和实际 CPU/
Memory 预留，60 秒授权到期后占用仍保留；卸载并销毁 backend/reader 后才
显式归还。两端各 1,616 项测试、519 个源指纹、30 项视觉过滤与 21 组原生/
记录标记一致。详见[视觉驻留验收](audit-0.7-visual-residency.md)。它是任务级声明准入与预留，
不是 RSS 限额或全进程多模型调度；独占仿真动作、资源历史、三流持久化及
完整监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉 World 启动准备检查点（2026-10-03）：已接入独占停止仿真 owner，
真实候选经完整来源帧和独立校准历史绑定，两份来源文件同步、关闭、回读
并复查原始有效期后才允许选择。双平台各 1,623 项测试、520 个源指纹、
34 项视觉过滤和 25 组原生/记录标记一致。详见[World 所有者验收](audit-0.7-visual-world-owner.md)。
它仍是 execution=unavailable 的启动准备，未发生运动；显式实体调用、
可信动作/停止与资源/三流监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉来源重建检查点（2026-10-03）：准备成功前已从重开 World 记录独立
重建原始选择，并核对校准实际记录不晚于场景发布。八类外部信任替换及
较晚记录追溯接受均拒绝。两端各 1,625 项测试、520 个一致指纹、36 项
视觉过滤和 27 组原生标记。详见[来源重建验收](audit-0.7-visual-source-reconstruction.md)。仍无视觉动作/
外部实体调用，完整目标 active、整体估计约 62%，按认可方案继续推进。


实体调用协议检查点（2026-10-03）：固定消息头更新为精确 1.40，新增
独立 kind 33 的实体 ID/有限预算请求，原始 body 严格拒绝附加坐标、
重复及非 canonical 字段。普通 worker 实际 ingress 拒绝该消息，未
排入坐标 Move。双平台各 1,630 项测试、521 个一致指纹；现有视觉
36 项过滤和 27 组原生标记保持。详见[实体调用协议验收](audit-0.7-world-invocation-protocol.md)。
视觉运行模式与调用处理尚未接通，可信动作/停止和三流监督闭环继续实施；
原始目标 active、整体估计约 62%。


本地实体提议检查点（2026-10-03）：entity-only 请求已由可信 owner 解析
原始目录选择，并经独立 World Skill/registry bridge 形成 typed intent，
保留调用身份与精确预算，拒绝 foreign entity 和超过原始来源有效期的请求。
有限文件入口已走该提议路径，仍 execution=unavailable。两平台各
1,632 项测试、521 个一致指纹、38 项视觉过滤和 29 组原生标记；详见
[实体提议验收](audit-0.7-world-entity-proposal.md)。监督者 World 事件/时钟验证与实际权限/动作/停止
仍继续实施，原始目标 active、整体估计约 62%。


本地视觉仿真执行检查点（2026-10-03）：--vision-sim-run 已实际走通
原生视觉、World 意图、独立本地权限/安全、私有仿真动作、到达/停止反馈及
三流保存重开/因果回放。每次运行使用独立代际和时钟身份；超时、冻结时钟
与外来身份不能成功，原 Check 模式保持兼容。双平台各 1,638 项测试、
522 个一致指纹、44 项视觉过滤和 33 组原生标记；详见
[本地视觉执行验收](audit-0.7-visual-local-execution.md)。它是有限本地仿真，
监督会话与外部实体调用继续实施；原始目标 active、整体工程估计约 63%。


World 监督证据基础检查点（2026-10-03）：平台独立验证器现保留全部原始
World/校准事件和 Monotonic 时间，逐周期核对选择、权限、安全、permit、
命令、实际 Stop 与最终 receipt。原子批次存储限定 4,096 条/每批 13 条，
损坏批次不提交部分前缀且锁存拒绝；本地 Run 已在成功归档前采用。
双平台各 1,640 项测试、524 个一致指纹、46 项视觉过滤和 35 组原生标记；
详见[World 证据验收](audit-0.7-world-parent-evidence.md)。实际跨进程 World 调用与监督会话仍继续实施，
原始目标 active、整体工程估计仍约 63%。


World 实体入口检查点（2026-10-03）：transport 已有独立类型化 World lane，
保留原始接收时钟和实体/有限预算，严格原始 body 解码并复用发现、单次调用、
取消、心跳和 ACK 范围检查。实际 socket 收到的实体请求已在原生视觉 owner
测试中走原始 World 意图、实际仿真 Stop 和三流回放。双平台各 1,644 项测试、
525 个一致指纹、47 项视觉过滤和 36 组原生标记；详见[实体入口验收](audit-0.7-world-ingress.md)。
生产视觉 endpoint/控制 owner 和完整 supervisor 子进程组合继续实施，本轮
不声称已完成跨进程视觉监督；原始目标 active、整体估计仍约 63%。


World 会话安全接口检查点（2026-10-03）：领域执行器已支持 heartbeat 和
watchdog（含独立来源时钟），心跳不续期实体/permit，保留 Stop 空间，精确
会话到期形成停止后的非成功终态及 World 回放。双平台最终各 1,648 项测试、
525 个一致指纹；macOS 默认并发通过，Linux 默认并发首轮有两项原生期限
拒绝，最终完整验收使用两个测试线程，生产期限不变。详见[World 会话验收](audit-0.7-world-session-watchdog.md)。
真实视觉 owner/endpoint 的会话权限与控制信号组合继续实施，完整目标 active、
整体工程估计仍约 63%。


视觉 owner 会话控制检查点（2026-10-03）：独立可信会话范围、有界心跳/取消/会话结束与 watchdog 已在实际原生视觉/私有仿真 owner 中驱动 Stop，保留运动前缀、原始错误和三流终态回放；新增15类场景。双平台使用两个测试线程，各1651项/零ignored，526个一致指纹。真实 endpoint 信号接线和父进程成功证据 profile 扩展继续实施，未声称完成跨进程视觉监督。详见[视觉会话控制验收](audit-0.7-visual-session-control.md)。完整目标active，整体工程估计仍约63%。


视觉入口信号消费检查点（2026-10-03）：新增有界 Inbox，临界命令优先，保留原始心跳时间，任一入口生产者退出即终止会话。真实 socket 七类场景已驱动原生视觉/私有仿真运动后的实际 Stop 和三流终态回放；到期事件明确核对。双平台最终各1654项/零ignored、526个一致指纹，测试并发为2。测试接受状态来自可信组合，生产视觉入口与完整握手/子进程监督继续实施，详见[视觉入口消费验收](audit-0.7-visual-live-ingress.md)。完整目标active，整体工程估计仍约63%。


可启动视觉会话入口检查点（2026-10-03）：--vision-sim-session 已真实启动 worker 子进程，完成Hello、原生退休/持久来源后的发现、权限入场后的实体接受和会话停止归档。七类子进程场景与接受消息投递失败通过，终态由独立SDK executable重开回放并确认进程回收。双平台各1657项/零ignored、527个一致指纹，测试并发为2。短初始lease/heartbeat的成功证据profile、流式ACK与完整视觉supervisor仍未完成；未绕过现有成功验证器。详见[视觉会话入口验收](audit-0.7-visual-session-endpoint.md)。完整目标active，整体工程估计仍约63%。


World 会话成功检查点（2026-10-03）：独立启动授权/短初始租约/原始心跳证据 profile 已实现，真实视觉子进程持续心跳后实际到达、停止、成功归档退出，独立 SDK 重开确认 Completed / Verified。停止后入口线程在有界消费者释放前回收，控制不等待归档或通信。双平台各1659项/零ignored、528个一致指纹、45组原生标记，测试并发为2；流式父端 ACK 与完整视觉supervisor继续实施。详见[World 会话成功验收](audit-0.7-world-session-evidence.md)。完整目标active，整体工程估计仍约63%。


World 会话原子回执检查点（2026-10-03）：接收端新增最后一批与完整成功回执的原子验证/提交，失败不提交批内前缀、不返回 ACK 序号并永久拒绝重试；真实 socket 上完整原始历史逐批传输，最后回执通过后才发送精确 ACK。双平台各1661项/零ignored、528个一致指纹、47组原生标记，测试并发为2。控制时间为明确注入的原生fixture；production视觉批次发送、WorkerSession与完整视觉supervisor仍待接线。详见[World 原子回执验收](audit-0.7-world-session-receipt.md)。完整目标active，整体估计仍约63%。


视觉停止后入口检查点（2026-10-03）：正常成功路径在实际Stop之后发布受限内部停止状态，归档期间保留入口读端；状态应用后合法心跳不再续租或写控制队列，ACK路由保持可用，控制接收端直到入口线程回收后才释放。两项socket事务与真实视觉子进程回归通过；双平台各1663项/零ignored、528个一致指纹、47组原生标记，测试并发为2。内部确认不代表父端ACK；实际批次发送与完整视觉supervisor仍需接线。详见[视觉停止后入口验收](audit-0.7-visual-control-settlement.md)。完整目标active，整体估计仍约63%。


实际视觉流式交付检查点（2026-10-03）：显式 --vision-sim-session-stream 在实际Stop和归档校验之后发送全部原始World/物理事件，一次最多13项未确认，最后回执也须精确ACK；整个交付过程使用一个5秒截止时间，心跳和迟到ACK不能续期。真实子进程十二例含成功、缺失/错误/迟到确认，通信失败仍保留已停止完整归档，独立SDK回放通过。双平台各1663项/零ignored、529个一致指纹、48组原生标记，测试并发为2。父端当前仅验证批次保留，WorkerSession独立证据校验与完整视觉监督继续实施。详见[实际视觉流式交付验收](audit-0.7-visual-stream-delivery.md)。完整目标active，整体估计仍约63%。


World 父端绑定接收层检查点（2026-10-03）：固定独立启动预期，逐批复核runtime/generation/correlation及证据帧顺序，最后回执经完整profile原子校验后才返回ACK序号；任何拒绝保留原前缀并锁定失败。真实socket完整成功与外来身份/重放/损坏最终回执等拒绝场景通过。双平台各1665项/零ignored、530个一致指纹、51组原生标记，测试并发为2。production WorkerSession独立启动来源与实际World monitor继续实施，实际stream父端仍为retained_only。详见[World 父端绑定接收层验收](audit-0.7-world-bound-receiver.md)。完整目标active，整体估计仍约63%。


World 独立父端来源准备检查点（2026-10-03）：新增完整initial visual frame/calibration准备校验及按原始启动模板核对新generation、handshake clock、精确calibration变换的接口；真实视觉子进程测试父端在实体调用前已接入，既有独立成功/原子回执fixture改用来源构造。合法checksum/standalone结构下的来源替换、迟到记录、调用身份混用及模板策略替换均拒绝。双平台各1667项/零ignored、531个一致指纹、54组原生标记，测试并发为2。production WorkerSession调用/授权/初始lease时刻与完整视觉监督继续实施，实际stream物理父端仍retained_only。详见[World 独立父端来源准备验收](audit-0.7-world-source-preparation.md)。完整目标active，整体估计仍约63%。


World 入场前准备与实际父端完整回执检查点（2026-10-03）：生产stream child在入场前持久原始proposal/grant/lease并重开核对，I/O后按实际clock入场且原期限不顺延；真实子进程测试父端按独立template/source/call绑定，最终完整profile通过后才ACK，parent_profile已为independent_prepared。双平台各1671项/零ignored、534个一致指纹、56组原生标记；macOS并发2、最终Linux并发1。首次Linux并行旧场景超时及single-thread日志harness误判已保留，修正后完整复验通过，不宣称并发负载资格。production WorkerSession World monitor及完整视觉监督继续实施。详见[World 入场前准备验收](audit-0.7-world-pre-admission.md)。完整目标active，整体估计仍约63%。


生产视觉WorkerSession检查点（2026-10-03）：显式Supervisor启动经独立template/World/calibration准备屏障，普通会话与视觉实体调用互斥；生产monitor绑定原始入场前proposal/grant/lease，主动scoped heartbeat，原始最终profile原子验证后才ACK，成功完整drain/reap。真实五例覆盖成功、取消error与stationary terminal归档、已有文件、模型失败、peer template替换拒绝。双平台各1672项/零ignored、536个一致指纹、57组原生标记；macOS并发2、Linux并发1。非成功terminal流式证据、公开Agent/CLI与完整视觉supervisor入口继续实施。详见[生产视觉WorkerSession验收](audit-0.7-visual-worker-session.md)。完整目标active，整体估计仍约63%。


World终止profile检查点（2026-10-04）：独立cause、完整原World/admission/heartbeat/运动历史、reserved Stop命令/ACK/静止反馈与原Terminal回执严格校验；最终13项批次原子提交，缺失/外来/mixed/gap或失败不提交前缀、不返回ACK结果且poisoned retry。真实native来源+实际simulation owner五例扩展覆盖caller/session/shutdown/watchdog/renewal；决策clock明确注入，terminal transport尚未接线。双平台各1672项/零ignored、537个一致指纹、58原生标记；macOS并发2、Linux并发1。完整非成功流式交付、adopted/partial Stop、deadline/fallback失败及公开入口继续实施。详见[World终止证据验收](audit-0.7-world-terminal-profile.md)。完整目标active，整体估计仍约63%。


World终止接收层检查点（2026-10-04）：冻结独立scope/correlation/cause，复用身份、帧顺序与失败锁定保护；真实socket传输原生来源+实际仿真owner的五类完整停止记录，最终完整profile原子验证后才精确ACK。六类最终损坏、外来header与reader重建/重放均拒绝，保留原前缀且不发最终ACK。控制clock明确注入，生产终止sender/monitor仍未接线。双平台各1672项/37组、零ignored、537个一致指纹、59原生标记；macOS并发2、Linux并发1。完整目标active，整体工程估计仍约63%。详见[World终止接收验收](audit-0.7-world-terminal-receiver.md)。


实际视觉终止交付检查点（2026-10-04）：worker在完整证明Stop并保存/重开三流后发送原始终止事件，最多13项单飞，独立scope/cause父端最终严格验证后才精确ACK。实际子进程新增取消/关闭/watchdog完整交付及缺失/外来/迟到ACK拒绝，均保持stationary归档、独立SDK Terminal回放与非成功退出；5秒交付不被心跳续期。旧生产monitor仍拒绝最终终止结果，但准确保留任何实际prefix（可为空），不伪造完成。双平台各1672项/37组、零ignored、537一致指纹、61原生标记；macOS并发2、Linux并发1。首次专项非空prefix假设失败已保存，修正真实时序断言后完整复验通过；根因未宣称确定。生产terminal monitor及完整公开入口继续实施。完整目标active，整体工程估计仍约63%。详见[实际视觉终止交付验收](audit-0.7-visual-terminal-delivery.md)。


生产视觉终止监督检查点（2026-10-04）：生产World会话接收完整成功/终止结果，按实际已发出的可信取消/关闭请求冻结独立策略；原完整profile最终原子通过后才ACK。旧成功API对终止返回带完整原receipt/events的Typed Terminated error，实际退出仍为非成功。停止后迟到合法控制不会复活控制或重写实际成功；新增原dispatch/ACK之后、Observed之前取消的真实owner profile，必须有完整reserved Stop与静止反馈。首次回归与重复shutdown失败日志保留；确定性旧profile缺口已复现修复，不冒称已解释所有历史偶发失败。最终双平台各1673项/37组、零ignored，537一致指纹、67原生Worker测试/65行为标记；macOS并发2、Linux并发1，完整复验和独立验证器通过、专属容器已移除。adopted Stop/其他fallback、公开入口与长期愿景继续实施，整体工程估计仍约63%。详见[生产视觉终止监督验收](audit-0.7-visual-terminal-monitor.md)。


视觉普通停止接纳检查点（2026-10-04）：完整独立终止profile支持取消在原Stop ACK之后、真实反馈之前/之后到达；保留原World checks、原action、许可与反馈，不重复下发或消耗许可，结果仍为非成功。新增两例真实有界Inbox/原生来源/仿真owner与原socket原子ACK验证。收尾发现取消后记录的反馈仍须证明实际采样晚于取消；旧检查误收的确定性失败已保存，补齐时间关系后重新做完整双平台资格。最终两端各1673项/37组、零ignored，537一致指纹、67原生Worker测试/66行为标记；macOS并发2、Linux并发1。独立验证器通过、容器移除、源码仅变更两个既有文件。AlreadyStopping/其他failure、公开入口与完整愿景继续实施，工程总体估计仍约63%。详见[视觉停止接纳验收](audit-0.7-visual-adopted-stop.md)。


视觉普通停止期间watchdog检查点（2026-10-04）：独立终止profile支持原普通Stop ACK后、实际反馈后两个边界发生的原exclusive lease到期。严格保留原ordinary Stop与运行时独立reserved Stop、各自许可消耗/原目标/真实反馈和原SessionEnded终止；不删除或改写实际历史。真实有界Inbox/原生来源/仿真owner两例、socket原子ACK与四策略矩阵通过，原Stop目标/反馈替换与reserved Stop四类替换拒绝。旧Shape误拒绝稳定复现，修复后完整双平台资格与独立验证器通过：各1673项/37组、零ignored，537一致指纹、67原生Worker测试/67行为标记。macOS并发2、Linux并发1，专属容器及测试进程已回收，只变更两个既有源文件。AlreadyStopping/其他failure、完整公开入口与长期愿景继续推进，总体工程估计仍约63%。详见[视觉停止期间watchdog验收](audit-0.7-visual-watchdog-stop.md)。


### 第四十九检查点：受控模型进度联合记录

受控归一化模型 fixture 的八次原调用、实际进度查询、完整 v2 Context、新 State、三个仿真动作及最终原目标已通过独立联合重放；export-only 进度模式不提示禁用读取。七阶段全部通过：2,252 tests / 58 groups，零失败/ignored，13 crate 架构通过。没有真实 provider 新进度调用，不代表自主决策、硬件或完整愿景验收。详见 [联合审计](audit-0.11-model-task-progress-joint.md)。


### 第五十检查点：来源关联的模型 Memory 去重

v4 窗口仅将与后续完整 Context 中原 query digest/全部 record 精确匹配的重复 Memory records 改为原 journal/source 引用；普通 assistant text 与所有查询事实保留，含文字 ToolCall 的已消费 State 退休仍满足原来源约束。旧 v1/v2/v3 精确重放兼容，重封引用攻击拒绝。2,257 tests / 58 groups、七阶段和 13 crate 架构通过。两次真实 DeepSeek 新进度读取已关联，但实际后续输入分别 9,791/8,485 超过原 8,000，提案拒绝，原目标均未完成；不得称完整真实进度验收通过。见 [容量审计](audit-0.11-model-task-progress-window.md)。


### 第五十一检查点：真实进度闭环与有来源 Context 窗口

完整标量共享 v3 保持全部字段和原 World 字节；窗口 v5 在完整 Context 先交付、随后原 fresh State 满足关联后，以原 journal 引用替代重复 packet，同时保留完整 Memory/guide。旧 v1/v2/v3/v4 窗口与旧 Context 规则继续兼容。2,263 tests / 58 groups、七阶段及 13 crate 架构通过。真实 DeepSeek 八次原调用、80,000 reservation、39,408 reported tokens、最高 input 7,593≤8,000，三个仿真动作与原目标完成，完整独立模型/Memory/Context/planning/physical 重放通过。旧容量失败记录保留，未消费 State 的严格 planning 拒绝不被弱化。完整愿景及硬件/Knowledge/学习创造仍未完成。见 [真实闭环审计](audit-0.11-context-scalar-sharing.md)。


### 第五十二检查点：有来源的 Knowledge 声明与纠错

已接通历史 Preference/Scene 声明、完整原 Task 来源、有界八修订 archive、可信发布、跨任务查询、完整旧前缀纠错和持久墓碑。模型总结保持 UnverifiedSummary；操作者 RecordedFact 仅证明录制陈述，不是场景物理事实。原创建/retention 不刷新，first/current 来源每次复查；纠错撤回旧 Context，删除后同 ID 不复活。固定七阶段、2,269 tests / 58 groups、13 crate 架构及 14 个独立核验脚本通过，773 编译输入、21 既有文件变化/七普通文件新增，无 crate/依赖边/live schema 变化。128 个原文件的独立核验覆盖六查询、两 Context、缺失/不安全权限与恢复；均为合成陈述和实际进程测试，无新 API/运动。旧真实 DeepSeek 名义仿真任务本轮只读重放通过，不代表 Knowledge 真实模型验收。真实模型读后决策、生命周期/GC、学习、实机与完整愿景仍未完成。见 [Knowledge 审计](audit-0.11-knowledge-memory.md)。


### 第五十三检查点：真实模型使用 Knowledge 与旧场景冲突

两个真实 DeepSeek 任务跨任务读取合成 Preference/Scene 来源与完整 Context。偏好任务按知识选择 5→4→home，八次调用/80k reservation/最高 input 6,331；旧场景任务依当前 Task 和新 State 执行 4→5→home，十次调用/100k reservation/最高 input 6,773，两次额外状态查询提案准确拒绝且收费保留。两原目标、六动作和完整模型/Memory/Context/planning/physical 独立重放通过；六类缺失/替换/错误 scope 检查拒绝。知识正文和证据不被自动写成当前事实；合成声明不是真实用户偏好或模型产出的知识。本轮 18 次真实模型 API、一次 catalog；无 Rust 变更，773 编译输入及三个二进制与第五十二检查点资格一致，复用其七阶段/2,269 tests/13 crate 验收。不是 GPT、硬件、自动知识更新或学习创造验收；完整愿景仍 active。见 [真实 Knowledge 模型审计](audit-0.11-knowledge-real-model.md)。


### 第五十四检查点：显式原子到期正文清除

MemoryIndex/可信 Worker 管理入口补齐过期正文持久清除：最多 256 条全批预检，缺时间/非 civil/异 epoch/回拨或 revision 溢出均无部分修改；准确保留未过期记录、旧墓碑、原创建与 retention。expected generation、单写者和原子发布继续生效，零过期不重写；身份名额不释放，原来源与历史查询保持。实际五秒保留期内交付的已纠错 Knowledge，到期后形成墓碑 revision 3、撤回旧 Context、空查询且同 ID 不复活。固定七阶段、2,275 tests / 58 groups、13 crate 架构及 16 独立脚本通过；775 编译输入、七既有文件修改/两个普通文件新增，94 原文件独立核验与三个零动作 Worker 重放通过。两个既有真实 Knowledge 任务的原模型/Memory/Context/planning/physical 及六项拒绝用本轮构建重放通过，原字节和预算不变；本轮零新 API。来源 GC、长期身份容量、学习与实机仍未完成，完整愿景 active。见 [到期清除审计](audit-0.11-memory-expiration.md)。


### 第五十五检查点：有界 Knowledge 来源回收

显式可信入口仅回收原 retention 已过、对应更高 revision 墓碑、无任何当前引用的 canonical Knowledge 来源，每次一份；完整预检、私有单链接/原文件身份/SHA、原 scope/时钟、expected generation 和 sole-writer 保持。固定持久 intent 先于 unlink，残留 intent 或 archive pending 拒绝重试；不改 Memory archive、Task/World/物理格式或身份墓碑。六项实际进程测试及真实子进程 Intent helper kill/reap 验证通过。第二轮七阶段、2,282 tests / 58 groups、13 crate 架构与 17 独立脚本通过；777 编译输入、七既有文件修改/两个普通文件新增，73 原文件证明两份来源准确回收、原 history 可重放、无复活。首次既有视觉 fixture 原生发布 WorldCandidate(Deadline) 失败完整留存，同源码/限制三次单项复核和第二轮全仓通过，根因未确认。既有真实 Knowledge/进度模型、原查询/物理及失败记录均以当前构建复核，零新 API。本次不是通用来源 GC、长期身份容量、自动崩溃恢复、学习或实机验收，完整愿景仍 active。见 [来源回收审计](audit-0.11-knowledge-source-collection.md)。


### 第五十六检查点：失败学习试演的原始物理 Episode

已认可 0.9 的持续学习路径补齐已启动、无 loss 且可终止失败 Episode 的 exclusive 持久保存、冷重开与完整 causal replay。失败 summary 保存原 task/body/reference/candidate、compiled source/version/time/frame、实际失败设备观察与原预算；父任务时间前进到实际停止时间，不退款或刷新期限。归档异常直接 Stopped/禁止重试；后续新候选成功不改写旧失败。最终七阶段、2,284 tests / 58 groups、13 crate 架构与 18 独立脚本通过；779 编译输入，五既有文件修改/两个普通文件新增。18 原文件、一个 Terminal/PolicyDeadlineExceeded 及六个后续 Completed Episode 独立重开；截断拒绝，原 SHA 不变。反馈测试副本的一个坐标有 1 ULP JSON 舍入，明确区分于精确原物理/保存 JSON，不扩张原数据容限。首份检查因修正两项旧取消测试的错误链读取而主动中止，其日志保留，最终重新完整资格。旧真实模型/查询/物理及失败记录以本轮构建复核，零新 API。部分失败停顿样本、完整学习模型日志、跨任务失败经验迁移、视频及实机仍未完成，完整愿景 active。见 [失败试演审计](audit-0.9-failed-learning-episodes.md)。


### 第五十七检查点：学习任务原始模型记录

学习入口支持显式 --record-directory，原任务/session、独立 recorder clock、原 250k/24 轮累计限制保留；新 bounded-learning-v1 配置不放宽旧导航 100k 限制，六类学习工具封闭。--learning-model-replay 只读核对封闭原归一化模型/反馈历史，不证明物理结果或任务成功。最终第二轮七阶段、2,289 tests / 58 groups、13 crate 架构与 19 独立脚本通过；782 编译输入，八既有文件修改/三个普通文件新增。122 份受控原记录公开重读 24 次/240k reservation，五项缺失/错配/篡改副本拒绝；旧真实模型及物理证据用当前构建复核，零新 API。首次既有 Memory 容量测试失败留存，同源码/限制三次单项及第二轮全仓通过，根因未确认。真实学习记录任务、学习模型/物理联合核验、跨任务经验、视频和实机仍未完成，完整愿景 active。见 [学习模型记录审计](audit-0.9-learning-model-records.md)。


### 第五十八检查点：真实失败学习模型/物理联合核验

新增两个真实 DeepSeek 学习任务，26 次模型调用、两次 catalog，均未完成；候选时序拒绝与三次实际失败试演、九份原 Episode（六 Completed/三 Terminal）完整留存。新增现有 tools 内只读核验器连接外部明确选择的 task/model Root/Close、原参考/candidate/反馈、二进制目标/观测/停止与公共 typed replay；十类缺失、替换、篡改、链接/容量副本拒绝。末尾两个未交付反馈提案 outcome=unavailable，不以 accepted 冒称动作或成功；完整成功学习联合重放仍未完成。反馈的两项一个 ULP 归一化差异与精确原物理值分开记录。无 Rust 变更，782 编译输入及三个二进制与第五十七检查点最终资格一致，复用其七阶段/2,289 tests/58 groups/13 crate 结果。发现 retry_allowed 未纳入候选/试演剩余额度，下一步修正有限恢复及耗尽终止。不是正式舞蹈成功、跨任务经验、视频或实机验收，完整愿景 active。见 [真实学习失败审计](audit-0.9-real-learning-failure-joint.md)。


### 第五十九检查点：原预算继续资格与真实反馈修正完成

修正第五十八检查点暴露的耗尽候选仍允许重试：必要原候选/试演/运动/模型额度及原期限不足时在已停稳/归档后 Stopped，不扣未来费用、不退款或延长。最后已通过试演的正式执行不重复要求候选或试演额度；schema 反馈携带原 Worker terminal status。七阶段、2,296 tests/58 groups、13 crate 与 21 独立脚本通过；784 编译输入、三既有文件修改/两个普通文件新增。原两份真实失败记录及未知末尾提案完整保留。新增真实 DeepSeek 任务经两次实际失败反馈修正，在第三次试演通过后正式完成，9 次模型 API/1 catalog/90k reservation/10 个 Episode，完整封闭九轮反馈；成功试演/正式执行各 554 份采样、原时序/lineage、回 home 和停稳独立核对，六项采样故障拒绝。此样本证明最后试演仍可正式完成，不冒称新增真实耗尽关闭样本或通用正式重放接口资格。不是视频、跨任务经验、训练或实机验收，完整愿景 active。见 [原预算继续资格审计](audit-0.9-learning-continuation.md)。


### 第六十检查点：已停稳失败经验来源

显式非控制投影复核原 Episode 的完整关联/因果、失败或中断、停止 action/ACK/设备、实际精确停稳与重新计算的 fallback 验证，生成带 stopped-motion-v1 标签的历史失败。保留原目标/帧、技能/device、条件、source/time，旧普通和 World 格式不自动升级；不生成 world_selection、当前状态、任务成功或执行权。来自第五十九检查点实际失败 cue 的原字节用于冷 MemoryArchive 重开、独立测试任务 B 查询、body 不符排除、revision 删除和冷墓碑不复活。七阶段、2,301 tests/60 groups、13 crate、22 独立脚本通过；788 编译输入、三个既有文件修改/四份普通文件新增，四份核验二进制 SHA 保持。公共只读入口与九项来源/参数拒绝、原目标/观察 IEEE 比特和零速度独立核对；本轮零 API/零重放执行。任务 B、robot/retention 是接口 fixture，未接通学习模型或生产来源注册，尚非 L3 迁移验收；完整学习来源/模型路由、视频、训练及实机仍未完成，完整愿景 active。见 [停稳经验审计](audit-0.9-stopped-experience-source.md)。

### 第六十一检查点：已停稳失败持久注册与实际查询

已有 Worker 普通来源模块接入停止失败三文件注册、原子仓库发布和每次来源重查；实际任务 B 查询原 task A 历史失败，来源缺失/损坏/格式冲突撤回，删除冷重开不复活。源时间/身份保留，不授予当前执行权；固定 local Sim commissioning 不构成生产者认证。学习模型记忆路由、完整候选/参考来源束和真实跨任务迁移仍未完成，完整愿景 active。见 [第六十一检查点审计](audit-0.9-registered-stopped-experience.md)。

第六十一检查点最终资格：七阶段、2,306 tests/60 groups、13 crate 架构和 23 独立核验通过；完整愿景仍 active。首次旧快照测试中止及独立脚本 epoch 表示错误记录保留，最终源码与档案核验通过。

### 第六十二检查点：原学习任务历史查询

学习 Worker 的实际 dance goal 可读取既有注册来源，共用原查询预算并保留原 task/session/时钟/完整 limits。非阻塞轮询来源 IO，超时名额直到实际完成才回收；取消不等待。来源缺损/删除后撤回，Disabled/Unavailable 不当作健康空结果；结果准备与模型交付明确分开。当前仍无学习模型 Memory 工具与闭合交付核验，完整愿景 active。见 [第六十二检查点](audit-0.9-learning-worker-memory.md)。

第六十二检查点最终资格：七阶段、2,313 tests/60 groups、13 crate 架构、24 独立核验全部通过。旧快照检查中止日志保留，最终 22 份新查询档案与源码/四个二进制摘要核对一致；模型记忆工具路由和完整愿景仍未完成。

### 第六十三检查点：学习模型只读 Memory 与后续请求证据

已有模型边界/录制器与 Supervisor 接入显式学习 Memory 类及严格回执投影，原预算/工具权限不升级；实际 Worker+受控 normalized 模型记录证明已确认反馈进入下一已接受请求。独立实际前缀只有已保存/commit，无下一请求，消费校验拒绝；公开只读重放选择原 goal/scope/replies，不启动模型或动作。尚无新真实 provider、完整学习 context bundle、迁移或实机验收，完整愿景 active。见 [学习模型路由审计](audit-0.9-learning-memory-model-route.md)。

第六十三检查点最终资格：七阶段、2,322 tests/60 groups、13 crate 架构与 25 独立核验通过；完整 28 文件与前缀 23 文件独立重开，公开联合入口接受完整/拒绝前缀，原 Source 与四二进制 SHA 保持。无新 API/检索/注册查询运动，真实模型学习及完整愿景仍未完成。

### 第六十四检查点：生产学习 Memory 原响应

补齐生产流程中 Worker 完整 reply 的持久来源，使实际收费/status 与既有 sealed receipt、model feedback/下一请求可独立关联；保存失败不输出无档案反馈，停止/原预算不变。受控 exact-wire 和碰撞行为验证，真实 provider 学习样本继续独立验收。完整愿景 active。见 [第六十四检查点](audit-0.9-learning-memory-original-wire.md)。

最终七阶段、2,323 tests/60 groups、13 crate 架构及 26 独立核验通过；真实 DeepSeek 下一已接受响应对旧失败的消费关联另行核验通过。该真实任务三个候选被拒绝、没有 trial/motion，随后实际输入 8,215 tokens 超过原 8,000 上限，失败完整保留。历史读取已验收，记忆引导动作成功、迁移、视频、训练及实机仍未验收；紧凑反馈及候选时序改进继续推进，禁止篡改 v1 历史或提高原预算。

### 第六十五检查点：紧凑历史投影与时序下界

使用明确 v2 记录根省去模型历史中的重复编码，完整原始 source wire 与其解码历史/元数据/SHA 均保留，v1 确定性重放不变。被拒候选得到当前配置身体的每段平移/转向必要下界及前段 hold 占用，仍须原静态检查和实际 trial/formal。固定资格和真实结果另见 [第六十五检查点](audit-0.9-learning-memory-compact.md)。完整愿景 active，不以受控测试替代迁移或实机验收。

最终七阶段、2,327 tests/60 groups、13 crate 架构及 28 独立核验通过；实际 Worker 的受控历史投影减少 57.1%。新真实 DeepSeek 任务输入最高 6,707/8,000，历史与时序反馈实际消费关联通过，但第四候选隔离试验末段失败、原候选额度耗尽而停止；三份 Episode 完整重放，无正式执行。未声明学习任务成功、泛化、视频/训练或实机完成；原失败和全部原预算保留，继续推进完整学习上下文与策略收敛语义。

### 第六十六检查点：原执行策略配置与模型上下文

现有 Worker 共用原比例策略参数构造与描述，提供近目标减速和实际 Stop 阈值；原任务记录配置并固定完整 SHA。每次身体查询保留原收费、重查来源并在输出前保存完整 wire，源替换和碰撞拒绝交付。完整学习上下文来源束继续实施，静态策略说明不等于当前观察、学习成功或执行权。最终资格见 [第六十六检查点](audit-0.9-learning-execution-context.md)，完整愿景 active。

最终七阶段、2,330 tests/60 groups、13 crate 架构与 31 独立核验通过。真实策略配置及原源 SHA 进入模型下一已接受请求，实际输入最高 7,551/8,000；但第四候选隔离试验第二段失败，原候选额度停止，两个 Episode 独立关联、无正式执行。末次 trial 反馈无后续模型消费，未声明规划可靠、学习成功或迁移；继续接通完整学习上下文和新失败的经验来源闭环，完整愿景 active。

### 第六十七检查点：学习上下文领域类型与历史档案

新增原学习任务的类型化 Context 及独立版本历史档案，绑定完整 scope/额度/观测与来源角色，不以导航任务替代。失败/取消/未知不改写成功，重开不续期状态或恢复执行权；只读入口要求独立 scope。当前验证只覆盖数据契约/闭合表示，不能冒充真实源读取、模型交付或物理结果。活跃学习 Context 来源束与经验闭环继续实施，完整愿景 active。见 [第六十七检查点](audit-0.9-learning-context-contract.md)。


第六十七检查点最终七阶段、2,342 tests/60 groups、13 crate 架构与 32 独立核验通过，前两轮资格失败与原证据保留。新档案原样历史重开，27 项公共负向变体拒绝；测试层修正超时交付假设，生产期限不变。领域/表示层完成，不等于真实学习来源束、模型交付或跨任务学习完成，完整愿景 active。


### 第六十八检查点：实际学习 Worker 上下文

只读 v3 查询组装原 scope/额度/实际观测与 owner 固定的参考、候选和复合试验来源；独立普通 IO 核对完整原字节与原物理子档案，超时/变更明确拒绝，Stop 不等待扫描。历史 Memory 回执不是当前仓库状态；新模型 profile/tool 消费绑定和 aggregate 经验来源仍待连接，完整愿景 active。详见 [实际 Worker 上下文审计](audit-0.9-learning-context-worker.md)。


第六十八检查点验收补记：`tmp/learning-context-worker-qualification-2026-10-18-r11/` 七阶段通过，2,359 tests/60 groups、13 crate 架构、33 组独立核验通过。验收范围为实际学习 Worker 的有限来源组装、原 UTF-8 材料、查询收费和公开历史回放；模型消费完整 Context、aggregate 经验、训练、视频、硬件与完整愿景仍未完成。历史视觉提前 EOF 根因仍未确认。


### 学习 Context 的纯模型投影层

第五轮固定源码七阶段、2,363 tests/60 groups、13 crate 架构与 34 组独立复核通过，限定范围为公开纯校验/完整投影 API。9 份实际 Worker 原回复及 29 项负向输入、完整来源字节/摘要、原观测和历史 Memory 均已核对；原件不变。模型工具注册、下一次模型请求及接受响应关联、真实学习 Context 消费仍未完成。历次失败、测试窗口的明确变更和验收范围见 [投影层审计](audit-0.9-learning-context-model-projection.md)。


学习 Context 后续模型配置已实现明确 profile、原声明解析和闭合消费关联，两个实际 Worker 场景的受控 normalized 模型输入关联通过，Memory compact-v2 独立范围保持。完整资格首轮未通过：六项前置检查及架构通过，测试 2,235 通过/1 失败后停止；旧进度发布正向测试的四次原收费读取均交付过期。104 份原文件及公开拒绝关联已保留，未改期限、额度或跳过断言。组件通过不代表全量或真实供应商验收；Supervisor 驱动、拒绝投影、长任务窗口和经验聚合未完成。详见 [后续 Context 组件与全量失败审计](audit-0.9-learning-context-model-projection.md)。


相同编译输入的第二轮完整资格仍未通过：六项前置检查和架构通过，52 组中 1,875 项通过、1 项旧 Supervisor 进度用例在三次动作结果断言后等待退出耗尽原 35 秒观察窗。105 份原文件保留，公开接口确认原 180 秒任务声明、29.220478500 秒关闭记录及三个子记录，但不证明进程退出或物理结果。首轮失败用例在恢复原四份资格二进制并保持源码/额度/期限后定向通过；不覆盖任一完整失败，不确认延迟根因。未扩大期限或跳过断言，35 组独立全量复核仍未运行通过；详见模型投影审计。


### 学习 Context 受控模型消费与档案校验性能验收

第三轮固定源码七阶段、2,372 tests/61 groups、13 crate 架构和 36 组独立核验通过。初始 Context→下一次接受、Memory→Context→下一次接受两份实际 Worker 资料公开重开通过；原 24 次/250k 模型额度和 8k 单次输入限制保持。档案查重和时间前缀不再逐事件重扫，冷 Context 持久化核对完整原编码，外部严格解码、原 100ms 查询、35s 测试观察窗及控制额度不改。前两轮失败与三组诊断现场 501 份文件保留，不覆盖历史失败或确认更早视觉 EOF 根因。验收仍限本机受控 normalized 模型；Supervisor 学习 Context 入口、拒绝投影、长任务整理、试验后完整模型接受、真实供应商、聚合学习和硬件继续实施。详见 [受控消费及性能审计](audit-0.9-learning-context-model-projection.md)。


### Supervisor 学习 Context 与有界 v2 模型历史

显式 Supervisor Context 驱动、明确拒绝投影及完整来源包含关系下的历史整理已通过本机固定源码七阶段：2,385 tests/61 groups、零失败/ignored、13 crate 架构和 37 组独立核验。实际 Worker 隔离试验后的完整原历史超过旧 64 KiB，下一次模型输入仍在原 8k 内；三段原仿真 Episode 及 SourceUnavailable→下一次受控模型输入分别重放。旧根不能自动升级，来源/期限/额度失败仍停止。首轮旧 Supervisor 超时 93 份、次轮旧 Worker 超时 102 份、采样失败 103 份现场保留；现有 SHA-256 依赖仅调整调试优化，保留断言、原校验、期限和次数，没有新依赖边。真实供应商完整 Context 任务、v2 Memory/试验后组合、经验聚合、训练、视频和硬件仍未验收，完整愿景保持未完成。详见 [本阶段完整审计](audit-0.9-learning-context-model-projection.md)。


真实 Supervisor→DeepSeek 首次 Context 运行已独立复核：6 次/60k 原调用，两份原 Context 进入下一次真实请求及接受响应；最高估计/报告输入为 4,289/5,536。原任务在第六次全局未知工具名处严格失败，候选、试验和正式执行均为零，完整记录保留。此为真实输入与拒绝证据，不是自主学习任务完成；下一步为显式版本的非执行错误恢复。见 [实际运行审计](audit-0.9-learning-context-model-projection.md)。


### 显式 v3 未知提案的非执行纠正

新增额外启用标记 --learning-proposal-recovery，旧 Context 标记及 v2 Root 保持严格未知名称拒绝。新版本只把有界未知名称作为非执行拒绝反馈，给出唯一当前工具/schema；原两次纠正机会、模型/候选/查询额度和期限不变，不映射别名或增加执行权限。实际 Worker 的受控三次/30k 模型、两次查询、零候选/试验/运动历史公开重放通过；原真实 v2 六次调用的失败继续保留。七阶段、2,391 tests/61 groups、13 crate 和 39 组独立核验通过，无新依赖/编译配置/控制路径变化；真实 v3 完整任务及余下愿景仍待独立验收。详见 [v3 纠正审计](audit-0.9-learning-context-model-projection.md)。


真实 v3 Flash 已触发拒绝/继续分支：8 次/80k 原调用、三份 Context 的真实后续输入关联通过。两次错误纠正后，第八次候选中的 heading_milliradians 900/-1100/1000 超出原 [-500,500]；第三次 schema 错误仍按原上限停止，候选/试验/正式执行/运动为零。证明真实错误恢复，不代表完整任务成功；原范围、次数和期限不变。详见 [真实 v3 运行审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：被拒候选的修订计数与 Context 延续

已修复 body 拒绝后消耗修订与已接受来源最高修订不一致造成的 Context 绑定失败。保留原额度/current/完整来源及 body 拒绝，不扩大范围或执行权限。固定七阶段、2,393 tests/61 groups、13 crate 架构及 40 组独立核验通过；实际 Worker 受控后续消费与同一份原 DeepSeek Pro 最后 Context 的只读投影通过。原 Pro 任务仍 CallerFailed，未消费最后 Context 仍被拒绝计入消费证明；本轮无新增供应商调用、试验或真机验收。完整真实学习任务及愿景仍未完成，见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：原生工具说明、真实恢复与容量拒绝

已补充学习工具的用途、径向/时序与试演/正式完成判据；名称、schema、预算和执行权限不变。第二轮七阶段、2,394 tests/61 groups、13 crate 架构与 41 独立核验通过；首轮原生记录超时、原程序与冷读证据保留，根因未确认。修订计数修复后的真实任务已核验四次 Context 后续接受关联，但最终 input 8,178 超限；新说明的真实对照返回全部当次 offered 函数，仍因时序和最终 input 8,008 超限失败。最后一份 Context 虽发送，下一响应未接受，完整消费声明仍拒绝。没有已接受候选、试验、正式执行或运动；可靠学习、来源充分阅读、迁移与真机不因此完成。见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：可逆上下文压缩与原限制下的真实失败

已实现新 v3/window-v7 的有界字典和原配置精确引用，旧 v3/window-v6 保持原表示核验；原投影/文档完整还原，不增加来源信任或权限。原捕获请求离线缩小 1,555 字节；第二轮七阶段、2,397 tests/61 groups、13 crate 架构及 42 独立核验通过。首轮 Context 交付超时的 74 份原现场保留，原期限未变、根因未确认。真实 v7/Pro 11 次/110k 证明字典送达及原值还原；四 Context 有下一次接受响应，最后 input 8,147 超限后完整消费仍拒绝。候选越过 250mm 原半径，无试演/正式执行/运动；完整自主学习、迁移、训练、视频与真机未完成。见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### 候选必要可行性反馈验收（2026-10-19）

既有 Worker 拒绝反馈增加半径、transit 及总时长必要条件，原接纳/控制实现和限制不变。保留上一真实候选原 cues，实际 Worker 离线回归独立重算 12,320ms > 原 8,000ms，不修复或执行。第三轮七阶段、2,400 tests/61 groups、13 crate 架构及 43 独立核验通过；中断轮与前轮两项视觉失败的原 24 文件保留，原源码/期限不变，根因未确认。真实 Pro 10 次/100k、一份候选接纳，随后耗尽工具纠正额度，任务失败且无试演/正式执行/运动。四 Context 完整关联通过，但新增拒绝反馈未触发，真实消费及规划改善仍无证据；完整自主学习、迁移、训练、视频及真机未完成。见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### 拒绝反馈真实消费补证（2026-10-19）

在相同生产 Rust 和已验收程序上，新 Pro 任务 9 次/90k、8 接受响应/8 反馈。首份原拒绝反馈进入下一次接受响应及修订候选请求；第三段不足消除，最后回家段不足仍被拒绝。第二份反馈已发送，但随后 input 8190 > 原 8000 拒绝，不能计为接受消费。四 Context 公开关联通过，无已接纳候选、试演或运动。离线原请求重编码及一次隔离供应商诊断未发现指定工具编码缺失，旧错名根因仍未确认；可靠规划改善、完整学习及迁移仍未证明。证据见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### window v8 原值反馈与真实任务复核（2026-10-19）

已实现候选拒绝的可还原时序表格与原规则引用；原文字节门槛防止既有 JSON 读取器的浮点舍入被新表示写入，未知格式保留原文。旧 v7 实际历史不变。第五轮七阶段、2,405 tests/61 groups、13 crate 架构及 44 独立核验通过；旧中断、未合格数值记录、87 文件到期和 68 文件 v6 容量失败均保留，未放宽期限或预算。真实 v8/Pro 12 次/120k 确认表格送达及修订候选接纳，随后试演请求因 input 8602 > 原 8000 被拒绝，零试演/正式执行/运动。五 Context 中四份有下一次接受响应，完整消费仍拒绝。完整学习、迁移、深入参考、训练、视频及真机仍未完成。见 [详细审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：按需上下文的数据接口基础

已验证既有模型模块的显式决策视图及有界历史证据片，完整原字段与 scope/time/version 保留，来源逐字节重组；完整投影不变。七阶段、2,410 tests/61 groups、13 crate 架构及 45 独立核验通过。原真实快照离线完整/决策视图为 10,519/6,405 bytes，不能推断 token 或任务成功。模型分发、证据工具、查询计费、当前访问撤销与送达关联尚未接入，默认 v8 仍是完整 Context。零新增供应商调用，原 input 8602 超限任务仍失败，无试演或运动；深入参考、完整学习、迁移、训练、视频和真机仍未完成。见 [详细边界与证据](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：证据读取 Worker 入口与未完成的回归

本地显式 version-4 Evidence 入口已实现：原 Context 和来源摘要绑定、每次共享查询扣账、普通有界 IO 检查来源、至多 4KiB UTF-8 内容及不等待 IO 的停止。七项新增行为测试和真实 Worker 三次 Context/48 次查询独立核验通过；原来源元数据保持，不刷新观察或授予权限。新入口尚不支持 Memory 文档，模型工具与默认 v8 未变。

完整验收仍不通过。两轮原失败均留存；第二轮加剩余目标补跑为 61 groups、2,414 passed/3 failed。旧 v6 的六次 100ms 到期、原关闭缺失 ingress_end，以及两个 StaleFeedback 现场均独立记录；单项复测成功未替代整轮结论。尚无新真实模型任务或自主学习成功，当前 Memory 核验、模型工具/版本/送达、深入参考、迁移、训练、视频及真机仍待完成。见 [完整审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-20：过期拒绝可记录性与关闭语义

已补齐 Sim 目标过期拒绝后的原子动作归档、原目标错误和独立记录错误保留、明确失败投影及进度 JSON 原文保持。原 100ms 仍有效，不重标观察时间。停止成功与输入 EOF 分开：前者在输入保持打开时可完成，但不能证明完整输入历史；后者由真实 EOF 记录及公共回放验证。

最终源码七阶段、2,420 tests/61 groups、零失败零忽略，13 crate 架构和六项独立公共核验通过。原失败语料未改写，旧调度延迟根因未宣称解决；受控过期样本不是模型或管道交付证明。默认模型窗口、当前 Memory 访问、模型 Evidence 工具仍待集成，深入参考、学习迁移、训练、视频和真机目标仍未完成。见 [审计与原始证据](audit-0.9-learning-context-model-projection.md)。


### 2026-10-20：当前 Memory 证据访问限定完成

Worker 已接通当前仓库/原命中/来源的逐段重核验：旧副本不能绕过删除、过期、版本变化、范围或来源失效。保留原记录时间、原文摘要和 UTF-8 切片，仅附所选 Memory 的点时证明；整份 Context 的当前仓库/新鲜度声明仍不提升，不授予执行权或租约。原 48 次查询和 100ms/任务余量不变，无新依赖边。

固定源码七阶段、2,425 tests/61 groups、13 crate 架构及独立实际 Worker 核验通过。13 次共享查询包括逐段重核验、损坏/撤回/恢复和公共 CAS 删除；旧来源与文档存在也不能使已删记录继续输出。完整证据为 `tmp/learning-memory-evidence-qualification-2026-10-20-r1/memory-evidence-acceptance.json`，详见学习 Context 模型投影审计末节。

本次未启用模型按需证据工具或新会话版本，未新增供应商调用、试验/正式执行、模型任务成功、训练、视频或真机证据；深入参考、自主学习闭环与迁移仍未完成。旧失败现场和 v8 超预算结论保留。


### 2026-10-20：证据工具与真实读取结果的适配边界限定完成

新增受限 `read_evidence` 参数声明和纯回复绑定 API；实际来源字节、原元数据、费用、时钟和明确拒绝保持关联，Worker 的当前仓库检查与控制规则未变。旧学习会话仍拒绝新工具，默认完整 Context 路径未变；新会话/window、模型读取调度与闭合送达关联仍待实现。

七阶段、2,433 tests/61 groups、13 crate 架构，以及新实际 Worker 与公开 SDK 核验通过。21 份旧读取与 21 份新读取通过绑定；各三份原 Context 的未配置 Memory/正查询费用组合继续拒绝，此模型兼容缺口仍保留。首次独立探针的 Cargo 构建变体链接失败资料保留，修正匹配依赖指纹后通过，原源码与七阶段资格未修改。详见 `tmp/model-evidence-reply-qualification-2026-10-20-r1/evidence-reply-acceptance.json` 与学习 Context 模型投影审计末节。

本阶段只完成适配边界，没有新增供应商调用、模型证据消费、真实深度参考阅读、自主学习迁移、训练、视频或实机成功。完整愿景继续保持未完成。


### 2026-10-20：显式 v4 模型证据读取集成通过，真实学习任务未完成

新增 opt-in v4/window-v10，沿既有 Worker 路径实际分发受限证据读取，关联当前模型预留、原共享查询账本、原墙钟期限及持久化 wire/pin。历史决策视图和可逆字典减少重复内容，完整原文仍保留；只读公开验证要求后续已接受模型输入，不提升权限或新鲜度。旧会话行为、24/250k/8k、48 次查询及 100ms 不变。七阶段、2,443 tests/61 groups、13 crate 架构及独立实际 Worker/公开 SDK/CLI 核验通过。

真实 DeepSeek v10 确实读取了一个 Memory 首段及另一任务的 512-byte Reference 首段，但各自下一请求仍以 8,902 和 8,545 输入超限而拒绝；没有有效消费、候选、试验、正式动作或任务完成。原 v9 七调用容量失败不追认成功。完整证据为 `tmp/learning-evidence-v4-qualification-2026-10-20-r2/learning-evidence-v4-acceptance.json`；模型 journal/原 Worker 字节均保留，辅助 runner 的首项驱动输出丢失事故单独披露于完整审计。实现和回归通过不等于真实自主学习闭环通过；累计上下文容量、外部全文深读、学习迁移、训练、视频、实机及完整愿景仍未完成。


### 2026-10-20：window-v11 与真实局部消费证据

新显式 v4 会话通过消费账本和精确来源引用减小重复历史，保留阅读/候选反思笔记、最新证据及所有原 journal；旧 v9/v10 回放不变。七阶段、2,446 tests/61 groups、13 crate 架构及独立实际 Worker/公开 SDK/只读 CLI 检查通过，原预算与控制边界不变。最终证据见 `tmp/learning-evidence-v4-qualification-2026-10-20-r4/learning-evidence-window11-acceptance.json`。

真实任务的两段 Memory 证据共 1,024 bytes 已进入随后接受的规范化响应；第三段 Reference 的后续请求仍以 8,607 输入超限拒绝，总计 11 调用/110k，零候选/试验/动作。完整消费 API 继续拒绝；未完成整个保留 Reference，更不是外部全文阅读。模型对 Memory health/当前访问标志的混淆、累计上下文及异常历史尾项保留继续处理。原源码、真实模型/Worker 文件和前轮失败保持各自结论；完整自主学习、迁移、训练、视频、实机及愿景仍未完成。


### 2026-10-20：v12 有界笔记集成通过，真实工具切换尚未通过

显式 v4 新会话使用 v12：原 Memory health 与持续访问租约分开；只允许精确覆盖先前 Evidence 查询、最多 1,024 UTF-8 bytes 的显式模型笔记替代已覆盖旧阅读文字，原 journal 与待消费来源保留，摘要不提升真值或权限。未知/无效笔记和异常历史尾项不被静默丢弃，旧 v9/v10/v11 保持原回放。七阶段、2,453 tests/61 groups、13 crate 架构及实际 Worker/公开 SDK/只读检查通过，原额度与控制边界不变。

真实 v12 任务仍失败：三次提议当前未提供的工具，耗尽原两次纠正额度后停止（8 调用/80k，最高输入 6,611）。公开核验只证明两份 Context 和一次 Memory 的送达，Evidence=0、有效笔记=0，零候选/试验/动作。未触发原容量场景，不能认定容量已解决。详细原请求/响应及 Named 选择与模型提议的不一致记录在 `tmp/learning-evidence-v4-qualification-2026-10-20-r5/actual-tool-offer-failure.json`；未捕获真实 HTTP 请求体，不虚构供应商强制或传输根因。限定结论见 `learning-evidence-window12-acceptance.json` 及学习 Context 审计末节。当前工具/历史纠错作用域、真实笔记与完整阅读、自主学习、迁移、训练、视频和真机继续实施，完整愿景未完成。


### 2026-10-20：v13 当前工具表达通过单项真实核验，容量仍未解决

新显式 v4 用本次真实 Native tools/choice 构造最终工具快照，历史纠错 schemas 后续仅作原 journal 引用；旧 v9-v12 原样回放，预算、原记录和执行边界不变。七阶段、2,458 tests/61 groups、13 crate 架构、实际 Worker/公开 SDK/只读核验通过。证据见 `tmp/learning-evidence-v4-qualification-2026-10-20-r6/learning-evidence-window13-acceptance.json`。

真实任务十次提议全部符合当时当前集合与 Named choice，未再耗尽纠正额度；这是一项任务的事实，不能泛化可靠性。Reference 首段 512 bytes 后，下一响应仍因 8,514 > 原 8,000 输入上限拒绝（10 调用/100k、零候选/试验/动作），有效笔记和证据后续消费均未验证。最新 Context 消息占 6,024 bytes，后续继续精简重复元数据并保留决策所需原观测 lineage。全部旧失败各按原事实保留；容量、完整阅读、自主学习、迁移、训练、视频、实机和完整愿景仍未完成。


### 2026-10-20：window-v14 精简决策视图与完整保留参考记录送达

显式 v4 新会话采用 v14：只向模型提供选定决策字段和可用来源引用，完整原 packet/source metadata 留存 journal。原 scope、状态、观测时间/版本/来源/有效期以及数字原始表示保留，省略项明确标识；未知格式保持 opaque，不提升新鲜度、权限或完整消费。代表 Context 从 5,282 降至 3,225 UTF-8 bytes。旧 v9–v13 按原版本回放，原 24 调用/250k 预留/8k 输入/2k 输出、48 查询、100ms 和两次纠正上限不变，无新增 crate、依赖边、工具或控制路径。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r7/` 七阶段全部 exit 0，2,462 tests/61 groups、零失败零忽略；879 编译输入/1,322 全输入及四份入口程序摘要核对。架构、实际 Worker 48 查询、Memory 13 查询、受控公开 SDK/只读 CLI、旧公开 API 和真实 v9–v13 历史冷回放通过。受控验证不算真实模型服从或物理任务成功。

一项新真实 DeepSeek 任务在 29.3 秒后 Supervisor exit 2，非超时：13 实际请求、13 已接受响应、13 确认反馈，130k reservation。Reference 原保留 JSON 共 1,866 bytes，四次读取覆盖 [0,512)、[512,1024)、[1024,1536)、[1536,1866)，均逐字节匹配独立原来源，且进入后续已接受规范化响应。该 JSON 的外部内容本来仅保留 1,600 bytes 且 truncated=true，所以只证明整个保留记录送达，不是外部全文深读、理解或学习。12 次精简视图出现均与原完整结果核对了选定状态和观测 lineage。

attempt 11 的 submit_dance_candidate 首 cue.arrive_ms=0，原 schema minimum=1，正确拒绝，executed=false、candidate_revision=0。candidates=1 是被收费的拒绝提议，不是有效候选；trials=0、motions=0、task_completed=false。attempt 12 刷新 Context 后以 Capacity 退出，未记录 attempt 13；原运行没有精确 Capacity 分支观测，不能虚构具体估算值或宣称是供应商报超限。全部已返回供应商输入最高 7,716。有效显式笔记为零，容量问题尚未解决。完整 all-outcome 送达核验继续因末 Context 无后续接受响应返回 Binding；四段较早 Reference 的逐项送达事实独立成立，不放宽公开验证门槛。

限定验收见 learning-evidence-window14-acceptance.json、actual-v14-verification.json、actual-v14-failure-diagnosis.json 与 final-source-verification.json。开发失败和旧真实失败原样保留。下一步处理有效候选的接口约束表达与拒绝后的有界上下文恢复，继续保留原预算；不预填候选或绕过安全校验。外部全文、真实笔记、自主试演/正式完成、未配置 Memory 正查询费用的既有 Context 兼容、学习迁移、训练、视频、真机和完整愿景仍未完成。


### 2026-10-20：window-v15 带原状态的历史纠错与有界投影校验元数据

显式 v4 新会话使用 v15。原真实纠错带有 status，旧 v13 规则只识别不带 status 的精确形状，导致该类旧完整 schema 留在历史。新规则只在后续完整确认回合之后，将已识别的旧 schema 转原 journal 引用，逐项保留原计费、phase、candidate_revision、task_completed 等 status，明确 current_status_verified=false。原 assistant 文字、候选参数和实际结果不摘要或删除；紧随纠错的完整定义、未知/扩展字段、错误身份及非 error 结果保持原文。所有历史失败继续按原版本重放。

新请求的重复投影校验明细用确定性摘要关联：公开闭合核验从完整原消息、原版本算法重建全部明细并校验摘要与投影消息；不是丢弃来源，也不降低后续接受响应、原 Scope/clock/费用/selection/精确字节绑定要求。显式笔记元数据和必要计数保留，投影不能证明资料语义、当前访问或执行权。当前候选提示的 arrive_ms 最小/最大值来自实际 Native tool schema，明确第一点也必须符合到达时间下界、heading 使用毫弧度；不提供应用预填候选。没有新增 crate、依赖边、工具、协议字段、Worker/控制源码或预算。

原 v14 已录制请求逐项精确回放，离线重建其下一请求 34,408 bytes，按原估算规则确实 Capacity；新版本同一后续请求为 30,501 bytes、7,631 estimated tokens，低于原 8,000 上限。所有非纠错消息与 v14 相同，原思考/阅读文字、参数和最新 Context 保留。不得以此离线复现声称供应商输入或真实恢复已通过。三项新行为测试加入全量；初次仅退休 schema 仍超限的失败、旧测试依赖完整 metadata list 的失败、默认并发适配器运行的九项期限/来源过期失败均保留。按既有逐项验证方式，原期限未改，209 项适配器测试全部通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r8/` 七阶段 exit 0、2,465 tests/61 groups、零失败零忽略；882 编译输入/1,325 全输入及四份入口程序核对。13 crate 架构和九项独立核验通过，覆盖实际 Worker 48 查询、Memory 13 查询、公开 SDK/只读 CLI，以及原真实 v9–v14 冷回放。v14 四段保留 Reference 的送达和末 Context 未消费的失败结论保持，未追认为整个旧任务成功。

一项新真实 DeepSeek v15 任务约 10.4 秒后 Supervisor exit 2，非超时：7 次模型调用/70k reservation、7 接受响应、6 确认反馈。第 7 响应 finish=stop、output_tokens=285，只含 809 字符文字及不完整 DSML 尾标记，没有原生工具调用，并非 2k 输出耗尽。应用没有从文字伪造函数调用，正确报告 model text cannot complete a dance task。公开送达核验通过的范围仅为 3 Context 和 1 Memory；Evidence=0、有效显式笔记=0、候选/试验/动作=0、task_completed=false。当前请求 Native ToolChoice=Auto，虽文字要求恰好一个工具，仍允许只返回文字；下一步检查并修复学习路径的原生必选工具约束，保留旧版本和原预算。此次没有触发历史候选纠错恢复场景，不能宣称真实容量问题已解决。

最终限定验收见 learning-evidence-window15-acceptance.json、actual-v15-verification.json、actual-v15-outcome-diagnosis.json、final-source-verification.json。另已定位检索固定只保留 1,600 bytes，而当前协议内容上限为 4,096 bytes；next-research-gap.json 保留确切源码摘要，尚未修改该部分。外部全文、真实笔记、独立试演与正式完成、既有未配置 Memory 正查询费用兼容、学习迁移、训练、视频、实机和完整愿景仍未完成。


### 2026-10-20：window-v16 原生必选工具已真实核验，重复阅读耗尽原预算

新显式 v4 使用 v16：多个当前工具时设置 Native ToolChoice::Required，单工具仍精确 Named；不从文字或 DSML 尾标记构造函数。模型缺少原生 ToolCall 时，本地 InvalidResponse，原响应先保存，原预留仍收费，不提交历史消息、call 或执行。旧 v15 对同一原文字响应的接受语义保持，旧 Supervisor 仍拒绝把文字当任务完成。新根的公开冷回放拒绝将该文字伪造为接受，也拒绝把 Required 降级成 Auto；旧 v9–v15 继续按原版本处理。并行、schema、身份、期限、8k/2k、24/250k、48 查询、100ms、两次纠正与执行边界不变，无新依赖、crate、边或 Worker/控制修改。

已检查锁定 Runifold 0.10.1 的 Chat encoder 将 Required 编为 JSON required；DeepSeek 官方接口文档说明 Required 与 Named 需关闭 thinking，现有配置正是 disabled。依据：https://api-docs.deepseek.com/api/create-chat-completion/ 。此源码与文档检查不是实际 HTTP 请求体捕获；没有据此虚构传输强制或认证证据。

三项新行为测试保留原 v15 stop/285-output-token/纯文字失败响应，验证新本地拒绝、原 10k reservation 不退款、原单工具 Named、旧多工具 Auto、新多工具 Required、完整失败记录零接受/零反馈冷重开，以及伪造接受和 Auto 降级拒绝。初次测试误用不存在的 Uncertain 名称而编译失败，改为原 UncertainResponse；失败日志保留，生产门槛未放宽。逐项运行 212 项适配器测试与严格检查通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r9/` 七阶段全部 exit 0、2,468 tests/61 groups、零失败零忽略；883 编译输入/1,326 全输入、13 crate 架构和四份入口程序核对。十项独立核验通过，含实际 Worker 48 查询、Memory 13 查询、公开受控 SDK/只读 CLI、旧公开 API 与真实 v9–v15 冷回放。原 v15 7 调用/6 反馈/纯文字退出保持失败；其 3 Context/1 Memory 的有限送达不被新规则撤销或追认为任务完成。

一项新真实 DeepSeek v16 任务约 40.9 秒后 Supervisor exit 2，非超时。24 请求/24 接受响应/24 确认反馈，原 reservation=240k；独立逐次检查每个响应恰好一个原生工具，全部属于当时集合，单工具 Named 均匹配。这是单项运行的事实，不是供应商普遍可靠性。

任务没有提交候选、试演或动作：18 次 read_evidence 始终选同一 Context 的同一 Reference/source SHA，按 [0,512)、[512,1024)、[1024,1536)、[1536,1878) 完整循环四次后，又读取前 1,024 bytes；原准备读取共 8,536 bytes，唯一保留记录仍只有 1,878 bytes。17 次读取有后续已接受响应，至少一次全保留记录的字节送达经独立原来源核验。但该记录内外部内容原本 truncated=true，不能算外部全文或学习；本次 Evidence 响应均无文字笔记，有效显式笔记为零。没有可观察的模型文字解释循环原因，不能将推测当作已确认根因。原 24 次模型上限正确终止，未重置预算或继续第 25 次调用。最高原供应商输入低于原 8k，没有重现候选纠错后的容量场景，不宣称总体容量问题已解决。

末次重复切片没有下一已接受响应，完整 all-outcome SDK/只读 CLI 因 Binding 拒绝，门槛未放宽；较早已完整送达保留记录的事实独立成立。最终候选/试验/动作=0、task_completed=false。限定验收见 learning-evidence-window16-acceptance.json、actual-v16-verification.json、native-tool-selection-verification.json、actual-v16-reading-loop-diagnosis.json 和 final-source-verification.json。下一步补足完整外部文档及可核对的阅读进度表达，避免把仍未取得的外部全文与已覆盖保留字节混为一谈；不伪造理解、笔记或候选。完整愿景、学习迁移、训练、视频和实机仍未完成。


### 2026-10-20：window-v17 完整有限文档与原字节进度，真实任务仍未完成

ReadOnlyResearch 新增 search_complete，只在原两候选仓库、65,536-byte HTTP 与 4,096-byte 内容上限内接纳完整读完的 UTF-8 文档。超过内容上限的候选跳过；无合适完整文档时明确失败，不把前缀改标完整。旧 search 仍按原 1,600-byte UTF-8 边界保留 excerpt。仅显式 Evidence Supervisor 选择完整模式，原 URL/DNS/TLS/重定向、搜索费用、任务期限及控制隔离不变。协议仅修改字段文档说明，没有 wire/容量变更、新依赖、crate 或依赖边。

新 v4 默认 window-v17：从原已保存 Prepared Reference 结果与原 Context 校验选择、完整来源摘要、scope/clock、查询 cause/费用窗口、原 source/manifest record、精确 UTF-8 区间。合并覆盖区间和重复量，保留缺口及原 truncated 标记；不是生成模型理解或授权。当前实际切片保持原文，旧 ledger 由可重算进度替代；未知/篡改的结果保留全部原消息并放弃派生结论。读取完整保留记录后才提供对应精确 retained_reference_text、原 URL 与 reference_id，避免旧片段退休又没有模型笔记时，只剩最后一段资料。未返回的正文不提前注入，已覆盖不等于理解、当前访问或实际完整消费。旧 v9–v16 按原表示回放。原 8k/2k、24/250k、48 查询、100ms、两次纠正及完整可信执行链不变。

三项新检索行为测试和七项新进度行为测试覆盖原 v16 实际请求全值兼容、缺口/重叠、唯一字节、后继拒绝与历史覆盖分离、原文只在完整覆盖后出现、未知/字节/摘要/scope/查询 cause/clock/期限/游标变更的 opaque 保留，以及原实际所有读取输入前缀仍符合原候选估算。原 v16 样本保持完整正文后请求 29,218 bytes、估算 7,307/8,000；这是离线样本，不证明所有新文档的供应商输入都合格。最终逐项 222 项适配器测试通过。开发中的 Optional SHA JSON 类型错误、局部编辑脚本匹配失败、严格 Clippy 的相近命名和测试分号问题均保留原日志，未放宽检查。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r10/`：七阶段 exit 0，2,478 tests/61 groups、零失败零忽略；886 编译输入/1,329 全输入、13 crate 架构、四入口程序核对。十一项独立核验通过，含实际 Worker、Memory、受控公开 SDK/只读 CLI 和真实 v9–v16 冷回放。原 v16 的 24 调用重复阅读和末切片未消费失败保持，不被新格式追认成功。

一项新真实 DeepSeek v17 任务约 41.9 秒后 Supervisor exit 2，非超时：23 请求/23 接受响应/23 确认反馈、原 reservation=230k，零候选/试验/动作。返回原生工具不等于都匹配当前 offer：逐项原选择记录保留在 actual-v17-capacity-reading-diagnosis.json；当前未提供的搜索提议仍由原拒绝路径处理，未执行或增权。

本次完整获取了 https://api.github.com/repos/dennisss/tansa/readme 的 3,701-byte 原正文，truncated=false，参考 JSON 共 4,039 bytes；内容摘要、原 Worker 文件与模型原搜索结果精确匹配。完整参考对象确实出现在第 6 个零基请求（attempt 06），其后模型响应接受，证明这一有限规范化送达；没有独立 HTTP 请求体捕获、理解或物理执行声明。

后续 16 次证据读取仍发生重叠及重读。唯一准备字节覆盖完整 4,039-byte 记录，但只有 3,836 个唯一字节有下个已接受模型响应；最后补齐尾段的结果已确认反馈，其下一请求尚未发布即 Capacity。最高已返回供应商 input=7,940，原日志没有未发布请求的精确估算，不虚构为供应商报超限。完成覆盖后应显示的原文因这次本地 gate 未进入已发布进度视图。原 model-call 余量没有重启或扩额，整体 SDK/只读 CLI 继续 Binding 拒绝，不能追认完整 Evidence 消费或学习成功。

实际每个进度视图已由独立脚本从原 Worker 选择、区间、正文重算核对；这些事实不解释模型为何回退或重读，没有模型文字就不宣称根因已知。限定验收见 learning-evidence-window17-acceptance.json、complete-reference-source-verification.json、actual-v17-verification.json、actual-v17-capacity-reading-diagnosis.json、final-source-verification.json。下一步减少重复读取元数据并给出明确未覆盖起点，必须继续保留完整参考原文、原始 journal、全部限制和安全边界；不改成只看进度计数或应用虚构摘要。学习迁移、训练、视频、实机及完整愿景仍未完成。


### 2026-10-20：window-v18 精确读取视图通过，真实候选因供应商输入容量被拒绝

新 Evidence 会话采用 window-v18：只对已经由原 Context、原选择与精确字节区间校验的 Prepared Reference 结果提供紧凑读取视图。保留原切片正文、selection、status、任务/会话/主体/时钟、查询 cause/次序/时间、原来源版本/记录时间/修订和摘要；完整响应与元数据仍保存在原 journal。进度增加 next_uncovered_offset，完整覆盖时为 null；未知字段或不一致结果保留全部原消息。完整覆盖后的原参考正文继续保留，不生成理解或授权。旧 v9–v17 精确回放行为不变，新视图修正实际投影消息摘要。公开送达核验仍先校验完整原始结果，再对照下一已接受请求的对应视图；缺少原来源或篡改正文继续拒绝。原预算、可信执行路径、crate、依赖边和协议容量均不变。

五项新增测试包括保留原 v17 实际请求与失败历史、精确原文/来源/时间、重复读取后的未覆盖位置、未知状态/manifest/变更字节保留，以及实际 Worker 配合受控模型的下一请求和公开 SDK 送达核验。原 v17 未发布下一请求的离线重建为 32,302 bytes；新视图为 31,284 bytes、估算 7,821/8,000，完整 3,701-byte 正文保持。这是离线样本，不是供应商真实 token 上限保证。最终 227 项适配器测试通过。开发编译/严格检查失败日志和锁定依赖缓存补取日志均保留，无新增依赖或检查放宽。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r11/` 七阶段全部通过，2,483 tests/61 groups、零失败零忽略；889 编译输入/1,332 全输入、13 crate 架构及四入口程序核对。十三项独立复核通过，含新紧凑读取的公开 SDK/只读 CLI、实际 Worker 与 Memory、旧公开 API 和真实 v9–v17 冷回放。受控模型记录明确不算实际供应商或物理学习。

一次新真实 DeepSeek 任务约 38.14 秒后 Supervisor exit 2，非超时：17 请求/17 响应、16 接受/16 确认反馈，原 reservation=170k。首次检索明确 Content 失败，第二次取得完整 3,701-byte README、4,039-byte 参考记录、truncated=false；原搜索结果、Worker 原文件及 request 07 的完整参考对象精确一致，其后响应接受。这一有限送达不等于理解或独立 HTTP 捕获。

本次 8 次 Evidence 读取从 0 连续到 4,039，重复字节为零。完整阅读进度与精确参考正文确实进入 request 16，最后返回的原生工具是引用匹配原来源的 6 段舞步候选；但供应商报告该请求 input=8,532，高于原 8,000，响应在本地 Capacity 检查被拒绝。此处是供应商响应后拒绝，不是 v17 的请求发布前 Capacity。原始候选没有被接受、校验可行性或交给 Worker；候选入库/试验/动作均为零。只有 3,584 个唯一 Evidence 字节有后继已接受响应，完整 all-outcome SDK/只读 CLI 继续 Binding 拒绝，未将原始候选或已发布请求冒充完成。

限定验收见 learning-evidence-window18-acceptance.json、reference-view-verification.json、actual-v18-verification.json、complete-reference-source-verification.json、actual-v18-capacity-reading-diagnosis.json 和 final-source-verification.json。下一步需要在保留完整资料、原始证据与原 8k 上限的前提下继续压缩重复上下文，验证真实供应商容量，再进入独立试演与反馈修订。该次顺序读取与原始候选是有限进展，不能宣称自主学习闭环、学习迁移、训练、视频、实机或完整愿景完成。


### 2026-10-20：window-v19 合并已被替代的 Context 引用；两种真实目标均未完成

新会话将已经被后续 Context 替代、并有后续已接受消息的历史 read_context 原生消息对合并成有界引用表。表中保留原 call_id/raw_arguments、原 turn、替代 turn 和原 wire SHA；投影证明保留原消息对与被合并表示的摘要。最新 Context、完整参考正文、最新实际读取切片、用户目标和不可变任务声明不变。未知元数据/结构/多种内容不作为可合并引用；未知 Evidence 仍保留全部原消息。新版本不授予访问、来源认证或执行权。应用运行说明精简为 1,400 UTF-8 bytes，原预算与全部执行约束保持，旧 v9–v18 按原表示冷重开。

五项新增行为测试覆盖原 v18 全历史摘要和实际请求全值重现、最新完整正文/切片逐消息不变、引用标识与原消息摘要、未知内容保留、实际 Worker/受控模型的 Context 送达与缺失来源拒绝，以及原任务/用户文本不变。原失败样本仅合并引用后为 25,480 bytes（原 26,704），不是供应商 token 保证。固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r12/` 七阶段通过，2,488 tests/61 groups、零失败零忽略；892 编译输入/1,335 全输入、13 crate 架构与四入口程序核对。十五项独立复核通过，包含新增 Context 引用表的公开 SDK/只读 CLI、实际 Worker/Memory 和真实 v9–v18 冷回放。开发中的 fixture 构造、缺失测试文件、枚举拼写及严格函数长度检查失败均保留；函数抽取后原门槛不变，无新增依赖、crate、依赖边或协议容量。

详细目标的一次真实 v19 任务约 33.17 秒、Supervisor exit 2，非超时：17 请求/响应、16 接受/反馈、170k reservation。仍完整取得 3,701-byte 原 README（参考 JSON 4,039 bytes、truncated=false），8 次连续读取、零重复。完整正文进入 request 16，但供应商 input=8,007，仍高于原 8,000，最后原生候选因 Capacity 拒绝。原始候选有 7 cues，还超过当时 schema 的 maxItems=6；该事实是离线字段对比，生产流程先因容量拒绝，没有执行候选参数校验、入库或试验。唯一有后继接受的 Evidence 字节为 3,584，完整 all-outcome SDK/CLI 继续 Binding 拒绝。本轮比原 v18 的 8,532 减少 525 tokens，但容量问题尚未解决。

另用同一固定源码和同一每任务限制运行一项独立的简短目标，将重复的应用自拟说明从 735 缩为 314 UTF-8 bytes；仍要求公开参考、完整 Reference、每读至多 512 bytes、当前身体/schema 限制、试演、真实反馈修订及仅正式执行通过版本。该任务有独立任务/会话/目录，未续跑上一失败任务，原始两份日志不覆盖。它约 49.47 秒、24 接受/24 反馈、240k reservation 后用尽原模型次数，没有搜索、外部 Reference、候选或动作。18 次 Evidence 查询读取 TaskOrigin/MemoryReply，发生重复读取；最高供应商 input=7,075，但未取得完整外部 Reference，不能据此宣称容量已恢复或任务变简单后成功。末次读取无下个接受响应，整体送达仍 Binding 拒绝。模型没有解释选择来源的原因，不能将推测当成已知根因。

两项独立任务合计 41 次供应商响应、410k 原 reservation，40 接受/40 反馈；两者候选入库/试验/动作均为零，未建立自主学习闭环。下一步同时处理剩余重复元数据和来源种类/任务阶段的明确表达；简短目标的失败说明产品仍依赖过于详细的应用提示，不能只追求长提示下的单次成功。原预算、安全边界和完整原文继续保留。证据见 learning-evidence-window19-acceptance.json、actual-v19-capacity-reading-diagnosis.json、context-ledger-verification.json、concise-goal-live/concise-goal-outcome-diagnosis.json 与 final-source-verification.json。完整愿景、迁移、训练、视频、更多身体与实机均未完成。


### 2026-10-20：window-v20 进展与愿景缺口

新增历史来源种类/Reference 索引与当前 schema 限制提示，保留完整原文、来源、查询与控制边界。固定源码七阶段、2,493 tests/61 groups 和17项独立检查通过；真实简短目标仍耗尽24次调用，仅有一次失败检索，无 Reference、候选、试演或动作。两个旧 Context 查询被正确拒绝，附加 probe 的旧来源选择假设在独立脚本中修正，未改生产 SDK、原始记录或失败结局。

因此28.12的参考驱动创作及反馈学习尚未完成，不能用正确提示或较低 input 计数证明学习或容量恢复。28.7实机、28.10-D与28.12的视频/训练/更多身体、跨任务迁移等仍分别缺失。后续继续处理普通目标的规划输入和完整来源下的容量，保留全愿景范围；完整记录见 [来源与模型输入审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-20：window-v21 进展与未验收项

工具用途已与原 Context/范围/搜索失败绑定，新根冷验证拒绝说明篡改；2,499 tests/61 groups与18项独立检查通过。真实普通目标11次响应后仍失败：没有外部Reference，两个TaskOrigin片段送达，未声明notes提议被拒绝，下一请求Capacity。查询送达已核验，规划/学习/完整Reference容量恢复均未完成，候选/试演/动作仍零。

28.12参考驱动反馈创作、跨任务迁移以及视频/训练/更多身体，28.7实机与28.10-D真实感知仍分别待独立验收。下一步处理决策上下文及笔记与参数契约，保持全愿景范围和原安全边界。细节见[来源与输入审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-20：window-v22 进展与未验收项

有界决策数据及完整原日志回放实施完成；新版本保留来源/数值/拒绝原文并核验可逆字典，旧 v9–v21 继续按原算法回放。r15 保留两项失败，修正后 r16 七阶段、2,507 tests / 61 groups、19项独立检查通过。真实任务11次响应/10次确认反馈后因原研究额度耗尽失败：三次公开搜索 Content 失败，第四次提议没有检索预留或确认反馈。SDK/CLI 核验五个 Context/一项 Memory 送达，无 Evidence read、外部 Reference、候选、试演或动作；最高输入4,654 tokens。本轮没有遇输入 Capacity，完整 Reference 容量、规划/反馈修订/学习/迁移均未验收。全愿景、视频、训练、更多身体和实机仍未完成；不能以测试、提议接受或限定查询交付代替任务完成。


### 2026-10-20：原研究额度衔接通过，检索与学习仍未验收

r17以已核验typed Context原用量限制当前搜索工具，逐次保留原预留与明确拒绝，恢复历史/公开查询指引；原图、window-v22、工具schema、provider选项、预算与设备权不变。七阶段、2,511 tests/61 groups、21项独立检查通过；旧v22最后搜索待反馈失败保持原样。新真实任务三次检索Content失败后仅获提供取消工具并完整反馈，11次响应/11次确认反馈/110k，Supervisor exit2且无超时。最高输入4,732 tokens；Context5/Memory1交付通过SDK/CLI。没有第四次搜索、Reference、Evidence读取、候选、试演或动作。需要细分真实检索失败原因并继续原参考驱动闭环；完整愿景与反馈学习、迁移、视频、训练、更多身体及实机仍未完成。


### 2026-10-20：有界检索诊断通过，参考与学习仍未验收

r18增加版本化客户端失败观察，保留未知值及原两候选、65,536响应、4,096完整UTF8参考上限，无新图边/预算/权限。2,519 tests/61 groups与23项独立检查通过。真实任务三份诊断进入下轮已接受输入：两次空候选页，第三次两份README报告4,787/7,151字节而不能完整保留；原HTTP未独立保存，不能作来源认证。11次响应/11反馈/110k、取消退出2，无第四次搜索；Context5/Memory1送达通过SDK/CLI，无可用Reference、Evidence读取、动作候选、试演或动作。最高输入4,863 tokens。查询缩短不是理解/学习/泛化证据，原参考驱动闭环及全愿景仍未完成。


### 2026-10-20：检索能力与完整源读取通过，候选仍因输入容量未获准

r19准确公布既有GitHub仓库/README契约及in:readme，保留原始任务、原边界/权限/依赖。2,522 tests/61 groups、25项独立检查通过。真实任务取得完整3,148字节正文，3,467字节记录被7片读完；随后原始5节点候选因input=8,048>8,000被拒绝。18响应/17接受/17反馈/180k，Supervisor exit2无超时；最后395字节无后续已接受响应，全量规范化送达SDK/CLI仍拒绝。候选、试演、动作均零。全文仅一份，本地估算7,064低于报告8,048；包装压缩与计数边界仍待处理。读取进展不能替代学习、迁移、正式执行或全愿景验收。


### 2026-10-28：window-v23包装压缩通过，完整学习链路仍未验收

r20在原adapter内增加精确可逆的已知消息包装省略，逐条摘要移入manifest，额外metadata保持旧包装；正文/反馈/来源/当前权限和原预算不变。原r19/v22被拒真实输入精确回放，消息从23,777压至22,533字节，约5.2%；旧8048-token候选仍拒绝。2,526 tests/61 groups、26独立检查通过，911编译/1,354全输入。首次资料client初始化失败发生在Worker和模型记录之前；原driver尝试标志非API证据、原协调器核验失败均保留。10月28日源码和四程序原摘要核对后，单次新任务11响应/11反馈/110k、22.121897秒、exit2无超时：两空候选页，第三次两README报告32,849/5,738字节均超过原4,096；最终取消，无Reference/Evidence/candidate/trial/motion。Context5/Memory1送达及七个独立恢复核验阶段通过，最高input4,699；这不证明带完整参考的容量或任务成功。检索、反馈修订、经验复用/学习/迁移、视频、训练、更多身体及实机仍未完成，完整愿景保持未完成。


### 2026-10-28：window-v24查询契约与真实历史命中，参考创作仍未验收

r21把现有后端和Memory准确语义放进实际当前函数description，以新版本记录；旧v23回放、schema、查询原文、原预算和权限不变。2,528 tests/61 groups、28独立检查通过，913编译/1,356全输入。单次真实任务精确查询stopped-motion-v1并命中1条原失败Episode，来源摘要、作用域、原任务/时钟/失败保留，完整3,994字节结果进入下轮accepted输入；这是查询送达，不是经验已转化为技能。三次搜索均带in:readme，但六README均超过原文档/响应边界，未截断或保留Reference。11响应/11反馈/110k、30.388995秒、exit2无超时，最终取消；Context5/Memory1 SDK/CLI通过，Evidence/candidate/trial/motion为零，maxinput6,256。原协调器因辅助脚本旧描述断言失败保持原样，另存修正核验和后续只读检查通过，无新增模型任务。完整源、反馈创作/学习/迁移、视频、训练、更多身体及实机仍未完成。


### 2026-10-28：研究失败恢复建议与真实查询调整，参考闭环仍未验收

r22新增类型化纯恢复建议，仅有实际README大小拒绝时提供可选size:<N仓库KB筛选；不选N/来源、不重写查询、不自动重试/增额/授权，原window24/schema/依赖/控制路径和资源界限不变。2,532 tests/61 groups、30独立检查、十一有限协调阶段通过，915编译/1,358全输入。单次真实任务收到三份匹配原失败的建议并全部进入后续accepted输入；模型自行选择size:<200、size:<50，资料仍过大，未截断保留。11响应/11反馈/110k、21.704915秒、exit2无超时、最终取消；Context5/Memory1送达，Evidence/Reference/candidate/trial/motion均零，最高input6,322。查询调整是可观察行为，不是理解/学习、完整参考容量或任务完成。全愿景的参考创作/修订、经验复用效果/学习迁移、视频、训练、更多身体及实机仍未完成。


### 2026-10-28：完整文档读取基础通过，相关性与学习接入仍待实现

r23独立ResearchDocument API在原65,536 HTTP界内持有完整正文，以摘要句柄和≤4,096字节UTF8片读取；正文不能Serialize/Clone进一般模型快照，metadata明确CallerMustBind/历史非可信/无执行权。原4,096学习Reference、window24、原任务预算与控制路径未变，暂无Worker/模型任务接入。2,541 tests/61 groups、32独立检查、四阶段通过，919编译/1,362全输入。单次独立公开源QA零模型/Worker调用，完整取得16,226字节并以32个≤512片精确重组，匹配先前被大小拒绝的body摘要。全文检查发现来源为游戏模组说明、关键词语义不符，未接受或激活为实体动作参考；不是自动相关性分类器或模型理解证明。下一步任务绑定/访问、相关性审阅/激活和有界模型读取、候选/试演/修订仍未完成；全愿景及学习迁移、视频、训练、更多身体和实机继续待验收。


### 2026-10-28：被拒超大资料已接入原任务归档与模型有限预览（r25）

本次仅在既有research和Supervisor context模块增加普通实现/测试文件，无新crate/vendor/依赖边。Evidence原研究先取得Worker收费reservation，随后保持原query、单页两候选及65,536 HTTP界；仅完整drained、UTF8有效且因旧4,096 Reference界而拒绝的原文可单独保存，保留原候选ordinal（含只保留第二候选的情形）。小Reference仍走旧完整校验和Worker Reference准入；失败/部分/非法原文不保存为完整source。原始failure/v1 diagnostics/recovery不改；actual_retrieval=false仍表示未获得可用学习Reference，不表示零HTTP字节或零私有归档。

Binding仅Evidence、有效model-call reservation ordinal1..24/candidate0..1/原deadline下允许保存。原task/session/principal、query/固定源URL/原取回UTC、完整长度/body摘要/handle、candidate/order与本地save time进入明确未认证的pin。原任务私有0700目录内create_new0600源与pin，源完整写入、fsync后有限冷读重算摘要，重复源不覆盖；最多原searches×2候选×2文件，超额/软链接目录拒绝。全文件操作经spawn_blocking在非control路径运行，前后验证原deadline。该绑定仅selected process/task association，不是HTTP producer/host writer认证。返回模型的是≤512字节UTF8前片、metadata和紧凑pin引用/摘要，完整body和完整pin留在原任务外部记录。明确incomplete/untrusted/not Reference/reference_activated=false/authority=false，无新增read_evidence来源、隐式额外读取、预算、重试、query替换或通用相关性审批。

ResearchDocument::restore_complete公开纯函数校验显式选中不可信历史归档的metadata/handle/完整正文，拒绝改动/多余/重复字段；不作网络/查询、不重定时间、无scope或执行权。其source_url为历史记录端点，不证明原实际生产者；metadata仍CallerMustBind/HistoricalUntrustedText/None，完整owner无Serialize/Clone，不进入一般快照。

八项新增行为测试通过，四项指定Rust检查、构建/示例/schema七gate均0；2,549 tests/61 groups，35独立检查和修复验收脚本后的有限协调器11阶段全0（原协调器在外部JSON顺序断言处失败，原脚本和失败日志均保留）。编译输入923、全输入1366，13crate图检查通过。外部SDK冷读r23真实16,226字节归档恢复原identity/time，改正文拒绝；整体owner Serialize继续E0277拒绝。旧v9–v24失败与r23真实源/负相关性审阅及旧四程序均保留。

仅一次原goal真实DeepSeek任务，11.704735秒、Supervisor exit2、timeout=False；attempt/accepted/feedback=6/6/5、reservation=60000、最高provider input=5757。新归档完整拒绝源0份，0个预览被独立确认进入随后accepted normalized input；原query与原候选HTTP全量摘要/长度、pin/task/candidate/preview/历史源/原model journal逐一核对。Context/Memory/Evidence读取数=3/1/0，reported candidates/trials/motions={'candidates': 0, 'trials': 0, 'motions': 0}，reported completed=False。源码/原四程序在全检查及本次真实任务间不变，未重跑直到成功。预览送达不是模型理解或参考相关性证明，更不是全文消费、试演或学习成功。

本次是原任务拒绝源的保存/有限预览接入；不是完整大文档Reference激活/全文任务读取，未完成一般语义相关性门禁、参考驱动改编/隔离试演/依据实际反馈修订/正式执行、经验复用效果/迁移、视频、训练、更多身体或实机。证据见tmp/learning-evidence-v4-qualification-2026-10-28-r25/rejected-source-preview-acceptance.json、controlled-preview-verification.json、actual-preview-verification.json、actual-v24-inspection.json及全量qualification/independent/source verification。

前一r24全量检查保留为失败：2,548通过/1失败。原始canonical command/World因果回放确认physical Completed，但反馈304,978,542ns超过原100,000,000ns而StaleFeedback拒绝，未刷新观察、未完成任务；墙钟调度延迟根因未证实。随后仅一次命名用例新复现通过，再启动本r25独立全量检查，无源码/策略/时效放宽、无r24模型任务。failed-checkpoint.json和所有原失败源/日志/归档持续保留，并在本轮独立冷验。

本次真实检索两候选声明238,045/443,825字节，均在原65,536响应界拒绝，完整正文/归档/预览均0；真实preview路径未被触发，不声明送达已证实。第6 accepted call为read_context：Worker在原100ms内Prepared，Supervisor整段往返过期，未交付本次Context feedback，CallerFailed带pending feedback关闭；整体normalized delivery=Binding/false、readonly CLI=2。此前一份stopped-motion历史Memory在随后accepted输入中与原文完全相同，独立核对通过；不等于整段上下文交付或学习成功。独立验收脚本曾把结构体字段顺序和排序JSON字符串比较误判；保留原失败，另建修正版按完整JSON值比较（不删字段），35个逻辑检查恢复通过，产品源码及策略不变。下一步应先处理原Context过期的有界拒绝/恢复，再验证真实preview路径及大文档任务读取与相关性/引用激活。


### 2026-10-28：Context调用方过期拒绝与原预算内有界恢复（r27）

此前实际失败显示Worker Prepared并不保证调用方整段往返及时。本次仅在显式Evidence模式将有效Prepared但原100ms往返过期转为learning-context-delivery-refusal-v1；不改Worker health或原wire。模型仅收到历史不可用拒绝、原task/session/context/query/status、wire摘要及调用方elapsed；packet、source body/handles不进入拒绝反馈，available/prepared_sources_usable/freshness/authority/delivery/authentication均false，墙钟独立认证false。原来源清空，下一次Context须重新计费；至多一次恢复机会，第二次拒绝只允许Cancel。无隐式重试/返还/加预算/改原时间/延长会话；旧非Evidence模式保留原过期行为。

闭合回放重建完整新投影并比对原字节摘要/范围/查询/model收费；elapsed不得小于100ms、不得超过原任务时长或原Decision至ToolResult记录区间。必须在随后accepted模型输入精确出现。计数中的Context拒绝不是已交付Prepared；拒绝会清除证据读取依据，新付费成功Context才可恢复。旧缺feedback的r25实际记录继续Binding/false，未被新代码追溯修复；原bootstrap及Prepared context-06是字节一致的回归fixture。新格式是结果数据版本1，window24/工具schema不改；原24calls/250k、8k/2k、3研究/48查询、4KiB Reference、64KiB独立source及512预览不变。无新crate/vendor/依赖边，core/runtime、Worker生产代码、device/control/safety代码无改动。

七项新增测试、七gate、2,556 tests/61 groups、39独立检查及13有限协调器阶段通过；编译输入930、全输入1373。受控调用方时钟+真实Worker证明第一次拒绝无可用来源、两次付费而非自动重试、成功新Context恢复或第二次失败取消；受控模型callback闭合原记录证明精确送达拒绝及恢复，错误读取被拒Context的SDK/CLI拒绝。受控替身与真正API实验分开记录；旧失败/旧四程序/源码快照全部保留。

仅一次原goal真实模型实验，对已选无执行器Supervisor在首次Context持久化时至多注入一次约150ms停顿；不向Worker发送信号，无新来源运动或预算增加。实际摘要（不能由gate通过替代）：{"accepted": 14, "caller_refusals": [{"execution_authority": false, "following_accepted_input": true, "new_charged_context_query": 2, "next_tool": "read_context", "observed_roundtrip_nanos": 178042792, "original_model_turn": 0, "prepared_context_delivered": false, "query_ordinal": 1, "source_time_refreshed": false}], "candidate_admitted": false, "controlled_fault_injections": 1, "fault_exercised_caller_expiry": true, "feedback": 14, "final_capacity_refused": true, "final_local_input_estimate": 7315, "final_provider_input_reported": 8215, "highest_reported_input_tokens": 8215, "model_attempts": 15, "previews_with_next_accepted_input": 1, "raw_candidate_cues": 3, "real_model_received_refusal_and_queried_again": true, "reference_read_bytes_with_next_accepted_response": 2048, "reference_record_read_bytes": 2241, "reference_retained": true, "rejected_source_archives": 1, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "reservation": 150000, "retained_small_reference_semantically_accepted": false, "seconds": 36.228768, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"error": "Binding", "verified": false}}。拒绝后新计费读取若被确认，仅证明这一有限恢复行为；不证明通用模型理解、参考相关性/全文学习、技能或实机成功。完整愿景继续未完成；资料相关性/正式激活、大文档有界任务读取、候选/隔离试演/实际反馈修订/正式验收、经验效果/迁移、视频/训练/更多身体/硬件仍须独立完成。证据见tmp/learning-evidence-v4-qualification-2026-10-28-r27/context-delivery-acceptance.json、context-delivery-verification.json、actual-context-delivery-verification.json、actual-v24-inspection.json及qualification/independent/source verification。

前一r26全量检查保留为失败：2,555通过/1失败，真正冷Memory停止查询前的无关运动seed因161,492,708ns旧反馈在原100,000,000ns界正确拒绝。仅该停止测试改用已有真实Worker发布的任务声明记忆、按原tag查询，无准备动作；真实Worker/冷源/原查询计费/停止/零运动/仓库不变断言保留，World/动作/目标验收源码及其测试不变。旧失败原件、冷回放、四程序及日志均保留；新准备数据经独立公开archive接口复核。

实际任务终点：最后响应提出3个cue，但provider input=8,215超过原8,000界；local estimate=7,315、normalized bytes=29,257，差900。原响应在准入前capacity拒绝，该turn无feedback；15次attempt/14accepted/14feedback、150k预约，候选/试演/运动均0。已保留Reference正文1,976字节、记录2,241字节；全文人工审阅为儿童艺术游戏介绍，dance/stop-motion仅列于艺术门类，没有支持该机器人cue的舞蹈步骤，未接受为动作学习资料。此为人工QA，不是语义门禁已实现；旧Worker按字节/来源规则保留Reference的原记录不改。2,241记录字节确经512片完整读取，但仅2,048有随后accepted响应；最后193字节片之后响应被capacity拒绝，整体normalized delivery仍Binding/false，不能称全文消费已证实。前缀中真实Context过期恢复和512拒绝源预览送达已独立确认，二者不等于任务或学习完成。下一步须保留原额度改善输入冗余/估算，并在候选创作前审查适用的参考资料。


### 2026-10-28：有界输入精确共享元数据（window25，r28）

在原window24决策数据上增加可逆的hex字节/元数据字符串/Task identity字典；原文、query、Memory、参数、原来源时间、当前offer、工具schema/options保留。未知或保留字段、无净字节收益退回旧原样frame；最多512原子/32task、深度及恢复体积有界，坏index/重复表项/循环task/改摘要或正权限/非规范表示拒绝。闭合回放仍从完整原journal独立重建请求，v1–24算法和旧证据不改。无新crate/依赖边或domain/control/device修改；8k/2k、24calls/250k、3研究/48查询、4KiB Reference、64KiB独立source、512预览和原token估算不改。

七工程gate、2,560 tests/61groups、0失败/0忽略；41独立检查通过。原r27超限请求精确可逆，受控请求29,257降至28,227字节，少1,030字节；不是provider配对token测量。编译输入934、全输入1377。旧8,215超8,000的拒绝、缺feedback、失败来源和源码快照均保留，不追溯补为成功。

仅一次原goal真实DeepSeek任务，结果：{"accepted": 12, "caller_expiry_and_new_paid_query_verified": true, "cancelled_without_completion": true, "feedback": 12, "highest_reported_input_tokens": 6381, "model_attempts": 12, "near_8000_capacity_resolution_proved": false, "paired_provider_token_savings_measured": false, "previews_with_next_accepted_input": 3, "rejected_source_archives": 3, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "requests_with_shared_metadata": 9, "reservation": 120000, "retained_reference": false, "seconds": 26.299823, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"available_slices": 0, "contexts": 6, "memory_reads": 1, "reads": 0, "verified": true}}。相同单次非actuator Supervisor停顿再次验证调用方过期拒绝及新计费Context，未向Worker发信号。12次原生响应均准入，整体normalized delivery冷验通过；3份超大源的有限预览进入随后accepted输入。三次原研究额度后仍无界内完整Reference，模型取消，候选/试演/运动/正式执行均0；此较短路径不证明旧近8k超限彻底解决，也不证明参考学习或完整愿景。

原诊断验收脚本直接比较字典引用与恢复数据而失败；原pin、脚本、协调器失败和日志均保留。另建4个带独立逆变换的只读检查版本，剩余8阶段通过，无产品源码修改或第二次模型任务；不将原协调器改成全绿。资料相关性/激活、大文档任务读取、参考创作/隔离试演/反馈修订/正式验收、经验效果/迁移、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-28-r28/shared-metadata-acceptance.json、shared-metadata-verification.json、prior-v24-verification.json、actual-v22-verification.json、recovered-verification.json及final-source-verification.json。


### 2026-10-29：原始目标观察、会话唤醒及资料读取实测（r33）

动作结算与目标验收分开：新任务在开始前以 origin v2 声明独立设备所有者观察；设备所有者在原始成功动作结算后实际重新采样，保留时间、版本、来源、有效期、原任务与子动作身份。目标日志保存独立观察编号及完整比较字段，回放仍须加入单独原始观察文件，并逐项重建比较。原动作反馈不改时间、不替换；原100ms门槛和新采样50ms有效期均保留；没有额外模型、查询或动作额度。旧 origin/progress v1 字节与验收规则保持，不能自动升级；新版便携进度归档携带完整观察来源。缺失、重复、外来、重新校验后更改的来源以及自身过期的新观察均拒绝。

会话空闲等待改为由原始输入和有界记忆完成队列的通知唤醒，仍从原队列取回结果；10ms后备轮询保留，动作控制tick不改。通知不是结果、预算或权限，原100ms过期和未完成IO额度保留规则不变。旧 r32 Context 实际耗时101,981,500ns的拒绝与246份原件、源码和四个程序保留，冷读确认仍为Expired。本轮保存的同名完整容量流程成功，Context=3,026,417ns；原始窄查询全文digest、确切历史记录、World来源因果回放及零读取者动作经公开SDK/只读CLI验证。此为不同运行的记录，不是配对性能测量，也不证明旧超时的具体阶段原因或硬实时保证。

七工程gate、依赖架构与协议生成检查通过；2,582 tests/61 groups，0失败/0忽略；50独立冷检查通过。编译输入947、全输入1390。原 r29 CLI启动失败、r30旧反馈过期、r31不支持版本旧断言、r32 Context超时及其原日志/来源/源码快照/精确程序均保留。r31版本测试修正为明确不支持的版本3，没有撤销旧版本兼容/禁止静默升级检查。

v5资料读取现在经过完整工程验收：独立保存的超大文档仍为未激活、不可信来源；任务内工具以已发现的handle、原搜索attempt/candidate、pin digest及有界字节窗口发起读取，每次消耗原模型/查询额度。Worker先登记原始100ms读预约，Supervisor在非控制IO路径冷读原文件，反馈及SDK回放要求确切原来源/字节/计费/下一次准入输入。4KiB Reference、64KiB完整独立文档、512-byte预览、24 calls/250k、8k/2k及48查询/3搜索均未扩大；读取不等于相关性、Reference激活、理解或学习。

仅一次真实DeepSeek任务：14.831022s，8次请求/响应/准入/反馈、80k预约，最高实际input=7,197。单次非执行器Supervisor停顿使首Context实际往返203,101,333ns，原拒绝进入随后准入输入，模型以新的付费查询2恢复；Worker未被暂停。1次原搜索保留16,226与25,005字节两份超大源及原pin/预览。第8次响应请求读取后者offset=512、maximum=512；原查询7在26,804,208ns取得[512,1024)原文并记录反馈，未激活Reference。随后本地Capacity使生成下一轮输入失败，没有第9次request/response；没有确切失败输入字节/token记录，不由上一轮7,197推断其数值。该512字节没有随后准入模型输入，全文及整体research normalized delivery均未证明；Context/Memory前缀送达已验证。候选、试演、动作、正式执行和学习成功均0，完整愿景未完成。

原只读协调器把research-read文件误纳入research搜索glob而失败，原脚本/pin/日志保持；首次恢复误覆盖旧辅助协调器触发pin拒绝，亦保留，并恢复其原字节。另名的限定搜索文件检查器及独立窗口逆变换检查器完成剩余10项只读核验，没有产品改动或第二次模型任务。下一步须从这份原始v5历史精确重建容量拒绝请求，保留原额度减少冗余表示，再完成资料适用性/激活、参考驱动候选/隔离试演/反馈修订/正式验收和经验效果；视频、训练、更多身体及实机仍独立未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r33/acceptance.json、qualification.json、independent-checks.json、new-goal-observation-verification.json、memory-capacity-wake-verification.json、actual-research-read-verification.json、recovered-verification-v33.json。


### 2026-10-29：资料阅读窗口 v26 实施，整体验收未通过（r34）

从 r33 原始8轮规范化请求/响应/工具回执精确重建未准入的下一轮输入：32,662 bytes / 8,166 estimated tokens，超过原8,000限制；这不是原任务第9次调用，也未新增预约。v26仅供明确声明的 v5 资料读取任务使用，旧1–25视图与v4根记录保持原算法。原预约以可逆字段及完整digest保留；已先送达的搜索诊断在随后付费原文读取后，可改为保留原journal digest、完整source metadata及attempt/candidate/pin的历史目录。当前原文字节保持，新增读取范围明确不表示理解、Reference激活或权限。未增加依赖、crate或控制路径；本轮仅11份模型适配层文件变更。

5项针对检查与实际Worker/受控模型回调检查通过。旧历史的受控v26下一输入为28,412 bytes / 7,103 estimated tokens；另13个受控窗口覆盖原25,005 bytes，最高7,606 estimated tokens，仍在原调用/预约/查询限额内。这些是未准入的离线表示检查，不是实际模型全文送达或学习证据；原r33仍为8次调用、未送达完整资料。

冻结950编译输入/1393全输入；构建、examples、schema生成、fmt、check、严格clippy及架构检查通过。完整61组测试为2,586通过、1失败、0忽略，故整体验收失败，未启动后续独立验收批次或真实API任务。失败为旧视觉流程 native_visual_live_ingress_controls_stop_owner_and_replay_original_history 的 WorldCandidate(Deadline)。9份原现场文件、完整失败日志、固定源码和四份精确入口程序保留；公开VisualAttemptArchive冷读确认原Rejected(Deadline)、原输出digest和无local-execution。原请求26,907,375ns、截止2,026,907,375ns、capture36,006,833ns、native completion78,455,542ns；capture至completion的42,448,709ns含其他工作，不能当作纯推理耗时。配置20ms native latency，但内部各阶段时间未记录，具体失败阶段与原因尚未证明，不扩大限制、不通过重试改写失败。下一步补齐原始阶段诊断并修复后重新冻结验证。完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r34/failed-checkpoint.json、qualification.json、original-failed-native-verification.json、original-failed-native-visual-sha256.json及final-source-verification.json。


### 2026-10-29：v26 阅读视图与视觉超时阶段通过工程核验，真实任务仍未完成（r35）

保留 r34 的原失败现场、固定源码、四份精确程序及全部3,469份原文件；公开协议冷读仍为原Rejected(Deadline)，不补写其内部时间或推断旧根因。现有Worker模型线程以私有类型记录Admission、AfterRetention、ManagedCompletion、NativeLatency、AfterDecode及原检查/调用区间，写入现有512-byte不可信诊断字段；不新增协议、依赖、crate、权限或控制等待。原20ms native latency与原请求期限保持。实际ONNX配受控读取延迟验证：模型调用外层原区间39,893,958ns超过20ms时保留16,384-byte完整输出与digest、拒绝World发布；独立冷读核对原区间/配置/期限/全部概率字节。该区间含模型管理和受控读取，不等于纯ONNX算子耗时；不证明旧随机延迟消除或普通宿主机具有硬实时保证。

七工程gate、架构与schema检查通过；2,588 tests/61 groups，0失败/0忽略；53独立冷检查通过。950编译输入/1393全输入冻结。v26明确仅用于v5任务；原r33全部3,903份文件保持。独立逆变换确认r33未准入输入8,166 estimated tokens，新受控视图7,103，原限额8,000；受控13窗口覆盖25,005 bytes，最高7,606。原r33仍只有8次调用、全文未送达，未续跑或新增原预约；受控表示检查不是模型理解或学习。

仅一次真实DeepSeek任务：26.41484s，14 requests/responses/accepted/feedback、140k预约、最高实际input7,235，无超时，Supervisor exit2/Capacity；没有attempt-14-request，确切未准入下一输入尚待重建。单次非执行器Supervisor停顿沿用原过期拒绝/新增付费Context恢复，Worker未被暂停。三次模型自主搜索后保留一份2,727-byte原文（3,029-byte Reference记录，无截断）；资料语义适用性与理解仍未证明。两次ReadEvidence使用错误32-byte来源摘要，原收费查询均SourceUnavailable；两份拒绝进入随后准入输入。第三次提案提供33个字节而被schema拒绝，没有对应evidence-14来源文件。独立核对当前原输入包含正确hex摘要，但current offer没有其完整原生数组；核验器不修正模型参数、不重查、不替换摘要。有效Reference读取片段0、候选/试演/动作/正式执行/学习成功0；没有read_research_document实际调用，此路径的空delivery成功不能当作全文送达。下一步从原记录重建此次Capacity并提供确切可复制的原生读取参数，再验证资料消费、适用性及参考驱动创作/修订/正式执行。

原只读协调器的query-contract检查仍断言窗口25而失败；第一次只读恢复的inspection同样断言25而失败。原脚本/pin/协调器/进度/失败日志均保留；另名v26检查器完成剩余8项只读核验，无产品改动或第二次模型任务。新增参数取证脚本最初错误期待不存在的worker_command_sent字段，原脚本及KeyError日志保留；另名v2依实际proposal_rejected、executed及独立来源文件核对通过，不编造该字段。完整愿景、真实资料学习、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r35/acceptance.json、native-deadline-stage-verification.json、research-window-v26-verification.json、original-r33-sdk-verification.json、actual-v22-verification.json、actual-native-selector-verification.json、recovered-verification-v35.json及final-source-verification.json。


### 2026-10-29：原生参考读取参数 v27，完整搜索文本与付费读取回执分别取证（r36）

从原 r35 14轮请求逐字重建未准入的下一输入：43,310 bytes / 10,829 estimated tokens，原限额8,000，未续跑任务或新增预约。主要增量是schema拒绝后历史Context恢复为包含源文档的完整包。v27仅用于新v5任务，沿用现有严格formatter把历史Context保留为原时间/版本/来源/有效期的元数据，原完整包留journal，并重建所选Message及完整来源digest；不把旧观察刷新或给予权限。当前offer提供原生read_evidence参数：原Context ID、index、确切32个整数摘要、经既有范围证明得到的下一未覆盖字节及512-byte上限。模型仍须自主提案；错误摘要/数组/窗口照旧拒绝，未自动修正或调用。最新Context拒绝或格式损坏时不退回旧prepared Context，未提供该工具时不提供读取参数。重新封装的摘要/Context/offset/上限替换仍被原journal重建拒绝。旧窗口1–26与v4保持原算法；不新增crate、依赖或控制路径。

旧r35历史的新受控表示30,489 bytes / 7,623 estimated tokens，原拒绝反馈保持，仍未预约/调用。实际Worker配受控source/model callback完成5个原收费窗口，完整2,142-byte测试Reference记录进入随后准入输入；公开SDK独立冷读及缺失/更改来源拒绝通过，这不是HTTP/真实模型理解或学习。七工程gate、架构与schema检查通过；2,593 tests/61 groups，0失败/0忽略；56独立冷核验通过。原r35全部4,085份文件及旧r33/r34记录、源码和精确程序不变。

仅一次真实DeepSeek任务：15.533248s，10 requests/responses/accepted/feedback、100k预约，最高实际input7,420；无超时，Supervisor exit2/Capacity。保留2,040-byte完整ChoreoMaster README（2,330-byte Reference记录，无截断）。独立对比原Worker文件、原search回执、字典逆变换后的frame及accepted响应，确认完整参考正文已随search进入原第8、9轮归一化模型输入；这不证明原始provider HTTP字节已另行记录、模型理解、资料语义适用性或学习。search成功包还包含rejected_source_inspection第五字段，未匹配旧四字段参考去重形状；下一输入重复数据需从原件继续重建，尚不将此推断为唯一Capacity原因。

第10次模型响应原样复制了当前offer的完整原生参数，Worker原查询Prepared并返回确切原文记录[0,512)，未改摘要、期限、预算或源文件，反馈已记录并准入。随后没有attempt-10-request；确切失败输入字节/token仍待重建。此最后付费读取片段无随后准入模型输入，公开整批付费读取delivery仍为Binding/false；不能因搜索正文已经送达而改写该拒绝，也不能把最后片段回执未送达说成模型完全没收到参考。取证字段original_roundtrip_ns为Worker completed-requested间隔，非Supervisor往返耗时。候选/试演/运动/正式执行/学习成功均0，没有read_research_document实际调用。完整愿景及视频/训练/更多身体/实机仍未完成。

15项顺序后续阶段全部结束，无新检查器失败或恢复重试，无第二次模型任务。下一步保持本次原任务及失败，重建首个有效读取后的Capacity，审查完整search/Context/reading-progress重复表示，并在后续任务中准确区分参考正文送达与特定读取通道的回执送达，再推进参考驱动候选、隔离试演、反馈修订、正式验收与经验效果。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r36/acceptance.json、native-selections-v27-verification.json、native-selector-model-verification.json、original-r35-sdk-verification.json、actual-native-selections-v27-verification.json、actual-first-literal-read-verification.json、actual-reference-text-delivery-verification.json及final-source-verification.json。


### 2026-10-29：v28 已送达替代来源目录与完整正文单份保留（r37）

原r36十轮请求逐一重建一致；首个有效付费读取后的未准入输入为33,091 bytes / 8,285 estimated tokens，原限额8,000，未续跑或新增预约。新v28仅用于新v5任务；不改变v4及旧窗口1–27算法、输入/输出/调用/查询/搜索额度、4KiB完整Reference或64KiB独立文档上限、原100ms期限及执行权限。首次搜索后的模型输入保留完整原search/preview数据；有随后完成的准入响应且后续原Context关联相同Reference和任务后，才把旧替代预览变为历史来源目录，保留原inspection digest、handle、attempt/candidate/pin、来源URL/原获取时间/长度及未激活/无权限声明。未知字段、外来任务或错误元数据身份不精简。全部原件留journal及原pin文件，目录不认证生产者、不自动读取或激活Reference。

部分读取期间完整主参考正文不变；只有既有严格阅读范围证明覆盖完整记录、且完整正文/URL/截断状态/Reference ID逐项一致，才把search中的第二份正文改为指向当前reading_progress完整正文的显式位置，保留一份全文与原元数据。所选Message、entry完整性、共享字典及封闭重放均从原件重建。原r36历史的新受控下一输入31,465 bytes / 7,867 estimated tokens；原首512 bytes后其余4个受控窗口覆盖2,330-byte同源记录，最高7,892估算，无新预约/API。此为未准入表示检查，不是旧任务模型消费或学习。

实际Worker配受控source/model callback同时验证首次search原文/inspection完整送达，以及5次原收费读取后在当前输入保留一份完整2,142-byte参考文本，8轮封闭记录和公开SDK冷读证明来源及随后准入输入；缺失/改变来源仍拒绝。新版本没有增加crate、依赖或控制路径。七工程gate、架构、schema检查通过；2,598 tests/61 groups，0失败/0忽略；59独立冷核验、16顺序后续阶段全部通过，无新验收检查器失败。原r36全部4,153份文件及旧r33/r34/r35记录、源码、精确程序保持。针对测试早期把完整read回执误当所选read-view作精确比较而失败，已按既有接口同时保留完整journal并比较经审查所选视图；另一受控fixture最初缺少由Supervisor补入的完整reference对象，原失败记录保留，修正为读取实际Worker保存的原Reference文件，不伪造来源或放宽产品验证。

仅一次真实DeepSeek任务：19.974975s，12 requests/responses/accepted/feedback、120k预约，最高实际input7,335；无超时，Supervisor exit2且明确取消而非完成。原三搜索结果为NoRetainableReadme、NoRetainableReadme、NoEligibleRepository；有界拒绝文档/预览仍为未激活来源，没有界内完整主Reference。模型未调用read_evidence或read_research_document，最后cancel_task明确task_completed=false；候选/试演/动作/正式执行/学习成功均0。Context/Memory等原结果的整批normalized delivery通过，空research-read delivery不表示文档全文消费。没有新Capacity错误，但本次没有实际走成功Reference目录/全文复用路径，不能据此声称真实近8k问题已完全解决。没有第二次模型任务或直到成功的重试。

下一步继续已批准的学习闭环：审查已完整保留文档的任务作用域阅读/适用性审查与Reference接入，以及真正参考驱动候选、隔离试演、反馈修订、正式验收与经验效果；不能把取消、已保存来源、候选编译或工程全绿当作学习完成。视频/训练/更多身体/实机及完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r37/acceptance.json、retained-reference-v28-verification.json、retained-reference-model-verification.json、original-r36-sdk-verification.json、actual-retained-reference-v28-verification.json、actual-v22-verification.json及final-source-verification.json。

## 2026-10-29 r38 验收增量

原文关联的显式片段选择与完整源重开核验已实现，所有七工程gate通过（2,602 tests/61 groups，0失败/0忽略），公开SDK核对两份r37原真实大文档并保持r37全部4,264份文件。新增接口无IO、无预算预留、无Reference激活、无当前权限或模型理解证明；原4KiB参考限额保持。尚未接入生产模型工具和参考驱动候选，候选/试演/正式执行/新增学习成功均0。本轮没有新真实API任务；不改写r37取消，不将基础接口或全绿工程检查算作完整具身智能完成。详细范围见audit-0.9-learning-context-model-projection.md的r38记录。

## 2026-10-29 r41：参考选择链路与真实语义适用性缺口

显式v6参考选择已接入适配器、原Worker查询、候选与原试演/正式执行路径，旧模式/4KiB取回限制/安全/预算不变。2,611 tests/61 groups、七工程gate、架构/schema通过；受控来源与受控模型配实际Worker完成候选/隔离试演/正式执行，公开SDK和六Episode冷重开通过，不能据此声明真实AI学习。一次实际DeepSeek任务47.409353s用完24调用/240k预约，最大估算input7,410，退出2、无超时。完整取回并读到的129-byte正文是舞蹈版权合约简介；随后12次错误摘要被原查询拒绝，末次31项数组schema拒绝。无显式参考选择、无候选提交/试演/正式动作，学习成功false。完整正文及已读完提示进入随后准入输入，但当前Candidate阶段没有重新选择/取消工具，适用性审查与失败收敛尚缺。完整愿景、跨任务经验效果、视频、训练、多身体与实机均不能标完成；详细来源见模型投影审计r41。


### 2026-10-29 r42：参考适用性审查与取消生命周期

新增明确v7审查模式：完整取回的资料保持未激活，模型可读原文、重选、搜索或取消；只有显式review_research_reference提交原选择、原文字面引文、动作想法和身体适配说明，独立核对完整来源/pin及原收费查询后才可保留Reference。字面引文校验不认证语义适用性或理解。旧v6选择/旧模式、原8k输入及其他预算、期限和安全链保持，无新crate或依赖边。

七工程检查、架构/schema及2,623项测试通过；受控模型配真实Worker的审查拒绝/再次收费审查/候选/隔离试演/正式执行和六份Episode冷核验通过。一次真实DeepSeek任务成功读取1,024字节原文后遇到下一输入Capacity，7次调用、70k记录预约，未提交审查、候选或动作。最后读取回执无随后准入模型输入，公开SDK及只读CLI严格拒绝整批研究读取delivery（Binding）。真实学习及完整愿景仍未完成。详见模型投影审计r42和tmp/learning-evidence-v4-qualification-2026-10-29-r42/acceptance.json。


### 2026-10-29 r43：已付费读取关联的来源目录 v29

从原r42七轮逐字重建失败输入：35,654 bytes / 8,914 estimated tokens，超过原8,000限额。新v29仅用于新v7审查任务；完整搜索已送达、后续原任务的实际付费读取匹配同源metadata/handle/attempt/candidate/pin后，才将历史预览和诊断转为带原摘要的未激活来源目录。完整原件保留，当前读取正文不变；旧窗口1–28保持原算法，原来源时间、预算、工具schema和安全链不变。该旧输入的新离线视图为31,612 bytes / 7,903 estimated tokens，不是恢复原失败任务或理解证明。

全部七工程检查、架构/schema及2,628项测试通过。一次真实DeepSeek任务61.331236s、24次调用/240k记录预约、最大输入估算7,746；没有Capacity或超时，但反复读取后耗尽原调用次数，审查/候选/试演/动作均0。15次有效读取中14份回执逐字进入随后准入模型输入，其中2,826-byte来源已覆盖全文；最后读取没有后续接收，整批delivery仍严格Binding。真实学习和完整愿景仍未完成。下一步完善有界文档阅读进度及适用性决策，保留失败，不扩大预算或追加调用覆盖结果。见模型投影审计r43和tmp/learning-evidence-v4-qualification-2026-10-29-r43/acceptance.json。


### 2026-10-29 r44：有界原文阅读进度 v30

新v7任务使用窗口30，合并来源字节范围，区分当前可用文字和此前已接纳响应所对应的送达范围，保留最近检查文档最多4096字节的确切UTF-8连续片段。完整覆盖需核对整份内容摘要，覆盖不表示理解或激活Reference。当前读取可从同一文字与来源目录无损恢复；原窗口1–29不变。旧r43的24份输入逐字重建，25份受控视图最高7,749估算tokens，保持原8,000上限；未恢复原任务。

七工程检查、架构/schema及2,635项测试通过；公开SDK独立核对实际Worker三份收费查询及其随后接纳输入，受控试演/正式执行六Episode继续冷核验通过。一次真实DeepSeek任务返回审查提案，但其报告输入8,287超过原8,000上限，响应拒绝；引文也不在提案所选窗口中。没有参考激活、候选或动作。下一步处理用量余量和精确审查选择参数，保留失败与原约束；真实学习及完整愿景仍未完成。见模型投影审计r44及tmp/learning-evidence-v4-qualification-2026-10-29-r44/acceptance.json。


### 2026-10-29 r45：精确保留片段审查参数 v31 与简明指导

新v7根使用window31。仅在当前提供review_research_reference、且原任务/来源/收费读取与保留文字有效时，在当前offer给出可复制到selection的完整retained_reference_selection；它覆盖确切保留片段，不代表调用、认证、适用性或权限。旧1–30窗口保持。原任务与用户文字不变，重复指导上下文从4,932缩至3,166 bytes；原r44失败的纯新表示为30,183 bytes/7,547估算tokens，原8k估算/报告上限保持，原8,287报告仍拒绝。

七工程检查、架构/schema及2,639项测试通过。一次真实任务24.479241s、12次接纳/120k记录预约，三次搜索未保留资料，随后取消；一次Context caller超时被拒绝并以新收费Context恢复。未读取资料、未提供新选择模板、无审查/候选/舞蹈执行。本次不证明近8k报告余量或真实模板路径已通过。下一步改进资料搜索决策并验证审查/创作闭环；完整愿景仍未完成。见模型投影审计r45及tmp/learning-evidence-v4-qualification-2026-10-29-r45/acceptance.json。


### 2026-10-29 r46：原始观察驱动的搜索决策 v32

新v7根使用window32，旧1–31窗口保持。仅当前提供search_references时，给出原Memory请求、原公共查询、精确子串关系及有限页面/候选结果的可重建决策数据；这些是提示，不自动改写、重试、挑选仓库或增加权限。未知/畸形最新结果不回退到更早失败，未知声明字节保持未知；已有候选资料时提示检查、阅读和审查，不把旧4KiB失败当成没有资料。原8k输入、搜索/调用/期限及控制安全路径不变，无新crate或依赖。旧r45十二轮逐字重建，受控新视图最高5,680估算tokens，未恢复原任务。

七工程检查、架构/schema及2,643项测试通过；公开SDK核对三次受控收费读取、受控审查及六Episode冷重开通过。一次真实DeepSeek任务17.962518s、11次接纳/110k记录预约、最高估算5,550/报告5,397；三次搜索均零条，随后取消，无资料/审查/候选/试演/动作。虽已送达新提示，查询仍混入缩短的历史词和身体约束，不能宣称搜索策略改善、真实模板路径、近8k报告余量或学习成功。下一步处理搜索词与实际检索字段选择，再验真参考驱动创作/试演/修订/正式执行及跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r46及tmp/learning-evidence-v4-qualification-2026-10-29-r46/acceptance.json。


### 2026-10-29 r47：原查询字段与关键词交集 v33

新v7根使用window33，旧1–32窗口保持原算法。仅当前提供search_references、最新诊断可识别且没有待检查候选资料时，给出最多三次原搜索的字段和简单关键词交集关系。仅识别ASCII字母数字及明确in:readme/in:name,description选择；引号、连字符、布尔操作、其他限定符和非ASCII文本保持opaque，既不拒绝也不改写原查询。只有原报告total_count=0、incomplete_results=false且HTTP200完整取回的页面支持零结果比较；字段相同并增加正向词的严格扩展标出原尝试号，不据此断言当前网络或全球无资料。无自动重试、新工具、预算、权限、crate或依赖边。

七工程检查、架构/schema及2,648项测试/61组通过。旧r46十一轮逐字重建，受控新视图最高5,801估算tokens。独立SDK核对受控收费读取/审查和六份试演/正式Episode冷重开通过。一次真实DeepSeek任务28.207959s，12请求/响应、11接纳决策/回执、120k记录预约。第三次查询dance choreography in:readme取回两份完整候选README（7,266与5,835 bytes），首份读取4,096 bytes；下一请求估算7,725但供应商报告8,166，超过原8,000，响应拒绝，所提第二次读取未执行。该原文进入下一请求但无随后接纳响应，整批delivery仍严格Binding；无审查、候选或动作。资料取回不证明适用性、理解或学习。下一步解决原文阅读后的报告输入余量，再验证精确审查、创作/试演/修订/正式执行与跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r47及tmp/learning-evidence-v4-qualification-2026-10-29-r47/acceptance.json。


### 2026-10-29 r48：完整原文独立消息 v34

新v7根使用window34，旧1–33窗口保持原算法。实际收费资料读取形成有效阅读进度后，把保留片段的全部确切UTF-8字节放入独立的有界User资料消息（最多4,096 bytes）；frame以明确索引指向它，仍标记历史/不可信/无执行权限。重复document handle复用原有十六进制字典，slot用原turn定位同一原call_id；恢复后必须通过旧frame摘要及规范重编码逐值核对。原文、记忆、身体能力、时间、来源和原工具schema均保留。消费核验先恢复并移除该资料消息，再执行原核验，避免把资料内的JSON当作另一份上下文。无新工具、权限、crate或依赖，原8k输入及其它限额不变。

七工程检查、架构/schema及2,651项测试/61组通过，受控SDK三次收费读取与六Episode冷重开继续通过。旧r47十二份输入逐字重建，原失败输入的新表示为30,731 bytes/7,683估算tokens（旧30,898/7,725）；8,166报告与原拒绝保持，离线变化不证明真实报告余量。一次真实DeepSeek任务29.236008s、12请求/响应、11接纳决策/回执、120k记录预约，取回四份完整候选；实际读取vision-demos的4,096 bytes进入独立消息。下一响应报告8,139>8,000，读取提案拒绝、无第二次读取执行；SDK/只读CLI整批delivery仍Binding。无审查/候选/试演/动作，资料适用性与学习未证实。下一步联动有界读取窗口、源文字保留和实际输入余量，保持每次当前读取完整送达及旧拒绝，不抬限或追加调用覆盖失败。创作/修订/正式执行、跨任务效果、视频、训练、多身体与实机仍在完整愿景内；目标未完成。见模型投影审计r48及tmp/learning-evidence-v4-qualification-2026-10-29-r48/acceptance.json。


### 2026-10-29 r49：当前读取与保留窗口联动 v35

新v7根使用window35，旧1–34窗口保持原算法。当前研究读取schema/实际接纳/闭合历史校验统一限制每次1,024 bytes；全局协议和旧任务仍可读4,096 bytes。新任务保留最多2,048 bytes连续原文，并要求当前完整读取全部包含在内，不能为省空间截断当前回执；较早文字在原日志和此前送达范围中区分保留。当前审查selection覆盖实际保留片段，审查工具原4KiB上限保持。超大读取提案在派发前变成非执行更正，模型/查询/时间/8k输入等原预算不增加；schema修改后重新封摘要仍不能放宽上限。

七工程检查、架构/schema及2,656项测试/61组通过。独立SDK确认两次受控模型决定中的超大读取没有付费研究查询，真实Worker无读取预约；受控三次合法读取的全部字节分别进入后续接纳输入，当前2,048-byte片段可审查，六Episode继续冷重开。一次真实DeepSeek任务19.547479s、9请求/响应、8接纳决策/回执、90k记录预约。模型按1,024-byte新上限请求，但两次填错source_attempt及pin_sha256，均SourceUnavailable；两次均未获得可用读取片段，保留窗口未实测。下一响应报告8,015>原8,000，第三次读取未派发。无审查/候选/试演/动作，完整愿景与学习未完成。下一步简化模型的来源接口，让可信程序按任务内资源标识解析和校验来源元数据，不再要求模型手动组装来源编号/校验值；保留全部失败和原限额，再验证真实参考驱动创作/修订/正式执行及跨任务效果、视频、训练、多身体和实机。见模型投影审计r49及tmp/learning-evidence-v4-qualification-2026-10-29-r49/acceptance.json。


### 2026-10-29 r50 — task-local source-handle resolution

New v7 tasks use window36. The model selects only `document_handle`, `offset`
and `maximum_bytes` for research reads and review selections. The non-control
model adapter resolves original search attempt, candidate and pin digest from
at most six original task-bound search previews. Unknown handles and extra
private provenance fields are rejected before an owner query. The original
pin/document reopening, typed domain contracts, paid query ledger and owner
checks still apply. This resolution authenticates neither web text nor its
meaning. Original native model responses retain their three fields; derived
historical arguments and source-pair hashes are explicitly marked as a
resolution projection. A missing/refused newest Context does not fall back to
an older source scope. Versions1–35 remain reconstructible.

The original r49 nine model inputs reconstruct exactly, including its invented
source/pin values and8015-token refusal. The new pre-read comparison binds the
selected handle to original search5 and the original pin, without resuming the
old task. Controlled tests bind three1024-byte paid reads to subsequent accepted
inputs, retain2048 exact bytes from a2680-byte source and reject oversized reads
before owner research IO. A separate controlled three-field review is resolved
to the original typed source, checks literal quote membership, and proceeds
through isolated trial and formal simulation; its six original Episodes are
independently reopened. These controlled runs are not real-model learning.

Qualification: 2659 tests in 61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture graph and protocol
schema checks pass. The992 compiled inputs and1435 frozen files, four live and
saved entry programs, previous r48/r49 records and this task's originals are
separately pinned in `tmp/learning-evidence-v4-qualification-2026-10-29-r50/`.

Exactly one new real DeepSeek task ran: 24 model requests,
24 accepted decisions,
240000 recorded reserved tokens,
17 paid research reads and17 available slices;
0 reference-retained outcomes and0 formal-verified outcomes.
The process returned2 after51.976199s
(timeout=False). General closed-history verification passes;
source-read association is recorded as
`{"delivered_available_slices":17,"reads":17,"verified":true}`
and public CLI replay returned0.
The complete real-model outcome, source hashes and all refusals remain in
`actual-source-handles-verification.json`; successful provenance is not a
claim of useful-source understanding, cross-task learning or full completion.

Original1024 read/2048 retained-byte limits,8000 input-token admission,
24 model-call limit and250000 token reservation ceiling remain. No new crate,
dependency edge, video/training backend, body, device authority or physical
hardware acceptance is introduced. The full vision goal remains active.

The r50 real-task diagnosis is narrower than overall task success:17 paid slices
are independently bound to17 subsequent accepted model inputs; the highest
reported input was7072/8000, with no input-capacity refusal. The task consumed
all24 calls/240000 recorded reservations after repeated reads. Its final review
omitted `movement_idea` and `body_adaptation` and added top-level `offset` and
`maximum_bytes`; it was recorded as an unexecuted schema rejection before any
reference-query reservation. Its purported quote was also absent from the
complete original source, while the actual2048-byte current source message
exactly matched the chosen native range. This latter comparison is an offline
diagnosis, not the cause asserted by the original schema gate. No actual
reference activation, candidate, trial or formal execution occurred. The next
work is bounded review-decision/proposal generation from the delivered source,
without repairing the old malformed response or continuing its exhausted task.
The first offline verifier wrongly treated a new Context protobuf as an
Episode; the original Encoding failure is retained. Its v2 selects the six
original trial/formal cue Episodes explicitly and passes; no task was rerun.


### 2026-10-29 r52 — explicit provider strict-tool encoding

New v7 tasks use window37. Inspection of the installed Runifold0.10.1 codec
showed that a strict declaration in the original domain schema did not set a
ToolSpec provider metadata flag; that path encoded function `strict:false`.
New requests explicitly set the selected provider's strict flag. DeepSeek uses
its documented `https://api.deepseek.com/beta/` endpoint; OpenAI retains its
Responses endpoint. The adapter uses the same original provider credential,
HTTPS-only/no-redirect/no-retry transport and task budgets. Missing strict
transport or provider rejection never falls back to non-strict requests.
The provider contract is reconstructed from original roots during closed
history verification; changed endpoint/strict flags or wire schemas are refused.

DeepSeek's strict subset does not support string minLength/maxLength or array
minItems/maxItems. These four keywords are omitted only from its wire-schema
view. The original global/local schemas, typed argument parser, source/pin and
quote checks, candidate bounds, owner safety and budgets remain enforced.
This does not claim the provider enforces omitted bounds, semantic relevance,
source truth or physical success. Provider/schema reference:
[DeepSeek tool calls](https://api-docs.deepseek.com/guides/tool_calls/), observed
2026-10-29. No new crate, vendor dependency, dependency edge or execution
permission was introduced. Versions1–36 retain their original representations.

Controlled native HTTP captures verify `/beta/chat/completions`, strict flags
on every offered function, a200 response and a400 error without lax fallback.
All24 original r50 inputs, seventeen original paid-read outcomes and the final
malformed review remain immutable. Offline reconstruction adds no API call or
reservation and does not repair that proposal. An initial r51 precheck caught
a missing default-selector update: private strict tests passed, but the default
v7 constructor still selected36. Its partial qualification was intentionally
stopped for that verified wiring defect; all four known owned processes were
confirmed terminal. Original partial logs and source are preserved. The r52
production default now selects37, and the tests assert that default directly.

Qualification: 2664 tests/61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture and schema gates pass.
The995 compiled inputs and1438 frozen files, four entry programs and original
r48–r51 checkpoints are pinned independently in
`tmp/learning-evidence-v4-qualification-2026-10-29-r52/`.

One real DeepSeek task was attempted after qualification: 16
recorded requests, 16 native responses,
16 accepted decisions and
160000 recorded reservations. It produced 8
paid research reads/8 available slices; highest reported input
was7385. Process exit=2,
elapsed=37.269473s, timeout=False.
All normalized requests declare strict Beta encoding. Observed native calls
contain their required top-level fields without extra fields:
`True`
(None means there was no native tool response, not a success).
General public SDK history verification passes; source-read association is
`{"delivered_available_slices":8,"reads":8,"verified":true}`,
reference association is
`{"paid_selections":1,"retained":1,"verified":true}`,
and public CLI replay returns2.
The actual outcome is separate from the controlled HTTP tests; provider
availability, task completion, useful-source understanding and learning are not
inferred from an encoded strict flag. Full-vision completion remains unproven.

The next work follows the actual provider/task outcome: resolve any strict API
compatibility failure or continue bounded useful-source review, creation,
trial/revision/formal simulation and cross-task effects. Video, training,
additional bodies and physical hardware remain separate required work.

The real strict-mode task confirms all16 native responses have the required
fields without extras. Eight paid source slices and one paid quote-bound
reference commitment independently verify. The task then fails before model
request17 is recorded: Candidate-phase `read_evidence` selector construction
tries to decode the relocated/packed literal-source frame without restoring it,
so shared-frame integrity refuses the request. This is a renderer/frontier
failure, not an input-token refusal or completed candidate. Full-context public
CLI replay refuses Binding because the final captured Context has no next
accepted model input; the separate read/reference associations still pass.

A scratch-only source probe exactly reconstructs all16 original requests and
reproduces InvalidResponse. Restoring the literal-source representation before
native selector frame decoding in that isolated copy constructs the next view
at7237 estimated tokens under the original8000 limit. No API, reservation,
Worker, task continuation, policy action or live source change occurred. Original
compiler failures in the diagnostic probe are retained with its later successful
versions. This counterfactual is not a qualified production fix or new execution.
The next implementation is that reversible restoration plus a behavioral
post-review Context-to-Candidate/read_evidence regression.

The committed quotation is an example that loads and plays an external VMD
animation. The actual VMD/video motion was not retrieved by this README-only
research path. Its literal integrity and generic planar adaptation do not prove
learning concrete dance movements. Useful motion evidence and grounded
creation/trial/revision/formal execution remain required, as do cross-task
learning and the rest of the full vision.


### 2026-10-29 r54 — evidence selectors after literal-source restoration

The native Context evidence selector now restores and verifies the reversible
literal-source representation before decoding the shared frame. This fixes the
real r52 transition from a reviewed research reference through a fresh Context
to a Candidate offer containing `read_evidence`. The unchanged source, scope,
SHA, quote, typed argument, actor and safety checks still apply. No profile,
crate, dependency, model budget or execution permission was added. Existing
accepted representations retain their original encodings.

The regression exactly reconstructs r52's16 original model inputs, then builds
the previously refused Candidate/read_evidence/cancel request at7237 estimated
tokens under the original8000 limit. Its native512-byte evidence selection
matches the captured Context's actual reference source index and digest.
Changed source bytes and rehashed forged selector offers are rejected. This is
an offline view test, not resuming r52. A fresh controlled Worker additionally
captures Context after reference commitment, offers all three Candidate choices,
then records isolated trial and formal execution. Eight controlled model
responses/80000 reservations and the six original cue Episodes are independently
reopened; controlled sources and model responses are not actual learning.

Qualification: 2667 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture graph and
protocol schema gates pass. All998 compiled inputs,1441 frozen files and four
live/saved entry programs are separately pinned. Previous r48–r53 archives,
including r51's intentionally stopped check, remain unchanged.

One new real DeepSeek task ran after qualification: 24 recorded
requests, 24 accepted decisions,
240000 recorded reservations,
18 paid research reads. Process exit=2,
elapsed=53.065439s, timeout=False.
The separate public SDK reports source-read association
`{"error":"Binding","verified":false}`
and reference association
`{"paid_selections":0,"retained":0,"verified":true}`;
full-context CLI replay exit=2.
The complete outcome, candidate/trial/formal checks and material limits are in
`tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-strict-tools-diagnosis.json`.

Next: Expose the remaining original budget and a bounded reference-review decision clearly, and investigate repeated requests for source spans already supplied in the current model input. Preserve valid rereads of omitted historical text, source rejection, search and cancellation; never auto-approve source relevance, fabricate movement claims, widen budgets or resume the exhausted task. Then qualify a new implementation before one fresh bounded task.
A literal quote, reference commitment, generated candidate, stopped device or
successful simulation does not by itself prove source understanding, learned
movement, cross-task transfer or the full vision. Video, training, more bodies,
real hardware and other unmet vision requirements remain active work.


Additional r54 limits: the prior r53 full qualification failed one positive
memory-evidence preparation test because its real 141.053418 ms read exceeded
the unchanged 100 ms deadline. That original expiry and failed qualification
are preserved. The test setup now permits at most one new, separately charged
identical query after Expired, with a distinct ID, next ordinal, original limits
and original duration. It neither changes Worker production code nor repairs
an expired result; a second expiry remains a failure.

The real r54 task used all 24 calls, including 18 available reads of candidate0
from search5. Its 512-byte preview and first five paid reads covered the entire
5132-byte document by attempt10. The remaining 13 reads revisited those bytes;
attempt16 exactly repeated attempt15. Maximum reported input was
7492/8000, with no input-capacity refusal.
There were zero reviews, candidates, trials or formal executions. The final
read has no subsequent model request: whole-history source-read association
and full-context CLI replay remain Binding, not successful acceptance.
This real task never reached the post-review branch; that repair is supported
by the preserved r52 regression and the separate controlled Worker flow only.
See `tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-read-loop-diagnosis.json`.


### 2026-10-29 r55 — bounded current research decisions

The new-task model view is version38. The current research offer now exposes
original document byte coverage, the exact source span retained in this input,
and the original model-call limit, used count and balance at the last owner
receipt. The receipt is historical, not a current allowance or refreshed lease;
unknown evidence stays unknown. A latest Context is checked before using its
original limits. A newer Context usage receipt takes precedence over an older
status receipt. Each current call still costs one original reservation.

The model is told to assess the text already present, review only a useful
literal movement passage with its own idea and body adaptation, or inspect a
different candidate, search movement topics or cancel. Rereading omitted older
bytes remains possible and charged. No model action, quotation, relevance,
new search, movement candidate or completion is automatically supplied. The
unchanged typed parser, pinned-source owner, quote, trial, authority and both
safety gates continue to decide acceptance. This is a non-control projection
within existing crates: no new dependency, actuator access or budget.

A frozen regression exactly reconstructs all24 original r54 provider inputs
under their original version37, then rederives all24 new version38 views under
the same8000 estimated-input limit. Seventeen paid-read decision points check
original coverage, exact retained span and original24-call balance. A forged,
rehashed balance is rejected. The last view still retains an exact substring
of the original5132-byte document. This offline test neither resumes the old
exhausted task nor reserves another call. Version1–37 remain read-only original
encodings. The new default additionally passes the real controlled Worker
reference/Context/Candidate/trial/formal recording and public SDK verification;
its six original simulation cue Episodes are independently reopened. Controlled
sources and model responses do not prove autonomous learning.

Qualification: 2668 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1001 compiled inputs and
1444 frozen inputs, four live/saved entry programs, all helper
sources and old r48–r54 evidence are independently pinned and checked.

Exactly one fresh real DeepSeek task ran: 11 recorded requests,
11 accepted decisions, 110000
reserved tokens and 4 paid source reads. Its process exit
was 2 after 25.466113s, with timeout
False. Recorded positive outcome counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
The independent source-read association reports
`{"delivered_available_slices":4,"reads":4,"verified":true}`; source-review
association reports `{"error":"Binding","verified":false}`.
The full-context public CLI replay exits 2.
These scopes remain separate; a recording or source match is not success.

Actual details and next action:
`tmp/learning-evidence-v4-qualification-2026-10-29-r55/actual-strict-tools-diagnosis.json`.
Next: Implement a versioned reversible representation for exact duplicate review arguments and retained source text, with original frame/source digest validation and tamper tests. Reconstruct all11 r55 inputs and its refused next Context at8117/8000; the scratch lossless representation restores identical original JSON and estimates7348, but is not an accepted production codec. Preserve this failed task and all original limits, then qualify before one fresh real task toward source-grounded candidate trial/revision/formal execution and cross-task effects.
The full vision remains active: useful source-grounded creation, feedback-driven
revision, measured cross-task effects, video, training, more bodies, actual
hardware and other unmet requirements require their own implementation and
acceptance. Finite simulation and tool success do not establish general learning.


The actual r55 run made four consecutive nonoverlapping source reads, then
committed one literal review. Its quoted text is a storyboard prompt example
about standing, spinning and dancing; no measured movement/video payload was
retrieved, and the body adaptation remains model interpretation. All four paid
read deliveries verify independently. The final review has no later accepted
model input: full review association and full-context CLI replay correctly
remain Binding. There is no candidate, trial, formal action or task success.

A pure offline source-copy probe reconstructs all11 original provider inputs
exactly. The next ReadContext representation builds, but the unchanged complete
normalized-request estimate is8117/8000, so no twelfth API request is recorded.
The packed review entry repeats model_review arguments and source text already
present in the same entry/input. A separate scratch JSON experiment references
only these equal copies, restores the identical full original JSON and estimates
7348. This is a lossless counterfactual, not an implemented/accepted codec,
resumed task, allowance extension or model execution. Original source/scope,
quote and frame digests must still be validated by any production implementation.
Both old version37 helper assertion failures and their version38 successors are
retained; the full production qualification passed on unchanged frozen sources.


### 2026-10-30 r58 — reversible exact review duplicates

New tasks use model-view version39. A successful review entry may reference its
own equal proposed arguments instead of repeating model_review. If its selected
reference content exactly equals the retained literal-source message, it may
reference that same message's bytes, length and SHA. The frame records a bounded
list of affected original turns and the original packed-frame digest. Expansion
checks marker fields, original turn uniqueness, entry type, successful reference
receipt, source bytes and digests before restoring the existing literal/shared
frame. Source and authority metadata remain unchanged. Missing equality leaves
the original values literal. This adds no call, permission, source lookup,
dependency, crate, lease, automatic proposal or control-path work.

A frozen regression reconstructs all11 actual r55 inputs exactly under their
original version38. Its previously refused next ReadContext remains8117/8000
under that old codec. Version39 constructs the same decision at7390/8000 and
expands to identical original messages. Independent code restores the complete
old packed frame and verifies its digest and original source bytes. Tampered
source bytes, marker flags, duplicate turns and changed movement descriptions
are refused even after resealing the outer projected-message hash. Version1–38
recordings retain their encodings and limits; the old exhausted/failed task is
not resumed. Earlier r55's7348 estimate was scratch JSON only;7390 is the
qualified production representation including codec metadata.

The new default also runs through a controlled real Worker reference review,
fresh Context, three-choice Candidate offer, isolated trial and formal execution.
The public SDK reopens its8 decisions/80000 original reservations and all6 cue
Episodes. These controlled model/source responses are not actual learning.

Qualification: 2670 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema checks pass. 1004 compiled inputs,
1447 frozen inputs, all4 live/saved entry programs, helper sources
and old r48–r57 archives are independently pinned and verified.

Exactly one new real DeepSeek task ran: 7 recorded requests,
7 accepted decisions, 70000
reserved tokens and 0 paid source reads. Process exit=
2, elapsed=14.014957s, timeout=False.
Recorded positive counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":0,"reads":0,"verified":true}`.
Independent review association:
`{"paid_selections":0,"retained":0,"verified":true}`.
Full-context public CLI replay exit=0.
These distinct scopes are not interchangeable with task success or learning.

Actual details and material limits:
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/actual-strict-tools-diagnosis.json`.
Next: Expose original bounded search and model-call balances in the current Search/Cancel offer after no retainable document, using a validated typed original Context archive rather than positional JSON counters. Distinguish reported oversized responses from global source absence, clarify existing finite query-recovery choices, preserve the model-selected exact query and cancellation option, and add frozen r58 regression/tamper coverage. Do not resume this cancelled task, widen old budgets, automatically rewrite queries, fabricate source relevance or retry the provider; qualify a meaningful implementation before one fresh task toward grounded candidate/trial/revision/formal execution and cross-task effects.
The full vision remains active. Source-grounded creation, isolated trial and
feedback revision, exact passing-revision formal execution, measured cross-task
effects, video, training, more bodies and actual hardware require their own
implementation and acceptance. A reference, source match, stopped device or
finite simulation does not prove general learning or the whole vision.


The failed r56 whole qualification (two tests) and failed r57 whole qualification
(one test), their exact original caller/Worker source copies and the unchanged
r56 exact-test rechecks remain preserved. Both failures involved positive test
preparation assuming a timely Context delivery. The owner Prepared replies in
r56 completed after47.132959 ms and34.107334 ms, within their original100 ms
query windows; caller delivery was refused. The exact caller elapsed values
were not recorded and are not invented here. These failed whole checks are not
reclassified as passes.

After repeated evidence-mode preparation failure, only the research allowance
test fixture changed. It follows the already-existing evidence retry contract:
keep the expired receipt, reserve one new original model call and query, use a
new Context identity/ordinal and the unchanged100 ms duration, and require a
fresh Ready result. Missing sources, other refusals and a second expiry still
fail. There is no retry loop or production deadline/budget change. All other
1003 compiled inputs match r57; production source is unchanged. The subsequent
r58 complete check and independent evidence checks stand on their own.

This qualified run retained 0 actual test-preparation recovery pairs.
An unobserved branch is not claimed as exercised. Separate controlled caller
clock tests use actual Worker queries to verify one new paid recovery and
cancellation after a second refusal; their controlled timing does not prove
ordinary-host latency. See
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/context-preparation-verification.json`
and `failed-r56-verification.json` in the same directory.


Actual r58 outcome: seven accepted model calls/70000 recorded reservations in
14.014957 seconds, one public search, then cancellation and reported stationary
Stop with task_completed=false. The exact original query was
`planar dance choreography body movement sequence in:readme`. The adapter
reported two HTTP200 candidate responses with declared lengths512000 and379829
bytes, both above its unchanged65536-byte response cap; neither was fully
drained or retained as a source. No document was read or reviewed, and no
candidate, trial or formal movement was produced. One failed finite search does
not establish global absence of useful material, and model internal reasons
for cancellation are not inferred.

A separate cold probe decodes the original versioned Context archive through
its typed protocol API, validates its digest and original declaration, and
finds3 original search admissions with1 used:2 remained at that last Context.
The same receipt reports24 model calls with6 used:18 remained before the final
cancel call. These are historical balances; the task is now cancelled and none
is a current allowance or permission to resume it. Its final offer contained
only search_references/cancel_task; the review-gated research_choice overlay
was absent. Raw sizes/outcomes and query guidance were present, but no explicit
remaining-search balance was visible there. The public SDK and full-context CLI
verify the complete cancelled history (CLI exit0), not task success.

The real run therefore did not exercise successful-review duplicate expansion;
that repair is supported by exact r55 reconstruction and the separately
controlled Worker history. Next work is a versioned current Search/Cancel
balance and finite-recovery view derived from a validated typed archive, with
original failure/scope tests. Keep the exact model-selected query, old budgets
and cancellation outcome; never auto-rewrite, auto-retry or fabricate relevance.
See `actual-research-cancellation-diagnosis.json` and
`actual-original-search-budget-verification.json` in the r58 evidence directory.


### 2026-10-30 r59 — typed original research balances and finite recovery

New tasks use model-view version40. When Search is offered without Review, the
current offer exposes original search/model-call limits, used counts and checked
remainders at the latest valid Reference Context. Context ID, source task/session,
assembly time, archive version and complete original archive SHA accompany them.
The balances remain historical, unauthenticated producer assertions, not current
allowances, observation renewal or permission to resume a cancelled task. Missing,
malformed or newer refused Context produces unknown budget rather than falling
back to an older valid Context or manufacturing healthy zero usage.

The existing protocol archive now supports reopening an exact canonical body
against the whole original archive SHA. It reconstructs the same version1 envelope
and delegates to existing bounded canonical/domain validation; existing encoding
bytes remain unchanged. Capacity, altered digest, noncanonical and invalid usage
are rejected. This adds an API within the existing codec, not a protocol version,
new crate/dependency, producer authentication, source access or execution permit.
The adapter obtains counters from this typed archive rather than interpreting
positional JSON arrays. Existing local safety, scope and owner checks remain.

The new recovery view distinguishes an unsuccessful finite retrieval from global
source absence. It offers model-selected topic/field changes and explains the
existing repository-size qualifier's units/limits while preserving the exact
model-selected query, original budgets and cancellation option. No query rewrite,
retrieval, extra admission or retry runs automatically. Data/model work remains
outside control; Agents/models still own no device or actuator handle.

A frozen regression reconstructs all7 actual r58 model inputs exactly as version39.
Before its final cancellation, the typed original archive reports search3/used1/
remaining2 and model24/used6/remaining18. Version40 exposes these in the previously
missing Search/Cancel view at6596/8000
estimated input tokens. The exact query and old search/cancel schemas remain.
Tampered/rehashed offer balances and queries, changed packet bytes/digest, and a
newer unavailable Context cannot substitute false or stale information. The old
cancelled task is not resumed. A separate cold SDK probe decodes the original
archive, binds its declaration and verifies exact new body restoration. Older
profiles1–39 retain their original representations.

The version40 default also passes the controlled real Worker reference review,
fresh Context, Candidate/read_evidence/cancel offer, isolated trial and formal
execution history. Its8 controlled decisions/80000 reservations and6 original cue
Episodes are independently reopened. Controlled models/sources are not evidence
of actual autonomous learning. Earlier r56/r57 failed qualifications and the r58
qualified test-preparation correction remain unchanged; current Context delivery
and that retry fixture retain their original production limits and implementation.

Qualification: 2675 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1007 compiled inputs,
1450 frozen inputs and4 live/saved entry programs are pinned, as are all
helper sources and original r48–r58 archives (including failed checks).

Exactly one new real DeepSeek task ran: 17 recorded requests,
17 accepted decisions, 170000
recorded reservations and 4 paid source reads. Process
exit=2, elapsed=43.090178s,
timeout=False. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":4,"reads":4,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes are reported separately from task success, source understanding
and learned movement. Details:
`tmp/learning-evidence-v4-qualification-2026-10-30-r59/actual-strict-tools-diagnosis.json`.
Next: Implement a bounded reversible representation of the post-read_evidence candidate frontier, preserving exact evidence bytes, source identity, original task allowances and safety gates. Regress all17 original inputs and the8514/8000 refused frontier offline before a separately qualified fresh task; never resume or retry this exhausted task. Then require grounded candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects.

The full vision remains active: genuinely grounded creation, feedback revision,
exact passing-revision formal execution, measured cross-task effects, video,
training, more bodies, actual hardware and other unmet requirements still need
their own implementation and acceptance. Finite task/tool success is not AGI.


r59 actual frontier supplement: all17 original normalized inputs are exactly
reconstructed by an offline append-only source-copy probe, with zero new model
calls/reservations or execution. The next Candidate/read_evidence/cancel request
constructs successfully but measures34055 normalized bytes and8514 estimated
tokens against the unchanged8000 limit, and is never admitted. The final evidence
read returns512/4213 bytes of Reference JSON beginning with embedded document
text; there is no next accepted input proving delivery. Full-context public CLI
replay remains Binding; independent source-read/review associations pass within
their separate scopes. The quote concerns Rythm.js CSS translateX shake settings;
the proposed mobile-base mapping is model interpretation, not measured movement,
video understanding, training or physical learning. No candidate, trial or formal
execution occurred. Preserve this failed boundary and all original artifacts.
See actual-frontier-capacity-diagnosis.json in the r59 qualification directory.


### 2026-10-30 r60 — lossless evidence pairs and typed reviewed-reference read progress

New tasks use model-view version41. Repeated historical field/value pairs are
represented by at most64 indexed pairs with an explicit format legend. A byte-exact
Reference JSON prefix may refer to the existing bounded literal source message;
UTF-8 boundaries and JSON escaping are preserved. Restoration rejects unknown or
duplicate references, collisions, invalid lengths, altered source text, excess
depth and changed original frame SHA. The resulting historical messages restore
exactly before existing literal/shared-metadata decoding and source checks. This
is reversible model representation, not dropped evidence, payload authorization,
source authentication, current observation, extra budget or physical authority.
Only a representation strictly smaller than its original is retained.

The frozen regression reconstructs all17 original r59 requests exactly as version40.
Its next Candidate/read_evidence/cancel request remains an original refused
8514/8000 input. Version41 admits the corresponding offline view at
7925/8000 estimated tokens with unchanged tools,
task allowances and source selections. An independent decoder restores the exact
original frame, literal JSON prefix and all historical messages against original
r59 files/digests. No old task is resumed and no model call/reservation occurs in
this regression. Capacity remains a real limit, not a guaranteed task headroom.

The earlier read-progress parser only accepted legacy FetchedLearningReference
JSON. A reviewed excerpt instead carries SelectedLearningReference and a typed
LearningReferenceReview inside its retained envelope. Version41 separately checks
those types, exact quote membership, source/document identity, original Context,
manifest, query charges, time bounds and returned UTF-8 range. It then derives the
next native selector from the contiguous returned prefix: the original r59 next
offer advertised offset0 after512 returned bytes; the new offer advertises512.
The original512-byte read and all old offers remain untouched. Complete returned
ranges are not model consumption, understanding, an untruncated external source
or permission. Versions1–40 retain their recorded representations and legacy
progress interpretation. No worker/device/control path, crate, dependency or
protocol version changes.

Qualification: 2680 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1010 compiled and1453 frozen
inputs, four live/saved entry programs, verification sources, original r48–r59
archives and earlier failed qualifications are pinned. Controlled Worker review,
fresh Context, candidate/trial/formal history and six separate original cue
Episodes are independently checked; controlled models are not real learning.

Exactly one new bounded real DeepSeek task: 20 recorded requests,
20 accepted decisions and
200000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
52.258220s. Recorded positive outcome counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent read association:
`{"delivered_available_slices":2,"reads":2,"verified":true}`.
Independent review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes remain separate from semantic source usefulness, autonomous learning,
model understanding, formal simulation and physical success. Original records,
including failures or missing next-input evidence, remain intact.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r60/actual-strict-tools-diagnosis.json.
Next: Repair the Candidate decision view so original validated reviewed-reference identity, completed returned ranges and distinct artifact/excerpt/source digest roles remain explicit after reading; supply no candidate/query or new allowance. Independently isolate and repair the full Context/evidence SDK and public CLI Binding failure without rewriting old results. Regress the20 original r60 inputs, cancellation and all source/identity substitutions, then separately qualify a fresh bounded task. Continue useful movement grounding, model-created candidate, isolated trial/revision, exact passing-revision formal execution and measured cross-task effects; never resume cancelled r60.

The full vision stays active. Grounded creative motion, real feedback revision,
exact passing-revision formal execution, measurable cross-task effects, video,
training, more bodies, real cameras and physical hardware require their own
implementation and acceptance. A finite task is not an AGI acceptance test.


r60 actual outcome supplement: the one real task ended after20 accepted decisions
and200000 reserved tokens,52.258220s, without timeout. It performed one search,
two pinned source reads, one quoted review, eight available Reference-record reads,
one refused read and explicit cancellation. The8 slices exactly cover3964 bytes,
with original offsets0,512,1024,1536,2048,2560,3072,3584; every next offered native
selector advances correctly and no further native read is listed after complete
coverage. Original bytes, record SHA and all next model inputs are preserved.
This actual branch no longer terminates at the first evidence-capacity boundary.

The source is Bailando README prose about temporal coherence; the triangle/zigzag
mobile-base adaptation is a model interpretation, not measured movement, a new
policy or proof of understanding. After full record coverage the model proposed
a foreign source digest (matching neither the retained record, selected excerpt
nor complete external document digest). The owner returned SourceUnavailable
with no evidence/motion; the model then cancelled. stopped=true, stationary=true,
task_completed=false. Its internal reason and the foreign digest's origin are
not established. No candidate, isolated trial or formal execution occurred.

The selected excerpt identity is literal in input09 and once in a later slice,
but is absent as a literal reference_id in current Candidate offers after full
coverage; source_stage also becomes unknown after the first read. This is an
observed presentation gap, not proof of why the model cancelled. Repair must
preserve independently validated identity and digest roles without manufacturing
candidate cues, query choices, source usefulness, authority or additional budget.

Closed model/source-read/source-review SDK checks pass within their separate
scopes. Full Context/evidence public CLI replay remains Binding. A separate cold
public SDK probe using all4 original Contexts,9 original evidence outcomes and1
Memory outcome also returns Binding. Exact returned-byte/next-selector checks do
not establish that complete delivery/association contract. The failure remains
unresolved and unmodified for the next implementation; this is not full end-to-end
acceptance. Earlier offline helper assumptions about the foreign digest and cancel
schema, and the first standalone probe build failure, remain retained with their
corrected helper versions; none caused a provider retry or changed original data.

See actual-reference-progress-verification.json, actual-reference-identity-diagnosis.json
and actual-context-delivery-verification.json in the r60 qualification directory.


### 2026-10-30 r61 — complete-reply delivery proof and retained Candidate identity

The r60 binding failure is isolated in an append-only frozen-source inspection:
all8 prepared evidence replies are present exactly in their next accepted input,
but the old checker selects an optional compact projection absent from that input.
Bounded source windows intentionally retain complete replies for unsupported
progress formats. The corrected read_evidence delivery check accepts either the
exact original full reply or its exact reversible compact view, with unchanged
source checks, call identity and next-response acceptance. It does not add this
fallback to Context/Memory, accept partial fields, rewrite records or resume tasks.
The diagnostic's raw Context rows are not interpreted as Context API failures:
that public path first derives the distinct Context decision projection.

All146 original r60 model files are byte-exact in the regression fixture. Original
root profile41,20 decisions and200000 historical reserved tokens remain unchanged.
The full public SDK now verifies4 Contexts,9 evidence outcomes,8 available slices
and1 Memory outcome. An independent cold public SDK probe and new qualified public
CLI reopen those same cancelled originals; CLI exit=0.
The old r60 SDK/CLI Binding outcomes remain preserved, and cancellation is still
not success, understanding, new model work or physical execution. Changed content
and foreign call identity continue to fail delivery proof.

New tasks use model-view version42. The current source stage is derived from the
newest checksum/domain-validated historical Context rather than a collapsed
history frame. Candidate offers expose the typed reviewed excerpt's reference_id,
a distinct Context-record SHA, original byte extent and checked returned ranges.
The selected source is parsed through shared closed typed selection/review
validation, including literal quote membership, trust flags and query/retention
bounds. Missing, changed or newer refused Context cannot substitute stale identity.
Returned record coverage is not model understanding, current source access,
complete external-document selection, a renewed allowance or execution authority.
No candidate cues or query are supplied; original tools and schemas are unchanged.
Research-document selector guidance is omitted only from Candidate offers where
those tools are absent; exact native Context selectors remain.

The regression reconstructs all20 original r60 profile41 requests exactly. Each
new profile42 historical message and tool set is unchanged; only current guidance
and its versioned checksums differ. All20 current inputs remain within the original
8000 limit, with maximum7987 estimated
tokens. The older r59 first-evidence frontier also retains identity within the
same bound at7940 estimated tokens. Resealed identity
or artifact-digest substitutions, changed materials and newest refused Context
are rejected or explicitly unknown. Earlier scoped capacity/static-check failures
remain retained. Older1–41 views retain their exact recorded representations.

Qualification: 2685 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1015 compiled and1458 frozen
inputs, four live/saved entry programs, helpers and original r48–r60 archives are
pinned. Controlled Worker review/candidate/trial/formal and6 separate original cue
Episodes are independently verified. No crate, dependency, protocol version,
worker/device owner, control, authority or safety-path change is introduced.

Exactly one fresh bounded real DeepSeek task: 12 recorded requests,
12 accepted decisions and
120000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
27.779979s. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":3,"reads":3,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":0,"verified":true}`.
Full Context public CLI exit=0.
Actual results and limitations remain separate from source usefulness, model
understanding, learning, trial, formal execution and physical acceptance.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r61/actual-strict-tools-diagnosis.json.
Next: Implement a bounded current-tool and nonexecuting correction view that fits the original8000 limit after a schema rejection, while preserving complete native arguments, source bytes, feedback and replay. Make exact literal quotation (including Markdown) and the existing512 UTF-8 byte review bounds explicit; do not shorten/normalize a model quote, change a source/query, supply candidate cues, renew budgets or weaken membership. Regress all12 original r61 inputs and the8143-token refused frontier, plus previous Candidate identity/full-delivery controls. Then separately qualify one fresh task toward useful movement-source review, model-created candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects. Never resume ended r61.

The full embodied-intelligence vision remains active. Source-grounded creative
motion, feedback revision, exact passing-revision formal execution, measured
cross-task effects, video/training, additional bodies, cameras and real hardware
still need their respective implementation and acceptance. A finite success
cannot establish AGI or the complete vision.


r61 actual outcome supplement: the one new real task ended after12 accepted
model decisions/120000 reserved tokens,27.779979s, process exit2 and no timeout.
Three pinned source reads and one paid rejected reference review are independently
associated with their original model inputs. The actual full Context public CLI
now exits0 and verifies4 Contexts,0 Context-evidence reads and1 direct Memory read,
as well as3 research reads and1 unretained review. No retained reference,
candidate, trial, formal execution or learning result occurred. The new Candidate
identity branch is exercised by frozen regressions and controlled Worker history,
but this real task never reached that branch.

The first review's287-byte quote omits Markdown emphasis present in the original
selected source and is not a literal member. A diagnostic Markdown-removal check
matches the phrase, but source/quote bytes were never normalized or replaced;
the owner correctly returns QuotedTextNotInSelectedSource. The cited passage
concerns Evolution Strategies, while the motion adaptation is unexecuted model
interpretation, not measured choreography or a learned policy.

After the required new Context, the model submits another review with647 quoted
UTF-8 bytes against the existing512-byte limit. The tool name IS currently offered;
its parameters are invalid. The local nonexecuting schema correction is retained,
and no corresponding owner review query is dispatched. The generic correction
reason does not establish an unavailable/unknown tool. Other review text remains
within512 bytes. This distinction corrects an earlier live commentary inference.

An append-only frozen-source probe reconstructs all12 original requests exactly,
with no provider calls, reservations or execution. The next request constructs,
but is32570 normalized bytes/8143 estimated tokens against the unchanged8000
limit and is not admitted or sent. Its original rejected arguments and full
expected-tool schema feedback remain intact. This later correction frontier was
not covered by the earlier first-read/Candidate regressions. Source membership,
quote limits, task allowance and refusal outcomes must not be weakened to fit.

Next: keep current-tool/review-correction guidance bounded and explicit about
literal Markdown-inclusive quotation and512 UTF-8 bytes; omit irrelevant tool
hints or use a declared verifiable representation without dropping original
records. Do not auto-shortcut quotes, choose sources/queries, supply candidate
cues or resume this ended task. Require a fresh qualified task for any subsequent
real model attempt, then genuine candidate/trial/revision/formal/transfer evidence.
See actual-review-rejection-verification.json and actual-frontier-diagnosis.json
in the r61 qualification directory.


### 2026-10-30 r62：逐字审阅纠错与新的证据读取容量失败

本轮默认视图为43。非执行的本地参数拒绝仍保存完整原生参数和原始反馈；模型视图中的重复工具约束用原工具名、schema SHA及整帧SHA作可逆引用。仅匹配原始完整约束时压缩，恢复后逐消息核对。当前审阅提示明确逐字保留Markdown与标点、引文/想法/身体改编各为1..512个UTF-8字节。最新本地拒绝也进入纠错提示；不会回退采用更早错误，不会截断或规范化模型引文，不会续期或增加预算。

原r61的88个模型文件及12次原始输入逐一匹配；原下一次输入8143/8000，新视图为7953/8000。完整历史及工具约束准确恢复。篡改工具名、重复回合、重封校验值或伪造字节数均被行为测试拒绝。全工作区61组2688项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；公开SDK、独立命令入口及六段受控仿真Episode离线回放通过。这些是工程及受控证据，不证明真实任务已完成。

固定代码后只运行一次新的真实DeepSeek任务，原24次调用和250000预留上限保持不变。实际21次请求、21次决策和21次反馈，210000预留，49.719428秒，进程退出2且未超时。三次搜索、七次原生资料读取后，序号17的审阅调用保留了2048字节的Bailando README段落，121字节引文逐字匹配；语义相关性仍未验证。资料包含特征提取、指标评估、训练及演示生成说明，不是已提取的动作轨迹、视频理解、训练结果或舞蹈执行证据。

随后序号18的Context包含3924字节的审阅参考记录，序号19、20的调用按0、512偏移各读取512字节证据。下一次输入可构造，但32308规范化字节估算为8077，超过原8000限制，模型调用前拒绝。冻结代码的独立附加诊断逐一重建21次原始输入，未产生新预留或供应商调用，未恢复已结束任务。公开SDK核验21次决策、原始资料读取和审阅关联通过；完整Context公开命令入口退出2并返回Binding拒绝。独立完整SDK及原始解码器诊断显示，序号20的最后证据回执没有后续已接受的请求/响应，不能证明该段已被模型消费；原require_next约束正确拒绝，不补造消费记录或放宽校验。封存助手v1错误预期CLI退出0而失败，原脚本和失败日志保留，v2按实际拒绝事实记录。实际走到了候选阶段的来源身份提示，但没有提交类型化候选、没有试演、正式执行、新动作或学习成果。

证据目录：`tmp/learning-evidence-v4-qualification-2026-10-30-r62/`，含`review-correction-verification.json`、`actual-strict-tools-verification.json`及`actual-evidence-frontier-verification.json`。下一步修复后续证据读取历史的容量，并核对完整任务剩余预算；保留原文、原生参数、来源和失败结果。目标继续为参考驱动的自主候选、隔离试演、反馈修正、准确版本正式执行及跨任务效果；视频、训练、更多身体、相机和实机仍需独立实施与验收。整体愿景保持未完成。


### 2026-10-30 r63：候选调用预算、逐字片段复用与新的容量边界

本轮默认视图为44，新增候选阶段的历史原始调用余额。最新类型化Context与原始调用序列必须一致；异常或失效Context不回退到旧余额，不补足次数。无失败情况下，候选→Context→试演→Context→正式执行至少需要五次调用；提示是历史信息，不授予权限，也不保证试演成功。原r62进入候选时剩五次，额外读取后只剩三次；新提示明确显示这一差额。

历史证据片段仅在与现有原文JSON转义表示的对应字节范围完全相同、原偏移一致时使用可逆引用。记录仍保留完整原生参数、反馈与资料；全帧校验、UTF-8边界、长度/偏移上限、重复字段及篡改检查不放宽。原r62的157个模型文件、21次原始输入和终止位置保持不变；新表示将旧8077/8000输入降至7987/8000。旧任务没有复活，最后一段没有后续已接受输入这一事实保持不变。

全工作区61组2691项测试零失败、零跳过，格式、编译、严格Clippy、协议及架构检查通过；1021个编译输入、1464个冻结输入和四个运行入口核对一致。公开SDK、独立命令入口、受控六段Episode及新预算/片段原始记录核验通过。独立验收曾因漏复制一个辅助脚本而停止；原失败日志保留，补齐已封存版本并核对引用依赖后，仅继续未完成检查。没有修改生产代码或重新运行真实任务。

固定代码后只运行一次新的真实DeepSeek任务：17次请求、17次决策和17次反馈，170000预留，45.339187秒，退出2且未超时。一次搜索、六次资料读取后，序号12的审阅调用保留2048字节README摘录；引文逐字匹配，但语义相关性未验证。摘录讨论遗传算法的基因、编码、适应度及选择，不能当作已提取的舞蹈轨迹、视频理解或训练结果。

序号13的Context包含4042字节参考记录；序号14、15、16的证据读取偏移分别为0、1024、2048，读取1024、1024、512字节。新调用预算分别显示剩余10、9、8次。下一次输入仍剩七次调用，但32176规范化字节估算为8045，超过原8000限制，在新供应商调用前被拒绝。冻结代码的只读诊断逐一重建17次原始输入，无新增模型调用、预留或执行。

真实资料读取和审阅的公开SDK核验通过；完整Context公开命令入口退出2并返回Binding。原始解码器诊断确认四次Context和前两段证据准确进入后续已接受输入，最后一段没有下一次请求/响应，不能宣称已消费。另核对到：模型提出的movement_idea和body_adaptation在序号13输入仍可见，进入候选阶段的14至16输入后不可见。模型继续读取的内部原因未知，不能据此推断其动机。

本轮没有类型化候选、试演、正式执行、新动作或学习证据。下一步保留有来源的原始审阅想法与身体改编作为候选工作材料，并在原预算内处理参考记录跨越原文字节范围后的容量；需明确区分模型解释、源资料及当前授权，不能通过截断、补写候选或续期制造成功。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r63/`中的`candidate-budget-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-budget-verification.json`及`review-working-material-visibility.json`。原始检查助手v1错误假定第三段也是1024字节，失败脚本和日志保留；v2绑定实际512字节及其原始范围。完整愿景、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r64：候选工作材料、可逆字节表与真实取消

本轮默认视图为45。仅在最新类型化Context与原始审阅调用、资料身份逐项一致且当前提供候选工具时，显示模型原来的movement_idea和body_adaptation；明确标为模型解释，不是源资料、候选或执行权限。历史字节表采用有界、可逆的四字节到五符号表示，原文及原生参数不变，恢复整帧校验不放宽。当前提示根部的execution_authority:false覆盖整份提示；仅省略其下完全相同的重复false，工具契约、访问和新鲜度字段保持不变。

原r63的127个模型文件、17次原始输入及8045/8000终止位置逐一重建；新输入为31933规范化字节、7984/8000，完整历史可精确恢复。工作材料与原始模型调用及Context一致；改动字节表、重封伪造工作材料或提供失效最新Context均被拒绝。旧任务没有重启，原最后一段未证明消费这一事实保持。全工作区61组2695项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；1025个编译输入、1468个冻结输入及四个运行入口参与封存核对。公开SDK、命令入口及六段受控仿真记录独立核验通过。这些受控结果不代表真实任务已创作或学会动作。

固定代码后只运行一次新的真实DeepSeek任务。实际10次请求、10次决策、10次反馈，100000预留，17.121559秒，进程退出2且未超时。序号4搜索后，序号6、7、8读取同一README的512、1536、2560偏移，各1024字节；序号9调用原生空参数cancel_task，回执stopped=true、stationary=true、task_completed=false。最大估算输入7489/8000，取消输入7481/8000；这次没有容量拒绝。没有审阅、类型化候选、试演、正式执行或新运动，因此真实任务未进入新增候选工作材料路径。

公开SDK核验10次决策/反馈、三段实际资料交付及零次审阅关联；完整Context命令入口退出0，核对三次Context与一次直接Memory查询。此处是本轮取消历史的完整记录核验，不是任务成功、物理真值或学习证明。74个原始模型文件、18个原始Worker文件及独立副本保持不变。当前后端仍仅覆盖GitHub仓库/README；这次读取包括配置和进化算法介绍，不能作为已提取的动作轨迹或训练结果。

取消时搜索、读取、审阅和取消工具仍全部提供，原三次搜索仅使用一次，仍有两次未用；原24次模型调用未耗尽。模型没有给出可观察的取消原因，不能据此推断其动机。检查到现有搜索余额提示仅在“提供搜索且不提供审阅”时显示；这次两者同时可用，当前提示没有明确列出原搜索余额。这是提示覆盖缺口，不能宣称已经解释或修复真实取消。下一步在既有边界内，为参考阶段的可选搜索补齐有来源的历史原额度和有限来源范围提示，不选择模型的查询、来源或动作，不强制继续，不放宽取消、原预算或最新Context校验。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r64/`中的`candidate-material-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-options-verification.json`。完整愿景、可用动作资料、参考驱动候选、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r65：参考阶段搜索余额与真实证据读取预算失败

本轮默认视图为46。在参考阶段同时提供搜索与审阅时，新增原始最新类型化Context的历史搜索余额、Context身份、归档SHA与组装时间，并声明当前仅覆盖GitHub仓库/README及原单页/两候选配置。提示不验证当前权限、可用性或语义，不更新额度，不替模型选择查询或限制取消。失效或错误的最新Context保持未知，不回退采用更早余额。旧45及更早记录仍按原版本重开，原生工具契约和历史消息保持。

原r64的74个模型文件、10次原始输入和原取消结果精确核对；新最高估算7680/8000，取消前输入7673/8000，原7481/8000取消输入未被改写。重封伪造余额、无效及被拒绝最新Context均被拒绝。全工作区61组2697项测试零失败、零跳过，模型适配模块393项通过；格式、编译、严格Clippy、协议、架构及独立验收通过。1028个编译输入、1471个冻结输入与四个运行入口参与封存核对。受控试演/正式执行记录不等于真实模型已学会动作。

固定代码后只运行一次新的真实DeepSeek任务：21次请求、21次决策、21次反馈，210000预留，62.183192秒，退出2且未超时。实际三次搜索、三次资料读取、一次审阅；新增搜索余额提示出现在两次输入中，原始审阅想法与身体改编出现在五次候选阶段输入中。模型选择这些工具的内部原因未知，不能由单次任务归因于提示变化。原三次搜索及24次模型调用限制未增加。

序号14审阅保留RoboMimic_Deploy README的2048字节片段（偏移1536，完整文档6898字节）。98字节引文逐字匹配“Charleston dance routine”表格行；原模型想法和身体改编有来源关联，但表格标题及部署介绍不是已提取的动作轨迹、视频理解、训练结果或语义理解证据。序号15的Context包含3801字节参考记录。序号16至20按0、512、1024、1536、2048偏移各读取512字节证据；五次候选输入中都保留原始工作材料，并显示原剩余调用8、7、6、5、4及无失败至少五次的完成路径。没有类型化候选、试演、正式执行、新运动或学习成果。

下一次输入可构造，32555规范化字节估算为8139，超过原8000，在新供应商调用前被拒绝；此时剩三次调用，已少于候选→Context→试演→Context→正式执行的名义五次。冻结副本逐一重建21次原始输入，没有新预留、供应商调用或执行。最后片段跨越可复用的原文JSON前缀进入记录元数据，原来源、偏移及完整反馈不改写。

公开SDK核验21次决策/反馈、三段实际资料读取和一次审阅关联。完整Context SDK与公开命令入口均保留Binding拒绝；原始解码器观察确认七次Context与前四段证据准确进入后续已接受输入，最后序号20没有下一次请求/响应，不能宣称已消费；也不据这次提前拒绝另行宣称完整Memory来源核验。159个原始模型文件、42个原始Worker文件及副本保持不变。

首轮离线核验因300秒观察上限停止，原脚本和失败日志保留；确认进程已终止后，仅用同一固定程序在900秒只读观察上限下重新核验，原真实任务期限、调用和预算完全不变，没有重跑供应商。完整交付诊断首轮缺少源码副本而编译停止，失败脚本/日志保留；从本轮冻结源码补齐副本，仅增加两处观察日志，原require_next与校验逻辑保持。

另核对到：证据工具上限4096字节，原示例及模型本次选择均为512。整份3801字节记录的无损尺寸原型保留原始LF，但当前原型仍大于8000；它使用构造回执，仅是非执行尺寸测算，不能作为有效请求、消费或执行证明。下一步先明确参考记录包装与当前创作材料的角色，并对照真实Worker契约证明完整包装读取不是候选提交前提；继续研究有界表示与完整路径调用成本，不能增加原预算、补写模型动作或复活旧任务。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r65/`中的`reference-alternatives-verification.json`、`actual-strict-tools-verification.json`、`actual-reference-alternatives-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-budget-path-verification.json`。完整愿景、可用动作资料、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r67：工程验收通过，真实创作仍因读取历史容量停止

引用记录角色说明已实现为视图47，受控原始历史重建、防篡改及Worker候选→试演→精确修订正式执行契约通过。r66完整测试的一次原生延迟失败保留；r67只调整成功路径的非实时测试部署为启动前100毫秒，默认20毫秒拒绝、生产限制及原期限不变。重新61组2699项零失败、零跳过，格式、编译、严格Clippy、协议、架构和独立核验通过。旧Memory核验脚本对测试文件逐字不变的假设停止过，原失败及版本化差异核对均保留，没有因此调用供应商或改动生产代码。

唯一真实任务16次调用、160000预留、36.434276秒，下一输入8198/8000被拒绝，未超时。实际两次搜索、八次读取25005字节README，前七段有后续已接受输入逐字交付，末段无下一请求/响应。SDK完整资料交付和公开命令入口保留Binding；116个模型文件、26个Worker文件及副本不变。无审阅、候选、试演、正式执行或新运动，候选角色新提示未被实际使用。

下一步处理历史资料重复原文占用当前上下文的问题，并继续要求真正有用的动作来源、模型自主创作、反馈修正和跨任务效果。阶段A/B的受控契约不能代替真实创作成功；视频、训练、更多身体、相机和实机仍待独立验收，完整愿景保持未完成。证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r67/actual-reference-capacity-path-verification.json`及该检查点完整验收记录。


### 2026-10-30 r69：历史空搜索引用与真实任务取消

默认视图48以原日志SHA、原时间、状态和完整零结果页生成可恢复的历史摘要；当前资料与原生工具不变。受控原r67超限输入从8198降至7888/8000，原任务不恢复，缺少后续响应的交付仍拒绝。r68全量2702通过、1失败且未调用供应商；r69仅修复既有cfg(test)矩阵对macOS已断开连接关闭的误报，并加强五种非法请求的ProtocolState断言。生产逻辑、权限和期限不变。

全量61组2703项零失败、零跳过，所有工程与独立检查通过。一次真实DeepSeek任务23次调用、230000预留、52.817681秒后取消，输入最大7677/8000；十二次资料读取中五次重复既有范围，没有审阅、候选、试演、新动作或学习成果。公开SDK与完整命令入口核验五次Context、一次Memory及十二段资料关联；新空搜索引用在五个真实输入核验。完整文档消费、语义相关性及整体愿景仍未证明。165个原始模型文件、33个Worker文件与副本保持不变。

下一步核对参考阶段资料选择及完整路径调用成本，推进有用来源、模型候选、试演修正、正式执行和跨任务效果。详见docs/audit-0.9-learning-context-model-projection.md及tmp/learning-evidence-v4-qualification-2026-10-30-r69/；视频、训练、更多身体、相机和实机继续未完成。
