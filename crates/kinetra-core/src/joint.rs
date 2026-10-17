//! Vendor-independent contracts for one bounded rotary joint.

use crate::{
    ActionId, Device, DeviceDispatchAck, DeviceId, DeviceObservation, PermittedAction,
    StateSnapshot, StateSourceId, StateVersion, TimeError, Timestamp,
};
use std::{
    error::Error,
    fmt,
    hash::{Hash, Hasher},
};

macro_rules! joint_quantity {
    ($name:ident, $description:literal, $getter:ident, $units:literal) => {
        #[doc = $description]
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
        pub struct $name(f64);
        impl $name {
            /// Exact zero in this quantity's units.
            pub const ZERO: Self = Self(0.0);
            /// Creates a finite signed quantity.
            ///
            /// # Errors
            /// Returns [`JointValueError::NonFinite`] for infinity or NaN.
            pub fn new(value: f64) -> Result<Self, JointValueError> {
                if !value.is_finite() {
                    return Err(JointValueError::NonFinite);
                }
                Ok(Self(if value == 0.0 { 0.0 } else { value }))
            }
            #[doc = $units]
            #[must_use]
            pub const fn $getter(self) -> f64 {
                self.0
            }
        }
        impl Eq for $name {}
        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.0.to_bits().hash(state);
            }
        }
    };
}
joint_quantity!(
    JointAngle,
    "Finite signed joint position without implicit wrapping or frame conversion.",
    radians,
    "Returns the position in radians."
);
joint_quantity!(
    JointVelocity,
    "Finite signed angular velocity, separate from planar or jaw velocity.",
    radians_per_second,
    "Returns angular velocity in radians per second."
);
joint_quantity!(
    JointCurrent,
    "Finite measured motor current; never interpreted as torque or contact force.",
    amperes,
    "Returns signed electrical current in amperes."
);

/// Invalid joint quantity or state binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointValueError {
    /// A numeric value is NaN or infinite.
    NonFinite,
    /// Position bounds are reversed or equal.
    PositionRange,
    /// A magnitude limit is zero or negative.
    NonPositiveLimit,
    /// Observation and validity clocks are incoherent.
    Time(TimeError),
    /// State has no nonempty validity interval.
    EmptyValidity,
}
impl fmt::Display for JointValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid joint value: {self:?}")
    }
}
impl Error for JointValueError {}

/// Commissioned joint safety envelope in physical units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JointLimits {
    minimum: JointAngle,
    maximum: JointAngle,
    speed: JointVelocity,
    current: JointCurrent,
}
impl JointLimits {
    /// Validates an ordered position interval and positive speed/current ceilings.
    ///
    /// # Errors
    /// Rejects an empty/reversed interval or a non-positive ceiling.
    pub fn new(
        minimum: JointAngle,
        maximum: JointAngle,
        speed: JointVelocity,
        current: JointCurrent,
    ) -> Result<Self, JointValueError> {
        if minimum >= maximum {
            return Err(JointValueError::PositionRange);
        }
        if speed.radians_per_second() <= 0.0 || current.amperes() <= 0.0 {
            return Err(JointValueError::NonPositiveLimit);
        }
        Ok(Self {
            minimum,
            maximum,
            speed,
            current,
        })
    }
    /// Returns the minimum allowed position.
    #[must_use]
    pub const fn minimum(self) -> JointAngle {
        self.minimum
    }
    /// Returns the maximum allowed position.
    #[must_use]
    pub const fn maximum(self) -> JointAngle {
        self.maximum
    }
    /// Returns the positive angular speed ceiling.
    #[must_use]
    pub const fn maximum_speed(self) -> JointVelocity {
        self.speed
    }
    /// Returns the positive measured-current magnitude ceiling.
    #[must_use]
    pub const fn maximum_current(self) -> JointCurrent {
        self.current
    }
}

/// Semantic target produced by a skill; it contains no motor register or device handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JointIntent {
    /// Reach a commissioned angular position and finish stationary.
    MoveTo(JointAngle),
}

/// Policy output that must pass command safety and finite permit authorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JointAction {
    /// Apply a bounded signed angular velocity under commissioned drive limits.
    Velocity(JointVelocity),
    /// Command zero velocity; this is not torque-off or proof of physical stop.
    Stop,
}

