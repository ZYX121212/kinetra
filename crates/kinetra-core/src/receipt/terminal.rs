use std::{error::Error, fmt};

use crate::{ExecutionId, IntentId, OrphanBehavior, SafetyFinding, TimeError, Timestamp};

/// Stable execution stage at which a failure occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionStage {
    /// Skill invocation and typed transformation.
    Skill,
    /// Capability discovery and availability evaluation.
    Capability,
    /// Intent request admission.
    Requested,
    /// Caller and capability authority evaluation.
    Authority,
    /// Semantic intent-safety evaluation.
    IntentSafety,
    /// Execution-permit issuance or use.
    Permit,
    /// Policy or controller evaluation.
    Policy,
    /// Local safety-supervisor cadence and trigger evaluation.
    Supervisor,
    /// Final command-safety evaluation.
    CommandSafety,
    /// Device dispatch.
    Dispatch,
    /// Device acknowledgement.
    Acknowledgement,
    /// Physical observation acquisition.
    Observation,
    /// Outcome verification.
    Verification,
    /// Local evidence recording.
    Recording,
}

/// Stable category for a failed execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionFailureReason {
    /// A complete retained World selection failed a current execution check.
    WorldPreconditionFailed,
    /// The selected skill could not produce a typed intent proposal.
    SkillFailed,
    /// Required capability evidence was unknown, unavailable, or stale.
    CapabilityUnavailable,
    /// A required deadline expired.
    DeadlineExceeded,
    /// Required state was absent, stale, or invalid.
    StateUnavailable,
    /// Caller authority was rejected or expired.
    AuthorityDenied,
    /// Intent safety rejected the requested outcome.
    IntentRejected,
    /// Policy evaluation failed or missed its contract.
    PolicyFailed,
    /// Command safety rejected the candidate action.
    CommandRejected,
    /// Execution permit was invalid, expired, or exhausted.
    PermitInvalid,
    /// Device dispatch failed.
    DeviceFailed,
    /// Required acknowledgement did not arrive coherently.
    AcknowledgementMissing,
    /// Required physical observation was unavailable or incoherent.
    ObservationInvalid,
    /// Outcome verification could not be performed coherently.
    VerificationInvalid,
    /// Critical local evidence could not be retained.
    RecordingDegraded,
    /// The declared orphan fallback could not be authorized or dispatched.
    FallbackUnavailable,
    /// The fallback was dispatched but did not reach its bounded safe outcome.
    FallbackFailed,
}

/// Stable reason for cancelling an execution without claiming failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancellationReason {
    /// The authorized caller requested cancellation.
    CallerRequested,
    /// The owning session ended.
    SessionEnded,
    /// A newer execution superseded this one.
    Superseded,
    /// The runtime is entering a controlled shutdown.
    Shutdown,
}

/// Non-success terminal outcome of an execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionTermination {
    /// Execution failed at a declared stage.
    Failed {
        /// Stage whose contract failed.
        stage: ExecutionStage,
        /// Stable failure category.
        reason: ExecutionFailureReason,
        /// Time at which failure became authoritative.
        occurred_at: Timestamp,
    },
    /// Command safety interrupted active physical execution.
    Interrupted {
        /// Safety rule and state evidence that caused interruption.
        finding: SafetyFinding,
        /// Bounded fallback required by the permit.
        orphan_behavior: OrphanBehavior,
        /// Time at which interruption became authoritative.
        occurred_at: Timestamp,
    },
    /// Execution was cancelled by a declared lifecycle cause.
    Cancelled {
        /// Stable cancellation category.
        reason: CancellationReason,
        /// Time at which cancellation became authoritative.
        occurred_at: Timestamp,
    },
}

impl ExecutionTermination {
    /// Returns when the terminal outcome became authoritative.
    #[must_use]
    pub const fn occurred_at(self) -> Timestamp {
        match self {
            Self::Failed { occurred_at, .. }
            | Self::Interrupted { occurred_at, .. }
            | Self::Cancelled { occurred_at, .. } => occurred_at,
        }
    }
}

/// Auditable receipt for failed, interrupted, or cancelled execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExecutionTerminalReceipt {
    execution_id: ExecutionId,
    intent_id: IntentId,
    recorded_at: Timestamp,
    termination: ExecutionTermination,
}

impl ExecutionTerminalReceipt {
    /// Creates a causally ordered non-success terminal receipt.
    ///
    /// # Errors
    ///
    /// Returns [`ExecutionTerminalReceiptError::InvalidRecordedTime`] when the
    /// receipt uses another clock or predates the terminal outcome.
    pub fn new(
        execution_id: ExecutionId,
        intent_id: IntentId,
        termination: ExecutionTermination,
        recorded_at: Timestamp,
    ) -> Result<Self, ExecutionTerminalReceiptError> {
        recorded_at
            .checked_duration_since(termination.occurred_at())
            .map_err(ExecutionTerminalReceiptError::InvalidRecordedTime)?;

        Ok(Self {
            execution_id,
            intent_id,
            recorded_at,
            termination,
        })
    }

    /// Returns the end-to-end execution identifier.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the accepted or proposed intent identifier.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }

    /// Returns the terminal outcome evidence.
    #[must_use]
    pub const fn termination(self) -> ExecutionTermination {
        self.termination
    }

    /// Returns when the receipt was recorded.
    #[must_use]
    pub const fn recorded_at(self) -> Timestamp {
        self.recorded_at
    }
}

/// Failure to construct coherent non-success terminal evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionTerminalReceiptError {
    /// Receipt time is incomparable with or predates termination.
    InvalidRecordedTime(TimeError),
}

impl fmt::Display for ExecutionTerminalReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRecordedTime(error) => {
                write!(formatter, "invalid terminal receipt time: {error}")
            }
        }
    }
}

impl Error for ExecutionTerminalReceiptError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidRecordedTime(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    const EXECUTION: ExecutionId = ExecutionId::from_u128(1);
    const INTENT: IntentId = IntentId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    #[test]
    fn test_failure_receipt_preserves_stage_and_reason() {
        let termination = ExecutionTermination::Failed {
            stage: ExecutionStage::Policy,
            reason: ExecutionFailureReason::DeadlineExceeded,
            occurred_at: time(10),
        };
        let receipt = ExecutionTerminalReceipt::new(EXECUTION, INTENT, termination, time(11))
            .expect("receipt follows failure");

        assert_eq!(receipt.execution_id(), EXECUTION);
        assert_eq!(receipt.intent_id(), INTENT);
        assert_eq!(receipt.termination(), termination);
        assert_eq!(receipt.recorded_at(), time(11));
    }

    #[test]
    fn test_cancelled_receipt_rejects_recording_before_cancellation() {
        let termination = ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            occurred_at: time(10),
        };

        assert!(matches!(
            ExecutionTerminalReceipt::new(EXECUTION, INTENT, termination, time(9)),
            Err(ExecutionTerminalReceiptError::InvalidRecordedTime(
                TimeError::BeforeStart { .. }
            ))
        ));
    }
}
