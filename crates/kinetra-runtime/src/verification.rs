use std::{
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

use kinetra_core::{
    DeviceDispatchAck, DeviceId, FrameId, GripperAction, GripperObservation, MotionObservation,
    PlanarPose, TimeError, Timestamp, VerificationConclusion, VerificationEvidence,
};

/// Numeric field in a motion outcome-verification contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionVerificationMetric {
    /// Euclidean position tolerance in meters.
    PositionTolerance,
    /// Absolute shortest-path heading tolerance in radians.
    HeadingTolerance,
    /// Maximum terminal planar speed in meters per second.
    LinearSpeedTolerance,
    /// Maximum terminal absolute yaw speed in radians per second.
    YawSpeedTolerance,
    /// Computed Euclidean position error in meters.
    PositionError,
    /// Computed absolute shortest-path heading error in radians.
    HeadingError,
    /// Computed terminal planar speed in meters per second.
    LinearSpeed,
    /// Computed terminal absolute yaw speed in radians per second.
    YawSpeed,
}

/// Failure to construct a motion verification contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionVerificationConfigError {
    /// A tolerance is NaN or infinite.
    NonFinite(MotionVerificationMetric),
    /// A tolerance is negative.
    Negative(MotionVerificationMetric),
}

impl fmt::Display for MotionVerificationConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(metric) => {
                write!(
                    formatter,
                    "motion verification metric {metric:?} is not finite"
                )
            }
            Self::Negative(metric) => {
                write!(
                    formatter,
                    "motion verification metric {metric:?} is negative"
                )
            }
        }
    }
}

impl Error for MotionVerificationConfigError {}

/// Validated success bounds for a planar motion outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionVerificationConfig {
    heading_tolerance_radians: f64,
    linear_speed_tolerance_meters_per_second: f64,
    position_tolerance_meters: f64,
    yaw_speed_tolerance_radians_per_second: f64,
}

impl MotionVerificationConfig {
    /// Creates finite, non-negative planar success tolerances.
    ///
    /// # Errors
    ///
    /// Returns [`MotionVerificationConfigError`] for a non-finite or negative
    /// tolerance.
    pub fn new(
        position_tolerance_meters: f64,
        heading_tolerance_radians: f64,
        linear_speed_tolerance_meters_per_second: f64,
        yaw_speed_tolerance_radians_per_second: f64,
    ) -> Result<Self, MotionVerificationConfigError> {
        require_non_negative(
            position_tolerance_meters,
            MotionVerificationMetric::PositionTolerance,
        )?;
        require_non_negative(
            heading_tolerance_radians,
            MotionVerificationMetric::HeadingTolerance,
        )?;
        require_non_negative(
            linear_speed_tolerance_meters_per_second,
            MotionVerificationMetric::LinearSpeedTolerance,
        )?;
        require_non_negative(
            yaw_speed_tolerance_radians_per_second,
            MotionVerificationMetric::YawSpeedTolerance,
        )?;

        Ok(Self {
            heading_tolerance_radians,
            linear_speed_tolerance_meters_per_second,
            position_tolerance_meters,
            yaw_speed_tolerance_radians_per_second,
        })
    }

    /// Returns the inclusive position-error bound in meters.
    #[must_use]
    pub const fn position_tolerance_meters(self) -> f64 {
        self.position_tolerance_meters
    }

    /// Returns the inclusive absolute heading-error bound in radians.
    #[must_use]
    pub const fn heading_tolerance_radians(self) -> f64 {
        self.heading_tolerance_radians
    }

    /// Returns the inclusive terminal planar-speed bound.
    #[must_use]
    pub const fn linear_speed_tolerance_meters_per_second(self) -> f64 {
        self.linear_speed_tolerance_meters_per_second
    }

    /// Returns the inclusive terminal absolute yaw-speed bound.
    #[must_use]
    pub const fn yaw_speed_tolerance_radians_per_second(self) -> f64 {
        self.yaw_speed_tolerance_radians_per_second
    }
}

