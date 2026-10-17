use std::{error::Error, fmt};

use kinetra_core::{
    CancellationReason, ExecutionEventPayload, ExecutionId, InvocationId, PrincipalId, SessionId,
    SkillRunIdentity, TimeError, Timestamp,
};

/// Renewable half-open ownership lease for a parent skill run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillRunLease {
    identity: SkillRunIdentity,
    issued_at: Timestamp,
    renewed: bool,
    valid_until: Timestamp,
}

impl SkillRunLease {
    /// Creates a lease bounded by the immutable parent deadline.
    ///
    /// # Errors
    ///
    /// Rejects incoherent, empty, already-expired, or over-deadline validity.
    pub fn new(
        identity: SkillRunIdentity,
        issued_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, SkillRunLeaseError> {
        issued_at
            .checked_duration_since(identity.invoked_at())
            .map_err(SkillRunLeaseError::InvalidIssueTime)?;
        let duration = valid_until
            .checked_duration_since(issued_at)
            .map_err(SkillRunLeaseError::InvalidValidity)?;
        if duration.is_zero() {
            return Err(SkillRunLeaseError::EmptyValidity);
        }
        identity
            .deadline()
            .checked_duration_since(valid_until)
            .map_err(SkillRunLeaseError::BeyondParentDeadline)?;
        Ok(Self {
            identity,
            issued_at,
            renewed: false,
            valid_until,
        })
    }

    /// Returns immutable parent identity.
    #[must_use]
    pub const fn identity(self) -> SkillRunIdentity {
        self.identity
    }
    /// Returns when this lease version became authoritative.
    #[must_use]
    pub const fn issued_at(self) -> Timestamp {
        self.issued_at
    }
    /// Returns the exclusive expiry instant.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
    /// Produces exact Copy evidence for the current lease version.
    #[must_use]
    pub fn event(self) -> ExecutionEventPayload {
        let identity = self.identity;
        if self.renewed {
            ExecutionEventPayload::SkillRunLeaseRenewed {
                invocation_id: identity.invocation_id(),
                principal_id: identity.principal_id(),
                session_id: identity.session_id(),
                valid_until: self.valid_until,
                received_at: self.issued_at,
            }
        } else {
            ExecutionEventPayload::SkillRunLeaseIssued {
                invocation_id: identity.invocation_id(),
                principal_id: identity.principal_id(),
                session_id: identity.session_id(),
                valid_until: self.valid_until,
                issued_at: self.issued_at,
            }
        }
    }
    /// Returns whether the lease is live at `now`.
    ///
    /// # Errors
    ///
    /// Returns [`SkillRunLeaseError::InvalidObservationTime`] for an
    /// incomparable or backdated observation.
    pub fn is_live_at(self, now: Timestamp) -> Result<bool, SkillRunLeaseError> {
        now.checked_duration_since(self.issued_at)
            .map_err(SkillRunLeaseError::InvalidObservationTime)?;
        Ok(now.as_nanos() < self.valid_until.as_nanos())
    }

    /// Renews the lease for the exact owning principal and session.
    ///
    /// # Errors
    ///
    /// Rejects wrong ownership, late renewal, non-extending validity, or an
    /// expiry beyond the parent deadline without changing this lease.
    pub fn renew(
        &mut self,
        principal_id: PrincipalId,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), SkillRunLeaseError> {
        if principal_id != self.identity.principal_id() {
            return Err(SkillRunLeaseError::WrongPrincipal);
        }
        if session_id != self.identity.session_id() {
            return Err(SkillRunLeaseError::WrongSession);
        }
        if !self.is_live_at(received_at)? {
            return Err(SkillRunLeaseError::AlreadyExpired);
        }
        let extension = valid_until
            .checked_duration_since(self.valid_until)
            .map_err(SkillRunLeaseError::InvalidRenewalValidity)?;
        if extension.is_zero() {
            return Err(SkillRunLeaseError::NonExtendingRenewal);
        }
        self.identity
            .deadline()
            .checked_duration_since(valid_until)
            .map_err(SkillRunLeaseError::BeyondParentDeadline)?;
        self.issued_at = received_at;
        self.renewed = true;
        self.valid_until = valid_until;
        Ok(())
    }
}

/// Authenticated ordinary parent-cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillPlanCancellationRequest {
    pub(super) root_execution_id: ExecutionId,
    pub(super) invocation_id: InvocationId,
    pub(super) principal_id: PrincipalId,
    pub(super) session_id: SessionId,
    reason: CancellationReason,
    requested_at: Timestamp,
}

impl SkillPlanCancellationRequest {
    /// Creates immutable cancellation evidence.
    #[must_use]
    pub const fn new(
        root_execution_id: ExecutionId,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        reason: CancellationReason,
        requested_at: Timestamp,
    ) -> Self {
        Self {
            root_execution_id,
            invocation_id,
            principal_id,
            session_id,
            reason,
            requested_at,
        }
    }
    /// Returns the requested lifecycle reason.
    #[must_use]
    pub const fn reason(self) -> CancellationReason {
        self.reason
    }
    /// Returns authoritative request time.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Produces exact Copy evidence after the coordinator accepts the request.
    #[must_use]
    pub fn event(self) -> ExecutionEventPayload {
        ExecutionEventPayload::SkillRunCancellationRequested {
            invocation_id: self.invocation_id,
            principal_id: self.principal_id,
            session_id: self.session_id,
            reason: self.reason,
            requested_at: self.requested_at,
        }
    }
}

/// Failure to create, observe, or renew a parent lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillRunLeaseError {
    /// Issuance precedes or uses another clock than invocation.
    InvalidIssueTime(TimeError),
    /// Expiry precedes or uses another clock than issuance.
    InvalidValidity(TimeError),
    /// Lease has no live instant.
    EmptyValidity,
    /// Lease expiry exceeds immutable parent deadline.
    BeyondParentDeadline(TimeError),
    /// Observation precedes or uses another clock than issuance.
    InvalidObservationTime(TimeError),
    /// Renewal principal is not the owner.
    WrongPrincipal,
    /// Renewal session is not the owner.
    WrongSession,
    /// Renewal arrived at or after expiry.
    AlreadyExpired,
    /// New expiry precedes or uses another clock than current expiry.
    InvalidRenewalValidity(TimeError),
    /// Renewal does not extend exclusive validity.
    NonExtendingRenewal,
}

impl fmt::Display for SkillRunLeaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid parent skill lease: {self:?}")
    }
}
impl Error for SkillRunLeaseError {}
