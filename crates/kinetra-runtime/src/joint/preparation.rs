//! One checked Skill request becomes exactly one primary and one reserved Stop.

use super::{
    JointExecutionWatchdog, JointSafetyRuntime, JointSkillRequest, JointSkillRequestError,
    JointVerifier, JointWatchdogConfigError,
};
use crate::CapabilityRegistry;
use kinetra_core::{
    ActionId, AuthorityGrant, CommandBlocked, ExecutionPermit, JointAction, JointState,
    OrphanBehavior, PermitCreationError, PermitEvidenceError, PermitStateEvidence, PermitUseError,
    PermitUseLimit, PermitValidity, PermittedAction, SafetyFinding, TimeError, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Reviewed policy/verifier configuration and two distinct causal action identities.
#[derive(Debug, Clone, Copy)]
pub struct JointPreparationConfig {
    safety: JointSafetyRuntime,
    verifier: JointVerifier,
    primary_id: ActionId,
    stop_id: ActionId,
    stop_budget: Duration,
    stop_reserve_until: Option<Timestamp>,
}
impl JointPreparationConfig {
    /// Binds identical safety/verification envelopes and a finite Stop reserve budget.
    ///
    /// # Errors
    /// Rejects different device/envelope bindings, duplicate action IDs or zero budget.
    pub fn new(
        safety: JointSafetyRuntime,
        verifier: JointVerifier,
        primary_id: ActionId,
        stop_id: ActionId,
        stop_budget: Duration,
    ) -> Result<Self, JointPreparationError> {
        if safety.device_id != verifier.device_id()
            || safety.limits != verifier.limits()
            || primary_id == stop_id
            || stop_budget.is_zero()
        {
            return Err(JointPreparationError::Configuration);
        }
        Ok(Self {
            safety,
            verifier,
            primary_id,
            stop_id,
            stop_budget,
            stop_reserve_until: None,
        })
    }
    /// Reserves Stop authority through an explicit future deadline for renewals.
    /// Preparation checks this against the initial lease plus Stop budget and
    /// accepted authority. It never extends primary dispatch or holding validity.
    /// Without this setting the reserve covers only the initial lease plus budget.
    #[must_use]
    pub const fn with_stop_reservation_until(mut self, until: Timestamp) -> Self {
        self.stop_reserve_until = Some(until);
        self
    }
    fn stop_expiry(self, lease: crate::SessionLease) -> Result<Timestamp, JointPreparationError> {
        let minimum = lease
            .valid_until()
            .checked_add(self.stop_budget)
            .map_err(JointPreparationError::Time)?;
        if let Some(until) = self.stop_reserve_until {
            until
                .checked_duration_since(minimum)
                .map_err(JointPreparationError::Time)?;
            Ok(until)
        } else {
            Ok(minimum)
        }
    }
}

/// Immutable preparation record for a primary and its independently reserved Stop.
///
/// This copy contains no dispatch token or device handle. It proves what the
/// trusted preparation path retained, not queue admission, a physical write or
/// successful completion. Recording/export remains the execution owner's task.
#[derive(Debug, Clone, Copy)]
pub struct JointPreparationEvidence {
    request: JointSkillRequest,
    authority: kinetra_core::AuthorityEvaluation,
    state: JointState,
    prepared_at: Timestamp,
    config: JointPreparationConfig,
    primary: kinetra_core::JointCommandEvidence,
    stop: kinetra_core::JointCommandEvidence,
}
impl JointPreparationEvidence {
    /// Generates the thirteen preparation events from retained trusted evidence.
    ///
    /// The owner supplies the identity of the configured policy implementation.
    /// No timestamps, permits or state values are reconstructed from later state.
    /// Iteration has fixed work and allocates nothing. These events describe
    /// preparation only: submission, actual dispatch, feedback, renewal and
    /// settlement must be recorded separately at their transitions. Event IDs,
    /// episode sequences and recording timestamps belong to the owner recorder.
    #[must_use]
    pub fn events(
        self,
        policy_id: kinetra_core::PolicyId,
    ) -> impl ExactSizeIterator<Item = kinetra_core::ExecutionEventPayload> {
        use kinetra_core::ExecutionEventPayload as Event;
        let proposal = self.request.proposal();
        let permit = self.primary.permit();
        let lease = self.request.lease();
        (0..13).map(move |index| match index {
            0 => Event::SkillInvoked {
                invocation_id: proposal.invocation_id(),
                intent_id: proposal.intent_id(),
                skill_id: proposal.skill_id(),
                revision: proposal.revision(),
                principal_id: proposal.principal_id(),
                session_id: proposal.session_id(),
                capability_id: proposal.capability_id(),
                invoked_at: proposal.invoked_at(),
                deadline: proposal.deadline(),
            },
            1 => Event::CapabilityEvaluated {
                invocation_id: proposal.invocation_id(),
                availability: proposal.availability(),
            },
            2 => Event::JointIntentProposed { proposal },
            3 => Event::Requested {
                intent_id: proposal.intent_id(),
                principal_id: proposal.principal_id(),
                capability_id: proposal.capability_id(),
                device_id: self.request.device_id(),
                requested_at: self.request.requested_at(),
            },
            4 => Event::AuthorityAllowed {
                evaluation: self.authority,
            },
            5 => match permit.permit_evidence().finding() {
                Some(finding) => Event::IntentClamped { finding },
                None => Event::IntentAllowed {
                    evaluation: permit.permit_evidence().evaluation(),
                },
            },
            6 => Event::PermitIssued {
                subject: permit.subject(),
                scope: permit.scope(),
                validity: permit.validity(),
                evidence: permit.permit_evidence(),
                resource_lease: permit.resource_lease(),
            },
            7 => Event::WatchdogArmed {
                session_id: lease.session_id(),
                heartbeat_at: lease.heartbeat_at(),
                valid_until: lease.valid_until(),
                armed_at: self.prepared_at,
            },
            8 => Event::PolicyProduced {
                action_id: permit.action_id(),
                policy_id,
                produced_at: self.prepared_at,
                state_source: self.state.source(),
                state_version: self.state.version(),
            },
            9 => match permit.command_finding() {
                Some(finding) => Event::CommandClamped {
                    action_id: permit.action_id(),
                    finding,
                },
                None => Event::CommandAllowed {
                    action_id: permit.action_id(),
                    evaluation: permit.command_evaluation(),
                },
            },
            10 => Event::PermitUsed {
                evidence: permit,
                remaining_uses: 0,
            },
            11 => Event::JointCommandPrepared {
                command: self.primary,
            },
            _ => self.stop_reservation(),
        })
    }

    /// Returns a reservation event binding the preauthorized Stop to its primary.
    /// This payload does not report submission, dispatch or a physical outcome.
    #[must_use]
    pub const fn stop_reservation(self) -> kinetra_core::ExecutionEventPayload {
        kinetra_core::ExecutionEventPayload::JointStopReserved {
            primary_action_id: self.primary.permit().action_id(),
            stop: self.stop,
        }
    }
    /// Returns the semantic request revalidated during preparation.
    #[must_use]
    pub const fn request(self) -> JointSkillRequest {
        self.request
    }
    /// Returns accepted authority evidence, not an authentication decision.
    #[must_use]
    pub const fn authority(self) -> kinetra_core::AuthorityEvaluation {
        self.authority
    }
    /// Returns the exact measured state used by intent and both command checks.
    #[must_use]
    pub const fn state(self) -> JointState {
        self.state
    }
    /// Returns preparation time, independent of later submission or ACK times.
    #[must_use]
    pub const fn prepared_at(self) -> Timestamp {
        self.prepared_at
    }
    /// Returns the commissioned safety configuration used for the decisions.
    #[must_use]
    pub const fn safety(self) -> JointSafetyRuntime {
        self.config.safety
    }
    /// Returns the configured measured-outcome comparator.
    #[must_use]
    pub const fn verifier(self) -> JointVerifier {
        self.config.verifier
    }
    /// Returns the independent reserved Stop completion budget.
    #[must_use]
    pub const fn stop_budget(self) -> Duration {
        self.config.stop_budget
    }
    /// Returns the primary action and exact consumed permit-use evidence.
    #[must_use]
    pub const fn primary(self) -> kinetra_core::JointCommandEvidence {
        self.primary
    }
    /// Returns the independently authorized Stop before any later submission.
    #[must_use]
    pub const fn stop(self) -> kinetra_core::JointCommandEvidence {
        self.stop
    }
}

/// Unique prepared primary token and independently authorized supervised Stop.
///
/// Preparation performs no device access. The trusted owner consumes it through
/// `JointExecution::start`, routes completions and supplies feedback. Authentication, exclusive resource ownership and invocation deduplication
/// must already be established by that owner; this type does not grant those rights.
#[derive(Debug)]
pub struct PreparedJointExecution {
    evidence: JointPreparationEvidence,
    primary: PermittedAction<JointAction>,
    watchdog: JointExecutionWatchdog,
}
impl PreparedJointExecution {
    /// Rechecks semantic scope, binds accepted authority, evaluates intent and
    /// policy, independently checks both commands and creates two single-use permits.
    ///
    /// Primary validity cannot exceed proposal, session or safety holding expiry.
    /// Stop authority must cover session expiry plus its reserved completion budget.
    /// No token escapes if any preparation stage fails.
    ///
    /// # Errors
    /// Rejects stale or rebound semantic scope, mismatched authority, invalid state,
    /// unsafe intent/command, insufficient authority validity or watchdog configuration.
    pub fn prepare(
        request: JointSkillRequest,
        capabilities: &CapabilityRegistry,
        authority: AuthorityGrant,
        state: JointState,
        at: Timestamp,
        config: JointPreparationConfig,
    ) -> Result<Self, JointPreparationError> {
        at.checked_duration_since(request.requested_at())
            .map_err(JointPreparationError::Time)?;
        let fresh =
            JointSkillRequest::from_proposal(request.proposal(), capabilities, request.lease(), at)
                .map_err(JointPreparationError::Request)?;
        let grant = authority.evaluation();
        let proposal = request.proposal();
        if fresh.device_id() != request.device_id()
            || request.device_id() != config.safety.device_id
            || grant.device_id() != request.device_id()
            || grant.principal_id() != proposal.principal_id()
            || grant.capability_id() != proposal.capability_id()
        {
            return Err(JointPreparationError::AuthorityScope);
        }
        let intent = *proposal.intent();
        let decision = config.safety.evaluate_intent(state, at, intent);
        let evidence = PermitStateEvidence::from_intent_decision(&decision)
            .map_err(JointPreparationError::Intent)?;
        let candidate = config
            .safety
            .policy_action(state, at, intent)
            .map_err(JointPreparationError::Policy)?;
        let approved = config
            .safety
            .evaluate_command(state, at, candidate)
            .into_approved(config.primary_id)
            .map_err(JointPreparationError::Command)?;
        let stop = config
            .safety
            .evaluate_command(state, at, JointAction::Stop)
            .into_approved(config.stop_id)
            .map_err(JointPreparationError::Command)?;
        let mut primary_expiry = at
            .checked_add(config.safety.maximum_hold())
            .map_err(JointPreparationError::Time)?;
        for bound in [proposal.deadline(), request.lease().valid_until()] {
            if bound.as_nanos() < primary_expiry.as_nanos() {
                primary_expiry = bound;
            }
        }
        let stop_expiry = config.stop_expiry(request.lease())?;
        let issue = |expires| {
            let validity = PermitValidity::new(at, expires, PermitUseLimit::new(1)?)?;
            ExecutionPermit::issue(
                proposal.execution_id(),
                proposal.intent_id(),
                authority,
                OrphanBehavior::ControlledStop,
                validity,
                evidence,
            )
        };
        let mut primary_permit = issue(primary_expiry).map_err(JointPreparationError::Permit)?;
        let mut stop_permit = issue(stop_expiry).map_err(JointPreparationError::Permit)?;
        let primary = primary_permit
            .authorize(approved, at)
            .map_err(JointPreparationError::Use)?;
        let stop = stop_permit
            .authorize(stop, at)
            .map_err(JointPreparationError::Use)?;
        let preparation = JointPreparationEvidence {
            request: fresh,
            authority: grant,
            state,
            prepared_at: at,
            config,
            primary: kinetra_core::JointCommandEvidence::new(
                *primary.action(),
                primary.evidence(),
                primary_expiry,
            )
            .map_err(JointPreparationError::CommandEvidence)?,
            stop: kinetra_core::JointCommandEvidence::new(
                *stop.action(),
                stop.evidence(),
                stop_expiry,
            )
            .map_err(JointPreparationError::CommandEvidence)?,
        };
        let watchdog = JointExecutionWatchdog::new(
            primary.evidence(),
            stop,
            request.lease(),
            config.stop_budget,
            config.verifier,
            config.safety.maximum_hold(),
        )
        .map_err(JointPreparationError::Watchdog)?;
        Ok(Self {
            evidence: preparation,
            primary,
            watchdog,
        })
    }
    /// Returns copyable preparation evidence without consuming either token.
    #[must_use]
    pub const fn evidence(&self) -> JointPreparationEvidence {
        self.evidence
    }
    /// Returns semantic evidence revalidated at preparation time.
    #[must_use]
    pub const fn request(&self) -> JointSkillRequest {
        self.evidence.request()
    }
    /// Transfers the unique primary and its bound reserved-Stop supervisor to the trusted owner.
    #[must_use]
    pub(super) fn into_parts(self) -> (PermittedAction<JointAction>, JointExecutionWatchdog) {
        (self.primary, self.watchdog)
    }
}

/// Named preparation failure before any device queue is accessed.
#[derive(Debug)]
pub enum JointPreparationError {
    /// Prepared command evidence has an incoherent dispatch window.
    CommandEvidence(kinetra_core::JointCommandEvidenceError),
    /// Policy/verifier scope, action IDs or Stop budget are inconsistent.
    Configuration,
    /// Authority, semantic device scope or policy device binding differs.
    AuthorityScope,
    /// Semantic request revalidation failed.
    Request(JointSkillRequestError),
    /// Preparation time or reserve arithmetic is incoherent.
    Time(TimeError),
    /// Intent safety rejected the target or state.
    Intent(PermitEvidenceError),
    /// Policy rejected the input.
    Policy(SafetyFinding),
    /// Independent command safety blocked primary or Stop.
    Command(CommandBlocked),
    /// Finite permit issuance failed.
    Permit(PermitCreationError),
    /// Exact command-to-permit authorization failed.
    Use(PermitUseError),
    /// Reserved supervision could not be prepared.
    Watchdog(JointWatchdogConfigError),
}
impl fmt::Display for JointPreparationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint preparation: {self:?}")
    }
}
impl Error for JointPreparationError {}