/// Result of comparing one observed metric with its inclusive bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionBoundStatus {
    /// The metric is within its declared tolerance.
    WithinTolerance,
    /// The metric exceeds its declared tolerance.
    Exceeded,
}

/// Status of every declared motion success bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionMismatch {
    heading: MotionBoundStatus,
    linear_speed: MotionBoundStatus,
    position: MotionBoundStatus,
    yaw_speed: MotionBoundStatus,
}

impl MotionMismatch {
    /// Returns position-error bound status.
    #[must_use]
    pub const fn position(self) -> MotionBoundStatus {
        self.position
    }

    /// Returns heading-error bound status.
    #[must_use]
    pub const fn heading(self) -> MotionBoundStatus {
        self.heading
    }

    /// Returns terminal planar-speed bound status.
    #[must_use]
    pub const fn linear_speed(self) -> MotionBoundStatus {
        self.linear_speed
    }

    /// Returns terminal absolute yaw-speed bound status.
    #[must_use]
    pub const fn yaw_speed(self) -> MotionBoundStatus {
        self.yaw_speed
    }
}

/// Auditable comparison between a target pose and a device observation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionVerification {
    conclusion: VerificationConclusion,
    heading_error_radians: f64,
    linear_speed_meters_per_second: f64,
    mismatch: Option<MotionMismatch>,
    observed: PlanarPose,
    position_error_meters: f64,
    target: PlanarPose,
    verified_at: Timestamp,
    yaw_speed_radians_per_second: f64,
}

impl MotionVerification {
    /// Returns the target pose used as the success contract.
    #[must_use]
    pub const fn target(self) -> PlanarPose {
        self.target
    }

    /// Returns the observed pose compared with the target.
    #[must_use]
    pub const fn observed(self) -> PlanarPose {
        self.observed
    }

    /// Returns Euclidean position error in meters.
    #[must_use]
    pub const fn position_error_meters(self) -> f64 {
        self.position_error_meters
    }

    /// Returns absolute shortest-path heading error in radians.
    #[must_use]
    pub const fn heading_error_radians(self) -> f64 {
        self.heading_error_radians
    }

    /// Returns observed terminal planar speed in meters per second.
    #[must_use]
    pub const fn linear_speed_meters_per_second(self) -> f64 {
        self.linear_speed_meters_per_second
    }

    /// Returns observed terminal absolute yaw speed in radians per second.
    #[must_use]
    pub const fn yaw_speed_radians_per_second(self) -> f64 {
        self.yaw_speed_radians_per_second
    }

    /// Returns which bounds failed, or `None` when the outcome was verified.
    #[must_use]
    pub const fn mismatch(self) -> Option<MotionMismatch> {
        self.mismatch
    }
}

impl VerificationEvidence for MotionVerification {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }

    fn conclusion(&self) -> VerificationConclusion {
        self.conclusion
    }
}

/// Failure to compare physical motion evidence with a target contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionVerificationError {
    /// Acknowledgement and observation refer to different devices.
    DeviceMismatch {
        /// Device that acknowledged the action.
        acknowledged_device: DeviceId,
        /// Device that produced the observation.
        observed_device: DeviceId,
    },
    /// Target and observed poses use different coordinate frames.
    FrameMismatch {
        /// Frame of the declared target.
        target_frame: FrameId,
        /// Frame of the observed pose.
        observed_frame: FrameId,
    },
    /// Observation predates acknowledgement or uses another clock.
    InvalidObservationTime(TimeError),
    /// Verification predates observation or uses another clock.
    InvalidVerificationTime(TimeError),
    /// Finite inputs produced a non-finite comparison metric.
    InvalidComputation(MotionVerificationMetric),
}

impl fmt::Display for MotionVerificationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceMismatch {
                acknowledged_device,
                observed_device,
            } => write!(
                formatter,
                "observed device {observed_device} differs from acknowledged device {acknowledged_device}"
            ),
            Self::FrameMismatch {
                target_frame,
                observed_frame,
            } => write!(
                formatter,
                "observed pose frame {observed_frame} differs from target frame {target_frame}"
            ),
            Self::InvalidObservationTime(error) => {
                write!(formatter, "invalid motion observation time: {error}")
            }
            Self::InvalidVerificationTime(error) => {
                write!(formatter, "invalid motion verification time: {error}")
            }
            Self::InvalidComputation(metric) => {
                write!(
                    formatter,
                    "motion verification metric {metric:?} is not finite"
                )
            }
        }
    }
}

