# Protocol compiler provenance

Kinetra V0.4.0 generates `src/wire.rs` with exactly `protoc 35.1` and
`prost-build 0.14.4`. Ordinary Cargo builds never invoke or download a protocol
compiler.

The same pinned generator also verifies `src/agent_wire.rs` from the public
Agent schema and `src/deployment_wire.rs` from the independently versioned
`deployment.proto` recording schema. Deployment DTOs reference the existing
control timestamp, lease, and backend enums without adding a worker message
kind or changing the private control protocol version.
`src/episode_wire.rs` is also generated from the independent `episode.proto`
offline archive schema. Its event entries contain canonical control DTO bytes
with per-event decoding bounds; it assigns no control message kind. Private
protocol 1.3 adds fault-event variants without changing the archive envelope.
The episode schema's 1.2 comment records its introduction baseline; current
readers also validate the additive 1.3 and 1.4 event variants. Protocol 1.4 records
session expiry before admission, preserving distinct control/execution clocks.
Protocol 1.5 adds joint state observation evidence with explicit lineage and
validity; its current is an electrical quantity, not torque.
Protocol 1.6 also preserves typed joint Skill proposals and requires an explicit
finite target; omitted targets are not interpreted as zero-angle commands.
Old live peers are rejected
by the exact-match header, not allowed to fail later while recording a fault.

The four archive digests in `protoc-35.1.sha256` were read from the assets of
the official [Protocol Buffers v35.1 release][release] through GitHub's release
API on 2026-09-02. They cover the initially supported macOS and Linux hosts on
ARM64 and x86-64. An archive for another host is not approved merely because
its executable prints the same version.

Provision the tool outside the repository:

```text
curl --fail --location \
  https://github.com/protocolbuffers/protobuf/releases/download/v35.1/<archive> \
  --output <temporary-path>/<archive>
cd <temporary-path>
shasum -a 256 -c <repository>/crates/kinetra-protocol/proto/protoc-35.1.sha256 \
  --ignore-missing
unzip <archive> -d protoc-35.1
```

`--ignore-missing` must still report exactly one checked archive and no failed
archive. Use an absolute executable path for the explicit regeneration gate:

```text
cargo run -p kinetra-protocol --example generate -- \
  --protoc <temporary-path>/protoc-35.1/bin/protoc
```

The generator rejects any version other than the exact output
`libprotoc 35.1`, generates into a newly created temporary directory, and
compares the resulting `kinetra.control.v1.rs` byte-for-byte with committed
`src/wire.rs`. It removes the temporary output and does not modify the
repository in the default mode. The `wire` module boundary excludes this raw
generated file from Rustfmt and generated-code-only Clippy style lints; applying
either tool directly to `wire.rs` would create an intentional regeneration
failure.

After a reviewed schema change, `--write` is an explicit mechanical update:

```text
cargo run -p kinetra-protocol --example generate -- \
  --protoc <temporary-path>/protoc-35.1/bin/protoc --write
```

Run the default non-mutating command again immediately afterward. Schema review,
the committed schema SHA-256 constant, conversion tests, and the complete Rust
gate remain separate requirements; successful code generation alone does not
authorize a wire-semantic change.

[release]: https://github.com/protocolbuffers/protobuf/releases/tag/v35.1

Protocol 1.7 adds copyable joint command evidence with an explicit velocity/Stop
oneof and an exclusive dispatch deadline bounded by permit expiry. This record
does not authorize writes or prove physical dispatch. Older peers are rejected.

Protocol 1.8 adds independent joint Stop reservation evidence (tag 48), bound to
its primary action. A reservation is not a submission or physical write.

Protocol 1.9 records accepted normal-arrival Stop submission separately from
reservation, preserving its actual submission time and completion deadline.

Protocol 1.10 adds accepted asynchronous joint owner completions (tag 50): ACK,
typed failure or supersession, with distinct occurrence and reception timestamps.
Missing variants, unknown failure codes and invalid chronology are rejected.
It does not encode rejected raw handoffs or complete joint recovery histories.
Older private-protocol peers are rejected at the header boundary.

