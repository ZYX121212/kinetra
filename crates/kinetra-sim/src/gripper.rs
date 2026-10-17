//! Deterministic simulated parallel-jaw gripper.

use std::{error::Error, fmt};

use kinetra_core::{
    Device, DeviceDispatchAck, DeviceDispatchAckError, DeviceId, DispatchableAction, GripperAction,
    GripperDevice, GripperForce, GripperObservation, GripperValueError, GripperVelocity,
    GripperWidth, Health, HealthStatus, TimeError, Timestamp,
};

/// Failure produced by the deterministic gripper simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimGripperError {
    /// The permit targets another device.
    DeviceScopeMismatch {
        /// Device receiving the dispatch.
        expected: DeviceId,
        /// Device authorized by the permit.
        actual: DeviceId,
    },
    /// A command exceeds the simulator's configured physical limits.
    LimitViolation,
    /// Simulation time was mixed or moved backwards.
    Time(TimeError),
    /// The simulator could not form acknowledgement evidence.
    Acknowledgement(DeviceDispatchAckError),
    /// A derived state became invalid.
    InvalidValue(GripperValueError),
}

impl fmt::Display for SimGripperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceScopeMismatch { expected, actual } => {
                write!(
                    f,
                    "gripper permit device mismatch: expected {expected}, got {actual}"
                )
            }
            Self::LimitViolation => f.write_str("gripper command exceeds simulator limits"),
            Self::Time(error) => write!(f, "invalid gripper simulation time: {error}"),
            Self::Acknowledgement(error) => write!(f, "invalid gripper acknowledgement: {error}"),
            Self::InvalidValue(error) => write!(f, "invalid gripper simulation value: {error}"),
        }
    }
}

impl Error for SimGripperError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Acknowledgement(error) => Some(error),
            Self::InvalidValue(error) => Some(error),
            Self::DeviceScopeMismatch { .. } | Self::LimitViolation => None,
        }
    }
}

impl From<TimeError> for SimGripperError {
    fn from(error: TimeError) -> Self {
        Self::Time(error)
    }
}

/// Deterministic parallel-jaw gripper with an explicit simulation clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimGripper {
    commanded: GripperAction,
    device_id: DeviceId,
    force: GripperForce,
    health: Health,
    last_update: Timestamp,
    max_force: GripperForce,
    max_width: GripperWidth,
    velocity: GripperVelocity,
    width: GripperWidth,
}

impl SimGripper {
    /// Creates a stopped gripper at a valid initial width.
    ///
    /// # Errors
    ///
    /// Returns [`SimGripperError::LimitViolation`] when the initial width is
    /// beyond the configured maximum.
    pub fn new(
        device_id: DeviceId,
        initial_width: GripperWidth,
        max_width: GripperWidth,
        max_force: GripperForce,
        initial_time: Timestamp,
    ) -> Result<Self, SimGripperError> {
        if initial_width > max_width {
            return Err(SimGripperError::LimitViolation);
        }
        let zero_force = GripperForce::new(0.0).map_err(SimGripperError::InvalidValue)?;
        let zero_velocity = GripperVelocity::new(0.0).map_err(SimGripperError::InvalidValue)?;
        Ok(Self {
            commanded: GripperAction::Stop,
            device_id,
            force: zero_force,
            health: Health::new(HealthStatus::Healthy, initial_time),
            last_update: initial_time,
            max_force,
            max_width,
            velocity: zero_velocity,
            width: initial_width,
        })
    }

    /// Advances toward the active target using deterministic constant speed.
    ///
    /// # Errors
    ///
    /// Returns [`SimGripperError::Time`] for an invalid clock relation.
    pub fn advance_to(&mut self, target_time: Timestamp) -> Result<(), SimGripperError> {
        let elapsed = target_time.checked_duration_since(self.last_update)?;
        let dt = elapsed.as_secs_f64();
        let (target, velocity, force) = match self.commanded {
            GripperAction::Stop => (
                self.width,
                GripperVelocity::new(0.0).map_err(SimGripperError::InvalidValue)?,
                GripperForce::new(0.0).map_err(SimGripperError::InvalidValue)?,
            ),
            GripperAction::MoveTo {
                width,
                force_limit,
                velocity_limit,
            } => (width, velocity_limit, force_limit),
        };
        let delta = target.millimetres() - self.width.millimetres();
        let step = velocity.millimetres_per_second() * dt;
        let next_width = if delta.abs() <= step {
            target.millimetres()
        } else {
            self.width.millimetres() + delta.signum() * step
        };
        self.width = GripperWidth::new(next_width).map_err(SimGripperError::InvalidValue)?;
        self.velocity = if (self.width.millimetres() - target.millimetres()).abs() == 0.0 {
            GripperVelocity::new(0.0).map_err(SimGripperError::InvalidValue)?
        } else {
            velocity
        };
        self.force = force;
        self.last_update = target_time;
        self.health = Health::new(HealthStatus::Healthy, target_time);
        Ok(())
    }
}

