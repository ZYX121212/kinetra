use std::{error::Error, fmt};

use crate::{DeviceDispatchAck, DeviceId, PermittedActionEvidence, TimeError, Timestamp};

mod terminal;

pub use terminal::{
    CancellationReason, ExecutionFailureReason, ExecutionStage, ExecutionTerminalReceipt,
    ExecutionTerminalReceiptError, ExecutionTermination,
};

/// Minimal identity and time contract for a device-owned observation.
pub trait DeviceObservation {
    /// Returns the device that owns the observation.
    fn device_id(&self) -> DeviceId;

    /// Returns when the observation was sampled.
    fn observed_at(&self) -> Timestamp;
}

/// Result category of outcome verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerificationConclusion {
    /// The observation satisfies the declared success contract.
    Verified,
    /// The observation is coherent but does not satisfy the success contract.
    OutcomeMismatch,
}

/// Domain-neutral time and conclusion contract for verification evidence.
pub trait VerificationEvidence {
    /// Returns when verification was performed.
    fn verified_at(&self) -> Timestamp;

    /// Returns whether the observed outcome satisfied the declared contract.
    fn conclusion(&self) -> VerificationConclusion;
}

/// Terminal post-verification receipt containing the complete dispatch evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionReceipt<O, V> {
    acknowledgement: DeviceDispatchAck,
    action: PermittedActionEvidence,
    observation: O,
    recorded_at: Timestamp,
    verification: V,
}

impl<O, V> ExecutionReceipt<O, V>
where
    O: DeviceObservation,
    V: VerificationEvidence,
{
    /// Forms a terminal receipt after physical observation and verification.
    ///
    /// The constructor proves identity equality and the causal order:
    /// `permit use <= dispatch <= acknowledgement <= observation <= verification
    /// <= receipt`.
    ///
    /// # Errors
    ///
    /// Returns [`ExecutionReceiptError`] when identifiers differ, an observation
    /// belongs to another device, clocks cannot be compared, or evidence is out
    /// of causal order.
    pub fn new(
        action: PermittedActionEvidence,
        acknowledgement: DeviceDispatchAck,
        observation: O,
        verification: V,
        recorded_at: Timestamp,
    ) -> Result<Self, ExecutionReceiptError> {
        require_equal(
            ReceiptEvidenceField::Execution,
            action.subject().execution_id().as_u128(),
            acknowledgement.execution_id().as_u128(),
        )?;
        require_equal(
            ReceiptEvidenceField::Intent,
            action.subject().intent_id().as_u128(),
            acknowledgement.intent_id().as_u128(),
        )?;
        require_equal(
            ReceiptEvidenceField::Action,
            action.action_id().as_u128(),
            acknowledgement.action_id().as_u128(),
        )?;
        require_equal(
            ReceiptEvidenceField::Device,
            action.scope().device_id().as_u128(),
            acknowledgement.device_id().as_u128(),
        )?;
        if observation.device_id() != acknowledgement.device_id() {
            return Err(ExecutionReceiptError::ObservationDeviceMismatch {
                acknowledged_device: acknowledgement.device_id(),
                observed_device: observation.device_id(),
            });
        }

        check_time(
            acknowledgement.dispatched_at(),
            action.used_at(),
            ReceiptTimeRelation::DispatchAfterPermitUse,
        )?;
        check_time(
            observation.observed_at(),
            acknowledgement.acknowledged_at(),
            ReceiptTimeRelation::ObservationAfterAcknowledgement,
        )?;
        check_time(
            verification.verified_at(),
            observation.observed_at(),
            ReceiptTimeRelation::VerificationAfterObservation,
        )?;
        check_time(
            recorded_at,
            verification.verified_at(),
            ReceiptTimeRelation::ReceiptAfterVerification,
        )?;

        Ok(Self {
            acknowledgement,
            action,
            observation,
            recorded_at,
            verification,
        })
    }

    /// Returns immutable permit and command-safety evidence.
    #[must_use]
    pub const fn action_evidence(&self) -> PermittedActionEvidence {
        self.action
    }

    /// Returns device dispatch and acknowledgement evidence.
    #[must_use]
    pub const fn acknowledgement(&self) -> DeviceDispatchAck {
        self.acknowledgement
    }

    /// Borrows the physical observation used for verification.
    #[must_use]
    pub const fn observation(&self) -> &O {
        &self.observation
    }

    /// Borrows the outcome-verification evidence.
    #[must_use]
    pub const fn verification(&self) -> &V {
        &self.verification
    }

    /// Returns the terminal verification conclusion.
    #[must_use]
    pub fn conclusion(&self) -> VerificationConclusion {
        self.verification.conclusion()
    }

    /// Returns when the terminal receipt was recorded.
    #[must_use]
    pub const fn recorded_at(&self) -> Timestamp {
        self.recorded_at
    }
}

