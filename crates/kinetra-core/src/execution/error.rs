use std::{error::Error, fmt};

use crate::{ResourceId, SafetyFinding, StateSourceId, StateVersion, TimeError, Timestamp};

/// Failure to derive permit evidence from intent safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermitEvidenceError {
    /// Intent safety rejected the proposal and exposed no permitted intent.
    IntentRejected(SafetyFinding),
}

impl fmt::Display for PermitEvidenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IntentRejected(finding) => write!(
                formatter,
                "intent rejected by {}: {:?}",
                finding.rule_id(),
                finding.reason()
            ),
        }
    }
}

impl Error for PermitEvidenceError {}

/// Failure to construct an execution permit validity contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermitCreationError {
    /// A permit cannot authorize zero actions.
    ZeroUseLimit,
    /// The validity interval uses mixed clocks or moves backwards.
    InvalidValidity(TimeError),
    /// The exclusive expiration equals the issuance time.
    EmptyValidity,
    /// Issuance time is incomparable with or precedes intent-safety evidence.
    InvalidEvidenceTime(TimeError),
    /// Issuance time is incomparable with or precedes authority evaluation.
    InvalidAuthorityTime(TimeError),
    /// Permit expiration extends beyond accepted authority validity.
    ExceedsAuthorityValidity {
        /// Exclusive authority deadline.
        authority_valid_until: Timestamp,
        /// Requested exclusive permit deadline.
        permit_expires_at: Timestamp,
    },
    /// The resource lease belongs to another physical execution.
    ResourceExecutionMismatch {
        /// Execution bound to the permit.
        execution_id: crate::ExecutionId,
        /// Execution recorded in the resource lease.
        lease_execution_id: crate::ExecutionId,
    },
    /// Resource lease validity does not cover the permit interval.
    ResourceValidityMismatch {
        /// Resource whose lease was checked.
        resource_id: ResourceId,
        /// Permit issuance or expiry instant that was outside the lease.
        at: Timestamp,
    },
}

impl fmt::Display for PermitCreationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroUseLimit => formatter.write_str("permit use limit must be non-zero"),
            Self::InvalidValidity(error) => write!(formatter, "invalid permit validity: {error}"),
            Self::EmptyValidity => formatter.write_str("permit validity interval is empty"),
            Self::InvalidEvidenceTime(error) => {
                write!(formatter, "invalid permit evidence time: {error}")
            }
            Self::InvalidAuthorityTime(error) => {
                write!(formatter, "invalid permit authority time: {error}")
            }
            Self::ExceedsAuthorityValidity {
                authority_valid_until,
                permit_expires_at,
            } => write!(
                formatter,
                "permit deadline {}ns exceeds authority deadline {}ns",
                permit_expires_at.as_nanos(),
                authority_valid_until.as_nanos()
            ),
            Self::ResourceExecutionMismatch {
                execution_id,
                lease_execution_id,
            } => write!(
                formatter,
                "resource lease belongs to {lease_execution_id}, not execution {execution_id}"
            ),
            Self::ResourceValidityMismatch { resource_id, at } => write!(
                formatter,
                "resource {resource_id} lease does not cover permit instant {}ns",
                at.as_nanos()
            ),
        }
    }
}

impl Error for PermitCreationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error)
            | Self::InvalidEvidenceTime(error)
            | Self::InvalidAuthorityTime(error) => Some(error),
            Self::ZeroUseLimit
            | Self::EmptyValidity
            | Self::ExceedsAuthorityValidity { .. }
            | Self::ResourceExecutionMismatch { .. }
            | Self::ResourceValidityMismatch { .. } => None,
        }
    }
}

/// Causal timestamp relation checked while consuming a permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PermitTimeRelation {
    /// Permit use must occur at or after issuance.
    UseAfterIssuance,
    /// Command safety must run at or after permit issuance.
    SafetyAfterIssuance,
    /// Permit use must occur at or after command safety.
    UseAfterSafety,
}

