use std::{error::Error, fmt};

use crate::{
    ActionId, DeviceId, DeviceObservation, DispatchableAction, ExecutionId, Health, IntentId,
    MotionAction, PlanarPose, PlanarVelocity, TimeError, Timestamp,
};

/// Common identity and health contract for physical and simulated devices.
pub trait Device {
    /// Returns the stable device identifier.
    fn id(&self) -> DeviceId;

    /// Returns the most recent local health observation.
    fn health(&self) -> Health;
}

/// Device HAL for dispatching safety-approved planar motion actions.
pub trait MotionDevice: Device {
    /// Device-specific dispatch or observation failure.
    type Error: Error + Send + Sync + 'static;

    /// Samples the dispatch-boundary clock without commanding the device.
    ///
    /// A live adapter must sample its local execution clock now, without waiting
    /// for `not_before`, allocating, or performing network/device I/O. It must
    /// not clamp an early sample or relabel another clock. A deterministic
    /// simulator may explicitly return `not_before` as its next virtual instant.
    /// Wrappers must delegate to their underlying adapter, not invent a time.
    ///
    /// The runtime calls this after recording permit use, rejects samples before
    /// `not_before`, and checks exclusive permit expiry before calling dispatch.
    /// This sample is not evidence that actuation succeeded. A live HAL must
    /// additionally enforce its bounded handoff and hardware safety contract;
    /// sampling a clock does not make subsequent execution atomic or real-time.
    ///
    /// # Errors
    /// Returns the adapter's error if its clock cannot be sampled coherently.
    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error>;

    /// Dispatches an action bound to command safety, an execution permit, and a
    /// concrete instant inside that permit's validity window.
    ///
    /// # Errors
    ///
    /// Returns the adapter's error when it cannot validate or accept the action.
    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error>;

    /// Reads the latest device-owned motion observation.
    ///
    /// # Errors
    ///
    /// Returns the adapter's error when a coherent observation is unavailable.
    fn observe(&self) -> Result<MotionObservation, Self::Error>;
}

/// Local acknowledgement that a device accepted a safety-approved action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceDispatchAck {
    acknowledged_at: Timestamp,
    action_id: ActionId,
    device_id: DeviceId,
    dispatched_at: Timestamp,
    execution_id: ExecutionId,
    intent_id: IntentId,
}

impl DeviceDispatchAck {
    /// Creates a causally ordered device dispatch acknowledgement.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceDispatchAckError::InvalidAcknowledgementTime`] when the
    /// acknowledgement uses another clock or predates dispatch.
    pub fn new(
        device_id: DeviceId,
        execution_id: ExecutionId,
        intent_id: IntentId,
        action_id: ActionId,
        dispatched_at: Timestamp,
        acknowledged_at: Timestamp,
    ) -> Result<Self, DeviceDispatchAckError> {
        acknowledged_at
            .checked_duration_since(dispatched_at)
            .map_err(DeviceDispatchAckError::InvalidAcknowledgementTime)?;

        Ok(Self {
            acknowledged_at,
            action_id,
            device_id,
            dispatched_at,
            execution_id,
            intent_id,
        })
    }

    /// Returns the device that accepted the action.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns the accepted candidate action identifier.
    #[must_use]
    pub const fn action_id(self) -> ActionId {
        self.action_id
    }

    /// Returns the execution that authorized the action.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the intent whose execution produced the action.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }

    /// Returns when the device accepted the action.
    #[must_use]
    pub const fn dispatched_at(self) -> Timestamp {
        self.dispatched_at
    }

    /// Returns when the device acknowledged acceptance.
    #[must_use]
    pub const fn acknowledged_at(self) -> Timestamp {
        self.acknowledged_at
    }
}

/// Failure to construct coherent device acknowledgement evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceDispatchAckError {
    /// Acknowledgement time is incomparable with or predates dispatch.
    InvalidAcknowledgementTime(TimeError),
}

impl fmt::Display for DeviceDispatchAckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAcknowledgementTime(error) => {
                write!(formatter, "invalid device acknowledgement time: {error}")
            }
        }
    }
}

impl Error for DeviceDispatchAckError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidAcknowledgementTime(error) => Some(error),
        }
    }
}

/// Coherent pose and velocity feedback owned by a motion device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionObservation {
    device_id: DeviceId,
    observed_at: Timestamp,
    pose: PlanarPose,
    velocity: PlanarVelocity,
}

impl MotionObservation {
    /// Creates a coherent motion observation.
    #[must_use]
    pub const fn new(
        device_id: DeviceId,
        observed_at: Timestamp,
        pose: PlanarPose,
        velocity: PlanarVelocity,
    ) -> Self {
        Self {
            device_id,
            observed_at,
            pose,
            velocity,
        }
    }

    /// Returns the device that owns the observation.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns when the observation was sampled.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }

    /// Returns the observed planar pose.
    #[must_use]
    pub const fn pose(self) -> PlanarPose {
        self.pose
    }

    /// Returns the observed planar velocity.
    #[must_use]
    pub const fn velocity(self) -> PlanarVelocity {
        self.velocity
    }
}

impl DeviceObservation for MotionObservation {
    fn device_id(&self) -> DeviceId {
        self.device_id
    }

    fn observed_at(&self) -> Timestamp {
        self.observed_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    #[test]
    fn test_dispatch_ack_preserves_causal_identifiers_and_times() {
        let device = DeviceId::from_u128(1);
        let execution = ExecutionId::from_u128(2);
        let intent = IntentId::from_u128(3);
        let action = ActionId::from_u128(4);
        let dispatched_at = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            5,
        );
        let acknowledged_at = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            6,
        );
        let acknowledgement = DeviceDispatchAck::new(
            device,
            execution,
            intent,
            action,
            dispatched_at,
            acknowledged_at,
        )
        .expect("acknowledgement follows dispatch");

        assert_eq!(acknowledgement.device_id(), device);
        assert_eq!(acknowledgement.execution_id(), execution);
        assert_eq!(acknowledgement.intent_id(), intent);
        assert_eq!(acknowledgement.action_id(), action);
        assert_eq!(acknowledgement.dispatched_at(), dispatched_at);
        assert_eq!(acknowledgement.acknowledged_at(), acknowledged_at);
    }

    #[test]
    fn test_dispatch_ack_rejects_acknowledgement_before_dispatch() {
        let result = DeviceDispatchAck::new(
            DeviceId::from_u128(1),
            ExecutionId::from_u128(2),
            IntentId::from_u128(3),
            ActionId::from_u128(4),
            Timestamp::from_nanos(
                ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                6,
            ),
            Timestamp::from_nanos(
                ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                5,
            ),
        );

        assert!(matches!(
            result,
            Err(DeviceDispatchAckError::InvalidAcknowledgementTime(
                TimeError::BeforeStart { .. }
            ))
        ));
    }
}
