//! Finite decision data. Encoders/providers separately enforce exact byte/token budgets.
#[path = "context_history.rs"]
mod history;
#[path = "context_plan.rs"]
mod plan;
pub use plan::ContextActivePlan;
#[path = "context_learning.rs"]
mod learning;
#[path = "context_observation.rs"]
mod observation;
use crate::{
    FrameId, MemoryConditions, MemoryKind, MemoryRetentionStatus, MemoryScope, StateVersion,
    TaskDeclaration, Timestamp, WorldEntityConfidence, WorldEntityId, WorldEntitySelection,
    WorldSceneRevision,
};
pub use history::*;
pub use learning::*;
pub use observation::*;
use std::{error::Error, fmt};

/// Required complete encoded-context ceiling; an encoder must measure actual bytes.
pub const MAX_CONTEXT_BYTES: usize = 64 * 1024;
/// Maximum World entities in one decision snapshot.
pub const MAX_CONTEXT_WORLD_ENTITIES: usize = 8;
/// Maximum recent physical child references.
pub const MAX_CONTEXT_RECEIPTS: usize = 4;
/// Maximum device-free capability evaluations.
pub const MAX_CONTEXT_CAPABILITIES: usize = 8;
/// Maximum metadata-only bulk sensor references.
pub const MAX_CONTEXT_BULK_REFERENCES: usize = 8;
/// Maximum bounded source World/capability scan.
pub const MAX_CONTEXT_SCAN: usize = 256;
/// Required conservative provider input-token ceiling, including necessary continuation.
pub const MAX_CONTEXT_INPUT_TOKENS: u64 = 8_000;
/// Required provider output-token ceiling.
pub const MAX_CONTEXT_OUTPUT_TOKENS: u64 = 2_000;
/// Required original-task cumulative model-token ceiling; never reset by context revision.
pub const MAX_CONTEXT_TASK_TOKENS: u64 = 100_000;