impl Error for MotionVerificationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidObservationTime(error) | Self::InvalidVerificationTime(error) => {
                Some(error)
            }
            Self::DeviceMismatch { .. }
            | Self::FrameMismatch { .. }
            | Self::InvalidComputation(_) => None,
        }
    }
}

/// Stateless verifier for planar target-pose outcomes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionVerifier {
    config: MotionVerificationConfig,
}

/// Numeric field in a gripper outcome-verification contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperVerificationMetric {
    /// Inclusive target-width error bound in millimetres.
    WidthTolerance,
    /// Inclusive terminal force error bound in newtons.
    ForceTolerance,
    /// Inclusive terminal velocity bound in millimetres per second.
    VelocityTolerance,
    /// Computed absolute target-width error in millimetres.
    WidthError,
    /// Computed force excess above the action's maximum in newtons.
    ForceError,
    /// Computed terminal jaw velocity in millimetres per second.
    Velocity,
}

/// Failure to construct a gripper outcome-verification contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperVerificationConfigError {
    /// A tolerance is NaN or infinite.
    NonFinite(GripperVerificationMetric),
    /// A tolerance is negative.
    Negative(GripperVerificationMetric),
}

impl fmt::Display for GripperVerificationConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(metric) => {
                write!(
                    formatter,
                    "gripper verification metric {metric:?} is not finite"
                )
            }
            Self::Negative(metric) => {
                write!(
                    formatter,
                    "gripper verification metric {metric:?} is negative"
                )
            }
        }
    }
}

impl Error for GripperVerificationConfigError {}

/// Validated success bounds for a gripper action outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GripperVerificationConfig {
    force_tolerance_newtons: f64,
    velocity_tolerance_millimetres_per_second: f64,
    width_tolerance_millimetres: f64,
}

impl GripperVerificationConfig {
    /// Creates finite, non-negative gripper outcome tolerances.
    ///
    /// # Errors
    ///
    /// Returns [`GripperVerificationConfigError`] for a non-finite or negative
    /// tolerance.
    pub fn new(
        width_tolerance_millimetres: f64,
        force_tolerance_newtons: f64,
        velocity_tolerance_millimetres_per_second: f64,
    ) -> Result<Self, GripperVerificationConfigError> {
        require_gripper_non_negative(
            width_tolerance_millimetres,
            GripperVerificationMetric::WidthTolerance,
        )?;
        require_gripper_non_negative(
            force_tolerance_newtons,
            GripperVerificationMetric::ForceTolerance,
        )?;
        require_gripper_non_negative(
            velocity_tolerance_millimetres_per_second,
            GripperVerificationMetric::VelocityTolerance,
        )?;
        Ok(Self {
            force_tolerance_newtons,
            velocity_tolerance_millimetres_per_second,
            width_tolerance_millimetres,
        })
    }

    /// Returns the inclusive width-error tolerance in millimetres.
    #[must_use]
    pub const fn width_tolerance_millimetres(self) -> f64 {
        self.width_tolerance_millimetres
    }

    /// Returns the inclusive force-error tolerance in newtons.
    #[must_use]
    pub const fn force_tolerance_newtons(self) -> f64 {
        self.force_tolerance_newtons
    }

    /// Returns the inclusive terminal velocity tolerance.
    #[must_use]
    pub const fn velocity_tolerance_millimetres_per_second(self) -> f64 {
        self.velocity_tolerance_millimetres_per_second
    }
}

/// Status of each declared gripper verification bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperBoundStatus {
    /// The metric is within its inclusive tolerance.
    WithinTolerance,
    /// The metric exceeds its inclusive tolerance.
    Exceeded,
}

