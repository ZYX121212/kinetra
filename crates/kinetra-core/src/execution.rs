use crate::{
    ActionId, AuthorityGrant, AuthorityId, CapabilityId, DeviceId, ExecutionId, IntentId,
    IntentSafetyDecision, PrincipalId, ResourceLease, ResourceLeaseError, SafetyApprovedAction,
    SafetyEvaluation, SafetyFinding, Timestamp,
};

mod error;

pub use error::{
    PermitCreationError, PermitDispatchError, PermitDispatchTimeRelation, PermitEvidenceError,
    PermitTimeRelation, PermitUseError,
};

/// Bounded behavior required when the execution owner is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrphanBehavior {
    /// Request a controlled stop through the device's bounded stop path.
    ControlledStop,
    /// Hold the last verified safe position when the device supports it.
    HoldPosition,
    /// Enter a device-specific safe standing posture.
    SafeStand,
    /// Remove commanded torque through an appropriate lower-level mechanism.
    TorqueOff,
    /// Transfer control only through a separately authorized operator path.
    OperatorTakeover,
}

/// Stable runtime cause that requires an execution's bounded fallback path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FallbackTrigger {
    /// Retained World selection failed an owner-local execution precondition.
    WorldPrecondition,
    /// A declared model fallback policy could not produce a candidate.
    PolicyFailure,
    /// Command safety interrupted the current policy candidate.
    CommandSafety,
    /// The owning session lease expired without a valid heartbeat.
    WatchdogExpired,
    /// Ordinary actions reached the permit use reserved for bounded stop.
    PermitReserve,
    /// The execution deadline expired before verified completion.
    DeadlineExceeded,
    /// A latched emergency-stop input interrupted active execution.
    EmergencyStop,
    /// An authorized lifecycle cancellation required bounded stop.
    Cancellation,
    /// Local execution evidence approached its bounded retention limit.
    RecordingDegraded,
    /// A resource lease expired before the execution settled.
    ResourceLeaseExpired,
}

/// Physical disposition selected for one authorized cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancellationDisposition {
    /// A new controlled-stop fallback must be dispatched.
    ControlledStop,
    /// A previously dispatched ordinary stop becomes the cancellation fallback.
    AdoptedStop {
        /// Existing stop action whose observation and verification will finish cancellation.
        action_id: ActionId,
    },
    /// A stronger or earlier fallback is already awaiting physical verification.
    AlreadyStopping,
}

/// Validated finite number of actions that a permit may authorize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermitUseLimit(u32);

impl PermitUseLimit {
    /// Creates a non-zero permit use limit.
    ///
    /// # Errors
    ///
    /// Returns [`PermitCreationError::ZeroUseLimit`] when `value` is zero.
    pub const fn new(value: u32) -> Result<Self, PermitCreationError> {
        if value == 0 {
            Err(PermitCreationError::ZeroUseLimit)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the maximum number of authorized actions.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Identity and causal intent bound to an execution permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermitSubject {
    authority: AuthorityId,
    execution: ExecutionId,
    intent: IntentId,
    principal: PrincipalId,
}

impl PermitSubject {
    /// Creates the subject of a permit.
    #[must_use]
    pub const fn new(
        execution_id: ExecutionId,
        intent_id: IntentId,
        principal_id: PrincipalId,
        authority_id: AuthorityId,
    ) -> Self {
        Self {
            authority: authority_id,
            execution: execution_id,
            intent: intent_id,
            principal: principal_id,
        }
    }

    /// Returns the end-to-end execution identifier.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution
    }

    /// Returns the accepted intent identifier.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent
    }

    /// Returns the principal whose authority was accepted.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal
    }

    /// Returns the authority decision that granted the permit.
    #[must_use]
    pub const fn authority_id(self) -> AuthorityId {
        self.authority
    }
}

/// Capability and device boundary within which a permit may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermitScope {
    capability_id: CapabilityId,
    device_id: DeviceId,
    orphan_behavior: OrphanBehavior,
}

impl PermitScope {
    /// Creates a device-scoped capability grant.
    #[must_use]
    pub const fn new(
        capability_id: CapabilityId,
        device_id: DeviceId,
        orphan_behavior: OrphanBehavior,
    ) -> Self {
        Self {
            capability_id,
            device_id,
            orphan_behavior,
        }
    }

    /// Returns the authorized capability.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }

    /// Returns the only device within the scope.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns the required behavior when execution becomes orphaned.
    #[must_use]
    pub const fn orphan_behavior(self) -> OrphanBehavior {
        self.orphan_behavior
    }
}

/// Half-open time interval and finite use count of an execution permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermitValidity {
    expires_at: Timestamp,
    issued_at: Timestamp,
    use_limit: PermitUseLimit,
}

impl PermitValidity {
    /// Creates a validity interval `[issued_at, expires_at)`.
    ///
    /// # Errors
    ///
    /// Returns [`PermitCreationError::InvalidValidity`] for mixed clocks or
    /// backwards time, or [`PermitCreationError::EmptyValidity`] when both
    /// timestamps are equal.
    pub fn new(
        issued_at: Timestamp,
        expires_at: Timestamp,
        use_limit: PermitUseLimit,
    ) -> Result<Self, PermitCreationError> {
        let duration = expires_at
            .checked_duration_since(issued_at)
            .map_err(PermitCreationError::InvalidValidity)?;
        if duration.is_zero() {
            return Err(PermitCreationError::EmptyValidity);
        }

        Ok(Self {
            expires_at,
            issued_at,
            use_limit,
        })
    }

    /// Returns when the permit becomes usable.
    #[must_use]
    pub const fn issued_at(self) -> Timestamp {
        self.issued_at
    }

    /// Returns the exclusive expiration deadline.
    #[must_use]
    pub const fn expires_at(self) -> Timestamp {
        self.expires_at
    }

    /// Returns the initial finite use limit.
    #[must_use]
    pub const fn use_limit(self) -> PermitUseLimit {
        self.use_limit
    }
}

/// State and intent-safety evidence on which a permit was issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermitStateEvidence {
    evaluation: SafetyEvaluation,
    finding: Option<SafetyFinding>,
}

impl PermitStateEvidence {
    /// Extracts evidence only from a permitted intent-safety decision.
    ///
    /// # Errors
    ///
    /// Returns [`PermitEvidenceError::IntentRejected`] when intent safety did
    /// not permit an intent value to proceed.
    pub const fn from_intent_decision<I>(
        decision: &IntentSafetyDecision<I>,
    ) -> Result<Self, PermitEvidenceError> {
        match decision {
            IntentSafetyDecision::Allow { evaluation, .. } => Ok(Self {
                evaluation: *evaluation,
                finding: None,
            }),
            IntentSafetyDecision::Clamp { finding, .. } => Ok(Self {
                evaluation: finding.evaluation(),
                finding: Some(*finding),
            }),
            IntentSafetyDecision::Reject { finding } => {
                Err(PermitEvidenceError::IntentRejected(*finding))
            }
        }
    }

    /// Returns the state and time used by intent safety.
    #[must_use]
    pub const fn evaluation(self) -> SafetyEvaluation {
        self.evaluation
    }

    /// Returns the finding when intent safety clamped the proposal.
    #[must_use]
    pub const fn finding(self) -> Option<SafetyFinding> {
        self.finding
    }
}

/// A scoped, expiring, finite-use grant for one physical execution.
///
/// This type is deliberately not `Clone`: its remaining-use counter has one
/// authoritative owner and cannot be forked into independently usable copies.
#[derive(Debug, PartialEq, Eq)]
pub struct ExecutionPermit {
    evidence: PermitStateEvidence,
    remaining_uses: u32,
    resource_lease: Option<ResourceLease>,
    scope: PermitScope,
    subject: PermitSubject,
    validity: PermitValidity,
}

impl ExecutionPermit {
    /// Issues an execution permit from accepted authority and intent evidence.
    ///
    /// # Errors
    ///
    /// Returns [`PermitCreationError::InvalidEvidenceTime`] when issuance uses
    /// another clock or occurs before intent-safety or authority evaluation, or
    /// when permit validity exceeds the accepted authority deadline.
    pub fn issue(
        execution_id: ExecutionId,
        intent_id: IntentId,
        authority: AuthorityGrant,
        orphan_behavior: OrphanBehavior,
        validity: PermitValidity,
        evidence: PermitStateEvidence,
    ) -> Result<Self, PermitCreationError> {
        Self::issue_internal(
            execution_id,
            intent_id,
            authority,
            orphan_behavior,
            validity,
            evidence,
            None,
        )
    }

