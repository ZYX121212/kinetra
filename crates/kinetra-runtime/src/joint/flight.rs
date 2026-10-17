//! One bounded asynchronous joint command and its physical evidence.

use super::{JointVerification, JointVerificationError, JointVerificationGoal, JointVerifier};
use kinetra_core::{
    ActionId, ExecutionReceipt, ExecutionReceiptError, JointAction, JointDevice,
    JointDeviceCompletion, JointObservation, JointState, PermittedAction, PermittedActionEvidence,
    TimeError, Timestamp, VerificationConclusion, VerificationEvidence,
};
use std::{error::Error, fmt};

/// Local phase of a single submitted command, distinct from an execution outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointFlightPhase {
    /// Owner accepted the token into bounded storage; no device ACK exists yet.
    AwaitingCompletion,
    /// Exact physical ACK retained; fresh measured outcome is still required.
    AwaitingObservation,
    /// An explicit Stop ACK and fresh observation satisfy this flight's goal.
    Verified,
    /// Physical owner reported a failure, possibly with uncertain effects.
    Failed,
    /// Physical owner suppressed this queued action before dispatch.
    Superseded,
    /// The command missed its explicit completion deadline; late evidence stays observable.
    TimedOut,
}

/// Immutable evidence of the first detected command-flight deadline violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointFlightTimeout {
    action_id: ActionId,
    deadline: Timestamp,
    detected_at: Timestamp,
    phase: JointFlightPhase,
}
impl JointFlightTimeout {
    /// Returns the exact command whose completion deadline was missed.
    /// The identity is captured from its immutable permit, never inferred by
    /// comparing times against another flight or replaced by a later Stop.
    #[must_use]
    pub const fn action_id(self) -> ActionId {
        self.action_id
    }

    /// Returns the exclusive completion deadline configured before submission.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Returns the actual first supervision/observation/reception time detecting expiry.
    #[must_use]
    pub const fn detected_at(self) -> Timestamp {
        self.detected_at
    }
    /// Returns the phase that failed to finish in time.
    #[must_use]
    pub const fn phase(self) -> JointFlightPhase {
        self.phase
    }
}

/// Rejected transition or incoherent physical evidence.
#[derive(Debug)]
pub enum JointFlightError {
    /// The requested operation does not apply in the current phase.
    WrongPhase(JointFlightPhase),
    /// Device, execution, intent, action or verifier identity differs.
    Identity,
    /// An evidence timestamp is foreign or backdated.
    Time(TimeError),
    /// Submission or reported physical dispatch reached exclusive permit expiry.
    Expired,
    /// Completion deadline must be strictly after submission entry.
    InvalidDeadline,
    /// Prepared command evidence has an invalid handoff window.
    CommandEvidence(kinetra_core::JointCommandEvidenceError),
    /// The primary session or command holding window closed before queue admission.
    AdmissionExpired,
    /// This flight missed its deadline and cannot resume successful execution.
    TimedOut(JointFlightTimeout),
    /// Feedback source/version changed incoherently or acquisition time regressed.
    StateLineage,
    /// Feedback cannot establish a coherent physical comparison.
    Verification(JointVerificationError),
    /// Final receipt does not satisfy the shared causal contract.
    Receipt(ExecutionReceiptError),
}
impl fmt::Display for JointFlightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint command flight: {self:?}")
    }
}
impl Error for JointFlightError {}

/// Exact validated owner-admission attempt that returned an error.
/// This is an entry timestamp and intended command identity, never an accepted flight,
/// physical dispatch acknowledgement or stopping proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointAdmissionAttempt {
    action_id: ActionId,
    attempted_at: Timestamp,
    completion_deadline: Timestamp,
}
impl JointAdmissionAttempt {
    /// Returns the exact command identity passed to owner admission.
    /// The immutable preparation record retains its full safety/permit evidence.
    #[must_use]
    pub const fn action_id(self) -> ActionId {
        self.action_id
    }
    /// Returns the same owner-clock sample used for validated submission entry.
    #[must_use]
    pub const fn attempted_at(self) -> Timestamp {
        self.attempted_at
    }
    /// Returns the original intended exclusive completion deadline.
    #[must_use]
    pub const fn completion_deadline(self) -> Timestamp {
        self.completion_deadline
    }
}

/// Submission rejected before a locally accepted flight exists.
#[derive(Debug)]
pub enum JointSubmissionError<E> {
    /// Runtime rejected identity or admission timing before invoking submission.
    Contract(JointFlightError),
    /// Device clock sampling failed before owner admission was invoked.
    Device(E),
    /// The bounded owner-admission call returned an error for this exact attempt.
    OwnerAdmission {
        /// Validated entry evidence, independent of later supervision time.
        attempt: JointAdmissionAttempt,
        /// Original typed device error, retained without string conversion.
        error: E,
    },
}
impl<E: Error> fmt::Display for JointSubmissionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(error) => write!(f, "{error}"),
            Self::Device(error) => write!(f, "joint submission clock: {error}"),
            Self::OwnerAdmission { error, .. } => write!(f, "joint owner admission: {error}"),
        }
    }
}
impl<E: Error + 'static> Error for JointSubmissionError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(error) => Some(error),
            Self::Device(error) | Self::OwnerAdmission { error, .. } => Some(error),
        }
    }
}

