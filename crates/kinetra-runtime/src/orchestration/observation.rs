//! Actual-time acquisition and retained completion for the existing motion owner.

use kinetra_core::{MotionDevice, Timestamp};

use super::{
    MotionExecutionError, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionObservationProgress, MotionStepOutcome, MotionTimingRelation, PendingObservationAttempt,
    check_time,
};

impl MotionExecutionOrchestrator {
    /// Acquires one device observation, then samples its actual recording time.
    ///
    /// `now` must be a nonblocking monotonic source in the execution clock domain.
    /// It is sampled before and after the bounded synchronous device read. The
    /// device observation keeps its own original timestamp: this is not a clock
    /// conversion or a new freshness timestamp for old sensor state.
    ///
    /// If the completion clock is incoherent, the acquired success/failure is
    /// retained with its dispatch. Use [`Self::finish_observation_observed`] to
    /// finalize it without repeating the device call. A stronger fallback can
    /// replace that dispatch and supersede its unfinished observation.
    ///
    /// # Errors
    /// Rejects an illegal phase, pending completion, foreign/regressed clock,
    /// or recorder failure. A coherent device failure becomes a terminal receipt.
    pub fn observe_observed<D: MotionDevice>(
        &mut self,
        device: &D,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        let boundary = self.pending_dispatch()?.acknowledgement.acknowledged_at();
        self.observe_observed_after(device, boundary, &mut now)
    }

    /// Actual acquisition start retained while completion awaits a coherent clock.
    ///
    /// This is not a recorded physical outcome, heartbeat, or proof that the
    /// device is safe. The cached read may have failed. It belongs only to the
    /// current pending dispatch and cannot be used after fallback replaces it.
    #[must_use]
    pub fn pending_observation_started_at(&self) -> Option<Timestamp> {
        self.pending_dispatch?
            .observation_attempt
            .map(|attempt| attempt.started_at)
    }

    /// Records the retained observation attempt at a fresh actual clock sample.
    ///
    /// No device is called. Recovery changes only local recording time, not the
    /// source observation timestamp or the original read's success/failure.
    ///
    /// # Errors
    /// Rejects missing completion, illegal phase, foreign/regressed time, or
    /// recording failure. Clock rejection preserves the pending attempt.
    pub fn finish_observation_observed(
        &mut self,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        let boundary = self
            .pending_observation_started_at()
            .ok_or(MotionExecutionError::NoObservationCompletionPending)?;
        self.finish_observation_observed_after(boundary, &mut now)
    }

    pub(super) fn observe_observed_after<D: MotionDevice>(
        &mut self,
        device: &D,
        boundary: Timestamp,
        now: &mut dyn FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::AwaitingObservation)?;
        let mut pending = self.pending_dispatch()?;
        if pending.observation_attempt.is_some() {
            return Err(MotionExecutionError::ObservationCompletionPending);
        }
        let started_at = now();
        self.validate_observation_boundary(started_at, boundary)?;
        check_time(
            started_at,
            pending.acknowledgement.acknowledged_at(),
            MotionTimingRelation::ObservationRecordAfterAcknowledgement,
        )?;
        let result = device.observe().map_err(|_| ());
        pending.observation_attempt = Some(PendingObservationAttempt { started_at, result });
        self.pending_dispatch = Some(pending);
        self.finish_observation_observed_after(started_at, now)
    }

    pub(super) fn finish_observation_observed_after(
        &mut self,
        boundary: Timestamp,
        now: &mut dyn FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::AwaitingObservation)?;
        let attempt = self
            .pending_dispatch()?
            .observation_attempt
            .ok_or(MotionExecutionError::NoObservationCompletionPending)?;
        let recorded_at = now();
        check_time(
            recorded_at,
            attempt.started_at,
            MotionTimingRelation::ObservationRecordAfterStart,
        )?;
        self.validate_observation_boundary(recorded_at, boundary)?;
        self.record_device_observation(attempt.result, recorded_at)
    }

    fn validate_observation_boundary(
        &self,
        at: Timestamp,
        boundary: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        check_time(
            at,
            boundary,
            MotionTimingRelation::ObservationStartAfterLocalBoundary,
        )?;
        if let Some(previous) = self.latest_recorded_at() {
            check_time(at, previous, MotionTimingRelation::EventAfterPrevious)?;
        }
        Ok(())
    }
}