Protocol 1.11 adds joint holding-deadline detection (tag 51), retaining primary
action identity, the exact exclusive deadline and actual detection time. Core
validation rejects early detection and incompatible clocks; replay requires an
independently configured holding interval. This event is not a Stop receipt.

Protocol 1.12 adds `JointFaultStopBound` (tag 52). It preserves the primary and
reserved Stop identities, original accepted submission and completion deadline,
and actual fault-binding time. Binding an existing arrival Stop cannot restart
its deadline or consume another permit. Verified holding recovery reuses existing
completion, observation, fallback-verification and non-success terminal events.

Protocol 1.13 reuses `DeadlineExceeded` for the independently bound joint Stop,
with Acknowledgement or Observation stage and its exact completion deadline.
This is a semantic compatibility change, with unchanged schema bytes and hash.
An explicit timeout precedes any completion received at or after the deadline;
accepted late results cannot revive the timed-out flight. Older peers are
rejected by the exact-match private header.

Protocol 1.14 adds semantic support for failed joint holding-recovery terminals
using existing `Terminal` receipts. `FallbackFailed` is bound to the first Stop
failure reception or completion/observation timeout, with the matching stage.
Terminals do not wait for missing owner completions. Exact pending primary/Stop
results can follow the terminal without changing its conclusion or occurrence.
Schema bytes and their hash remain unchanged; old private peers are rejected.

Independent episode archive version 2 reuses the same schema bytes. It permits
joint deferred evidence and completion tails after a fault task terminal while
requiring causal replay separately. Readers preserve version 1's stricter shape
and canonical re-encoding. This does not change the private control header.

Independent incremental episode stream version 3 reuses Archive/SealedArchive
DTOs as length-delimited, chained-checksum header/event/footer records. It does
not change schema bytes, sealed archive version 2 or private live protocol 1.14.
Recovery distinguishes a complete stream from an unfinished or torn prefix.

Private protocol 1.15 adds joint cancellation recovery semantics: an existing
CancellationRequested event binds to the exact independent Stop, preserving
adopted admission deadlines and cancelled/failed task outcomes. Schema bytes,
generated DTOs, sealed archive version 2 and incremental stream version 3 are
unchanged. Live peers remain exact-match because older replay cannot validate
this event sequence.

Private protocol 1.16 adds joint session-expiry recovery semantics using existing
WatchdogExpired and JointFaultStopBound messages. Replay validates the current
renewed lease and preserves adopted Stop timing/goals. Schema bytes, generated
DTOs, archive version 2 and incremental stream version 3 are unchanged. Live
peers remain exact-match to avoid accepting unsupported recovery histories.

Private protocol 1.17 adds `JointOwnerFailureDetected` at control-event tag 53.
It contains the exact non-ACK completion, original reception time and later
supervision time. Domain construction rejects ACKs, crossed clocks and reversed
chronology. DTOs were regenerated using pinned libprotoc 35.1 and prost-build
0.14.4; the control schema digest was updated. Public Agent, deployment and
Episode schema source bytes are unchanged. This supplies the event contract;
runtime emission and causal recovery replay remain a separate unfinished step.

Private protocol 1.18 connects that owner-failure event to runtime recording and
causal recovery replay, preserving first-cause precedence and exact Stop bounds.
It reuses the 1.17 schema bytes and generated DTOs. Live peers remain exact-match.

Private protocol 1.19 adds `JointObservationChecked` at event tag 54, retaining
state acquisition and explicit execution-owner comparison time. Automatic ACK
recording uses the existing `JointCompletionReceived` message. Qualified joint
outcomes require both operation times; legacy events remain structurally readable
but do not establish those outcomes. DTOs were regenerated with pinned libprotoc
35.1/prost-build 0.14.4 and the control schema digest was updated. Public Agent,
deployment and Episode schema source bytes and structural archive versions are
unchanged. Live peers remain exact-match.

Private protocol 1.20 adds `JointCompletionDeadlineReached` at event tag 55.
It preserves exact action identity, the awaiting-ACK/observation stage, original
exclusive deadline, first timeout detection and later supervision time. Core
construction enforces deadline <= detection <= supervision <= recording on one
clock, and rejects other stages. DTOs were regenerated with pinned libprotoc
35.1 and the control-schema digest updated from the exact source bytes. This is
the evidence contract for timeout recovery; automatic recording and causal
qualification of that recovery remain unfinished and fail closed.

