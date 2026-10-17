use std::{error::Error, fmt};

use kinetra_core::{FrameId, PlanarVelocity};

pub(crate) const WHEEL_RADIUS_METERS: f64 = 0.10;
pub(crate) const TRACK_WIDTH_METERS: f64 = 0.36;
pub(crate) const MAX_LINEAR_METERS_PER_SECOND: f64 = 0.25;
pub(crate) const MAX_YAW_RADIANS_PER_SECOND: f64 = 0.25;
pub(crate) const MAX_WHEEL_RADIANS_PER_SECOND: f64 = 20.0;
const LATERAL_EPSILON_METERS_PER_SECOND: f64 = 1.0e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WheelCommand {
    pub(crate) left_radians_per_second: f64,
    pub(crate) right_radians_per_second: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MappingError {
    FrameMismatch { expected: FrameId, actual: FrameId },
    LateralVelocityUnsupported,
    LinearVelocityOutOfRange,
    NonFinite,
    WheelVelocityOutOfRange,
    YawVelocityOutOfRange,
}

impl fmt::Display for MappingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameMismatch { expected, actual } => {
                write!(
                    formatter,
                    "velocity frame mismatch: expected {expected}, got {actual}"
                )
            }
            Self::LateralVelocityUnsupported => {
                formatter.write_str("differential drive does not accept lateral velocity")
            }
            Self::LinearVelocityOutOfRange => {
                formatter.write_str("linear velocity exceeds the qualified envelope")
            }
            Self::NonFinite => formatter.write_str("velocity mapping input is not finite"),
            Self::WheelVelocityOutOfRange => {
                formatter.write_str("mapped wheel velocity exceeds actuator control range")
            }
            Self::YawVelocityOutOfRange => {
                formatter.write_str("yaw velocity exceeds the qualified envelope")
            }
        }
    }
}

impl Error for MappingError {}

pub(crate) fn map_velocity(
    velocity: PlanarVelocity,
    body_frame: FrameId,
) -> Result<WheelCommand, MappingError> {
    if velocity.frame() != body_frame {
        return Err(MappingError::FrameMismatch {
            expected: body_frame,
            actual: velocity.frame(),
        });
    }
    let linear = velocity.x_meters_per_second();
    let lateral = velocity.y_meters_per_second();
    let yaw = velocity.yaw_radians_per_second();
    if !linear.is_finite() || !lateral.is_finite() || !yaw.is_finite() {
        return Err(MappingError::NonFinite);
    }
    if lateral.abs() > LATERAL_EPSILON_METERS_PER_SECOND {
        return Err(MappingError::LateralVelocityUnsupported);
    }
    if linear.abs() > MAX_LINEAR_METERS_PER_SECOND {
        return Err(MappingError::LinearVelocityOutOfRange);
    }
    if yaw.abs() > MAX_YAW_RADIANS_PER_SECOND {
        return Err(MappingError::YawVelocityOutOfRange);
    }

    let half_track = TRACK_WIDTH_METERS / 2.0;
    let command = WheelCommand {
        left_radians_per_second: (linear - yaw * half_track) / WHEEL_RADIUS_METERS,
        right_radians_per_second: (linear + yaw * half_track) / WHEEL_RADIUS_METERS,
    };
    if !command.left_radians_per_second.is_finite() || !command.right_radians_per_second.is_finite()
    {
        return Err(MappingError::NonFinite);
    }
    if command.left_radians_per_second.abs() > MAX_WHEEL_RADIANS_PER_SECOND
        || command.right_radians_per_second.abs() > MAX_WHEEL_RADIANS_PER_SECOND
    {
        return Err(MappingError::WheelVelocityOutOfRange);
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: FrameId = FrameId::from_u128(1);
    const OTHER: FrameId = FrameId::from_u128(2);

    fn velocity(frame: FrameId, x: f64, y: f64, yaw: f64) -> PlanarVelocity {
        PlanarVelocity::new(frame, x, y, yaw).expect("test velocity is finite")
    }

    #[test]
    fn maps_qualified_envelope_corner_to_bounded_wheels() {
        let mapped = map_velocity(
            velocity(
                BODY,
                MAX_LINEAR_METERS_PER_SECOND,
                0.0,
                MAX_YAW_RADIANS_PER_SECOND,
            ),
            BODY,
        )
        .expect("qualified command maps");

        assert!((mapped.left_radians_per_second - 2.05).abs() < 1.0e-12);
        assert!((mapped.right_radians_per_second - 2.95).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_wrong_frame_and_lateral_motion() {
        assert!(matches!(
            map_velocity(velocity(OTHER, 0.0, 0.0, 0.0), BODY),
            Err(MappingError::FrameMismatch { .. })
        ));
        assert_eq!(
            map_velocity(velocity(BODY, 0.0, 0.01, 0.0), BODY),
            Err(MappingError::LateralVelocityUnsupported)
        );
    }

    #[test]
    fn rejects_values_outside_the_qualified_envelope() {
        assert_eq!(
            map_velocity(velocity(BODY, 0.251, 0.0, 0.0), BODY),
            Err(MappingError::LinearVelocityOutOfRange)
        );
        assert_eq!(
            map_velocity(velocity(BODY, 0.0, 0.0, 0.251), BODY),
            Err(MappingError::YawVelocityOutOfRange)
        );
    }
}
