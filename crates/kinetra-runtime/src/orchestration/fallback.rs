use kinetra_core::{
    ActionId, CancellationDisposition, CancellationReason, CommandBlocked, DeviceDispatchAck,
    EmergencyStopLatch, ExecutionFailureReason, ExecutionStage, ExecutionTermination,
    FallbackTrigger, MotionAction, MotionDevice, OrphanBehavior, PermitSubject, PermittedAction,
    SafetyEvaluation, SafetyFinding, SafetyReason, SessionId, StateSnapshot, Timestamp,
};

use super::{
    CycleClock, CycleStage, MotionCancellationRequest, MotionCancellationStatus, MotionCycleTiming,
    MotionDeadlineTrigger, MotionExecutionError, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionFallbackTiming, MotionPolicyDeadline, MotionStepOutcome, MotionTimingRelation,
    PendingCompletion, PendingDispatch, PlanarPose, WatchdogStatus, acknowledgement_matches,
    check_time,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancellationPath {
    ControlledStop,
    AdoptedStop(ActionId),
    AlreadyStopping,
}

impl MotionExecutionOrchestrator {
    pub(super) fn guard_permit_stop_reserve<D: MotionDevice>(
        &mut self,
        approved: &kinetra_core::SafetyApprovedAction<MotionAction>,
        physical_fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionCycleTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<Option<MotionStepOutcome<DeviceDispatchAck>>, MotionExecutionError> {
        if (self.world.is_some() || !matches!(approved.action(), MotionAction::Stop))
            && self.active()?.permit.remaining_uses() <= 1
        {
            let fallback_timing = MotionFallbackTiming::new(
                timing.permit_used_at(),
                timing.permit_used_at(),
                timing.permit_used_at(),
                timing.dispatched_at(),
            )?;
            return self
                .execute_fallback_timed(
                    physical_fallback_action_id,
                    FallbackTrigger::PermitReserve,
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Permit,
                        reason: ExecutionFailureReason::PermitInvalid,
                        occurred_at: timing.permit_used_at(),
                    },
                    snapshot,
                    fallback_timing,
                    device,
                    clock,
                )
                .map(Some);
        }
        Ok(None)
    }

    /// Stops an active execution before bounded evidence retention is exhausted.
    ///
    /// The degradation marker is recorded before the fallback starts, and the
    /// terminal receipt identifies a recording-stage failure rather than
    /// misclassifying transport pressure as caller cancellation.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside a fallback-capable phase, for
    /// incoherent timing, or when the marker, fallback, HAL, or terminal evidence
    /// cannot be recorded.
    pub fn trigger_recording_degraded<D: MotionDevice>(
        &mut self,
        detected_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        check_time(
            timing.started_at(),
            detected_at,
            MotionTimingRelation::FallbackStartAfterTrigger,
        )?;
        let subject = self.active()?.permit.subject();
        self.record(
            subject.execution_id(),
            detected_at,
            &kinetra_core::ExecutionEventPayload::RecordingDegraded { detected_at },
        )?;
        self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::RecordingDegraded,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Recording,
                reason: ExecutionFailureReason::RecordingDegraded,
                occurred_at: detected_at,
            },
            snapshot,
            timing,
            device,
        )
    }

    /// Cancels execution without abandoning possible physical motion.
    ///
    /// Active execution always dispatches controlled stop because the absence
    /// of a command from this execution does not prove the device is physically
    /// stationary. An already dispatched ordinary stop is adopted and verified
    /// without another permit use. An existing fallback remains authoritative
    /// while the secondary cancellation request is recorded.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside an active execution, for
    /// incoherent cancellation/fallback timing, or when local evidence or HAL
    /// orchestration fails.
    pub fn cancel<D: MotionDevice>(
        &mut self,
        request: MotionCancellationRequest,
        snapshot: &StateSnapshot<PlanarPose>,
        device: &mut D,
    ) -> Result<MotionStepOutcome<MotionCancellationStatus>, MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        let path = self.cancellation_path()?;
        if path == CancellationPath::ControlledStop {
            check_time(
                request.fallback_timing().started_at(),
                request.occurred_at(),
                MotionTimingRelation::FallbackStartAfterTrigger,
            )?;
        }
        let disposition = match path {
            CancellationPath::ControlledStop => CancellationDisposition::ControlledStop,
            CancellationPath::AdoptedStop(action_id) => {
                CancellationDisposition::AdoptedStop { action_id }
            }
            CancellationPath::AlreadyStopping => CancellationDisposition::AlreadyStopping,
        };
        let subject = self.subject()?;
        self.record(
            subject.execution_id(),
            request.occurred_at(),
            &kinetra_core::ExecutionEventPayload::CancellationRequested {
                reason: request.reason(),
                disposition,
                requested_at: request.occurred_at(),
            },
        )?;
        let termination = ExecutionTermination::Cancelled {
            reason: request.reason(),
            occurred_at: request.occurred_at(),
        };
        match path {
            CancellationPath::ControlledStop => {
                let outcome = self.execute_fallback(
                    request.fallback_action_id(),
                    FallbackTrigger::Cancellation,
                    termination,
                    snapshot,
                    request.fallback_timing(),
                    device,
                )?;
                Ok(match outcome {
                    MotionStepOutcome::Advanced(acknowledgement) => MotionStepOutcome::Advanced(
                        MotionCancellationStatus::FallbackDispatched(acknowledgement),
                    ),
                    MotionStepOutcome::Terminated(receipt) => {
                        MotionStepOutcome::Terminated(receipt)
                    }
                })
            }
            CancellationPath::AdoptedStop(action_id) => {
                self.adopt_stop_for_cancellation(termination)?;
                Ok(MotionStepOutcome::Advanced(
                    MotionCancellationStatus::ExistingStopAdopted { action_id },
                ))
            }
            CancellationPath::AlreadyStopping => Ok(MotionStepOutcome::Advanced(
                MotionCancellationStatus::AlreadyStopping,
            )),
        }
    }

    fn cancellation_path(&self) -> Result<CancellationPath, MotionExecutionError> {
        match self.phase() {
            MotionExecutionPhase::Active => Ok(CancellationPath::ControlledStop),
            MotionExecutionPhase::AwaitingObservation => {
                let pending = self.pending_dispatch()?;
                Ok(cancellation_path_for_pending(
                    pending.completion,
                    pending.action_evidence.action_id(),
                ))
            }
            MotionExecutionPhase::AwaitingVerification => {
                let pending = self.pending_verification()?;
                Ok(cancellation_path_for_pending(
                    pending.completion,
                    pending.action_evidence.action_id(),
                ))
            }
            phase => Err(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::Active,
                actual: phase,
            }),
        }
    }

    fn adopt_stop_for_cancellation(
        &mut self,
        termination: ExecutionTermination,
    ) -> Result<(), MotionExecutionError> {
        match self.phase() {
            MotionExecutionPhase::AwaitingObservation => {
                let pending =
                    self.pending_dispatch
                        .as_mut()
                        .ok_or(MotionExecutionError::InvalidPhase {
                            expected: MotionExecutionPhase::AwaitingObservation,
                            actual: self.phase,
                        })?;
                pending.completion = PendingCompletion::Fallback(termination);
                Ok(())
            }
            MotionExecutionPhase::AwaitingVerification => {
                let pending = self.pending_verification.as_mut().ok_or(
                    MotionExecutionError::InvalidPhase {
                        expected: MotionExecutionPhase::AwaitingVerification,
                        actual: self.phase,
                    },
                )?;
                pending.completion = PendingCompletion::Fallback(termination);
                Ok(())
            }
            phase => Err(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::AwaitingObservation,
                actual: phase,
            }),
        }
    }

    pub(super) fn guard_cycle_triggers<D: MotionDevice>(
        &mut self,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        timing: MotionCycleTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<Option<MotionStepOutcome<DeviceDispatchAck>>, MotionExecutionError> {
        let (lease, subject, validity) = {
            let active = self.active()?;
            (
                active.lease,
                active.permit.subject(),
                active.permit.validity(),
            )
        };
        check_time(
            timing.policy_produced_at(),
            validity.issued_at(),
            MotionTimingRelation::PolicyAfterPermit,
        )?;
        policy_deadline.validate_for(validity)?;
        if lease.heartbeat_at().domain() != timing.policy_produced_at().domain() {
            if self.active()?.external_watchdog_clearance != Some(timing.policy_produced_at()) {
                return Err(MotionExecutionError::ExternalWatchdogCheckRequired);
            }
            self.active_mut()?.external_watchdog_clearance = None;
        } else if lease.is_expired_at(timing.policy_produced_at())? {
            self.record(
                subject.execution_id(),
                timing.policy_produced_at(),
                &kinetra_core::ExecutionEventPayload::WatchdogExpired {
                    session_id: lease.session_id(),
                    valid_until: lease.valid_until(),
                    detected_at: timing.policy_produced_at(),
                    handled_at: timing.policy_produced_at(),
                },
            )?;
            let outcome = self.execute_fallback_timed(
                fallback_action_id,
                FallbackTrigger::WatchdogExpired,
                ExecutionTermination::Cancelled {
                    reason: CancellationReason::SessionEnded,
                    occurred_at: timing.policy_produced_at(),
                },
                snapshot,
                fallback_timing_from_cycle(timing)?,
                device,
                clock,
            )?;
            return Ok(Some(outcome));
        }
        if policy_deadline.is_missed_at(timing.policy_produced_at())? {
            let outcome = self.trigger_deadline_fallback_timed(
                MotionDeadlineTrigger::new(
                    ExecutionStage::Policy,
                    policy_deadline.deadline_at(),
                    timing.policy_produced_at(),
                ),
                fallback_action_id,
                snapshot,
                fallback_timing_from_cycle(timing)?,
                device,
                clock,
            )?;
            return Ok(Some(outcome));
        }
        Ok(None)
    }

    pub(super) fn trigger_deadline_fallback_timed<D: MotionDevice>(
        &mut self,
        trigger: MotionDeadlineTrigger,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        check_time(
            trigger.detected_at,
            trigger.deadline_at,
            MotionTimingRelation::DeadlineDetectionAfterDeadline,
        )?;
        check_time(
            timing.started_at(),
            trigger.detected_at,
            MotionTimingRelation::FallbackStartAfterTrigger,
        )?;
        let subject = self.active()?.permit.subject();
        self.record(
            subject.execution_id(),
            trigger.detected_at,
            &kinetra_core::ExecutionEventPayload::DeadlineExceeded {
                stage: trigger.stage,
                deadline_at: trigger.deadline_at,
                detected_at: trigger.detected_at,
            },
        )?;
        self.execute_fallback_timed(
            fallback_action_id,
            FallbackTrigger::DeadlineExceeded,
            ExecutionTermination::Failed {
                stage: trigger.stage,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: trigger.detected_at,
            },
            snapshot,
            timing,
            device,
            clock,
        )
    }

    pub(super) fn terminate_fallback_recovery_deadline(
        &mut self,
        deadline_at: Timestamp,
        detected_at: Timestamp,
    ) -> Result<kinetra_core::ExecutionTerminalReceipt, MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        if !self.fallback_active() {
            return Err(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::AwaitingObservation,
                actual: self.phase(),
            });
        }
        check_time(
            detected_at,
            deadline_at,
            MotionTimingRelation::DeadlineDetectionAfterDeadline,
        )?;
        let subject = self.subject()?;
        self.record(
            subject.execution_id(),
            detected_at,
            &kinetra_core::ExecutionEventPayload::DeadlineExceeded {
                stage: ExecutionStage::Supervisor,
                deadline_at,
                detected_at,
            },
        )?;
        self.fail(
            subject.execution_id(),
            subject.intent_id(),
            ExecutionStage::Supervisor,
            ExecutionFailureReason::DeadlineExceeded,
            detected_at,
        )
    }

    /// Extends the owning session's watchdog lease before its exclusive deadline.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside the active control phase, when
    /// the heartbeat cannot extend the current lease, or when evidence cannot
    /// be recorded.
    pub fn heartbeat(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.heartbeat_observed(session_id, received_at, valid_until, received_at)
    }

    /// Extends a source-clock lease and records when it entered execution time.
    ///
    /// `received_at` and `valid_until` remain in the watchdog source clock;
    /// `applied_at` belongs to the execution event clock. No offset or total
    /// ordering between those clock domains is inferred.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside the active control phase, when
    /// the source lease cannot be extended, or when execution-time evidence
    /// cannot be recorded.
    pub fn heartbeat_observed(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
        applied_at: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        let renewed = self
            .active()?
            .lease
            .renewed(session_id, received_at, valid_until)?;
        let execution_id = self.active()?.permit.subject().execution_id();
        self.record(
            execution_id,
            applied_at,
            &kinetra_core::ExecutionEventPayload::WatchdogHeartbeat {
                session_id,
                valid_until,
                received_at,
                applied_at,
            },
        )?;
        self.active_mut()?.lease = renewed;
        Ok(())
    }

    /// Checks the local session watchdog and dispatches controlled stop on expiry.
    ///
    /// The exact exclusive lease deadline is expired. A healthy check does not
    /// consume permit authority or record a physical event.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside the active control phase, for
    /// incoherent time, invalid fallback timing, or evidence recording failure.
    pub fn check_watchdog<D: MotionDevice>(
        &mut self,
        checked_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<WatchdogStatus>, MotionExecutionError> {
        self.check_watchdog_observed(
            checked_at,
            checked_at,
            fallback_action_id,
            snapshot,
            timing,
            device,
        )
    }

    /// Checks a source-clock lease and handles expiry on the execution clock.
    ///
    /// The source `checked_at` determines the exclusive deadline result. The
    /// incomparable `handled_at` timestamp only orders evidence and physical
    /// fallback work on the execution timeline.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside the active control phase, for
    /// an incoherent source check or execution fallback timing, or when the
    /// marker, fallback, HAL, or terminal evidence cannot be recorded.
    pub fn check_watchdog_observed<D: MotionDevice>(
        &mut self,
        checked_at: Timestamp,
        handled_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<WatchdogStatus>, MotionExecutionError> {
        self.check_watchdog_timed(
            checked_at,
            handled_at,
            fallback_action_id,
            snapshot,
            timing,
            device,
            &mut CycleClock::Fixed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_watchdog_timed<D: MotionDevice>(
        &mut self,
        checked_at: Timestamp,
        handled_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<WatchdogStatus>, MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        let lease = self.active()?.lease;
        if !lease.is_expired_at(checked_at)? {
            if checked_at.domain() != handled_at.domain() {
                self.active_mut()?.external_watchdog_clearance = Some(handled_at);
            }
            return Ok(MotionStepOutcome::Advanced(WatchdogStatus::Healthy {
                valid_until: lease.valid_until(),
            }));
        }
        check_time(
            timing.started_at(),
            handled_at,
            MotionTimingRelation::FallbackStartAfterTrigger,
        )?;
        let subject = self.active()?.permit.subject();
        self.record(
            subject.execution_id(),
            handled_at,
            &kinetra_core::ExecutionEventPayload::WatchdogExpired {
                session_id: lease.session_id(),
                valid_until: lease.valid_until(),
                detected_at: checked_at,
                handled_at,
            },
        )?;
        let outcome = self.execute_fallback_timed(
            fallback_action_id,
            FallbackTrigger::WatchdogExpired,
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                occurred_at: handled_at,
            },
            snapshot,
            timing,
            device,
            clock,
        )?;
        Ok(match outcome {
            MotionStepOutcome::Advanced(acknowledgement) => {
                MotionStepOutcome::Advanced(WatchdogStatus::FallbackDispatched(acknowledgement))
            }
            MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
        })
    }

    /// Mirrors a trusted emergency-stop latch into execution evidence and
    /// dispatches the declared controlled-stop fallback.
    ///
    /// This API cannot clear the latch and does not replace lower-level hardware
    /// emergency-stop authority.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] outside the active phase, when latch and
    /// detection time are incoherent, or when fallback evidence cannot be
    /// recorded.
    pub fn trigger_emergency_stop<D: MotionDevice>(
        &mut self,
        latch: EmergencyStopLatch,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.trigger_emergency_stop_timed(
            latch,
            fallback_action_id,
            snapshot,
            timing,
            device,
            &mut CycleClock::Fixed,
        )
    }

    pub(super) fn trigger_emergency_stop_timed<D: MotionDevice>(
        &mut self,
        latch: EmergencyStopLatch,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.record_emergency_stop_latch(latch, timing.started_at())?;
        let orphan_behavior = self.active()?.permit.scope().orphan_behavior();
        let finding = SafetyFinding::new(
            latch.rule_id(),
            SafetyReason::EmergencyStop,
            SafetyEvaluation::new(timing.started_at(), snapshot.source(), snapshot.version()),
        );
        self.execute_fallback_timed(
            fallback_action_id,
            FallbackTrigger::EmergencyStop,
            ExecutionTermination::Interrupted {
                finding,
                orphan_behavior,
                occurred_at: timing.started_at(),
            },
            snapshot,
            timing,
            device,
            clock,
        )
    }

    pub(super) fn record_emergency_stop_latch(
        &mut self,
        latch: EmergencyStopLatch,
        detected_at: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.require_fallback_capable_phase()?;
        check_time(
            detected_at,
            latch.latched_at(),
            MotionTimingRelation::EmergencyStopDetectionAfterLatch,
        )?;
        let execution_id = self.active()?.permit.subject().execution_id();
        self.record(
            execution_id,
            detected_at,
            &kinetra_core::ExecutionEventPayload::EmergencyStopLatched { latch, detected_at },
        )
    }

    pub(super) fn execute_fallback<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        trigger: FallbackTrigger,
        termination: ExecutionTermination,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.execute_fallback_timed(
            action_id,
            trigger,
            termination,
            snapshot,
            timing,
            device,
            &mut CycleClock::Fixed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_fallback_timed<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        trigger: FallbackTrigger,
        termination: ExecutionTermination,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        let subject = self.active()?.permit.subject();
        let orphan_behavior = self.active()?.permit.scope().orphan_behavior();
        self.pending_dispatch = None;
        self.pending_verification = None;
        self.record(
            subject.execution_id(),
            timing.started_at(),
            &kinetra_core::ExecutionEventPayload::FallbackStarted {
                action_id,
                trigger,
                orphan_behavior,
                started_at: timing.started_at(),
            },
        )?;
        if orphan_behavior != OrphanBehavior::ControlledStop {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Dispatch,
                    ExecutionFailureReason::FallbackUnavailable,
                    timing.started_at(),
                )
                .map(MotionStepOutcome::Terminated);
        }

        let mut observed = if clock.is_observed() {
            let at = timing.started_at();
            MotionCycleTiming::new(at, at, at, at)?
        } else {
            MotionCycleTiming::new(
                timing.started_at(),
                timing.command_evaluated_at(),
                timing.permit_used_at(),
                timing.dispatched_at(),
            )?
        };
        if let Some(receipt) = self.sample_cycle_stage(
            &mut observed,
            clock,
            CycleStage::CommandSafety,
            ExecutionFailureReason::FallbackUnavailable,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        let decision = self.safety.evaluate_command(
            snapshot,
            observed.command_evaluated_at(),
            MotionAction::Stop,
        );
        self.record_command_decision(subject.execution_id(), action_id, &decision)?;
        let approved = match decision.into_approved(action_id) {
            Ok(approved) => approved,
            Err(CommandBlocked::Rejected(_) | CommandBlocked::Interrupted(_)) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::CommandSafety,
                        ExecutionFailureReason::FallbackUnavailable,
                        observed.command_evaluated_at(),
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        if let Some(receipt) = self.sample_cycle_stage(
            &mut observed,
            clock,
            CycleStage::Permit,
            ExecutionFailureReason::FallbackUnavailable,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        let Ok(permitted) = self
            .active_mut()?
            .permit
            .authorize(approved, observed.permit_used_at())
        else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::FallbackUnavailable,
                    observed.permit_used_at(),
                )
                .map(MotionStepOutcome::Terminated);
        };
        self.dispatch_fallback_action(
            permitted,
            subject,
            termination,
            fallback_timing_from_cycle(observed)?,
            device,
        )
    }

    fn dispatch_fallback_action<D: MotionDevice>(
        &mut self,
        permitted: PermittedAction<MotionAction>,
        subject: PermitSubject,
        termination: ExecutionTermination,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        let action_evidence = permitted.evidence();
        let action_id = action_evidence.action_id();
        let remaining_uses = self.active()?.permit.remaining_uses();
        self.record(
            subject.execution_id(),
            timing.permit_used_at(),
            &kinetra_core::ExecutionEventPayload::PermitUsed {
                evidence: action_evidence,
                remaining_uses,
            },
        )?;
        let dispatched_at = match self.sample_dispatch_timestamp(
            device,
            timing.dispatched_at(),
            subject,
            ExecutionFailureReason::FallbackUnavailable,
        )? {
            MotionStepOutcome::Advanced(at) => at,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };
        self.record_world_command(&permitted, dispatched_at)?;
        let Ok(dispatchable) = permitted.authorize_dispatch(dispatched_at) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(MotionStepOutcome::Terminated);
        };
        let Ok(acknowledgement) = device.dispatch(dispatchable) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Dispatch,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(MotionStepOutcome::Terminated);
        };
        self.record(
            subject.execution_id(),
            dispatched_at,
            &kinetra_core::ExecutionEventPayload::Dispatched {
                action_id,
                device_id: action_evidence.scope().device_id(),
                dispatched_at,
            },
        )?;
        if !acknowledgement_matches(&action_evidence, acknowledgement, dispatched_at) {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Acknowledgement,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(MotionStepOutcome::Terminated);
        }
        self.record(
            subject.execution_id(),
            acknowledgement.acknowledged_at(),
            &kinetra_core::ExecutionEventPayload::Acknowledged { acknowledgement },
        )?;
        self.pending_dispatch = Some(PendingDispatch {
            acknowledgement,
            action_evidence,
            completion: PendingCompletion::Fallback(termination),
            observation_attempt: None,
            target: self.active()?.target,
        });
        self.phase = MotionExecutionPhase::AwaitingObservation;
        Ok(MotionStepOutcome::Advanced(acknowledgement))
    }
}

fn cancellation_path_for_pending(
    completion: PendingCompletion,
    action_id: ActionId,
) -> CancellationPath {
    match completion {
        PendingCompletion::Continue => CancellationPath::ControlledStop,
        PendingCompletion::Verify => CancellationPath::AdoptedStop(action_id),
        PendingCompletion::Fallback(_) => CancellationPath::AlreadyStopping,
    }
}

fn fallback_timing_from_cycle(
    timing: MotionCycleTiming,
) -> Result<MotionFallbackTiming, MotionExecutionError> {
    MotionFallbackTiming::new(
        timing.policy_produced_at(),
        timing.command_evaluated_at(),
        timing.permit_used_at(),
        timing.dispatched_at(),
    )
    .map_err(Into::into)
}