Private protocol 1.21 qualifies automatic primary timeout recovery recording and
causal replay using the 1.20 evidence schema. It retains first detection separately
from immutable cause-selection time, preserves new/adopted Stop deadlines, and
requires measured Stop evidence before a physical conclusion. There is no DTO
schema change; exact peer version changes with the new runtime qualification.

Private protocol 1.22 qualifies normal-arrival Stop timeout as its own first
fault with the existing timeout event. It preserves original Stop identity,
phase and deadline, checks higher-priority fault bounds and retains late replies
without physical success. The schema and DTO bytes are unchanged from 1.21.

Private protocol 1.23 qualifies adopted Stop timeouts after late pre-fault replies
under holding, primary completion or session expiry. Reception at/after the
original Stop deadline preserves its awaiting-ACK timeout phase and consumes the
retained reply without revival or duplication. There is no schema/DTO change.

Private protocol 1.24 requires explicit actual ACK reception to qualify joint
observation-stage timeout, including adopted Stop. Legacy ACK records remain
structurally readable but cannot establish that phase. There is no DTO change.

Private protocol 1.25 adds `JointStopAdmissionRejected` at tag 56. It retains
validated Stop owner entry separately from the first valid post-return sample,
never emits accepted Stop binding, and qualifies an unverified fallback-failure
terminal. New DTOs are generated by libprotoc 35.1 and the control-schema digest
is updated from the exact source bytes. Sealed archive v2 and stream v3 formats
are unchanged; late primary results remain observable without task revival.

Private protocol 1.26 adds `JointArrivalStopAdmissionRejected` at tag 57. Arrival
selection, admission entry, original clipped deadline and post-return observation
are separate evidence. Actual refusal latches the first cause without accepting
a flight or claiming physical stopping. Pinned libprotoc 35.1 regenerates DTOs;
the exact control-schema digest is updated. Tag 56 and archive/stream formats
remain unchanged.

Private protocol 1.27 adds `JointArrivalStopAdmitted` at tag 58, preserving the
arrival decision independently of owner entry and the unchanged clipped deadline.
Legacy tag 49 qualifies only when the deadline is invariant over its possible
decision interval. Pinned libprotoc 35.1 regenerates DTOs and the exact schema
digest is updated. Existing archive and stream formats remain unchanged.
Private protocol 1.28 adds tag 59 for offline joint handoff-failure reports.
The typed reason, local-only sequence boundary and actual report time survive
archive roundtrip; no actuator submission or original-stream persistence is implied.


Private protocol 1.29 adds WorldIntentProposed at tag 60 and WorldMotionChecked
at tag 61, with complete small entity geometry/provenance, explicit stage,
configured profile and derived decision. Existing numeric tags are unchanged.
Pinned libprotoc 35.1 and prost-build 0.14.4 regenerate DTOs; the exact control
schema digest is updated. Decoding recomputes decisions and validates World
proposal deadlines rather than trusting wire flags. Public Agent schema remains
unchanged until its distinct World invocation is implemented.

Incremental Episode streams now use version 4. The ordinary reader rejects
version 3 without fallback. `LegacyEpisodeStreamRecovery` is a separate explicit
read-only diagnostic path for version 3, with no writer/resume/upgrade/archive
conversion API. It rejects mixed versions and both new World event kinds even
under a forged version-3 envelope; no World check is synthesized for old events.
Sealed archive envelope version 2 remains unchanged; it contains canonical event
DTO bytes, whose unknown/new tags older strict readers reject. Footer completeness
is structural evidence, not World causal replay or a physical success claim.
World execution/replay still require separate qualification before being exposed.


Private protocol 1.30 adds WorldCommandPrepared at tag 62. It records the exact
point-derived target, actual Stop or planar velocity, action/intent identities
and preparation time. Target and command frames are independently retained;
matching authority, selection, World checks and dispatch is a replay obligation.
The field grants no execution authority. Existing tags, public Agent schema,
stream version 4 and archive version 2 remain unchanged. The explicit version-3
read-only reader rejects this event as well as the two protocol-1.29 World kinds.
Pinned libprotoc 35.1 regenerates all four DTOs and the schema digest is updated.


