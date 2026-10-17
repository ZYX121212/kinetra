//! Safety and verification helpers for the gripper vertical slice.

use std::{error::Error, fmt};

use kinetra_core::{
    CommandSafetyDecision, GripperAction, GripperForce, GripperIntent, GripperObservation,
    GripperValueError, GripperVelocity, GripperWidth, IntentSafetyDecision, SafetyEvaluation,
    SafetyFinding, SafetyReason, SafetyRuleId, StateFreshnessError, StateSnapshot, Timestamp,
};

/// Numeric field in the gripper safety configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperSafetyConfigField {
    /// Maximum permitted jaw width.
    MaximumWidth,
    /// Maximum permitted contact force.
    MaximumForce,
    /// Maximum permitted jaw velocity.
    MaximumVelocity,
    /// Default force used when an intent does not specify one.
    DefaultForce,
}

/// Failure to construct finite, non-negative gripper safety limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GripperSafetyConfigError {
    /// A bound was NaN or infinite.
    NonFinite(GripperSafetyConfigField),
    /// A bound was negative.
    Negative(GripperSafetyConfigField),
    /// A required typed value could not be constructed.
    InvalidValue(GripperValueError),
    /// The default holding force exceeds the configured force ceiling.
    DefaultForceExceedsMaximum {
        /// Configured default holding force.
        default_force: GripperForce,
        /// Configured maximum contact force.
        maximum_force: GripperForce,
    },
}

impl fmt::Display for GripperSafetyConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(field) => write!(f, "gripper safety bound {field:?} is not finite"),
            Self::Negative(field) => write!(f, "gripper safety bound {field:?} is negative"),
            Self::InvalidValue(error) => write!(f, "invalid gripper safety value: {error}"),
            Self::DefaultForceExceedsMaximum {
                default_force,
                maximum_force,
            } => write!(
                f,
                "default gripper force {} N exceeds maximum {} N",
                default_force.newtons(),
                maximum_force.newtons()
            ),
        }
    }
}
impl Error for GripperSafetyConfigError {}

/// Bounded gripper intent and command safety runtime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GripperSafetyRuntime {
    default_force: GripperForce,
    freshness_rule_id: SafetyRuleId,
    maximum_force: GripperForce,
    maximum_velocity: GripperVelocity,
    maximum_width: GripperWidth,
    rule_id: SafetyRuleId,
}

impl GripperSafetyRuntime {
    /// Creates finite gripper safety limits.
    ///
    /// # Errors
    ///
    /// Returns a typed configuration error for non-finite or negative limits.
    pub fn new(
        rule_id: SafetyRuleId,
        freshness_rule_id: SafetyRuleId,
        maximum_width: f64,
        maximum_force: f64,
        maximum_velocity: f64,
        default_force: f64,
    ) -> Result<Self, GripperSafetyConfigError> {
        let width = bounded_width(maximum_width, GripperSafetyConfigField::MaximumWidth)?;
        let force = bounded_force(maximum_force, GripperSafetyConfigField::MaximumForce)?;
        let velocity =
            bounded_velocity(maximum_velocity, GripperSafetyConfigField::MaximumVelocity)?;
        let default_force = bounded_force(default_force, GripperSafetyConfigField::DefaultForce)?;
        if default_force > force {
            return Err(GripperSafetyConfigError::DefaultForceExceedsMaximum {
                default_force,
                maximum_force: force,
            });
        }
        Ok(Self {
            default_force,
            freshness_rule_id,
            maximum_force: force,
            maximum_velocity: velocity,
            maximum_width: width,
            rule_id,
        })
    }

