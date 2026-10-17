//! Bounded fault and normal-arrival transitions.

use super::{
    JointAction, JointCommandFlight, JointDevice, JointDeviceCompletion, JointExecutionWatchdog,
    JointFlightPhase, JointSupervisionInterruption, JointVerificationGoal, JointWatchdogCause,
    JointWatchdogError, JointWatchdogStatus, TimeError, Timestamp,
};

impl JointExecutionWatchdog {
    pub(super) fn supervise_inner<D: JointDevice>(
        &mut self,
        device: &mut D,
        primary: &mut JointCommandFlight,
        interruption: Option<JointSupervisionInterruption>,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        if primary.evidence() != self.primary || device.id() != self.primary.scope().device_id() {
            return Err(JointWatchdogError::PrimaryBinding);
        }
        // A bound flight supplied through the lower-level API is already admitted.
        self.primary_attempted = true;
        if self.completed {
            return Ok(JointWatchdogStatus::Completed);
        }
        let at = device
            .execution_timestamp()
            .map_err(JointWatchdogError::Device)?;
        at.checked_duration_since(self.latest_at)
            .map_err(JointWatchdogError::Time)?;
        if interruption != Some(JointSupervisionInterruption::RecordingDegraded)
            && self
                .primary_completed_in_lease(primary, at)
                .map_err(JointWatchdogError::Time)?
        {
            self.completed = true;
            self.latest_at = at;
            return Ok(JointWatchdogStatus::Completed);
        }
        let expired = self
            .lease
            .is_expired_at(at)
            .map_err(JointWatchdogError::Lease)?;
        let timeout = primary
            .check_deadline(at)
            .map_err(JointWatchdogError::Flight)?;
        let arrival_failure = self
            .arrival_failure(at)
            .map_err(JointWatchdogError::Flight)?;
        self.latest_at = at;
        if self.cause.is_none() {
            self.cause = if expired {
                Some(JointWatchdogCause::SessionExpired {
                    session_id: self.lease.session_id(),
                    expired_at: self.lease.valid_until(),
                    detected_at: at,
                })
            } else if let Some(timeout) = timeout {
                Some(JointWatchdogCause::CompletionDeadline(timeout))
            } else if at.as_nanos() >= self.holding_deadline.as_nanos() {
                Some(JointWatchdogCause::HoldingDeadline {
                    deadline: self.holding_deadline,
                    detected_at: at,
                })
            } else if matches!(
                primary.phase(),
                JointFlightPhase::Failed | JointFlightPhase::Superseded
            ) {
                primary
                    .completion()
                    .map(|completion| JointWatchdogCause::OwnerCompletion {
                        completion,
                        detected_at: at,
                    })
            } else {
                arrival_failure.or_else(|| {
                    interruption.map(|cause| match cause {
                        JointSupervisionInterruption::Cancelled(reason) => {
                            JointWatchdogCause::Cancelled {
                                session_id: self.lease.session_id(),
                                reason,
                                requested_at: at,
                            }
                        }
                        JointSupervisionInterruption::RecordingDegraded => {
                            JointWatchdogCause::RecordingDegraded { detected_at: at }
                        }
                    })
                })
            };
        }
        if self.cause.is_some() && self.cause_selected_at.is_none() {
            self.cause_selected_at = Some(at);
        }
        let arrival = if self.cause.is_none() && self.stop.is_none() {
            self.arrival_goal(primary, at)
        } else {
            None
        };
        if self.cause.is_none() && self.stop.is_none() && arrival.is_none() {
            return Ok(JointWatchdogStatus::Armed);
        }
        if self.stop.is_none() {
            return self.submit_stop(device, primary, at, arrival);
        }
        self.stop_progress(at)
    }