    /// Issues a permit covered by a finite resource lease owned by the same
    /// execution.
    ///
    /// # Errors
    ///
    /// Returns [`PermitCreationError::ResourceExecutionMismatch`] when the
    /// lease belongs to another execution, or
    /// [`PermitCreationError::ResourceValidityMismatch`] when the permit
    /// interval is not contained by the lease interval.
    pub fn issue_with_resource(
        execution_id: ExecutionId,
        intent_id: IntentId,
        authority: AuthorityGrant,
        orphan_behavior: OrphanBehavior,
        validity: PermitValidity,
        evidence: PermitStateEvidence,
        resource_lease: ResourceLease,
    ) -> Result<Self, PermitCreationError> {
        Self::issue_internal(
            execution_id,
            intent_id,
            authority,
            orphan_behavior,
            validity,
            evidence,
            Some(resource_lease),
        )
    }

    fn issue_internal(
        execution_id: ExecutionId,
        intent_id: IntentId,
        authority: AuthorityGrant,
        orphan_behavior: OrphanBehavior,
        validity: PermitValidity,
        evidence: PermitStateEvidence,
        resource_lease: Option<ResourceLease>,
    ) -> Result<Self, PermitCreationError> {
        validity
            .issued_at()
            .checked_duration_since(evidence.evaluation().evaluated_at())
            .map_err(PermitCreationError::InvalidEvidenceTime)?;
        let authority_evaluation = authority.evaluation();
        validity
            .issued_at()
            .checked_duration_since(authority_evaluation.evaluated_at())
            .map_err(PermitCreationError::InvalidAuthorityTime)?;
        if validity.expires_at().as_nanos() > authority_evaluation.valid_until().as_nanos() {
            return Err(PermitCreationError::ExceedsAuthorityValidity {
                authority_valid_until: authority_evaluation.valid_until(),
                permit_expires_at: validity.expires_at(),
            });
        }
        let subject = PermitSubject::new(
            execution_id,
            intent_id,
            authority_evaluation.principal_id(),
            authority_evaluation.authority_id(),
        );
        let scope = PermitScope::new(
            authority_evaluation.capability_id(),
            authority_evaluation.device_id(),
            orphan_behavior,
        );

        if let Some(lease) = resource_lease {
            if lease.execution_id() != execution_id {
                return Err(PermitCreationError::ResourceExecutionMismatch {
                    execution_id,
                    lease_execution_id: lease.execution_id(),
                });
            }
            validity
                .issued_at()
                .checked_duration_since(lease.granted_at())
                .map_err(|_| PermitCreationError::ResourceValidityMismatch {
                    resource_id: lease.resource_id(),
                    at: validity.issued_at(),
                })?;
            if validity.expires_at().as_nanos() > lease.valid_until().as_nanos() {
                return Err(PermitCreationError::ResourceValidityMismatch {
                    resource_id: lease.resource_id(),
                    at: validity.expires_at(),
                });
            }
        }

        Ok(Self {
            evidence,
            remaining_uses: validity.use_limit().get(),
            resource_lease,
            scope,
            subject,
            validity,
        })
    }

    /// Returns the identity and intent bound to this permit.
    #[must_use]
    pub const fn subject(&self) -> PermitSubject {
        self.subject
    }

    /// Returns the capability and device boundary of this permit.
    #[must_use]
    pub const fn scope(&self) -> PermitScope {
        self.scope
    }

    /// Returns the permit validity contract.
    #[must_use]
    pub const fn validity(&self) -> PermitValidity {
        self.validity
    }

    /// Returns the evidence on which this permit was issued.
    #[must_use]
    pub const fn evidence(&self) -> PermitStateEvidence {
        self.evidence
    }

    /// Returns the finite resource lease bound to this permit, if any.
    #[must_use]
    pub const fn resource_lease(&self) -> Option<ResourceLease> {
        self.resource_lease
    }

    /// Returns the number of actions this permit can still authorize.
    #[must_use]
    pub const fn remaining_uses(&self) -> u32 {
        self.remaining_uses
    }

