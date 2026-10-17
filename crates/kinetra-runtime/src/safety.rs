use std::{error::Error, fmt};

use kinetra_core::{
    CommandSafetyDecision, FrameId, IntentSafetyDecision, MotionAction, MotionIntent, PlanarPose,
    PlanarVelocity, SafetyEvaluation, SafetyFinding, SafetyReason, SafetyRuleId,
    StateFreshnessError, StateSnapshot, Timestamp,
};

/// A numeric field in a concrete safety-rule configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafetyRuleConfigField {
    /// Minimum workspace X position in meters.
    MinimumX,
    /// Maximum workspace X position in meters.
    MaximumX,
    /// Minimum workspace Y position in meters.
    MinimumY,
    /// Maximum workspace Y position in meters.
    MaximumY,
    /// Maximum absolute X velocity in meters per second.
    MaximumXVelocity,
    /// Maximum absolute Y velocity in meters per second.
    MaximumYVelocity,
    /// Maximum absolute yaw velocity in radians per second.
    MaximumYawVelocity,
}

/// Failure to construct a safety rule with coherent finite bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyRuleConfigError {
    /// A configured numeric value is NaN or infinite.
    NonFinite(SafetyRuleConfigField),
    /// A maximum absolute limit is negative.
    NegativeLimit(SafetyRuleConfigField),
    /// A minimum workspace bound is greater than its maximum.
    InvalidRange {
        /// Minimum field participating in the invalid range.
        minimum: SafetyRuleConfigField,
        /// Maximum field participating in the invalid range.
        maximum: SafetyRuleConfigField,
    },
}

impl fmt::Display for SafetyRuleConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(field) => write!(formatter, "safety bound {field:?} is not finite"),
            Self::NegativeLimit(field) => {
                write!(formatter, "safety limit {field:?} must not be negative")
            }
            Self::InvalidRange { minimum, maximum } => write!(
                formatter,
                "safety range is invalid: {minimum:?} is greater than {maximum:?}"
            ),
        }
    }
}

impl Error for SafetyRuleConfigError {}

/// Clamps planar `MoveTo` intents to a rectangular workspace in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkspaceLimitRule {
    frame: FrameId,
    maximum_x_meters: f64,
    maximum_y_meters: f64,
    minimum_x_meters: f64,
    minimum_y_meters: f64,
    rule_id: SafetyRuleId,
}

impl WorkspaceLimitRule {
    /// Creates a finite rectangular workspace bound in `frame`.
    ///
    /// # Errors
    ///
    /// Returns [`SafetyRuleConfigError::NonFinite`] for non-finite bounds or
    /// [`SafetyRuleConfigError::InvalidRange`] when a minimum exceeds its
    /// corresponding maximum.
    #[allow(
        clippy::similar_names,
        reason = "axis-qualified SI names prevent workspace bounds from being swapped"
    )]
    pub fn new(
        rule_id: SafetyRuleId,
        frame: FrameId,
        minimum_x_meters: f64,
        maximum_x_meters: f64,
        minimum_y_meters: f64,
        maximum_y_meters: f64,
    ) -> Result<Self, SafetyRuleConfigError> {
        require_finite(minimum_x_meters, SafetyRuleConfigField::MinimumX)?;
        require_finite(maximum_x_meters, SafetyRuleConfigField::MaximumX)?;
        require_finite(minimum_y_meters, SafetyRuleConfigField::MinimumY)?;
        require_finite(maximum_y_meters, SafetyRuleConfigField::MaximumY)?;
        require_range(
            minimum_x_meters,
            maximum_x_meters,
            SafetyRuleConfigField::MinimumX,
            SafetyRuleConfigField::MaximumX,
        )?;
        require_range(
            minimum_y_meters,
            maximum_y_meters,
            SafetyRuleConfigField::MinimumY,
            SafetyRuleConfigField::MaximumY,
        )?;

        Ok(Self {
            frame,
            maximum_x_meters,
            maximum_y_meters,
            minimum_x_meters,
            minimum_y_meters,
            rule_id,
        })
    }

    /// Returns the stable identifier of this rule.
    #[must_use]
    pub const fn rule_id(self) -> SafetyRuleId {
        self.rule_id
    }

    /// Evaluates one motion intent against the configured workspace.
    #[must_use]
    pub fn evaluate(
        self,
        evaluation: SafetyEvaluation,
        intent: MotionIntent,
    ) -> IntentSafetyDecision<MotionIntent> {
        let MotionIntent::MoveTo { target } = intent else {
            return IntentSafetyDecision::Allow { evaluation, intent };
        };

        if target.frame() != self.frame {
            return IntentSafetyDecision::Reject {
                finding: self.finding(SafetyReason::FrameMismatch, evaluation),
            };
        }

        let x_meters = target
            .x_meters()
            .clamp(self.minimum_x_meters, self.maximum_x_meters);
        let y_meters = target
            .y_meters()
            .clamp(self.minimum_y_meters, self.maximum_y_meters);
        let outside_workspace = target.x_meters() < self.minimum_x_meters
            || target.x_meters() > self.maximum_x_meters
            || target.y_meters() < self.minimum_y_meters
            || target.y_meters() > self.maximum_y_meters;

        if !outside_workspace {
            return IntentSafetyDecision::Allow { evaluation, intent };
        }

        let Ok(target) = PlanarPose::new(self.frame, x_meters, y_meters, target.heading_radians())
        else {
            return IntentSafetyDecision::Reject {
                finding: self.finding(SafetyReason::InvalidCommand, evaluation),
            };
        };

        IntentSafetyDecision::Clamp {
            finding: self.finding(SafetyReason::WorkspaceLimit, evaluation),
            intent: MotionIntent::MoveTo { target },
        }
    }

    fn finding(self, reason: SafetyReason, evaluation: SafetyEvaluation) -> SafetyFinding {
        SafetyFinding::new(self.rule_id, reason, evaluation)
    }
}

