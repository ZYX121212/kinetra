//! Typed private-wire request for the bounded gripper Skill surface.

use std::{error::Error, fmt};

use kinetra_core::{GripperForce, GripperIntent, GripperValueError, GripperWidth};

use crate::wire;

/// Minimum duration accepted by a private gripper invocation.
pub const MIN_GRIPPER_DURATION_NANOS: u64 = 100_000_000;
/// Maximum duration accepted by a private gripper invocation.
pub const MAX_GRIPPER_DURATION_NANOS: u64 = 5_000_000_000;

/// Typed gripper request carried by the private process boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperInvocationRequest {
    intent: GripperIntent,
    max_duration_nanos: u64,
}

impl GripperInvocationRequest {
    /// Creates a bounded request after validating its finite execution budget.
    ///
    /// # Errors
    ///
    /// Returns [`GripperInvocationError::InvalidDuration`] when the requested
    /// duration is outside the deterministic worker's finite range.
    pub const fn new(
        intent: GripperIntent,
        max_duration_nanos: u64,
    ) -> Result<Self, GripperInvocationError> {
        if max_duration_nanos < MIN_GRIPPER_DURATION_NANOS
            || max_duration_nanos > MAX_GRIPPER_DURATION_NANOS
        {
            return Err(GripperInvocationError::InvalidDuration);
        }
        Ok(Self {
            intent,
            max_duration_nanos,
        })
    }

    /// Returns the semantic gripper intent.
    #[must_use]
    pub const fn intent(self) -> GripperIntent {
        self.intent
    }

    /// Returns the finite execution budget in nanoseconds.
    #[must_use]
    pub const fn max_duration_nanos(self) -> u64 {
        self.max_duration_nanos
    }
}

/// Failure to construct or decode a typed gripper invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperInvocationError {
    /// The finite execution budget is outside the worker contract.
    InvalidDuration,
    /// No semantic intent was supplied by the peer.
    MissingIntent,
    /// The semantic intent contained an invalid finite value.
    InvalidValue(GripperValueError),
}

impl fmt::Display for GripperInvocationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDuration => formatter.write_str("gripper invocation duration is invalid"),
            Self::MissingIntent => formatter.write_str("gripper invocation intent is missing"),
            Self::InvalidValue(error) => {
                write!(formatter, "gripper invocation value is invalid: {error}")
            }
        }
    }
}

impl Error for GripperInvocationError {}

/// Encodes a typed private gripper invocation.
#[must_use]
pub fn encode_gripper_invocation(
    request: GripperInvocationRequest,
) -> wire::GripperSkillInvocation {
    use wire::gripper_skill_invocation::Intent;
    let intent = match request.intent() {
        GripperIntent::Open => Intent::Open(wire::Empty {}),
        GripperIntent::CloseToWidth { width } => Intent::CloseToWidth(wire::GripperCloseToWidth {
            width_millimetres: width.millimetres(),
        }),
        GripperIntent::Hold { force } => Intent::Hold(wire::GripperHold {
            force_newtons: force.newtons(),
        }),
    };
    wire::GripperSkillInvocation {
        max_duration_nanos: request.max_duration_nanos(),
        intent: Some(intent),
    }
}

/// Decodes and validates a typed private gripper invocation.
///
/// # Errors
///
/// Rejects a missing intent, an invalid finite value, or an out-of-range
/// execution budget.
pub fn decode_gripper_invocation(
    value: wire::GripperSkillInvocation,
) -> Result<GripperInvocationRequest, GripperInvocationError> {
    use wire::gripper_skill_invocation::Intent;
    let intent = match value.intent.ok_or(GripperInvocationError::MissingIntent)? {
        Intent::Open(_) => GripperIntent::Open,
        Intent::CloseToWidth(value) => GripperIntent::CloseToWidth {
            width: GripperWidth::new(value.width_millimetres)
                .map_err(GripperInvocationError::InvalidValue)?,
        },
        Intent::Hold(value) => GripperIntent::Hold {
            force: GripperForce::new(value.force_newtons)
                .map_err(GripperInvocationError::InvalidValue)?,
        },
    };
    GripperInvocationRequest::new(intent, value.max_duration_nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invocation_round_trip_preserves_semantic_intent_and_budget() {
        let request = GripperInvocationRequest::new(
            GripperIntent::CloseToWidth {
                width: GripperWidth::new(12.5).expect("finite width"),
            },
            MIN_GRIPPER_DURATION_NANOS,
        )
        .expect("bounded invocation");
        assert_eq!(
            decode_gripper_invocation(encode_gripper_invocation(request)),
            Ok(request)
        );
    }

    #[test]
    fn invocation_rejects_missing_or_invalid_values() {
        assert_eq!(
            decode_gripper_invocation(wire::GripperSkillInvocation {
                intent: None,
                max_duration_nanos: MIN_GRIPPER_DURATION_NANOS,
            }),
            Err(GripperInvocationError::MissingIntent)
        );
        assert!(matches!(
            decode_gripper_invocation(wire::GripperSkillInvocation {
                intent: Some(wire::gripper_skill_invocation::Intent::Hold(
                    wire::GripperHold {
                        force_newtons: f64::NAN,
                    }
                )),
                max_duration_nanos: MIN_GRIPPER_DURATION_NANOS,
            }),
            Err(GripperInvocationError::InvalidValue(
                GripperValueError::NonFinite
            ))
        ));
        assert_eq!(
            GripperInvocationRequest::new(GripperIntent::Open, 1),
            Err(GripperInvocationError::InvalidDuration)
        );
    }
}
