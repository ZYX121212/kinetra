# World-bound motion implementation audit

Date: 2026-10-02. Status: local World owner execution and simulation qualified;
session-bound World admission, public framing/routes and simulated execution are
qualified, including trusted argument/profile discovery. Unified publication/execution
Episode evidence remains in progress. Entries below retain chronological
qualification scopes; the latest owner section supersedes earlier remaining-work
statements for owner dispatch and local simulation only.

## Approval and scope

The project owner explicitly replied “认可，按方案实施” to the World-bound
motion proposal. This authorizes its three modules and coordinated domain,
semantic, owner-execution, protocol/replay and simulation changes, with no new
dependency or crate. The separate host replay proposal remains unapproved.

## Implemented domain and owner-local preconditions

`WorldEntitySelection` privately retains one complete validated record and its
exact scene revision. It does not establish catalog membership/authenticity or
refresh observation/validity time. `WorldMotionIntent` is a distinct typed intent
accepting only point landmarks, deriving its target from retained geometry.
No `From`/conversion to coordinate `MotionIntent` or actuator command is exposed.
Constructing an intent is not runtime authority or evidence of current freshness.

The approved orchestration `world_motion` module adds a configured control frame
and validated confidence threshold, plus a projection captured from the local
catalog. Capture is bounded by catalog capacity; it clones no full scene or bulk
payload. Evaluation compares exact revision and complete retained record,
requires same-clock current validity (exclusive expiry), then enforces exact
control frame and inclusive minimum confidence. All evaluation is read-only and
constant work for one selected record. A result is evidence at the supplied
owner time, not a reservation against future scene changes or collision proof.

The module has no device, model, transport, service query, queue or dispatch API.
It is not yet connected to admission, per-command checks, stop settlement or
final verification. Coordinate motion remains unchanged. No successful World
execution is exposed by these prerequisites.

## Verification

Behavioral coverage includes every supported/unsupported class and point/box
combination; full selection preservation and geometry-derived target; equal
confidence acceptance; exclusive expiry; before-observation/foreign clocks;
changed revision; absence; geometry/frame/confidence record substitution; and
configured frame/low-confidence rejection without target transformation.

All required macOS gates passed: fmt check, workspace/all-targets check,
Clippy with denied warnings, and workspace/all-targets tests. Full tests:
**1,368 passed in 31 groups**, zero failed or ignored, with native ONNX enabled
using the existing qualified local library. Architecture metadata passed for
12 crates. No Linux rerun is claimed. Logs:
`/tmp/kinetra-world-motion-initial-{fmt,check,clippy,test}.log`.
The core targeted test also passed in
`/tmp/kinetra-world-motion-domain-targeted.log`.

The core modules remain below 500 lines; the new owner-local module is 283
lines including behavioral fixtures. Existing dependency direction/metadata is
unchanged. No unsafe Rust, new dependency, lockfile change or actuator access.

## Remaining required delivery

- Distinct World skill/invocation and bridge preserving immutable selection.
- Local Agent admission and framed protocol retaining the complete evidence.
- Owner admission, every non-stop dispatch and final verification rechecks.
- Invalidation settlement through bounded stop independent of World freshness.
- Geometry-complete, capacity-safe event ordering and reviewed wire version.
- World-aware causal replay and negative mutation/ordering coverage.
- Actual serialized Agent-to-simulation execution and observed outcome/replay.
- Actual camera/native perception remains a separate original product gate.

Earlier Zenoh artifacts and Linux full-workspace evidence predate these source
changes and cannot be reused as current-source qualification without rebuilding
and validating the complete source inventory. The full goal remains active.


## World Skill and bridge implementation

The approved semantic `world_motion` module now provides a typed invocation
containing the complete selection, a side-effect-free `WorldMoveToSkill`, and a
bridge/request retaining `IntentProposal<WorldMotionIntent>`. No coordinate
request conversion or device/permit operation is available on this path.
The bridge derives device scope from the registered capability, never a caller
replacement. This runtime-only request is not an Agent device handle.

The skill validates point-landmark profile, clock, exclusive freshness, exact
configured frame and minimum confidence. The invocation deadline must be at most
the selected entity and capability exclusive validity deadlines; equality is
allowed but proposal/request eligibility remains strictly before the deadline.
Rejected deadlines are not silently shortened or freshness rewritten. The bridge
independently rechecks both validity horizons, profile, current request time,
capability availability and local registration, including proposals constructed
through the generic semantic context rather than this skill.

Static profile/freshness checks are shared with owner-local evaluation. The
static check explicitly does not compare current catalog membership; owner-local
complete-record/revision rechecks remain mandatory at execution. No successful
World execution endpoint or Agent discovery registration is exposed yet.

Seven targeted World motion tests passed (four semantic, three owner-local).
Behavioral cases retain all immutable identities/selection, exact derived scope,
inclusive deadline horizons and confidence, exclusive request deadline, direct
proposal bypass attempts, foreign clock, frame mismatch, absent registration
and request-before-proposal rejection. Full macOS gates passed again with
**1,372 tests across 31 groups**, zero failures/ignored, native ONNX enabled.
Architecture metadata passed 12 crates. Logs:
`/tmp/kinetra-world-skill-{targeted,fmt,check,clippy,test}.log`.
The semantic module is 445 lines including tests; no new dependencies/lockfiles,
unsafe Rust or physical actuator access were introduced. No Linux run is claimed.

The earlier remaining-delivery Skill/bridge item is now implemented as a contract
prerequisite. Agent admission/protocol, owner dispatch/verification/stop settlement,
World event ordering/wire revision and causal replay remain unfinished. The next
execution work must record complete World selection/check evidence before
movement and must not expose a coordinate escape while World requests are active.


## Complete World decision events and atomic admission prefix

Core now defines a fixed-size `WorldMotionCheck` with immutable selected intent,
check stage (admission / exact action ID / verification), registered frame,
confidence threshold, current revision and complete current record or explicit
absence, decision instant and derived Allowed/Denied result. It computes typed
scene change, absence, record replacement, invalid time, exclusive expiry,
frame and confidence failures. Callers cannot supply or overwrite the result.
All core fields have documented accessors; there is no bulk payload or device.

`WorldIntentProposed` records the complete typed semantic proposal.
`WorldMotionChecked` records intent identity and complete decision evidence.
Event construction binds the proposal's embedded execution identity and rejects
recording before a check's authoritative instant. The event kind/time mappings
are explicit; these are separate from compact publication events that omit
geometry. They do not retrofit omitted geometry into historical publications.

Owner-local profile evaluation now derives the same immutable core check and
maps its failure to the existing typed runtime errors. The static skill check
uses the selected record itself while explicitly not claiming current catalog
membership. The owner recording method lives in the approved orchestration
module: `WorldMotionSkillRequest::record_admission_check` validates request-to-
check timing, constructs SkillInvoked / CapabilityEvaluated / WorldIntentProposed /
WorldMotionChecked, and appends all four with loss-free `record_batch`. Failure
preserves retained events, sequence and loss exactly; it never overwrites history.
Denied checks are observable, and recording success does not activate authority
or mean the check allowed movement.

Behavioral tests cover allowed and denied complete prefixes, preserved selected
and current geometry/provenance, exact scene, event execution mismatch, record-
before-check rejection, check-before-request rejection, insufficient empty
capacity, and a full recorder retaining its original complete prefix and sequence.
Core checks cover admission, action-linked command and verification stages with
exclusive expiry. Existing profile denial tests now exercise the derived core
check through owner evaluation.

All required macOS workspace/all-targets gates passed again: fmt/check/Clippy
with denied warnings/tests. **1,374 tests in 31 groups**, zero failures or
ignored, native ONNX enabled. Metadata checks passed 12 crates. Logs:
`/tmp/kinetra-world-check-evidence-final-{fmt,check,clippy,test}.log`.
No Linux run is claimed. Module sizes were assessed: motion.rs remains a domain
contract module; semantic world_motion.rs exceeds 500 mainly due to behavioral
fixtures. Owner recording belongs to the orchestration module rather than the
semantic transformation implementation. No new dependency/lockfile/unsafe code.

These new core events currently hit the explicit UnsupportedEvent branch in the
existing protocol encoder. No wire tags, schema/version or generated DTO changed,
and no serializer silently converts them to coordinate or compact events. World
causal replay and the owner execution API are still unfinished; no World command
can be dispatched through the new contracts yet. Next delivery must implement the
reviewed wire/version/legacy policy and World causal validation before exposing
successful execution. The full original vision remains active.


## World wire evidence and explicit legacy stream policy

Private protocol **1.29** adds independent event tags **60** (WorldIntentProposed)
and **61** (WorldMotionChecked). Previous tags are unchanged; live exact-version
headers reject previous peers. Complete small record geometry/class/confidence,
source/version/observation/validity, scene selection, command-stage action ID,
configured control frame/threshold and current record or absence survive encoding.
Point and box records are representable; selected motion still requires a point
landmark. Confidence and box extents have explicit presence, avoiding implicit
security-relevant zero defaults. Identifiers and time/geometry/value contracts
are validated before creating domain records.