    /// Evaluates an intent after requiring a fresh observation.
    #[must_use]
    pub fn evaluate_intent(
        self,
        snapshot: &StateSnapshot<GripperObservation>,
        evaluated_at: Timestamp,
        intent: GripperIntent,
    ) -> IntentSafetyDecision<GripperIntent> {
        let evaluation = SafetyEvaluation::new(evaluated_at, snapshot.source(), snapshot.version());
        if let Err(error) = snapshot.require_fresh_at(evaluated_at) {
            return IntentSafetyDecision::Reject {
                finding: SafetyFinding::new(
                    self.freshness_rule_id,
                    freshness_reason(error),
                    evaluation,
                ),
            };
        }
        match intent {
            GripperIntent::Open => IntentSafetyDecision::Allow { evaluation, intent },
            GripperIntent::CloseToWidth { width } if width <= self.maximum_width => {
                IntentSafetyDecision::Allow { evaluation, intent }
            }
            GripperIntent::CloseToWidth { .. } => IntentSafetyDecision::Clamp {
                finding: SafetyFinding::new(self.rule_id, SafetyReason::JointLimit, evaluation),
                intent: GripperIntent::CloseToWidth {
                    width: self.maximum_width,
                },
            },
            GripperIntent::Hold { force } if force <= self.maximum_force => {
                IntentSafetyDecision::Allow { evaluation, intent }
            }
            GripperIntent::Hold { .. } => IntentSafetyDecision::Clamp {
                finding: SafetyFinding::new(self.rule_id, SafetyReason::JointLimit, evaluation),
                intent: GripperIntent::Hold {
                    force: self.maximum_force,
                },
            },
        }
    }

    /// Converts a permitted intent into a deterministic rule-policy candidate.
    #[must_use]
    pub fn policy_action(
        self,
        intent: GripperIntent,
        observation: GripperObservation,
    ) -> GripperAction {
        match intent {
            GripperIntent::Open => GripperAction::MoveTo {
                width: self.maximum_width,
                force_limit: self.default_force,
                velocity_limit: self.maximum_velocity,
            },
            GripperIntent::CloseToWidth { width } => GripperAction::MoveTo {
                width,
                force_limit: self.default_force,
                velocity_limit: self.maximum_velocity,
            },
            GripperIntent::Hold { force } => GripperAction::MoveTo {
                width: observation.width(),
                force_limit: force,
                velocity_limit: GripperVelocity::ZERO,
            },
        }
    }

    /// Evaluates a policy candidate immediately before device dispatch.
    ///
    /// Stop remains available when state freshness is lost so the fallback
    /// path cannot be disabled by stale feedback.
    #[must_use]
    pub fn evaluate_command(
        self,
        snapshot: &StateSnapshot<GripperObservation>,
        evaluated_at: Timestamp,
        action: GripperAction,
    ) -> CommandSafetyDecision<GripperAction> {
        let evaluation = SafetyEvaluation::new(evaluated_at, snapshot.source(), snapshot.version());
        if matches!(action, GripperAction::Stop) {
            return CommandSafetyDecision::Allow { action, evaluation };
        }
        if let Err(error) = snapshot.require_fresh_at(evaluated_at) {
            return CommandSafetyDecision::Interrupt {
                finding: SafetyFinding::new(
                    self.freshness_rule_id,
                    freshness_reason(error),
                    evaluation,
                ),
            };
        }
        let GripperAction::MoveTo {
            width,
            force_limit,
            velocity_limit,
        } = action
        else {
            return CommandSafetyDecision::Allow { action, evaluation };
        };
        let clamped_width = width.millimetres().min(self.maximum_width.millimetres());
        let clamped_force = force_limit.newtons().min(self.maximum_force.newtons());
        let clamped_velocity = velocity_limit
            .millimetres_per_second()
            .min(self.maximum_velocity.millimetres_per_second());
        let Ok(width) = GripperWidth::new(clamped_width) else {
            return CommandSafetyDecision::Reject {
                finding: SafetyFinding::new(self.rule_id, SafetyReason::InvalidCommand, evaluation),
            };
        };
        let Ok(force_limit) = GripperForce::new(clamped_force) else {
            return CommandSafetyDecision::Reject {
                finding: SafetyFinding::new(self.rule_id, SafetyReason::InvalidCommand, evaluation),
            };
        };
        let Ok(velocity_limit) = GripperVelocity::new(clamped_velocity) else {
            return CommandSafetyDecision::Reject {
                finding: SafetyFinding::new(self.rule_id, SafetyReason::InvalidCommand, evaluation),
            };
        };
        let bounded = GripperAction::MoveTo {
            width,
            force_limit,
            velocity_limit,
        };
        if bounded == action {
            CommandSafetyDecision::Allow { action, evaluation }
        } else {
            CommandSafetyDecision::Clamp {
                action: bounded,
                finding: SafetyFinding::new(self.rule_id, SafetyReason::JointLimit, evaluation),
            }
        }
    }
}

fn bounded_width(
    value: f64,
    field: GripperSafetyConfigField,
) -> Result<GripperWidth, GripperSafetyConfigError> {
    if !value.is_finite() {
        return Err(GripperSafetyConfigError::NonFinite(field));
    }
    if value < 0.0 {
        return Err(GripperSafetyConfigError::Negative(field));
    }
    GripperWidth::new(value).map_err(GripperSafetyConfigError::InvalidValue)
}

