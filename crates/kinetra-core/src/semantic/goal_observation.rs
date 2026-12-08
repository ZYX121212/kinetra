//! Independent owner measurements for goal verification, never replacement motion receipts.
use crate::{EventId, ExecutionId, IntentId, MotionObservation, StateSnapshot, TaskIdentity};
use std::{error::Error, fmt};
/// One new source-versioned measurement for a previously settled child.
/// Construction validates data consistency only. A trusted owner must acquire the
/// measurement; replay callers independently select its original source archive.
/// It grants no execution authority and does not alter the child's original feedback.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskGoalObservation {
    id: EventId,
    task: TaskIdentity,
    execution: ExecutionId,
    intent: IntentId,
    snapshot: StateSnapshot<MotionObservation>,
}
impl TaskGoalObservation {
    /// Binds one actual observation to the immutable original task and child.
    /// # Errors
    /// Rejects zero identities/metadata, inconsistent timestamps/frames, measurements
    /// outside the original task lifetime and validity extending beyond that lifetime.
    pub fn new(
        id: EventId,
        task: TaskIdentity,
        execution: ExecutionId,
        intent: IntentId,
        snapshot: StateSnapshot<MotionObservation>,
    ) -> Result<Self, TaskGoalObservationError> {
        let state = snapshot.state();
        if id.as_u128() == 0
            || execution.as_u128() == 0
            || intent.as_u128() == 0
            || snapshot.source().as_u128() == 0
            || snapshot.version().get() == 0
            || state.device_id().as_u128() == 0
            || state.pose().frame().as_u128() == 0
            || state.velocity().frame().as_u128() == 0
        {
            return Err(TaskGoalObservationError::Identity);
        }
        if state.observed_at() != snapshot.observed_at()
            || snapshot.observed_at().domain() != task.declared_at().domain()
            || snapshot.valid_until().domain() != task.deadline().domain()
            || snapshot.valid_until().as_nanos() > task.deadline().as_nanos()
        {
            return Err(TaskGoalObservationError::Time);
        }
        task.require_live_at(snapshot.observed_at())
            .map_err(|_| TaskGoalObservationError::Time)?;
        Ok(Self {
            id,
            task,
            execution,
            intent,
            snapshot,
        })
    }
    /// Unique causal measurement identity, not an actuator or permission handle.
    #[must_use]
    pub const fn id(&self) -> EventId {
        self.id
    }
    /// Original task identity, including unchanged principal, clock and deadline.
    #[must_use]
    pub const fn task(&self) -> TaskIdentity {
        self.task
    }
    /// Settled child this later measurement checks.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.execution
    }
    /// Original intent identity; never a newly executable command.
    #[must_use]
    pub const fn intent_id(&self) -> IntentId {
        self.intent
    }
    /// New measurement's complete time, version, source and validity.
    #[must_use]
    pub const fn snapshot(&self) -> &StateSnapshot<MotionObservation> {
        &self.snapshot
    }
}
/// Inconsistent goal-measurement data; no IO or observation is attempted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskGoalObservationError {
    /// An identity, source, version, device or frame is zero.
    Identity,
    /// Observation/snapshot/task time or original lifetime differs.
    Time,
}
impl fmt::Display for TaskGoalObservationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task goal observation rejected: {self:?}")
    }
}
impl Error for TaskGoalObservationError {}
