//! Per-call clock sampling within the existing trusted dispatch state machine.

use super::{
    ActionId, DeviceDispatchAck, ExecutionFailureReason, ExecutionStage, ExecutionTerminalReceipt,
    ModelDescriptor, MotionCycleTiming, MotionDevice, MotionExecutionError,
    MotionExecutionOrchestrator, MotionExecutionPhase, MotionModelReceipt, MotionPolicyDeadline,
    MotionStepOutcome, MotionTimingError, PlanarPose, StateSnapshot, Timestamp,
};

pub(super) enum CycleClock<'a> {
    Fixed,
    Observed(&'a mut dyn FnMut() -> Timestamp),
}

impl CycleClock<'_> {
    pub(super) const fn is_observed(&self) -> bool {
        matches!(self, Self::Observed(_))
    }
}

#[derive(Clone, Copy)]
pub(super) enum CycleStage {
    Policy,
    CommandSafety,
    Permit,
}

impl CycleStage {
    const fn execution_stage(self) -> ExecutionStage {
        match self {
            Self::Policy => ExecutionStage::Policy,
            Self::CommandSafety => ExecutionStage::CommandSafety,
            Self::Permit => ExecutionStage::Permit,
        }
    }
}

impl MotionExecutionOrchestrator {
    /// Dispatches a rule action using observed decision-stage entry times.
    ///
    /// `now` must be bounded and nonblocking in the execution/watchdog clock
    /// domain. The runtime samples before policy evaluation, command safety and
    /// permit use, after recording preceding stage evidence. The latter two
    /// boundaries recheck the session and policy deadline. A controlled-stop
    /// fallback samples its own safety/use times. HAL dispatch retains the
    /// adapter's separate dispatch-boundary clock and expiry check.
    ///
    /// These are decision-entry timestamps, not claimed computation completion
    /// times. No future timestamp or source-clock conversion is inferred.
    /// This does not make a blocking policy, callback or device real-time safe.
    ///
    /// # Errors
    /// Returns ordinary phase/recording/contract errors. Clock faults terminate
    /// at the last recorded causal boundary without dispatching. Mixed execution
    /// and watchdog domains require an external integration and are rejected.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_observed<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        not_before: Timestamp,
        device: &mut D,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_observed_dispatch_domain(not_before)?;
        self.dispatch_timed(
            action_id,
            fallback_action_id,
            snapshot,
            policy_deadline,
            uniform_timing(not_before)?,
            device,
            &mut CycleClock::Observed(&mut now),
        )
    }

    /// Selects an already available model receipt using observed decision times.
    ///
    /// Shares all timing, fallback and error semantics of [`Self::dispatch_observed`]
    /// and all model/request/state checks of [`Self::dispatch_model`]. It never
    /// invokes a backend or waits for a result. Receipt occurrence times remain
    /// unchanged; collection and policy selection use the policy clock sample.
    ///
    /// # Errors
    /// Returns the observed dispatch and model-selection contract errors.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_model_observed<D: MotionDevice>(
        &mut self,
        descriptor: ModelDescriptor,
        receipt: &MotionModelReceipt,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        not_before: Timestamp,
        device: &mut D,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_observed_dispatch_domain(not_before)?;
        self.dispatch_model_timed(
            &descriptor,
            receipt,
            action_id,
            fallback_action_id,
            snapshot,
            policy_deadline,
            uniform_timing(not_before)?,
            device,
            &mut CycleClock::Observed(&mut now),
        )
    }

    fn require_observed_dispatch_domain(
        &self,
        boundary: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Active)?;
        if self.active()?.lease.heartbeat_at().domain() != boundary.domain() {
            return Err(MotionExecutionError::ExternalWatchdogCheckRequired);
        }
        Ok(())
    }

    pub(super) fn sample_cycle_stage(
        &mut self,
        timing: &mut MotionCycleTiming,
        clock: &mut CycleClock<'_>,
        stage: CycleStage,
        reason: ExecutionFailureReason,
    ) -> Result<Option<ExecutionTerminalReceipt>, MotionExecutionError> {
        let CycleClock::Observed(now) = clock else {
            return Ok(None);
        };
        let at = now();
        let boundary = match stage {
            CycleStage::Policy => timing.policy_produced_at(),
            CycleStage::CommandSafety => timing.command_evaluated_at(),
            CycleStage::Permit => timing.permit_used_at(),
        };
        if at.checked_duration_since(boundary).is_err()
            || self.validate_local_recording_time(at).is_err()
        {
            let subject = self.active()?.permit.subject();
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    stage.execution_stage(),
                    reason,
                    self.latest_recorded_at().unwrap_or(boundary),
                )
                .map(Some);
        }
        *timing = match stage {
            CycleStage::Policy => uniform_timing(at)?,
            CycleStage::CommandSafety => {
                MotionCycleTiming::new(timing.policy_produced_at(), at, at, at)?
            }
            CycleStage::Permit => MotionCycleTiming::new(
                timing.policy_produced_at(),
                timing.command_evaluated_at(),
                at,
                at,
            )?,
        };
        Ok(None)
    }

    pub(super) fn guard_observed_boundary<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        deadline: MotionPolicyDeadline,
        at: Timestamp,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<Option<MotionStepOutcome<DeviceDispatchAck>>, MotionExecutionError> {
        if clock.is_observed() {
            self.guard_cycle_triggers(
                action_id,
                snapshot,
                deadline,
                uniform_timing(at)?,
                device,
                clock,
            )
        } else {
            Ok(None)
        }
    }
}

fn uniform_timing(at: Timestamp) -> Result<MotionCycleTiming, MotionTimingError> {
    MotionCycleTiming::new(at, at, at, at)
}
