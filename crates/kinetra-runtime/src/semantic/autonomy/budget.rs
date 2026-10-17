//! Cumulative budgets belong to the original task, never a model conversation.
use kinetra_core::{
    TaskBudgetContract, TaskContractError, TaskDeclaration, TaskId, TaskLimits, Timestamp,
};
use std::{error::Error, fmt};

/// One counted category of non-control task work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskWorkKind {
    /// Every model attempt, including HTTP or decoding failure.
    ModelCall,
    /// Every admitted attempt to submit a motion, including failed local admission.
    MotionAttempt,
    /// Every task state or progress query.
    StateQuery,
    /// Every recovery decision, without refunding failed work.
    Recovery,
    /// Each admitted search attempt, even if the provider subsequently fails.
    ReferenceSearch,
    /// Each admitted candidate submission, even if validation later rejects it.
    CandidateSubmission,
    /// Each admitted isolated trial, even if it fails to complete.
    SimulationTrial,
}
impl TaskWorkKind {
    const fn index(self) -> usize {
        match self {
            Self::ModelCall => 0,
            Self::MotionAttempt => 1,
            Self::StateQuery => 2,
            Self::Recovery => 3,
            Self::ReferenceSearch => 4,
            Self::CandidateSubmission => 5,
            Self::SimulationTrial => 6,
        }
    }
    const fn limit(self, limits: TaskLimits) -> u16 {
        match self {
            Self::ModelCall => limits.model_calls(),
            Self::MotionAttempt => limits.motion_attempts(),
            Self::StateQuery => limits.queries(),
            Self::Recovery => limits.recoveries(),
            Self::ReferenceSearch => limits.searches(),
            Self::CandidateSubmission => limits.candidates(),
            Self::SimulationTrial => limits.trials(),
        }
    }
}
/// Single owned budget reservation, not an actuator or execution permission.
///
/// It deliberately does not implement Copy or Clone. Issuing a reservation burns
/// the original task budget even if downstream work fails or the value is dropped.
#[derive(Debug)]
pub struct TaskWorkReservation {
    task: TaskId,
    kind: TaskWorkKind,
    ordinal: u16,
    at: Timestamp,
    deadline: Timestamp,
}
impl TaskWorkReservation {
    /// Returns original task identity, unaffected by plan revisions.
    #[must_use]
    pub const fn task_id(&self) -> TaskId {
        self.task
    }
    /// Returns the counted work category.
    #[must_use]
    pub const fn kind(&self) -> TaskWorkKind {
        self.kind
    }
    /// Returns the one-based cumulative category ordinal.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }
    /// Returns the original reservation instant.
    #[must_use]
    pub const fn reserved_at(&self) -> Timestamp {
        self.at
    }
    /// Returns the original exclusive task deadline, not a renewed child lease.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.deadline
    }
}
/// Original task declaration and cumulative usage retained across replanning.
///
/// This component does not classify physical results or enforce active-step
/// exclusion. The task coordinator and trusted owner must provide those checks.
/// It offers no reset/refund API and is not a persistent deduplication journal.
#[derive(Debug)]
pub struct TaskWorkBudget<D: TaskBudgetContract = TaskDeclaration> {
    declaration: D,
    used: [u16; 7],
    last_reserved_at: Timestamp,
}
impl<D: TaskBudgetContract> TaskWorkBudget<D> {
    /// Creates initial fixed-size usage at the immutable declaration instant.
    #[must_use]
    pub fn new(declaration: D) -> Self {
        let last_reserved_at = declaration.identity().declared_at();
        Self {
            declaration,
            used: [0; 7],
            last_reserved_at,
        }
    }
    /// Borrows the complete original declaration; replanning cannot replace it.
    #[must_use]
    pub const fn declaration(&self) -> &D {
        &self.declaration
    }
    /// Returns cumulative usage of a work category.
    #[must_use]
    pub const fn used(&self, kind: TaskWorkKind) -> u16 {
        self.used[kind.index()]
    }
    /// Reserves one attempt under the original task window and cumulative limit.
    ///
    /// # Errors
    /// Rejects expiry, mixed/backwards clocks and exhausted budgets atomically.
    /// Failure does not consume capacity or advance the transition-time anchor.
    /// A successful reservation is never refunded by downstream failure.
    pub fn reserve(
        &mut self,
        kind: TaskWorkKind,
        at: Timestamp,
    ) -> Result<TaskWorkReservation, TaskBudgetError> {
        let identity = self.declaration.identity();
        identity
            .require_live_at(at)
            .map_err(TaskBudgetError::Contract)?;
        at.checked_duration_since(self.last_reserved_at)
            .map_err(|e| TaskBudgetError::Contract(TaskContractError::Time(e)))?;
        let used = self.used[kind.index()];
        if used >= kind.limit(self.declaration.limits()) {
            return Err(TaskBudgetError::Exhausted(kind));
        }
        let ordinal = used + 1;
        self.used[kind.index()] = ordinal;
        self.last_reserved_at = at;
        Ok(TaskWorkReservation {
            task: identity.id(),
            kind,
            ordinal,
            at,
            deadline: identity.deadline(),
        })
    }
    // Both counters are checked before either is changed. Exclusive &mut access
    // and the same timestamp keep the second reservation valid after the first.
    pub(super) fn reserve_motion(
        &mut self,
        recovering: bool,
        at: Timestamp,
    ) -> Result<TaskWorkReservation, TaskBudgetError> {
        self.declaration
            .identity()
            .require_live_at(at)
            .map_err(TaskBudgetError::Contract)?;
        at.checked_duration_since(self.last_reserved_at)
            .map_err(|e| TaskBudgetError::Contract(TaskContractError::Time(e)))?;
        for kind in [
            Some(TaskWorkKind::MotionAttempt),
            recovering.then_some(TaskWorkKind::Recovery),
        ]
        .into_iter()
        .flatten()
        {
            if self.used(kind) >= kind.limit(self.declaration.limits()) {
                return Err(TaskBudgetError::Exhausted(kind));
            }
        }
        if recovering {
            self.reserve(TaskWorkKind::Recovery, at)?;
        }
        self.reserve(TaskWorkKind::MotionAttempt, at)
    }
}
/// Named failure of original task work reservation, never a physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskBudgetError {
    /// Original task contract or causal time was rejected.
    Contract(TaskContractError),
    /// One cumulative category is exhausted.
    Exhausted(TaskWorkKind),
}
impl fmt::Display for TaskBudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task work budget rejected: {self:?}")
    }
}
impl Error for TaskBudgetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Exhausted(_) => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        ClockDomain, PrincipalId, SessionId, TaskIdentity, VisitAndReturnGoal, WorldEntityId,
    };
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
    }
    fn budget() -> TaskWorkBudget {
        let identity = TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            time(10),
            time(110),
        )
        .expect("identity");
        let goal = VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
            WorldEntityId::from_u128(6),
        )
        .expect("goal");
        TaskWorkBudget::new(
            TaskDeclaration::new(identity, goal, TaskLimits::new(3, 1, 2, 2).expect("limits"))
                .expect("declaration"),
        )
    }
    #[test]
    fn model_and_recovery_failures_do_not_refund_or_reset_parent_budgets() {
        let mut b = budget();
        let first = b
            .reserve(TaskWorkKind::ModelCall, time(20))
            .expect("first attempt");
        assert_eq!(first.task_id(), TaskId::from_u128(1));
        assert_eq!(first.ordinal(), 1);
        assert_eq!(first.deadline(), time(110));
        b.reserve(TaskWorkKind::Recovery, time(30))
            .expect("recovery");
        assert_eq!(
            b.reserve(TaskWorkKind::ModelCall, time(40))
                .expect("second attempt")
                .ordinal(),
            2
        );
        assert!(matches!(
            b.reserve(TaskWorkKind::ModelCall, time(50)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::ModelCall))
        ));
        assert!(matches!(
            b.reserve(TaskWorkKind::Recovery, time(50)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::Recovery))
        ));
        assert_eq!(b.declaration().identity().deadline(), time(110));
        assert_eq!(b.used(TaskWorkKind::ModelCall), 2);
    }
    #[test]
    fn exhaustion_backdating_and_expiry_are_atomic_and_do_not_advance_causal_time() {
        let mut b = budget();
        b.reserve(TaskWorkKind::ModelCall, time(20))
            .expect("attempt");
        for at in [
            time(19),
            Timestamp::from_nanos(ClockDomain::simulation(2).expect("foreign"), 30),
        ] {
            let error = b
                .reserve(TaskWorkKind::StateQuery, at)
                .expect_err("invalid time");
            assert!(error.source().is_some());
        }
        assert!(matches!(
            b.reserve(TaskWorkKind::StateQuery, time(110)),
            Err(TaskBudgetError::Contract(TaskContractError::Expired))
        ));
        assert_eq!(b.used(TaskWorkKind::StateQuery), 0);
        let query = b
            .reserve(TaskWorkKind::StateQuery, time(20))
            .expect("failed calls did not advance time");
        assert_eq!(query.reserved_at(), time(20));
        assert_eq!(query.kind(), TaskWorkKind::StateQuery);
    }
    #[test]
    fn motion_attempts_and_queries_are_independent_finite_categories() {
        let mut b = budget();
        for n in 1..=3 {
            assert_eq!(
                b.reserve(TaskWorkKind::MotionAttempt, time(20))
                    .expect("attempt")
                    .ordinal(),
                n
            );
        }
        assert!(matches!(
            b.reserve(TaskWorkKind::MotionAttempt, time(20)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::MotionAttempt))
        ));
        for _ in 0..2 {
            b.reserve(TaskWorkKind::StateQuery, time(20))
                .expect("query");
        }
        assert!(matches!(
            b.reserve(TaskWorkKind::StateQuery, time(20)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::StateQuery))
        ));
        assert_eq!(b.used(TaskWorkKind::ModelCall), 0);
        assert_eq!(b.used(TaskWorkKind::Recovery), 0);
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use kinetra_core::{
        ClockDomain, PrincipalId, SessionId, TaskIdentity, VisitAndReturnGoal, WorldEntityId,
    };
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
    }
    fn budget() -> TaskWorkBudget {
        let identity = TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            time(1),
            time(100),
        )
        .expect("identity");
        TaskWorkBudget::new(
            TaskDeclaration::new(
                identity,
                VisitAndReturnGoal::new(
                    &[WorldEntityId::from_u128(4)],
                    WorldEntityId::from_u128(5),
                )
                .expect("goal"),
                TaskLimits::new(3, 1, 1, 1).expect("limits"),
            )
            .expect("task"),
        )
    }
    #[test]
    fn joint_motion_recovery_reservation_never_partially_spends_either_counter() {
        let mut exhausted_motion = budget();
        for _ in 0..3 {
            exhausted_motion
                .reserve_motion(false, time(2))
                .expect("motion");
        }
        assert!(matches!(
            exhausted_motion.reserve_motion(true, time(3)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::MotionAttempt))
        ));
        assert_eq!(exhausted_motion.used(TaskWorkKind::Recovery), 0);
        assert_eq!(exhausted_motion.used(TaskWorkKind::MotionAttempt), 3);
        let mut exhausted_recovery = budget();
        exhausted_recovery
            .reserve_motion(false, time(2))
            .expect("initial");
        exhausted_recovery
            .reserve_motion(true, time(3))
            .expect("recovery");
        assert!(matches!(
            exhausted_recovery.reserve_motion(true, time(4)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::Recovery))
        ));
        assert_eq!(exhausted_recovery.used(TaskWorkKind::MotionAttempt), 2);
        assert_eq!(exhausted_recovery.used(TaskWorkKind::Recovery), 1);
        assert!(exhausted_recovery.reserve_motion(false, time(100)).is_err());
        exhausted_recovery
            .reserve_motion(false, time(3))
            .expect("failure did not advance time");
        assert_eq!(exhausted_recovery.used(TaskWorkKind::MotionAttempt), 3);
    }
}