World proposal encode and decode both reject expiry at proposal time and a
deadline extending entity or capability validity. The World check decoder
reconstructs the typed intent and independently computes its decision from all
retained fields. Omitted/unknown or inconsistent wire decisions are rejected;
underlying InvalidTime details are derived from the recorded clocks/timestamps.
This proves internal consistency, not publisher authenticity or integrity against
an attacker who changes every mutually consistent field. Trusted profile and
selection joins still belong to causal replay and owner execution.

Incremental stream version is now **4**. The normal reader accepts exactly 4 and
never automatically interprets version 3. A distinct explicit
`LegacyEpisodeStreamRecovery` reads version 3 for diagnostics, preserving checksum,
canonical encoding, identity/time/count/size constraints and unfinished/torn-tail
status. It has no writer, resume, upgrade or archive-conversion API. Both new
World event kinds are rejected even under a checksum-consistent forged version-3
envelope; no missing World check is synthesized. Mixed versions are rejected.
The sealed archive envelope remains version 2 with canonical event DTO bytes;
older strict readers reject unknown event tags rather than reinterpreting World
motion as coordinate motion. Framing/footer completeness is not causal replay or
proof of physical success.

The public Agent schema and its invocation surface remain unchanged in this
step. No World execution, physical actuator or host-mode interface is exposed.
World causal replay and owner execution remain required next steps; their absence
is not excused by DTO roundtrip or stream completeness.

### Actual verification

The existing qualified `libprotoc 35.1` and pinned prost-build 0.14.4 regenerated
all DTOs through the explicit generator. Its subsequent read-only gate verified
all four committed generated files byte-for-byte. Compiler path/version/binary
hash are retained in `/tmp/kinetra-world-wire-compiler.json`; no fresh download or
new archive-provenance qualification is claimed. The updated control schema SHA
is `ad975c0c545d6da509703aee4c6752c249cd2932264f274c45e9c4ed86d8798e`.
The schema digest constant and protocol provenance document were updated.

Behavioral cases cover all three stages and every derived denial, including a
complete substituted box record. Mutations include false/unknown/omitted
outcome, changed current scene/record, missing/nonfinite threshold, invalid frame
ID, missing stage/confidence, and deadline/expiry changes. World proposal cases
cover complete roundtrip, missing/unsupported selected class, invalid identity,
expired proposal and extended selection/capability deadlines. Legacy cases cover
complete/prefix reads, no current-reader fallback, mixed/current-version rejection
and new World evidence under forged old framing.

Required macOS fmt/check/Clippy with denied warnings/workspace all-targets tests
passed. **1,379 tests in 31 groups**, zero failed/ignored, native ONNX enabled.
Generation log: `/tmp/kinetra-world-wire-generation.log`.
Full gate logs: `/tmp/kinetra-world-wire-final-{fmt,check,clippy,test}.log`.
Metadata checks passed 12 crates. No Linux run is claimed. No dependency,
lockfile, unsafe Rust or new crate/module boundary changed; conversion helpers
stay in the existing evidence DTO mapping module, whose size is a mapping
exception. The prior UnsupportedEvent limitation is superseded for these two
World events only, not a claim of completed World causal replay.


## Exact World command witness (private protocol 1.30)

The replay review found that existing motion `PolicyProduced`, `PermitUsed` and
`Dispatched` evidence retains identity and safety lineage but not actual
`MotionAction` values or the geometry-derived target. That is insufficient to
prove that a movement command followed a matching World check, distinguish a
Stop from movement, or detect target substitution. It must not be treated as a
complete World command proof.

Added `WorldCommandPrepared` with intent/action identifiers, the exact target,
actual Stop or planar velocity, and authoritative preparation time. This is
small fixed-size domain evidence; it neither grants authority nor exposes a
successful World execution interface. The target frame and device velocity frame
are independently preserved, since map targets and body-frame control may
legitimately differ. Comparing the target with the retained selection and joining
all identities, command safety, finite permit use, check freshness and dispatch
remains the replay/execution implementation's responsibility.

Private protocol 1.30 adds tag 62 without reusing existing tags. Stream version 4
and sealed archive envelope version 2 remain unchanged. Exact live-version
negotiation rejects prior peers; the explicit version-3 read-only diagnostic path
rejects this event too, including under a checksum-consistent forged old envelope.
Pinned libprotoc 35.1 regenerated all four DTO files. The control schema SHA is
`94872dc190afae92ddaf17a51fdfabcf7a606c33012ce2a1e1aae0e6cef6a72e`.

Tests roundtrip both action forms with different World/device frames and reject
missing target/action/time/identifiers, invalid identifier lengths, nonfinite
pose or velocity, preparation after recording and foreign preparation clocks.
The legacy-reader test exercises both a World check and a Stop witness under
forged version-3 framing. A valid witness alone remains unqualified: it can be
internally well-formed while naming another target or action, which causal replay
must reject against independently retained preceding evidence.

No dependency, lockfile, crate or module boundary changed. Public Agent invocation,
actual World command gating, denial-to-Stop settlement, measured World outcome and
causal replay remain unfinished. No hardware dispatch or Linux qualification is
claimed by this evidence-only step.


Validation for this step: macOS required fmt/check/Clippy with warnings denied and
workspace/all-targets tests passed, **1,381 tests in 31 groups**, zero failed or
ignored, with the existing qualified native ONNX library enabled. Byte-for-byte
regeneration checked all four committed DTOs; architecture metadata passed for
12 crates. Logs: `/tmp/kinetra-world-command-{fmt,check,clippy,test,generation,metadata}.log`.
The earlier initial generator build attempt exposed the ordinary bootstrap
ordering issue (new mappings referenced DTOs not yet generated); the existing
qualified generator executable regenerated them, after which the rebuilt
source-based generation check and all gates passed. No compiler workaround or
hand-edited generated DTO remains.


## World causal replay and explicit invalidation (private protocol 1.31)

Implemented the approved `runtime/src/replay/world_motion.rs` child within the
existing causal machine. `WorldReplayConfig` supplies independent trusted World
frame/confidence and measured-motion tolerances. `CausalReplay::replay_world`
retains the complete typed proposal without converting it to a coordinate
proposal. Ordinary replay rejects World proposals without trusted configuration;
a configured stream without a World proposal is rejected. Prefix summaries
retain their actual phase and are not terminal proof.

Admission must be checked before finite permit activation, while request and
authority events may precede the local check. Each movement consumes a fresh
matching command check; its prepared action/intent identities and exact target
join the existing consumed permit and later dispatch. Proposal/selection expiry
is exclusive at movement preparation and dispatch. The finite permit may retain
a later Stop reserve, since freshness loss must not disable bounded Stop.
The check comparison includes the immutable full selected record/revision and
independently configured profile, rather than trusting a decoded Allowed flag.

Denied checks are sticky and enter termination-pending with the exact admission,
command or verification stage. Added `FallbackTrigger::WorldPrecondition` and
`ExecutionFailureReason::WorldPreconditionFailed` so this cause is not disguised
as policy failure. Original World-failure terminal evidence after activation
requires a verified Stop; honest later fallback-failure receipts retain the
existing failure path. Stop verification checks actual settled velocity, does
not require arrival at the invalidated target, and cannot become task success.
Normal outcome verification requires a current final check at its assessment
time and recomputes arrival/settled motion from the exact retained ACK and
observation using external tolerances. Geometry/frame, provenance, revision,
clock, validity and action substitutions are rejected.

Private protocol 1.31 adds fallback enum value 10 and failure reason value 17;
existing numeric tags/values are unchanged. The control schema digest is
`f4b027f5b8939e8ae7305311c1011187e24bad18433a081b3c72b9d4302481d4`.
Pinned libprotoc 35.1 reproduced all four DTOs byte-for-byte. The explicit
version-3 diagnostic reader rejects both new enum values inside older event
variants as well as the three World event kinds under forged old framing.
Public Agent schema, stream version 4 and sealed archive envelope version 2
remain unchanged.

Nine synthetic behavioral replay tests cover full shared authority/safety/permit
logs, arrival, denial-before-activation, expiry with later verified Stop,
per-command check consumption, changed configured thresholds/frame, consistently
rewritten record/selection checks, missing/duplicate/substituted commands, false
arrival or Stop conclusions and admission ordering. These logs are fixtures;
no actual World executor/device dispatch or World Agent invocation is delivered
by them. Replay proves consistency of recorded owner observations, not publisher
authentication, unrecorded scene changes or collision freedom.

The module is about 540 lines with one responsibility (World replay joins);
phase/boundary/outcome helpers remain private and no new dependency/crate was
added. Existing parent wiring and trigger/terminal matching remain shared.
Large sequential test fixture DTO blocks use the documented fixture exception;
production logic has no broad size lint exemption or bare unwrap.