/// Stable causal context identity; no task/plan/authority can be restored from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextId(u128);
impl ContextId {
    /// Validates an externally allocated nonzero identity.
    /// # Errors
    /// Rejects reserved zero.
    pub fn new(id: u128) -> Result<Self, ContextContractError> {
        if id == 0 {
            return Err(ContextContractError::InvalidIdentity);
        }
        Ok(Self(id))
    }
    /// Original numeric identity.
    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }
}
/// Original coordinator phase; distinct from independently measured physical stopping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTaskPhase {
    /// Ready for fresh work.
    Ready,
    /// Requires a newly charged recovery plan.
    RecoveryReady,
    /// Original child plan is bound.
    Bound,
    /// Original child is executing.
    Executing,
    /// Stop requested, without claiming stationary.
    Stopping,
    /// Task closed after stopping, without claiming the goal complete.
    Stopped,
    /// Original result requires human intervention.
    NeedsIntervention,
    /// Trusted original goal evaluator accepted final completion.
    Completed,
}
/// Cumulative original usage, never remaining/reset counters from a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextTaskUsage {
    /// All original admitted motion attempts.
    pub motions: u16,
    /// All original charged recovery decisions.
    pub recoveries: u16,
    /// All original model attempts.
    pub model_calls: u16,
    /// All original shared `StateQuery` charges, including this context read.
    pub queries: u16,
    /// Original Memory subset charges.
    pub memory_queries: u16,
    /// Original reference searches.
    pub searches: u16,
    /// Original candidate submissions.
    pub candidates: u16,
    /// Original isolated simulation trials.
    pub trials: u16,
}
/// Data projection of original accepted progress, not a proof reconstructed from model text.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextTaskProgress {
    phase: ContextTaskPhase,
    usage: ContextTaskUsage,
    visited: Box<[WorldEntityId]>,
    journal_records: usize,
    active: Option<ContextActivePlan>,
}
impl ContextTaskProgress {
    /// Retains bounded original-owner assertions; runtime derives them from the live journal.
    /// # Errors
    /// Rejects exceeded original budgets, duplicate/foreign visits and excessive journal count.
    pub fn new(
        original: &TaskDeclaration,
        phase: ContextTaskPhase,
        usage: ContextTaskUsage,
        visited: &[WorldEntityId],
        journal_records: usize,
        active: Option<ContextActivePlan>,
    ) -> Result<Self, ContextContractError> {
        let l = original.limits();
        if usage.motions > l.motion_attempts()
            || usage.recoveries > l.recoveries()
            || usage.model_calls > l.model_calls()
            || usage.queries > l.queries()
            || usage.searches > l.searches()
            || usage.candidates > l.candidates()
            || usage.trials > l.trials()
            || usage.memory_queries > crate::MAX_MEMORY_QUERIES_PER_TASK
            || usage.memory_queries > usage.queries
            || journal_records > 403
            || visited.len() > crate::MAX_TASK_VISIT_TARGETS
        {
            return Err(ContextContractError::Capacity);
        }
        if visited
            .iter()
            .enumerate()
            .any(|(i, id)| !original.goal().targets().contains(id) || visited[..i].contains(id))
            || (phase == ContextTaskPhase::Completed
                && visited.len() != original.goal().targets().len())
        {
            return Err(ContextContractError::Binding);
        }
        if matches!(phase, ContextTaskPhase::Bound | ContextTaskPhase::Executing)
            && active.is_none()
            || (!matches!(
                phase,
                ContextTaskPhase::Bound | ContextTaskPhase::Executing | ContextTaskPhase::Stopping
            ) && active.is_some())
        {
            return Err(ContextContractError::Binding);
        }
        if let Some(a) = active {
            ContextActivePlan::new(
                original,
                a.identity(),
                a.child(),
                a.intent(),
                a.capability(),
                a.world_target(),
            )?;
        }
        Ok(Self {
            active,
            phase,
            usage,
            visited: visited.into(),
            journal_records,
        })
    }
    /// Original admitted active child data, separately from current sensor state.
    #[must_use]
    pub const fn active_plan(&self) -> Option<ContextActivePlan> {
        self.active
    }
    /// Original coordination phase, not physical goal inference.
    #[must_use]
    pub const fn phase(&self) -> ContextTaskPhase {
        self.phase
    }
    /// Original cumulative counts.
    #[must_use]
    pub const fn usage(&self) -> ContextTaskUsage {
        self.usage
    }
    /// Original plan admission count; zero means no plan was admitted yet.
    #[must_use]
    pub const fn plan_version(&self) -> StateVersion {
        StateVersion::new(self.usage.motions as u64)
    }
    /// Targets accepted by the original goal evaluator, not historical memory claims.
    #[must_use]
    pub fn visited(&self) -> &[WorldEntityId] {
        &self.visited
    }
    /// Exact original retained transition count at assembly.
    #[must_use]
    pub const fn journal_records(&self) -> usize {
        self.journal_records
    }
}
/// Explicit capacity omissions. Unknown/expired observations remain in their selected slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContextOmissions {
    /// Source World candidates omitted for the eight-entity ceiling.
    pub world: usize,
    /// Source capabilities omitted for the eight-evaluation ceiling.
    pub capabilities: usize,
    /// Older original settled children omitted for the four-receipt ceiling.
    pub receipts: usize,
    /// Settled children in the selected recent window lacking a supplied original source.
    pub receipt_sources_missing: usize,
    /// Recent child references with inconsistent independently captured sources.
    pub receipt_sources_corrupt: usize,
    /// Recent child references with no independent source check.
    pub receipt_sources_unchecked: usize,
}
/// Unvalidated constructor input. It cannot grant execution or authenticate sources.
pub struct ContextPacketInput<'a> {
    /// Externally allocated causal context identity.
    pub id: ContextId,
    /// Complete unchanged original task declaration.
    pub original: &'a TaskDeclaration,
    /// Trusted user/robot binding.
    pub scope: MemoryScope,
    /// Original assembly clock instant.
    pub at: Timestamp,
    /// Current trusted body/skill applicability.
    pub conditions: Option<MemoryConditions>,
    /// Current trusted retention anchor, separately from sensor/task time.
    pub retention_now: Option<Timestamp>,
    /// Current commissioned control frame; no transform is inferred.
    pub control_frame: FrameId,
    /// Current commissioned confidence threshold.
    pub minimum_confidence: WorldEntityConfidence,
    /// Trusted current scene revision.
    pub scene_revision: WorldSceneRevision,
    /// Original owner progress projection.
    pub progress: ContextTaskProgress,
    /// Optional scalar feedback, never a bulk payload.
    pub robot: Option<ContextRobotState>,
    /// At most eight relevant World candidates, including explicitly uncertain candidates.
    pub world: &'a [WorldEntitySelection],
    /// At most eight device-free capability evaluations.
    pub capabilities: &'a [ContextCapability],
    /// At most four original recent child references.
    pub receipts: &'a [ContextReceiptReference],
    /// At most eight bulk metadata descriptors.
    pub bulk: &'a [crate::BulkDataDescriptor],
    /// Historical/excluded data from current source/repository rechecks.
    pub memory: ContextMemory,
    /// Explicit bounded omissions/source gaps.
    pub omissions: ContextOmissions,
}
/// Bounded immutable decision data, never current execution permission or source authentication.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextPacket {
    id: ContextId,
    original: TaskDeclaration,
    scope: MemoryScope,
    at: Timestamp,
    conditions: Option<MemoryConditions>,
    retention_now: Option<Timestamp>,
    control_frame: FrameId,
    minimum_confidence: WorldEntityConfidence,
    scene_revision: WorldSceneRevision,
    progress: ContextTaskProgress,
    robot: Option<ContextRobotState>,
    robot_temporal: Option<ContextTemporalStatus>,
    world: Box<[ContextWorldEntity]>,
    capabilities: Box<[ContextCapability]>,
    receipts: Box<[ContextReceiptReference]>,
    bulk: Box<[ContextBulkReference]>,
    memory: ContextMemory,
    omissions: ContextOmissions,
}
impl ContextPacket {
    /// Validates finite identity/time/scope/history shape and derives observation assessments.
    /// Exact encoded bytes/provider tokens must additionally be measured by their adapters.
    /// # Errors
    /// Rejects foreign task/scope, capacity overflow, invalid provenance, future historical
    /// references, expired/inapplicable historical bodies and unsupported conflict claims.
    pub fn new(input: ContextPacketInput<'_>) -> Result<Self, ContextContractError> {
        Self::validate_binding(&input)?;
        Self::validate_capacity(&input)?;
        let world: Vec<_> = input
            .world
            .iter()
            .map(|s| {
                ContextWorldEntity::assess(
                    *s,
                    input.control_frame,
                    input.minimum_confidence,
                    input.scene_revision,
                    input.at,
                )
            })
            .collect::<Result<_, _>>()?;
        Self::validate_history(&input, &world)?;
        let robot_temporal = input
            .robot
            .as_ref()
            .map(|r| r.assess(input.at))
            .transpose()?;
        let bulk = input
            .bulk
            .iter()
            .map(|d| ContextBulkReference::assess(*d, input.at))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            id: input.id,
            original: input.original.clone(),
            scope: input.scope,
            at: input.at,
            conditions: input.conditions,
            retention_now: input.retention_now,
            control_frame: input.control_frame,
            minimum_confidence: input.minimum_confidence,
            scene_revision: input.scene_revision,
            progress: input.progress,
            robot: input.robot,
            robot_temporal,
            world: world.into_boxed_slice(),
            capabilities: input.capabilities.into(),
            receipts: input.receipts.into(),
            bulk: bulk.into_boxed_slice(),
            memory: input.memory,
            omissions: input.omissions,
        })
    }
    fn validate_binding(i: &ContextPacketInput<'_>) -> Result<(), ContextContractError> {
        if i.scope.principal() != i.original.identity().principal()
            || i.control_frame.as_u128() == 0
            || i.original.identity().require_live_at(i.at).is_err()
        {
            return Err(ContextContractError::Binding);
        }
        ContextTaskProgress::new(
            i.original,
            i.progress.phase(),
            i.progress.usage(),
            i.progress.visited(),
            i.progress.journal_records(),
            i.progress.active_plan(),
        )?;
        if i.progress.active_plan().is_some_and(|a| {
            i.at.checked_duration_since(a.identity().invoked_at())
                .is_err()
        }) {
            return Err(ContextContractError::Binding);
        }
        if let Some(c) = i.memory.charge() {
            if c.memory() > i.progress.usage().memory_queries
                || c.total() > i.progress.usage().queries
            {
                return Err(ContextContractError::Binding);
            }
        }
        if let Some(q) = i.memory.query() {
            if q.scope() != i.scope
                || q.task() != i.original.identity()
                || i.memory.queried_at().is_none_or(|t| {
                    i.at.checked_duration_since(t).is_err()
                        || t.checked_duration_since(i.original.identity().declared_at())
                            .is_err()
                })
            {
                return Err(ContextContractError::Binding);
            }
        }
        Ok(())
    }
    fn validate_capacity(i: &ContextPacketInput<'_>) -> Result<(), ContextContractError> {
        let o = i.omissions;
        let gaps = o
            .receipt_sources_missing
            .checked_add(o.receipt_sources_corrupt)
            .and_then(|n| n.checked_add(o.receipt_sources_unchecked))
            .ok_or(ContextContractError::Capacity)?;
        if i.world.len() > MAX_CONTEXT_WORLD_ENTITIES
            || i.capabilities.len() > MAX_CONTEXT_CAPABILITIES
            || i.receipts.len() > MAX_CONTEXT_RECEIPTS
            || i.bulk.len() > MAX_CONTEXT_BULK_REFERENCES
            || i.world
                .len()
                .checked_add(o.world)
                .is_none_or(|n| n > MAX_CONTEXT_SCAN)
            || i.capabilities
                .len()
                .checked_add(o.capabilities)
                .is_none_or(|n| n > MAX_CONTEXT_SCAN)
            || i.receipts
                .len()
                .checked_add(gaps)
                .is_none_or(|n| n > MAX_CONTEXT_RECEIPTS)
            || i.receipts
                .len()
                .checked_add(gaps)
                .and_then(|n| n.checked_add(o.receipts))
                .is_none_or(|n| n > usize::from(i.progress.usage().motions))
        {
            return Err(ContextContractError::Capacity);
        }
        if i.world.iter().enumerate().any(|(n, s)| {
            i.world[..n]
                .iter()
                .any(|v| v.record().entity_id() == s.record().entity_id())
        }) || i.capabilities.iter().enumerate().any(|(n, c)| {
            i.capabilities[..n]
                .iter()
                .any(|v| v.availability().capability_id() == c.availability().capability_id())
        }) || i
            .bulk
            .iter()
            .enumerate()
            .any(|(n, b)| i.bulk[..n].iter().any(|v| v.handle() == b.handle()))
        {
            return Err(ContextContractError::Binding);
        }
        Ok(())
    }
    fn validate_history(
        i: &ContextPacketInput<'_>,
        world: &[ContextWorldEntity],
    ) -> Result<(), ContextContractError> {
        for (n, r) in i.receipts.iter().enumerate() {
            let source = r.source();
            if source.scope() != i.scope
                || source.task() != i.original.identity()
                || i.at.checked_duration_since(source.recorded_at()).is_err()
                || i.at.checked_duration_since(r.settled_at()).is_err()
                || i.at.checked_duration_since(r.adopted_at()).is_err()
                || i.receipts[..n]
                    .iter()
                    .any(|v| v.source().kind() == source.kind() || v.execution() == r.execution())
            {
                return Err(ContextContractError::Binding);
            }
        }
        for e in i.memory.entries() {
            if let ContextMemoryEntry::Historical { record, usage } = e {
                if record.scope() != i.scope
                    || matches!(record.kind(),MemoryKind::Task(t) if t!=i.original.identity())
                    || (record.conditions().is_some() && record.conditions() != i.conditions)
                    || record.retention().status(i.retention_now) != MemoryRetentionStatus::Retained
                {
                    return Err(ContextContractError::Binding);
                }
                if let ContextMemoryUse::Contradicted(id) = usage {
                    if !world
                        .iter()
                        .any(|w| w.selection().record().entity_id() == *id && w.is_current())
                    {
                        return Err(ContextContractError::Binding);
                    }
                }
            }
        }
        Ok(())
    }
    /// Original causal context ID.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.id
    }
    /// Complete original declaration and all unchanged task ceilings.
    #[must_use]
    pub const fn original(&self) -> &TaskDeclaration {
        &self.original
    }
    /// Operator-bound logical scope, never an actuator.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Original assembly time; decoding/retrieval cannot refresh it.
    #[must_use]
    pub const fn assembled_at(&self) -> Timestamp {
        self.at
    }
    /// Original trusted body/skill applicability.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.conditions
    }
    /// Independent retention check anchor.
    #[must_use]
    pub const fn retention_now(&self) -> Option<Timestamp> {
        self.retention_now
    }
    /// Original commissioned control frame; no inferred conversion.
    #[must_use]
    pub const fn control_frame(&self) -> FrameId {
        self.control_frame
    }
    /// Original commissioned confidence threshold.
    #[must_use]
    pub const fn minimum_confidence(&self) -> WorldEntityConfidence {
        self.minimum_confidence
    }
    /// Original current-scene assertion.
    #[must_use]
    pub const fn scene_revision(&self) -> WorldSceneRevision {
        self.scene_revision
    }
    /// Original progress and cumulative work counts.
    #[must_use]
    pub const fn progress(&self) -> &ContextTaskProgress {
        &self.progress
    }
    /// Original scalar robot feedback, if present.
    #[must_use]
    pub const fn robot(&self) -> Option<&ContextRobotState> {
        self.robot.as_ref()
    }
    /// Explicit original robot freshness; none means missing robot feedback.
    #[must_use]
    pub const fn robot_temporal(&self) -> Option<ContextTemporalStatus> {
        self.robot_temporal
    }
    /// Original coordinate assessment for planar robot feedback; no conversion is performed.
    #[must_use]
    pub fn robot_frame(&self) -> Option<ContextFrameStatus> {
        self.robot.as_ref().and_then(|r| match r {
            ContextRobotState::Motion(s) => {
                Some(if s.state().pose().frame() == self.control_frame {
                    ContextFrameStatus::SameFrame
                } else {
                    ContextFrameStatus::UnknownTransform
                })
            }
            ContextRobotState::Joint(_) | ContextRobotState::Gripper(_) => None,
        })
    }
    /// At most eight unchanged World observations, with explicit uncertainty dimensions.
    #[must_use]
    pub fn world(&self) -> &[ContextWorldEntity] {
        &self.world
    }
    /// At most eight device-free capability evaluations and restrictions.
    #[must_use]
    pub fn capabilities(&self) -> &[ContextCapability] {
        &self.capabilities
    }
    /// At most four recent original physical child references.
    #[must_use]
    pub fn receipts(&self) -> &[ContextReceiptReference] {
        &self.receipts
    }
    /// At most eight metadata-only bulk references; no payload bytes are stored.
    #[must_use]
    pub fn bulk(&self) -> &[ContextBulkReference] {
        &self.bulk
    }
    /// Historical/excluded Memory slots, separately from current observations.
    #[must_use]
    pub const fn memory(&self) -> &ContextMemory {
        &self.memory
    }
    /// Explicit finite capacity/source omissions.
    #[must_use]
    pub const fn omissions(&self) -> ContextOmissions {
        self.omissions
    }
    /// Counts required unvisited goal entities/home lacking an independently current selected observation.
    /// This diagnostic does not validate current goal success or authorize execution.
    #[must_use]
    pub fn missing_goal_observations(&self) -> usize {
        let home = self.original.goal().home();
        self.original
            .goal()
            .targets()
            .iter()
            .filter(|id| !self.progress.visited().contains(id))
            .chain(std::iter::once(&home))
            .filter(|id| {
                !self
                    .world
                    .iter()
                    .any(|w| w.selection().record().entity_id() == **id && w.is_current())
            })
            .count()
    }
}
/// Typed finite-context contract failure; no failure means a healthy empty history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextContractError {
    /// Reserved identity or incoherent scalar observation metadata.
    InvalidIdentity,
    /// Original scope/task/history/current-observation relationship is invalid.
    Binding,
    /// A finite input or omission count exceeds its ceiling.
    Capacity,
}
impl fmt::Display for ContextContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "context contract rejected: {self:?}")
    }
}
impl Error for ContextContractError {}