/// Auditable comparison between a gripper action and physical observation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GripperVerification {
    conclusion: VerificationConclusion,
    force_error_newtons: Option<f64>,
    mismatch: Option<GripperMismatch>,
    observed: GripperObservation,
    target_width_millimetres: Option<f64>,
    verified_at: Timestamp,
    velocity_millimetres_per_second: f64,
    width_error_millimetres: Option<f64>,
}

impl GripperVerification {
    /// Returns the terminal verification conclusion.
    #[must_use]
    pub const fn conclusion(self) -> VerificationConclusion {
        self.conclusion
    }

    /// Returns the observed gripper state.
    #[must_use]
    pub const fn observed(self) -> GripperObservation {
        self.observed
    }

    /// Returns the optional target width used by this action.
    #[must_use]
    pub const fn target_width_millimetres(self) -> Option<f64> {
        self.target_width_millimetres
    }

    /// Returns absolute target-width error when the action has a target width.
    #[must_use]
    pub const fn width_error_millimetres(self) -> Option<f64> {
        self.width_error_millimetres
    }

    /// Returns force excess above the action limit when it has one.
    #[must_use]
    pub const fn force_error_newtons(self) -> Option<f64> {
        self.force_error_newtons
    }

    /// Returns terminal jaw velocity.
    #[must_use]
    pub const fn velocity_millimetres_per_second(self) -> f64 {
        self.velocity_millimetres_per_second
    }

    /// Returns which bounds failed, or `None` when the outcome was verified.
    #[must_use]
    pub const fn mismatch(self) -> Option<GripperMismatch> {
        self.mismatch
    }
}

impl VerificationEvidence for GripperVerification {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }

    fn conclusion(&self) -> VerificationConclusion {
        self.conclusion
    }
}

/// Per-bound result for a gripper verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperMismatch {
    force: GripperBoundStatus,
    velocity: GripperBoundStatus,
    width: Option<GripperBoundStatus>,
}

impl GripperMismatch {
    /// Returns force-bound status.
    #[must_use]
    pub const fn force(self) -> GripperBoundStatus {
        self.force
    }

    /// Returns terminal velocity-bound status.
    #[must_use]
    pub const fn velocity(self) -> GripperBoundStatus {
        self.velocity
    }

    /// Returns width-bound status when the action had a target width.
    #[must_use]
    pub const fn width(self) -> Option<GripperBoundStatus> {
        self.width
    }
}

/// Stateless verifier for gripper action outcomes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GripperVerifier {
    config: GripperVerificationConfig,
}

impl GripperVerifier {
    /// Creates a verifier from validated gripper success bounds.
    #[must_use]
    pub const fn new(config: GripperVerificationConfig) -> Self {
        Self { config }
    }

    /// Compares a physical observation with a permit-bound gripper action.
    ///
    /// `Stop` has no target width or force limit and therefore verifies only
    /// that terminal velocity is within the configured bound. For `MoveTo`,
    /// width and force are compared against the policy candidate's limits.
    ///
    /// # Errors
    ///
    /// Returns [`GripperVerificationError`] when identity, causal time, or
    /// finite comparison evidence cannot be proven.
    pub fn verify(
        self,
        action: GripperAction,
        acknowledgement: DeviceDispatchAck,
        observation: GripperObservation,
        verified_at: Timestamp,
    ) -> Result<GripperVerification, GripperVerificationError> {
        if observation.device_id() != acknowledgement.device_id() {
            return Err(GripperVerificationError::DeviceMismatch {
                acknowledged_device: acknowledgement.device_id(),
                observed_device: observation.device_id(),
            });
        }
        observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .map_err(GripperVerificationError::InvalidObservationTime)?;
        verified_at
            .checked_duration_since(observation.observed_at())
            .map_err(GripperVerificationError::InvalidVerificationTime)?;

        let velocity = observation.velocity().millimetres_per_second();
        require_gripper_finite(velocity, GripperVerificationMetric::Velocity)?;
        let velocity_matches = velocity <= self.config.velocity_tolerance_millimetres_per_second;
        let (target_width, width_error, width_matches, force_error, force_matches) = match action {
            GripperAction::Stop => (None, None, true, None, true),
            GripperAction::MoveTo {
                width, force_limit, ..
            } => {
                let width_error = (observation.width().millimetres() - width.millimetres()).abs();
                require_gripper_finite(width_error, GripperVerificationMetric::WidthError)?;
                // `force_limit` is an upper bound, not a target. Force below
                // the limit is therefore a successful outcome; only excess
                // force contributes to the error metric.
                let force_error = (observation.force().newtons() - force_limit.newtons()).max(0.0);
                require_gripper_finite(force_error, GripperVerificationMetric::ForceError)?;
                (
                    Some(width.millimetres()),
                    Some(width_error),
                    width_error <= self.config.width_tolerance_millimetres,
                    Some(force_error),
                    force_error <= self.config.force_tolerance_newtons,
                )
            }
        };
        let all_match = width_matches && force_matches && velocity_matches;
        let mismatch = (!all_match).then_some(GripperMismatch {
            force: gripper_bound_status(force_matches),
            velocity: gripper_bound_status(velocity_matches),
            width: target_width.map(|_| gripper_bound_status(width_matches)),
        });
        Ok(GripperVerification {
            conclusion: if all_match {
                VerificationConclusion::Verified
            } else {
                VerificationConclusion::OutcomeMismatch
            },
            force_error_newtons: force_error,
            mismatch,
            observed: observation,
            target_width_millimetres: target_width,
            verified_at,
            velocity_millimetres_per_second: velocity,
            width_error_millimetres: width_error,
        })
    }
}