Validation before the following admission-recording change: required macOS
fmt/check/Clippy/all-targets tests passed, **1,390 tests in 31 groups**, no failures
or ignored tests, existing native ONNX enabled. Logs:
`/tmp/kinetra-world-replay-final-{fmt,check,clippy,test,generation,metadata}.log`.
Metadata passed 12 crates. Linux core/runtime/protocol locked/offline all-targets
check and **761 tests in 10 groups** passed. Logs:
`/tmp/kinetra-world-replay-linux-{check,test}.log`.
Source manifest: `/tmp/kinetra-world-replay-linux-source-manifest.json`, 298 inputs.
The owned network-none/private-IPC/read-only-source-and-registry container was
stopped and removed; exact-ID absence is retained in
`/tmp/kinetra-world-replay-linux-cleanup.json`. The driver's initial final assertion
incorrectly expected capitalized `No such object` while Docker returned lowercase;
authoritative reinspection confirmed absence and the diagnostic condition was
corrected, without rerunning successful qualification commands. No Linux fmt,
Clippy, native ONNX, full-workspace or real hardware result is claimed by this
three-package Linux run.


## Producer admission ordering: original request before owner check

Reviewing the actual producer against the new causal validator exposed a timing
gap in the earlier four-event helper: the owner check can occur after request
receipt, so subsequently appending `Requested` with the original intake timestamp
would put causal evidence backwards. Refreshing that timestamp or weakening the
replay time checks would conceal the original intake rather than fix the log.

`WorldMotionSkillRequest::record_admission_check` now atomically records **five**
events: SkillInvoked, CapabilityEvaluated, WorldIntentProposed, Requested, then
WorldMotionChecked. Its event-ID array is correspondingly `[EventId; 5]`. The
request retains its immutable original receipt time and the bridge-derived
capability/device/intent/principal scope. The check retains the later actual
owner decision time. The method documentation warns execution integrations not
to append a duplicate Requested event after this batch. This supersedes the
earlier four-event producer contract, not historical evidence already audited.

The producer's allowed and denied outputs themselves now pass
`CausalReplay::replay_world`, rather than relying only on manually constructed
replay fixtures. Allowed admission remains a Requested prefix until authority,
intent safety and permit activation occur; a denied prefix remains
TerminationPending. Neither is a qualified physical outcome. A capacity of four
rejects the entire five-event batch without changing history, sequence or loss;
five records the complete batch. Full-history and pre-request-check-time failure
cases preserve prior state. Tests explicitly compare the original request time
with the later check time and all bridge-derived request identities.

Current validation after this producer change: required macOS fmt/check/Clippy
with denied warnings/workspace all-targets tests passed, **1,390 tests / 31
groups**, zero failures/ignored, existing qualified native ONNX environment
enabled. Logs: `/tmp/kinetra-world-admission-{fmt,check,clippy,test,metadata}.log`.
Metadata passed 12 crates. Current Linux core/runtime/protocol locked/offline
all-targets check and **761 tests / 10 groups** passed, no failed/ignored tests.
Logs: `/tmp/kinetra-world-admission-linux-{check,test}.log`; source inventory
`/tmp/kinetra-world-admission-linux-source-manifest.json` retains 298 unchanged
inputs. Exact owned container
`6b397185711fb168e789b0c496eef1a2256a0dd828ec4e8ae184c87c278eb8bc` was stopped,
removed and confirmed absent. No Linux formatter, Clippy, native ONNX or full
workspace run is claimed by this affected-package check. No wire/schema/dependency
change was made after protocol 1.31 qualification.

Actual World owner dispatch, loss-safe check/command recording at every physical
write, final verification gating in that executor, public Agent invocation and
complete World simulation still remain to be implemented and qualified. The
full camera/model/World/Agent/Skill/hardware product vision remains unfinished.

## Actual trusted World owner execution and measured simulation

The approved orchestration module now exports `WorldMotionExecutionOrchestrator`
with a private ordinary executor. A bridge-derived World request remains bound
through trusted authority, intent safety, finite permit, policy, command safety,
sole-device dispatch and observed outcome. No public World-to-coordinate request
conversion or mutable inner-executor access is exposed. Intent clamping that
would change the exact selected target is rejected before permit activation.

The owner records the semantic prefix once and the original Requested time,
checks the accepted local projection before permit activation, before each
selected command, and again at the actual device dispatch timestamp. Checks
retain complete selected/current evidence. A later same-action command check
is accepted by replay only at the handoff boundary with strictly increasing
check time; duplicate and cross-action reuse remain invalid. The actual action
and exact World target are recorded before each normal or fallback write.
Original task expiry is exclusive and enforced independently of longer entity,
policy, authority or permit validity. Replay accepts the corresponding original
World task expiry at activation and at the exact Supervisor boundary.

Selection denial dispatches controlled Stop and retains World task failure.
Stop does not require fresh World evidence. Normal Stop reserves a final finite
permit use for invalidation racing final assessment. Success requires both a
still-current World selection and measured arrival/stationarity. A rejected
selection cannot resume movement after a partial error; cancellation remains the
available controlled recovery. Invalid final timing is rejected before writing a
check, so a valid retry preserves the original observed history.

Admission requires 19 available journal slots and identities before any writes.
Normal cycles preserve emergency settlement capacity; journal pressure dispatches
and verifies Stop without overwriting recorded history. World recording refuses
existing loss or full storage rather than overwriting events. Cancellation also
reserves Stop settlement before recording, preventing repeated cancellation from
consuming the remaining feedback/verification/terminal history. Storage is bounded
and allocated at construction; no service, inference, network wait or new queue
is added to the decision/write path.

Twelve actual-device-call behavioral tests cover measured Stop completion,
scene invalidation, exclusive expiry at the device handoff, coordinate clamping
rejection, insufficient admission reserve with no writes, independent task
expiry, journal-pressure Stop, final-scene invalidation with a remaining Stop
permit, activation expiry, backward verification time with valid retry,
repeated cancellation reserve, and final task expiry despite fresh entity.
Produced normal/fault journals pass independent World replay. Two actual
`SimMobileBase` integration tests move from zero to the 0.25 m selected landmark,
observe nonstationary arrival, dispatch Stop, observe stationarity and verify the
receipt/replay; the changed-scene variant stops and retains task failure.
These are simulated physical contracts, not real robot bench results.

The orchestration module is 1,124 lines including public API documentation and
existing profile fixtures. Structural review retains its approved single
responsibility: owner-local World preconditions and their trusted motion gates
and settlement. Domain validation stays in core, Skill/bridge in semantic and
causal validation in replay. No new module, directory boundary, crate, dependency
or unsafe Rust is introduced merely to reduce line count.

Current macOS required fmt, workspace/all-targets check, Clippy with denied
warnings and workspace/all-targets tests all pass: **1,404 tests / 31 groups**,
zero failed or ignored, qualified native ONNX enabled. Metadata passes 12 crates.
Logs: `/tmp/kinetra-world-owner-final-{fmt,check,clippy,test,metadata}.log`.
Current Linux full-workspace/all-targets locked/offline check and tests pass:
**1,404 tests / 31 groups**, zero failed or ignored, actual ONNX 1.23.2 enabled.
Logs: `/tmp/kinetra-world-owner-linux-{check,test,build,native}.log`.
The unchanged source inventory includes the ONNX fixture: 299 inputs in
`/tmp/kinetra-world-owner-linux-source-manifest.json`. Native library SHA-256:
`648ffa64fbe027ae27139109410900cf776a030dec2dbbac51053318cc44c286`.

The same Linux source rebuilt worker/supervisor and passed the existing native
bootstrap/rule-policy simulation regression: 48 events, Verified, target 0.25 m,
observed 0.255 m, stationary, Clean exit, reaped=true. Its model load/unload stream
and Episode archive are retained under
`/tmp/kinetra-world-owner-linux-native-evidence/`. This regression is the existing
coordinate Agent profile; it is not a World Agent or learned-host execution proof.
The exact owned network-none/private-IPC/read-only-source/registry/native container
`4931586d6083845f0b9103814e1c6be1c43f98c758fb5cbe86ce9048ee1f2310`
was stopped, removed and confirmed absent. No Linux formatter/Clippy claim is made.
Protocol 1.31 schemas/generated DTOs are unchanged by this owner integration.

Remaining approved World delivery includes public Agent World discovery/invocation,
full-selection framed arguments, bounded local admission and the actual serialized
Agent-to-World-simulation example. Native camera/perception, hardware bench/fault
qualification, production transport and the wider original product vision remain
unfinished. The separate host replay proposal remains unapproved. No real actuator
was opened or commanded; the full goal remains active.

## Session-bound World admission and single-owner retained-request handoff

