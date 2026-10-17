//! Autonomous task declaration, independent of provider, transport and devices.
use crate::{PrincipalId, SessionId, TaskId, TimeError, Timestamp, WorldEntityId};
use std::{error::Error, fmt};

/// Maximum distinct visit targets in the first bounded navigation task contract.
pub const MAX_TASK_VISIT_TARGETS: usize = 8;
/// Immutable cumulative budgets, shared across all model and plan revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskLimits {
    motion_attempts: u16,
    recoveries: u16,
    model_calls: u16,
    queries: u16,
    searches: u16,
    candidates: u16,
    trials: u16,
}
impl TaskLimits {
    /// Initial simulation configuration from the approved architecture proposal.
    pub const SIMULATION: Self = Self {
        motion_attempts: 6,
        recoveries: 2,
        model_calls: 24,
        queries: 48,
        searches: 0,
        candidates: 0,
        trials: 0,
    };
    /// Validates fixed upper bounds outside the control path.
    ///
    /// # Errors
    /// Rejects zero active budgets or limits beyond 32 motions, 16 recoveries,
    /// 64 model calls and 128 queries. Zero recoveries is permitted.
    pub fn new(
        motion_attempts: u16,
        recoveries: u16,
        model_calls: u16,
        queries: u16,
    ) -> Result<Self, TaskContractError> {
        if !(1..=32).contains(&motion_attempts)
            || recoveries > 16
            || !(1..=64).contains(&model_calls)
            || !(1..=128).contains(&queries)
        {
            return Err(TaskContractError::InvalidLimits);
        }
        Ok(Self {
            motion_attempts,
            recoveries,
            model_calls,
            queries,
            searches: 0,
            candidates: 0,
            trials: 0,
        })
    }
    /// Maximum cumulative motion attempts, including failed admissions.
    #[must_use]
    pub const fn motion_attempts(self) -> u16 {
        self.motion_attempts
    }
    /// Maximum cumulative recovery decisions.
    #[must_use]
    pub const fn recoveries(self) -> u16 {
        self.recoveries
    }
    /// Maximum cumulative model attempts, including failed HTTP requests.
    #[must_use]
    pub const fn model_calls(self) -> u16 {
        self.model_calls
    }
    /// Maximum cumulative state/progress queries.
    #[must_use]
    pub const fn queries(self) -> u16 {
        self.queries
    }
    /// Enables finite learning work explicitly; existing configurations disable it.
    ///
    /// # Errors
    /// Rejects more than eight searches, sixteen candidates or eight trials.
    /// Zero disables a category. This creates a declaration, not an execution permit.
    pub fn with_learning(
        mut self,
        searches: u16,
        candidates: u16,
        trials: u16,
    ) -> Result<Self, TaskContractError> {
        if searches > 8 || candidates > 16 || trials > 8 {
            return Err(TaskContractError::InvalidLimits);
        }
        self.searches = searches;
        self.candidates = candidates;
        self.trials = trials;
        Ok(self)
    }
    /// Maximum cumulative retrieval attempts, including failed requests.
    #[must_use]
    pub const fn searches(self) -> u16 {
        self.searches
    }
    /// Maximum cumulative candidate submissions, including rejected candidates.
    #[must_use]
    pub const fn candidates(self) -> u16 {
        self.candidates
    }
    /// Maximum cumulative trial attempts, including failed trials.
    #[must_use]
    pub const fn trials(self) -> u16 {
        self.trials
    }
}
/// Entity goals, not a sequence of hardcoded actions or an execution permission.
///
/// Runtime completion must separately prove each visit and the final actual return
/// and stop using fresh original execution evidence. Historical visits alone do
/// not prove the robot is currently home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisitAndReturnGoal {
    targets: Box<[WorldEntityId]>,
    home: WorldEntityId,
}
impl VisitAndReturnGoal {
    /// Retains a bounded set of nonzero distinct targets and a distinct home.
    ///
    /// # Errors
    /// Rejects empty/excessive target sets, zero, duplicates or home among targets.
    pub fn new(targets: &[WorldEntityId], home: WorldEntityId) -> Result<Self, TaskContractError> {
        if targets.is_empty()
            || targets.len() > MAX_TASK_VISIT_TARGETS
            || home.as_u128() == 0
            || targets
                .iter()
                .enumerate()
                .any(|(i, t)| t.as_u128() == 0 || *t == home || targets[..i].contains(t))
        {
            return Err(TaskContractError::InvalidGoal);
        }
        Ok(Self {
            targets: targets.into(),
            home,
        })
    }
    /// Returns goal identities; their order does not prescribe action order.
    #[must_use]
    pub fn targets(&self) -> &[WorldEntityId] {
        &self.targets
    }
    /// Returns the independently declared return target identity.
    #[must_use]
    pub const fn home(&self) -> WorldEntityId {
        self.home
    }
}
/// Immutable task/session/principal and original deadline, not actuator authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskIdentity {
    id: TaskId,
    session: SessionId,
    principal: PrincipalId,
    declared_at: Timestamp,
    deadline: Timestamp,
}
impl TaskIdentity {
    /// Creates a nonzero identity with one nonempty comparable time window.
    ///
    /// # Errors
    /// Rejects zero identity or empty/mixed-clock/backwards windows. It does not
    /// authenticate the caller or renew a session, child permit or source.
    pub fn new(
        id: TaskId,
        session: SessionId,
        principal: PrincipalId,
        declared_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<Self, TaskContractError> {
        if id.as_u128() == 0 || session.as_u128() == 0 || principal.as_u128() == 0 {
            return Err(TaskContractError::ZeroIdentity);
        }
        if deadline
            .checked_duration_since(declared_at)
            .map_err(TaskContractError::Time)?
            .is_zero()
        {
            return Err(TaskContractError::EmptyWindow);
        }
        Ok(Self {
            id,
            session,
            principal,
            declared_at,
            deadline,
        })
    }
    /// Returns original task identity.
    #[must_use]
    pub const fn id(self) -> TaskId {
        self.id
    }
    /// Returns the original local session.
    #[must_use]
    pub const fn session(self) -> SessionId {
        self.session
    }
    /// Returns the local authenticated principal reference, not its credentials.
    #[must_use]
    pub const fn principal(self) -> PrincipalId {
        self.principal
    }
    /// Returns original declaration time.
    #[must_use]
    pub const fn declared_at(self) -> Timestamp {
        self.declared_at
    }
    /// Returns original exclusive deadline, never advanced by replanning.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Checks a current instant against the original half-open task window.
    ///
    /// # Errors
    /// Rejects time before declaration, expiry and incomparable clocks.
    pub fn require_live_at(self, at: Timestamp) -> Result<(), TaskContractError> {
        at.checked_duration_since(self.declared_at)
            .map_err(TaskContractError::Time)?;
        if at.as_nanos() >= self.deadline.as_nanos() {
            return Err(TaskContractError::Expired);
        }
        Ok(())
    }
}
/// One bounded declared task. None of its fields may be replaced on replanning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDeclaration {
    identity: TaskIdentity,
    goal: VisitAndReturnGoal,
    limits: TaskLimits,
}
impl TaskDeclaration {
    /// Validates that the task budget can cover each visit plus return.
    ///
    /// # Errors
    /// Rejects insufficient motion budget without reducing the declared goal.
    pub fn new(
        identity: TaskIdentity,
        goal: VisitAndReturnGoal,
        limits: TaskLimits,
    ) -> Result<Self, TaskContractError> {
        if usize::from(limits.motion_attempts()) < goal.targets().len() + 1 {
            return Err(TaskContractError::InsufficientAttempts);
        }
        Ok(Self {
            identity,
            goal,
            limits,
        })
    }
    /// Returns the immutable task identity and original window.
    #[must_use]
    pub const fn identity(&self) -> TaskIdentity {
        self.identity
    }
    /// Returns the complete declared goal without truncation.
    #[must_use]
    pub const fn goal(&self) -> &VisitAndReturnGoal {
        &self.goal
    }
    /// Returns cumulative limits shared across all plans and conversations.
    #[must_use]
    pub const fn limits(&self) -> TaskLimits {
        self.limits
    }
}
/// Named rejection of task declaration or lifetime evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskContractError {
    /// Reserved zero task, principal or session identity.
    ZeroIdentity,
    /// A declared time window contains no live instant.
    EmptyWindow,
    /// An instant reaches or passes the exclusive deadline.
    Expired,
    /// Original time comparability or ordering failure.
    Time(TimeError),
    /// Cumulative resource bounds are invalid.
    InvalidLimits,
    /// Goal identities are invalid, duplicated or excessive.
    InvalidGoal,
    /// Budget cannot cover all declared visits and the return.
    InsufficientAttempts,
}
impl fmt::Display for TaskContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task contract rejected: {self:?}")
    }
}
impl Error for TaskContractError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(e) => Some(e),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(crate::ClockDomain::simulation(1).expect("clock"), n)
    }
    fn identity() -> TaskIdentity {
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            time(10),
            time(110),
        )
        .expect("task")
    }
    #[test]
    fn task_lifetime_preserves_original_exclusive_window_and_clock() {
        let task = identity();
        assert!(task.require_live_at(time(10)).is_ok());
        assert!(task.require_live_at(time(109)).is_ok());
        assert_eq!(
            task.require_live_at(time(110)),
            Err(TaskContractError::Expired)
        );
        assert_eq!(
            task.require_live_at(time(111)),
            Err(TaskContractError::Expired)
        );
        for at in [
            time(9),
            Timestamp::from_nanos(crate::ClockDomain::simulation(2).expect("foreign"), 20),
        ] {
            let error = task.require_live_at(at).expect_err("invalid lifetime");
            assert!(matches!(error, TaskContractError::Time(_)));
            assert!(error.source().is_some());
        }
        assert_eq!(task, identity());
        assert!(
            TaskIdentity::new(
                TaskId::from_u128(0),
                task.session(),
                task.principal(),
                time(10),
                time(110)
            )
            .is_err()
        );
        assert_eq!(
            TaskIdentity::new(
                task.id(),
                task.session(),
                task.principal(),
                time(10),
                time(10)
            ),
            Err(TaskContractError::EmptyWindow)
        );
    }
    #[test]
    fn task_goal_rejects_invalid_sets_without_scripting_visit_order() {
        let targets = [WorldEntityId::from_u128(5), WorldEntityId::from_u128(4)];
        let home = WorldEntityId::from_u128(6);
        let goal = VisitAndReturnGoal::new(&targets, home).expect("valid set");
        assert_eq!(goal.targets(), &targets);
        assert_eq!(goal.home(), home);
        for values in [
            &[][..],
            &[targets[0], targets[0]][..],
            &[home][..],
            &[WorldEntityId::from_u128(0)][..],
        ] {
            assert_eq!(
                VisitAndReturnGoal::new(values, home),
                Err(TaskContractError::InvalidGoal)
            );
        }
        let oversized: Vec<_> = (1..=9).map(WorldEntityId::from_u128).collect();
        assert!(VisitAndReturnGoal::new(&oversized, WorldEntityId::from_u128(10)).is_err());
        assert_eq!(
            VisitAndReturnGoal::new(
                &oversized[..MAX_TASK_VISIT_TARGETS],
                WorldEntityId::from_u128(10)
            )
            .expect("exact target capacity")
            .targets()
            .len(),
            MAX_TASK_VISIT_TARGETS
        );
    }
    #[test]
    fn task_declaration_never_truncates_goal_to_fit_resource_budgets() {
        let goal = VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
            WorldEntityId::from_u128(6),
        )
        .expect("goal");
        assert_eq!(
            TaskDeclaration::new(
                identity(),
                goal.clone(),
                TaskLimits::new(2, 0, 1, 1).expect("limits")
            ),
            Err(TaskContractError::InsufficientAttempts)
        );
        let task = TaskDeclaration::new(identity(), goal.clone(), TaskLimits::SIMULATION)
            .expect("declared");
        assert_eq!(task.goal(), &goal);
        assert_eq!(task.identity(), identity());
        assert_eq!(task.limits(), TaskLimits::SIMULATION);
        for limits in [
            (0, 0, 1, 1),
            (33, 0, 1, 1),
            (1, 17, 1, 1),
            (1, 0, 65, 1),
            (1, 0, 1, 129),
            (1, 0, 0, 1),
            (1, 0, 1, 0),
        ] {
            assert!(TaskLimits::new(limits.0, limits.1, limits.2, limits.3).is_err());
        }
        assert!(TaskLimits::new(32, 16, 64, 128).is_ok());
    }
}
