//! Closed independent Context v1 DTOs; domain reconstruction never restores an owner.
#[path = "context_history_codec.rs"]
mod history;
#[path = "context_observation_codec.rs"]
mod observation;
use super::super::memory_archive::dto::{Bounded, Scope, Time};
use super::{CONTEXT_ARCHIVE_VERSION, ContextArchiveError as Error, MAX_CONTEXT_BODY_BYTES};
use crate::{decode_agent_task_declaration, encode_agent_task_declaration, evidence, wire};
use history::{History, Receipt};
use kinetra_core::{
    CapabilityId, CapabilityUnavailableReason, ContextActivePlan, ContextCapabilityStatus,
    ContextConfidenceStatus, ContextFrameStatus, ContextId, ContextOmissions, ContextPacket,
    ContextPacketInput, ContextSceneStatus, ContextTaskPhase, ContextTaskProgress,
    ContextTaskUsage, ContextTemporalStatus, ExecutionId, FrameId, IntentId, InvocationId,
    MAX_CONTEXT_BULK_REFERENCES, MAX_CONTEXT_CAPABILITIES, MAX_CONTEXT_RECEIPTS,
    MAX_CONTEXT_WORLD_ENTITIES, MAX_TASK_VISIT_TARGETS, PrincipalId, SessionId, SkillId,
    SkillRevision, SkillRunIdentity, TaskDeclaration, WorldEntityConfidence, WorldEntityId,
    WorldEntitySelection, WorldSceneRevision,
};
use observation::{Bulk, Capability, Robot};
use prost::Message;
use serde::{Deserialize, Serialize};
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}
fn world_bytes(w: WorldEntitySelection) -> Vec<u8> {
    evidence::encode_world_selection(w).encode_to_vec()
}
fn world_domain(bytes: &[u8]) -> Result<WorldEntitySelection, Error> {
    evidence::decode_world_selection(wire::WorldEntitySelection::decode(bytes).map_err(invalid)?)
        .map_err(invalid)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    invocation: [u8; 16],
    root: [u8; 16],
    skill: [u8; 16],
    revision: u64,
    principal: [u8; 16],
    session: [u8; 16],
    invoked: Time,
    deadline: Time,
    child: [u8; 16],
    intent: [u8; 16],
    capability: [u8; 16],
    world: Option<Vec<u8>>,
}
impl From<ContextActivePlan> for Plan {
    fn from(p: ContextActivePlan) -> Self {
        let i = p.identity();
        Self {
            invocation: i.invocation_id().as_u128().to_be_bytes(),
            root: i.root_execution_id().as_u128().to_be_bytes(),
            skill: i.skill_id().as_u128().to_be_bytes(),
            revision: i.revision().get(),
            principal: i.principal_id().as_u128().to_be_bytes(),
            session: i.session_id().as_u128().to_be_bytes(),
            invoked: i.invoked_at().into(),
            deadline: i.deadline().into(),
            child: p.child().as_u128().to_be_bytes(),
            intent: p.intent().as_u128().to_be_bytes(),
            capability: p.capability().as_u128().to_be_bytes(),
            world: p.world_target().map(world_bytes),
        }
    }
}
impl Plan {
    fn domain(self, d: &TaskDeclaration) -> Result<ContextActivePlan, Error> {
        Ok(ContextActivePlan::new(
            d,
            SkillRunIdentity::new(
                InvocationId::from_u128(u128::from_be_bytes(self.invocation)),
                ExecutionId::from_u128(u128::from_be_bytes(self.root)),
                SkillId::from_u128(u128::from_be_bytes(self.skill)),
                SkillRevision::new(self.revision).map_err(invalid)?,
                PrincipalId::from_u128(u128::from_be_bytes(self.principal)),
                SessionId::from_u128(u128::from_be_bytes(self.session)),
                self.invoked.domain()?,
                self.deadline.domain()?,
            ),
            ExecutionId::from_u128(u128::from_be_bytes(self.child)),
            IntentId::from_u128(u128::from_be_bytes(self.intent)),
            CapabilityId::from_u128(u128::from_be_bytes(self.capability)),
            self.world.map(|bytes| world_domain(&bytes)).transpose()?,
        )?)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Progress {
    phase: u8,
    usage: [u16; 8],
    visited: Bounded<[u8; 16], MAX_TASK_VISIT_TARGETS>,
    journal: usize,
    active: Option<Plan>,
}
impl From<&ContextTaskProgress> for Progress {
    fn from(p: &ContextTaskProgress) -> Self {
        let u = p.usage();
        Self {
            phase: match p.phase() {
                ContextTaskPhase::Ready => 0,
                ContextTaskPhase::RecoveryReady => 1,
                ContextTaskPhase::Bound => 2,
                ContextTaskPhase::Executing => 3,
                ContextTaskPhase::Stopping => 4,
                ContextTaskPhase::Stopped => 5,
                ContextTaskPhase::NeedsIntervention => 6,
                ContextTaskPhase::Completed => 7,
            },
            usage: [
                u.motions,
                u.recoveries,
                u.model_calls,
                u.queries,
                u.memory_queries,
                u.searches,
                u.candidates,
                u.trials,
            ],
            visited: Bounded(
                p.visited()
                    .iter()
                    .map(|v| v.as_u128().to_be_bytes())
                    .collect(),
            ),
            journal: p.journal_records(),
            active: p.active_plan().map(Into::into),
        }
    }
}
impl Progress {
    fn domain(self, d: &TaskDeclaration) -> Result<ContextTaskProgress, Error> {
        let [
            motions,
            recoveries,
            model_calls,
            queries,
            memory_queries,
            searches,
            candidates,
            trials,
        ] = self.usage;
        let visited = self
            .visited
            .0
            .into_iter()
            .map(|v| WorldEntityId::from_u128(u128::from_be_bytes(v)))
            .collect::<Vec<_>>();
        Ok(ContextTaskProgress::new(
            d,
            match self.phase {
                0 => ContextTaskPhase::Ready,
                1 => ContextTaskPhase::RecoveryReady,
                2 => ContextTaskPhase::Bound,
                3 => ContextTaskPhase::Executing,
                4 => ContextTaskPhase::Stopping,
                5 => ContextTaskPhase::Stopped,
                6 => ContextTaskPhase::NeedsIntervention,
                7 => ContextTaskPhase::Completed,
                _ => return Err(Error::Invalid),
            },
            ContextTaskUsage {
                motions,
                recoveries,
                model_calls,
                queries,
                memory_queries,
                searches,
                candidates,
                trials,
            },
            &visited,
            self.journal,
            self.active.map(|a| a.domain(d)).transpose()?,
        )?)
    }
}
fn temporal(t: ContextTemporalStatus) -> u8 {
    match t {
        ContextTemporalStatus::Current => 0,
        ContextTemporalStatus::Expired => 1,
        ContextTemporalStatus::UnknownClock => 2,
        ContextTemporalStatus::Future => 3,
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assessments {
    robot: Option<u8>,
    robot_same_frame: Option<bool>,
    world: Bounded<[u8; 4], MAX_CONTEXT_WORLD_ENTITIES>,
    capabilities: Bounded<u8, MAX_CONTEXT_CAPABILITIES>,
    bulk: Bounded<u8, MAX_CONTEXT_BULK_REFERENCES>,
}
impl From<&ContextPacket> for Assessments {
    fn from(p: &ContextPacket) -> Self {
        Self {
            robot: p.robot_temporal().map(temporal),
            robot_same_frame: p.robot_frame().map(|f| f == ContextFrameStatus::SameFrame),
            world: Bounded(
                p.world()
                    .iter()
                    .map(|w| {
                        [
                            temporal(w.temporal()),
                            u8::from(w.frame() == ContextFrameStatus::UnknownTransform),
                            u8::from(w.confidence() == ContextConfidenceStatus::Low),
                            u8::from(w.scene() == ContextSceneStatus::Changed),
                        ]
                    })
                    .collect(),
            ),
            capabilities: Bounded(
                p.capabilities()
                    .iter()
                    .map(|c| match c.status_at(p.assembled_at()) {
                        ContextCapabilityStatus::Available => 0,
                        ContextCapabilityStatus::Unavailable(r) => match r {
                            CapabilityUnavailableReason::UnknownCapability => 1,
                            CapabilityUnavailableReason::UnhealthyDevice => 2,
                            CapabilityUnavailableReason::InvalidLifecycleState => 3,
                            CapabilityUnavailableReason::OperatingModeRestriction => 4,
                            CapabilityUnavailableReason::MissingConfiguration => 5,
                            CapabilityUnavailableReason::StaleEvidence => 6,
                        },
                        ContextCapabilityStatus::Expired => 7,
                        ContextCapabilityStatus::UnknownClock => 8,
                        ContextCapabilityStatus::Future => 9,
                    })
                    .collect(),
            ),
            bulk: Bounded(p.bulk().iter().map(|b| temporal(b.temporal())).collect()),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    version: u32,
    id: [u8; 16],
    declaration: Vec<u8>,
    scope: Scope,
    at: Time,
    conditions: Option<[u64; 2]>,
    retention: Option<Time>,
    control_frame: [u8; 16],
    threshold_bits: u64,
    scene: u64,
    progress: Progress,
    robot: Option<Robot>,
    world: Bounded<Vec<u8>, MAX_CONTEXT_WORLD_ENTITIES>,
    capabilities: Bounded<Capability, MAX_CONTEXT_CAPABILITIES>,
    receipts: Bounded<Receipt, MAX_CONTEXT_RECEIPTS>,
    bulk: Bounded<Bulk, MAX_CONTEXT_BULK_REFERENCES>,
    history: History,
    omissions: [usize; 6],
    assessments: Assessments,
}
impl Packet {
    fn from_packet(p: &ContextPacket) -> Result<Self, Error> {
        let o = p.omissions();
        Ok(Self {
            version: CONTEXT_ARCHIVE_VERSION,
            id: p.id().get().to_be_bytes(),
            declaration: encode_agent_task_declaration(p.original()),
            scope: p.scope().into(),
            at: p.assembled_at().into(),
            conditions: p.conditions().map(|c| [c.body().get(), c.skill().get()]),
            retention: p.retention_now().map(Into::into),
            control_frame: p.control_frame().as_u128().to_be_bytes(),
            threshold_bits: p.minimum_confidence().get().to_bits(),
            scene: p.scene_revision().get(),
            progress: p.progress().into(),
            robot: p.robot().map(Into::into),
            world: Bounded(
                p.world()
                    .iter()
                    .map(|w| world_bytes(w.selection()))
                    .collect(),
            ),
            capabilities: Bounded(p.capabilities().iter().copied().map(Into::into).collect()),
            receipts: Bounded(p.receipts().iter().copied().map(Into::into).collect()),
            bulk: Bounded(p.bulk().iter().map(|b| b.descriptor().into()).collect()),
            history: History::from_memory(p.memory())?,
            omissions: [
                o.world,
                o.capabilities,
                o.receipts,
                o.receipt_sources_missing,
                o.receipt_sources_corrupt,
                o.receipt_sources_unchecked,
            ],
            assessments: p.into(),
        })
    }
    fn domain(self) -> Result<ContextPacket, Error> {
        if self.version != CONTEXT_ARCHIVE_VERSION {
            return Err(Error::Version);
        }
        let original = decode_agent_task_declaration(&self.declaration).map_err(invalid)?;
        let scope = self.scope.domain()?;
        let world = self
            .world
            .0
            .into_iter()
            .map(|bytes| world_domain(&bytes))
            .collect::<Result<Vec<_>, _>>()?;
        let capabilities = self
            .capabilities
            .0
            .into_iter()
            .map(Capability::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let receipts = self
            .receipts
            .0
            .into_iter()
            .map(Receipt::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let bulk = self
            .bulk
            .0
            .into_iter()
            .map(Bulk::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let [
            world_omitted,
            capabilities_omitted,
            older,
            missing,
            corrupt,
            unchecked,
        ] = self.omissions;
        Ok(ContextPacket::new(ContextPacketInput {
            id: ContextId::new(u128::from_be_bytes(self.id))?,
            original: &original,
            scope,
            at: self.at.domain()?,
            conditions: history::conditions(self.conditions)?,
            retention_now: self.retention.map(Time::domain).transpose()?,
            control_frame: FrameId::from_u128(u128::from_be_bytes(self.control_frame)),
            minimum_confidence: WorldEntityConfidence::new(f64::from_bits(self.threshold_bits))
                .map_err(invalid)?,
            scene_revision: WorldSceneRevision::new(self.scene),
            progress: self.progress.domain(&original)?,
            robot: self.robot.map(Robot::domain).transpose()?,
            world: &world,
            capabilities: &capabilities,
            receipts: &receipts,
            bulk: &bulk,
            memory: self.history.domain(self.scope, original.identity())?,
            omissions: ContextOmissions {
                world: world_omitted,
                capabilities: capabilities_omitted,
                receipts: older,
                receipt_sources_missing: missing,
                receipt_sources_corrupt: corrupt,
                receipt_sources_unchecked: unchecked,
            },
        })?)
    }
}
fn canonical<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(value)?;
    value.sort_all_objects();
    Ok(serde_json::to_vec(&value)?)
}
pub(super) fn encode(p: &ContextPacket) -> Result<Vec<u8>, Error> {
    let bytes = canonical(&Packet::from_packet(p)?)?;
    if bytes.len() > MAX_CONTEXT_BODY_BYTES {
        return Err(Error::Capacity);
    }
    Ok(bytes)
}
pub(super) fn decode(bytes: &[u8]) -> Result<ContextPacket, Error> {
    if bytes.len() > MAX_CONTEXT_BODY_BYTES {
        return Err(Error::Capacity);
    }
    let dto: Packet = serde_json::from_slice(bytes)?;
    if canonical(&dto)? != bytes {
        return Err(Error::Noncanonical);
    }
    let p = dto.domain()?;
    if encode(&p)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(p)
}
