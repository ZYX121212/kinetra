use std::{
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

use kinetra_core::{
    ActionId, FrameId, MAX_BOUND_STATE_FIELDS, MotionAction, MotionIntent, MotionValueError,
    PlanarPose, PlanarVelocity, PolicyId, PolicyOutput, StateFreshnessError, StateSnapshot,
    StateViewBinding, StateViewLineage, Timestamp,
};

/// A numeric field in the rule-based move-to policy configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyConfigField {
    /// Maximum translational speed in meters per second.
    MaximumLinearSpeed,
    /// Position proportional gain in inverse seconds.
    PositionGain,
    /// Position completion tolerance in meters.
    PositionTolerance,
    /// Maximum yaw speed in radians per second.
    MaximumYawSpeed,
    /// Heading proportional gain in inverse seconds.
    HeadingGain,
    /// Heading completion tolerance in radians.
    HeadingTolerance,
}

/// Failure to construct a policy with coherent finite parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyConfigError {
    /// A policy parameter is NaN or infinite.
    NonFinite(PolicyConfigField),
    /// A policy parameter is negative.
    Negative(PolicyConfigField),
}

impl fmt::Display for PolicyConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(field) => write!(formatter, "policy parameter {field:?} is not finite"),
            Self::Negative(field) => write!(formatter, "policy parameter {field:?} is negative"),
        }
    }
}

impl Error for PolicyConfigError {}

/// Validated translational control parameters for [`MoveToPolicy`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearControllerConfig {
    maximum_speed_meters_per_second: f64,
    position_gain_per_second: f64,
    position_tolerance_meters: f64,
}

impl LinearControllerConfig {
    /// Creates finite, non-negative translational control parameters.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyConfigError::NonFinite`] or
    /// [`PolicyConfigError::Negative`] for the corresponding invalid field.
    pub fn new(
        maximum_speed_meters_per_second: f64,
        position_gain_per_second: f64,
        position_tolerance_meters: f64,
    ) -> Result<Self, PolicyConfigError> {
        require_non_negative(
            maximum_speed_meters_per_second,
            PolicyConfigField::MaximumLinearSpeed,
        )?;
        require_non_negative(position_gain_per_second, PolicyConfigField::PositionGain)?;
        require_non_negative(
            position_tolerance_meters,
            PolicyConfigField::PositionTolerance,
        )?;

        Ok(Self {
            maximum_speed_meters_per_second,
            position_gain_per_second,
            position_tolerance_meters,
        })
    }
}

/// Validated yaw control parameters for [`MoveToPolicy`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngularControllerConfig {
    heading_gain_per_second: f64,
    heading_tolerance_radians: f64,
    maximum_yaw_radians_per_second: f64,
}

impl AngularControllerConfig {
    /// Creates finite, non-negative yaw control parameters.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyConfigError::NonFinite`] or
    /// [`PolicyConfigError::Negative`] for the corresponding invalid field.
    pub fn new(
        maximum_yaw_radians_per_second: f64,
        heading_gain_per_second: f64,
        heading_tolerance_radians: f64,
    ) -> Result<Self, PolicyConfigError> {
        require_non_negative(
            maximum_yaw_radians_per_second,
            PolicyConfigField::MaximumYawSpeed,
        )?;
        require_non_negative(heading_gain_per_second, PolicyConfigField::HeadingGain)?;
        require_non_negative(
            heading_tolerance_radians,
            PolicyConfigField::HeadingTolerance,
        )?;

        Ok(Self {
            heading_gain_per_second,
            heading_tolerance_radians,
            maximum_yaw_radians_per_second,
        })
    }
}

/// Failure to produce a candidate motion action.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveToPolicyError {
    /// The policy cannot prove that its input state is fresh.
    StateFreshness(StateFreshnessError),
    /// The current and target poses use different coordinate frames.
    FrameMismatch {
        /// Frame of the current state pose.
        state_frame: FrameId,
        /// Frame of the target pose.
        target_frame: FrameId,
    },
    /// The supplied aggregate-view lineage did not describe the snapshot.
    StateLineageMismatch,
    /// Arithmetic produced a value outside the motion domain contract.
    InvalidOutput(MotionValueError),
}

impl fmt::Display for MoveToPolicyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StateFreshness(error) => write!(formatter, "policy state is not fresh: {error}"),
            Self::FrameMismatch {
                state_frame,
                target_frame,
            } => write!(
                formatter,
                "policy frame mismatch: state {state_frame} != target {target_frame}"
            ),
            Self::StateLineageMismatch => {
                formatter.write_str("policy state-view lineage does not match snapshot")
            }
            Self::InvalidOutput(error) => write!(formatter, "policy output is invalid: {error}"),
        }
    }
}

