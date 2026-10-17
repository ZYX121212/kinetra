//! Bounded persistent simulation owner. This module has no provider or file IO.
//! Truth landmarks are explicit simulation data, not camera/model detections.
#![allow(
    clippy::result_large_err,
    reason = "control errors stay inline; only startup and semantic reporting allocate"
)]
use kinetra_core::{
    ExecutionId, MotionDevice, MotionObservation, PlanarPose, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, WorldEntityId, WorldEntitySelection, WorldMotionIntent,
};
use kinetra_runtime::{
    BoundedEventRecorder, CapabilityRegistry, MotionExecutionError, MotionExecutionPhase,
    MotionTimingError, TaskPlanCoordinator, TaskPlanPhase, VisitAndReturnEvaluator,
    WorldChildOutcome, WorldEntityCatalog, WorldMotionExecutionOrchestrator, WorldMotionProfile,
};
use kinetra_sim::{SimMobileBase, SimMobileBaseError};
use std::{error::Error, fmt, time::Duration};

mod brain_calls;
mod brain_session;
mod learning_session;
pub(crate) use learning_session::run as run_learning_session;
mod control;
mod dance_trial;
mod dance_trial_fixture;
pub(crate) use dance_trial::check as check_dance_trial;
mod evidence;
pub(crate) use evidence::collect_knowledge_sources;
pub(crate) use evidence::correct_world_memory;
pub(crate) use evidence::expire_memory;
pub(crate) use evidence::publish_knowledge;
pub(crate) use evidence::remove_memory;
mod session_replay;
mod transition_claims;
mod transition_codec;
mod transition_replay;
pub(crate) use session_replay::read as replay_brain_session;
pub(crate) use transition_replay::read_progress_source as replay_task_progress_source;
mod transition_values;
pub(crate) use brain_session::run as run_brain_session;
mod qualification;
mod setup;
pub(crate) use qualification::check;
#[cfg(test)]
mod tests;

