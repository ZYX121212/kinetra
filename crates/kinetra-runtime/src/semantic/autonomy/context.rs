//! Ordinary non-control context assembly from one live original owner and captured views.
#[path = "context_memory.rs"]
mod memory;
use super::{
    TaskContextReadReservation, TaskJournalError, TaskPlanCoordinator, TaskPlanError,
    TaskPlanPhase, TaskTransition, TaskWorkKind,
};
use kinetra_core::{
    BulkDataDescriptor, ContextActivePlan, ContextCapability, ContextContractError, ContextId,
    ContextOmissions, ContextPacket, ContextPacketInput, ContextReceiptOutcome,
    ContextReceiptReference, ContextReceiptSource, ContextRobotState, ContextTaskPhase,
    ContextTaskProgress, ContextTaskUsage, ContextWorldEntity, FrameId,
    MAX_CONTEXT_BULK_REFERENCES, MAX_CONTEXT_CAPABILITIES, MAX_CONTEXT_RECEIPTS, MAX_CONTEXT_SCAN,
    MAX_CONTEXT_WORLD_ENTITIES, MAX_MEMORY_HITS, MAX_TASK_VISIT_TARGETS, MemoryConditions,
    MemoryId, MemoryRevision, MemoryScope, MemorySourceKind, MemorySourceStatus,
    SkillChildSettlementKind, SkillRunOutcome, TaskDeclaration, Timestamp, WorldEntityConfidence,
    WorldEntityId, WorldEntitySelection, WorldMotionIntent, WorldSceneRevision,
};
pub use memory::{ContextMemoryInput, ContextMemoryReadView};
use std::{error::Error, fmt, time::Duration};

