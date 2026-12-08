//! Historical accepted-task reconstruction; no device, clock sampling or model IO.
use super::{
    TaskJournalError, TaskJournalRecord, TaskPlanCoordinator, TaskPlanError, TaskPlanPhase,
    TaskReplayOperation, TaskReplayOperationInput, TaskReplayOperationRecord,
    TaskReplayWorldContext, TaskTransition, TaskWorkKind, VisitAndReturnEvaluator, VisitGoalConfig,
    VisitGoalError, VisitTaskCompletion, journal_source::validate_count,
};
use crate::{
    BoundSkillPlan, CapabilityRegistry, ChildSettlement, PlanBindingError, WorldChildOutcome,
    WorldMotionProfile, WorldMotionSkillBridge,
};
use kinetra_core::{
    MotionObservation, SkillPlan, SkillPlanError, StateSnapshot, TaskDeclaration, Timestamp,
    WorldMotionIntent,
};
use std::{error::Error, fmt};

/// Explicitly untrusted historical record; construction grants no authority.
/// Replay must validate original declaration, counts, order and physical sources.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskReplayRecord {
    sequence: usize,
    at: Timestamp,
    transition: TaskTransition<WorldMotionIntent>,
}
impl TaskReplayRecord {
    /// Holds decoded historical data for independent validation, without admitting it.
    #[must_use]
    pub const fn new(
        sequence: usize,
        at: Timestamp,
        transition: TaskTransition<WorldMotionIntent>,
    ) -> Self {
        Self {
            sequence,
            at,
            transition,
        }
    }
    /// Returns untrusted original source sequence for codec/inspection adapters.
    #[must_use]
    pub const fn sequence(&self) -> usize {
        self.sequence
    }
    /// Returns the historical source time without refreshing it.
    #[must_use]
    pub const fn recorded_at(&self) -> Timestamp {
        self.at
    }
    /// Borrows untrusted source transition; replay must reconstruct and compare it.
    #[must_use]
    pub const fn transition(&self) -> &TaskTransition<WorldMotionIntent> {
        &self.transition
    }
}
impl From<&TaskJournalRecord<WorldMotionIntent>> for TaskReplayRecord {
    fn from(record: &TaskJournalRecord<WorldMotionIntent>) -> Self {
        Self::new(
            record.sequence(),
            record.recorded_at(),
            record.transition().clone(),
        )
    }
}
/// Bounded original source view; count/loss must come from the actual producer.
/// These values provide consistency, not source authentication or durability.
#[derive(Debug, Clone, Copy)]
pub struct TaskReplayInput<'a> {
    pub(super) declaration: &'a TaskDeclaration,
    pub(super) records: &'a [TaskReplayRecord],
}
impl<'a> TaskReplayInput<'a> {
    /// Checks capacity and exact producer count before any replay allocation.
    /// # Errors
    /// Rejects lost, oversized or truncated source; a running prefix is not completion.
    pub fn new(
        declaration: &'a TaskDeclaration,
        records: &'a [TaskReplayRecord],
        produced_count: usize,
        loss: bool,
    ) -> Result<Self, TaskReplayError> {
        validate_count(records.len(), produced_count, loss)?;
        Ok(Self {
            declaration,
            records,
        })
    }
}
/// Recomputed historical task result, never current feedback or a resume permit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskReplaySummary {
    phase: TaskPlanPhase,
    completion: Option<VisitTaskCompletion>,
    used: [u16; 7],
    records: usize,
    physical: usize,
}
impl TaskReplaySummary {
    /// Returns the reconstructed original phase; Ready/Executing is not completion.
    #[must_use]
    pub const fn phase(&self) -> TaskPlanPhase {
        self.phase
    }
    /// Returns original goal evidence only after all historical goal checks pass.
    #[must_use]
    pub const fn completion(&self) -> Option<VisitTaskCompletion> {
        self.completion
    }
    /// Returns cumulative original usage, including burned failed attempts.
    #[must_use]
    pub const fn used(&self, kind: TaskWorkKind) -> u16 {
        self.used[work_index(kind)]
    }
    /// Returns complete accepted source record count for this replay view.
    #[must_use]
    pub const fn records_replayed(&self) -> usize {
        self.records
    }
    /// Returns the number of distinct original physical outcomes consumed once.
    #[must_use]
    pub const fn physical_outcomes_replayed(&self) -> usize {
        self.physical
    }
}
/// Independent historical reconstruction using inward domain/runtime contracts.
#[derive(Debug, Clone, Copy, Default)]
pub struct TaskJournalReplay;
impl TaskJournalReplay {
    /// Reconstructs each accepted transition and compares its re-emitted original record.
    ///
    /// Run outside control. Caller independently authenticates/binds original
    /// runtime/generation, expected declaration, measured home and configuration.
    /// `physical` must come from complete original World/physical (and calibration
    /// where applicable) replay under those independent limits. This API cannot
    /// authenticate a producer or validate absent original streams by itself.
    /// No-op/fabricated transitions, altered ordinals/receipts and completion flags
    /// are refused. Missing physics is accepted only for a reproducible pure World
    /// bridge refusal before submission, never for a caller-chosen success.
    /// # Errors
    /// Retains original task, binding or goal rejection; rejects changed scope,
    /// records, missing/extra/reused physical outcomes or unjustified refusal.
    pub fn world(
        expected: &TaskDeclaration,
        input: TaskReplayInput<'_>,
        home: &StateSnapshot<MotionObservation>,
        physical: &[WorldChildOutcome],
        capabilities: &CapabilityRegistry,
        profile: &WorldMotionProfile,
        goal_config: VisitGoalConfig,
    ) -> Result<TaskReplaySummary, TaskReplayError> {
        let context =
            TaskReplayWorldContext::new(expected, home, capabilities, profile, goal_config);
        Self::world_with_context(context, input, physical)
    }
    /// Replays typed original records with an explicitly selected goal evidence policy.
    /// The caller independently binds every measurement source and original root.
    /// # Errors
    /// Rejects incomplete, foreign or changed records, physical results or goal sources.
    pub fn world_with_context(
        context: TaskReplayWorldContext<'_>,
        input: TaskReplayInput<'_>,
        physical: &[WorldChildOutcome],
    ) -> Result<TaskReplaySummary, TaskReplayError> {
        reconstruct(
            context,
            input.declaration,
            input.records.iter().map(TaskReplayOperationRecord::from),
            physical,
            |rebuilt| {
                input.records.get(rebuilt.sequence()).is_some_and(|source| {
                    source.recorded_at() == rebuilt.recorded_at()
                        && source.transition() == rebuilt.transition()
                })
            },
        )
    }
    /// Reconstructs decoded operations without deserializing a sealed settlement or receipt.
    ///
    /// Run outside control. The trusted codec adapter must compare EVERY field of
    /// each re-emitted record against the original complete canonical source payload
    /// in `check_record`, including original ordinal, proposal, receipt and phase.
    /// A callback that ignores fields provides only physical/goal reconstruction,
    /// not proof of source record fidelity. This API cannot authenticate a codec or
    /// producer, decode files, grant authority, restore a task or sample current time.
    ///
    /// Original context must be independently authenticated/bound; sealed `physical`
    /// must first be derived from original complete causal streams. A source cannot
    /// directly choose physical success or construct a trusted receipt via operations.
    /// # Errors
    /// Rejects changed contract, source counts/order/no-ops, comparison refusal,
    /// missing/duplicate/unused physical results and original task/goal rejection.
    pub fn world_operations(
        context: TaskReplayWorldContext<'_>,
        input: TaskReplayOperationInput<'_>,
        physical: &[WorldChildOutcome],
        check_record: impl FnMut(&TaskJournalRecord<WorldMotionIntent>) -> bool,
    ) -> Result<TaskReplaySummary, TaskReplayError> {
        reconstruct(
            context,
            input.declaration,
            input.records.iter().cloned(),
            physical,
            check_record,
        )
    }
}
fn reconstruct(
    context: TaskReplayWorldContext<'_>,
    declaration: &TaskDeclaration,
    records: impl ExactSizeIterator<Item = TaskReplayOperationRecord>,
    physical: &[WorldChildOutcome],
    mut check_record: impl FnMut(&TaskJournalRecord<WorldMotionIntent>) -> bool,
) -> Result<TaskReplaySummary, TaskReplayError> {
    if let Some(sources) = context.goal_observations {
        if sources.len() > 32
            || sources.len() > usize::from(context.expected.limits().motion_attempts())
        {
            return Err(TaskReplayError::Bounds);
        }
        for (i, source) in sources.iter().enumerate() {
            if source.task() != context.expected.identity()
                || sources[..i].iter().any(|old| {
                    old.id() == source.id() || old.execution_id() == source.execution_id()
                })
            {
                return Err(TaskReplayError::GoalObservationSource);
            }
        }
    }
    let record_count = records.len();
    if declaration != context.expected {
        return Err(TaskReplayError::Declaration);
    }
    if physical.len() > usize::from(context.expected.limits().motion_attempts()) {
        return Err(TaskReplayError::Bounds);
    }
    if physical.iter().enumerate().any(|(i, o)| {
        physical[..i]
            .iter()
            .any(|p| p.settlement().execution_id() == o.settlement().execution_id())
    }) {
        return Err(TaskReplayError::DuplicatePhysical);
    }
    let mut task = TaskPlanCoordinator::new(context.expected.clone());
    let mut goal = VisitAndReturnEvaluator::new(
        context.expected.clone(),
        context.home.clone(),
        context.goal_config,
    )
    .map_err(|e| TaskReplayError::Goal(Box::new(e)))?;
    let mut consumed = [false; 32];
    for (sequence, record) in records.enumerate() {
        if record.sequence != sequence {
            return Err(TaskReplayError::Record { sequence });
        }
        let before = task.journal().produced_count();
        apply(
            &mut task,
            &mut goal,
            &record,
            physical,
            &mut consumed,
            context,
        )?;
        if task.journal().produced_count() != before + 1 {
            return Err(TaskReplayError::Record { sequence });
        }
        let rebuilt = task
            .journal()
            .records()
            .last()
            .ok_or(TaskReplayError::Record { sequence })?;
        if rebuilt.sequence() != sequence
            || rebuilt.recorded_at() != record.at
            || !check_record(rebuilt)
        {
            return Err(TaskReplayError::Record { sequence });
        }
    }
    task.journal()
        .require_lossless()
        .map_err(TaskReplayError::Journal)?;
    if consumed[..physical.len()].iter().any(|used| !used) {
        return Err(TaskReplayError::UnusedPhysical);
    }
    if let Some(sources) = context.goal_observations {
        let accepted = task
            .journal()
            .records()
            .filter_map(|r| match r.transition() {
                TaskTransition::GoalObserved { observation, .. } => Some(*observation),
                _ => None,
            })
            .collect::<Vec<_>>();
        if sources.iter().any(|s| !accepted.contains(&s.id())) {
            return Err(TaskReplayError::UnusedGoalObservation);
        }
    }
    Ok(TaskReplaySummary {
        phase: task.phase(),
        completion: goal.completion(),
        used: work_kinds().map(|kind| task.used(kind)),
        records: record_count,
        physical: physical.len(),
    })
}
fn apply(
    task: &mut TaskPlanCoordinator<WorldMotionIntent>,
    goal: &mut VisitAndReturnEvaluator,
    record: &TaskReplayOperationRecord,
    physical: &[WorldChildOutcome],
    consumed: &mut [bool; 32],
    context: TaskReplayWorldContext<'_>,
) -> Result<(), TaskReplayError> {
    let capabilities = context.capabilities;
    let profile = context.profile;
    let at = record.at;
    match &record.operation {
        TaskReplayOperation::ReserveWork { kind } => {
            task.reserve_work(*kind, at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::BindPlan { plan } => {
            let skill = SkillPlan::single(&plan.descriptor, plan.capability, plan.intent)
                .map_err(TaskReplayError::Plan)?;
            let bound = BoundSkillPlan::bind(
                plan.identity,
                plan.descriptor.clone(),
                skill,
                &[plan.reservation],
            )
            .map_err(TaskReplayError::Binding)?;
            task.bind_plan(bound, plan.lease, at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::Activate { availability } => {
            task.activate(*availability, at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::RefuseActivation { availability } => {
            match task.activate(*availability, at) {
                Err(TaskPlanError::Plan(_)) => {}
                Err(e) => return Err(TaskReplayError::Task(Box::new(e))),
                Ok(_) => {
                    return Err(TaskReplayError::Record {
                        sequence: record.sequence,
                    });
                }
            }
        }
        TaskReplayOperation::SettleChild {
            execution,
            intent,
            settled_at,
        } => {
            let index = physical
                .iter()
                .position(|o| o.settlement().execution_id() == *execution);
            let original = if let Some(i) = index {
                if consumed[i] {
                    return Err(TaskReplayError::DuplicatePhysical);
                }
                let outcome = &physical[i];
                if outcome.settlement().intent_id() != *intent
                    || outcome.settlement().settled_at() != *settled_at
                    || task.last_activated_proposal() != Some(outcome.proposal())
                {
                    return Err(TaskReplayError::PhysicalProposal);
                }
                consumed[i] = true;
                outcome.settlement()
            } else {
                let original = unsubmitted(task, at, *settled_at, capabilities, profile)?;
                if original.execution_id() != *execution || original.intent_id() != *intent {
                    return Err(TaskReplayError::PhysicalProposal);
                }
                original
            };
            task.settle(original, at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::ObserveDeadline => {
            task.observe_time(at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::Stop { reason } => {
            task.stop(*reason, at)
                .map_err(|e| TaskReplayError::Task(Box::new(e)))?;
        }
        TaskReplayOperation::AcceptObservedGoal { .. } => {
            apply_observed_goal(task, goal, context, physical, consumed, record)?;
        }
        TaskReplayOperation::AcceptGoal { execution, intent } => {
            if context.goal_observations.is_some() {
                return Err(TaskReplayError::MissingGoalObservation);
            }
            let i = physical
                .iter()
                .position(|o| {
                    o.settlement().execution_id() == *execution
                        && o.settlement().intent_id() == *intent
                })
                .ok_or(TaskReplayError::MissingPhysical)?;
            if !consumed[i] {
                return Err(TaskReplayError::MissingPhysical);
            }
            goal.apply(task, &physical[i], at)
                .map_err(|e| TaskReplayError::Goal(Box::new(e)))?;
        }
    }
    Ok(())
}
fn apply_observed_goal(
    task: &mut TaskPlanCoordinator<WorldMotionIntent>,
    goal: &mut VisitAndReturnEvaluator,
    context: TaskReplayWorldContext<'_>,
    physical: &[WorldChildOutcome],
    consumed: &[bool; 32],
    record: &TaskReplayOperationRecord,
) -> Result<(), TaskReplayError> {
    let TaskReplayOperation::AcceptObservedGoal {
        execution,
        intent,
        observation,
    } = &record.operation
    else {
        return Err(TaskReplayError::MissingGoalObservation);
    };
    let sources = context
        .goal_observations
        .ok_or(TaskReplayError::MissingGoalObservation)?;
    let matching = sources
        .iter()
        .filter(|s| {
            s.id() == *observation && s.execution_id() == *execution && s.intent_id() == *intent
        })
        .collect::<Vec<_>>();
    if matching.len() != 1 {
        return Err(TaskReplayError::MissingGoalObservation);
    }
    let i = physical
        .iter()
        .position(|o| {
            o.settlement().execution_id() == *execution && o.settlement().intent_id() == *intent
        })
        .ok_or(TaskReplayError::MissingPhysical)?;
    if !consumed[i] {
        return Err(TaskReplayError::MissingPhysical);
    }
    goal.apply_observation(task, &physical[i], matching[0], record.at)
        .map_err(|e| TaskReplayError::Goal(Box::new(e)))?;
    Ok(())
}
fn unsubmitted(
    task: &TaskPlanCoordinator<WorldMotionIntent>,
    received_at: Timestamp,
    settled_at: Timestamp,
    capabilities: &CapabilityRegistry,
    profile: &WorldMotionProfile,
) -> Result<ChildSettlement, TaskReplayError> {
    let proposal = task
        .last_activated_proposal()
        .ok_or(TaskReplayError::MissingPhysical)?;
    if settled_at != proposal.proposed_at() || received_at != settled_at {
        return Err(TaskReplayError::MissingPhysical);
    }
    let refused = profile
        .validate_intent(*proposal.intent(), settled_at)
        .is_err()
        || WorldMotionSkillBridge::bridge(*proposal, capabilities, *profile, settled_at).is_err();
    if !refused {
        return Err(TaskReplayError::MissingPhysical);
    }
    Ok(ChildSettlement::bridge_refused(proposal, settled_at))
}
const fn work_index(kind: TaskWorkKind) -> usize {
    match kind {
        TaskWorkKind::ModelCall => 0,
        TaskWorkKind::MotionAttempt => 1,
        TaskWorkKind::StateQuery => 2,
        TaskWorkKind::Recovery => 3,
        TaskWorkKind::ReferenceSearch => 4,
        TaskWorkKind::CandidateSubmission => 5,
        TaskWorkKind::SimulationTrial => 6,
    }
}
const fn work_kinds() -> [TaskWorkKind; 7] {
    [
        TaskWorkKind::ModelCall,
        TaskWorkKind::MotionAttempt,
        TaskWorkKind::StateQuery,
        TaskWorkKind::Recovery,
        TaskWorkKind::ReferenceSearch,
        TaskWorkKind::CandidateSubmission,
        TaskWorkKind::SimulationTrial,
    ]
}
/// Named independent task replay rejection preserving original causes.
#[derive(Debug)]
pub enum TaskReplayError {
    /// Explicit goal measurement policy/source was not independently supplied.
    MissingGoalObservation,
    /// Independent observation source is duplicated or belongs to a foreign task.
    GoalObservationSource,
    /// An independently selected goal source was not consumed by the original record.
    UnusedGoalObservation,

    /// Source or physical outcome count exceeds immutable finite ceilings.
    Bounds,
    /// Producer loss or count mismatch cannot be hidden by a retained prefix.
    Incomplete,
    /// Untrusted source declaration differs from the independently expected contract.
    Declaration,
    /// Sequence, no-op or reconstructed original transition differs.
    Record {
        /// Original source index.
        sequence: usize,
    },
    /// Physical outcome has no original matching settlement/goal reference.
    UnusedPhysical,
    /// One child outcome is duplicated or consumed more than once.
    DuplicatePhysical,
    /// Required original physical result is absent; pure bridge did not refuse.
    MissingPhysical,
    /// Physical outcome is for another original full proposal.
    PhysicalProposal,
    /// Original binding/plan construction cause.
    Binding(PlanBindingError),
    /// Original bounded domain plan construction cause.
    Plan(SkillPlanError),
    /// Original coordinator refusal.
    Task(Box<TaskPlanError>),
    /// Original trusted goal evaluation rejection.
    Goal(Box<VisitGoalError>),
    /// Rebuilt accepted history lost evidence.
    Journal(TaskJournalError),
}
impl fmt::Display for TaskReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task historical replay rejected: {self:?}")
    }
}
impl Error for TaskReplayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Binding(e) => Some(e),
            Self::Plan(e) => Some(e),
            Self::Task(e) => Some(e.as_ref()),
            Self::Goal(e) => Some(e.as_ref()),
            Self::Journal(e) => Some(e),
            _ => None,
        }
    }
}