/// Fixed-storage state machine for one unique permitted joint command.
///
/// This trusted runtime component transfers a token exactly once to the sole
/// device owner. It never blocks or polls a completion queue internally: the
/// bounded execution owner routes each copyable completion to its matching
/// flight, retaining it on validation/clock error. Ordinary motion and a reserved
/// stop use separate flights, so suppression never becomes a fabricated stop ACK.
/// This is not yet a Skill/session supervisor or an event recorder.
#[derive(Debug)]
pub struct JointCommandFlight {
    command: kinetra_core::JointCommandEvidence,
    submitted_at: Timestamp,
    latest_at: Timestamp,
    completion: Option<JointDeviceCompletion>,
    completion_received_at: Option<Timestamp>,
    verification: Option<JointVerification>,
    verifier: JointVerifier,
    goal: JointVerificationGoal,
    phase: JointFlightPhase,
    deadline: Timestamp,
    timeout: Option<JointFlightTimeout>,
}

impl JointCommandFlight {
    /// Samples actual owner time, validates identity/expiry, then transfers a
    /// single safety-and-permit-bound token into the owner's bounded queue.
    ///
    /// The sample precedes submission; it is not a device write or ACK time.
    /// The physical owner must recheck the token at actual write. A failed
    /// submission consumes the token but does not create a physical flight.
    ///
    /// # Errors
    /// Rejects mismatched identities, backdated/expired entry, owner-clock faults
    /// or queue refusal. The `JointDevice` contract prohibits a write on refusal.
    /// Completion deadline must use the owner clock and be strictly in the future.
    /// Clock failures return `Device`; an actual owner rejection returns
    /// `OwnerAdmission` with the validated attempt, without creating a flight.
    pub fn submit<D: JointDevice>(
        device: &mut D,
        token: PermittedAction<JointAction>,
        verifier: JointVerifier,
        goal: JointVerificationGoal,
        deadline: Timestamp,
    ) -> Result<Self, JointSubmissionError<D::Error>> {
        let dispatch_before = token.evidence().validity().expires_at();
        Self::submit_checked(device, token, verifier, goal, deadline, |_| {
            Ok(dispatch_before)
        })
    }

