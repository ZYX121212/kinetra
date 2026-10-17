//! One bounded actuator transition. No model, IO, sleep or startup allocation.
use super::{AutonomousSim, MAX_CYCLES, OwnerError};
use kinetra_core::{ActionId, CancellationReason, Timestamp};
use kinetra_runtime::{
    MotionCancellationRequest, MotionCycleTiming, MotionExecutionPhase, MotionFallbackTiming,
    MotionPolicyDeadline, MotionVerificationTiming, WorldMotionProjection,
};

impl AutonomousSim {
    pub(super) fn tick(&mut self, at: Timestamp) -> Result<bool, OwnerError> {
        let active = self.active.ok_or(OwnerError::Scope)?;
        // Never bypass the original task boundary. Existing device permit checks
        // still apply; a late tick cannot synthesize a new emergency permission.
        if at.as_nanos() >= self.task.declaration().identity().deadline().as_nanos() {
            self.task.observe_time(at).map_err(OwnerError::Task)?;
        }
        let snapshot = self.snapshot(at)?;
        let current = WorldMotionProjection::from_catalog(&self.catalog, active.entity);
        let action =
            ActionId::from_u128(self.step_id(active.slot, 6000 + u128::from(active.cycles) * 2));
        let fallback = ActionId::from_u128(action.as_u128() + 1);
        let execution = &mut self.steps[active.slot];
        match execution.phase() {
            MotionExecutionPhase::Active => {
                if active.cycles == MAX_CYCLES {
                    execution
                        .cancel(
                            MotionCancellationRequest::new(
                                CancellationReason::Shutdown,
                                at,
                                fallback,
                                MotionFallbackTiming::new(at, at, at, at)
                                    .map_err(OwnerError::Timing)?,
                            ),
                            &snapshot,
                            &mut self.device,
                        )
                        .map_err(OwnerError::Runtime)?;
                } else {
                    execution
                        .dispatch(
                            action,
                            fallback,
                            &snapshot,
                            MotionPolicyDeadline::new(active.deadline),
                            MotionCycleTiming::new(at, at, at, at).map_err(OwnerError::Timing)?,
                            current,
                            &mut self.device,
                        )
                        .map_err(OwnerError::Runtime)?;
                    if let Some(active) = self.active.as_mut() {
                        active.cycles += 1;
                    }
                }
            }
            MotionExecutionPhase::AwaitingObservation => {
                execution
                    .observe(&self.device, at)
                    .map_err(OwnerError::Runtime)?;
            }
            MotionExecutionPhase::AwaitingVerification => {
                execution
                    .verify(
                        current,
                        MotionVerificationTiming::new(at, at).map_err(OwnerError::Timing)?,
                        fallback,
                        &snapshot,
                        MotionFallbackTiming::new(at, at, at, at).map_err(OwnerError::Timing)?,
                        &mut self.device,
                    )
                    .map_err(OwnerError::Runtime)?;
            }
            MotionExecutionPhase::Completed | MotionExecutionPhase::Terminal => return Ok(true),
            _ => return Err(OwnerError::Scope),
        }
        Ok(matches!(
            execution.phase(),
            MotionExecutionPhase::Completed | MotionExecutionPhase::Terminal
        ))
    }
    pub(super) fn cancel(&mut self, at: Timestamp) -> Result<(), OwnerError> {
        // The original task control request closes new work independently of query quota.
        self.task
            .stop(CancellationReason::CallerRequested, at)
            .map_err(OwnerError::Task)?;
        if let Some(active) = self.active {
            let snapshot = self.snapshot(at)?;
            let action = ActionId::from_u128(self.step_id(active.slot, 9000));
            self.steps[active.slot]
                .cancel(
                    MotionCancellationRequest::new(
                        CancellationReason::CallerRequested,
                        at,
                        action,
                        MotionFallbackTiming::new(at, at, at, at).map_err(OwnerError::Timing)?,
                    ),
                    &snapshot,
                    &mut self.device,
                )
                .map_err(OwnerError::Runtime)?;
        }
        Ok(())
    }
}
