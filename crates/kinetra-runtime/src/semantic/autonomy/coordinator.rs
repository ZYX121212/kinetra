//! One bounded task owns sequential sealed plans; no model or actuator handles.
#[path = "context_budget.rs"]
mod context_budget;
pub use context_budget::TaskContextReadReservation;
#[path = "memory_read_budget.rs"]
mod memory_read;
use super::{
    TaskBudgetError, TaskJournal, TaskJournalError, TaskTransition, TaskWorkBudget, TaskWorkKind,
    TaskWorkReservation,
};
use crate::{
    BoundSkillPlan, ChildSettlement, ChildSettlementKind, SkillCoordinatorError,
    SkillPlanCancellationRequest, SkillPlanCoordinator, SkillRunLease,
};
use kinetra_core::{
    CancellationReason, CancellationSupport, CapabilityAvailability, ExecutionId, IntentId,
    IntentProposal, InvocationId, SkillRunPhase, SkillRunReceipt, TaskContractError,
    TaskDeclaration, TimeError, Timestamp,
};
pub use memory_read::{MAX_TASK_MEMORY_QUERIES, TaskMemoryReadError, TaskMemoryReadReservation};
use std::{error::Error, fmt};

/// Task coordination phase. A successful child never declares the goal complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPlanPhase {
    /// Ready for a freshly observed and authorized one-child plan.
    Ready,
    /// A failed attempt requires a new plan charged to the original recovery cap.
    RecoveryReady,
    /// One sealed plan is bound but has not activated its child.
    Bound,
    /// The sole child is executing; no other motion can be bound.
    Executing,
    /// No new work is permitted; the owner must stop and settle the active child.
    Stopping,
    /// Closed to new work; this does not assert physical goal completion.
    Stopped,
    /// Original settlement cannot establish a safe physical state.
    NeedsIntervention,
    /// A trusted task goal evaluator proved completion; new work is closed.
    Completed,
}
#[derive(Debug, Clone, Copy)]
struct PlanIds {
    invocation: InvocationId,
    root: ExecutionId,
    child: ExecutionId,
    intent: IntentId,
}
/// Cumulative task budget, bounded identity history and the only active subplan.
///
/// This is trusted orchestration, not caller authentication, durable task-ID
/// deduplication or goal verification. The owner must retain original events and
/// allocate unique task identities. No API exposes a device or a mutable plan.
/// Only single-primary plans without internal recovery are supported: a recovery
/// decision creates another fresh plan under the same original task budget.
#[derive(Debug)]
pub struct TaskPlanCoordinator<I> {
    budget: TaskWorkBudget,
    memory_reads: u16,
    context_query_ids: [Option<kinetra_core::ContextId>; 128],
    memory_query_ids:
        [Option<kinetra_core::CorrelationId>; kinetra_core::MAX_MEMORY_QUERIES_PER_TASK as usize],
    memory_lineage: std::sync::Arc<()>,
    journal: TaskJournal<I>,
    active: Option<SkillPlanCoordinator<I>>,
    history: Box<[Option<PlanIds>]>,
    history_len: usize,
    phase: TaskPlanPhase,
    last_at: Timestamp,
    last_receipt: Option<SkillRunReceipt>,
    last_activated_proposal: Option<IntentProposal<I>>,
    active_lease_until: Option<Timestamp>,
}
impl<I: Copy> TaskPlanCoordinator<I> {
    /// Allocates finite identity storage once, outside the control path.
    #[must_use]
    pub fn new(declaration: TaskDeclaration) -> Self {
        let last_at = declaration.identity().declared_at();
        let capacity = usize::from(declaration.limits().motion_attempts());
        Self {
            journal: TaskJournal::new(declaration.clone()),
            budget: TaskWorkBudget::new(declaration),
            memory_reads: 0,
            context_query_ids: [None; 128],
            memory_query_ids: [None; kinetra_core::MAX_MEMORY_QUERIES_PER_TASK as usize],
            memory_lineage: std::sync::Arc::new(()),
            active: None,
            history: vec![None; capacity].into_boxed_slice(),
            history_len: 0,
            phase: TaskPlanPhase::Ready,
            last_at,
            last_receipt: None,
            last_activated_proposal: None,
            active_lease_until: None,
        }
    }
    /// Borrows the unchanged original goal, identity, deadline and limits.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        self.budget.declaration()
    }
    /// Returns coordination status, never a claim of goal completion.
    #[must_use]
    pub const fn phase(&self) -> TaskPlanPhase {
        self.phase
    }
    /// Returns cumulative usage across all subplans, including failed admissions.
    #[must_use]
    pub const fn used(&self, kind: TaskWorkKind) -> u16 {
        self.budget.used(kind)
    }
    /// Borrows the last original terminal subplan receipt, if one exists.
    #[must_use]
    pub const fn last_receipt(&self) -> Option<&SkillRunReceipt> {
        self.last_receipt.as_ref()
    }
    pub(super) const fn last_activated_proposal(&self) -> Option<&IntentProposal<I>> {
        self.last_activated_proposal.as_ref()
    }
    /// Borrows all original accepted transition evidence; no device or mutation API.
    /// This does not prove persistence, full ingress/model history or physical success.
    #[must_use]
    pub const fn journal(&self) -> &TaskJournal<I> {
        &self.journal
    }
    /// Reserves non-motion work without providing an actuator permission.
    ///
    /// # Errors
    /// Rejects motion/recovery reservations (binding owns them), closed phases, bad time
    /// and exhausted original budgets. Stop requests use a separate path.
    pub fn reserve_work(
        &mut self,
        kind: TaskWorkKind,
        at: Timestamp,
    ) -> Result<TaskWorkReservation, TaskPlanError> {
        if matches!(kind, TaskWorkKind::MotionAttempt | TaskWorkKind::Recovery) {
            return Err(TaskPlanError::WorkRequiresPlan(kind));
        }
        self.require_open()?;
        self.check_time(at)?;
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        let reservation = self
            .budget
            .reserve(kind, at)
            .map_err(TaskPlanError::Budget)?;
        self.last_at = at;
        self.journal.append(
            at,
            TaskTransition::WorkReserved {
                kind,
                ordinal: reservation.ordinal(),
            },
        );
        Ok(reservation)
    }
    /// Binds one fresh plan within the original task/session/principal/window.
    ///
    /// # Errors
    /// Rejects concurrent/replayed plans, unsupported shapes, invalid identities,
    /// foreign ownership, extended deadlines and invalid leases atomically.
    /// Successful binding spends one motion attempt even if activation fails;
    /// binding after failure atomically spends a recovery as well.
    pub fn bind_plan(
        &mut self,
        bound: BoundSkillPlan<I>,
        lease: SkillRunLease,
        at: Timestamp,
    ) -> Result<(), TaskPlanError> {
        if !matches!(
            self.phase,
            TaskPlanPhase::Ready | TaskPlanPhase::RecoveryReady
        ) {
            return Err(TaskPlanError::InvalidPhase(self.phase));
        }
        self.check_time(at)?;
        let task = self.declaration().identity();
        task.require_live_at(at).map_err(TaskPlanError::Contract)?;
        let identity = bound.identity();
        if identity.session_id() != task.session() || identity.principal_id() != task.principal() {
            return Err(TaskPlanError::ForeignOwner);
        }
        identity
            .invoked_at()
            .checked_duration_since(task.declared_at())
            .map_err(TaskPlanError::Time)?;
        at.checked_duration_since(identity.invoked_at())
            .map_err(TaskPlanError::Time)?;
        task.deadline()
            .checked_duration_since(identity.deadline())
            .map_err(TaskPlanError::Time)?;
        if bound.primary_count().get() != 1
            || bound.reservations().len() != 1
            || bound.descriptor().cancellation_support() != CancellationSupport::Supported
        {
            return Err(TaskPlanError::UnsupportedPlan);
        }
        let child = bound.reservations()[0];
        let ids = PlanIds {
            invocation: identity.invocation_id(),
            root: identity.root_execution_id(),
            child: child.execution_id(),
            intent: child.intent_id(),
        };
        if ids.invocation.as_u128() == 0
            || ids.root.as_u128() == 0
            || ids.child.as_u128() == 0
            || ids.intent.as_u128() == 0
        {
            return Err(TaskPlanError::ZeroIdentity);
        }
        if self.history[..self.history_len]
            .iter()
            .flatten()
            .any(|old| {
                old.invocation == ids.invocation
                    || old.intent == ids.intent
                    || [old.root, old.child]
                        .iter()
                        .any(|id| *id == ids.root || *id == ids.child)
            })
        {
            return Err(TaskPlanError::ReplayedIdentity);
        }
        if self.history_len == self.history.len() {
            return Err(TaskPlanError::HistoryFull);
        }
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        let recorded = TaskTransition::plan_bound(
            &bound,
            lease,
            self.used(TaskWorkKind::MotionAttempt) + 1,
            (self.phase == TaskPlanPhase::RecoveryReady)
                .then(|| self.used(TaskWorkKind::Recovery) + 1),
        )
        .ok_or(TaskPlanError::UnsupportedPlan)?;
        let plan = SkillPlanCoordinator::new(bound, lease, at).map_err(TaskPlanError::Plan)?;
        let _reservation = self
            .budget
            .reserve_motion(self.phase == TaskPlanPhase::RecoveryReady, at)
            .map_err(TaskPlanError::Budget)?;
        self.history[self.history_len] = Some(ids);
        self.history_len += 1;
        self.active_lease_until = Some(lease.valid_until());
        self.active = Some(plan);
        self.phase = TaskPlanPhase::Bound;
        self.last_at = at;
        self.journal.append(at, recorded);
        Ok(())
    }
    /// Activates the only bound child after fresh capability admission.
    ///
    /// # Errors
    /// Rejects wrong phase, expiry or invalid capability evidence. Failed local
    /// admission retires this plan; its identities and spent attempt stay burned.
    pub fn activate(
        &mut self,
        availability: CapabilityAvailability,
        at: Timestamp,
    ) -> Result<IntentProposal<I>, TaskPlanError> {
        if self.phase != TaskPlanPhase::Bound {
            return Err(TaskPlanError::InvalidPhase(self.phase));
        }
        self.check_time(at)?;
        self.declaration()
            .identity()
            .require_live_at(at)
            .map_err(TaskPlanError::Contract)?;
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        let result = self
            .active
            .as_mut()
            .ok_or(TaskPlanError::MissingPlan)?
            .activate_next(availability, at);
        self.last_at = at;
        match result {
            Ok(proposal) => {
                self.last_activated_proposal = Some(proposal);
                self.phase = TaskPlanPhase::Executing;
                self.journal.append(
                    at,
                    TaskTransition::Activated {
                        availability,
                        proposal,
                    },
                );
                Ok(proposal)
            }
            Err(error) => {
                self.active = None;
                self.phase = TaskPlanPhase::RecoveryReady;
                self.journal
                    .append(at, TaskTransition::ActivationRefused { availability });
                Err(TaskPlanError::Plan(error))
            }
        }
    }
    /// Settles the sole child using trusted original physical evidence.
    ///
    /// # Errors
    /// Rejects wrong child, incoherent time or nonterminal settlement atomically.
    /// Late delivery can finish accounting but cannot reopen a stopped task.
    /// A successful subplan permits another decision, not overall task success.
    pub fn settle(
        &mut self,
        settlement: ChildSettlement,
        received_at: Timestamp,
    ) -> Result<(), TaskPlanError> {
        if !matches!(
            self.phase,
            TaskPlanPhase::Executing | TaskPlanPhase::Stopping
        ) {
            return Err(TaskPlanError::InvalidPhase(self.phase));
        }
        self.check_time(received_at)?;
        received_at
            .checked_duration_since(settlement.settled_at())
            .map_err(TaskPlanError::Time)?;
        let plan = self.active.as_mut().ok_or(TaskPlanError::MissingPlan)?;
        plan.settle_active(settlement)
            .map_err(TaskPlanError::Plan)?;
        let intervention = plan.progress().phase() == SkillRunPhase::NeedsIntervention;
        self.last_receipt = plan.receipt();
        self.active = None;
        self.phase = if intervention {
            TaskPlanPhase::NeedsIntervention
        } else if self.phase == TaskPlanPhase::Stopping
            || received_at.as_nanos() >= self.declaration().identity().deadline().as_nanos()
            || self
                .active_lease_until
                .is_some_and(|expiry| received_at.as_nanos() >= expiry.as_nanos())
        {
            TaskPlanPhase::Stopped
        } else if settlement.kind() == ChildSettlementKind::VerifiedSuccess {
            TaskPlanPhase::Ready
        } else {
            TaskPlanPhase::RecoveryReady
        };
        self.last_at = received_at;
        self.journal.append(
            received_at,
            TaskTransition::ChildSettled {
                settlement,
                receipt: self.last_receipt.clone(),
                phase: self.phase,
            },
        );
        Ok(())
    }
    /// Observes original task and child lease deadlines; returns a child to stop.
    ///
    /// # Errors
    /// Rejects incomparable/backdated time or underlying plan evidence errors.
    /// The caller must deliver stop to the device owner and later settle; this
    /// method itself cannot stop hardware or claim a stationary state.
    pub fn observe_time(&mut self, at: Timestamp) -> Result<Option<ExecutionId>, TaskPlanError> {
        self.check_time(at)?;
        if self.phase == TaskPlanPhase::Completed {
            return Ok(None);
        }
        let before = self.phase;
        let before_plan = self.active.as_ref().map(|p| p.progress().phase());
        let stop = if let Some(plan) = self.active.as_mut() {
            plan.observe_time(at).map_err(TaskPlanError::Plan)?
        } else {
            None
        };
        let plan_phase = self.active.as_ref().map(|p| p.progress().phase());
        let plan_closed = self
            .active
            .as_ref()
            .is_some_and(|p| p.progress().phase().is_terminal());
        if stop.is_some() {
            self.phase = TaskPlanPhase::Stopping;
        } else if plan_closed
            || at.as_nanos() >= self.declaration().identity().deadline().as_nanos()
        {
            if self.phase != TaskPlanPhase::NeedsIntervention {
                self.phase = TaskPlanPhase::Stopped;
            }
            if let Some(plan) = self.active.as_ref() {
                self.last_receipt = plan.receipt();
            }
            self.active = None;
        }
        self.last_at = at;
        if before != self.phase || before_plan != plan_phase {
            self.journal.append(
                at,
                TaskTransition::DeadlineObserved {
                    phase: self.phase,
                    stop_child: stop,
                    plan_phase,
                },
            );
        }
        Ok(stop)
    }
    /// Accepts a locally authenticated task stop independently of query budgets.
    ///
    /// # Errors
    /// Rejects bad time or underlying cancellation evidence. Authorization is the
    /// trusted owner's responsibility; this method is not a public request parser.
    /// Returns the active child requiring owner stop, never physical confirmation.
    pub fn stop(
        &mut self,
        reason: CancellationReason,
        at: Timestamp,
    ) -> Result<Option<ExecutionId>, TaskPlanError> {
        self.check_time(at)?;
        if matches!(
            self.phase,
            TaskPlanPhase::Stopped | TaskPlanPhase::NeedsIntervention | TaskPlanPhase::Completed
        ) {
            return Ok(None);
        }
        if self.phase == TaskPlanPhase::Stopping {
            return self.observe_time(at);
        }
        // Lifetime stop has priority over ordinary cancellation after lease expiry.
        let expired_stop = self.observe_time(at)?;
        if self.phase != TaskPlanPhase::Ready
            && self.phase != TaskPlanPhase::RecoveryReady
            && self.phase != TaskPlanPhase::Bound
            && self.phase != TaskPlanPhase::Executing
        {
            return Ok(expired_stop);
        }
        let stop = if let Some(plan) = self.active.as_mut() {
            let ids = self.history[self.history_len - 1].ok_or(TaskPlanError::MissingPlan)?;
            let task = self.budget.declaration().identity();
            plan.request_cancellation(SkillPlanCancellationRequest::new(
                ids.root,
                ids.invocation,
                task.principal(),
                task.session(),
                reason,
                at,
            ))
            .map_err(TaskPlanError::Plan)?
        } else {
            None
        };
        self.phase = if stop.is_some() {
            TaskPlanPhase::Stopping
        } else {
            TaskPlanPhase::Stopped
        };
        if stop.is_none() {
            if let Some(plan) = self.active.as_ref() {
                self.last_receipt = plan.receipt();
            }
            self.active = None;
        }
        self.last_at = at;
        self.journal.append(
            at,
            TaskTransition::StopRequested {
                reason,
                phase: self.phase,
                stop_child: stop,
            },
        );
        Ok(stop)
    }
    pub(super) fn require_goal_live_at(&self, at: Timestamp) -> Result<(), TaskPlanError> {
        self.check_time(at)?;
        self.declaration()
            .identity()
            .require_live_at(at)
            .map_err(TaskPlanError::Contract)?;
        if self.phase != TaskPlanPhase::Ready {
            return Err(TaskPlanError::InvalidPhase(self.phase));
        }
        if self
            .active_lease_until
            .is_some_and(|until| at.as_nanos() >= until.as_nanos())
        {
            return Err(TaskPlanError::InvalidPhase(TaskPlanPhase::Stopped));
        }
        Ok(())
    }
    pub(super) fn accept_goal_fact_at(
        &mut self,
        execution: ExecutionId,
        intent: IntentId,
        at: Timestamp,
    ) -> Result<(), TaskPlanError> {
        self.require_goal_live_at(at)?;
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        self.last_at = at;
        self.journal.append(
            at,
            TaskTransition::GoalAccepted {
                execution,
                intent,
                phase: self.phase,
            },
        );
        Ok(())
    }
    pub(super) fn close_completed_at(
        &mut self,
        execution: ExecutionId,
        intent: IntentId,
        at: Timestamp,
    ) -> Result<(), TaskPlanError> {
        self.require_goal_live_at(at)?;
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        self.phase = TaskPlanPhase::Completed;
        self.last_at = at;
        self.journal.append(
            at,
            TaskTransition::GoalAccepted {
                execution,
                intent,
                phase: self.phase,
            },
        );
        Ok(())
    }
    pub(super) fn accept_goal_observation_at(
        &mut self,
        execution: kinetra_core::ExecutionId,
        intent: kinetra_core::IntentId,
        measurement: &kinetra_core::TaskGoalObservation,
        completed: bool,
        at: Timestamp,
    ) -> Result<(), TaskPlanError> {
        self.require_goal_live_at(at)?;
        self.journal
            .require_slot()
            .map_err(TaskPlanError::Journal)?;
        if completed {
            self.phase = TaskPlanPhase::Completed;
        }
        self.last_at = at;
        self.journal.append(
            at,
            TaskTransition::GoalObserved {
                execution,
                intent,
                observation: measurement.id(),
                measurement: measurement.clone(),
                phase: self.phase,
            },
        );
        Ok(())
    }
    fn require_open(&self) -> Result<(), TaskPlanError> {
        if matches!(
            self.phase,
            TaskPlanPhase::Stopping
                | TaskPlanPhase::Stopped
                | TaskPlanPhase::NeedsIntervention
                | TaskPlanPhase::Completed
        ) {
            Err(TaskPlanError::InvalidPhase(self.phase))
        } else {
            Ok(())
        }
    }
    fn check_time(&self, at: Timestamp) -> Result<(), TaskPlanError> {
        at.checked_duration_since(self.last_at)
            .map_err(TaskPlanError::Time)?;
        Ok(())
    }
}
/// Named task coordination rejection preserving original nested causes.
#[derive(Debug)]
pub enum TaskPlanError {
    /// Work is incompatible with the current task phase.
    InvalidPhase(TaskPlanPhase),
    /// Motion and recovery budgets can only be spent through sealed plan binding.
    WorkRequiresPlan(TaskWorkKind),
    /// Plan belongs to another principal or session.
    ForeignOwner,
    /// A reserved identity is zero.
    ZeroIdentity,
    /// An identity was already used by an earlier plan or child.
    ReplayedIdentity,
    /// Plan is not one cancellable primary without internal recovery.
    UnsupportedPlan,
    /// Original finite identity history has reached capacity.
    HistoryFull,
    /// Internal active plan is absent.
    MissingPlan,
    /// Original accepted evidence cannot admit another decision losslessly.
    Journal(TaskJournalError),
    /// Original clock or ordering error.
    Time(TimeError),
    /// Original immutable task contract rejection.
    Contract(TaskContractError),
    /// Original cumulative budget rejection.
    Budget(TaskBudgetError),
    /// Original sealed-plan coordination rejection.
    Plan(SkillCoordinatorError),
}
impl fmt::Display for TaskPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task plan rejected: {self:?}")
    }
}
impl Error for TaskPlanError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Journal(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Contract(e) => Some(e),
            Self::Budget(e) => Some(e),
            Self::Plan(e) => Some(e),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests;