impl Error for MoveToPolicyError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::StateFreshness(error) => Some(error),
            Self::FrameMismatch { .. } | Self::StateLineageMismatch => None,
            Self::InvalidOutput(error) => Some(error),
        }
    }
}

/// A bounded proportional policy for planar `MoveTo` intents.
///
/// The policy transforms position error in the state frame into a candidate
/// velocity in `body_frame`. It owns no device and grants no execution authority.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveToPolicy {
    angular: AngularControllerConfig,
    body_frame: FrameId,
    kinematics: PlanarKinematics,
    linear: LinearControllerConfig,
    policy_id: PolicyId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlanarKinematics {
    Holonomic,
    DifferentialDrive,
}

impl MoveToPolicy {
    /// Creates a rule-based move-to policy.
    #[must_use]
    pub const fn new(
        policy_id: PolicyId,
        body_frame: FrameId,
        linear: LinearControllerConfig,
        angular: AngularControllerConfig,
    ) -> Self {
        Self {
            angular,
            body_frame,
            kinematics: PlanarKinematics::Holonomic,
            linear,
            policy_id,
        }
    }

    /// Creates a move-to policy whose output is realizable by a differential
    /// drive: body-frame lateral velocity is always zero, while forward and yaw
    /// velocity steer toward the goal and then settle the requested heading.
    #[must_use]
    pub const fn new_differential_drive(
        policy_id: PolicyId,
        body_frame: FrameId,
        linear: LinearControllerConfig,
        angular: AngularControllerConfig,
    ) -> Self {
        Self {
            angular,
            body_frame,
            kinematics: PlanarKinematics::DifferentialDrive,
            linear,
            policy_id,
        }
    }

    /// Returns the policy identifier included in every output.
    #[must_use]
    pub const fn policy_id(self) -> PolicyId {
        self.policy_id
    }

