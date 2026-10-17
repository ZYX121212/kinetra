//! Receipt-driven, sampled timing evaluation. No device, IO or authority here.
use super::dance::CompiledDance;
use crate::MotionExecutionReceipt;
use kinetra_core::{
    DeviceId, EpisodeId, ExecutionId, MotionIntent, MotionObservation, StateSnapshot, Timestamp,
    VerificationConclusion,
};
use std::{error::Error, fmt, time::Duration};

const MAX_HOLD_SAMPLES: usize = 6_064;

/// Explicit phase of timed outcome evidence; trial is never formal completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DanceEvidenceStage {
    /// Independent simulation device.
    Trial,
    /// Persistent original simulation device after trial proof and revalidation.
    Formal,
}

/// Independently reserved identities for one isolated trial segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DanceTrialCueIdentity {
    execution: ExecutionId,
    episode: EpisodeId,
}
impl DanceTrialCueIdentity {
    /// Declares identities; the evaluator rejects zero or duplicate reservations.
    #[must_use]
    pub const fn new(execution: ExecutionId, episode: EpisodeId) -> Self {
        Self { execution, episode }
    }
    /// Returns the expected original execution identity.
    #[must_use]
    pub const fn execution(self) -> ExecutionId {
        self.execution
    }
    /// Returns the episode that the trusted owner must independently replay.
    #[must_use]
    pub const fn episode(self) -> EpisodeId {
        self.episode
    }
}

