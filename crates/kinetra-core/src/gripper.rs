//! Backend-independent contracts for a bounded gripper slice.
//!
//! A gripper intent describes a semantic goal.  A gripper action is a policy
//! candidate and still requires command safety and a permit before dispatch.

use std::{
    error::Error,
    fmt,
    hash::{Hash, Hasher},
};

use crate::{
    Device, DeviceDispatchAck, DeviceId, DispatchableAction, IntentId, TimeError, Timestamp,
};

/// Validated gripper jaw width in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct GripperWidth(f64);

impl Eq for GripperWidth {}
impl Hash for GripperWidth {
    fn hash<H: Hasher>(&self, state: &mut H) {
        canonical_float_bits(self.0).hash(state);
    }
}

impl GripperWidth {
    /// Creates a non-negative finite width.
    ///
    /// # Errors
    ///
    /// Returns [`GripperValueError::NonFinite`] or
    /// [`GripperValueError::Negative`] for invalid input.
    pub fn new(millimetres: f64) -> Result<Self, GripperValueError> {
        if !millimetres.is_finite() {
            return Err(GripperValueError::NonFinite);
        }
        if millimetres < 0.0 {
            return Err(GripperValueError::Negative);
        }
        Ok(Self(millimetres))
    }

    /// Returns the width in millimetres.
    #[must_use]
    pub const fn millimetres(self) -> f64 {
        self.0
    }
}

/// Validated non-negative gripper force in newtons.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct GripperForce(f64);

impl Eq for GripperForce {}
impl Hash for GripperForce {
    fn hash<H: Hasher>(&self, state: &mut H) {
        canonical_float_bits(self.0).hash(state);
    }
}

impl GripperForce {
    /// Exact zero-force value.
    pub const ZERO: Self = Self(0.0);

    /// Creates a non-negative finite force.
    ///
    /// # Errors
    ///
    /// Returns [`GripperValueError::NonFinite`] or
    /// [`GripperValueError::Negative`] for invalid input.
    pub fn new(newtons: f64) -> Result<Self, GripperValueError> {
        if !newtons.is_finite() {
            return Err(GripperValueError::NonFinite);
        }
        if newtons < 0.0 {
            return Err(GripperValueError::Negative);
        }
        Ok(Self(newtons))
    }

    /// Returns the force in newtons.
    #[must_use]
    pub const fn newtons(self) -> f64 {
        self.0
    }
}

/// Validated non-negative gripper jaw speed in millimetres per second.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct GripperVelocity(f64);

impl Eq for GripperVelocity {}
impl Hash for GripperVelocity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        canonical_float_bits(self.0).hash(state);
    }
}

impl GripperVelocity {
    /// Exact zero-velocity value.
    pub const ZERO: Self = Self(0.0);

    /// Creates a non-negative finite speed.
    ///
    /// # Errors
    ///
    /// Returns [`GripperValueError::NonFinite`] or
    /// [`GripperValueError::Negative`] for invalid input.
    pub fn new(millimetres_per_second: f64) -> Result<Self, GripperValueError> {
        if !millimetres_per_second.is_finite() {
            return Err(GripperValueError::NonFinite);
        }
        if millimetres_per_second < 0.0 {
            return Err(GripperValueError::Negative);
        }
        Ok(Self(millimetres_per_second))
    }

    /// Returns the speed in millimetres per second.
    #[must_use]
    pub const fn millimetres_per_second(self) -> f64 {
        self.0
    }
}

/// Failure to construct a finite non-negative gripper value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperValueError {
    /// The supplied scalar was NaN or infinite.
    NonFinite,
    /// The supplied scalar was below zero.
    Negative,
}

impl fmt::Display for GripperValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite => f.write_str("gripper value must be finite"),
            Self::Negative => f.write_str("gripper value must be non-negative"),
        }
    }
}
impl Error for GripperValueError {}

fn canonical_float_bits(value: f64) -> u64 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

/// Semantic goal proposed by a skill for one gripper execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperIntent {
    /// Move to the fully open position.
    Open,
    /// Close until the target width is reached or contact is detected.
    CloseToWidth {
        /// Desired jaw width.
        width: GripperWidth,
    },
    /// Hold the current position under a bounded force.
    Hold {
        /// Desired bounded holding force.
        force: GripperForce,
    },
}

/// Policy candidate that still requires command safety and permit evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperAction {
    /// Move the jaws toward a target width under a force and speed limit.
    MoveTo {
        /// Target jaw width.
        width: GripperWidth,
        /// Maximum allowed closing force.
        force_limit: GripperForce,
        /// Maximum allowed jaw velocity.
        velocity_limit: GripperVelocity,
    },
    /// Remove commanded motion and hold safely.
    Stop,
}

/// Device-owned gripper observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperObservation {
    device_id: DeviceId,
    observed_at: Timestamp,
    width: GripperWidth,
    force: GripperForce,
    velocity: GripperVelocity,
    contact: bool,
}

impl GripperObservation {
    /// Creates a gripper observation with explicit provenance and time.
    #[must_use]
    pub const fn new(
        device_id: DeviceId,
        observed_at: Timestamp,
        width: GripperWidth,
        force: GripperForce,
        velocity: GripperVelocity,
        contact: bool,
    ) -> Self {
        Self {
            device_id,
            observed_at,
            width,
            force,
            velocity,
            contact,
        }
    }