The existing bounded Agent edge/session now accept a distinct World invocation
through `WorldMoveToSkill` and its immutable bridge. `AgentSkillRequest::WorldMotion`
retains the complete selection, proposal, derived device scope and original
request time. Its invocation/skill/revision getters derive from that proposal.
The session fixes principal/session identities, checks revocation, half-open lease
and deadline, and supplies the trusted profile. No coordinate conversion, device
handle, authority grant or physical success is produced by semantic admission.

The existing generic typed-admission path still validates descriptor revision,
sole declared capability, availability and bounded capacity before reserving a
record or consuming execution/intent identifiers. World proposal/bridge errors
are named and retain typed causes. Extended selection/capability deadlines,
unsupported class/frame, insufficient confidence and exclusive selection expiry
reject without consuming the invocation identity or a table slot. Scalar Agent
edge/session errors now derive Copy, preserving the existing allocation-free
copyable owner-error contract; no error text is allocated on control paths.

`WorldMotionExecutionOrchestrator::begin_agent` retrieves the exact retained
World request through a crate-private session helper. It rejects unknown/foreign,
non-World, nonpending or already owner-claimed invocations before recording. The
owner config must carry exactly the current accepted session lease; it checks
revocation, expiry and deadline again at actual permit activation time. The owner
then runs its existing independent World/authority/safety admission. Once that
admission writes events, the session record is claimed once. A second owner
cannot start that invocation even before a progress update is published. A
preflight error that wrote nothing keeps it available for a valid retry.
Claiming mutates only an already allocated invocation record, with bounded local
lookups; there is no external query, queue, model wait or new allocation.

Five semantic tests cover exact record/revision/provenance preservation, fixed
session/principal/capability scope, first runtime identity, invalid-evidence
atomicity, capability/selection/lease bounds, revocation/expiry, duplicate/busy
requests and foreign handles. Five owner tests cover actual dispatch/observed
completion/replay of the retained request; foreign/revoked/substituted lease
rejection without recording; coordinate/nonpending rejection; single-owner
claim with valid retry after insufficient journal preflight; and exact session
expiry at activation. The normal owner journal retains the Agent edge's derived
execution identity and exact selected record through measured completion.
This local owner test is a stationary point/Stop contract, not a newly qualified
framed Agent movement demonstration. The previous two World mobile-base movement
integrations still run and pass in the full suite.

Current required macOS fmt/check/Clippy/workspace all-targets tests pass:
**1,414 tests / 31 groups**, zero failed/ignored, native ONNX enabled. Metadata
passes 12 crates. Logs:
`/tmp/kinetra-world-agent-owner-final-{fmt,check,clippy,test,metadata}.log`.
Current Linux full-workspace locked/offline check and tests pass:
**1,414 tests / 31 groups**, zero failed/ignored, native ONNX enabled.
Logs: `/tmp/kinetra-world-agent-owner-final-linux-{check,test,build,native}.log`.
Source inventory: `/tmp/kinetra-world-agent-owner-final-linux-source-manifest.json`,
299 unchanged inputs including the ONNX fixture. The same source rebuilt the
worker/supervisor and passed its existing native bootstrap/coordinate simulation
regression: Verified, stationary, Clean, reaped=true. Episode/deployment artifacts
are retained in `/tmp/kinetra-world-agent-owner-final-linux-native-evidence/`.
Exact owned container
`b8c44fc090e32f6a74cb2d8feedca863c2e3798e32394978e8c444a74ffdff37`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

The existing semantic Agent module is now 1,282 lines, and the approved World
owner module is 1,160 lines. Reviewed responsibility boundaries remain bounded
semantic admission/session records versus owner preconditions/execution. No
cross-layer external dependency, module/directory move, new crate/dependency or
unsafe Rust was introduced. Changes extend these existing approved boundaries.

The public Agent protobuf/DTO/frame route still has no World arguments. This
slice therefore does not claim public framed World discovery/invocation or its
serialized Agent-to-simulation result. Those remain the next approved work,
followed by original camera/perception, hardware and wider product requirements.
The protocol 1.31 wire/schema/generation qualification is unchanged. The separate
host replay boundary proposal remains unapproved. No real actuator was used;
the full vision goal remains active.

## Public World frames, trusted routes and actual Agent-to-simulation qualification

Public Agent `InvokeSkill` now has a distinct `WorldMoveTo` oneof tag 10 carrying
scene revision and exactly one complete selected WorldEntity. Point landmark,
identity width/nonzero identity, finite geometry/confidence, clock windows,
original observation/source/version, exclusive validity at request and selection
bound deadline are validated. There is no replacement pose, policy/profile,
device scope or authority in the body. Encoding derives the sole point target
from the validated selection; decoding retains every original evidence field.

Shared fixed-frame protocol **1.32** explicitly rejects older peers before
body admission and has no coordinate downgrade. Public Agent schema SHA-256:
`1227bca020b21af98131185cb7bc931068d41d45dc8929faa6659b64fb8f32dc`.
Existing tags, control/deployment/Episode schemas and stream/archive version
contracts remain unchanged. All four committed DTOs are generated and verified
byte-for-byte by pinned libprotoc 35.1 / prost-build 0.14.4.

The finite route table adds a World family with an immutable trusted frame and
confidence profile. Registration without its profile rejects without consuming
a slot. The public request cannot choose that profile. Coordinate/World family
substitution and inadequate configured confidence reject before allocating a
semantic invocation; a valid retry retains the first execution identity. Routes
now derive PartialEq instead of Eq/Hash because they retain the validated floating
confidence profile; route lookup remains a bounded table scan, not a hash map.

The local adapter/service add a trusted `begin_world_owner` composition entry.
Authority/state/commissioned limits are supplied outside public frames. It uses
the session's retained exact request and the runtime's independent session,
claim, World, authority and safety checks; it stores or returns no device handle.
Owner errors retain typed causes and are not misrepresented as semantic peer
rejections. A frame acceptance can be revoked by disconnect before owner start;
that case writes no owner history. Replaying a claimed invocation into a second
owner is rejected before new recording. The frame stores one bounded inline
selection (largest variant 368 bytes) rather than boxing every invocation.
The rejection helper borrows the larger request; no unbounded storage is added.

Four protobuf tests qualify complete byte round trips and corrupted class,
geometry, identifiers, confidence, provenance, time/clock and deadline. Four
route/frame tests qualify trusted profile registration, a real bounded frame,
family/confidence rejection atomicity and exact older-version refusal. Two
service tests connect actual frame acceptance to exact retained-request owner
admission and cover disconnect/repeated-owner refusal.

Four cross-crate integration tests now use the existing **actual SimMobileBase**.
A clearly labeled synthetic model input/output passes the existing bounded
model-bound World publication contract. The client receives a framed World state
projection, selects its full record/revision, submits a framed World invocation,
receives acceptance, and the trusted service hands that retained request to the
owner. Authority, intent safety, policy, command safety and finite dispatch then
move the simulated base from zero to 0.25 m. Actual simulation feedback confirms
nonstationary arrival and subsequent stationarity after Stop. Only the measured,
independently replayed physical outcome is projected into the one-effect Skill
receipt and returned through an actual receipt frame.

The owner Episode is checksum-sealed to protobuf, decoded and World-replayed
before receipt publication. Normal arrival is Verified/Completed. Scene change
or exclusive expiry after movement stops and returns failed task evidence with
verified physical fallback; invalidation before activation issues no permit or
dispatch. Synthetic publication has its own bounded recorder, separate from the
sealed owner Episode. This proves publication-to-framed-selection-to-physical
simulation and owner replay; it does not qualify one unified camera/model/agent
Episode or actual native perception/inference. Receipt projection in this test
is a trusted single-effect composition, not a new production multi-step coordinator.

The actual framed composition requires `kinetra-sim` as a test-only dependency
of `kinetra-agent`, added by cargo add and declared in its allowed-test metadata.
This updates the original dependency-free testing estimate in the proposal;
production dependencies, module ownership and normal dependency graph remain
unchanged. No new workspace crate or external package was added. The new 579-line
integration file is one cross-layer acceptance fixture. Existing larger protocol
conversion/adapter/service files retain their schema-boundary/adapter/service
responsibilities with test fixtures; no unapproved structural split is introduced.

Current required macOS fmt, workspace/all-targets check, Clippy with denied
warnings, tests, DTO generation and architecture metadata pass:
**1,428 tests / 32 groups**, zero failed/ignored, native ONNX enabled; 12 crates
pass metadata. Logs:
`/tmp/kinetra-world-agent-wire-final-{fmt,check,clippy,test,generation,metadata}.log`.
Current Linux full-workspace locked/offline check and tests pass:
**1,428 tests / 32 groups**, zero failed/ignored, native ONNX enabled.
Logs: `/tmp/kinetra-world-agent-wire-linux-{check,test,build,native}.log`.
The source manifest `/tmp/kinetra-world-agent-wire-linux-source-manifest.json`
retains 300 unchanged inputs including the ONNX fixture; it was rechecked after
qualification and still matches current source. Worker/supervisor rebuilt and
passed the existing 48-event native-bootstrap/coordinate simulation regression,
Verified, stationary, Clean exit and reaped=true. Artifacts remain under
`/tmp/kinetra-world-agent-wire-linux-native-evidence/`.
Exact owned network-none/private-IPC/read-only-source/registry/native container
`9c97a9a3fbdbe9ac4d2aa57adbfa68c6c1cce89175d0164f1e348d23697e6338`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

