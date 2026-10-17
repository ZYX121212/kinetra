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