    /// Consumes one use and binds command-safety approval to this permit.
    ///
    /// Command state may advance beyond the state used to issue the permit, but
    /// it must come from the same owner and never regress in version.
    ///
    /// # Errors
    ///
    /// Returns [`PermitUseError`] when the permit is exhausted or expired, time
    /// evidence is causally invalid, or command safety used an unrelated or
    /// regressed state lineage. Failed authorization never consumes a use.
    pub fn authorize<A>(
        &mut self,
        approved: SafetyApprovedAction<A>,
        used_at: Timestamp,
    ) -> Result<PermittedAction<A>, PermitUseError> {
        if self.remaining_uses == 0 {
            return Err(PermitUseError::Exhausted);
        }

        used_at
            .checked_duration_since(self.validity.issued_at())
            .map_err(|error| PermitUseError::InvalidTime {
                relation: PermitTimeRelation::UseAfterIssuance,
                error,
            })?;
        if used_at.as_nanos() >= self.validity.expires_at().as_nanos() {
            return Err(PermitUseError::Expired {
                expires_at: self.validity.expires_at(),
                used_at,
            });
        }

        if let Some(lease) = self.resource_lease {
            match lease.is_live_at(used_at) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(PermitUseError::ResourceExpired {
                        resource_id: lease.resource_id(),
                        used_at,
                    });
                }
                Err(ResourceLeaseError::InvalidCheckTime(error)) => {
                    return Err(PermitUseError::InvalidResourceTime(error));
                }
            }
        }

        let command_evaluation = approved.evaluation();
        command_evaluation
            .evaluated_at()
            .checked_duration_since(self.validity.issued_at())
            .map_err(|error| PermitUseError::InvalidTime {
                relation: PermitTimeRelation::SafetyAfterIssuance,
                error,
            })?;
        used_at
            .checked_duration_since(command_evaluation.evaluated_at())
            .map_err(|error| PermitUseError::InvalidTime {
                relation: PermitTimeRelation::UseAfterSafety,
                error,
            })?;

        let permit_evaluation = self.evidence.evaluation();
        if command_evaluation.state_source() != permit_evaluation.state_source() {
            return Err(PermitUseError::StateSourceMismatch {
                permit_source: permit_evaluation.state_source(),
                command_source: command_evaluation.state_source(),
            });
        }
        if command_evaluation.state_version() < permit_evaluation.state_version() {
            return Err(PermitUseError::StateVersionRegressed {
                permit_version: permit_evaluation.state_version(),
                command_version: command_evaluation.state_version(),
            });
        }

        self.remaining_uses -= 1;
        Ok(PermittedAction {
            approved,
            permit_evidence: self.evidence,
            resource_lease: self.resource_lease,
            scope: self.scope,
            subject: self.subject,
            used_at,
            validity: self.validity,
        })
    }
}

/// Command-safety approval bound to one valid use of an execution permit.
///
/// Its fields are private; the only normal construction path is
/// [`ExecutionPermit::authorize`]. It is deliberately not `Clone`, so one
/// consumed permit use cannot be duplicated into multiple dispatch tokens.
#[derive(Debug, PartialEq, Eq)]
pub struct PermittedAction<A> {
    approved: SafetyApprovedAction<A>,
    permit_evidence: PermitStateEvidence,
    resource_lease: Option<ResourceLease>,
    scope: PermitScope,
    subject: PermitSubject,
    used_at: Timestamp,
    validity: PermitValidity,
}

impl<A> PermittedAction<A> {
    /// Borrows the final action accepted by command safety.
    #[must_use]
    pub const fn action(&self) -> &A {
        self.approved.action()
    }

    /// Returns the candidate action identifier.
    #[must_use]
    pub const fn action_id(&self) -> crate::ActionId {
        self.approved.action_id()
    }

    /// Returns command-safety evidence for the final action.
    #[must_use]
    pub const fn command_evaluation(&self) -> SafetyEvaluation {
        self.approved.evaluation()
    }

    /// Returns the command-safety clamp finding, when present.
    #[must_use]
    pub const fn command_finding(&self) -> Option<SafetyFinding> {
        self.approved.finding()
    }

    /// Returns the identity and intent bound to this action.
    #[must_use]
    pub const fn subject(&self) -> PermitSubject {
        self.subject
    }

    /// Returns the capability and target device bound to this action.
    #[must_use]
    pub const fn scope(&self) -> PermitScope {
        self.scope
    }

    /// Returns when this permit use was consumed.
    #[must_use]
    pub const fn used_at(&self) -> Timestamp {
        self.used_at
    }

    /// Returns immutable causal evidence for receipts and event recording.
    #[must_use]
    pub const fn evidence(&self) -> PermittedActionEvidence {
        PermittedActionEvidence {
            action_id: self.approved.action_id(),
            command_evaluation: self.approved.evaluation(),
            command_finding: self.approved.finding(),
            permit_evidence: self.permit_evidence,
            resource_lease: self.resource_lease,
            scope: self.scope,
            subject: self.subject,
            used_at: self.used_at,
            validity: self.validity,
        }
    }