    /// Uses the same clock sample for flight validation and trusted owner admission.
    pub(super) fn submit_checked<D: JointDevice>(
        device: &mut D,
        token: PermittedAction<JointAction>,
        verifier: JointVerifier,
        goal: JointVerificationGoal,
        deadline: Timestamp,
        admit: impl FnOnce(Timestamp) -> Result<Timestamp, JointFlightError>,
    ) -> Result<Self, JointSubmissionError<D::Error>> {
        let evidence = token.evidence();
        if evidence.scope().device_id() != device.id() || verifier.device_id() != device.id() {
            return Err(JointSubmissionError::Contract(JointFlightError::Identity));
        }
        if let JointVerificationGoal::Arrive(target) = goal {
            if target < verifier.limits().minimum() || target > verifier.limits().maximum() {
                return Err(JointSubmissionError::Contract(
                    JointFlightError::Verification(JointVerificationError::TargetOutsideEnvelope),
                ));
            }
        }
        let at = device
            .execution_timestamp()
            .map_err(JointSubmissionError::Device)?;
        at.checked_duration_since(evidence.used_at())
            .map_err(|error| JointSubmissionError::Contract(JointFlightError::Time(error)))?;
        if at.as_nanos() >= evidence.validity().expires_at().as_nanos() {
            return Err(JointSubmissionError::Contract(JointFlightError::Expired));
        }
        let remaining = deadline
            .checked_duration_since(at)
            .map_err(|error| JointSubmissionError::Contract(JointFlightError::Time(error)))?;
        if remaining.is_zero() {
            return Err(JointSubmissionError::Contract(
                JointFlightError::InvalidDeadline,
            ));
        }
        let dispatch_before = admit(at).map_err(JointSubmissionError::Contract)?;
        if !dispatch_before
            .checked_duration_since(at)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(JointSubmissionError::Contract(
                JointFlightError::AdmissionExpired,
            ));
        }
        let dispatch_before =
            if dispatch_before.as_nanos() < evidence.validity().expires_at().as_nanos() {
                dispatch_before
            } else {
                evidence.validity().expires_at()
            };
        let command =
            kinetra_core::JointCommandEvidence::new(*token.action(), evidence, dispatch_before)
                .map_err(|error| {
                    JointSubmissionError::Contract(JointFlightError::CommandEvidence(error))
                })?;
        device
            .submit_before(token, dispatch_before)
            .map_err(|error| JointSubmissionError::OwnerAdmission {
                attempt: JointAdmissionAttempt {
                    action_id: command.permit().action_id(),
                    attempted_at: at,
                    completion_deadline: deadline,
                },
                error,
            })?;
        Ok(Self {
            command,
            submitted_at: at,
            latest_at: at,
            completion: None,
            completion_received_at: None,
            verification: None,
            verifier,
            goal,
            phase: JointFlightPhase::AwaitingCompletion,
            deadline,
            timeout: None,
        })
    }

    /// Returns the current local phase without accessing the device.
    #[must_use]
    pub const fn phase(&self) -> JointFlightPhase {
        self.phase
    }
    /// Returns exact typed preparation evidence without exposing an executable token.
    #[must_use]
    pub const fn command_evidence(&self) -> kinetra_core::JointCommandEvidence {
        self.command
    }
    /// Returns the exact candidate transferred to the owner.
    #[must_use]
    pub const fn action(&self) -> JointAction {
        self.command.action()
    }
    /// Returns immutable permit and command-safety evidence.
    #[must_use]
    pub const fn evidence(&self) -> PermittedActionEvidence {
        self.command.permit()
    }
    /// Returns the sampled submission-entry time, never a fabricated write time.
    #[must_use]
    pub const fn submitted_at(&self) -> Timestamp {
        self.submitted_at
    }
    /// Returns the retained exclusive owner dispatch deadline, independent of ACK time.
    #[must_use]
    pub const fn dispatch_before(&self) -> Timestamp {
        self.command.dispatch_before()
    }
    /// Returns the exclusive completion deadline for this flight.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.deadline
    }
    /// Returns the exact owner completion after successful validation.
    #[must_use]
    pub const fn completion(&self) -> Option<JointDeviceCompletion> {
        self.completion
    }
    /// Returns the actual validated reception time of the retained owner result.
    /// Distinct from physical dispatch/ACK and later observation/supervision times.
    /// Rejected completions never set or replace this value.
    #[must_use]
    pub const fn completion_received_at(&self) -> Option<Timestamp> {
        self.completion_received_at
    }
    /// Returns the most recent coherent physical comparison, including mismatch.
    #[must_use]
    pub const fn verification(&self) -> Option<JointVerification> {
        self.verification
    }

    /// Returns the latched first timeout, including after a late owner completion.
    #[must_use]
    pub const fn timeout(&self) -> Option<JointFlightTimeout> {
        self.timeout
    }

    /// Checks the explicit completion deadline with one bounded local operation.
    ///
    /// The execution owner must call this on its bounded cadence even with no
    /// ACK/observation traffic, and use its independently reserved Stop path when
    /// a timeout is returned. This method never sends a command or invents an ACK.
    /// Completed/failed/suppressed flights do not acquire a new timeout.
    ///
    /// # Errors
    /// Rejects foreign/backdated supervision clocks without modifying evidence.
    pub fn check_deadline(
        &mut self,
        at: Timestamp,
    ) -> Result<Option<JointFlightTimeout>, JointFlightError> {
        at.checked_duration_since(self.latest_at)
            .map_err(JointFlightError::Time)?;
        self.latest_at = at;
        if self.timeout.is_none()
            && matches!(
                self.phase,
                JointFlightPhase::AwaitingCompletion | JointFlightPhase::AwaitingObservation
            )
            && at.as_nanos() >= self.deadline.as_nanos()
        {
            self.timeout = Some(JointFlightTimeout {
                action_id: self.command.permit().action_id(),
                deadline: self.deadline,
                detected_at: at,
                phase: self.phase,
            });
            self.phase = JointFlightPhase::TimedOut;
        }
        Ok(self.timeout)
    }

    /// Accepts one routed owner completion at its actual reception time.
    ///
    /// # Errors
    /// Rejects duplicate/foreign/backdated evidence or an ACK at expired dispatch.
    /// Failure leaves this flight unchanged; the caller must retain the original
    /// completion for retry or fault recording rather than repolling and losing it.
    pub fn accept_completion(
        &mut self,
        completion: JointDeviceCompletion,
        received_at: Timestamp,
    ) -> Result<JointFlightPhase, JointFlightError> {
        if self.completion.is_some()
            || !matches!(
                self.phase,
                JointFlightPhase::AwaitingCompletion | JointFlightPhase::TimedOut
            )
        {
            return Err(JointFlightError::WrongPhase(self.phase));
        }
        received_at
            .checked_duration_since(self.latest_at)
            .map_err(JointFlightError::Time)?;
        let (id, occurred_at, phase) = match completion {
            JointDeviceCompletion::Acknowledged(ack) => {
                if ack.device_id() != self.command.permit().scope().device_id()
                    || ack.execution_id() != self.command.permit().subject().execution_id()
                    || ack.intent_id() != self.command.permit().subject().intent_id()
                {
                    return Err(JointFlightError::Identity);
                }
                ack.dispatched_at()
                    .checked_duration_since(self.submitted_at)
                    .map_err(JointFlightError::Time)?;
                if ack.dispatched_at().as_nanos()
                    >= self.command.permit().validity().expires_at().as_nanos()
                    || ack.dispatched_at().as_nanos() >= self.command.dispatch_before().as_nanos()
                {
                    return Err(JointFlightError::Expired);
                }
                (
                    ack.action_id(),
                    ack.acknowledged_at(),
                    JointFlightPhase::AwaitingObservation,
                )
            }
            JointDeviceCompletion::Failed {
                action_id,
                detected_at,
                ..
            } => (action_id, detected_at, JointFlightPhase::Failed),
            JointDeviceCompletion::Superseded {
                action_id,
                superseded_at,
            } => (action_id, superseded_at, JointFlightPhase::Superseded),
        };
        if id != self.command.permit().action_id() {
            return Err(JointFlightError::Identity);
        }
        occurred_at
            .checked_duration_since(self.submitted_at)
            .map_err(JointFlightError::Time)?;
        received_at
            .checked_duration_since(occurred_at)
            .map_err(JointFlightError::Time)?;
        self.check_deadline(received_at)?;
        self.completion = Some(completion);
        self.completion_received_at = Some(received_at);
        self.latest_at = received_at;
        if self.timeout.is_none() {
            self.phase = phase;
        }
        Ok(self.phase)
    }

    /// Compares fresh source-owned feedback after this flight's exact ACK.
    /// A coherent mismatch stays awaiting observation; it is not terminal success.
    /// A velocity flight also remains open even if its observation matches: only
    /// a separately acknowledged explicit Stop can establish a terminal receipt.
    ///
    /// # Errors
    /// Rejects missing ACK, time regression, changed source/generation, lower
    /// version, conflicting same-version data or invalid verification evidence.
    /// Rejected observations leave the accepted physical evidence unchanged.
    /// A deadline violation still latches its independent timeout evidence.
    pub fn observe(
        &mut self,
        state: JointState,
        at: Timestamp,
    ) -> Result<JointVerification, JointFlightError> {
        if let Some(timeout) = self.timeout {
            return Err(JointFlightError::TimedOut(timeout));
        }
        if self.phase != JointFlightPhase::AwaitingObservation {
            return Err(JointFlightError::WrongPhase(self.phase));
        }
        at.checked_duration_since(self.latest_at)
            .map_err(JointFlightError::Time)?;
        if at.as_nanos() >= self.deadline.as_nanos() {
            if let Some(timeout) = self.check_deadline(at)? {
                return Err(JointFlightError::TimedOut(timeout));
            }
        }
        let command = self.command.permit().command_evaluation();
        if state.source() != command.state_source() || state.version() < command.state_version() {
            return Err(JointFlightError::StateLineage);
        }
        if let Some(previous) = self.verification {
            let previous = previous.state();
            if state.version() < previous.version()
                || (state.version() == previous.version() && state != previous)
                || state
                    .observation()
                    .observed_at()
                    .checked_duration_since(previous.observation().observed_at())
                    .is_err()
            {
                return Err(JointFlightError::StateLineage);
            }
        }
        let Some(JointDeviceCompletion::Acknowledged(ack)) = self.completion else {
            return Err(JointFlightError::WrongPhase(self.phase));
        };
        let proof = self
            .verifier
            .verify(self.goal, ack, state, at)
            .map_err(JointFlightError::Verification)?;
        self.latest_at = at;
        self.verification = Some(proof);
        if self.command.action() == JointAction::Stop
            && proof.conclusion() == VerificationConclusion::Verified
        {
            self.phase = JointFlightPhase::Verified;
        }
        Ok(proof)
    }

    /// Forms a successful receipt from this flight's exact immutable evidence.
    ///
    /// # Errors
    /// Rejects unfinished/failed/suppressed flights or invalid receipt chronology.
    pub fn receipt(
        &self,
        recorded_at: Timestamp,
    ) -> Result<ExecutionReceipt<JointObservation, JointVerification>, JointFlightError> {
        if self.phase != JointFlightPhase::Verified {
            return Err(JointFlightError::WrongPhase(self.phase));
        }
        let Some(proof) = self.verification else {
            return Err(JointFlightError::WrongPhase(self.phase));
        };
        proof
            .into_receipt(self.command.permit(), recorded_at)
            .map_err(JointFlightError::Receipt)
    }
}