const EVENT_CAPACITY: usize = 4096;
const MAX_CYCLES: u32 = 400;
const SOURCE_CAPACITY: usize = 256;
const STOP_MARGIN: Duration = Duration::from_secs(1);
const STEP_WINDOW: Duration = Duration::from_secs(10);
const STATE_TTL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy)]
struct ActiveStep {
    slot: usize,
    entity: WorldEntityId,
    execution: ExecutionId,
    deadline: Timestamp,
    cycles: u32,
}
/// All actuator ownership and storage stay here; public tools receive projections.
struct AutonomousSim {
    base: u128,
    task: TaskPlanCoordinator<WorldMotionIntent>,
    goal: VisitAndReturnEvaluator,
    device: SimMobileBase,
    state_version: u64,
    world_version: u64,
    truth: [PlanarPose; 3],
    catalog: WorldEntityCatalog<3>,
    source: BoundedEventRecorder,
    steps: Box<[WorldMotionExecutionOrchestrator]>,
    active: Option<ActiveStep>,
    retained_steps: usize,
    profile: WorldMotionProfile,
    capabilities: CapabilityRegistry,
    descriptor: kinetra_core::SkillDescriptor,
}
impl AutonomousSim {
    fn id(&self, offset: u128) -> u128 {
        self.base + offset
    }
    fn step_id(&self, slot: usize, offset: u128) -> u128 {
        // Startup verifies the whole fixed namespace. Motion attempts are <=6.
        self.base + (slot as u128 + 1) * 10_000 + offset
    }
    fn feedback(&mut self, at: Timestamp) -> Result<MotionObservation, OwnerError> {
        self.device.advance_to(at).map_err(OwnerError::Device)?;
        self.device.observe().map_err(OwnerError::Device)
    }
    fn snapshot(&mut self, at: Timestamp) -> Result<StateSnapshot<PlanarPose>, OwnerError> {
        let observation = self.feedback(at)?;
        self.state_version = self.state_version.checked_add(1).ok_or(OwnerError::Scope)?;
        StateSnapshot::with_ttl(
            observation.pose(),
            StateVersion::new(self.state_version),
            StateSourceId::from_u128(self.id(13)),
            observation.observed_at(),
            STATE_TTL,
        )
        .map_err(OwnerError::Snapshot)
    }
    fn phase(&self) -> TaskPlanPhase {
        self.task.phase()
    }
    fn selection(
        &self,
        entity: WorldEntityId,
        at: Timestamp,
    ) -> Result<WorldEntitySelection, OwnerError> {
        let view = setup::build("fresh World view", self.catalog.read_view(at))?;
        let record = view.get(entity).ok_or(OwnerError::Scope)?;
        Ok(WorldEntitySelection::new(record, view.scene_revision()))
    }
    // Ordinary semantic work; no in-flight publication can replace a selected frame.
    fn refresh_world(&mut self, at: Timestamp, ttl: Duration) -> Result<(), OwnerError> {
        if self.active.is_some()
            || !matches!(
                self.phase(),
                TaskPlanPhase::Ready | TaskPlanPhase::RecoveryReady
            )
        {
            return Err(OwnerError::Scope);
        }
        self.task
            .reserve_work(kinetra_runtime::TaskWorkKind::StateQuery, at)
            .map_err(setup::task_error)?;
        let observed = self.feedback(at)?.observed_at();
        self.publish_truth(observed, ttl)
    }
    // Fixed-size source publication shared by queries and the explicit Sim scenario.
    // It never resets task work, device pose, or an in-flight selection.
    fn publish_truth(&mut self, observed: Timestamp, ttl: Duration) -> Result<(), OwnerError> {
        let until = setup::build("World expiry", observed.checked_add(ttl))?;
        if ttl.is_zero()
            || ttl > Duration::from_secs(30)
            || until.as_nanos() > self.task.declaration().identity().deadline().as_nanos()
        {
            return Err(OwnerError::Scope);
        }
        let version = self.world_version.checked_add(1).ok_or(OwnerError::Scope)?;
        let entities = self.entities();
        let record = |index: usize| {
            setup::build(
                "simulation truth record",
                kinetra_core::WorldEntityRecord::new(
                    entities[index],
                    kinetra_core::WorldEntityClass::Landmark,
                    kinetra_core::WorldEntityGeometry::point(self.truth[index]),
                    kinetra_core::WorldEntityConfidence::new(1.0).map_err(|_| OwnerError::Scope)?,
                    StateVersion::new(version),
                    StateSourceId::from_u128(self.id(14)),
                    observed,
                    until,
                ),
            )
        };
        let records = [record(0)?, record(1)?, record(2)?];
        let first = self.id(100 + u128::from(version) * 4);
        setup::build(
            "original World frame",
            self.catalog.publish_frame_with_full_recording(
                records,
                [
                    kinetra_core::EventId::from_u128(first),
                    kinetra_core::EventId::from_u128(first + 1),
                    kinetra_core::EventId::from_u128(first + 2),
                ],
                kinetra_core::EventId::from_u128(first + 3),
                &mut self.source,
                ExecutionId::from_u128(self.base + 2),
                observed,
            ),
        )?;
        self.world_version = version;
        Ok(())
    }
    fn entities(&self) -> [WorldEntityId; 3] {
        let goal = self.task.declaration().goal();
        [goal.targets()[0], goal.targets()[1], goal.home()]
    }
    // Replay/goal work runs after control has finished, never on an actuator tick.
    fn settle_step(
        &mut self,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<WorldChildOutcome, OwnerError> {
        let active = self.active.ok_or(OwnerError::Scope)?;
        let execution = &self.steps[active.slot];
        if !matches!(
            execution.phase(),
            MotionExecutionPhase::Completed | MotionExecutionPhase::Terminal
        ) {
            return Err(OwnerError::Scope);
        }
        let events = self.source.events().copied().collect::<Vec<_>>();
        let physical = execution.events().copied().collect::<Vec<_>>();
        let source = setup::build(
            "complete original World source",
            kinetra_runtime::WorldSourceHistory::new(
                events.as_slice(),
                events.len() as u64,
                self.source.loss(),
            ),
        )?;
        let outcome = setup::build(
            "original child outcome",
            kinetra_runtime::WorldChildSettlementAdapter::world_outcome::<3>(
                active.execution,
                &physical,
                execution.event_loss(),
                source,
                kinetra_runtime::WorldReplayConfig::new(self.profile, setup::verifier()?),
            ),
        )?;
        let at = now();
        self.task
            .settle(outcome.settlement(), at)
            .map_err(setup::task_error)?;
        // Clear the active slot only after original physical/task settlement.
        self.active = None;
        if outcome.settlement().kind() == kinetra_runtime::ChildSettlementKind::VerifiedSuccess {
            let at = now();
            if let Err(source) = self.goal.apply(&mut self.task, &outcome, at) {
                let closing = self
                    .task
                    .stop(kinetra_core::CancellationReason::Shutdown, at)
                    .err()
                    .map(Box::new);
                return Err(OwnerError::Goal {
                    source: Box::new(source),
                    closing,
                });
            }
        }
        Ok(outcome)
    }
}
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "control errors remain inline until the device settles"
)]
pub(crate) enum OwnerError {
    Scope,
    GoalAdmission(kinetra_runtime::VisitGoalError),
    Setup {
        stage: &'static str,
        source: Box<dyn Error + Send + Sync>,
    },
    Goal {
        source: Box<kinetra_runtime::VisitGoalError>,
        closing: Option<Box<kinetra_runtime::TaskPlanError>>,
    },
    Device(SimMobileBaseError),
    Runtime(MotionExecutionError),
    Snapshot(kinetra_core::StateSnapshotError),
    Timing(MotionTimingError),
    Task(kinetra_runtime::TaskPlanError),
}
impl fmt::Display for OwnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup { stage, source } => {
                write!(f, "persistent simulation {stage} failed: {source}")
            }
            Self::Goal { source, closing } => write!(
                f,
                "persistent simulation goal failed: {source}; closing={closing:?}"
            ),
            _ => write!(f, "persistent simulation failed: {self:?}"),
        }
    }
}
impl Error for OwnerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Setup { source, .. } => Some(source.as_ref()),
            Self::Goal { source, .. } => Some(source.as_ref()),
            Self::Device(e) => Some(e),
            Self::Runtime(e) => Some(e),
            Self::Snapshot(e) => Some(e),
            Self::Timing(e) => Some(e),
            Self::Task(e) => Some(e),
            Self::GoalAdmission(e) => Some(e),
            Self::Scope => None,
        }
    }
}

#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod transition_codec_tests;

pub(crate) use evidence::publish_stopped_memory;