/// Failure to bind a command-safety approval to an execution permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermitUseError {
    /// All finite uses have already been consumed.
    Exhausted,
    /// The permit reached its exclusive deadline.
    Expired {
        /// Time at which authorization was attempted.
        used_at: Timestamp,
        /// Exclusive permit deadline.
        expires_at: Timestamp,
    },
    /// Required causal timestamps cannot be compared or are out of order.
    InvalidTime {
        /// Relation the runtime attempted to prove.
        relation: PermitTimeRelation,
        /// Underlying clock or ordering failure.
        error: TimeError,
    },
    /// Command safety used state owned by another source.
    StateSourceMismatch {
        /// State owner bound when the permit was issued.
        permit_source: StateSourceId,
        /// State owner used by command safety.
        command_source: StateSourceId,
    },
    /// Command safety used an older state version than permit issuance.
    StateVersionRegressed {
        /// Minimum version established at permit issuance.
        permit_version: StateVersion,
        /// Version used by command safety.
        command_version: StateVersion,
    },
    /// The resource lease was not live at permit-use time.
    ResourceExpired {
        /// Resource whose lease expired.
        resource_id: ResourceId,
        /// Time at which use was attempted.
        used_at: Timestamp,
    },
    /// Resource lease and permit-use timestamps were incomparable.
    InvalidResourceTime(TimeError),
}

impl fmt::Display for PermitUseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exhausted => formatter.write_str("execution permit is exhausted"),
            Self::Expired {
                used_at,
                expires_at,
            } => write!(
                formatter,
                "execution permit expired at {}ns before use at {}ns",
                expires_at.as_nanos(),
                used_at.as_nanos()
            ),
            Self::InvalidTime { relation, error } => {
                write!(
                    formatter,
                    "cannot prove permit time relation {relation:?}: {error}"
                )
            }
            Self::StateSourceMismatch {
                permit_source,
                command_source,
            } => write!(
                formatter,
                "command state source {command_source} differs from permit source {permit_source}"
            ),
            Self::StateVersionRegressed {
                permit_version,
                command_version,
            } => write!(
                formatter,
                "command state version {} regressed below permit version {}",
                command_version.get(),
                permit_version.get()
            ),
            Self::ResourceExpired {
                resource_id,
                used_at,
            } => write!(
                formatter,
                "resource {resource_id} lease expired before permit use at {}ns",
                used_at.as_nanos()
            ),
            Self::InvalidResourceTime(error) => {
                write!(formatter, "cannot prove resource lease time: {error}")
            }
        }
    }
}

impl Error for PermitUseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidTime { error, .. } | Self::InvalidResourceTime(error) => Some(error),
            Self::Exhausted
            | Self::Expired { .. }
            | Self::StateSourceMismatch { .. }
            | Self::StateVersionRegressed { .. }
            | Self::ResourceExpired { .. } => None,
        }
    }
}

/// Causal timestamp relation checked before a permitted action reaches a HAL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PermitDispatchTimeRelation {
    /// Physical dispatch must occur at or after the finite permit use.
    DispatchAfterUse,
}

/// Failure to bind a permitted action to its actual physical dispatch instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermitDispatchError {
    /// The permit reached its exclusive deadline before physical dispatch.
    Expired {
        /// Actual physical dispatch instant proposed to the HAL.
        dispatched_at: Timestamp,
        /// Exclusive permit deadline.
        expires_at: Timestamp,
    },
    /// Dispatch time used another clock or preceded the permit use.
    InvalidTime {
        /// Relation the runtime attempted to prove.
        relation: PermitDispatchTimeRelation,
        /// Underlying clock or ordering failure.
        error: TimeError,
    },
}

impl fmt::Display for PermitDispatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Expired {
                dispatched_at,
                expires_at,
            } => write!(
                formatter,
                "execution permit expired at {}ns before dispatch at {}ns",
                expires_at.as_nanos(),
                dispatched_at.as_nanos()
            ),
            Self::InvalidTime { relation, error } => write!(
                formatter,
                "cannot prove permit dispatch relation {relation:?}: {error}"
            ),
        }
    }
}

impl Error for PermitDispatchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidTime { error, .. } => Some(error),
            Self::Expired { .. } => None,
        }
    }
}