Remaining approved World work includes advertising the distinct argument family
and supported trusted profile in discovery, expanding frame-integrated fault
coverage and unifying model/publication evidence with the execution Episode.
The capability snapshot currently advertises the registered distinct Skill ID and
revision, but does not yet advertise its World parameter/profile contract.
Native camera/perception, physical bench/safety/fault qualification, production
transport and the wider original product gates remain unfinished. The separate
host replay proposal is still unapproved. No real actuator was opened/commanded;
the full vision goal remains active.


## Trusted public World Skill discovery, protocol 1.33

The public capability snapshot now describes the actual local route argument
family: explicit planar motion, typed gripper command, or World point-landmark
selection. World descriptions expose the configured control frame and validated
finite confidence threshold. They expose no device identity, actuator object,
permit, replacement target or authority. The existing private-manifest digest
retains its exact scope; it does not authenticate these added informational route
limits. Source descriptor provenance still comes from trusted composition.

Snapshot storage is bounded by the compiled skill count with one optional typed
argument description per canonical skill. Trusted replacement rejects excessive,
unknown, duplicate, zero or unsorted skill references. Wire decoding rejects
malformed/zero frame identities and NaN, infinities or out-of-range confidence.
The typed profile equality is lawful because its private confidence field is
validated finite [0, 1], including normalized zero. Missing profiles advertise no
invocable route; they do not select coordinate motion as a default.

Service construction now checks the supplied skill descriptors against the
actual runtime skill registry. It builds all argument metadata from its immutable
trusted route table, overriding supplied descriptions; unknown routed skills and
invalid World profiles prevent construction. Startup allocations occur outside
the owner/control path. No per-control-cycle discovery allocation or remote wait
was introduced. Runtime profile getters expose configured semantic limits only.
The snapshot and private route table cannot be publicly mutated after construction.

The actual Agent/SimMobileBase integration now starts with a bounded framed
capability request/response, selects the advertised World family, checks its
frame/confidence, and uses its advertised Skill ID and revision for the complete
World read-selection invocation. Existing successful arrival, changed-scene,
exclusive-expiry and preactivation-invalidation tests all traverse this discovery
step before owner execution, actual simulation feedback, sealed owner replay and
framed receipt. Six added behavioral tests cover all three families, exact
Protobuf bytes, digest scope, replacement clearing, bounded/canonical references,
invalid profiles, trusted override, stale registry, unknown routes, zero World
frame and unrouted-skill descriptions. Internal World fixtures rebuild their
service after configuring routes so discovery cannot describe an earlier route.

The shared fixed frame version advances to **1.33**, with unchanged private
control/deployment/Episode schema and stream/archive versions. Agent schema SHA
is `35f9073e66b2c6a4ece452d9d9cfa4aec4c12337c6c502a8404bbd7e56e5499d`.
All four committed DTOs were regenerated and independently rebuilt/verified
byte-for-byte with pinned libprotoc 35.1/prost-build 0.14.4. Existing strict
older-frame refusal continues to pass. No new dependency or module boundary.
Protocol conversion and service files exceed 1,000 lines but remain one schema
mapping / bounded service responsibility with behavioral fixtures respectively;
this change was reviewed within those existing boundaries without an unapproved
mechanical split. The 610-line integration file remains one acceptance fixture.

Latest required macOS fmt/check/Clippy/tests, generation and architecture gates
pass: **1,434 tests in 32 groups**, zero failed/ignored; native ONNX configured
with the qualified local dylib. Metadata passes 12 crates. Logs:
`/tmp/kinetra-world-discovery-final-{fmt,check,clippy,test,generation,metadata}.log`.
Latest Linux locked/offline full-workspace all-targets check/tests pass:
**1,434 tests in 32 groups**, zero failed/ignored; native ONNX enabled. Logs:
`/tmp/kinetra-world-discovery-linux-{check,test,build,native}.log`.
Source manifest `/tmp/kinetra-world-discovery-linux-source-manifest.json` holds
300 unchanged inputs including the ONNX fixture and still matches current source
after qualification. Rebuilt worker/supervisor passed the existing native ONNX
bootstrap/coordinate simulation regression: 48 events, Verified, target 0.25 m,
observed 0.255 m, stationary, Clean exit, reaped=true. Saved artifacts:
`/tmp/kinetra-world-discovery-linux-native-evidence/`.
The exact owned network-none/private-IPC/read-only-source container
`b4c339887abbb276599146a4d57f0d368ea4f093a1e94ebf675bb31013702292`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

This supersedes the earlier discovery gap and qualifications for current source.
Publication still uses a separate synthetic model-bound recorder; one unified
model/publication/Agent/owner Episode remains required. Native camera/perception,
real physical bench/safety faults, production IPC and full SDK/deployment gates
remain original unfinished work. The native bootstrap regression is not a native
World perception loop. The separate host replay proposal remains unapproved.
No real actuator was opened or commanded. The full vision goal remains active.


## Complete selected-entity model provenance in the consuming Episode

The domain now has `WorldModelPublication`, a validated complete small witness
retaining the selected entity/scene, bounded one-field model-state input metadata,
original model/revision/inference/execution IDs, inference completion, catalog
publication and any earlier adapter payload expiry. Construction rejects missing
IDs/scene, non-single-field lineage, acquisition substitution, invalid clocks or
ordering, exclusive inference/entity expiry and entity validity beyond accepted
input/payload validity. It preserves original observation/validity, geometry,
confidence and identities. This checks consistency, not actual inference or source
authentication. Bulk camera/tensor bytes and actuator handles are absent.

`WorldEntityCatalog::publish_model_frame_with_evidence` validates all witnesses
before mutating the accepted catalog or existing compact publication recorder.
The result is a fixed-size witness array, each with the same actual committed
scene revision. Ordinary producer, source ownership, frame, freshness and bounded
recording checks still run. Failed full/empty/invalid frames preserve catalog,
recorder sequence and loss counters; no history is overwritten or remotely awaited.

A World owner may bind one immutable trusted witness while Ready. During admission
it requires exact complete selection equality and publication no later than the
original Skill invocation. Capacity and identifier reserve includes the extra
witness before any recording. The consuming owner writes the witness before Skill
admission, with its root execution ID and the unchanged nested inference execution
ID. No publication timestamp or entity expiry is freshened. Mismatch or insufficient
space writes no event, issues no permit and leaves an Agent invocation unclaimed;
a properly configured replacement owner can still admit that exact request.
Existing World routes remain valid for non-model producers; the trusted composition
chooses the model provenance contract, never public Agent arguments.

World replay configuration can independently require this publication witness.
It rejects a missing, repeated, misplaced or selection-substituted witness before
accepting the proposal. Complete constructors and strict Protobuf decoding enforce
lineage/time/validity coherence. Ordinary safety/authority/device/observation and
outcome replay remain in force. The root Episode supports one consuming execution;
its nested inference reference is not represented as a second top-level execution.
The witness is informational evidence and never execution authority.

All four actual framed Agent/SimMobileBase scenarios now seal this full model
selection-origin witness in the **same consuming execution Episode** as admission,
commands, observed arrival/Stop, verification and receipt. Each decoded sealed
Episode is independently replayed with publication required. Negative mutations
remove the witness with sequence repaired, duplicate it with fresh event IDs, or
substitute a structurally valid entity: all fail specifically at the publication
join, not an incidental sequence error. Six new behavioral tests cover the core
contract, multi-entity atomic witness return, immutable binding, malformed wire
metadata and no-claim preflight/retry. Existing legacy-reader behavior now includes
this new event in its forged-version refusal fixture.

Private event tag 63 and shared frame **1.34** were reviewed together. Control
schema SHA is `0e306f43ae02fa9600bad5be528e166213f2dc44f762fcaab34f092f13bce8a9`.
Agent/deployment/Episode schemas, stream 4 and archive 2 versions are unchanged.
All four DTOs match pinned generator output byte-for-byte. No dependency or module
boundary was added. Core World contracts (665 lines) and replay World joins (608)
remain cohesive. Larger catalog/owner/protocol files were assessed as existing
bounded catalog / approved World owner / schema mapping responsibilities with
fixtures. The 857-line integration file is one acceptance fixture; no unapproved
module split was made.