/// Identifier field whose receipt evidence failed to match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReceiptEvidenceField {
    /// End-to-end execution identifier.
    Execution,
    /// Accepted intent identifier.
    Intent,
    /// Candidate and dispatched action identifier.
    Action,
    /// Permit-scoped and acknowledging device identifier.
    Device,
}

/// Causal relation checked while forming a terminal receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReceiptTimeRelation {
    /// Dispatch cannot precede consumption of a permit use.
    DispatchAfterPermitUse,
    /// Observation cannot precede device acknowledgement.
    ObservationAfterAcknowledgement,
    /// Verification cannot precede its observation.
    VerificationAfterObservation,
    /// Receipt recording cannot precede verification.
    ReceiptAfterVerification,
}

/// Failure to form a coherent terminal execution receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionReceiptError {
    /// Permit and acknowledgement identifiers differ.
    EvidenceMismatch {
        /// Identifier field that did not match.
        field: ReceiptEvidenceField,
        /// Stable numeric value from permit/action evidence.
        expected: u128,
        /// Stable numeric value from device acknowledgement.
        actual: u128,
    },
    /// The physical observation belongs to another device.
    ObservationDeviceMismatch {
        /// Device that acknowledged the action.
        acknowledged_device: DeviceId,
        /// Device that produced the observation.
        observed_device: DeviceId,
    },
    /// A required causal time relation cannot be proven.
    InvalidTime {
        /// Relation the receipt attempted to prove.
        relation: ReceiptTimeRelation,
        /// Underlying clock or ordering failure.
        error: TimeError,
    },
}

impl fmt::Display for ExecutionReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EvidenceMismatch {
                field,
                expected,
                actual,
            } => write!(
                formatter,
                "receipt evidence mismatch for {field:?}: expected {expected:032x}, got {actual:032x}"
            ),
            Self::ObservationDeviceMismatch {
                acknowledged_device,
                observed_device,
            } => write!(
                formatter,
                "observation device {observed_device} differs from acknowledgement device {acknowledged_device}"
            ),
            Self::InvalidTime { relation, error } => {
                write!(
                    formatter,
                    "cannot prove receipt time relation {relation:?}: {error}"
                )
            }
        }
    }
}

impl Error for ExecutionReceiptError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidTime { error, .. } => Some(error),
            Self::EvidenceMismatch { .. } | Self::ObservationDeviceMismatch { .. } => None,
        }
    }
}

fn require_equal(
    field: ReceiptEvidenceField,
    expected: u128,
    actual: u128,
) -> Result<(), ExecutionReceiptError> {
    if expected == actual {
        Ok(())
    } else {
        Err(ExecutionReceiptError::EvidenceMismatch {
            field,
            expected,
            actual,
        })
    }
}

fn check_time(
    later: Timestamp,
    earlier: Timestamp,
    relation: ReceiptTimeRelation,
) -> Result<(), ExecutionReceiptError> {
    later
        .checked_duration_since(earlier)
        .map(|_| ())
        .map_err(|error| ExecutionReceiptError::InvalidTime { relation, error })
}

#[cfg(test)]
mod tests;