fn bounded_force(
    value: f64,
    field: GripperSafetyConfigField,
) -> Result<GripperForce, GripperSafetyConfigError> {
    if !value.is_finite() {
        return Err(GripperSafetyConfigError::NonFinite(field));
    }
    if value < 0.0 {
        return Err(GripperSafetyConfigError::Negative(field));
    }
    GripperForce::new(value).map_err(GripperSafetyConfigError::InvalidValue)
}

fn bounded_velocity(
    value: f64,
    field: GripperSafetyConfigField,
) -> Result<GripperVelocity, GripperSafetyConfigError> {
    if !value.is_finite() {
        return Err(GripperSafetyConfigError::NonFinite(field));
    }
    if value < 0.0 {
        return Err(GripperSafetyConfigError::Negative(field));
    }
    GripperVelocity::new(value).map_err(GripperSafetyConfigError::InvalidValue)
}

fn freshness_reason(error: StateFreshnessError) -> SafetyReason {
    match error {
        StateFreshnessError::InvalidCheckTime(_) => SafetyReason::InvalidStateTime,
        StateFreshnessError::Stale { .. } => SafetyReason::StaleState,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{ClockDomain, StateSourceId, StateVersion};
    use std::time::Duration;

    const SOURCE: StateSourceId = StateSourceId::from_u128(1);
    const DEVICE: kinetra_core::DeviceId = kinetra_core::DeviceId::from_u128(2);
    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), nanos)
    }
    fn snapshot(valid_for: u64) -> StateSnapshot<GripperObservation> {
        StateSnapshot::with_ttl(
            GripperObservation::new(
                DEVICE,
                time(0),
                GripperWidth::new(10.0).expect("width"),
                GripperForce::new(0.0).expect("force"),
                GripperVelocity::new(0.0).expect("velocity"),
                false,
            ),
            StateVersion::new(1),
            SOURCE,
            time(0),
            Duration::from_nanos(valid_for),
        )
        .expect("snapshot")
    }
    fn safety() -> GripperSafetyRuntime {
        GripperSafetyRuntime::new(
            SafetyRuleId::from_u128(3),
            SafetyRuleId::from_u128(4),
            20.0,
            5.0,
            10.0,
            2.0,
        )
        .expect("safety")
    }

    #[test]
    fn intent_and_command_safety_are_independent() {
        let runtime = safety();
        let intent = runtime.evaluate_intent(
            &snapshot(100),
            time(1),
            GripperIntent::CloseToWidth {
                width: GripperWidth::new(30.0).expect("width"),
            },
        );
        assert!(matches!(intent, IntentSafetyDecision::Clamp { .. }));
        let action = GripperAction::MoveTo {
            width: GripperWidth::new(30.0).expect("width"),
            force_limit: GripperForce::new(9.0).expect("force"),
            velocity_limit: GripperVelocity::new(20.0).expect("velocity"),
        };
        assert!(matches!(
            runtime.evaluate_command(&snapshot(100), time(1), action),
            CommandSafetyDecision::Clamp { .. }
        ));
    }

    #[test]
    fn stale_state_interrupts_motion_but_allows_stop() {
        let runtime = safety();
        let action = GripperAction::MoveTo {
            width: GripperWidth::new(10.0).expect("width"),
            force_limit: GripperForce::new(1.0).expect("force"),
            velocity_limit: GripperVelocity::new(1.0).expect("velocity"),
        };
        assert!(matches!(
            runtime.evaluate_command(&snapshot(1), time(1), action),
            CommandSafetyDecision::Interrupt { .. }
        ));
        assert!(matches!(
            runtime.evaluate_command(&snapshot(1), time(1), GripperAction::Stop),
            CommandSafetyDecision::Allow { .. }
        ));
    }

    #[test]
    fn default_force_cannot_exceed_configured_maximum() {
        let error = GripperSafetyRuntime::new(
            SafetyRuleId::from_u128(3),
            SafetyRuleId::from_u128(4),
            20.0,
            5.0,
            10.0,
            6.0,
        )
        .expect_err("invalid force ordering must fail closed");
        assert!(matches!(
            error,
            GripperSafetyConfigError::DefaultForceExceedsMaximum { .. }
        ));
    }
}