impl Device for SimGripper {
    fn id(&self) -> DeviceId {
        self.device_id
    }
    fn health(&self) -> Health {
        self.health
    }
}

impl GripperDevice for SimGripper {
    type Error = SimGripperError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        Ok(not_before)
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<GripperAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        if dispatchable.scope().device_id() != self.device_id {
            return Err(SimGripperError::DeviceScopeMismatch {
                expected: self.device_id,
                actual: dispatchable.scope().device_id(),
            });
        }
        if let GripperAction::MoveTo {
            width, force_limit, ..
        } = *dispatchable.action()
        {
            if width > self.max_width || force_limit > self.max_force {
                return Err(SimGripperError::LimitViolation);
            }
        }
        let dispatched_at = dispatchable.dispatched_at();
        self.advance_to(dispatched_at)?;
        self.commanded = *dispatchable.action();
        DeviceDispatchAck::new(
            self.device_id,
            dispatchable.subject().execution_id(),
            dispatchable.subject().intent_id(),
            dispatchable.action_id(),
            dispatched_at,
            dispatched_at,
        )
        .map_err(SimGripperError::Acknowledgement)
    }

    fn observe(&self) -> Result<GripperObservation, Self::Error> {
        Ok(GripperObservation::new(
            self.device_id,
            self.last_update,
            self.width,
            self.force,
            self.velocity,
            self.velocity.millimetres_per_second() == 0.0 && self.force.newtons() > 0.0,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
        CommandSafetyDecision, ExecutionId, ExecutionPermit, IntentId, IntentSafetyDecision,
        OrphanBehavior, PermitStateEvidence, PermitUseLimit, PermitValidity, PrincipalId,
        SafetyEvaluation, StateSourceId, StateVersion,
    };

    const DEVICE: DeviceId = DeviceId::from_u128(1);
    const EXECUTION: ExecutionId = ExecutionId::from_u128(2);
    const INTENT: IntentId = IntentId::from_u128(3);
    const ACTION: ActionId = ActionId::from_u128(4);
    const AUTHORITY: AuthorityId = AuthorityId::from_u128(5);
    const CAPABILITY: CapabilityId = CapabilityId::from_u128(6);
    const PRINCIPAL: PrincipalId = PrincipalId::from_u128(7);
    const SOURCE: StateSourceId = StateSourceId::from_u128(8);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), nanos)
    }

    fn permitted(action: GripperAction) -> kinetra_core::PermittedAction<GripperAction> {
        let authority =
            AuthorityEvaluation::new(AUTHORITY, PRINCIPAL, CAPABILITY, DEVICE, time(0), time(100))
                .expect("authority");
        let grant = AuthorityDecision::Allow {
            evaluation: authority,
        }
        .into_grant()
        .expect("grant");
        let intent_evidence =
            PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
                evaluation: SafetyEvaluation::new(time(0), SOURCE, StateVersion::new(1)),
                intent: (),
            })
            .expect("intent evidence");
        let validity =
            PermitValidity::new(time(1), time(100), PermitUseLimit::new(1).expect("limit"))
                .expect("validity");
        let mut permit = ExecutionPermit::issue(
            EXECUTION,
            INTENT,
            grant,
            OrphanBehavior::ControlledStop,
            validity,
            intent_evidence,
        )
        .expect("permit");
        let approved = CommandSafetyDecision::Allow {
            action,
            evaluation: SafetyEvaluation::new(time(2), SOURCE, StateVersion::new(2)),
        }
        .into_approved(ACTION)
        .expect("approved");
        permit.authorize(approved, time(3)).expect("authorized")
    }

    #[test]
    fn gripper_moves_deterministically_and_stops() {
        let mut gripper = SimGripper::new(
            DEVICE,
            GripperWidth::new(0.0).expect("width"),
            GripperWidth::new(100.0).expect("max"),
            GripperForce::new(20.0).expect("force"),
            time(0),
        )
        .expect("gripper");
        let move_action = permitted(GripperAction::MoveTo {
            width: GripperWidth::new(20.0).expect("width"),
            force_limit: GripperForce::new(5.0).expect("force"),
            velocity_limit: GripperVelocity::new(10.0).expect("velocity"),
        })
        .authorize_dispatch(time(3))
        .expect("dispatch token");
        gripper.dispatch(move_action).expect("dispatch");
        gripper.advance_to(time(2_003_000_000)).expect("advance");
        let observation = gripper.observe().expect("observation");
        assert_eq!(
            observation.width().millimetres().to_bits(),
            20.0_f64.to_bits()
        );
        assert_eq!(
            observation.velocity().millimetres_per_second().to_bits(),
            0.0_f64.to_bits()
        );
    }
}