Latest required macOS fmt/check/Clippy/tests/generation/metadata pass:
**1,440 tests / 32 groups**, zero failed/ignored, native ONNX enabled. Metadata
passes 12 crates. Logs:
`/tmp/kinetra-world-publication-final-{fmt,check,clippy,test,generation,metadata}.log`.
Latest Linux locked/offline full-workspace check/tests pass:
**1,440 tests / 32 groups**, zero failed/ignored, native ONNX enabled. Logs:
`/tmp/kinetra-world-publication-linux-{check,test,build,native}.log`.
Manifest `/tmp/kinetra-world-publication-linux-source-manifest.json` retains 300
unchanged source inputs including the native model fixture; it matches current
source after qualification. Rebuilt worker/supervisor passed the existing
native-bootstrap/coordinate regression: 48 events, Verified, target 0.25 m,
observed 0.255 m, stationary, Clean exit, reaped=true. Saved artifacts:
`/tmp/kinetra-world-publication-linux-native-evidence/`.
The exact owned network-none/private-IPC/read-only-source container
`2b40799522b9ea0cde024fd12c8f101bf85a80a3ed7474697ea1b774d002390a`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

This closes the missing model-input/full-selection provenance join in the consumer
Episode. It does **not** merge all underlying source streams: the original compact
publication recorder still has its own Episode, inference input is synthetic,
and camera acquisition, native perception/model lifecycle, every whole-scene
frame/update, public read/admission lifecycle and bulk-handle events are not yet
one complete replayable sensor-to-physical Episode timeline. Artifact/deployment
identity and physical bench/safety/production IPC/SDK delivery remain original
gates. The native regression above is not native World perception. The separate
host replay proposal remains unapproved. No real actuator was opened or commanded;
the full original vision goal remains active and its scope is unchanged.


## Complete atomic World source-frame history and bounded catalog replay

The core now validates `WorldFrameMetadata` and `WorldFrameEntity`: a non-zero
commit event ID, 1..64 complete entity entries, exact predecessor-to-successor
revision, bounded ordered ordinal, non-zero entity/source/geometry identity and
exclusive freshness at publication. Boundary metadata retains publication time;
record observation/validity, geometry, class, confidence, source and version are
never freshened. `ExecutionEvent::new` requires a frame commit's metadata identity
to equal its event ID. Frames are incremental updates, not implicit deletion or
whole-scene replacement; untouched records persist.

The recorder supports a batch plus one final event without concatenating another
array. Its private borrowed iterator is preflighted completely before append;
loss, capacity, episode, sequence or final-event failure preserves all history,
sequence and loss counters. Empty ordinary batches retain existing no-op behavior;
an empty batch with a final event explicitly appends that event. No storage is
allocated during append and no retained history is overwritten by this API.

Catalog `publish_frame_with_full_recording` records every complete entity and a
matching final commit atomically before catalog visibility. Count/capacity,
producer ownership/version/frame checks, IDs (zero, within-frame duplicates,
commit reuse or retained-event reuse), chronology, freshness and whole-journal
capacity are checked first. No partial frame advances a scene. Work is bounded
by 64 entries and the preallocated catalog/recorder capacities, without remote
waits or bulk payloads. This is not a hard-real-time scheduling claim.
`publish_model_frame_with_full_recording` shares the existing model-bound
provenance validator and returns exact complete model selection witnesses while
recording the full source frame/commit. Original compact publication/evidence
APIs retain their behavioral contracts. The shared validator refactor preserves
existing tests for ownership, clocks, payload expiry and stale/freshened evidence.

`CausalReplay::replay_world_catalog` independently reconstructs a 1..64-entry
capacity catalog from its initial empty scene and complete source frames. It
checks one episode/execution, globally contiguous sequence, unique/non-zero
causal event IDs, monotonic recording/publication times, exact boundary/ordinal,
complete commit, same acquisition instant, retained source ownership, increasing
versions and contiguous scene revisions. Unknown non-frame events reject. A
prefix ending in a whole frame yields a reconstructed catalog, never physical
success; a prefix ending inside a frame rejects. Scratch state is preallocated
and a compiled 4,096-event horizon prevents unbounded inspection. This is an
offline consistency check and does not authenticate a publisher or run inference.

The actual framed Agent/SimMobileBase fixture now uses full model source
publication and complete recorded scene updates. Initial model frame and later
replacement before activation/after movement retain all source records/commits
in one source Episode. The bounded source event stream is serialized, recovered
as an explicitly **Unfinished** source prefix and independently catalog-replayed.
Its scene revision/full retained record must equal the actual catalog used by
public state read and owner projections. The source stream has no physical
task terminal and is not incorrectly finalized as a successful execution archive.
The consuming owner still seals its model selection witness, actual commands,
measured outcome and receipt in its own Episode and requires causal World replay.
All normal/changed-scene/exclusive-expiry/preactivation invalidation scenarios
continue to pass with exact source history checks.

Nine new behavioral tests cover boundary/count/overflow, freshness/ordinal/commit
identity, complete incremental reconstruction retaining untouched entities,
atomic capacity/ID/time/stale rejection, repaired-sequence malformed frame history,
model commit reserve and witness preservation, the exact 4,096-event bound versus
cut/oversized history, atomic final-event failure/retry, and corrupt wire boundary,
ordinal, missing geometry and mismatched commit identity. Existing legacy version
fixture now includes both new events. The public discovery and all earlier
ordinary/World owner behavior retain their qualifications.

Private tags 64/65 and shared protocol **1.35** were reviewed together. Control SHA
is `66e1c0ba393a2e19e5094445171500abf63bc7e15f40b5185f1367bd1c9ac3d0`.
All four DTOs match pinned generation byte-for-byte. No dependency, crate or module
boundary changes. Core World (909 lines), World replay (784), recorder (676) and
the one acceptance fixture (921) were reviewed for their existing responsibilities.
The larger catalog file (2,183 lines) remains bounded publication/read-model
implementation with behavioral fixtures; protocol remains schema mapping. No
unapproved mechanical module split was introduced.

Latest required macOS fmt/check/Clippy/tests/generation/metadata pass:
**1,449 tests / 32 groups**, zero failed/ignored, native ONNX enabled; metadata
passes 12 crates. Logs:
`/tmp/kinetra-world-frame-final-{fmt,check,clippy,test,generation,metadata}.log`.
Latest Linux locked/offline workspace/all-targets check/tests pass:
**1,449 tests / 32 groups**, zero failed/ignored, native ONNX enabled. Logs:
`/tmp/kinetra-world-frame-linux-{check,test,build,native}.log`.
Manifest `/tmp/kinetra-world-frame-linux-source-manifest.json` retains 300 unchanged
inputs including the native model fixture and matches current source after
qualification. Rebuilt worker/supervisor passed the existing native-bootstrap /
coordinate regression: 48 events, Verified, target 0.25 m, observed 0.255 m,
stationary, Clean exit and reaped=true. Saved artifacts:
`/tmp/kinetra-world-frame-linux-native-evidence/`.
The exact owned network-none/private-IPC/read-only-source container
`3c7ebaeaa14eb49fa07fc612147b7a72495ac2e51a7f36704cd773da091dfb07`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

This qualifies complete **source** frame history and catalog reconstruction, plus
its use in the existing actual simulation acceptance fixture. Source and consumer
execution still have distinct Episodes; replay does not yet automatically join
the entire source timeline to every consuming World check. Complete camera/model
request/result/artifact lifecycle, Agent read/admission lifecycle and bulk-handle
history remain missing from one unified sensor-to-physical replay. Input remains
synthetic; native World perception, physical bench/safety faults, production IPC,
full SDK/deployment and other original vision gates are still unfinished. The
native regression is not native World inference. The separate host replay proposal
remains unapproved. No real actuator was opened or commanded. The full goal remains
active with its original scope, not redefined as source-frame reconstruction.


## Source-linked World selection and every execution projection

The trusted replay boundary now provides `WorldSourceHistory`, requiring a
non-empty source prefix bounded by 4,096 events, the producer's actual retained
count and no declared loss. The count must come from the producer, not a possibly
truncated slice. This checks count consistency; it does not authenticate the
producer or prove an honest external count. Every supplied frame must still pass
complete catalog replay, including any later frame outside the motion's lifetime.

`CausalReplay::replay_world_with_source` first validates the complete supplied
source history and the existing World execution/safety/physical evidence. It then
makes a second bounded pass through the immutable source events, applying complete
commits as their publication times become visible. Scratch catalog and frame state
are preallocated once for that pass; a full scene is not re-cloned/re-replayed for
every decision. Owner input is bounded by the same 4,096-event horizon. It opens
no device, runs no inference, waits on no service and changes no control behavior.
Like ordinary World replay, valid execution prefixes retain their actual phase;
a nonterminal prefix is never promoted to physical completion.

