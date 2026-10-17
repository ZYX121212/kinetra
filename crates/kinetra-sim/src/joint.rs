//! Fixed-storage asynchronous joint qualification adapter.

use kinetra_core::{
    ClockKind, Device, DeviceDispatchAck, DeviceId, Health, HealthStatus, JointAction, JointAngle,
    JointCurrent, JointDevice, JointDeviceCompletion, JointDeviceFailure, JointLimits,
    JointObservation, JointValueError, JointVelocity, PermittedAction, TimeError, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Deterministic single-axis dynamics with distinct submission and physical ACK.
///
/// One ordinary request and one priority stop are stored without allocation.
/// Physical work occurs only at [`Self::advance_to`]. Stops suppress queued
/// motion. The model has instantaneous velocity response, hard position bounds
/// and zero modeled electrical current; it is not a vendor motor model.
#[derive(Debug)]
pub struct SimJoint {
    device_id: DeviceId,
    limits: JointLimits,
    observation: JointObservation,
    watchdog: Duration,
    last_write: Timestamp,
    drive: DriveState,
    ordinary: Option<PendingJointCommand>,
    stop: Option<PendingJointCommand>,
    completions: [Option<JointDeviceCompletion>; 2],
}
#[derive(Debug)]
struct PendingJointCommand {
    permitted: PermittedAction<JointAction>,
    dispatch_before: Timestamp,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DriveState {
    Ready,
    WatchdogTripped,
}

impl SimJoint {
    /// Creates a stationary simulated joint at a bounded position.
    ///
    /// # Errors
    /// Rejects a non-simulation clock, zero watchdog or out-of-range position.
    pub fn new(
        device_id: DeviceId,
        limits: JointLimits,
        position: JointAngle,
        now: Timestamp,
        watchdog: Duration,
    ) -> Result<Self, SimJointError> {
        if now.domain().kind() != ClockKind::Simulation {
            return Err(SimJointError::ClockDomain);
        }
        if watchdog.is_zero() {
            return Err(SimJointError::ZeroWatchdog);
        }
        if position < limits.minimum() || position > limits.maximum() {
            return Err(SimJointError::PhysicalLimit);
        }
        Ok(Self {
            device_id,
            limits,
            observation: JointObservation::new(
                device_id,
                now,
                position,
                JointVelocity::ZERO,
                JointCurrent::ZERO,
            ),
            watchdog,
            last_write: now,
            drive: DriveState::Ready,
            ordinary: None,
            stop: None,
            completions: [None; 2],
        })
    }

    /// Advances dynamics, then processes at most one physical command.
    ///
    /// A queued stop suppresses an older queued movement before either writes.
    /// Expired tokens fail at this actual simulated write instant. A watchdog
    /// trip freezes movement at its exact deadline and latches drive failure.
    ///
    /// # Errors
    /// Rejects foreign/backwards time, numeric failure or insufficient completion
    /// reserve without silently dropping physical evidence.
    pub fn advance_to(&mut self, now: Timestamp) -> Result<(), SimJointError> {
        let previous = self.observation.observed_at();
        now.checked_duration_since(previous)
            .map_err(SimJointError::Time)?;
        let deadline = self
            .last_write
            .checked_add(self.watchdog)
            .map_err(SimJointError::Time)?;
        let moving = self.observation.velocity() != JointVelocity::ZERO;
        let expired = now.checked_duration_since(deadline).is_ok();
        let until = if moving && expired && deadline.checked_duration_since(previous).is_ok() {
            deadline
        } else {
            now
        };
        let elapsed = until
            .checked_duration_since(previous)
            .map_err(SimJointError::Time)?
            .as_secs_f64();
        let raw_position = self.observation.position().radians()
            + self.observation.velocity().radians_per_second() * elapsed;
        let bounded = raw_position.clamp(
            self.limits.minimum().radians(),
            self.limits.maximum().radians(),
        );
        let position = JointAngle::new(bounded).map_err(SimJointError::Value)?;
        let hit_limit = raw_position <= self.limits.minimum().radians()
            || raw_position >= self.limits.maximum().radians();
        if moving && expired {
            self.drive = DriveState::WatchdogTripped;
        }
        let velocity = if hit_limit || self.drive == DriveState::WatchdogTripped {
            JointVelocity::ZERO
        } else {
            self.observation.velocity()
        };
        self.observation =
            JointObservation::new(self.device_id, now, position, velocity, JointCurrent::ZERO);
        if self.stop.is_some() {
            if let Some(ordinary) = self.ordinary.take() {
                self.push_completion(JointDeviceCompletion::Superseded {
                    action_id: ordinary.permitted.action_id(),
                    superseded_at: now,
                })?;
            }
            if let Some(stop) = self.stop.take() {
                self.write(stop, now)?;
            }
        } else if let Some(ordinary) = self.ordinary.take() {
            self.write(ordinary, now)?;
        }
        Ok(())
    }

    fn write(&mut self, pending: PendingJointCommand, now: Timestamp) -> Result<(), SimJointError> {
        let PendingJointCommand {
            permitted,
            dispatch_before,
        } = pending;
        let action_id = permitted.action_id();
        if !dispatch_before
            .checked_duration_since(now)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return self.push_completion(JointDeviceCompletion::Failed {
                action_id,
                detected_at: now,
                reason: JointDeviceFailure::Expired,
            });
        }
        let Ok(token) = permitted.authorize_dispatch(now) else {
            return self.push_completion(JointDeviceCompletion::Failed {
                action_id,
                detected_at: now,
                reason: JointDeviceFailure::Expired,
            });
        };
        if !matches!(token.action(), JointAction::Stop) && self.drive != DriveState::Ready {
            return self.push_completion(JointDeviceCompletion::Failed {
                action_id,
                detected_at: now,
                reason: JointDeviceFailure::Rejected,
            });
        }
        let velocity = match *token.action() {
            JointAction::Stop => JointVelocity::ZERO,
            JointAction::Velocity(value) => value,
        };
        self.observation = JointObservation::new(
            self.device_id,
            now,
            self.observation.position(),
            velocity,
            JointCurrent::ZERO,
        );
        self.last_write = now;
        let ack = DeviceDispatchAck::new(
            self.device_id,
            token.subject().execution_id(),
            token.subject().intent_id(),
            action_id,
            now,
            now,
        )
        .map_err(|_| SimJointError::Acknowledgement)?;
        self.push_completion(JointDeviceCompletion::Acknowledged(ack))
    }

    fn push_completion(&mut self, completion: JointDeviceCompletion) -> Result<(), SimJointError> {
        let slot = self
            .completions
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(SimJointError::Busy)?;
        *slot = Some(completion);
        Ok(())
    }
}
impl Device for SimJoint {
    fn id(&self) -> DeviceId {
        self.device_id
    }
    fn health(&self) -> Health {
        Health::new(
            if self.drive == DriveState::Ready {
                HealthStatus::Healthy
            } else {
                HealthStatus::Unhealthy
            },
            self.observation.observed_at(),
        )
    }
}
impl JointDevice for SimJoint {
    type Error = SimJointError;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        Ok(self.observation.observed_at())
    }
    fn submit_before(
        &mut self,
        permitted: PermittedAction<JointAction>,
        dispatch_before: Timestamp,
    ) -> Result<(), Self::Error> {
        let remaining = dispatch_before
            .checked_duration_since(self.observation.observed_at())
            .map_err(SimJointError::Time)?;
        if remaining.is_zero() {
            return Err(SimJointError::DispatchExpired);
        }
        if permitted.scope().device_id() != self.device_id {
            return Err(SimJointError::DeviceMismatch);
        }
        self.observation
            .observed_at()
            .checked_duration_since(permitted.used_at())
            .map_err(SimJointError::Time)?;
        if let JointAction::Velocity(velocity) = permitted.action() {
            if velocity.radians_per_second().abs()
                > self.limits.maximum_speed().radians_per_second()
            {
                return Err(SimJointError::PhysicalLimit);
            }
            if self.ordinary.is_some() || self.stop.is_some() || self.completions[0].is_some() {
                return Err(SimJointError::Busy);
            }
            if self.drive != DriveState::Ready {
                return Err(SimJointError::DriveFault);
            }
            self.ordinary = Some(PendingJointCommand {
                permitted,
                dispatch_before,
            });
        } else {
            if self.stop.is_some() || self.completions[1].is_some() {
                return Err(SimJointError::Busy);
            }
            self.stop = Some(PendingJointCommand {
                permitted,
                dispatch_before,
            });
        }
        Ok(())
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        let result = self.completions[0].take();
        self.completions[0] = self.completions[1].take();
        Ok(result)
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        Ok(self.observation)
    }
}

/// Deterministic device/clock/queue contract failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimJointError {
    /// Additional dispatch window is already closed at submission.
    DispatchExpired,
    /// Clock is not explicitly simulated.
    ClockDomain,
    /// Watchdog must have a finite positive interval.
    ZeroWatchdog,
    /// Position or commanded velocity exceeds commissioned bounds.
    PhysicalLimit,
    /// The token belongs to another physical device.
    DeviceMismatch,
    /// Ordinary or reserved stop/completion storage is occupied.
    Busy,
    /// Drive watchdog is latched and forbids new movement.
    DriveFault,
    /// Time is foreign, backdated or overflowed.
    Time(TimeError),
    /// A numeric physical quantity could not be represented.
    Value(JointValueError),
    /// An internal dispatch/ACK time invariant was violated.
    Acknowledgement,
}
impl fmt::Display for SimJointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "simulated joint: {self:?}")
    }
}
impl Error for SimJointError {}

#[cfg(test)]
mod routing_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod watchdog_tests;

#[cfg(test)]
mod arrival_tests;

#[cfg(test)]
mod arrival_control_tests;

#[cfg(test)]
mod skill_execution_tests;