    /// Returns the owning device.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }
    /// Returns the observation time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns measured jaw width.
    #[must_use]
    pub const fn width(self) -> GripperWidth {
        self.width
    }
    /// Returns measured contact force.
    #[must_use]
    pub const fn force(self) -> GripperForce {
        self.force
    }
    /// Returns measured jaw velocity.
    #[must_use]
    pub const fn velocity(self) -> GripperVelocity {
        self.velocity
    }
    /// Returns whether contact was detected.
    #[must_use]
    pub const fn contact(self) -> bool {
        self.contact
    }
}

impl crate::DeviceObservation for GripperObservation {
    fn device_id(&self) -> DeviceId {
        self.device_id
    }
    fn observed_at(&self) -> Timestamp {
        self.observed_at
    }
}

/// HAL contract for one gripper device.
pub trait GripperDevice: Device {
    /// Device-specific dispatch or observation failure.
    type Error: Error + Send + Sync + 'static;

    /// Samples the local execution clock immediately before dispatch.
    ///
    /// Live adapters must read a nonblocking local clock without device I/O,
    /// allocation, waiting for `not_before`, or relabeling sensor timestamps.
    /// Deterministic simulators may return `not_before` as virtual time.
    /// The runtime samples after recording permit use and checks the sample
    /// against the requested boundary and exclusive permit expiry before I/O.
    /// This does not prove physical completion or make a blocking driver safe.
    ///
    /// # Errors
    /// Returns the adapter error when a coherent clock sample is unavailable.
    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error>;

    /// Dispatches a command-safety-approved gripper action.
    ///
    /// # Errors
    ///
    /// Returns the adapter error when the device cannot accept the action.
    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<GripperAction>,
    ) -> Result<DeviceDispatchAck, Self::Error>;

    /// Reads the latest device-owned gripper observation.
    ///
    /// # Errors
    ///
    /// Returns the adapter error when a coherent observation is unavailable.
    fn observe(&self) -> Result<GripperObservation, Self::Error>;
}

/// Explicit gripper intent identity for future receipts and adapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperIntentBinding {
    intent_id: IntentId,
    intent: GripperIntent,
}

impl GripperIntentBinding {
    /// Binds a semantic gripper intent to its reserved intent identity.
    #[must_use]
    pub const fn new(intent_id: IntentId, intent: GripperIntent) -> Self {
        Self { intent_id, intent }
    }
    /// Returns the reserved intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
    /// Returns the exact semantic intent.
    #[must_use]
    pub const fn intent(self) -> GripperIntent {
        self.intent
    }
}

/// Validates an observation timestamp against a prior acknowledgement.
///
/// # Errors
///
/// Returns [`TimeError`] when the observation uses another clock or predates
/// the acknowledgement.
pub fn validate_gripper_observation_time(
    acknowledgement: DeviceDispatchAck,
    observation: GripperObservation,
) -> Result<(), TimeError> {
    observation
        .observed_at()
        .checked_duration_since(acknowledgement.acknowledged_at())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionId, ClockDomain, ExecutionId};

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::simulation(1).expect("test clock is non-zero"),
            nanos,
        )
    }

    #[test]
    fn semantic_intent_has_no_device_handle() {
        let width = GripperWidth::new(12.0).expect("width is finite");
        let binding = GripperIntentBinding::new(
            IntentId::from_u128(1),
            GripperIntent::CloseToWidth { width },
        );
        assert_eq!(binding.intent_id(), IntentId::from_u128(1));
        assert!(matches!(
            binding.intent(),
            GripperIntent::CloseToWidth { .. }
        ));
    }

    #[test]
    fn values_reject_non_finite_and_negative_input() {
        assert_eq!(GripperWidth::new(-1.0), Err(GripperValueError::Negative));
        assert_eq!(
            GripperForce::new(f64::NAN),
            Err(GripperValueError::NonFinite)
        );
        assert_eq!(
            GripperVelocity::new(f64::INFINITY),
            Err(GripperValueError::NonFinite)
        );
    }

    #[test]
    fn validated_zero_values_have_canonical_equality_and_hash() {
        use std::collections::hash_map::DefaultHasher;

        let positive = GripperWidth::new(0.0).expect("zero width is valid");
        let negative = GripperWidth::new(-0.0).expect("negative zero is valid");
        let mut positive_hasher = DefaultHasher::new();
        let mut negative_hasher = DefaultHasher::new();
        positive.hash(&mut positive_hasher);
        negative.hash(&mut negative_hasher);
        assert_eq!(positive, negative);
        assert_eq!(positive_hasher.finish(), negative_hasher.finish());
    }

    #[test]
    fn observation_time_must_follow_device_acknowledgement() {
        let device = DeviceId::from_u128(2);
        let ack = DeviceDispatchAck::new(
            device,
            ExecutionId::from_u128(3),
            IntentId::from_u128(4),
            ActionId::from_u128(5),
            time(10),
            time(11),
        )
        .expect("ack is coherent");
        let observation = GripperObservation::new(
            device,
            time(12),
            GripperWidth::new(4.0).expect("width"),
            GripperForce::new(0.0).expect("force"),
            GripperVelocity::new(0.0).expect("velocity"),
            false,
        );
        assert!(validate_gripper_observation_time(ack, observation).is_ok());
    }
}
