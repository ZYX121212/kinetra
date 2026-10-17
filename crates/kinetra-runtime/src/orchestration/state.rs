use kinetra_core::{
    EventId, ExecutionFailureReason, ExecutionId, ExecutionStage, ExecutionTerminalReceipt,
    ExecutionTermination, IntentId, Timestamp,
};

use super::{
    ActiveMotionExecution, MotionExecutionError, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionTimingRelation, PendingDispatch, PendingVerification, check_time,
};

impl MotionExecutionOrchestrator {
    pub(super) const fn latest_recorded_at(&self) -> Option<Timestamp> {
        self.last_recorded_at
    }

    pub(super) fn fail(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        stage: ExecutionStage,
        reason: ExecutionFailureReason,
        occurred_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, MotionExecutionError> {
        self.terminate(
            execution_id,
            intent_id,
            ExecutionTermination::Failed {
                stage,
                reason,
                occurred_at,
            },
        )
    }

    pub(super) fn fail_at(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        stage: ExecutionStage,
        reason: ExecutionFailureReason,
        occurred_at: Timestamp,
        recorded_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, MotionExecutionError> {
        self.terminate_at(
            execution_id,
            intent_id,
            ExecutionTermination::Failed {
                stage,
                reason,
                occurred_at,
            },
            recorded_at,
        )
    }

    pub(super) fn terminate(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        termination: ExecutionTermination,
    ) -> Result<ExecutionTerminalReceipt, MotionExecutionError> {
        self.terminate_at(
            execution_id,
            intent_id,
            termination,
            termination.occurred_at(),
        )
    }

    pub(super) fn terminate_at(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        termination: ExecutionTermination,
        recorded_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, MotionExecutionError> {
        self.validate_local_recording_time(recorded_at)?;
        let receipt =
            ExecutionTerminalReceipt::new(execution_id, intent_id, termination, recorded_at)
                .map_err(MotionExecutionError::TerminalReceipt)?;
        self.active = None;
        self.pending_dispatch = None;
        self.pending_model_input = None;
        self.pending_verification = None;
        self.phase = MotionExecutionPhase::Terminal;
        self.terminal_receipt = Some(receipt);
        self.record(
            execution_id,
            receipt.recorded_at(),
            &kinetra_core::ExecutionEventPayload::Terminal { receipt },
        )?;
        Ok(receipt)
    }

    pub(super) fn record(
        &mut self,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
        payload: &kinetra_core::ExecutionEventPayload,
    ) -> Result<(), MotionExecutionError> {
        if self.event_ids_exhausted {
            self.halt_for_recording_failure();
            return Err(MotionExecutionError::EventIdExhausted);
        }
        self.validate_local_recording_time(recorded_at)?;
        if self.world.is_some()
            && (self.recorder.loss().is_some() || self.recorder.len() == self.recorder.capacity())
        {
            let error = if self.recorder.loss().is_some() {
                crate::RecorderError::ExistingLoss
            } else {
                crate::RecorderError::InsufficientCapacity
            };
            self.halt_for_recording_failure();
            return Err(MotionExecutionError::Recording(error));
        }
        if let Err(error) = self.recorder.record(
            EventId::from_u128(self.next_event_id),
            execution_id,
            recorded_at,
            *payload,
        ) {
            self.halt_for_recording_failure();
            return Err(MotionExecutionError::Recording(error));
        }
        self.last_recorded_at = Some(recorded_at);
        match self.next_event_id.checked_add(1) {
            Some(next) => self.next_event_id = next,
            None => self.event_ids_exhausted = true,
        }
        Ok(())
    }

    pub(super) fn validate_local_recording_time(
        &self,
        at: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        if let Some(previous) = self.last_recorded_at {
            check_time(at, previous, MotionTimingRelation::EventAfterPrevious)?;
        }
        if let Some(started_at) = self.pending_observation_started_at() {
            check_time(
                at,
                started_at,
                MotionTimingRelation::EventAfterObservationStart,
            )?;
        }
        Ok(())
    }

    fn halt_for_recording_failure(&mut self) {
        self.active = None;
        self.pending_dispatch = None;
        self.pending_model_input = None;
        self.pending_verification = None;
        self.phase = MotionExecutionPhase::RecordingFailed;
    }

    pub(super) fn require_phase(
        &self,
        expected: MotionExecutionPhase,
    ) -> Result<(), MotionExecutionError> {
        if self.phase == expected {
            Ok(())
        } else {
            Err(MotionExecutionError::InvalidPhase {
                expected,
                actual: self.phase,
            })
        }
    }

    pub(super) fn require_fallback_capable_phase(&self) -> Result<(), MotionExecutionError> {
        if matches!(
            self.phase,
            MotionExecutionPhase::Active
                | MotionExecutionPhase::AwaitingObservation
                | MotionExecutionPhase::AwaitingVerification
        ) {
            Ok(())
        } else {
            Err(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::Active,
                actual: self.phase,
            })
        }
    }

    pub(super) fn active(&self) -> Result<&ActiveMotionExecution, MotionExecutionError> {
        self.active
            .as_ref()
            .ok_or(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::Active,
                actual: self.phase,
            })
    }

    pub(super) fn active_mut(
        &mut self,
    ) -> Result<&mut ActiveMotionExecution, MotionExecutionError> {
        self.active
            .as_mut()
            .ok_or(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::Active,
                actual: self.phase,
            })
    }

    pub(super) fn pending_dispatch(&self) -> Result<PendingDispatch, MotionExecutionError> {
        self.pending_dispatch
            .ok_or(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::AwaitingObservation,
                actual: self.phase,
            })
    }

    pub(super) fn pending_verification(&self) -> Result<PendingVerification, MotionExecutionError> {
        self.pending_verification
            .ok_or(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::AwaitingVerification,
                actual: self.phase,
            })
    }

    pub(super) fn subject(&self) -> Result<kinetra_core::PermitSubject, MotionExecutionError> {
        if let Some(active) = &self.active {
            return Ok(active.permit.subject());
        }
        if let Some(pending) = self.pending_dispatch {
            return Ok(pending.action_evidence.subject());
        }
        if let Some(pending) = self.pending_verification {
            return Ok(pending.action_evidence.subject());
        }
        Err(MotionExecutionError::InvalidPhase {
            expected: MotionExecutionPhase::Active,
            actual: self.phase,
        })
    }
}
