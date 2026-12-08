//! Untrusted decoded operations, deliberately separate from sealed outcomes/receipts.
use super::{
    MAX_TASK_JOURNAL_RECORDS, TaskJournalRecord, TaskReplayError, TaskReplayRecord, TaskTransition,
    TaskWorkKind, VisitGoalConfig,
};
use crate::{CapabilityRegistry, SkillRunLease, WorldMotionProfile};
use kinetra_core::{
    CancellationReason, CapabilityAvailability, CapabilityId, ChildIdentityReservation,
    ExecutionId, IntentId, MotionObservation, SkillDescriptor, SkillRunIdentity, StateSnapshot,
    TaskDeclaration, Timestamp, WorldMotionIntent,
};

/// Independent original bindings for offline World reconstruction, never authority.
/// Caller must authenticate original runtime/generation and all of these inputs.
#[derive(Clone, Copy)]
pub struct TaskReplayWorldContext<'a> {
    pub(super) expected: &'a TaskDeclaration,
    pub(super) home: &'a StateSnapshot<MotionObservation>,
    pub(super) capabilities: &'a CapabilityRegistry,
    pub(super) profile: &'a WorldMotionProfile,
    pub(super) goal_config: VisitGoalConfig,
    pub(super) goal_observations: Option<&'a [kinetra_core::TaskGoalObservation]>,
}
impl<'a> TaskReplayWorldContext<'a> {
    /// Borrows independently selected original bindings, without refreshing them.
    #[must_use]
    pub const fn new(
        expected: &'a TaskDeclaration,
        home: &'a StateSnapshot<MotionObservation>,
        capabilities: &'a CapabilityRegistry,
        profile: &'a WorldMotionProfile,
        goal_config: VisitGoalConfig,
    ) -> Self {
        Self {
            expected,
            home,
            capabilities,
            profile,
            goal_config,
            goal_observations: None,
        }
    }
    /// Explicitly joins independent original owner measurements for the v2 policy.
    /// Callers must bind the original runtime/generation and original policy first.
    /// This does not authenticate metadata or enable older roots automatically.
    #[must_use]
    pub const fn with_goal_observations(
        mut self,
        sources: &'a [kinetra_core::TaskGoalObservation],
    ) -> Self {
        self.goal_observations = Some(sources);
        self
    }
}

/// Full decoded binding claim; not a bound plan or permission.
/// Allocation occurs outside control; source counts must be bounded before decoding.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskReplayPlan {
    /// Original skill requirements.
    pub descriptor: SkillDescriptor,
    /// Original complete parent scope.
    pub identity: SkillRunIdentity,
    /// Original child capability.
    pub capability: CapabilityId,
    /// Original typed child intent including original selection metadata.
    pub intent: WorldMotionIntent,
    /// Original child identity allocation.
    pub reservation: ChildIdentityReservation,
    /// Original immutable parent lease.
    pub lease: SkillRunLease,
}