    /// Binds this single-use token to a physical dispatch instant.
    ///
    /// # Errors
    ///
    /// Returns [`PermitDispatchError`] when dispatch precedes permit use, uses
    /// another clock, or occurs at or after the exclusive permit deadline.
    pub fn authorize_dispatch(
        self,
        dispatched_at: Timestamp,
    ) -> Result<DispatchableAction<A>, PermitDispatchError> {
        dispatched_at
            .checked_duration_since(self.used_at)
            .map_err(|error| PermitDispatchError::InvalidTime {
                relation: PermitDispatchTimeRelation::DispatchAfterUse,
                error,
            })?;
        if dispatched_at.as_nanos() >= self.validity.expires_at().as_nanos() {
            return Err(PermitDispatchError::Expired {
                dispatched_at,
                expires_at: self.validity.expires_at(),
            });
        }
        Ok(DispatchableAction {
            dispatched_at,
            permitted: self,
        })
    }
}

/// Single-use action proven dispatchable inside its permit validity window.
///
/// Its fields are private and it is not `Clone`, so a HAL can only receive a
/// token whose concrete dispatch instant was causally and temporally validated.
#[derive(Debug, PartialEq, Eq)]
pub struct DispatchableAction<A> {
    dispatched_at: Timestamp,
    permitted: PermittedAction<A>,
}

impl<A> DispatchableAction<A> {
    /// Borrows the final action accepted by command safety.
    #[must_use]
    pub const fn action(&self) -> &A {
        self.permitted.action()
    }

    /// Returns the candidate action identifier.
    #[must_use]
    pub const fn action_id(&self) -> ActionId {
        self.permitted.action_id()
    }

    /// Returns the identity and intent bound to this action.
    #[must_use]
    pub const fn subject(&self) -> PermitSubject {
        self.permitted.subject()
    }

    /// Returns the capability and target device bound to this action.
    #[must_use]
    pub const fn scope(&self) -> PermitScope {
        self.permitted.scope()
    }

    /// Returns when the finite permit use was consumed.
    #[must_use]
    pub const fn used_at(&self) -> Timestamp {
        self.permitted.used_at()
    }

    /// Returns the physical dispatch instant validated against permit expiry.
    #[must_use]
    pub const fn dispatched_at(&self) -> Timestamp {
        self.dispatched_at
    }

    /// Returns immutable permit and command evidence for recording.
    #[must_use]
    pub const fn evidence(&self) -> PermittedActionEvidence {
        self.permitted.evidence()
    }
}

/// Immutable permit and command-safety evidence retained across dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PermittedActionEvidence {
    action_id: crate::ActionId,
    command_evaluation: SafetyEvaluation,
    command_finding: Option<SafetyFinding>,
    permit_evidence: PermitStateEvidence,
    resource_lease: Option<ResourceLease>,
    scope: PermitScope,
    subject: PermitSubject,
    used_at: Timestamp,
    validity: PermitValidity,
}

impl PermittedActionEvidence {
    /// Returns the action identifier.
    #[must_use]
    pub const fn action_id(self) -> crate::ActionId {
        self.action_id
    }

    /// Returns command-safety state and time evidence.
    #[must_use]
    pub const fn command_evaluation(self) -> SafetyEvaluation {
        self.command_evaluation
    }

    /// Returns the command-safety clamp finding, when present.
    #[must_use]
    pub const fn command_finding(self) -> Option<SafetyFinding> {
        self.command_finding
    }

    /// Returns the intent-safety evidence used for permit issuance.
    #[must_use]
    pub const fn permit_evidence(self) -> PermitStateEvidence {
        self.permit_evidence
    }

    /// Returns the finite resource lease carried by this action evidence.
    #[must_use]
    pub const fn resource_lease(self) -> Option<ResourceLease> {
        self.resource_lease
    }

    /// Returns the capability and target-device scope.
    #[must_use]
    pub const fn scope(self) -> PermitScope {
        self.scope
    }

    /// Returns the execution identity and intent subject.
    #[must_use]
    pub const fn subject(self) -> PermitSubject {
        self.subject
    }

    /// Returns when the finite permit use was consumed.
    #[must_use]
    pub const fn used_at(self) -> Timestamp {
        self.used_at
    }

    /// Returns the validity contract under which the action was authorized.
    #[must_use]
    pub const fn validity(self) -> PermitValidity {
        self.validity
    }
}

#[cfg(test)]
mod tests;
