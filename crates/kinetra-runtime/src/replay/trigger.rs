use kinetra_core::{
    CancellationDisposition, ExecutionEventKind, ExecutionEventPayload, ExecutionStage,
    FallbackTrigger, OrphanBehavior, Timestamp,
};

use super::{PendingTermination, ReplayError, ReplayMachine, ReplayPhase, ReplaySafetyEvidence};

impl ReplayMachine {
    pub(super) fn apply_runtime_trigger(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<bool, ReplayError> {
        match payload {
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id,
                heartbeat_at,
                valid_until,
                checked_at,
                rejected_at,
            } => {
                if self.phase != ReplayPhase::IntentPermitted || self.permit.is_some() {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_admission_session(*session_id)?;
                let validity = valid_until
                    .checked_duration_since(*heartbeat_at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                checked_at
                    .checked_duration_since(*valid_until)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if validity.is_zero() {
                    return Err(self.invalid_transition(kind));
                }
                // No active permit or actuator was created. Do not arm a watchdog
                // or infer a verified physical stop from this admission event.
                self.pending = Some(PendingTermination::DeadlineExceeded(ExecutionStage::Permit));
                self.pending_occurred_at = Some(*rejected_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(true)
            }
            ExecutionEventPayload::WatchdogArmed { .. }
            | ExecutionEventPayload::WatchdogHeartbeat { .. }
            | ExecutionEventPayload::WatchdogExpired { .. } => {
                self.apply_watchdog_trigger(kind, payload)?;
                Ok(true)
            }
            ExecutionEventPayload::ResourceLeaseExpired { .. } => {
                self.apply_resource_lease_trigger(kind, payload)?;
                Ok(true)
            }
            ExecutionEventPayload::DeadlineExceeded {
                stage,
                deadline_at,
                detected_at,
            } => {
                if self.apply_world_admission_deadline(*stage, *deadline_at, *detected_at)? {
                    return Ok(true);
                }
                if !matches!(stage, ExecutionStage::Policy | ExecutionStage::Supervisor) {
                    return Err(self.invalid_transition(kind));
                }
                let elapsed = detected_at
                    .checked_duration_since(*deadline_at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if *stage == ExecutionStage::Policy {
                    self.validate_policy_deadline(*deadline_at)?;
                    self.require_policy_trigger_phase(kind)?;
                } else {
                    if elapsed.is_zero() && self.world_task_deadline() != Some(*deadline_at) {
                        return Err(ReplayError::DeadlineBoundaryNotCrossed {
                            stage: *stage,
                            deadline_at: *deadline_at,
                            detected_at: *detected_at,
                        });
                    }
                    self.require_active_trigger_phase(kind)?;
                }
                self.pending = Some(PendingTermination::DeadlineExceeded(*stage));
                self.pending_occurred_at = Some(*detected_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(true)
            }
            ExecutionEventPayload::EmergencyStopLatched { latch, detected_at } => {
                detected_at
                    .checked_duration_since(latch.latched_at())
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                self.require_active_trigger_phase(kind)?;
                if self.fallback_active {
                    return Ok(true);
                }
                self.pending = Some(PendingTermination::EmergencyStop);
                self.pending_occurred_at = Some(*detected_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(true)
            }
            ExecutionEventPayload::CancellationRequested {
                reason,
                disposition,
                requested_at,
            } => {
                self.apply_cancellation(kind, *reason, *disposition, *requested_at)?;
                Ok(true)
            }
            ExecutionEventPayload::RecordingDegraded { detected_at } => {
                self.require_active_trigger_phase(kind)?;
                self.pending = Some(PendingTermination::RecordingDegraded);
                self.pending_occurred_at = Some(*detected_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn validate_admission_session(
        &self,
        session_id: kinetra_core::SessionId,
    ) -> Result<(), ReplayError> {
        if let Some(semantic) = self.semantic {
            super::require_id(
                super::ReplayEvidenceField::Session,
                semantic.session.as_u128(),
                session_id.as_u128(),
            )?;
        }
        Ok(())
    }

    fn apply_watchdog_trigger(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::WatchdogArmed {
                session_id,
                heartbeat_at,
                valid_until,
                ..
            } => {
                if self.phase != ReplayPhase::PermitIssued || self.watchdog_session.is_some() {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_admission_session(*session_id)?;
                let validity = valid_until
                    .checked_duration_since(*heartbeat_at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if validity.is_zero() {
                    return Err(self.invalid_transition(kind));
                }
                self.watchdog_session = Some(*session_id);
                self.watchdog_heartbeat_at = Some(*heartbeat_at);
                self.watchdog_valid_until = Some(*valid_until);
                Ok(())
            }
            ExecutionEventPayload::WatchdogHeartbeat {
                session_id,
                valid_until,
                received_at,
                ..
            } => {
                self.validate_session(*session_id)?;
                // Joint commands can remain queued while their owning session renews.
                // Renewal never changes the recorded command's physical-write cutoff.
                if !(self.phase == ReplayPhase::PermitUsed
                    && self
                        .semantic
                        .as_ref()
                        .is_some_and(|semantic| semantic.joint_proposal.is_some()))
                {
                    self.require_active_trigger_phase(kind)?;
                }
                let previous_heartbeat = self
                    .watchdog_heartbeat_at
                    .ok_or(ReplayError::MissingSession)?;
                let previous_deadline = self
                    .watchdog_valid_until
                    .ok_or(ReplayError::MissingSession)?;
                received_at
                    .checked_duration_since(previous_heartbeat)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if received_at.as_nanos() >= previous_deadline.as_nanos() {
                    return Err(self.invalid_transition(kind));
                }
                valid_until
                    .checked_duration_since(*received_at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if valid_until.as_nanos() <= previous_deadline.as_nanos() {
                    return Err(self.invalid_transition(kind));
                }
                self.watchdog_heartbeat_at = Some(*received_at);
                self.watchdog_valid_until = Some(*valid_until);
                Ok(())
            }
            ExecutionEventPayload::WatchdogExpired {
                session_id,
                valid_until,
                detected_at,
                handled_at,
            } => {
                self.validate_session(*session_id)?;
                if !self.has_uncommitted_candidate() {
                    self.require_active_trigger_phase(kind)?;
                }
                let expected_deadline = self
                    .watchdog_valid_until
                    .ok_or(ReplayError::MissingSession)?;
                if *valid_until != expected_deadline
                    || detected_at
                        .checked_duration_since(expected_deadline)
                        .is_err()
                    || detected_at.as_nanos() < expected_deadline.as_nanos()
                {
                    return Err(self.invalid_transition(kind));
                }
                self.pending = Some(PendingTermination::WatchdogExpired);
                self.pending_occurred_at = Some(*handled_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(())
            }
            _ => Err(self.invalid_transition(kind)),
        }
    }

    fn apply_resource_lease_trigger(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::ResourceLeaseExpired {
            resource_id,
            generation,
            valid_until,
            detected_at,
            handled_at,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.require_active_trigger_phase(kind)?;
        // The recorder emits this event only from a permit-bound lease. The
        // immutable identity fields remain part of the replay evidence even
        // though the legacy PermitIssued wire payload does not carry the lease.
        let _ = (resource_id, generation);
        if detected_at.checked_duration_since(*valid_until).is_err()
            || detected_at.as_nanos() < valid_until.as_nanos()
            || handled_at.checked_duration_since(*detected_at).is_err()
        {
            return Err(self.invalid_transition(kind));
        }
        self.pending = Some(PendingTermination::ResourceLeaseExpired);
        self.pending_occurred_at = Some(*handled_at);
        self.phase = ReplayPhase::TerminationPending;
        Ok(())
    }

    pub(super) fn apply_fallback_started(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::FallbackStarted {
            action_id,
            trigger,
            orphan_behavior,
            started_at,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_orphan_behavior(*orphan_behavior)?;
        match (self.phase, *trigger) {
            (ReplayPhase::PermitIssued, FallbackTrigger::PolicyFailure)
                if self.model.selection.is_some() =>
            {
                self.pending = Some(PendingTermination::PolicyFailure);
                self.pending_occurred_at = Some(*started_at);
            }
            (ReplayPhase::TerminationPending, FallbackTrigger::WorldPrecondition)
                if matches!(self.pending, Some(PendingTermination::WorldPrecondition(_))) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::CommandSafety)
                if self.pending == Some(PendingTermination::CommandInterrupted) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::WatchdogExpired)
                if self.pending == Some(PendingTermination::WatchdogExpired) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::ResourceLeaseExpired)
                if self.pending == Some(PendingTermination::ResourceLeaseExpired) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::DeadlineExceeded)
                if matches!(self.pending, Some(PendingTermination::DeadlineExceeded(_))) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::EmergencyStop)
                if self.pending == Some(PendingTermination::EmergencyStop) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::Cancellation)
                if matches!(self.pending, Some(PendingTermination::Cancellation(_))) => {}
            (ReplayPhase::TerminationPending, FallbackTrigger::RecordingDegraded)
                if self.pending == Some(PendingTermination::RecordingDegraded) => {}
            (ReplayPhase::CommandApproved, FallbackTrigger::PermitReserve) => {
                self.pending = Some(PendingTermination::PermitReserve);
                self.pending_occurred_at = Some(*started_at);
            }
            _ => return Err(self.invalid_transition(kind)),
        }
        self.candidate_action = Some(*action_id);
        self.candidate_state = None;
        self.fallback_active = true;
        self.phase = ReplayPhase::FallbackStarted;
        Ok(())
    }

    pub(super) fn apply_fallback_command(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::CommandAllowed {
                action_id,
                evaluation,
            } => {
                self.validate_action(*action_id)?;
                self.command_evidence = Some(ReplaySafetyEvidence {
                    evaluation: *evaluation,
                    finding: None,
                });
                self.phase = ReplayPhase::CommandApproved;
                Ok(())
            }
            ExecutionEventPayload::CommandClamped { action_id, finding } => {
                self.validate_action(*action_id)?;
                self.command_evidence = Some(ReplaySafetyEvidence {
                    evaluation: finding.evaluation(),
                    finding: Some(*finding),
                });
                self.phase = ReplayPhase::CommandApproved;
                Ok(())
            }
            _ => Err(self.invalid_transition(kind)),
        }
    }

    fn require_active_trigger_phase(&self, kind: ExecutionEventKind) -> Result<(), ReplayError> {
        if matches!(
            self.phase,
            ReplayPhase::PermitIssued | ReplayPhase::Acknowledged | ReplayPhase::Observed
        ) {
            Ok(())
        } else {
            Err(self.invalid_transition(kind))
        }
    }

    fn apply_cancellation(
        &mut self,
        kind: ExecutionEventKind,
        reason: kinetra_core::CancellationReason,
        disposition: CancellationDisposition,
        requested_at: Timestamp,
    ) -> Result<(), ReplayError> {
        match disposition {
            CancellationDisposition::ControlledStop => {
                if !matches!(
                    self.phase,
                    ReplayPhase::PermitIssued | ReplayPhase::Acknowledged | ReplayPhase::Observed
                ) || self.fallback_active
                {
                    return Err(self.invalid_transition(kind));
                }
                self.pending = Some(PendingTermination::Cancellation(reason));
                self.pending_occurred_at = Some(requested_at);
                self.phase = ReplayPhase::TerminationPending;
            }
            CancellationDisposition::AdoptedStop { action_id } => {
                if !matches!(
                    self.phase,
                    ReplayPhase::Acknowledged | ReplayPhase::Observed
                ) || self.fallback_active
                {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_action(action_id)?;
                self.pending = Some(PendingTermination::Cancellation(reason));
                self.pending_occurred_at = Some(requested_at);
                self.fallback_active = true;
            }
            CancellationDisposition::AlreadyStopping => {
                if !self.fallback_active
                    || !matches!(
                        self.phase,
                        ReplayPhase::Acknowledged | ReplayPhase::Observed
                    )
                {
                    return Err(self.invalid_transition(kind));
                }
            }
        }
        Ok(())
    }

    fn require_policy_trigger_phase(&self, kind: ExecutionEventKind) -> Result<(), ReplayError> {
        if matches!(
            self.phase,
            ReplayPhase::PermitIssued | ReplayPhase::Observed
        ) || self.has_uncommitted_candidate()
        {
            Ok(())
        } else {
            Err(self.invalid_transition(kind))
        }
    }

    // Observed stage boundaries can discover expiry after policy production or
    // command safety, but before any permit use commits the candidate. This is
    // not permission to interrupt an already-started stop with a weaker cause.
    fn has_uncommitted_candidate(&self) -> bool {
        !self.fallback_active
            && matches!(
                self.phase,
                ReplayPhase::CandidateProduced | ReplayPhase::CommandApproved
            )
    }

    fn validate_policy_deadline(&self, deadline_at: Timestamp) -> Result<(), ReplayError> {
        let validity = self.permit()?.validity;
        if deadline_at.domain() != validity.issued_at().domain()
            || deadline_at.as_nanos() < validity.issued_at().as_nanos()
            || deadline_at.as_nanos() >= validity.expires_at().as_nanos()
        {
            return Err(ReplayError::InvalidPolicyDeadline {
                issued_at: validity.issued_at(),
                expires_at: validity.expires_at(),
                deadline_at,
            });
        }
        Ok(())
    }

    fn validate_orphan_behavior(&self, actual: OrphanBehavior) -> Result<(), ReplayError> {
        let expected = self.permit()?.scope.orphan_behavior();
        if expected == actual {
            Ok(())
        } else {
            Err(ReplayError::FallbackBehaviorMismatch { expected, actual })
        }
    }
}