/// Decoded historical operation; constructors confer no authority or physical proof.
/// Sealed settlement and receipt constructors are deliberately absent. Codec callers
/// must compare the full reconstructed record with the original canonical payload.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskReplayOperation {
    /// Reapply one original non-motion work reservation; ordinal is recomputed.
    ReserveWork {
        /// Original category.
        kind: TaskWorkKind,
    },
    /// Rebind the supported single primary plan, recomputing joint budget ordinals.
    BindPlan {
        /// Original untrusted binding metadata, boxed only in offline reconstruction.
        plan: Box<TaskReplayPlan>,
    },
    /// Reapply original successful capability admission.
    Activate {
        /// Original availability supplied to admission.
        availability: CapabilityAvailability,
    },
    /// Reproduce original refused capability admission.
    RefuseActivation {
        /// Original availability supplied to refusal.
        availability: CapabilityAvailability,
    },
    /// Join an independently sealed physical result, or prove pure bridge refusal.
    SettleChild {
        /// Original child identity; not a caller-chosen outcome kind.
        execution: ExecutionId,
        /// Original intent identity.
        intent: IntentId,
        /// Original evidence time, never reread/codec time.
        settled_at: Timestamp,
    },
    /// Reobserve the original task/lease deadline; no source phase is accepted.
    ObserveDeadline,
    /// Reapply the original local stop cause; physical stopping must still be proven.
    Stop {
        /// Original cause.
        reason: CancellationReason,
    },
    /// Recheck original physical feedback against the immutable goal.
    AcceptGoal {
        /// Original child identity.
        execution: ExecutionId,
        /// Original intent identity.
        intent: IntentId,
    },
    /// Join a separately supplied original source, never the journal's own claim.
    AcceptObservedGoal {
        /// Original sealed physical execution.
        execution: ExecutionId,
        /// Original intent.
        intent: IntentId,
        /// Independent original owner observation identity.
        observation: kinetra_core::EventId,
    },
}
/// One untrusted decoded operation with the original source sequence and timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskReplayOperationRecord {
    pub(super) sequence: usize,
    pub(super) at: Timestamp,
    pub(super) operation: TaskReplayOperation,
}
impl TaskReplayOperationRecord {
    /// Stores untrusted decoded data; accepted journal entries are generated only by replay.
    #[must_use]
    pub const fn new(sequence: usize, at: Timestamp, operation: TaskReplayOperation) -> Self {
        Self {
            sequence,
            at,
            operation,
        }
    }
    /// Returns the original source index without admitting it.
    #[must_use]
    pub const fn sequence(&self) -> usize {
        self.sequence
    }
    /// Returns original source time without renewing any state/lease.
    #[must_use]
    pub const fn recorded_at(&self) -> Timestamp {
        self.at
    }
    /// Borrows decoded untrusted input without exposing sealed receipt construction.
    #[must_use]
    pub const fn operation(&self) -> &TaskReplayOperation {
        &self.operation
    }
}
impl From<&TaskReplayRecord> for TaskReplayOperationRecord {
    fn from(record: &TaskReplayRecord) -> Self {
        Self::new(
            record.sequence(),
            record.recorded_at(),
            operation(record.transition()),
        )
    }
}
impl From<&TaskJournalRecord<WorldMotionIntent>> for TaskReplayOperationRecord {
    fn from(record: &TaskJournalRecord<WorldMotionIntent>) -> Self {
        Self::new(
            record.sequence(),
            record.recorded_at(),
            operation(record.transition()),
        )
    }
}
fn operation(transition: &TaskTransition<WorldMotionIntent>) -> TaskReplayOperation {
    match transition {
        TaskTransition::WorkReserved { kind, .. } => {
            TaskReplayOperation::ReserveWork { kind: *kind }
        }
        TaskTransition::PlanBound {
            descriptor,
            identity,
            child,
            lease,
            ..
        } => TaskReplayOperation::BindPlan {
            plan: Box::new(TaskReplayPlan {
                descriptor: descriptor.clone(),
                identity: *identity,
                capability: child.capability_id(),
                intent: *child.intent(),
                reservation: child.reservation(),
                lease: *lease,
            }),
        },
        TaskTransition::Activated { availability, .. } => TaskReplayOperation::Activate {
            availability: *availability,
        },
        TaskTransition::ActivationRefused { availability } => {
            TaskReplayOperation::RefuseActivation {
                availability: *availability,
            }
        }
        TaskTransition::ChildSettled { settlement, .. } => TaskReplayOperation::SettleChild {
            execution: settlement.execution_id(),
            intent: settlement.intent_id(),
            settled_at: settlement.settled_at(),
        },
        TaskTransition::DeadlineObserved { .. } => TaskReplayOperation::ObserveDeadline,
        TaskTransition::StopRequested { reason, .. } => {
            TaskReplayOperation::Stop { reason: *reason }
        }
        TaskTransition::GoalObserved {
            execution,
            intent,
            observation,
            ..
        } => TaskReplayOperation::AcceptObservedGoal {
            execution: *execution,
            intent: *intent,
            observation: *observation,
        },
        TaskTransition::GoalAccepted {
            execution, intent, ..
        } => TaskReplayOperation::AcceptGoal {
            execution: *execution,
            intent: *intent,
        },
    }
}
/// Bounded original decoded source; producer count/loss provide consistency, not authentication.
#[derive(Debug, Clone, Copy)]
pub struct TaskReplayOperationInput<'a> {
    pub(super) declaration: &'a TaskDeclaration,
    pub(super) records: &'a [TaskReplayOperationRecord],
}
impl<'a> TaskReplayOperationInput<'a> {
    /// Checks ceilings and complete actual source counts before replay allocation.
    /// # Errors
    /// Rejects loss, over-limit counts and a truncated retained prefix.
    pub fn new(
        declaration: &'a TaskDeclaration,
        records: &'a [TaskReplayOperationRecord],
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
pub(super) fn validate_count(
    retained: usize,
    produced: usize,
    loss: bool,
) -> Result<(), TaskReplayError> {
    if retained > MAX_TASK_JOURNAL_RECORDS || produced > MAX_TASK_JOURNAL_RECORDS {
        return Err(TaskReplayError::Bounds);
    }
    if loss || retained != produced {
        return Err(TaskReplayError::Incomplete);
    }
    Ok(())
}
