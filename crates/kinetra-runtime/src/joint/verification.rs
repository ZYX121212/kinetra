//! Measured joint arrival and stop verification without device access.

use kinetra_core::{
    DeviceDispatchAck, DeviceId, ExecutionReceipt, ExecutionReceiptError, JointAngle, JointLimits,
    JointObservation, JointState, JointVelocity, PermittedActionEvidence, TimeError, Timestamp,
    VerificationConclusion, VerificationEvidence,
};
use std::{error::Error, fmt};

/// Physical outcome required independently of a velocity command candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointVerificationGoal {
    /// Reach this angle and satisfy the stationary tolerance.
    Arrive(JointAngle),
    /// Satisfy the stationary tolerance without requiring a target position.
    Stopped,
}

/// Invalid measured-outcome tolerance configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointVerificationConfigError {
    /// Angular error tolerance must be nonnegative.
    NegativePositionTolerance,
    /// Stationary tolerance must be nonnegative and no larger than the speed ceiling.
    InvalidStationaryTolerance,
}

/// Why coherent feedback does not prove the requested physical outcome.
///
/// Only the first mismatch in envelope, current, velocity, target order is
/// selected. The retained observation permits inspection of every measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointVerificationMismatch {
    /// Measured position is outside commissioned travel.
    PositionEnvelope,
    /// Measured electrical-current magnitude exceeds its ceiling.
    CurrentEnvelope,
    /// Measured signed velocity magnitude exceeds the stationary tolerance.
    Moving,
    /// Measured angular error exceeds the arrival tolerance.
    Target,
}

/// Failure to establish coherent measurement evidence for joint verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointVerificationError {
    /// ACK or observation belongs to a device other than the configured joint.
    DeviceMismatch,
    /// Observation predates the ACK or uses a different clock.
    ObservationTime(TimeError),
    /// Verification predates the observation or uses a different clock.
    VerificationTime(TimeError),
    /// The observation's exclusive validity boundary has been reached.
    StaleState,
    /// Arrival target lies outside commissioned travel.
    TargetOutsideEnvelope,
    /// Finite values produced a nonfinite angular error.
    InvalidArithmetic,
}

macro_rules! display_error {
    ($name:ident, $label:literal) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}: {self:?}", $label)
            }
        }
        impl Error for $name {}
    };
}
display_error!(
    JointVerificationConfigError,
    "invalid joint verification configuration"
);
display_error!(
    JointVerificationError,
    "invalid joint verification evidence"
);

/// Immutable measured outcome with its exact state lineage and causal ACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointVerification {
    verifier: JointVerifier,
    acknowledgement: DeviceDispatchAck,
    goal: JointVerificationGoal,
    state: JointState,
    verified_at: Timestamp,
    mismatch: Option<JointVerificationMismatch>,
}

impl JointVerification {
    /// Returns the exact commissioned limits and tolerances used for comparison.
    #[must_use]
    pub const fn configuration(self) -> JointVerifier {
        self.verifier
    }
    /// Returns the unchanged physical observation, source, version and validity.
    #[must_use]
    pub const fn state(self) -> JointState {
        self.state
    }

    /// Returns the required physical outcome.
    #[must_use]
    pub const fn goal(self) -> JointVerificationGoal {
        self.goal
    }

    /// Returns the first physical mismatch; absence means verified.
    #[must_use]
    pub const fn mismatch(self) -> Option<JointVerificationMismatch> {
        self.mismatch
    }

    /// Forms a receipt using the same ACK and observation actually verified.
    ///
    /// # Errors
    /// Rejects a foreign permit/action identity or invalid receipt chronology
    /// through the shared receipt contract. An outcome mismatch stays a mismatch.
    pub fn into_receipt(
        self,
        action: PermittedActionEvidence,
        recorded_at: Timestamp,
    ) -> Result<ExecutionReceipt<JointObservation, Self>, ExecutionReceiptError> {
        ExecutionReceipt::new(
            action,
            self.acknowledgement,
            self.state.observation(),
            self,
            recorded_at,
        )
    }
}

impl VerificationEvidence for JointVerification {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }
    fn conclusion(&self) -> VerificationConclusion {
        if self.mismatch.is_none() {
            VerificationConclusion::Verified
        } else {
            VerificationConclusion::OutcomeMismatch
        }
    }
}

