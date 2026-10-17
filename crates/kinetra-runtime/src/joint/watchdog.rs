//! Session supervision with one preauthorized, independently tracked Stop.

mod supervision;

use super::{
    JointAdmissionAttempt, JointCommandFlight, JointFlightError, JointFlightPhase,
    JointFlightTimeout, JointSubmissionError, JointVerificationGoal, JointVerifier,
};
use crate::{SessionLease, SessionLeaseError};
use kinetra_core::{
    ActionId, CancellationReason, JointAction, JointDevice, JointDeviceCompletion, OrphanBehavior,
    PermittedAction, PermittedActionEvidence, SessionId, TimeError, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// First immutable failure or cancellation in the reserved Stop path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointWatchdogCause {
    /// Automatic evidence capture failed before task settlement.
    RecordingDegraded {
        /// Actual owner-clock time when supervision observed the capture failure.
        detected_at: Timestamp,
    },
    /// The primary command reached its nonrenewable safety holding deadline.
    HoldingDeadline {
        /// Safety evaluation time plus the configured maximum holding interval.
        deadline: Timestamp,
        /// Actual owner time first detecting the deadline.
        detected_at: Timestamp,
    },
    /// Bound session requested cancellation through its trusted execution owner.
    Cancelled {
        /// Session whose execution is being cancelled.
        session_id: SessionId,
        /// Typed lifecycle cancellation reason.
        reason: CancellationReason,
        /// Actual owner-clock time accepting the cancellation.
        requested_at: Timestamp,
    },
    /// Owning session lost its half-open lease.
    SessionExpired {
        /// Bound session identity.
        session_id: SessionId,
        /// Exclusive lease deadline.
        expired_at: Timestamp,
        /// Actual local time first detecting expiry.
        detected_at: Timestamp,
    },
    /// Primary or normal-arrival Stop failed to complete in its allotted time.
    CompletionDeadline(JointFlightTimeout),
    /// A normal-arrival Stop was actually refused before a flight existed.
    ArrivalStopAdmissionRejected {
        /// Exact reserved command that was refused, never a physical ACK.
        action_id: ActionId,
        /// Original arrival supervision time, not refusal observation time.
        selected_at: Timestamp,
    },
    /// The owner failed or suppressed a primary or normal-arrival Stop unexpectedly.
    OwnerCompletion {
        /// Exact failed/suppressed completion.
        completion: JointDeviceCompletion,
        /// Actual supervision time observing the failure.
        detected_at: Timestamp,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JointSupervisionInterruption {
    Cancelled(CancellationReason),
    RecordingDegraded,
}

/// Physical progress of the watchdog's independently authorized Stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointWatchdogStatus {
    /// Primary or normal-arrival Stop verified on time; supervision is settled.
    Completed,
    /// No watched fault currently requires a Stop.
    Armed,
    /// Stop was queued or acknowledged; measured stopping remains unproven.
    Stopping(JointFlightPhase),
    /// The independent Stop has an exact ACK and fresh verified observation.
    Stopped,
    /// Stop failed, was suppressed or missed its own deadline.
    UnverifiedStop(JointFlightPhase),
    /// Owner refused Stop admission; no accepted flight or stopping proof exists.
    StopRejected,
}

/// Invalid watchdog binding or finite reserved-stop configuration.
#[derive(Debug)]
pub enum JointWatchdogConfigError {
    /// Holding duration is zero or already exhausted when the token was authorized.
    HoldingInterval,
    /// Stop must be a distinct action for the same exact permit subject/scope.
    StopBinding,
    /// Reserved completion duration must be nonzero.
    EmptyStopBudget,
    /// Reserved token cannot cover the initial session plus the stop budget.
    StopReserve,
    /// Configured clocks or reserve arithmetic are incoherent.
    Time(TimeError),
}
impl fmt::Display for JointWatchdogConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid joint watchdog: {self:?}")
    }
}
impl Error for JointWatchdogConfigError {}