    fn submit_stop<D: JointDevice>(
        &mut self,
        device: &mut D,
        primary: &JointCommandFlight,
        at: Timestamp,
        arrival: Option<JointVerificationGoal>,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        let mut deadline = at
            .checked_add(self.stop_budget)
            .map_err(JointWatchdogError::Time)?;
        if arrival.is_some() {
            for bound in [
                self.lease.valid_until(),
                self.holding_deadline,
                primary.deadline(),
            ] {
                if bound.as_nanos() < deadline.as_nanos() {
                    deadline = bound;
                }
            }
        }
        let token = self
            .stop_token
            .take()
            .ok_or(JointWatchdogError::StopUnavailable)?;
        self.arrival_stop = arrival.is_some();
        self.arrival_stop_selected_at = arrival.map(|_| at);
        let dispatch_before = self.stop_expiry;
        let result = JointCommandFlight::submit_checked(
            device,
            token,
            self.verifier,
            arrival.unwrap_or(JointVerificationGoal::Stopped),
            deadline,
            |_| Ok(dispatch_before),
        );
        if let Err(super::JointSubmissionError::OwnerAdmission { attempt, .. }) = &result {
            self.stop_admission_failure = Some(*attempt);
            // A validated owner entry advances the clock frontier even on refusal.
            self.latest_at = attempt.attempted_at();
            if let Ok(observed_at) = device.execution_timestamp() {
                if observed_at
                    .checked_duration_since(attempt.attempted_at())
                    .is_ok()
                {
                    self.stop_admission_observed_at = Some(observed_at);
                    self.latest_at = observed_at;
                }
            }
            if arrival.is_some() && self.cause.is_none() {
                self.cause = Some(JointWatchdogCause::ArrivalStopAdmissionRejected {
                    action_id: attempt.action_id(),
                    selected_at: at,
                });
                self.cause_selected_at = Some(at);
            }
        }
        self.stop = Some(result.map_err(JointWatchdogError::Submission)?);
        if let Some(stop) = self.stop.as_ref() {
            self.latest_at = stop.submitted_at();
        }
        Ok(JointWatchdogStatus::Stopping(
            JointFlightPhase::AwaitingCompletion,
        ))
    }

    fn stop_progress<E>(
        &mut self,
        at: Timestamp,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<E>> {
        let Some(stop) = self.stop.as_mut() else {
            return Err(JointWatchdogError::StopUnavailable);
        };
        stop.check_deadline(at)
            .map_err(JointWatchdogError::Flight)?;
        Ok(match stop.phase() {
            JointFlightPhase::Verified => JointWatchdogStatus::Stopped,
            phase @ (JointFlightPhase::Failed
            | JointFlightPhase::Superseded
            | JointFlightPhase::TimedOut) => JointWatchdogStatus::UnverifiedStop(phase),
            phase => JointWatchdogStatus::Stopping(phase),
        })
    }

    fn arrival_failure(
        &mut self,
        at: Timestamp,
    ) -> Result<Option<JointWatchdogCause>, super::JointFlightError> {
        if !self.arrival_stop || self.cause.is_some() {
            return Ok(None);
        }
        let Some(stop) = self.stop.as_mut() else {
            return Ok(None);
        };
        if let Some(timeout) = stop.check_deadline(at)? {
            return Ok(Some(JointWatchdogCause::CompletionDeadline(timeout)));
        }
        Ok(
            if matches!(
                stop.phase(),
                JointFlightPhase::Failed | JointFlightPhase::Superseded
            ) {
                stop.completion()
                    .map(|completion| JointWatchdogCause::OwnerCompletion {
                        completion,
                        detected_at: at,
                    })
            } else {
                None
            },
        )
    }

    fn primary_completed_in_lease(
        &self,
        primary: &JointCommandFlight,
        at: Timestamp,
    ) -> Result<bool, TimeError> {
        let candidate = if self.arrival_stop {
            self.stop.as_ref().unwrap_or(primary)
        } else {
            primary
        };
        if self.cause.is_some() || candidate.phase() != JointFlightPhase::Verified {
            return Ok(false);
        }
        let Some(proof) = candidate.verification() else {
            return Ok(false);
        };
        let verified_at = kinetra_core::VerificationEvidence::verified_at(&proof);
        at.checked_duration_since(verified_at)?;
        Ok(self
            .lease
            .valid_until()
            .checked_duration_since(verified_at)
            .is_ok_and(|remaining| !remaining.is_zero())
            && self
                .holding_deadline
                .checked_duration_since(verified_at)
                .is_ok_and(|remaining| !remaining.is_zero()))
    }

    fn arrival_goal(
        &self,
        primary: &JointCommandFlight,
        at: Timestamp,
    ) -> Option<JointVerificationGoal> {
        if !matches!(primary.action(), JointAction::Velocity(_)) {
            return None;
        }
        let proof = primary.verification()?;
        let goal @ JointVerificationGoal::Arrive(target) = proof.goal() else {
            return None;
        };
        let JointDeviceCompletion::Acknowledged(ack) = primary.completion()? else {
            return None;
        };
        let checked = self.verifier.verify(goal, ack, proof.state(), at).ok()?;
        if !matches!(
            checked.mismatch(),
            None | Some(super::super::JointVerificationMismatch::Moving)
        ) {
            return None;
        }
        let error = (target.radians() - proof.state().observation().position().radians()).abs();
        (error.is_finite() && error <= self.verifier.position_tolerance().radians()).then_some(goal)
    }
}