/// Allocation-free verifier for one commissioned joint.
///
/// A single fresh sample establishes instantaneous arrival/stationarity within
/// explicit tolerances. It does not prove a dwell interval, torque-off, braking
/// distance, or certified safety. ACK alone never establishes physical success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointVerifier {
    device_id: DeviceId,
    limits: JointLimits,
    position_tolerance: JointAngle,
    stationary_tolerance: JointVelocity,
}

impl JointVerifier {
    /// Returns the bound device identity.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns the commissioned travel, speed and electrical-current envelope.
    #[must_use]
    pub const fn limits(self) -> JointLimits {
        self.limits
    }

    /// Returns the inclusive angular arrival tolerance.
    #[must_use]
    pub const fn position_tolerance(self) -> JointAngle {
        self.position_tolerance
    }

    /// Returns the inclusive stationary velocity magnitude tolerance.
    #[must_use]
    pub const fn stationary_tolerance(self) -> JointVelocity {
        self.stationary_tolerance
    }

    /// Validates typed physical comparison tolerances for this device.
    ///
    /// # Errors
    /// Rejects negative tolerances or a stationary tolerance above maximum speed.
    pub fn new(
        device_id: DeviceId,
        limits: JointLimits,
        position_tolerance: JointAngle,
        stationary_tolerance: JointVelocity,
    ) -> Result<Self, JointVerificationConfigError> {
        if position_tolerance < JointAngle::ZERO {
            return Err(JointVerificationConfigError::NegativePositionTolerance);
        }
        if stationary_tolerance < JointVelocity::ZERO
            || stationary_tolerance > limits.maximum_speed()
        {
            return Err(JointVerificationConfigError::InvalidStationaryTolerance);
        }
        Ok(Self {
            device_id,
            limits,
            position_tolerance,
            stationary_tolerance,
        })
    }

    /// Checks ACK-to-observation causality, freshness and measured outcome.
    ///
    /// Both arrival and stop require in-range position, bounded measured current
    /// and stationarity. Current is electrical feedback, never inferred force.
    ///
    /// # Errors
    /// Returns typed errors for invalid identity/time, stale feedback, an invalid
    /// target or nonfinite arithmetic; coherent physical mismatches return evidence.
    pub fn verify(
        self,
        goal: JointVerificationGoal,
        acknowledgement: DeviceDispatchAck,
        state: JointState,
        verified_at: Timestamp,
    ) -> Result<JointVerification, JointVerificationError> {
        let observation = state.observation();
        if acknowledgement.device_id() != self.device_id
            || observation.device_id() != self.device_id
        {
            return Err(JointVerificationError::DeviceMismatch);
        }
        observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .map_err(JointVerificationError::ObservationTime)?;
        verified_at
            .checked_duration_since(observation.observed_at())
            .map_err(JointVerificationError::VerificationTime)?;
        if !state.is_fresh_at(verified_at) {
            return Err(JointVerificationError::StaleState);
        }
        let target_mismatch = if let JointVerificationGoal::Arrive(target) = goal {
            if target < self.limits.minimum() || target > self.limits.maximum() {
                return Err(JointVerificationError::TargetOutsideEnvelope);
            }
            let error = (target.radians() - observation.position().radians()).abs();
            if !error.is_finite() {
                return Err(JointVerificationError::InvalidArithmetic);
            }
            error > self.position_tolerance.radians()
        } else {
            false
        };
        let mismatch = if observation.position() < self.limits.minimum()
            || observation.position() > self.limits.maximum()
        {
            Some(JointVerificationMismatch::PositionEnvelope)
        } else if observation.current().amperes().abs() > self.limits.maximum_current().amperes() {
            Some(JointVerificationMismatch::CurrentEnvelope)
        } else if observation.velocity().radians_per_second().abs()
            > self.stationary_tolerance.radians_per_second()
        {
            Some(JointVerificationMismatch::Moving)
        } else if target_mismatch {
            Some(JointVerificationMismatch::Target)
        } else {
            None
        };
        Ok(JointVerification {
            verifier: self,
            acknowledgement,
            goal,
            state,
            verified_at,
            mismatch,
        })
    }
}