/// Measured device-owned joint state in a single observation instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JointObservation {
    device_id: DeviceId,
    observed_at: Timestamp,
    position: JointAngle,
    velocity: JointVelocity,
    current: JointCurrent,
}
impl JointObservation {
    /// Creates one coherent observation without fabricating unmeasured force.
    #[must_use]
    pub const fn new(
        device_id: DeviceId,
        observed_at: Timestamp,
        position: JointAngle,
        velocity: JointVelocity,
        current: JointCurrent,
    ) -> Self {
        Self {
            device_id,
            observed_at,
            position,
            velocity,
            current,
        }
    }
    /// Returns the physical device identity.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }
    /// Returns the original acquisition time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns measured angular position.
    #[must_use]
    pub const fn position(self) -> JointAngle {
        self.position
    }
    /// Returns measured signed angular velocity.
    #[must_use]
    pub const fn velocity(self) -> JointVelocity {
        self.velocity
    }
    /// Returns measured signed electrical current.
    #[must_use]
    pub const fn current(self) -> JointCurrent {
        self.current
    }
}
impl DeviceObservation for JointObservation {
    fn device_id(&self) -> DeviceId {
        self.device_id
    }
    fn observed_at(&self) -> Timestamp {
        self.observed_at
    }
}

/// Copyable state/lineage evidence for bounded joint recording and decisions.
///
/// Validity is half-open. A source or encoder-reset generation change must be
/// explicit; constructors never relabel an old observation as a fresh sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JointState {
    observation: JointObservation,
    source: StateSourceId,
    version: StateVersion,
    valid_until: Timestamp,
}
impl JointState {
    /// Binds original measurement time to source, version and nonempty validity.
    ///
    /// # Errors
    /// Rejects foreign/backdated validity or zero lifetime.
    pub fn new(
        observation: JointObservation,
        source: StateSourceId,
        version: StateVersion,
        valid_until: Timestamp,
    ) -> Result<Self, JointValueError> {
        let lifetime = valid_until
            .checked_duration_since(observation.observed_at())
            .map_err(JointValueError::Time)?;
        if lifetime.is_zero() {
            return Err(JointValueError::EmptyValidity);
        }
        Ok(Self {
            observation,
            source,
            version,
            valid_until,
        })
    }
    /// Returns the unchanged measured observation.
    #[must_use]
    pub const fn observation(self) -> JointObservation {
        self.observation
    }
    /// Returns the owning source/generation identity.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }
    /// Returns the source-local state version.
    #[must_use]
    pub const fn version(self) -> StateVersion {
        self.version
    }
    /// Returns the exclusive freshness boundary.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
    /// Checks the original half-open observation interval.
    #[must_use]
    pub fn is_fresh_at(self, at: Timestamp) -> bool {
        at.checked_duration_since(self.observation.observed_at())
            .is_ok()
            && self
                .valid_until
                .checked_duration_since(at)
                .is_ok_and(|remaining| !remaining.is_zero())
    }
    /// Projects the exact binding into the shared state-snapshot contract.
    ///
    /// # Errors
    /// Returns the shared snapshot error if its invariant cannot be reconstructed.
    pub fn snapshot(self) -> Result<StateSnapshot<JointObservation>, crate::StateSnapshotError> {
        StateSnapshot::new(
            self.observation,
            self.version,
            self.source,
            self.observation.observed_at(),
            self.valid_until,
        )
    }
}

/// Cause reported by the asynchronous physical owner for one admitted command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JointDeviceFailure {
    /// Bus operation failed or its physical effect is uncertain.
    Transport,
    /// No coherent acceptance arrived within the physical owner's deadline.
    Timeout,
    /// No trustworthy current execution-clock sample was available.
    Clock,
    /// Command/permit validity ended before physical handoff.
    Expired,
    /// Hardware identity/configuration/limits rejected the action before write.
    Rejected,
}

/// One bounded asynchronous completion; queue acceptance is never a device ACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JointDeviceCompletion {
    /// The device accepted an exact physically dispatched action.
    Acknowledged(DeviceDispatchAck),
    /// An accepted local request failed; it may have partially reached hardware.
    Failed {
        /// Exact submitted action identity.
        action_id: ActionId,
        /// Actual failure-detection time in the execution clock.
        detected_at: Timestamp,
        /// Classified hardware/transport failure.
        reason: JointDeviceFailure,
    },
    /// A queued action was cancelled before physical write by the reserved stop path.
    Superseded {
        /// Exact action that will never be physically dispatched.
        action_id: ActionId,
        /// Actual suppression time in the execution clock.
        superseded_at: Timestamp,
    },
}