    /// Produces a candidate action from a motion intent and robot pose snapshot.
    ///
    /// `Stop` produces a stop candidate even when state freshness cannot be
    /// proven. `MoveTo` requires fresh state and a matching target frame.
    ///
    /// # Errors
    ///
    /// Returns [`MoveToPolicyError::StateFreshness`] for stale or incomparable
    /// state, [`MoveToPolicyError::FrameMismatch`] for mismatched pose frames,
    /// or [`MoveToPolicyError::InvalidOutput`] when arithmetic cannot produce a
    /// valid finite candidate velocity.
    #[allow(
        clippy::similar_names,
        reason = "axis-qualified velocity names make the world-to-body transform auditable"
    )]
    pub fn evaluate(
        self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        produced_at: Timestamp,
        intent: MotionIntent,
    ) -> Result<PolicyOutput<MotionAction>, MoveToPolicyError> {
        if matches!(intent, MotionIntent::Stop) {
            return Ok(self.output(action_id, snapshot, produced_at, MotionAction::Stop));
        }

        snapshot
            .require_fresh_at(produced_at)
            .map_err(MoveToPolicyError::StateFreshness)?;

        let MotionIntent::MoveTo { target } = intent else {
            return Ok(self.output(action_id, snapshot, produced_at, MotionAction::Stop));
        };
        let current = *snapshot.state();
        if current.frame() != target.frame() {
            return Err(MoveToPolicyError::FrameMismatch {
                state_frame: current.frame(),
                target_frame: target.frame(),
            });
        }

        let delta_x = target.x_meters() - current.x_meters();
        let delta_y = target.y_meters() - current.y_meters();
        let distance = delta_x.hypot(delta_y);
        let heading_error =
            shortest_angular_distance(current.heading_radians(), target.heading_radians());
        let position_reached = distance <= self.linear.position_tolerance_meters;
        let heading_reached = heading_error.abs() <= self.angular.heading_tolerance_radians;

        if position_reached && heading_reached {
            return Ok(self.output(action_id, snapshot, produced_at, MotionAction::Stop));
        }

        let linear_speed = if position_reached {
            0.0
        } else {
            (self.linear.position_gain_per_second * distance)
                .min(self.linear.maximum_speed_meters_per_second)
        };
        let (body_x_velocity, body_y_velocity, steering_error) = match self.kinematics {
            PlanarKinematics::Holonomic => {
                let (world_x_velocity, world_y_velocity) = if position_reached {
                    (0.0, 0.0)
                } else {
                    (
                        linear_speed * delta_x / distance,
                        linear_speed * delta_y / distance,
                    )
                };
                let cosine = current.heading_radians().cos();
                let sine = current.heading_radians().sin();
                (
                    cosine * world_x_velocity + sine * world_y_velocity,
                    -sine * world_x_velocity + cosine * world_y_velocity,
                    heading_error,
                )
            }
            PlanarKinematics::DifferentialDrive if position_reached => (0.0, 0.0, heading_error),
            PlanarKinematics::DifferentialDrive => {
                let goal_heading = delta_y.atan2(delta_x);
                let steering_error =
                    shortest_angular_distance(current.heading_radians(), goal_heading);
                (
                    linear_speed * steering_error.cos().max(0.0),
                    0.0,
                    steering_error,
                )
            }
        };
        let yaw_velocity = (self.angular.heading_gain_per_second * steering_error).clamp(
            -self.angular.maximum_yaw_radians_per_second,
            self.angular.maximum_yaw_radians_per_second,
        );
        let velocity = PlanarVelocity::new(
            self.body_frame,
            body_x_velocity,
            body_y_velocity,
            yaw_velocity,
        )
        .map_err(MoveToPolicyError::InvalidOutput)?;

        Ok(self.output(
            action_id,
            snapshot,
            produced_at,
            MotionAction::ApplyVelocity { velocity },
        ))
    }

    /// Evaluates a policy while carrying exact state-view lineage.
    ///
    /// The one-field view lineage is checked against the snapshot before the
    /// candidate is returned, so a policy cannot silently act on a substituted
    /// state version or source.
    ///
    /// # Errors
    ///
    /// Returns [`MoveToPolicyError::StateLineageMismatch`] when the lineage
    /// does not describe `snapshot` at `produced_at`, or the same errors as
    /// [`Self::evaluate`] for policy computation.
    pub fn evaluate_with_lineage(
        self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        produced_at: Timestamp,
        intent: MotionIntent,
        state_lineage: StateViewLineage<1>,
    ) -> Result<PolicyOutput<MotionAction>, MoveToPolicyError> {
        let [field] = state_lineage.fields();
        if state_lineage.at() != produced_at
            || field.source() != snapshot.source()
            || field.version() != snapshot.version()
            || field.observed_at() != snapshot.observed_at()
            || field.valid_until() != snapshot.valid_until()
        {
            return Err(MoveToPolicyError::StateLineageMismatch);
        }
        Ok(self
            .evaluate(action_id, snapshot, produced_at, intent)?
            .with_state_lineage(state_lineage))
    }

    /// Evaluates a policy while carrying a bounded heterogeneous state context.
    ///
    /// The context must be fresh at `produced_at` and include the exact
    /// snapshot used for the motion calculation. The policy output carries
    /// only lineage metadata; it never receives a store or device handle.
    ///
    /// # Errors
    ///
    /// Returns [`MoveToPolicyError::StateLineageMismatch`] when the context is
    /// malformed, stale, or does not include `snapshot`.
    pub fn evaluate_with_state_context(
        self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        produced_at: Timestamp,
        intent: MotionIntent,
        state_context_lineage: StateViewLineage<MAX_BOUND_STATE_FIELDS>,
    ) -> Result<PolicyOutput<MotionAction>, MoveToPolicyError> {
        let snapshot_matches = state_context_lineage.fields().iter().any(|field| {
            field.source() == snapshot.source()
                && field.version() == snapshot.version()
                && field.observed_at() == snapshot.observed_at()
                && field.valid_until() == snapshot.valid_until()
        });
        if state_context_lineage.validate_at(produced_at).is_err() || !snapshot_matches {
            return Err(MoveToPolicyError::StateLineageMismatch);
        }
        let binding = StateViewBinding::new(state_context_lineage)
            .map_err(|_| MoveToPolicyError::StateLineageMismatch)?;
        let output = self.evaluate(action_id, snapshot, produced_at, intent)?;
        Ok(PolicyOutput::new(
            output.action_id(),
            output.policy_id(),
            output.produced_at(),
            output.state_source(),
            output.state_version(),
            *output.action(),
        )
        .with_state_context(binding))
    }

    fn output(
        self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        produced_at: Timestamp,
        action: MotionAction,
    ) -> PolicyOutput<MotionAction> {
        PolicyOutput::new(
            action_id,
            self.policy_id,
            produced_at,
            snapshot.source(),
            snapshot.version(),
            action,
        )
    }
}

fn shortest_angular_distance(from_radians: f64, to_radians: f64) -> f64 {
    let difference = to_radians - from_radians;
    if difference > PI {
        difference - TAU
    } else if difference < -PI {
        difference + TAU
    } else {
        difference
    }
}

fn require_non_negative(value: f64, field: PolicyConfigField) -> Result<(), PolicyConfigError> {
    if !value.is_finite() {
        return Err(PolicyConfigError::NonFinite(field));
    }
    if value < 0.0 {
        return Err(PolicyConfigError::Negative(field));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