/// Local supervision failure, never evidence that hardware stopped.
#[derive(Debug)]
pub enum JointWatchdogError<E> {
    /// This watchdog already attempted primary admission; tokens are never replayed.
    PrimaryAlreadySubmitted,
    /// The supplied primary flight differs from the prebound execution.
    PrimaryBinding,
    /// Device clock could not be sampled.
    Device(E),
    /// Local supervision time regressed or reserve arithmetic overflowed.
    Time(TimeError),
    /// Session check/renewal failed.
    Lease(SessionLeaseError),
    /// A fault is already latched; renewal cannot resume this execution.
    Latched,
    /// Primary completion already settled this watchdog; renewal cannot restart it.
    Completed,
    /// Renewal would exceed the finite stop authorization reserve.
    StopReserve,
    /// A flight rejected supervision time.
    Flight(JointFlightError),
    /// The single reserved Stop submission failed; no retry token is fabricated.
    Submission(JointSubmissionError<E>),
    /// The reserved token was consumed by an earlier rejected submission.
    StopUnavailable,
}
impl<E: Error> fmt::Display for JointWatchdogError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint watchdog: {self:?}")
    }
}
impl<E: Error + 'static> Error for JointWatchdogError<E> {}

/// Bounded session watchdog that automatically submits one reserved Stop.
///
/// Prepare this object before submitting the primary token. Authority and both
/// command-safety checks have already produced unique tokens; this component
/// does not grant authority. It stores no device handle and performs no waiting,
/// polling or allocation. The execution owner must call supervision on cadence,
/// route completions and supply fresh observations to the Stop flight separately.
/// A returned error or unverified stop requires the independent device/hardware
/// safety path; software never claims certified stopping or invents another token.
#[derive(Debug)]
pub struct JointExecutionWatchdog {
    primary: PermittedActionEvidence,
    lease: SessionLease,
    stop_token: Option<PermittedAction<JointAction>>,
    stop_expiry: Timestamp,
    stop_budget: Duration,
    verifier: JointVerifier,
    stop: Option<JointCommandFlight>,
    stop_admission_failure: Option<JointAdmissionAttempt>,
    stop_admission_observed_at: Option<Timestamp>,
    cause: Option<JointWatchdogCause>,
    cause_selected_at: Option<Timestamp>,
    latest_at: Timestamp,
    completed: bool,
    holding_deadline: Timestamp,
    primary_attempted: bool,
    arrival_stop: bool,
    arrival_stop_selected_at: Option<Timestamp>,
}