/// Copyable evidence of a prepared joint action; cannot authorize device access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointCommandEvidence {
    action: JointAction,
    permit: crate::PermittedActionEvidence,
    dispatch_before: Timestamp,
}
impl JointCommandEvidence {
    /// Retains a typed action and its effective exclusive dispatch window.
    ///
    /// This validates record coherence, not physical execution or authority policy.
    ///
    /// # Errors
    /// Rejects an empty/expired window, foreign clocks or a deadline beyond the permit.
    pub fn new(
        action: JointAction,
        permit: crate::PermittedActionEvidence,
        dispatch_before: Timestamp,
    ) -> Result<Self, JointCommandEvidenceError> {
        let remaining = dispatch_before
            .checked_duration_since(permit.used_at())
            .map_err(JointCommandEvidenceError::Time)?;
        if remaining.is_zero() {
            return Err(JointCommandEvidenceError::EmptyWindow);
        }
        permit
            .validity()
            .expires_at()
            .checked_duration_since(dispatch_before)
            .map_err(JointCommandEvidenceError::Time)?;
        Ok(Self {
            action,
            permit,
            dispatch_before,
        })
    }
    /// Returns the exact prepared action, preserving explicit Stop versus zero velocity.
    #[must_use]
    pub const fn action(self) -> JointAction {
        self.action
    }
    /// Returns its immutable finite permit and command-safety evidence.
    #[must_use]
    pub const fn permit(self) -> crate::PermittedActionEvidence {
        self.permit
    }
    /// Returns the effective exclusive physical-handoff deadline.
    #[must_use]
    pub const fn dispatch_before(self) -> Timestamp {
        self.dispatch_before
    }
}
/// Invalid temporal binding in a joint command evidence record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointCommandEvidenceError {
    /// Dispatch window contains no live instant after authorization.
    EmptyWindow,
    /// Clock domains/order or permit containment are invalid.
    Time(TimeError),
}
impl fmt::Display for JointCommandEvidenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint command evidence: {self:?}")
    }
}
impl Error for JointCommandEvidenceError {}

/// Nonblocking control endpoint to the single physical joint owner.
///
/// Implementers must own fixed/preallocated submission/completion storage.
/// Accept at most one ordinary request and reserve one independent stop slot.
/// A stop suppresses queued older motion; it cannot undo an already started
/// write. Every accepted request produces one exact ACK/failure/suppression.
/// No method waits for serial I/O, another thread, AI or a network response.
/// The physical owner samples time and consumes `authorize_dispatch` at write,
/// rejecting expired tokens. It owns all bus traffic, including watchdog-feeding
/// reads, and must cease masking control-authority loss through background polls.
pub trait JointDevice: Device {
    /// Local nonblocking submission/poll/clock failure.
    type Error: Error + Send + Sync + 'static;
    /// Samples the current execution clock without waiting or device I/O.
    ///
    /// # Errors
    /// Returns an error when no coherent current clock is available.
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error>;
    /// Transfers one unique safety/permit-bound action to bounded owner storage.
    ///
    /// # Errors
    /// An error means no local request was accepted and no physical write may
    /// occur for this token. Post-admission bus errors use completion evidence.
    fn submit(&mut self, permitted: PermittedAction<JointAction>) -> Result<(), Self::Error> {
        let deadline = permitted.evidence().validity().expires_at();
        self.submit_before(permitted, deadline)
    }
    /// Transfers a token with an additional exclusive physical-dispatch deadline.
    ///
    /// The owner must retain the deadline alongside the unique token and check
    /// both it and permit validity at actual write, including after queue delay.
    /// Renewal cannot extend an already accepted request. Expired queued work
    /// produces a typed `Expired` completion without writing or feeding a watchdog.
    /// This constrains starting a write, not its completion or physical stopping.
    ///
    /// # Errors
    /// Rejects incoherent/expired admission or unavailable bounded storage without
    /// accepting the token. Accepted work must produce exactly one completion.
    fn submit_before(
        &mut self,
        permitted: PermittedAction<JointAction>,
        dispatch_before: Timestamp,
    ) -> Result<(), Self::Error>;
    /// Polls at most one completion without waiting.
    ///
    /// # Errors
    /// Returns an endpoint fault; no missing physical outcome is inferred.
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error>;
    /// Reads the latest already-acquired observation without triggering bus I/O.
    ///
    /// # Errors
    /// Rejects absent/incoherent feedback. Source timestamps must be preserved.
    fn observe(&self) -> Result<JointObservation, Self::Error>;
}

#[cfg(test)]
mod tests;