/// Maximum synchronous bounded assembly interval; not a real-time scheduling guarantee.
pub const MAX_CONTEXT_ASSEMBLY_DURATION: Duration = Duration::from_millis(100);
/// Explicit independently commissioned semantic comparison, never inferred from prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextMemoryConflict {
    /// Original historical memory identity.
    pub memory: MemoryId,
    /// Exact original read revision.
    pub revision: MemoryRevision,
    /// Current independent World observation contradicting the historical assertion.
    pub entity: WorldEntityId,
}
/// Captured finite input views; no file/network/model callback or mutation ownership.
pub struct ContextAssemblyInput<'a> {
    /// Externally allocated causal context identity.
    pub id: ContextId,
    /// Trusted current body/skill profile.
    pub conditions: Option<MemoryConditions>,
    /// Independent trusted retention anchor.
    pub retention_now: Option<Timestamp>,
    /// Current commissioned control frame.
    pub control_frame: FrameId,
    /// Current independently selected confidence threshold.
    pub minimum_confidence: WorldEntityConfidence,
    /// Trusted current scene revision.
    pub scene_revision: WorldSceneRevision,
    /// Optional bounded scalar robot feedback.
    pub robot: Option<ContextRobotState>,
    /// Captured World view, at most 256 unique entities; never a lazy IO iterator.
    pub world: &'a [WorldEntitySelection],
    /// Captured device-free capability view, at most 256 unique IDs.
    pub capabilities: &'a [ContextCapability],
    /// At most four supplied recent original child references.
    pub receipts: &'a [ContextReceiptReference],
    /// Independent already captured original physical fact checks; must be nonblocking/bounded.
    pub receipt_sources: &'a dyn ContextReceiptSource,
    /// At most eight metadata-only bulk sensor descriptors.
    pub bulk: &'a [BulkDataDescriptor],
    /// Actual history read/current source-repository state or explicit unavailability.
    pub memory: ContextMemoryInput<'a>,
    /// At most eight distinct explicit semantic comparisons against current selected observations.
    pub conflicts: &'a [ContextMemoryConflict],
}
/// Immutable full declaration/scope facade. Recreating it cannot renew original counters or IDs.
#[derive(Debug)]
pub struct ContextAssembler {
    original: TaskDeclaration,
    scope: MemoryScope,
}
impl ContextAssembler {
    /// Binds operator scope to the unchanged original task; does not authenticate the caller.
    /// # Errors
    /// Rejects a foreign principal.
    pub fn new(
        original: TaskDeclaration,
        scope: MemoryScope,
    ) -> Result<Self, TaskContextAssemblyError> {
        if original.identity().principal() != scope.principal() {
            return Err(TaskContextAssemblyError::Binding);
        }
        Ok(Self { original, scope })
    }
    /// Assembles a finite navigation-task decision snapshot under original shared query budget.
    /// Only a trusted owner calls this; no model receives the coordinator. Captured callbacks
    /// must be bounded/non-IO. Failed post-admission work burns its original charge/context ID.
    /// Exact encoding/token budgets and late delivery are separately enforced by adapters.
    /// # Errors
    /// Rejects replaced declaration, reused causal ID, original closure/expiry/clock/budget,
    /// excessive/foreign views, invalid reference joins and late synchronous completion.
    pub fn assemble(
        &self,
        owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
        input: ContextAssemblyInput<'_>,
        at: Timestamp,
    ) -> Result<ContextPacket, TaskContextAssemblyError> {
        let read = self.begin(owner, input.id, at)?;
        self.finish(read, owner, input, at)
    }
    /// Charges the original owner before any non-control capture or IO begins.
    /// The returned single-use reservation is bound to this live owner and scope.
    /// # Errors
    /// Refuses changed declaration, repeated causal ID, closure, time or original budget.
    pub fn begin(
        &self,
        owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
        id: ContextId,
        at: Timestamp,
    ) -> Result<TaskContextReadReservation, TaskContextAssemblyError> {
        if owner.declaration() != &self.original {
            return Err(TaskContextAssemblyError::Binding);
        }
        owner.begin_context_read(id, self.scope, at)
    }
    /// Consumes an original admission after trusted bounded views have been captured.
    /// Source checks must be bounded and non-IO. Uses completion time for assessment;
    /// never refreshes source timestamps. All failures retain the original charge.
    /// # Errors
    /// Refuses substituted scope/ID/owner, closed task, late completion or invalid views.
    pub fn finish(
        &self,
        read: TaskContextReadReservation,
        owner: &TaskPlanCoordinator<WorldMotionIntent>,
        input: ContextAssemblyInput<'_>,
        at: Timestamp,
    ) -> Result<ContextPacket, TaskContextAssemblyError> {
        if owner.declaration() != &self.original
            || read.scope() != self.scope
            || read.id() != input.id
        {
            return Err(TaskContextAssemblyError::Binding);
        }
        owner.validate_context_read(&read, at)?;
        validate_views(&input)?;
        validate_memory_charge(owner, &input.memory)?;
        for selection in input.world {
            ContextWorldEntity::assess(
                *selection,
                input.control_frame,
                input.minimum_confidence,
                input.scene_revision,
                at,
            )?;
        }
        owner.journal().require_lossless()?;
        let progress = progress(owner)?;
        let world = select_world(&input, &self.original, &progress);
        validate_conflicts(&input, &world, at)?;
        let mut capabilities = input.capabilities.to_vec();
        capabilities.sort_by_key(|c| c.availability().capability_id().as_u128());
        let omitted_capabilities = capabilities.len().saturating_sub(MAX_CONTEXT_CAPABILITIES);
        capabilities.truncate(MAX_CONTEXT_CAPABILITIES);
        let (receipts, mut omissions) = select_receipts(owner, &input, at, self.scope)?;
        omissions.world = input.world.len() - world.len();
        omissions.capabilities = omitted_capabilities;
        let assessed_world = world
            .iter()
            .map(|selection| {
                ContextWorldEntity::assess(
                    *selection,
                    input.control_frame,
                    input.minimum_confidence,
                    input.scene_revision,
                    at,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let memory = input.memory.build(
            self.scope,
            self.original.identity(),
            input.conditions,
            input.retention_now,
            input.conflicts,
            &assessed_world,
        )?;
        let result = ContextPacket::new(ContextPacketInput {
            id: input.id,
            original: &self.original,
            scope: self.scope,
            at,
            conditions: input.conditions,
            retention_now: input.retention_now,
            control_frame: input.control_frame,
            minimum_confidence: input.minimum_confidence,
            scene_revision: input.scene_revision,
            progress,
            robot: input.robot,
            world: &world,
            capabilities: &capabilities,
            receipts: &receipts,
            bulk: input.bulk,
            memory,
            omissions,
        })?;
        owner.validate_context_read(&read, at)?;
        drop(read);
        Ok(result)
    }
}
fn validate_memory_charge(
    owner: &TaskPlanCoordinator<WorldMotionIntent>,
    memory: &ContextMemoryInput<'_>,
) -> Result<(), TaskContextAssemblyError> {
    let charge = match memory {
        ContextMemoryInput::Read(v) => Some(v.charge),
        ContextMemoryInput::UnavailableQuery { charge, .. } => Some(*charge),
        _ => None,
    };
    if charge.is_some_and(|c| {
        c.memory() > owner.memory_queries_used() || c.total() > owner.used(TaskWorkKind::StateQuery)
    }) {
        return Err(TaskContextAssemblyError::Binding);
    }
    Ok(())
}
fn validate_views(i: &ContextAssemblyInput<'_>) -> Result<(), TaskContextAssemblyError> {
    if i.world.len() > MAX_CONTEXT_SCAN
        || i.capabilities.len() > MAX_CONTEXT_SCAN
        || i.receipts.len() > MAX_CONTEXT_RECEIPTS
        || i.bulk.len() > MAX_CONTEXT_BULK_REFERENCES
        || i.conflicts.len() > MAX_MEMORY_HITS
    {
        return Err(TaskContextAssemblyError::Capacity);
    }
    if i.world.iter().enumerate().any(|(n, r)| {
        i.world[..n]
            .iter()
            .any(|v| v.record().entity_id() == r.record().entity_id())
    }) || i.capabilities.iter().enumerate().any(|(n, c)| {
        i.capabilities[..n]
            .iter()
            .any(|v| v.availability().capability_id() == c.availability().capability_id())
    }) || i.receipts.iter().enumerate().any(|(n, r)| {
        i.receipts[..n]
            .iter()
            .any(|v| v.source().kind() == r.source().kind() || v.execution() == r.execution())
    }) || i
        .conflicts
        .iter()
        .enumerate()
        .any(|(n, c)| i.conflicts[..n].iter().any(|v| v.memory == c.memory))
    {
        return Err(TaskContextAssemblyError::Binding);
    }
    Ok(())
}
fn select_world(
    i: &ContextAssemblyInput<'_>,
    original: &TaskDeclaration,
    p: &ContextTaskProgress,
) -> Vec<WorldEntitySelection> {
    let mut world = i.world.to_vec();
    world.sort_by_key(|s| {
        let id = s.record().entity_id();
        let priority = if i.conflicts.iter().any(|c| c.entity == id) {
            0
        } else if p
            .active_plan()
            .and_then(ContextActivePlan::world_target)
            .is_some_and(|s| s.record().entity_id() == id)
        {
            1
        } else if original.goal().targets().contains(&id) && !p.visited().contains(&id) {
            2
        } else if original.goal().home() == id {
            3
        } else if original.goal().targets().contains(&id) {
            4
        } else {
            5
        };
        (priority, id.as_u128())
    });
    world.truncate(MAX_CONTEXT_WORLD_ENTITIES);
    world
}
fn validate_conflicts(
    i: &ContextAssemblyInput<'_>,
    world: &[WorldEntitySelection],
    at: Timestamp,
) -> Result<(), TaskContextAssemblyError> {
    for c in i.conflicts {
        let s = world
            .iter()
            .find(|s| s.record().entity_id() == c.entity)
            .ok_or(TaskContextAssemblyError::Binding)?;
        if !ContextWorldEntity::assess(
            *s,
            i.control_frame,
            i.minimum_confidence,
            i.scene_revision,
            at,
        )?
        .is_current()
        {
            return Err(TaskContextAssemblyError::Binding);
        }
    }
    Ok(())
}
fn progress(
    owner: &TaskPlanCoordinator<WorldMotionIntent>,
) -> Result<ContextTaskProgress, TaskContextAssemblyError> {
    let mut activated = None;
    let mut active = None;
    let mut visited = Vec::with_capacity(MAX_TASK_VISIT_TARGETS);
    for r in owner.journal().records() {
        match r.transition() {
            TaskTransition::PlanBound {
                identity, child, ..
            } => {
                active = Some(ContextActivePlan::new(
                    owner.declaration(),
                    *identity,
                    child.reservation().execution_id(),
                    child.reservation().intent_id(),
                    child.capability_id(),
                    Some(child.intent().selection()),
                )?);
            }

            TaskTransition::Activated { proposal, .. } => {
                activated = Some((
                    proposal.execution_id(),
                    proposal.intent().selection().record().entity_id(),
                ));
            }
            TaskTransition::GoalAccepted { execution, .. }
            | TaskTransition::GoalObserved { execution, .. } => {
                let (id, entity) = activated.ok_or(TaskContextAssemblyError::Binding)?;
                if id != *execution {
                    return Err(TaskContextAssemblyError::Binding);
                }
                if owner.declaration().goal().targets().contains(&entity)
                    && !visited.contains(&entity)
                {
                    visited.push(entity);
                }
            }
            _ => {}
        }
    }
    visited.sort_by_key(|id| id.as_u128());
    let usage = ContextTaskUsage {
        motions: owner.used(TaskWorkKind::MotionAttempt),
        recoveries: owner.used(TaskWorkKind::Recovery),
        model_calls: owner.used(TaskWorkKind::ModelCall),
        queries: owner.used(TaskWorkKind::StateQuery),
        memory_queries: owner.memory_queries_used(),
        searches: owner.used(TaskWorkKind::ReferenceSearch),
        candidates: owner.used(TaskWorkKind::CandidateSubmission),
        trials: owner.used(TaskWorkKind::SimulationTrial),
    };
    Ok(ContextTaskProgress::new(
        owner.declaration(),
        phase(owner.phase()),
        usage,
        &visited,
        owner.journal().produced_count(),
        if matches!(
            owner.phase(),
            TaskPlanPhase::Bound | TaskPlanPhase::Executing | TaskPlanPhase::Stopping
        ) {
            active
        } else {
            None
        },
    )?)
}
fn phase(p: TaskPlanPhase) -> ContextTaskPhase {
    match p {
        TaskPlanPhase::Ready => ContextTaskPhase::Ready,
        TaskPlanPhase::RecoveryReady => ContextTaskPhase::RecoveryReady,
        TaskPlanPhase::Bound => ContextTaskPhase::Bound,
        TaskPlanPhase::Executing => ContextTaskPhase::Executing,
        TaskPlanPhase::Stopping => ContextTaskPhase::Stopping,
        TaskPlanPhase::Stopped => ContextTaskPhase::Stopped,
        TaskPlanPhase::NeedsIntervention => ContextTaskPhase::NeedsIntervention,
        TaskPlanPhase::Completed => ContextTaskPhase::Completed,
    }
}
fn select_receipts(
    owner: &TaskPlanCoordinator<WorldMotionIntent>,
    i: &ContextAssemblyInput<'_>,
    at: Timestamp,
    scope: MemoryScope,
) -> Result<(Vec<ContextReceiptReference>, ContextOmissions), TaskContextAssemblyError> {
    let mut recent = Vec::with_capacity(MAX_CONTEXT_RECEIPTS);
    let mut total: usize = 0;
    for r in owner.journal().records() {
        if let TaskTransition::ChildSettled {
            settlement,
            receipt,
            ..
        } = r.transition()
        {
            let outcome = match settlement.kind() {
                SkillChildSettlementKind::VerifiedSuccess => ContextReceiptOutcome::Success,
                SkillChildSettlementKind::PhysicalStateUncertain => ContextReceiptOutcome::Unknown,
                _ if receipt
                    .as_ref()
                    .is_some_and(|r| r.outcome() == SkillRunOutcome::Cancelled) =>
                {
                    ContextReceiptOutcome::Cancelled
                }
                _ => ContextReceiptOutcome::Failure,
            };
            if recent.len() == MAX_CONTEXT_RECEIPTS {
                recent.remove(0);
            }
            recent.push((
                settlement.execution_id(),
                outcome,
                settlement.settled_at(),
                r.recorded_at(),
            ));
            total += 1;
        }
    }
    for r in i.receipts {
        let s = r.source();
        let MemorySourceKind::Episode { execution, .. } = s.kind() else {
            return Err(TaskContextAssemblyError::Binding);
        };
        if s.scope() != scope
            || s.task() != owner.declaration().identity()
            || at.checked_duration_since(s.recorded_at()).is_err()
            || !recent.iter().any(|(id, outcome, settled, adopted)| {
                *id == execution
                    && *outcome == r.outcome()
                    && r.settled_at() == *settled
                    && r.adopted_at() == *adopted
            })
        {
            return Err(TaskContextAssemblyError::Binding);
        }
    }
    let mut selected = Vec::with_capacity(MAX_CONTEXT_RECEIPTS);
    let mut o = ContextOmissions {
        receipts: total.saturating_sub(MAX_CONTEXT_RECEIPTS),
        ..ContextOmissions::default()
    };
    for (id, _, _, _) in recent {
        let Some(r)=i.receipts.iter().find(|r|matches!(r.source().kind(),MemorySourceKind::Episode {execution,..} if execution==id)) else {
            o.receipt_sources_missing+=1;continue;
        };
        match i.receipt_sources.inspect(r) {
            MemorySourceStatus::Verified => selected.push(*r),
            MemorySourceStatus::Missing => o.receipt_sources_missing += 1,
            MemorySourceStatus::Corrupt => o.receipt_sources_corrupt += 1,
            MemorySourceStatus::Unchecked => o.receipt_sources_unchecked += 1,
        }
    }
    Ok((selected, o))
}
/// Named assembly refusal; owner counts/causal IDs remain burned after admission.
#[derive(Debug)]
pub enum TaskContextAssemblyError {
    /// Foreign declaration/view, repeated query identity or invalid original fact relationship.
    Binding,
    /// Captured input exceeds its finite ceiling.
    Capacity,
    /// Original remaining/local bounded assembly interval expired.
    Expired,
    /// Original task admission refused.
    Task(TaskPlanError),
    /// Original accepted history is incomplete.
    Journal(TaskJournalError),
    /// Finite data contract validation refused.
    Contract(ContextContractError),
}
impl From<TaskPlanError> for TaskContextAssemblyError {
    fn from(e: TaskPlanError) -> Self {
        Self::Task(e)
    }
}
impl From<TaskJournalError> for TaskContextAssemblyError {
    fn from(e: TaskJournalError) -> Self {
        Self::Journal(e)
    }
}
impl From<ContextContractError> for TaskContextAssemblyError {
    fn from(e: ContextContractError) -> Self {
        Self::Contract(e)
    }
}
impl fmt::Display for TaskContextAssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "context assembly rejected: {self:?}")
    }
}
impl Error for TaskContextAssemblyError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(e) => Some(e),
            Self::Journal(e) => Some(e),
            Self::Contract(e) => Some(e),
            _ => None,
        }
    }
}