/// Clamps planar candidate actions to absolute velocity limits in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VelocityLimitRule {
    frame: FrameId,
    maximum_x_meters_per_second: f64,
    maximum_y_meters_per_second: f64,
    maximum_yaw_radians_per_second: f64,
    rule_id: SafetyRuleId,
}

impl VelocityLimitRule {
    /// Creates finite, non-negative absolute velocity limits in `frame`.
    ///
    /// # Errors
    ///
    /// Returns [`SafetyRuleConfigError::NonFinite`] for a non-finite limit or
    /// [`SafetyRuleConfigError::NegativeLimit`] for a negative limit.
    #[allow(
        clippy::similar_names,
        reason = "axis-qualified SI names prevent velocity limits from being swapped"
    )]
    pub fn new(
        rule_id: SafetyRuleId,
        frame: FrameId,
        maximum_x_meters_per_second: f64,
        maximum_y_meters_per_second: f64,
        maximum_yaw_radians_per_second: f64,
    ) -> Result<Self, SafetyRuleConfigError> {
        require_non_negative_limit(
            maximum_x_meters_per_second,
            SafetyRuleConfigField::MaximumXVelocity,
        )?;
        require_non_negative_limit(
            maximum_y_meters_per_second,
            SafetyRuleConfigField::MaximumYVelocity,
        )?;
        require_non_negative_limit(
            maximum_yaw_radians_per_second,
            SafetyRuleConfigField::MaximumYawVelocity,
        )?;

        Ok(Self {
            frame,
            maximum_x_meters_per_second,
            maximum_y_meters_per_second,
            maximum_yaw_radians_per_second,
            rule_id,
        })
    }

    /// Returns the stable identifier of this rule.
    #[must_use]
    pub const fn rule_id(self) -> SafetyRuleId {
        self.rule_id
    }

    /// Evaluates one candidate motion action against configured velocity limits.
    #[must_use]
    pub fn evaluate(
        self,
        evaluation: SafetyEvaluation,
        action: MotionAction,
    ) -> CommandSafetyDecision<MotionAction> {
        let MotionAction::ApplyVelocity { velocity } = action else {
            return CommandSafetyDecision::Allow { action, evaluation };
        };

        if velocity.frame() != self.frame {
            return CommandSafetyDecision::Reject {
                finding: self.finding(SafetyReason::FrameMismatch, evaluation),
            };
        }

        let exceeds_limit = velocity.x_meters_per_second().abs() > self.maximum_x_meters_per_second
            || velocity.y_meters_per_second().abs() > self.maximum_y_meters_per_second
            || velocity.yaw_radians_per_second().abs() > self.maximum_yaw_radians_per_second;

        if !exceeds_limit {
            return CommandSafetyDecision::Allow { action, evaluation };
        }

        let Ok(velocity) = PlanarVelocity::new(
            self.frame,
            velocity.x_meters_per_second().clamp(
                -self.maximum_x_meters_per_second,
                self.maximum_x_meters_per_second,
            ),
            velocity.y_meters_per_second().clamp(
                -self.maximum_y_meters_per_second,
                self.maximum_y_meters_per_second,
            ),
            velocity.yaw_radians_per_second().clamp(
                -self.maximum_yaw_radians_per_second,
                self.maximum_yaw_radians_per_second,
            ),
        ) else {
            return CommandSafetyDecision::Reject {
                finding: self.finding(SafetyReason::InvalidCommand, evaluation),
            };
        };

        CommandSafetyDecision::Clamp {
            action: MotionAction::ApplyVelocity { velocity },
            finding: self.finding(SafetyReason::VelocityLimit, evaluation),
        }
    }

    fn finding(self, reason: SafetyReason, evaluation: SafetyEvaluation) -> SafetyFinding {
        SafetyFinding::new(self.rule_id, reason, evaluation)
    }
}