Private protocol 1.31 adds `FallbackTrigger::WorldPrecondition` at enum value 10
and `ExecutionFailureReason::WorldPreconditionFailed` at enum value 17. These
preserve the distinction between World invalidation, policy failure and the
physical Stop outcome. Existing numeric tags/values are unchanged. Pinned
libprotoc 35.1 regenerates all four DTOs; the updated control schema digest is
`f4b027f5b8939e8ae7305311c1011187e24bad18433a081b3c72b9d4302481d4`.
Stream version 4 and archive envelope version 2 remain unchanged. The explicit
version-3 read-only gate also rejects these new enum values inside otherwise
old event variants; a forged old envelope cannot smuggle in World semantics.
Public Agent schema remains unchanged in this step.

## Protocol 1.32: complete public Agent World invocation

The shared fixed-frame protocol minor is 32. `InvokeSkill.arguments` adds tag 10,
`WorldMoveTo`, containing the read scene revision and exactly one complete
`WorldEntity`. Existing tags are unchanged. No caller-provided replacement target,
configured profile, device scope or authority is added. Agent conversion accepts
point landmarks only and validates identifier width/nonzero identity, finite
geometry/confidence, coherent provenance/time, exclusive request-time expiry and
immutable selection deadline. The selected geometry supplies the sole target.

The public Agent schema SHA-256 is
`1227bca020b21af98131185cb7bc931068d41d45dc8929faa6659b64fb8f32dc`.
The control, deployment and offline Episode schemas are unchanged. All four DTOs
are generated and verified byte-for-byte using libprotoc 35.1 / prost-build 0.14.4.
The header still requires the exact current major/minor; older peers fail before
body admission, with no coordinate fallback for a World invocation. Explicit
legacy Episode stream recovery remains independently read-only; no stream/archive
version or legacy World evidence policy changes in this revision.


## Protocol 1.33: trusted public Skill argument discovery

The fixed shared frame minor is 33. Public `SkillDescriptor` adds a bounded
argument-profile oneof for explicit planar motion, typed gripper command, or
World point-landmark motion. World metadata carries a non-zero control frame and
finite validated minimum confidence. Absence explicitly advertises no invocable
local route. Descriptions grant no authority and are not caller invocation
arguments. The local service derives them from its actual immutable route table,
overriding supplied metadata and rejecting registry/configuration mismatches.
The private capability-manifest digest remains a digest of existing domain
capability/skill descriptors; it does not cover the local route profiles.

All four committed DTO files are generated with the pinned libprotoc 35.1 and
prost-build 0.14.4. New Agent schema SHA-256:
`35f9073e66b2c6a4ece452d9d9cfa4aec4c12337c6c502a8404bbd7e56e5499d`.
Control/deployment/Episode schema definitions and stream/archive versions are
unchanged. Older shared frame minors reject exactly; no missing-profile or
World-to-coordinate downgrade is performed.


## Protocol 1.34: complete World selection-origin evidence

Private control event tag 63 adds `WorldModelPublicationBound`. It carries the
full selected entity/scene plus the existing bounded model-state input metadata,
inference completion, catalog publication and optional adapter payload expiry.
The root event belongs to the consuming motion execution; the nested input
retains its original inference execution identity. No model request identity is
rewritten, bulk bytes are not included and this witness does not authenticate a
producer or prove actual inference. The consuming owner records it before Skill
admission after exact selection/time and journal-capacity preflight checks.

The shared fixed frame minor is 34. All four committed DTOs were regenerated and
verified byte-for-byte with libprotoc 35.1/prost-build 0.14.4. Control schema SHA:
`0e306f43ae02fa9600bad5be528e166213f2dc44f762fcaab34f092f13bce8a9`.
Agent schema remains the 1.33 digest. Deployment/Episode schemas and independent
stream 4/archive 2 versions remain unchanged; unknown/malformed event bodies
reject, and the explicit read-only legacy stream 3 gate rejects this new World
witness under a forged old version. Current-source checks are recorded in
`docs/audit-0.5-world-bound-motion.md`.


