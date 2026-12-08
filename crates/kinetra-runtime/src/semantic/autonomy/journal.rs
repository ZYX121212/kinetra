//! Owner-local immutable transition evidence, preallocated from original ceilings.
use super::{TaskPlanPhase, TaskWorkKind};
use crate::{BoundChild, BoundSkillPlan, ChildSettlement, SkillRunLease};
use kinetra_core::{
    CancellationReason, CapabilityAvailability, ChildRole, ExecutionId, IntentId, IntentProposal,
    PlanStepIndex, SkillDescriptor, SkillRunIdentity, SkillRunPhase, SkillRunReceipt,
    TaskDeclaration, Timestamp,
};
use std::{error::Error, fmt};

/// Maximum retained transitions under all currently validated task ceilings.
/// 272 work charges + four transitions per 32 motions + three control slots.
pub const MAX_TASK_JOURNAL_RECORDS: usize = 403;

/// Original accepted coordination transition, not a device permission.
///
/// The journal is not authentication, a durable file or independent physical proof.
/// Failed external requests and no-op time polls are not a complete ingress log.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskTransition<I> {
    /// One non-motion reservation burned under the original task budget.
    WorkReserved {
        /// Original category.
        kind: TaskWorkKind,
        /// One-based cumulative category ordinal.
        ordinal: u16,
    },
    /// Complete original supported single-primary plan and joint budget charge.
    PlanBound {
        /// Original discovery requirements and cancellation support.
        descriptor: SkillDescriptor,
        /// Original plan scope, version, root identity and time window.
        identity: SkillRunIdentity,
        /// Exact primary intent, capability and child identity reservation.
        child: BoundChild<I>,
        /// Original parent lease, without renewal.
        lease: SkillRunLease,
        /// Cumulative motion attempt after this successful binding.
        motion_ordinal: u16,
        /// Cumulative recovery charge when this binding followed failure.
        recovery_ordinal: Option<u16>,
    },
    /// Original capability evidence admitted the exact proposal once.
    Activated {
        /// Original fresh capability evidence, not current health.
        availability: CapabilityAvailability,
        /// Exact original typed proposal.
        proposal: IntentProposal<I>,
    },
    /// Original capability admission refused and retired the bound plan.
    /// The original typed error is still returned by activation; it is not cloned here.
    ActivationRefused {
        /// Original evidence supplied to the refusal.
        availability: CapabilityAvailability,
    },
    /// Original sealed child classification and full terminal subplan receipt.
    ChildSettled {
        /// Original outcome classification and evidence time.
        settlement: ChildSettlement,
        /// Original complete subplan ledger, when available.
        receipt: Option<SkillRunReceipt>,
        /// Resulting task phase, independently from physical stopping.
        phase: TaskPlanPhase,
    },
    /// Deadline/lease observation actually changed task phase.
    DeadlineObserved {
        /// Resulting original phase.
        phase: TaskPlanPhase,
        /// Child requiring owner stop, not proof that it stopped.
        stop_child: Option<ExecutionId>,
        /// Original parent phase and stopping cause, without rewriting the cause.
        plan_phase: Option<SkillRunPhase>,
    },
    /// Accepted local stop changed task phase; repeated no-op stops add no records.
    StopRequested {
        /// Original locally authorized cancellation reason.
        reason: CancellationReason,
        /// Resulting phase, without fabricated physical success.
        phase: TaskPlanPhase,
        /// Child the owner must actually stop and settle.
        stop_child: Option<ExecutionId>,
    },
    /// Trusted goal evaluator accepted original joined outcome at this record time.
    GoalAccepted {
        /// Original child execution whose physical/source archives must be joined.
        execution: ExecutionId,
        /// Original intent identity; not interchangeable with an ACK.
        intent: IntentId,
        /// Ready after a visit, Completed only after the evaluator's final proof.
        phase: TaskPlanPhase,
    },
    /// Goal accepted from a separately captured independent owner measurement.
    GoalObserved {
        /// Complete comparison claim; replay still requires an independent source.
        measurement: kinetra_core::TaskGoalObservation,
        /// Original sealed successful child.
        execution: kinetra_core::ExecutionId,
        /// Original child intent identity.
        intent: kinetra_core::IntentId,
        /// Original independent measurement source to join during replay.
        observation: kinetra_core::EventId,
        /// Ready after visits, Completed only after the declared final goal.
        phase: TaskPlanPhase,
    },
}
impl<I: Copy> TaskTransition<I> {
    pub(super) fn plan_bound(
        bound: &BoundSkillPlan<I>,
        lease: SkillRunLease,
        motion_ordinal: u16,
        recovery_ordinal: Option<u16>,
    ) -> Option<Self> {
        Some(Self::PlanBound {
            descriptor: bound.descriptor().clone(),
            identity: bound.identity(),
            child: bound.child(PlanStepIndex::new(0), ChildRole::Primary)?,
            lease,
            motion_ordinal,
            recovery_ordinal,
        })
    }
}
/// Original immutable record; callers cannot construct or mutate accepted entries.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskJournalRecord<I> {
    sequence: usize,
    at: Timestamp,
    transition: TaskTransition<I>,
}
impl<I> TaskJournalRecord<I> {
    /// Returns zero-based contiguous original record sequence.
    #[must_use]
    pub const fn sequence(&self) -> usize {
        self.sequence
    }
    /// Returns original decision/receipt time; no freshness is minted by reading.
    #[must_use]
    pub const fn recorded_at(&self) -> Timestamp {
        self.at
    }
    /// Borrows original accepted evidence; it grants no execution authority.
    #[must_use]
    pub const fn transition(&self) -> &TaskTransition<I> {
        &self.transition
    }
}
/// Bounded transition history owned by one task coordinator.
///
/// Original declaration and records remain immutable to readers. Storage is
/// allocated at startup; appending control transitions never reallocates storage.
/// Capacity loss is latched, never overwrites older evidence and blocks new work
/// and goal completion. Stop and physical settlement remain available on loss.
/// This is not yet a persisted full task/model/ingress journal.
#[derive(Debug)]
pub struct TaskJournal<I> {
    declaration: TaskDeclaration,
    slots: Vec<TaskJournalRecord<I>>,
    capacity: usize,
    produced: usize,
    loss: bool,
}
impl<I> TaskJournal<I> {
    pub(super) fn new(declaration: TaskDeclaration) -> Self {
        let l = declaration.limits();
        let work = [
            l.motion_attempts(),
            l.recoveries(),
            l.model_calls(),
            l.queries(),
            l.searches(),
            l.candidates(),
            l.trials(),
        ]
        .into_iter()
        .map(usize::from)
        .sum::<usize>();
        let required = work + 4 * usize::from(l.motion_attempts()) + 3;
        let capacity = required.min(MAX_TASK_JOURNAL_RECORDS);
        Self {
            declaration,
            slots: Vec::with_capacity(capacity),
            capacity,
            produced: 0,
            loss: required > capacity,
        }
    }
    /// Borrows the original full declaration, including zero learning ceilings.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        &self.declaration
    }
    /// Returns fixed startup capacity; it cannot be increased by replanning.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    /// Returns producer count, including any rejected append after capacity loss.
    #[must_use]
    pub const fn produced_count(&self) -> usize {
        self.produced
    }
    /// Returns whether any evidence was lost; this never clears.
    #[must_use]
    pub const fn loss_detected(&self) -> bool {
        self.loss
    }
    /// Iterates all retained original entries without copying or allocating.
    #[must_use]
    pub fn records(&self) -> impl ExactSizeIterator<Item = &TaskJournalRecord<I>> {
        self.slots.iter()
    }
    /// Requires every produced accepted transition to be retained.
    /// This does not prove terminal task, physical causality or durable storage.
    /// # Errors
    /// Rejects latched loss, not an empty or still-running task.
    pub fn require_lossless(&self) -> Result<(), TaskJournalError> {
        if self.loss || self.produced != self.slots.len() {
            Err(TaskJournalError::Loss)
        } else {
            Ok(())
        }
    }
    pub(super) fn require_slot(&self) -> Result<(), TaskJournalError> {
        self.require_lossless()?;
        if self.slots.len() == self.capacity {
            Err(TaskJournalError::Capacity)
        } else {
            Ok(())
        }
    }
    pub(super) fn append(&mut self, at: Timestamp, transition: TaskTransition<I>) {
        let sequence = self.produced;
        self.produced = self.produced.saturating_add(1);
        if self.loss || self.slots.len() == self.capacity {
            self.loss = true;
            return;
        }
        self.slots.push(TaskJournalRecord {
            sequence,
            at,
            transition,
        });
    }
}
/// Named retention failure, separate from physical outcome and returned IO errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskJournalError {
    /// No slot remains for a new admitted decision.
    Capacity,
    /// Original accepted history is incomplete; older records were not overwritten.
    Loss,
}
impl fmt::Display for TaskJournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task journal retention rejected: {self:?}")
    }
}
impl Error for TaskJournalError {}