The model witness must join the source execution identity, complete entity and
scene and **exact original source commit/publication instant**. Selection at the
original Skill invocation must match the catalog then visible. Every admission,
command/handoff and final-verification `WorldMotionChecked` event must match the
actual reconstructed revision and exact record/absence at its own check time.
The ordinary World decision, policy/command safety, finite permit, actual ACK,
measured movement/Stop and outcome replay stay in force. A source changed after
verified completion does not retroactively replace the earlier decision scene.

Time equality is deliberately inclusive: complete source frames published at the
check instant are considered visible. This is a conservative local-catalog
convention, not reconstruction of unrecorded ordering between independent actors
sharing a timestamp. The source must be the **accepted owner-local catalog history
actually used for those projections**, as in the existing single-composition
fixture. A remote/upstream producer stream with unrecorded delivery/consumption
delay is insufficient. Runtime/generation/source authenticity and transport
binding remain responsibilities of the trusted composition/envelope boundary.
No claim of native perception or certified hardware safety is made by this join.

All four actual framed Agent/SimMobileBase cases now combine the decoded sealed
owner Episode with the serialized/recovered full source prefix and require linked
replay before accepting the measured receipt. Each case also rejects independently
well-formed but geometry-substituted source, another source execution, mismatched
publication time, foreign clock, partial final frame and truncated producer count.
Changed-scene cases reject an independently valid initial source prefix that omits
the replacement, specifically at the recorded current projection. Three new tests
cover actual count/loss/bounds, a source update at the exact arrival decision that
contradicts an independently valid completed owner, and a later post-completion
source update that preserves the actual earlier Verified result. Both temporal
cases use the actual simulator/receipt path before supplying the independent
source history. Contradictory histories are explicit synthetic negative fixtures.

No schema/event/version/dependency/crate/module boundary changes. Shared protocol
remains 1.35 and all four DTOs match pinned generation. The 994-line approved World
replay module retains one World-causality responsibility across source frames,
selection checks and physical joins. The 1,193-line integration file was assessed
as one cross-crate acceptance fixture with physical/corruption scenarios; fixtures
remain within the existing test location without unapproved mechanical splitting.

Latest required macOS fmt/check/Clippy/tests/generation/metadata pass:
**1,452 tests / 32 groups**, zero failed/ignored; native ONNX enabled, 12 crates pass
metadata. Logs:
`/tmp/kinetra-world-joined-final-{fmt,check,clippy,test,generation,metadata}.log`.
Latest Linux locked/offline workspace/all-targets check/tests pass:
**1,452 tests / 32 groups**, zero failed/ignored; native ONNX enabled. Logs:
`/tmp/kinetra-world-joined-linux-{check,test,build,native}.log`.
Manifest `/tmp/kinetra-world-joined-linux-source-manifest.json` retains 300 unchanged
inputs including the native fixture and still matches current source after
qualification. Rebuilt worker/supervisor passed the existing native-bootstrap /
coordinate regression: 48 events, Verified, target 0.25 m, observed 0.255 m,
stationary, Clean exit and reaped=true. Artifacts:
`/tmp/kinetra-world-joined-linux-native-evidence/`.
The exact owned network-none/private-IPC/read-only-source container
`8fb4062bec901598fefd5c2d89fe572b53e9ab0d6fb18f3e1d6745f5d5beb71b`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

This supersedes the earlier automatic source-history/projection-join gap for the
qualified local composition. Source and consuming execution remain distinct
Episodes without one sealed linked bundle or a complete global timeline. Native
camera acquisition/model request/result/artifact/lifecycle, Agent read/admission
lifecycle, bulk references and cross-process owner-local delivery/consumption are
still not one fully replayable sensor-to-physical history. The original physical
bench/safety, production IPC, SDK/deployment and wider product gates remain open.
The native regression remains a coordinate/bootstrap check, not native World
inference. The separate host replay proposal stays unapproved. No real actuator
was opened or commanded. Full original vision scope and active goal are preserved.


## Sealed source/consumer World bundle and file reopening

`WorldEpisodeArchive<E, S, D>` now owns the existing complete physical
`EpisodeArchive<E, D>` plus a bounded `WorldSourceArchive<S>` in one independently
versioned, canonical Protobuf container with an outer SHA-256 corruption seal.
Both members retain their own runtime, generation, Episode and execution headers.
Runtime/generation equality and distinct Episodes are required; the physical member
must contain a World proposal. Source execution is preserved for the existing
publication lineage join, without requiring it to differ from the owner execution.
The source member ends at a frame commit and contains only full World entries and
commits. It does not require or invent a physical terminal event. Its exact count
must come from the producer before construction; serialization preserves that
validated count. This does not authenticate a dishonest producer count or detect
unrecorded events beyond the supplied source horizon.

Container decoding is atomic and bounded: at most 4,096 events per configured
member, 64 KiB per nested event, 16 MiB per member and an outer bound of twice the
member bound plus 512 bytes. Member lengths are pre-scanned before their DTO
allocation; source event lengths/count are pre-scanned before nested event DTO
allocation. Canonical bytes, supported versions, typed events, identity, sequence,
unique event IDs and recording/evidence clock order are checked. The physical
member retains its original terminal/deployment validation. Neither source
construction nor the protocol container duplicates runtime catalog/safety replay:
a commit tail is a structural boundary, not proof of all frame semantics.

All four actual framed Agent/SimMobileBase paths now encode and read the sealed
bundle, then run source-linked replay on the **decoded** source and execution
members before accepting the measured receipt. The existing geometry, source
execution, publication time, clock, partial frame and omitted replacement
counterexamples remain in force. A new actual-simulator test writes the bundle to
a newly created owned temporary file, flushes/synchronizes it, closes it, opens a
new reader, validates both headers and requires source-linked physical completion.
It removes only that owned fixture file after decoding. Selected truncations and
checksum corruption cannot be promoted to completion. Four protocol tests cover
producer-count/tail/non-World/capacity failures, wrong runtime/generation,
coordinate-only consumer refusal, oversized member lengths before allocation,
unknown versions, duplicate/unknown canonical fields, resealed source identity,
sequence/count failures and refusal by the old single-execution archive reader.
Source loss is still checked by the trusted source-history boundary before sealing.

This is offline artifact work inside the existing approved Episode/protocol
boundary: no device, actuator, control wait, new dependency, crate, module or
transport was added. `write_to`/`read_from` execute outside control. Flushing alone
claims no file durability; the fixture separately synchronizes its file. This
bundle API does not add atomic publication/recovery for files. SHA-256 detects
corruption, not hostile replacement or authenticity. A decoded bundle requires
`replay_world_with_source` with a trusted profile, and its source still must be the
accepted owner-local catalog history rather than an upstream stream with unknown
consumption delay. No global causal ordering is inferred across the two Episodes.

Offline World bundle/source version is 1. Existing physical archive version 2,
stream version 4, shared framing 1.35 and public Agent schema 1.33 are unchanged.
The independent Episode schema digest was updated; all four generated DTOs match
pinned protoc 35.1. The existing 996-line archive module was reviewed for one
bounded offline-envelope responsibility; semantic causality remains in runtime.
The 1,279-line Agent acceptance file is a single cross-crate fixture, with the new
file-reopening scenario in the existing test location. No unapproved mechanical
split or new architectural boundary was introduced.

Required macOS fmt/check/Clippy/tests/generation/metadata all pass:
**1,457 tests / 32 groups**, zero failed/ignored; native ONNX enabled; metadata
passes 12 crates. Logs:
`/tmp/kinetra-world-bundle-final-{fmt,check,clippy,test,generation,metadata}.log`.
Linux locked/offline workspace/all-targets check/tests also pass:
**1,457 tests / 32 groups**, zero failed/ignored; native ONNX enabled. Logs:
`/tmp/kinetra-world-bundle-linux-{check,test,build,native}.log`.
Manifest `/tmp/kinetra-world-bundle-linux-source-manifest.json` retains 300 source
inputs unchanged, checked again against the final source after qualification.
Rebuilt native-bootstrap coordinate regression: 48 events, Verified, target
0.25 m, observed 0.255 m, stationary, Clean exit, reaped=true. Artifacts:
`/tmp/kinetra-world-bundle-linux-native-evidence/`.
The exact owned network-none/private-IPC/read-only-source container
`78f376c084b37742be31500722dbf9012bf52fecdf068a3efa0faf42673e7453`
was stopped, removed and confirmed absent. Linux fmt/Clippy are not claimed.

This supersedes the missing sealed source/consumer bundle for the qualified local
composition. A complete native camera/model request/result/artifact/lifecycle,
Agent read/admission, bulk-reference and cross-process consumption timeline remains
unfinished. The current World observation/model input remains synthetic. Native
World perception, actual physical bench/safety qualification, production IPC and
full SDK/deployment remain original vision requirements. The coordinate regression
is not native World inference. The separate host replay proposal remains pending.
No real actuator was opened or commanded. Full goal remains active; the approximate
60% overall engineering estimate is unchanged rather than increased by test count.