#[cfg(test)]
mod learning_tests {
    use super::*;
    use kinetra_core::{
        ClockDomain, PrincipalId, SessionId, TaskIdentity, VisitAndReturnGoal, WorldEntityId,
    };
    fn at(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
    }
    fn declaration(limits: TaskLimits) -> TaskDeclaration {
        TaskDeclaration::new(
            TaskIdentity::new(
                TaskId::from_u128(1),
                SessionId::from_u128(2),
                PrincipalId::from_u128(3),
                at(1),
                at(100),
            )
            .expect("task"),
            VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
                .expect("goal"),
            limits,
        )
        .expect("declaration")
    }
    #[test]
    fn old_tasks_do_not_gain_learning_access_and_explicit_limits_stay_bounded() {
        let mut old = TaskWorkBudget::new(declaration(TaskLimits::SIMULATION));
        for kind in [
            TaskWorkKind::ReferenceSearch,
            TaskWorkKind::CandidateSubmission,
            TaskWorkKind::SimulationTrial,
        ] {
            assert!(
                matches!(old.reserve(kind,at(2)),Err(TaskBudgetError::Exhausted(actual)) if actual == kind)
            );
            assert_eq!(old.used(kind), 0);
        }
        for limits in [(9, 1, 1), (1, 17, 1), (1, 1, 9)] {
            assert!(
                TaskLimits::SIMULATION
                    .with_learning(limits.0, limits.1, limits.2)
                    .is_err()
            );
        }
        let max = TaskLimits::SIMULATION
            .with_learning(8, 16, 8)
            .expect("maximum");
        assert_eq!((max.searches(), max.candidates(), max.trials()), (8, 16, 8));
        assert_eq!(
            max.motion_attempts(),
            TaskLimits::SIMULATION.motion_attempts()
        );
    }
    #[test]
    fn failed_work_is_burned_without_reset_and_rejections_are_atomic() {
        let mut budget = TaskWorkBudget::new(declaration(
            TaskLimits::SIMULATION
                .with_learning(1, 2, 1)
                .expect("learning limits"),
        ));
        // Dropping a reservation after downstream failure does not refund it.
        {
            let _failed_search = budget
                .reserve(TaskWorkKind::ReferenceSearch, at(2))
                .expect("search");
        }
        assert!(matches!(
            budget.reserve(TaskWorkKind::ReferenceSearch, at(3)),
            Err(TaskBudgetError::Exhausted(TaskWorkKind::ReferenceSearch))
        ));
        {
            let first = budget
                .reserve(TaskWorkKind::CandidateSubmission, at(2))
                .expect("failure did not advance clock");
            assert_eq!(first.task_id(), TaskId::from_u128(1));
            assert_eq!(first.deadline(), at(100));
        }
        assert!(matches!(
            budget.reserve(TaskWorkKind::SimulationTrial, at(100)),
            Err(TaskBudgetError::Contract(TaskContractError::Expired))
        ));
        assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 0);
        assert_eq!(
            budget
                .reserve(TaskWorkKind::CandidateSubmission, at(3))
                .expect("revision two shares budget")
                .ordinal(),
            2
        );
        assert!(
            budget
                .reserve(TaskWorkKind::CandidateSubmission, at(3))
                .is_err()
        );
        budget
            .reserve(TaskWorkKind::SimulationTrial, at(3))
            .expect("one trial");
        assert!(
            budget
                .reserve(TaskWorkKind::SimulationTrial, at(3))
                .is_err()
        );
        // Stop has its independent path even when all learning categories are full.
        let mut coordinator =
            crate::TaskPlanCoordinator::<kinetra_core::MotionIntent>::new(declaration(
                TaskLimits::SIMULATION
                    .with_learning(1, 1, 1)
                    .expect("limits"),
            ));
        for kind in [
            TaskWorkKind::ReferenceSearch,
            TaskWorkKind::CandidateSubmission,
            TaskWorkKind::SimulationTrial,
        ] {
            coordinator
                .reserve_work(kind, at(2))
                .expect("learning work");
        }
        coordinator
            .stop(kinetra_core::CancellationReason::CallerRequested, at(3))
            .expect("cancel independent of learning work");
        assert_eq!(coordinator.phase(), crate::TaskPlanPhase::Stopped);
        assert!(
            coordinator
                .reserve_work(TaskWorkKind::ReferenceSearch, at(3))
                .is_err()
        );
    }
}