impl JointExecutionWatchdog {
    /// Prepares a same-execution Stop reserve before primary device submission.
    ///
    /// # Errors
    /// Rejects wrong Stop identity/scope, unsupported orphan behavior, zero budget,
    /// incoherent clocks or insufficient finite authorization through the lease
    /// deadline plus the stop budget. Cadence overrun can still exhaust the reserve.
    /// `maximum_hold` must match the command safety policy's holding interval. It
    /// starts at command safety evaluation, so queued time cannot extend it.
    /// At expiry supervision requests Stop; cadence, dispatch and physical stopping
    /// delay must still be budgeted by the execution owner and independent safety.
    pub fn new(
        primary: PermittedActionEvidence,
        stop: PermittedAction<JointAction>,
        lease: SessionLease,
        stop_budget: Duration,
        verifier: JointVerifier,
        maximum_hold: Duration,
    ) -> Result<Self, JointWatchdogConfigError> {
        let holding_deadline = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(maximum_hold)
            .map_err(JointWatchdogConfigError::Time)?;
        if maximum_hold.is_zero()
            || !holding_deadline
                .checked_duration_since(primary.used_at())
                .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(JointWatchdogConfigError::HoldingInterval);
        }
        let reserve = stop.evidence();
        if *stop.action() != JointAction::Stop
            || reserve.action_id() == primary.action_id()
            || reserve.subject() != primary.subject()
            || reserve.scope() != primary.scope()
            || primary.scope().orphan_behavior() != OrphanBehavior::ControlledStop
            || verifier.device_id() != primary.scope().device_id()
        {
            return Err(JointWatchdogConfigError::StopBinding);
        }
        if stop_budget.is_zero() {
            return Err(JointWatchdogConfigError::EmptyStopBudget);
        }
        let stop_expiry = reserve.validity().expires_at();
        let end = lease
            .valid_until()
            .checked_add(stop_budget)
            .map_err(JointWatchdogConfigError::Time)?;
        stop_expiry
            .checked_duration_since(end)
            .map_err(|_| JointWatchdogConfigError::StopReserve)?;
        primary
            .used_at()
            .checked_duration_since(lease.heartbeat_at())
            .map_err(JointWatchdogConfigError::Time)?;
        reserve
            .used_at()
            .checked_duration_since(lease.heartbeat_at())
            .map_err(JointWatchdogConfigError::Time)?;
        if !lease
            .valid_until()
            .checked_duration_since(primary.used_at())
            .is_ok_and(|remaining| !remaining.is_zero())
            || !lease
                .valid_until()
                .checked_duration_since(reserve.used_at())
                .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(JointWatchdogConfigError::StopReserve);
        }
        Ok(Self {
            primary,
            lease,
            stop_token: Some(stop),
            stop_expiry,
            stop_budget,
            verifier,
            stop: None,
            stop_admission_failure: None,
            stop_admission_observed_at: None,
            cause: None,
            cause_selected_at: None,
            latest_at: lease.heartbeat_at(),
            completed: false,
            holding_deadline,
            primary_attempted: false,
            arrival_stop: false,
            arrival_stop_selected_at: None,
        })
    }

    /// Admits the exact prebound primary once using actual submission-entry time.
    ///
    /// The flight and session/holding checks share one owner-clock sample. Expired
    /// work never enters the device queue through this method. Physical handoff
    /// remains a separate owner check; queue admission is not write authorization.
    /// An attempted submission consumes its token even on clock/queue refusal;
    /// the reserved Stop remains owned here and no retry token is synthesized.
    ///
    /// # Errors
    /// Rejects wrong identity, repeated admission, a latched/settled watchdog,
    /// backdated clocks, expired lease/holding window or any flight submission error.
    pub fn submit_primary<D: JointDevice>(
        &mut self,
        device: &mut D,
        token: PermittedAction<JointAction>,
        goal: JointVerificationGoal,
        deadline: Timestamp,
    ) -> Result<JointCommandFlight, JointWatchdogError<D::Error>> {
        if token.evidence() != self.primary || device.id() != self.primary.scope().device_id() {
            return Err(JointWatchdogError::PrimaryBinding);
        }
        if self.completed {
            return Err(JointWatchdogError::Completed);
        }
        if self.cause.is_some() {
            return Err(JointWatchdogError::Latched);
        }
        if self.primary_attempted {
            return Err(JointWatchdogError::PrimaryAlreadySubmitted);
        }
        self.primary_attempted = true;
        let flight = JointCommandFlight::submit_checked(
            device,
            token,
            self.verifier,
            goal,
            deadline,
            |at| {
                at.checked_duration_since(self.latest_at)
                    .map_err(JointFlightError::Time)?;
                if at.as_nanos() >= self.lease.valid_until().as_nanos()
                    || at.as_nanos() >= self.holding_deadline.as_nanos()
                {
                    return Err(JointFlightError::AdmissionExpired);
                }
                Ok(
                    if self.lease.valid_until().as_nanos() < self.holding_deadline.as_nanos() {
                        self.lease.valid_until()
                    } else {
                        self.holding_deadline
                    },
                )
            },
        )
        .map_err(JointWatchdogError::Submission)?;
        self.latest_at = flight.submitted_at();
        Ok(flight)
    }

    /// Returns the current immutable session lease.
    #[must_use]
    pub const fn lease(&self) -> SessionLease {
        self.lease
    }
    pub(super) const fn cause_selected_at(&self) -> Option<Timestamp> {
        self.cause_selected_at
    }

    /// Returns the immutable rejected Stop owner-admission attempt, if invoked.
    /// Clock and preflight failures leave this absent; no accepted Stop is claimed.
    #[must_use]
    pub const fn stop_admission_failure(&self) -> Option<JointAdmissionAttempt> {
        self.stop_admission_failure
    }

    pub(super) const fn stop_admission_was_for_arrival(&self) -> bool {
        self.arrival_stop
    }

    pub(super) const fn stop_admission_observed_at(&self) -> Option<Timestamp> {
        self.stop_admission_observed_at
    }

    pub(super) const fn checked_at(&self) -> Timestamp {
        self.latest_at
    }
    /// Returns the nonrenewable deadline measured from primary command safety evaluation.
    #[must_use]
    pub const fn holding_deadline(&self) -> Timestamp {
        self.holding_deadline
    }
    /// Returns the first watched failure, never erased by successful stopping.
    #[must_use]
    pub const fn cause(&self) -> Option<JointWatchdogCause> {
        self.cause
    }
    pub(super) fn arrival_stop_submission(&self) -> Option<kinetra_core::ExecutionEventPayload> {
        if !self.arrival_stop {
            return None;
        }
        let stop = self.stop.as_ref()?;
        Some(
            kinetra_core::ExecutionEventPayload::JointArrivalStopAdmitted {
                primary_action_id: self.primary.action_id(),
                stop_action_id: stop.evidence().action_id(),
                selected_at: self.arrival_stop_selected_at?,
                submitted_at: stop.submitted_at(),
                complete_before: stop.deadline(),
            },
        )
    }
    /// Borrows the independently submitted Stop and its physical evidence.
    #[must_use]
    pub const fn stop(&self) -> Option<&JointCommandFlight> {
        self.stop.as_ref()
    }
    /// Borrows the Stop for bounded completion routing and observation by its owner.
    #[must_use]
    pub fn stop_mut(&mut self) -> Option<&mut JointCommandFlight> {
        self.stop.as_mut()
    }

    /// Renews a live session without exceeding the preauthorized Stop reserve.
    ///
    /// # Errors
    /// Rejects late/foreign/backdated/nonextending renewal, a latched fault or a
    /// completed primary, or a lease that would outlive the finite reserved
    /// authorization. No partial update.
    pub fn renew(
        &mut self,
        session: SessionId,
        at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), JointWatchdogError<std::convert::Infallible>> {
        if self.completed {
            return Err(JointWatchdogError::Completed);
        }
        if self.cause.is_some() {
            return Err(JointWatchdogError::Latched);
        }
        at.checked_duration_since(self.latest_at)
            .map_err(JointWatchdogError::Time)?;
        let lease = self
            .lease
            .renewed(session, at, valid_until)
            .map_err(JointWatchdogError::Lease)?;
        let end = valid_until
            .checked_add(self.stop_budget)
            .map_err(JointWatchdogError::Time)?;
        self.stop_expiry
            .checked_duration_since(end)
            .map_err(|_| JointWatchdogError::StopReserve)?;
        self.lease = lease;
        self.latest_at = at;
        Ok(())
    }

    /// Samples owner time and submits Stop once on a fault or fresh measured arrival.
    ///
    /// Checks run even without completion/observation traffic. Lease expiry takes
    /// precedence on the first check when both deadlines have elapsed. The Stop
    /// has its own completion deadline and never clears the primary cause.
    /// A primary explicit Stop verified before lease and holding expiry settles supervision,
    /// even if this check occurs later. Settled completion is never reopened.
    /// For a moving primary with an Arrive goal, fresh in-tolerance feedback
    /// automatically consumes the reserved Stop with that same target goal. Its
    /// completion deadline is bounded by the stop budget, primary deadline, lease
    /// and holding horizon. A distinct ACK plus new stationary target feedback
    /// is required for Completed. Faults/cancellation retain precedence and never
    /// become successful arrival. No additional Stop token is synthesized.
    ///
    /// # Errors
    /// Rejects wrong primary/device binding, bad clocks, failed Stop submission or
    /// invalid flight supervision. A consumed failed Stop is never auto-resubmitted.
    pub fn supervise<D: JointDevice>(
        &mut self,
        device: &mut D,
        primary: &mut JointCommandFlight,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        self.supervise_inner(device, primary, None)
    }

    pub(super) fn supervise_recording_degraded<D: JointDevice>(
        &mut self,
        device: &mut D,
        primary: &mut JointCommandFlight,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        self.supervise_inner(
            device,
            primary,
            Some(JointSupervisionInterruption::RecordingDegraded),
        )
    }

    /// Cancels this session's execution and submits its reserved Stop once.
    ///
    /// The trusted caller must authenticate cancellation authority before entry;
    /// this component checks the bound session and flight, then samples actual
    /// owner time. Expiry, primary failure or a previously latched cause retains
    /// precedence over cancellation. Repeated cancellation never replaces the
    /// original cause or submits a second Stop, including after verified stopping.
    ///
    /// # Errors
    /// Rejects another session before accessing the device, and returns the same
    /// clock, flight and finite-Stop failures as `supervise`. A cancellation request
    /// is not a physical stop acknowledgement or permission to revive the lease.
    pub fn cancel<D: JointDevice>(
        &mut self,
        device: &mut D,
        primary: &mut JointCommandFlight,
        session: SessionId,
        reason: CancellationReason,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        if session != self.lease.session_id() {
            return Err(JointWatchdogError::Lease(
                SessionLeaseError::SessionMismatch {
                    expected: self.lease.session_id(),
                    actual: session,
                },
            ));
        }
        self.supervise_inner(
            device,
            primary,
            Some(JointSupervisionInterruption::Cancelled(reason)),
        )
    }
}
