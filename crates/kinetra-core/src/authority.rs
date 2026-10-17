use std::{error::Error, fmt};

use crate::{AuthorityId, CapabilityId, DeviceId, PrincipalId, TimeError, Timestamp};

/// Identity, scope, and validity evaluated by the authority layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AuthorityEvaluation {
    authority: AuthorityId,
    capability: CapabilityId,
    device: DeviceId,
    evaluated_at: Timestamp,
    principal: PrincipalId,
    valid_until: Timestamp,
}

impl AuthorityEvaluation {
    /// Creates an authority evaluation with half-open validity.
    ///
    /// # Errors
    ///
    /// Returns [`AuthorityEvaluationError::InvalidValidity`] for mixed clocks or
    /// backwards time, or [`AuthorityEvaluationError::EmptyValidity`] when the
    /// exclusive deadline equals the evaluation time.
    pub fn new(
        authority_id: AuthorityId,
        principal_id: PrincipalId,
        capability_id: CapabilityId,
        device_id: DeviceId,
        evaluated_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, AuthorityEvaluationError> {
        let duration = valid_until
            .checked_duration_since(evaluated_at)
            .map_err(AuthorityEvaluationError::InvalidValidity)?;
        if duration.is_zero() {
            return Err(AuthorityEvaluationError::EmptyValidity);
        }

        Ok(Self {
            authority: authority_id,
            capability: capability_id,
            device: device_id,
            evaluated_at,
            principal: principal_id,
            valid_until,
        })
    }

    /// Returns the stable authority-decision identifier.
    #[must_use]
    pub const fn authority_id(self) -> AuthorityId {
        self.authority
    }

    /// Returns the evaluated principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal
    }

    /// Returns the evaluated capability.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability
    }

    /// Returns the evaluated target device.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device
    }

    /// Returns when authority was evaluated.
    #[must_use]
    pub const fn evaluated_at(self) -> Timestamp {
        self.evaluated_at
    }

    /// Returns the exclusive authority deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
}

/// Stable category explaining an authority rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthorityReason {
    /// The principal is unknown or disabled.
    PrincipalUnavailable,
    /// The principal is not allowed to request the capability.
    CapabilityNotAllowed,
    /// Current operating mode disallows the requested effect.
    OperatingMode,
    /// The principal's session or lease is invalid.
    SessionInvalid,
    /// The requested device scope is not available to the principal.
    DeviceScopeUnavailable,
}

/// Typed result of evaluating caller authority for one capability and device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthorityDecision {
    /// The evaluated identity and scope may issue bounded permits.
    Allow {
        /// Accepted authority evidence.
        evaluation: AuthorityEvaluation,
    },
    /// No execution permit may be issued from this decision.
    Reject {
        /// Rejected authority evidence.
        evaluation: AuthorityEvaluation,
        /// Stable rejection category.
        reason: AuthorityReason,
    },
}

impl AuthorityDecision {
    /// Consumes an allowed decision into permit-issuance authority.
    ///
    /// # Errors
    ///
    /// Returns [`AuthorityDenied`] with the rejected evidence and reason when
    /// the decision did not grant authority.
    #[allow(clippy::result_large_err)] // Preserve the allocation-free, typed authority boundary.
    pub const fn into_grant(self) -> Result<AuthorityGrant, AuthorityDenied> {
        match self {
            Self::Allow { evaluation } => Ok(AuthorityGrant { evaluation }),
            Self::Reject { evaluation, reason } => Err(AuthorityDenied { evaluation, reason }),
        }
    }
}

/// Accepted authority evidence that can participate in permit issuance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AuthorityGrant {
    evaluation: AuthorityEvaluation,
}

impl AuthorityGrant {
    /// Returns the accepted authority evaluation.
    #[must_use]
    pub const fn evaluation(self) -> AuthorityEvaluation {
        self.evaluation
    }
}

/// Rejected authority evidence that cannot issue a permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorityDenied {
    evaluation: AuthorityEvaluation,
    reason: AuthorityReason,
}

impl AuthorityDenied {
    /// Returns the rejected identity, scope, and time evidence.
    #[must_use]
    pub const fn evaluation(self) -> AuthorityEvaluation {
        self.evaluation
    }

    /// Returns the stable rejection category.
    #[must_use]
    pub const fn reason(self) -> AuthorityReason {
        self.reason
    }
}

impl fmt::Display for AuthorityDenied {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "authority {} rejected principal {} for capability {} on device {}: {:?}",
            self.evaluation.authority_id(),
            self.evaluation.principal_id(),
            self.evaluation.capability_id(),
            self.evaluation.device_id(),
            self.reason
        )
    }
}

impl Error for AuthorityDenied {}

/// Failure to construct coherent authority validity evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorityEvaluationError {
    /// Authority evaluation and deadline use mixed clocks or move backwards.
    InvalidValidity(TimeError),
    /// Authority validity has no usable instant.
    EmptyValidity,
}

impl fmt::Display for AuthorityEvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValidity(error) => {
                write!(formatter, "invalid authority validity: {error}")
            }
            Self::EmptyValidity => formatter.write_str("authority validity interval is empty"),
        }
    }
}

impl Error for AuthorityEvaluationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error) => Some(error),
            Self::EmptyValidity => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn evaluation() -> AuthorityEvaluation {
        AuthorityEvaluation::new(
            AuthorityId::from_u128(1),
            PrincipalId::from_u128(2),
            CapabilityId::from_u128(3),
            DeviceId::from_u128(4),
            time(10),
            time(20),
        )
        .expect("test authority validity is coherent")
    }

    #[test]
    fn test_allow_decision_produces_grant() {
        let evaluation = evaluation();
        let grant = AuthorityDecision::Allow { evaluation }
            .into_grant()
            .expect("allow decision grants authority");

        assert_eq!(grant.evaluation(), evaluation);
    }

    #[test]
    fn test_reject_decision_cannot_produce_grant() {
        let evaluation = evaluation();
        let reason = AuthorityReason::CapabilityNotAllowed;
        let denied = AuthorityDecision::Reject { evaluation, reason }
            .into_grant()
            .expect_err("rejected authority cannot issue permits");

        assert_eq!(denied.evaluation(), evaluation);
        assert_eq!(denied.reason(), reason);
    }

    #[test]
    fn test_evaluation_rejects_empty_validity() {
        assert_eq!(
            AuthorityEvaluation::new(
                AuthorityId::from_u128(1),
                PrincipalId::from_u128(2),
                CapabilityId::from_u128(3),
                DeviceId::from_u128(4),
                time(10),
                time(10),
            ),
            Err(AuthorityEvaluationError::EmptyValidity)
        );
    }
}