/// Failure to compare a gripper action with physical evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperVerificationError {
    /// Acknowledgement and observation refer to different devices.
    DeviceMismatch {
        /// Device that acknowledged the action.
        acknowledged_device: DeviceId,
        /// Device that produced the observation.
        observed_device: DeviceId,
    },
    /// Observation predates acknowledgement or uses another clock.
    InvalidObservationTime(TimeError),
    /// Verification predates observation or uses another clock.
    InvalidVerificationTime(TimeError),
    /// Finite inputs produced a non-finite comparison metric.
    InvalidComputation(GripperVerificationMetric),
}

impl fmt::Display for GripperVerificationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceMismatch {
                acknowledged_device,
                observed_device,
            } => write!(
                formatter,
                "observed device {observed_device} differs from acknowledged device {acknowledged_device}"
            ),
            Self::InvalidObservationTime(error) => {
                write!(formatter, "invalid gripper observation time: {error}")
            }
            Self::InvalidVerificationTime(error) => {
                write!(formatter, "invalid gripper verification time: {error}")
            }
            Self::InvalidComputation(metric) => {
                write!(
                    formatter,
                    "gripper verification metric {metric:?} is not finite"
                )
            }
        }
    }
}

impl Error for GripperVerificationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidObservationTime(error) | Self::InvalidVerificationTime(error) => {
                Some(error)
            }
            Self::DeviceMismatch { .. } | Self::InvalidComputation(_) => None,
        }
    }
}

impl MotionVerifier {
    /// Creates a verifier from validated success bounds.
    #[must_use]
    pub const fn new(config: MotionVerificationConfig) -> Self {
        Self { config }
    }