## Explicit native tensor-to-planar-landmark interpretation

The existing ONNX state adapter now exposes `OnnxPlanarLandmarkDecoder` and a
named `OnnxLandmarkDecodeError` inside its current module. The decoder defines
one explicit reviewed output schema: `[x_meters, y_meters, confidence]`, producing
one point Landmark in an immutable configured frame. Model/revision, entity and
producer are configured typed values, with zero identities rejected. Model input
identity/revision and bulk descriptor frame must agree. Confidence must be in
`[0, 1]`; finite output is already required by `OnnxStateTensorOutput`. Zero
confidence remains zero instead of being replaced by a trusted/default value.
There is no implicit camera-to-map transform or orientation inferred from the
third component; point heading is zero by construction.

Conversion consumes the existing completed bound output, preserving its original
input, opaque payload reference, captured payload deadline and completion time.
Entity acquisition time follows the original field observation, version follows
that field's source-local version, and validity is the earlier field/bulk deadline.
The producer must use one stable ordered input stream for this entity/decoder;
this API does not invent a cross-source version ordering. Model completion cannot
renew acquisition freshness, and reaching the exclusive bulk/field deadline is
rejected even if the model request deadline has not expired. This is bounded local
conversion of an already available result; it reads no bulk bytes, loads no model,
waits on no service, allocates no variable-size collection and receives no device.
Catalog source/version checks and Skill/intent/command safety remain downstream.

Three behavioral tests cover exact geometry and retained original request,
acquisition/version/deadline preservation, wrong model/revision/frame, zero model
identity, invalid confidence and both confidence endpoints, and completion just
before/at/after bulk expiry while still inside the model window. The existing
native state acceptance test now decodes its actual CPU ONNX arithmetic output,
publishes a complete model-bound World source frame and independently reconstructs
that frame with causal replay. Model inference/execution identity and exact record
are retained. The arithmetic fixture's third output is zero, which becomes zero
confidence. Its numerical output is interpreted under an explicit **test-only**
point schema; the unchanged motion-delta artifact is not a learned detector and is
not registered as production perception. No high-confidence landmark, camera input,
World motion success or real perception claim follows from that fixture.

Production interpretation requires the trusted inference owner to bind the
configured model/revision to a reviewed artifact with this exact schema. The
decoder's ID check is not artifact authentication or proof of training semantics.
A camera detector and calibrated projection require their actual artifact/input
contracts and qualification. The decoder currently supports the existing fixed
state-tensor payload, not arbitrary camera/image tensors.

No new dependency, vendor runtime, schema/version, crate, module or directory was
added. ONNX still depends inward on core only; runtime is test-only as before.
The 642-line existing state adapter was reviewed as one fixed tensor-output adapter
responsibility with its fixtures. World catalog mutation remains in runtime, and
no actuator or runtime dependency entered production ONNX code. Required macOS
fmt/check/Clippy/tests/generation/metadata pass: **1,460 tests / 32 groups**, zero
failed/ignored, native ONNX enabled; metadata passes 12 crates. Logs:
`/tmp/kinetra-world-decoder-final-{fmt,check,clippy,test,generation,metadata}.log`.
Linux final locked/offline full-workspace/all-targets check/tests also pass:
**1,460 tests / 32 groups**, zero failed/ignored, native ONNX enabled. Logs:
`/tmp/kinetra-world-decoder-rerun-linux-{check,test,build,native}.log`.
Manifest `/tmp/kinetra-world-decoder-rerun-linux-source-manifest.json` retains 300
unchanged source inputs, rechecked against final source. The native-bootstrap
coordinate regression remains 48 events, Verified, target 0.25 m, observed
0.255 m, stationary, Clean, reaped=true. Artifacts:
`/tmp/kinetra-world-decoder-rerun-linux-native-evidence/`.
Owned qualification container
`0ec126ecc03b089a6c38e0d7b63eb1df5eaa0cadd21bf613b70a88356a71db2c`
was stopped, removed and confirmed absent. Linux fmt/Clippy are not claimed.

The first macOS Clippy run caught a test's exact float comparison; it was changed
to exact bit comparison for the literal zero and all final gates passed. The first
Linux full run passed ONNX/World cases but the pre-existing
`supervised_worker_handshakes_and_is_reaped` test returned `EvidenceInterrupted`.
That failed log is preserved at `/tmp/kinetra-world-decoder-linux-test.log`;
its owned container was cleaned up. A fresh final-source complete Linux run passed
all 1,460 tests, including the interrupted test, and the rebuilt native regression.
The first interruption's root cause is not established; the later pass is not a
claim that intermittent supervised-test behavior has been diagnosed or fixed.

Native tensor-to-World interpretation is now available, but the original camera /
learned-model / World / Agent / Skill / measured motion delivery is unfinished.
Complete sensor/model/artifact/Agent/bulk/cross-process replay, physical bench/safety,
production IPC and full SDK/deployment remain required. The unapproved host-replay
proposal remains untouched. No real actuator was opened or commanded. The original
full goal stays active; approximate overall engineering progress remains 60%.


## Immutable input-stream binding for native landmark interpretation

The decoder's previously documented stable-input-stream assumption is now an
explicit mandatory configuration and rejection rule. `OnnxPlanarLandmarkDecoder`
requires typed input field and source identities in addition to model/revision,
entity/frame and output producer. They are private immutable fields; zero input
identities are rejected at construction. There is no legacy constructor/default
that silently accepts any input stream. The completed bound input field identity,
field source and tensor descriptor source must all agree with the configured
stream before conversion. Mismatch returns named `InputStream`, before producing
any World record. The native fixture now supplies its real field 20/source 21.

A new behavioral test supplies independently valid bound tensors/results with a
higher source-local version 2. Another field, a consistently different field and
tensor source, or a tensor source contradicting the configured field source all
fail conversion. The correctly configured stream may advance to version 2, while
its original input evidence remains available downstream. Zero field/source
configuration is also rejected. This prevents a different source's version counter
from silently appearing as advancement of the configured entity/output producer.
Catalog version progression, source ownership, whole-frame recording and World
motion checks remain independent required downstream gates. Input source equality
is consistency, not authentication or proof of the tensor bytes/artifact semantics.
An intentional stream/configuration change requires trusted composition review;
this does not define cross-source version ordering or automatically migrate an
existing entity. Tensor preprocessing with distinct producer lineage requires an
explicit supported lineage contract rather than relabeling its source to pass.

No dependency, schema/version, module, crate or directory change. The existing
744-line fixed state adapter retains one tensor-output conversion responsibility
with its tests. Conversion still does not read bulk bytes, run inference, allocate
variable collections, wait on a service or access a device. The original native
arithmetic fixture remains numerical/test-only with zero confidence; no actual
learned camera or high-confidence World execution is claimed.

Required final macOS fmt/check/Clippy/tests/generation/metadata all pass:
**1,461 tests / 32 groups**, zero failed/ignored; native ONNX enabled; metadata
passes 12 crates. Logs:
`/tmp/kinetra-world-stream-final-{fmt,check,clippy,test,generation,metadata}.log`.
Final Linux locked/offline full-workspace/all-targets check/tests pass:
**1,461 tests / 32 groups**, zero failed/ignored; native ONNX enabled. Logs:
`/tmp/kinetra-world-stream-linux-{check,test,build,native}.log`.
Linux additionally ran the complete 39-case `supervised_sim` cohort three times
with default test concurrency: **39 passed each**, zero failed/ignored. Logs:
`/tmp/kinetra-world-stream-linux-supervised-repeat-{1,2,3}.log`.
This did not reproduce the prior turn's `EvidenceInterrupted`; it does not establish
that interruption's cause or claim a supervisor fix. The original failed log is
still preserved. An initial Clippy style failure in this new test was corrected
using explicit zero-identity cases; final required gates passed.

Manifest `/tmp/kinetra-world-stream-linux-source-manifest.json` retains 300 source
inputs unchanged and was rechecked against final source after qualification.
Rebuilt native-bootstrap coordinate regression: 48 events, Verified, target
0.25 m, observed 0.255 m, stationary, Clean, reaped=true. Artifacts:
`/tmp/kinetra-world-stream-linux-native-evidence/`.
Owned network-none/private-IPC/read-only-source qualification container
`12815070d3c68d1f920614fbfd4f1dc19e6ca7ffe4cb1a8d2f58d3266819ee0e`
was stopped, removed and confirmed absent. Linux fmt/Clippy are not claimed.

This closes the implicit input-stream consistency gap for this decoder. Actual
camera/learned-model/World/Agent/Skill measured execution, full lifecycle/bulk/
cross-process consumption replay, physical bench safety, production IPC and full
SDK/deployment remain original requirements. The separate host replay proposal is
still pending. No real actuator was opened or commanded. Full goal remains active;
additional guards/tests do not increase the approximate 60% engineering estimate.