/// Evaluation of actual arrivals and stationary holds on an isolated device.
///
/// This consumes trusted owner receipts, not model claims. Episode authenticity
/// and loss-free recording must additionally be checked by the owner. Passing
/// grants no permit, publication authority, beat alignment or aesthetic quality.
#[derive(Debug)]
pub struct DanceTrialEvaluator {
    compiled: CompiledDance,
    device: DeviceId,
    identities: Box<[DanceTrialCueIdentity]>,
    receipts: Vec<MotionExecutionReceipt>,
    hold_samples: Vec<StateSnapshot<MotionObservation>>,
    current: usize,
    arrival: Option<Timestamp>,
    last_sample: Option<StateSnapshot<MotionObservation>>,
    maximum_gap: Duration,
    failed: bool,
    stage: DanceEvidenceStage,
}
impl DanceTrialEvaluator {
    /// Preallocates bounded evidence under an independent device and cue scope.
    ///
    /// # Errors
    /// Rejects the formal device, empty/duplicate IDs, wrong cue count, or a
    /// sampling gap outside (0, 100ms]. Uses the original compiled task window.
    pub fn new(
        compiled: CompiledDance,
        device: DeviceId,
        identities: &[DanceTrialCueIdentity],
        maximum_gap: Duration,
    ) -> Result<Self, DanceTrialError> {
        if device == compiled.candidate().scope().device() {
            return Err(DanceTrialError::Scope);
        }
        Self::scoped(
            compiled,
            device,
            identities,
            maximum_gap,
            DanceEvidenceStage::Trial,
        )
    }
    /// Starts formal evaluation after the exact candidate passed a separate trial.
    /// Current body adaptation must retain the same independently measured pose.
    /// This is evaluation only; the owner must issue new authority and permits.
    ///
    /// # Errors
    /// Rejects substituted candidate/origin, nontrial evidence and invalid scope.
    pub fn for_execution(
        compiled: CompiledDance,
        trial: &DanceTrialReport,
        identities: &[DanceTrialCueIdentity],
        maximum_gap: Duration,
    ) -> Result<Self, DanceTrialError> {
        if compiled
            .compiled_at()
            .checked_duration_since(trial.final_feedback.observed_at())
            .is_err()
            || trial.stage != DanceEvidenceStage::Trial
            || identities.iter().any(|identity| {
                trial.identities.iter().any(|old| {
                    old.execution == identity.execution || old.episode == identity.episode
                })
            })
            || trial.compiled.candidate() != compiled.candidate()
            || trial.compiled.origin().state().pose() != compiled.origin().state().pose()
        {
            return Err(DanceTrialError::Scope);
        }
        let device = compiled.candidate().scope().device();
        Self::scoped(
            compiled,
            device,
            identities,
            maximum_gap,
            DanceEvidenceStage::Formal,
        )
    }
    fn scoped(
        compiled: CompiledDance,
        device: DeviceId,
        identities: &[DanceTrialCueIdentity],
        maximum_gap: Duration,
        stage: DanceEvidenceStage,
    ) -> Result<Self, DanceTrialError> {
        if device.as_u128() == 0
            || identities.len() != compiled.cues().len()
            || maximum_gap.is_zero()
            || maximum_gap > Duration::from_millis(100)
            || identities.iter().enumerate().any(|(i, id)| {
                id.execution.as_u128() == 0
                    || id.episode.as_u128() == 0
                    || identities[..i]
                        .iter()
                        .any(|old| old.execution == id.execution || old.episode == id.episode)
            })
        {
            return Err(DanceTrialError::Scope);
        }
        Ok(Self {
            receipts: Vec::with_capacity(identities.len()),
            hold_samples: Vec::with_capacity(MAX_HOLD_SAMPLES),
            compiled,
            device,
            identities: identities.into(),
            current: 0,
            arrival: None,
            last_sample: None,
            maximum_gap,
            failed: false,
            stage,
        })
    }
    /// Accepts exactly the next original, successful, on-time segment receipt.
    ///
    /// # Errors
    /// Scope, target, time, stationary outcome or order failures poison the trial;
    /// a later correct receipt cannot erase the failed attempt.
    pub fn arrive(&mut self, receipt: MotionExecutionReceipt) -> Result<(), DanceTrialError> {
        let result = self.check_arrival(&receipt);
        if let Err(error) = result {
            self.failed = true;
            return Err(error);
        }
        self.arrival = Some(receipt.observation().observed_at());
        self.receipts.push(receipt);
        Ok(())
    }
    fn check_arrival(&self, receipt: &MotionExecutionReceipt) -> Result<(), DanceTrialError> {
        self.require_open()?;
        if self.arrival.is_some() {
            return Err(DanceTrialError::Order);
        }
        let cue = self.compiled.cues()[self.current];
        let MotionIntent::MoveTo { target } = cue.intent() else {
            return Err(DanceTrialError::Scope);
        };
        let action = receipt.action_evidence();
        if action.subject().execution_id() != self.identities[self.current].execution
            || action.subject().principal_id()
                != self.compiled.candidate().scope().task().principal()
            || action.scope().device_id() != self.device
            || receipt.observation().device_id() != self.device
            || receipt.verification().target() != target
        {
            return Err(DanceTrialError::Scope);
        }
        self.live(receipt.recorded_at())?;
        let at = receipt.observation().observed_at();
        let earliest_start = if self.current == 0 {
            self.compiled.compiled_at()
        } else {
            self.compiled.cues()[self.current - 1].release_at()
        };
        action
            .used_at()
            .checked_duration_since(earliest_start)
            .map_err(|_| DanceTrialError::Time)?;
        at.checked_duration_since(self.compiled.compiled_at())
            .map_err(|_| DanceTrialError::Time)?;
        if receipt.conclusion() != VerificationConclusion::Verified
            || receipt.verification().observed() != receipt.observation().pose()
            || receipt.verification().position_error_meters() > 0.01
            || receipt.verification().heading_error_radians() > 0.01
            || !receipt.observation().velocity().is_stationary()
            || receipt.observation().velocity().frame()
                != self.compiled.origin().state().velocity().frame()
        {
            return Err(DanceTrialError::Outcome);
        }
        if at.checked_duration_since(cue.arrive_by()).is_ok() && at != cue.arrive_by() {
            return Err(DanceTrialError::LateArrival);
        }
        // A foreign clock must not masquerade as an early arrival.
        cue.arrive_by()
            .checked_duration_since(at)
            .map_err(|_| DanceTrialError::Time)?;
        Ok(())
    }
    /// Samples the stationary hold; advances only after the original release time.
    ///
    /// # Errors
    /// Rejects stale/retimestamped feedback, discontinuous sampling, regression,
    /// drift or motion. Failed trials stay closed. Sampling is evidence about
    /// these instants, not a claim of continuous collision/dynamics validation.
    pub fn observe_hold(
        &mut self,
        snapshot: &StateSnapshot<MotionObservation>,
        at: Timestamp,
    ) -> Result<bool, DanceTrialError> {
        let result = self.check_hold(snapshot, at);
        match result {
            Err(error) => {
                self.failed = true;
                Err(error)
            }
            Ok(released) => {
                self.last_sample = Some(snapshot.clone());
                self.hold_samples.push(snapshot.clone());
                if released {
                    self.current += 1;
                    self.arrival = None;
                }
                Ok(released)
            }
        }
    }
    fn check_hold(
        &self,
        snapshot: &StateSnapshot<MotionObservation>,
        at: Timestamp,
    ) -> Result<bool, DanceTrialError> {
        self.require_open()?;
        if self.hold_samples.len() == MAX_HOLD_SAMPLES {
            return Err(DanceTrialError::SampleCapacity);
        }
        let arrival = self.arrival.ok_or(DanceTrialError::Order)?;
        self.live(at)?;
        snapshot
            .require_fresh_at(at)
            .map_err(|_| DanceTrialError::Feedback)?;
        let observed = snapshot.state();
        if at
            .checked_duration_since(observed.observed_at())
            .map_err(|_| DanceTrialError::Time)?
            > self.maximum_gap
        {
            return Err(DanceTrialError::Feedback);
        }
        if snapshot.observed_at() != observed.observed_at()
            || observed.device_id() != self.device
            || snapshot.source().as_u128() == 0
            || snapshot.version().get() == 0
        {
            return Err(DanceTrialError::Scope);
        }
        let previous = self
            .last_sample
            .as_ref()
            .filter(|sample| sample.observed_at().checked_duration_since(arrival).is_ok());
        let previous_time = previous.map_or(arrival, StateSnapshot::observed_at);
        let gap = observed
            .observed_at()
            .checked_duration_since(previous_time)
            .map_err(|_| DanceTrialError::Time)?;
        if gap > self.maximum_gap {
            return Err(DanceTrialError::SampleGap);
        }
        if let Some(previous) = self.last_sample.as_ref() {
            if snapshot.source() != previous.source()
                || snapshot.version().get() <= previous.version().get()
                || observed
                    .observed_at()
                    .checked_duration_since(previous.observed_at())
                    .map_err(|_| DanceTrialError::Time)?
                    .is_zero()
            {
                return Err(DanceTrialError::Feedback);
            }
        }
        let receipt = &self.receipts[self.current];
        let target = receipt.verification().target();
        let pose = observed.pose();
        let heading_error = (pose.heading_radians() - target.heading_radians()
            + std::f64::consts::PI)
            .rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        if pose.frame() != target.frame()
            || !observed.velocity().is_stationary()
            || observed.velocity().frame() != receipt.observation().velocity().frame()
            || (pose.x_meters() - target.x_meters()).hypot(pose.y_meters() - target.y_meters())
                > 0.01
            || heading_error.abs() > 0.01
        {
            return Err(DanceTrialError::Outcome);
        }
        Ok(observed
            .observed_at()
            .checked_duration_since(self.compiled.cues()[self.current].release_at())
            .is_ok())
    }
    fn live(&self, at: Timestamp) -> Result<(), DanceTrialError> {
        self.compiled
            .candidate()
            .scope()
            .task()
            .require_live_at(at)
            .map_err(|_| DanceTrialError::Time)
    }
    fn require_open(&self) -> Result<(), DanceTrialError> {
        if self.failed || self.current == self.identities.len() {
            Err(DanceTrialError::Closed)
        } else {
            Ok(())
        }
    }
    /// Returns complete sampled timing evidence only after all original cues.
    ///
    /// # Errors
    /// Partial/failed trials yield no report; this never publishes a skill.
    pub fn finish(self) -> Result<DanceTrialReport, DanceTrialError> {
        if self.failed || self.current != self.identities.len() {
            return Err(DanceTrialError::Closed);
        }
        let final_feedback = self.last_sample.ok_or(DanceTrialError::Feedback)?;
        Ok(DanceTrialReport {
            compiled: self.compiled,
            device: self.device,
            identities: self.identities,
            receipts: self.receipts.into_boxed_slice(),
            hold_samples: self.hold_samples.into_boxed_slice(),
            final_feedback,
            stage: self.stage,
        })
    }
}
/// Bounded original evidence; no success constructor or execution permission.
#[derive(Debug)]
pub struct DanceTrialReport {
    compiled: CompiledDance,
    device: DeviceId,
    identities: Box<[DanceTrialCueIdentity]>,
    receipts: Box<[MotionExecutionReceipt]>,
    hold_samples: Box<[StateSnapshot<MotionObservation>]>,
    final_feedback: StateSnapshot<MotionObservation>,
    stage: DanceEvidenceStage,
}
impl DanceTrialReport {
    /// Returns the explicit outcome phase; only Formal can support task completion.
    #[must_use]
    pub const fn stage(&self) -> DanceEvidenceStage {
        self.stage
    }
    /// Borrows the unchanged candidate and formal origin, including its source.
    #[must_use]
    pub const fn compiled(&self) -> &CompiledDance {
        &self.compiled
    }
    /// Returns the independent trial device, never a handle.
    #[must_use]
    pub const fn device(&self) -> DeviceId {
        self.device
    }
    /// Borrows original execution/episode reservations in cue order.
    #[must_use]
    pub fn identities(&self) -> &[DanceTrialCueIdentity] {
        &self.identities
    }
    /// Borrows actual successful arrival receipts, not textual model summaries.
    #[must_use]
    pub fn receipts(&self) -> &[MotionExecutionReceipt] {
        &self.receipts
    }
    /// Borrows all bounded stationary-hold samples with their original lineage.
    #[must_use]
    pub fn hold_samples(&self) -> &[StateSnapshot<MotionObservation>] {
        &self.hold_samples
    }
    /// Borrows the final sampled stationary hold with unchanged provenance.
    #[must_use]
    pub const fn final_feedback(&self) -> &StateSnapshot<MotionObservation> {
        &self.final_feedback
    }
}
/// Trial rejection; no failed condition can be replaced within an evaluator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DanceTrialError {
    /// Device, candidate, segment or feedback identities do not match.
    Scope,
    /// Receipt/hold order is invalid.
    Order,
    /// One arrival exceeded its original deadline.
    LateArrival,
    /// Verified arrival or stationary hold failed.
    Outcome,
    /// Feedback freshness, source or version failed.
    Feedback,
    /// A hold is insufficiently sampled.
    SampleGap,
    /// Fixed hold evidence storage was exhausted; evidence is never overwritten.
    SampleCapacity,
    /// Original clocks, chronology or task expiry failed.
    Time,
    /// Evaluation is complete, incomplete at finish, or previously failed.
    Closed,
}
impl fmt::Display for DanceTrialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "dance trial rejected: {self:?}")
    }
}
impl Error for DanceTrialError {}