/// Bounded V0.1 motion-safety pipeline with explicit intent and command stages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSafetyRuntime {
    freshness_rule_id: SafetyRuleId,
    velocity_rule: VelocityLimitRule,
    workspace_rule: WorkspaceLimitRule,
}

impl MotionSafetyRuntime {
    /// Creates a motion-safety runtime from a fixed set of rules.
    #[must_use]
    pub const fn new(
        freshness_rule_id: SafetyRuleId,
        workspace_rule: WorkspaceLimitRule,
        velocity_rule: VelocityLimitRule,
    ) -> Self {
        Self {
            freshness_rule_id,
            velocity_rule,
            workspace_rule,
        }
    }

    /// Evaluates an intent against freshness and workspace rules.
    ///
    /// `Stop` remains permitted even when freshness cannot be proven, because
    /// loss of state must never disable the bounded stop path.
    #[must_use]
    pub fn evaluate_intent<S>(
        self,
        snapshot: &StateSnapshot<S>,
        evaluated_at: Timestamp,
        intent: MotionIntent,
    ) -> IntentSafetyDecision<MotionIntent> {
        let evaluation = evaluation(snapshot, evaluated_at);
        if matches!(intent, MotionIntent::Stop) {
            return IntentSafetyDecision::Allow { evaluation, intent };
        }

        if let Err(error) = snapshot.require_fresh_at(evaluated_at) {
            return IntentSafetyDecision::Reject {
                finding: SafetyFinding::new(
                    self.freshness_rule_id,
                    freshness_reason(error),
                    evaluation,
                ),
            };
        }

        self.workspace_rule.evaluate(evaluation, intent)
    }

    /// Evaluates a candidate action against freshness and velocity rules.
    ///
    /// `Stop` remains dispatchable without fresh state. Any other action is
    /// interrupted when freshness cannot be proven.
    #[must_use]
    pub fn evaluate_command<S>(
        self,
        snapshot: &StateSnapshot<S>,
        evaluated_at: Timestamp,
        action: MotionAction,
    ) -> CommandSafetyDecision<MotionAction> {
        let evaluation = evaluation(snapshot, evaluated_at);
        if matches!(action, MotionAction::Stop) {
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

        self.velocity_rule.evaluate(evaluation, action)
    }
}

fn evaluation<S>(snapshot: &StateSnapshot<S>, evaluated_at: Timestamp) -> SafetyEvaluation {
    SafetyEvaluation::new(evaluated_at, snapshot.source(), snapshot.version())
}

fn freshness_reason(error: StateFreshnessError) -> SafetyReason {
    match error {
        StateFreshnessError::InvalidCheckTime(_) => SafetyReason::InvalidStateTime,
        StateFreshnessError::Stale { .. } => SafetyReason::StaleState,
    }
}

fn require_finite(value: f64, field: SafetyRuleConfigField) -> Result<(), SafetyRuleConfigError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(SafetyRuleConfigError::NonFinite(field))
    }
}

fn require_range(
    minimum_value: f64,
    maximum_value: f64,
    minimum: SafetyRuleConfigField,
    maximum: SafetyRuleConfigField,
) -> Result<(), SafetyRuleConfigError> {
    if minimum_value <= maximum_value {
        Ok(())
    } else {
        Err(SafetyRuleConfigError::InvalidRange { minimum, maximum })
    }
}

fn require_non_negative_limit(
    value: f64,
    field: SafetyRuleConfigField,
) -> Result<(), SafetyRuleConfigError> {
    require_finite(value, field)?;
    if value >= 0.0 {
        Ok(())
    } else {
        Err(SafetyRuleConfigError::NegativeLimit(field))
    }
}

#[cfg(test)]
mod tests;