    /// Compares a device observation with a declared target pose.
    ///
    /// Tolerance violations are coherent [`MotionVerification`] results with an
    /// `OutcomeMismatch` conclusion. Invalid identity, frame, time, or arithmetic
    /// evidence returns an error and cannot become a receipt.
    ///
    /// # Errors
    ///
    /// Returns [`MotionVerificationError`] when causal evidence is incoherent or
    /// comparison arithmetic is non-finite.
    pub fn verify(
        self,
        target: PlanarPose,
        acknowledgement: DeviceDispatchAck,
        observation: MotionObservation,
        verified_at: Timestamp,
    ) -> Result<MotionVerification, MotionVerificationError> {
        if observation.device_id() != acknowledgement.device_id() {
            return Err(MotionVerificationError::DeviceMismatch {
                acknowledged_device: acknowledgement.device_id(),
                observed_device: observation.device_id(),
            });
        }
        if observation.pose().frame() != target.frame() {
            return Err(MotionVerificationError::FrameMismatch {
                target_frame: target.frame(),
                observed_frame: observation.pose().frame(),
            });
        }
        observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .map_err(MotionVerificationError::InvalidObservationTime)?;
        verified_at
            .checked_duration_since(observation.observed_at())
            .map_err(MotionVerificationError::InvalidVerificationTime)?;

        let delta_x = target.x_meters() - observation.pose().x_meters();
        let delta_y = target.y_meters() - observation.pose().y_meters();
        let position_error_meters = delta_x.hypot(delta_y);
        require_finite(
            position_error_meters,
            MotionVerificationMetric::PositionError,
        )?;
        let heading_error_radians = shortest_angular_distance(
            observation.pose().heading_radians(),
            target.heading_radians(),
        )
        .abs();
        require_finite(
            heading_error_radians,
            MotionVerificationMetric::HeadingError,
        )?;
        let linear_speed_meters_per_second = observation
            .velocity()
            .x_meters_per_second()
            .hypot(observation.velocity().y_meters_per_second());
        require_finite(
            linear_speed_meters_per_second,
            MotionVerificationMetric::LinearSpeed,
        )?;
        let yaw_speed_radians_per_second = observation.velocity().yaw_radians_per_second().abs();
        require_finite(
            yaw_speed_radians_per_second,
            MotionVerificationMetric::YawSpeed,
        )?;

        let position_matches = position_error_meters <= self.config.position_tolerance_meters();
        let heading_matches = heading_error_radians <= self.config.heading_tolerance_radians();
        let linear_speed_matches = linear_speed_meters_per_second
            <= self.config.linear_speed_tolerance_meters_per_second();
        let yaw_speed_matches =
            yaw_speed_radians_per_second <= self.config.yaw_speed_tolerance_radians_per_second();
        let all_match =
            position_matches && heading_matches && linear_speed_matches && yaw_speed_matches;
        let mismatch = (!all_match).then_some(MotionMismatch {
            heading: bound_status(heading_matches),
            linear_speed: bound_status(linear_speed_matches),
            position: bound_status(position_matches),
            yaw_speed: bound_status(yaw_speed_matches),
        });
        let conclusion = if mismatch.is_none() {
            VerificationConclusion::Verified
        } else {
            VerificationConclusion::OutcomeMismatch
        };

        Ok(MotionVerification {
            conclusion,
            heading_error_radians,
            linear_speed_meters_per_second,
            mismatch,
            observed: observation.pose(),
            position_error_meters,
            target,
            verified_at,
            yaw_speed_radians_per_second,
        })
    }
}

fn require_non_negative(
    value: f64,
    metric: MotionVerificationMetric,
) -> Result<(), MotionVerificationConfigError> {
    if !value.is_finite() {
        return Err(MotionVerificationConfigError::NonFinite(metric));
    }
    if value < 0.0 {
        return Err(MotionVerificationConfigError::Negative(metric));
    }
    Ok(())
}

fn bound_status(matches: bool) -> MotionBoundStatus {
    if matches {
        MotionBoundStatus::WithinTolerance
    } else {
        MotionBoundStatus::Exceeded
    }
}

fn require_gripper_non_negative(
    value: f64,
    metric: GripperVerificationMetric,
) -> Result<(), GripperVerificationConfigError> {
    if !value.is_finite() {
        return Err(GripperVerificationConfigError::NonFinite(metric));
    }
    if value < 0.0 {
        return Err(GripperVerificationConfigError::Negative(metric));
    }
    Ok(())
}

fn require_gripper_finite(
    value: f64,
    metric: GripperVerificationMetric,
) -> Result<(), GripperVerificationError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(GripperVerificationError::InvalidComputation(metric))
    }
}

fn gripper_bound_status(matches: bool) -> GripperBoundStatus {
    if matches {
        GripperBoundStatus::WithinTolerance
    } else {
        GripperBoundStatus::Exceeded
    }
}

fn require_finite(
    value: f64,
    metric: MotionVerificationMetric,
) -> Result<(), MotionVerificationError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(MotionVerificationError::InvalidComputation(metric))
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

#[cfg(test)]
mod tests;
