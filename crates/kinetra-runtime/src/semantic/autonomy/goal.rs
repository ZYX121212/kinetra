//! Goal facts from original joined outcomes and the original task coordinator.
use super::{TaskPlanCoordinator, TaskPlanError, TaskPlanPhase};
use crate::{
    ChildSettlementKind, MotionVerificationConfig, MotionVerificationError, MotionVerifier,
    WorldChildOutcome,
};
use kinetra_core::{
    ChildStatus, ExecutionId, IntentId, MotionObservation, SkillRunOutcome, StateFreshnessError,
    StateSnapshot, TaskDeclaration, TaskId, TimeError, Timestamp, VerificationConclusion,
    VerificationEvidence, WorldMotionIntent,
};
use std::{error::Error, fmt, time::Duration};

/// Immutable independently configured task outcome bounds and feedback age.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisitGoalConfig {
    verification: MotionVerificationConfig,
    maximum_feedback_age: Duration,
}
impl VisitGoalConfig {
    /// Creates a bounded nonzero feedback horizon of at most five seconds.
    /// # Errors
    /// Rejects an empty or excessive age without altering the supplied tolerances.
    pub fn new(
        verification: MotionVerificationConfig,
        maximum_feedback_age: Duration,
    ) -> Result<Self, VisitGoalError> {
        if maximum_feedback_age.is_zero() || maximum_feedback_age > Duration::from_secs(5) {
            return Err(VisitGoalError::InvalidFeedbackAge);
        }
        Ok(Self {
            verification,
            maximum_feedback_age,
        })
    }
}
/// Goal completion proven at one original decision instant; not an execution permit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisitTaskCompletion {
    task: TaskId,
    execution: ExecutionId,
    intent: IntentId,
    observation: MotionObservation,
    confirmed_at: Timestamp,
    observation_id: Option<kinetra_core::EventId>,
}
impl VisitTaskCompletion {
    /// Returns original task identity.
    #[must_use]
    pub const fn task_id(self) -> TaskId {
        self.task
    }
    /// Returns final original child execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution
    }
    /// Returns final original child intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent
    }
    /// Returns the actual final feedback without changing its observation time.
    #[must_use]
    pub const fn observation(self) -> MotionObservation {
        self.observation
    }
    /// Identifies a separately captured owner measurement, if used.
    #[must_use]
    pub const fn observation_id(self) -> Option<kinetra_core::EventId> {
        self.observation_id
    }
    /// Returns when fresh feedback confirmed the declared task goal.
    #[must_use]
    pub const fn confirmed_at(self) -> Timestamp {
        self.confirmed_at
    }
}
/// Bounded unordered visit facts and the immutable measured starting anchor.
///
/// The trusted composition owner authenticates the initial snapshot and source
/// configuration. This component consumes no device handle, model text or ACK-only
/// claim. It does not persist a task journal or provide cross-restart deduplication.
#[derive(Debug)]
pub struct VisitAndReturnEvaluator {
    declaration: TaskDeclaration,
    home: StateSnapshot<MotionObservation>,
    config: VisitGoalConfig,
    visited: u8,
    consumed: Box<[Option<ExecutionId>]>,
    consumed_len: usize,
    consumed_observations: Box<[Option<kinetra_core::EventId>]>,
    last_observation_version: kinetra_core::StateVersion,
    completion: Option<VisitTaskCompletion>,
}
impl VisitAndReturnEvaluator {
    /// Freezes an owner-measured stationary home snapshot, fresh at declaration.
    /// Its later expiry is retained; the anchor is a historical goal constant,
    /// never substituted for current robot feedback.
    /// # Errors
    /// Rejects stale/mixed-time/zero or inconsistent snapshot metadata and motion.
    pub fn new(
        declaration: TaskDeclaration,
        home: StateSnapshot<MotionObservation>,
        config: VisitGoalConfig,
    ) -> Result<Self, VisitGoalError> {
        home.require_fresh_at(declaration.identity().declared_at())
            .map_err(VisitGoalError::Freshness)?;
        let observation = home.state();
        if home.version().get() == 0
            || home.source().as_u128() == 0
            || observation.device_id().as_u128() == 0
            || observation.pose().frame().as_u128() == 0
            || observation.velocity().frame().as_u128() == 0
            || observation.observed_at() != home.observed_at()
        {
            return Err(VisitGoalError::InvalidAnchor);
        }
        let velocity = observation.velocity();
        if velocity
            .x_meters_per_second()
            .hypot(velocity.y_meters_per_second())
            > config
                .verification
                .linear_speed_tolerance_meters_per_second()
            || velocity.yaw_radians_per_second().abs()
                > config.verification.yaw_speed_tolerance_radians_per_second()
        {
            return Err(VisitGoalError::InvalidAnchor);
        }
        let capacity = usize::from(declaration.limits().motion_attempts());
        Ok(Self {
            declaration,
            last_observation_version: home.version(),
            home,
            config,
            visited: 0,
            consumed: vec![None; capacity].into_boxed_slice(),
            consumed_len: 0,
            consumed_observations: vec![None; capacity].into_boxed_slice(),
            completion: None,
        })
    }
    /// Borrows the unchanged original measured home, including source and expiry.
    #[must_use]
    pub const fn home_anchor(&self) -> &StateSnapshot<MotionObservation> {
        &self.home
    }
    /// Returns whether the named declared target has an accepted actual visit.
    #[must_use]
    pub fn visited(&self, target: kinetra_core::WorldEntityId) -> bool {
        self.declaration
            .goal()
            .targets()
            .iter()
            .position(|id| *id == target)
            .is_some_and(|index| self.visited & (1 << index) != 0)
    }
    /// Checks the next selection against independently accepted goal facts.
    /// This is a read-only goal constraint, never authority or an execution permit.
    /// Call before reserving/binding a new physical child; task lifetime, source
    /// freshness, capability, authority and both safety gates remain required.
    /// # Errors
    /// Rejects completed tasks, foreign/already visited entities, an early return,
    /// wrong frames or a home displaced from the original measured anchor.
    pub fn require_next_selection(
        &self,
        selection: kinetra_core::WorldEntitySelection,
    ) -> Result<(), VisitGoalError> {
        if self.completion.is_some() {
            return Err(VisitGoalError::AlreadyCompleted);
        }
        let record = selection.record();
        let entity = record.entity_id();
        let goal = self.declaration.goal();
        let is_home = entity == goal.home();
        if !is_home && !goal.targets().contains(&entity) {
            return Err(VisitGoalError::ForeignEntity);
        }
        if self.visited(entity) {
            return Err(VisitGoalError::TargetAlreadyVisited);
        }
        if is_home && goal.targets().iter().any(|target| !self.visited(*target)) {
            return Err(VisitGoalError::HomeBeforeVisits);
        }
        if record.geometry().frame() != self.home.state().pose().frame() {
            return Err(VisitGoalError::WrongFrame);
        }
        if is_home && record.geometry().pose() != self.home.state().pose() {
            return Err(VisitGoalError::RelocatedHome);
        }
        Ok(())
    }
    /// Returns immutable completion evidence; no model-facing setter exists.
    #[must_use]
    pub const fn completion(&self) -> Option<VisitTaskCompletion> {
        self.completion
    }
    /// Applies the latest settled sealed World child to the original goal.
    ///
    /// The original plan must already be settled with this exact outcome. Only
    /// fresh actual successful feedback counts; safe stop or fallback does not.
    /// A return before all visits does not complete the task. Final return after
    /// all visits closes the original coordinator through a private completion gate.
    /// # Errors
    /// Rejects wrong task/phase/child/typed intent, duplicate evidence, bad frame,
    /// relocated home, stale feedback, wrong device or independently failed bounds
    /// atomically. Rejection does not mark a visit or silently repair old evidence.
    pub fn apply(
        &mut self,
        task: &mut TaskPlanCoordinator<WorldMotionIntent>,
        outcome: &WorldChildOutcome,
        received_at: Timestamp,
    ) -> Result<(), VisitGoalError> {
        self.apply_inner(task, outcome, None, received_at)
    }
    /// Verifies a genuinely new source-versioned owner measurement after settlement.
    /// The original sealed motion receipt is retained unchanged. This measurement
    /// must independently match the original task, child, device and sensor source;
    /// both its own validity and the unchanged configured feedback age apply.
    /// Caller must bind the original trusted sensor producer; metadata is not authentication.
    /// # Errors
    /// Rejects reused/foreign/missing source identities, non-new measurements, stale
    /// snapshots, closed tasks and the same pose/stationary/goal violations as `apply`.
    pub fn apply_observation(
        &mut self,
        task: &mut TaskPlanCoordinator<WorldMotionIntent>,
        outcome: &WorldChildOutcome,
        measurement: &kinetra_core::TaskGoalObservation,
        received_at: Timestamp,
    ) -> Result<(), VisitGoalError> {
        self.apply_inner(task, outcome, Some(measurement), received_at)
    }
    fn apply_inner(
        &mut self,
        task: &mut TaskPlanCoordinator<WorldMotionIntent>,
        outcome: &WorldChildOutcome,
        measurement: Option<&kinetra_core::TaskGoalObservation>,
        received_at: Timestamp,
    ) -> Result<(), VisitGoalError> {
        if self.completion.is_some() {
            return Err(VisitGoalError::AlreadyCompleted);
        }
        self.require_settled_success(task, outcome)?;
        let settlement = outcome.settlement();
        if self.consumed[..self.consumed_len].contains(&Some(settlement.execution_id())) {
            return Err(VisitGoalError::DuplicateEvidence);
        }
        if self.consumed_len == self.consumed.len() {
            return Err(VisitGoalError::EvidenceCapacity);
        }
        let selection = outcome.intent().selection();
        let entity = selection.record().entity_id();
        let index = self
            .declaration
            .goal()
            .targets()
            .iter()
            .position(|id| *id == entity);
        let is_home = entity == self.declaration.goal().home();
        if index.is_none() && !is_home {
            return Err(VisitGoalError::ForeignEntity);
        }
        if selection.record().geometry().frame() != self.home.state().pose().frame() {
            return Err(VisitGoalError::WrongFrame);
        }
        if is_home && selection.record().geometry().pose() != self.home.state().pose() {
            return Err(VisitGoalError::RelocatedHome);
        }
        let observation = outcome
            .observation()
            .ok_or(VisitGoalError::MissingFeedback)?;
        let observation = if let Some(measurement) = measurement {
            self.require_new_observation(outcome, measurement, received_at)?;
            *measurement.snapshot().state()
        } else {
            observation
        };
        let acknowledgement = outcome
            .acknowledgement()
            .ok_or(VisitGoalError::MissingFeedback)?;
        if acknowledgement.execution_id() != settlement.execution_id()
            || acknowledgement.intent_id() != settlement.intent_id()
        {
            return Err(VisitGoalError::WrongChild);
        }
        if observation.device_id() != self.home.state().device_id() {
            return Err(VisitGoalError::WrongDevice);
        }
        received_at
            .checked_duration_since(settlement.settled_at())
            .map_err(VisitGoalError::Time)?;
        let age = received_at
            .checked_duration_since(observation.observed_at())
            .map_err(VisitGoalError::Time)?;
        if age >= self.config.maximum_feedback_age {
            return Err(VisitGoalError::StaleFeedback);
        }
        // The original task/lease and transition time remain authoritative even
        // when the goal is being evaluated after delayed delivery.
        task.require_goal_live_at(received_at)
            .map_err(VisitGoalError::Plan)?;
        let result = MotionVerifier::new(self.config.verification)
            .verify(
                selection.record().geometry().pose(),
                acknowledgement,
                observation,
                received_at,
            )
            .map_err(VisitGoalError::Verification)?;
        if result.conclusion() != VerificationConclusion::Verified {
            return Err(VisitGoalError::OutcomeMismatch);
        }
        let visited = self.visited | index.map_or(0, |index| 1 << index);
        let all = (1_u16 << self.declaration.goal().targets().len()) - 1;
        if is_home && u16::from(visited) == all {
            Self::commit_goal(task, settlement, measurement, true, received_at)?;
            self.completion = Some(VisitTaskCompletion {
                task: self.declaration.identity().id(),
                execution: settlement.execution_id(),
                intent: settlement.intent_id(),
                observation,
                confirmed_at: received_at,
                observation_id: measurement.map(kinetra_core::TaskGoalObservation::id),
            });
        } else {
            Self::commit_goal(task, settlement, measurement, false, received_at)?;
        }
        self.visited = visited;
        self.consumed[self.consumed_len] = Some(settlement.execution_id());
        self.consumed_observations[self.consumed_len] =
            measurement.map(kinetra_core::TaskGoalObservation::id);
        if let Some(measurement) = measurement {
            self.last_observation_version = measurement.snapshot().version();
        }
        self.consumed_len += 1;
        Ok(())
    }
    fn commit_goal(
        task: &mut TaskPlanCoordinator<WorldMotionIntent>,
        settlement: crate::ChildSettlement,
        measurement: Option<&kinetra_core::TaskGoalObservation>,
        completed: bool,
        at: Timestamp,
    ) -> Result<(), VisitGoalError> {
        if let Some(measurement) = measurement {
            task.accept_goal_observation_at(
                settlement.execution_id(),
                settlement.intent_id(),
                measurement,
                completed,
                at,
            )
        } else if completed {
            task.close_completed_at(settlement.execution_id(), settlement.intent_id(), at)
        } else {
            task.accept_goal_fact_at(settlement.execution_id(), settlement.intent_id(), at)
        }
        .map_err(VisitGoalError::Plan)
    }
    fn require_new_observation(
        &self,
        outcome: &WorldChildOutcome,
        measurement: &kinetra_core::TaskGoalObservation,
        at: Timestamp,
    ) -> Result<(), VisitGoalError> {
        let snapshot = measurement.snapshot();
        let original = outcome
            .observation()
            .ok_or(VisitGoalError::MissingFeedback)?;
        let settlement = outcome.settlement();
        if measurement.task() != self.declaration.identity()
            || measurement.execution_id() != settlement.execution_id()
            || measurement.intent_id() != settlement.intent_id()
        {
            return Err(VisitGoalError::WrongObservationScope);
        }
        if snapshot.source() != self.home.source()
            || snapshot.version() <= self.last_observation_version
        {
            return Err(VisitGoalError::WrongObservationSource);
        }
        if snapshot.state().pose().frame() != self.home.state().pose().frame()
            || snapshot.state().velocity().frame() != self.home.state().velocity().frame()
        {
            return Err(VisitGoalError::WrongFrame);
        }
        if self.consumed_observations[..self.consumed_len].contains(&Some(measurement.id())) {
            return Err(VisitGoalError::DuplicateEvidence);
        }
        snapshot
            .observed_at()
            .checked_duration_since(settlement.settled_at())
            .map_err(VisitGoalError::Time)?;
        if snapshot
            .observed_at()
            .checked_duration_since(original.observed_at())
            .map_err(VisitGoalError::Time)?
            .is_zero()
        {
            return Err(VisitGoalError::NotNewObservation);
        }
        snapshot
            .require_fresh_at(at)
            .map_err(VisitGoalError::Freshness)?;
        Ok(())
    }
    fn require_settled_success(
        &self,
        task: &TaskPlanCoordinator<WorldMotionIntent>,
        outcome: &WorldChildOutcome,
    ) -> Result<(), VisitGoalError> {
        if task.declaration() != &self.declaration {
            return Err(VisitGoalError::WrongTask);
        }
        if task.phase() != TaskPlanPhase::Ready {
            return Err(VisitGoalError::ClosedTask);
        }
        let settlement = outcome.settlement();
        if settlement.kind() != ChildSettlementKind::VerifiedSuccess {
            return Err(VisitGoalError::NotSuccessful);
        }
        if task.last_activated_proposal() != Some(outcome.proposal()) {
            return Err(VisitGoalError::WrongIntent);
        }
        let receipt = task.last_receipt().ok_or(VisitGoalError::WrongChild)?;
        if receipt.outcome() != SkillRunOutcome::Succeeded
            || !receipt.ledger().iter().any(|entry| {
                entry.status() == ChildStatus::Succeeded
                    && entry.reservation().execution_id() == settlement.execution_id()
                    && entry.reservation().intent_id() == settlement.intent_id()
            })
        {
            return Err(VisitGoalError::WrongChild);
        }
        Ok(())
    }
}
/// Named failure to accept goal evidence; nested source errors remain intact.
#[derive(Debug)]
pub enum VisitGoalError {
    /// Feedback age configuration is zero or beyond five seconds.
    InvalidFeedbackAge,
    /// Initial measured anchor has invalid metadata or is not stationary.
    InvalidAnchor,
    /// Original anchor is not fresh at declaration.
    Freshness(StateFreshnessError),
    /// Original clock/order violation.
    Time(TimeError),
    /// Original task lifetime/phase rejection.
    Plan(TaskPlanError),
    /// Original independent motion verification rejected evidence.
    Verification(MotionVerificationError),
    /// Task identity, declaration, limits or goal differ.
    WrongTask,
    /// Task is executing, cancelled, expired or otherwise closed.
    ClosedTask,
    /// Child is not an actual verified success.
    NotSuccessful,
    /// Full original World intent differs from the sealed subplan.
    WrongIntent,
    /// Latest settled child identity/status does not match.
    WrongChild,
    /// Evidence has already been consumed.
    DuplicateEvidence,
    /// Fixed identity capacity has been reached.
    EvidenceCapacity,
    /// A new child selection repeats an independently accepted target visit.
    TargetAlreadyVisited,
    /// Home is selected before all declared target visits are accepted.
    HomeBeforeVisits,
    /// Selected entity is not a declared visit or home.
    ForeignEntity,
    /// Goal and selection coordinate frames differ.
    WrongFrame,
    /// Current home entity moved away from the fixed initial anchor.
    RelocatedHome,
    /// Original observation or acknowledgement is absent.
    MissingFeedback,
    /// Feedback comes from another device.
    WrongDevice,
    /// New observation belongs to a different original task or child.
    WrongObservationScope,
    /// New observation source differs or its version is not strictly newer.
    WrongObservationSource,
    /// A purported new measurement reused the original feedback timestamp.
    NotNewObservation,
    /// Actual measured feedback is too old at evaluation.
    StaleFeedback,
    /// Goal's independent position/heading/stationary limits were not met.
    OutcomeMismatch,
    /// Immutable completion has already been established.
    AlreadyCompleted,
}
impl fmt::Display for VisitGoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "visit goal rejected: {self:?}")
    }
}
impl Error for VisitGoalError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Freshness(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Plan(e) => Some(e),
            Self::Verification(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