## Protocol 1.35: complete atomic World source frames

Private control event tags 64/65 add `WorldFrameEntity` / `WorldFrameCommitted`.
Entries retain complete geometry/provenance and exact shared boundary metadata:
commit event identity, predecessor/new scene revisions, count and publication
time. Ordinals are bounded; count is 1..64; scene advances exactly once. Only
complete ordered entries plus their matching commit expose the incremental
update. Unmentioned entities remain retained; no deletion/reset is implied.
The core event constructor checks that commit metadata matches its event ID.
No camera/tensor bytes, frame transform or execution authority are included.

The shared frame minor is 35. All four DTOs were regenerated and independently
verified byte-for-byte with pinned libprotoc 35.1/prost-build 0.14.4. Control SHA:
`66e1c0ba393a2e19e5094445171500abf63bc7e15f40b5185f1367bd1c9ac3d0`.
Agent/deployment/Episode schemas and independent stream 4/archive 2 versions are
unchanged. Explicit read-only legacy stream 3 refuses both new frame event kinds
under a forged old version. Current source qualification and exact scopes are
recorded in `docs/audit-0.5-world-bound-motion.md`.


## Protocol 1.36: complete calibrated visual publication provenance

Private control event tag 66 adds `WorldVisualPublicationBound` with fixed RGB
image/prepared tensor reference metadata, explicit rectification, independent
calibration, pixel detection, checked metric record, frozen model artifact and
exact original two-field model request/timing. Image/tensor/probability-map bytes
are not embedded. Runtime records this witness, one full entity and its commit
atomically before catalog visibility. The existing one-field witness remains strict.

Shared exact-match frame minor is 36. All four DTOs use pinned libprotoc 35.1 /
prost-build 0.14.4; control schema SHA-256 is
`a1b75785abde7dd77f0d925cb7f3f2e9abf927502a8c7a710151a917abb88372`.
Agent/deployment/Episode schema definitions and stream 4/archive 2 are unchanged.
Legacy read-only stream 3 rejects this new evidence even if an attacker relabels
and reseals it as version 3. Metadata consistency does not prove original image
bytes, real-camera accuracy, actual model execution or publisher authenticity.
See `docs/audit-0.7-visual-world-publication.md` for evidence and unfinished
consuming Agent/action/joint replay acceptance.

## Protocol 1.37: owner-local visual calibration checks

Control event tag 67 adds `VisualMotionChecked`: original selected calibration,
optional accepted current snapshot, admission/command/verification stage, command
causal identity, actual timestamp and a computed eligibility decision. Decoding
reconstructs the typed calibration check and rejects a substituted decision.
Stop authority is independent of calibration freshness.

Shared exact-match frame minor is 37. All four DTOs use pinned libprotoc 35.1 /
prost-build 0.14.4. Control schema SHA-256 is
`619e8e51b727c61fd49a71eb48c81526e5146f609e727f82cdd438ea108a788c`.
Agent/deployment/Episode schema hashes and independent archive/stream versions
remain unchanged. Legacy stream 3 rejects these new checks even when a current
record is relabeled and correctly resealed as legacy.

## Protocol 1.38: explicit atomic accepted World absence

Control event tag 68 adds `WorldEntityInvalidated`: complete previous selection,
next contiguous scene revision, named perception/source/owner reason and actual
accepted absence timestamp. Decoding rejects missing fields, reserved identities,
impossible revisions/times and unknown reason codes. Previous provenance is
retained; absence is not implicit deletion or renewed freshness.

Shared exact-match frame minor is 38. All four DTOs use pinned libprotoc 35.1 /
prost-build 0.14.4. Control SHA-256 is
`e4c16ba2df0a4662d5500fc0cc3c5cd97c078c92099a1afc22e375e38f9ff735`.
Independent Agent/deployment/Episode schema hashes and archive/stream versions
remain unchanged. Source archives accept an explicit atomic invalidation tail;
structural storage does not replace exact causal predecessor checks in replay.
Legacy stream 3 refuses new absence evidence even when correctly resealed as old.
