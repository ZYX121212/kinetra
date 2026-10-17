use std::{cell::Cell, error::Error, fmt, time::Duration};

use kinetra_core::{
    ClockKind, Device, DeviceDispatchAck, DeviceId, DispatchableAction, GripperAction,
    GripperDevice, GripperForce, GripperObservation, GripperVelocity, GripperWidth, Health,
    HealthStatus, TimeError, Timestamp,
};

/// Physical limits and half-open maximum ages for one commissioned device.
///
/// Values must come from the actual hardware profile. This is not proof of
/// calibration, startup identity discovery, or independent watchdog coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GripperHardwareLimits {
    max_width: GripperWidth,
    max_force: GripperForce,
    max_velocity: GripperVelocity,
    command_age: Duration,
    feedback_age: Duration,
}

impl GripperHardwareLimits {
    /// Creates limits, rejecting zero capacity or age bounds.
    ///
    /// # Errors
    /// Returns [`GripperHardwareError::InvalidLimits`] for any zero bound.
    pub fn new(
        max_width: GripperWidth,
        max_force: GripperForce,
        max_velocity: GripperVelocity,
        command_age: Duration,
        feedback_age: Duration,
    ) -> Result<Self, GripperHardwareError<std::convert::Infallible>> {
        if max_width.millimetres() == 0.0
            || max_force.newtons() == 0.0
            || max_velocity.millimetres_per_second() == 0.0
            || command_age.is_zero()
            || feedback_age.is_zero()
        {
            return Err(GripperHardwareError::InvalidLimits);
        }
        Ok(Self {
            max_width,
            max_force,
            max_velocity,
            command_age,
            feedback_age,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteState {
    Ready,
    Uncertain,
}

/// Exclusive HAL wrapper with a final device-owner dispatch gate.
///
/// Owns the adapter without exposing or cloning its handle. Operations are
/// constant-work and allocate no storage. The adapter itself must implement
/// bounded local I/O: this wrapper cannot make a blocking bus real-time safe.
/// A bus error or invalid acknowledgement latches uncertain physical state;
/// subsequent movement is rejected, but a fresh permitted stop can be attempted.
/// Only explicit startup/recommissioning of a new owner restores movement.
///
/// Feedback must already carry a qualified local monotonic acquisition time.
/// External sensor clocks require a separate explicit mapping; this wrapper
/// never relabels their timestamps or derives feedback from commands.
pub struct GripperHardware<D: GripperDevice> {
    driver: D,
    device_id: DeviceId,
    limits: GripperHardwareLimits,
    last_clock: Cell<Timestamp>,
    last_dispatch: Option<Timestamp>,
    write_state: WriteState,
}

impl<D: GripperDevice> GripperHardware<D> {
    /// Takes ownership after device discovery and establishes a local clock anchor.
    ///
    /// `initialized_at` must be an actual monotonic startup sample. Driver
    /// discovery, independent watchdog setup and physical calibration precede
    /// construction; matching a software ID alone does not establish identity.
    ///
    /// # Errors
    /// Rejects a mismatched device identity or a non-monotonic clock domain.
    pub fn new(
        driver: D,
        expected_device: DeviceId,
        limits: GripperHardwareLimits,
        initialized_at: Timestamp,
    ) -> Result<Self, GripperHardwareError<D::Error>> {
        if driver.id() != expected_device {
            return Err(GripperHardwareError::DeviceMismatch);
        }
        if initialized_at.domain().kind() != ClockKind::Monotonic {
            return Err(GripperHardwareError::NonMonotonicClock);
        }
        Ok(Self {
            driver,
            device_id: expected_device,
            limits,
            last_clock: Cell::new(initialized_at),
            last_dispatch: None,
            write_state: WriteState::Ready,
        })
    }

    fn sample(&self, not_before: Timestamp) -> Result<Timestamp, GripperHardwareError<D::Error>> {
        let at = self
            .driver
            .dispatch_timestamp(not_before)
            .map_err(GripperHardwareError::Adapter)?;
        at.checked_duration_since(not_before)
            .map_err(GripperHardwareError::Clock)?;
        at.checked_duration_since(self.last_clock.get())
            .map_err(GripperHardwareError::Clock)?;
        self.last_clock.set(at);
        Ok(at)
    }
}

impl<D: GripperDevice> Device for GripperHardware<D> {
    fn id(&self) -> DeviceId {
        self.device_id
    }
    fn health(&self) -> Health {
        if self.write_state == WriteState::Uncertain {
            Health::new(HealthStatus::Unhealthy, self.last_clock.get())
        } else {
            self.driver.health()
        }
    }
}

impl<D: GripperDevice> GripperDevice for GripperHardware<D> {
    type Error = GripperHardwareError<D::Error>;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        self.sample(not_before)
    }

    fn dispatch(
        &mut self,
        token: DispatchableAction<GripperAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        if token.scope().device_id() != self.device_id || self.driver.id() != self.device_id {
            return Err(GripperHardwareError::DeviceMismatch);
        }
        if let GripperAction::MoveTo {
            width,
            force_limit,
            velocity_limit,
        } = *token.action()
        {
            if self.write_state == WriteState::Uncertain {
                return Err(GripperHardwareError::WriteUncertain);
            }
            if width > self.limits.max_width
                || force_limit > self.limits.max_force
                || velocity_limit > self.limits.max_velocity
            {
                return Err(GripperHardwareError::PhysicalLimit);
            }
        }
        if let Some(previous) = self.last_dispatch {
            let since_previous = token
                .dispatched_at()
                .checked_duration_since(previous)
                .map_err(GripperHardwareError::Clock)?;
            // Equal timestamps cannot prove a movement token was prepared after
            // the preceding write/stop. Fresh stops remain eligible at equality.
            if since_previous.is_zero() && !matches!(token.action(), GripperAction::Stop) {
                return Err(GripperHardwareError::CommandExpired);
            }
        }
        // Recheck after all local validation, immediately before handing off to
        // the driver. Preserve the runtime's dispatch identity/time in its ACK.
        let at = self.sample(token.dispatched_at())?;
        let age = at
            .checked_duration_since(token.dispatched_at())
            .map_err(GripperHardwareError::Clock)?;
        if age >= self.limits.command_age {
            return Err(GripperHardwareError::CommandExpired);
        }
        let expires = token.evidence().validity().expires_at();
        let remaining = expires
            .checked_duration_since(at)
            .map_err(|_| GripperHardwareError::PermitExpired)?;
        if remaining.is_zero() {
            return Err(GripperHardwareError::PermitExpired);
        }
        let evidence = token.evidence();
        let dispatched_at = token.dispatched_at();
        self.last_dispatch = Some(at);
        // Once driver I/O starts, any failure may have changed physical state.
        // Do not reset this latch even if a later stop is acknowledged.
        let ack = match self.driver.dispatch(token) {
            Ok(ack) => ack,
            Err(error) => {
                self.write_state = WriteState::Uncertain;
                return Err(GripperHardwareError::Adapter(error));
            }
        };
        if ack.device_id() != self.device_id
            || ack.action_id() != evidence.action_id()
            || ack.execution_id() != evidence.subject().execution_id()
            || ack.intent_id() != evidence.subject().intent_id()
            || ack.dispatched_at() != dispatched_at
            || ack.acknowledged_at().checked_duration_since(at).is_err()
        {
            self.write_state = WriteState::Uncertain;
            return Err(GripperHardwareError::AcknowledgementMismatch);
        }
        Ok(ack)
    }

    fn observe(&self) -> Result<GripperObservation, Self::Error> {
        let observation = self
            .driver
            .observe()
            .map_err(GripperHardwareError::Adapter)?;
        if observation.device_id() != self.device_id {
            return Err(GripperHardwareError::DeviceMismatch);
        }
        let at = self.sample(self.last_clock.get())?;
        let age = at
            .checked_duration_since(observation.observed_at())
            .map_err(GripperHardwareError::Clock)?;
        if age >= self.limits.feedback_age {
            return Err(GripperHardwareError::FeedbackExpired);
        }
        Ok(observation)
    }
}

/// Typed failure at the last hardware-owner gate.
#[derive(Debug)]
pub enum GripperHardwareError<E> {
    /// One configured physical or timing limit is zero.
    InvalidLimits,
    /// Configured owner, command or feedback names another device.
    DeviceMismatch,
    /// Startup did not supply a monotonic execution clock.
    NonMonotonicClock,
    /// An observed clock was foreign or regressed, or feedback came from the future.
    Clock(TimeError),
    /// The physical command exceeds the configured commissioned envelope.
    PhysicalLimit,
    /// The command reached or exceeded its maximum handoff age.
    CommandExpired,
    /// The permit expired before final device handoff.
    PermitExpired,
    /// Measured feedback reached or exceeded its maximum age.
    FeedbackExpired,
    /// An earlier write had an uncertain result; movement requires recommissioning.
    WriteUncertain,
    /// A driver acknowledgement did not match the accepted dispatch token.
    AcknowledgementMismatch,
    /// The underlying device adapter failed; a write may have reached hardware.
    Adapter(E),
}

impl<E: fmt::Display> fmt::Display for GripperHardwareError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits => f.write_str("hardware limits must be positive"),
            Self::DeviceMismatch => f.write_str("hardware device identity mismatch"),
            Self::NonMonotonicClock => f.write_str("hardware requires a monotonic execution clock"),
            Self::Clock(error) => write!(f, "hardware clock: {error}"),
            Self::PhysicalLimit => f.write_str("command exceeds physical device limits"),
            Self::CommandExpired => f.write_str("hardware command handoff expired"),
            Self::PermitExpired => f.write_str("hardware permit expired"),
            Self::FeedbackExpired => f.write_str("hardware feedback expired"),
            Self::WriteUncertain => f.write_str("hardware write outcome remains uncertain"),
            Self::AcknowledgementMismatch => f.write_str("hardware acknowledgement mismatch"),
            Self::Adapter(error) => write!(f, "hardware adapter: {error}"),
        }
    }
}
impl<E: Error + 'static> Error for GripperHardwareError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            Self::Adapter(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
