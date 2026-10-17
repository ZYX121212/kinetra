use std::{error::Error, f64::consts::PI, fmt};

use crate::{FrameId, WorldEntityClass, WorldEntityGeometry, WorldEntitySelection};

/// A field in a validated planar motion value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionField {
    /// X position in meters.
    XPosition,
    /// Y position in meters.
    YPosition,
    /// Heading in radians.
    Heading,
    /// X velocity in meters per second.
    XVelocity,
    /// Y velocity in meters per second.
    YVelocity,
    /// Yaw velocity in radians per second.
    YawVelocity,
}

/// Failure to construct a bounded, finite planar motion value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionValueError {
    /// A field contained NaN or an infinite value.
    NonFinite(MotionField),
    /// A heading was outside the canonical inclusive range `[-pi, pi]`.
    HeadingOutOfRange,
}

impl fmt::Display for MotionValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(field) => write!(formatter, "motion field {field:?} is not finite"),
            Self::HeadingOutOfRange => {
                formatter.write_str("heading must be within the inclusive range [-pi, pi]")
            }
        }
    }
}

impl Error for MotionValueError {}

/// A planar pose expressed in an explicit coordinate frame and SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarPose {
    frame: FrameId,
    heading_radians: f64,
    x_meters: f64,
    y_meters: f64,
}

impl PlanarPose {
    /// Creates a finite planar pose with a canonical heading.
    ///
    /// # Errors
    ///
    /// Returns [`MotionValueError::NonFinite`] for NaN or infinite coordinates,
    /// or [`MotionValueError::HeadingOutOfRange`] when `heading_radians` is not
    /// in the inclusive range `[-pi, pi]`.
    pub fn new(
        frame: FrameId,
        x_meters: f64,
        y_meters: f64,
        heading_radians: f64,
    ) -> Result<Self, MotionValueError> {
        require_finite(x_meters, MotionField::XPosition)?;
        require_finite(y_meters, MotionField::YPosition)?;
        require_finite(heading_radians, MotionField::Heading)?;

        if !(-PI..=PI).contains(&heading_radians) {
            return Err(MotionValueError::HeadingOutOfRange);
        }

        Ok(Self {
            frame,
            heading_radians,
            x_meters,
            y_meters,
        })
    }

    /// Returns the coordinate frame in which the pose is expressed.
    #[must_use]
    pub const fn frame(self) -> FrameId {
        self.frame
    }

    /// Returns the X position in meters.
    #[must_use]
    pub const fn x_meters(self) -> f64 {
        self.x_meters
    }

    /// Returns the Y position in meters.
    #[must_use]
    pub const fn y_meters(self) -> f64 {
        self.y_meters
    }

    /// Returns the heading in radians in the inclusive range `[-pi, pi]`.
    #[must_use]
    pub const fn heading_radians(self) -> f64 {
        self.heading_radians
    }
}

/// A planar translational and yaw velocity in an explicit coordinate frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarVelocity {
    frame: FrameId,
    x_meters_per_second: f64,
    y_meters_per_second: f64,
    yaw_radians_per_second: f64,
}

impl PlanarVelocity {
    /// Creates a finite planar velocity in SI units.
    ///
    /// # Errors
    ///
    /// Returns [`MotionValueError::NonFinite`] when any component is NaN or
    /// infinite.
    pub fn new(
        frame: FrameId,
        x_meters_per_second: f64,
        y_meters_per_second: f64,
        yaw_radians_per_second: f64,
    ) -> Result<Self, MotionValueError> {
        require_finite(x_meters_per_second, MotionField::XVelocity)?;
        require_finite(y_meters_per_second, MotionField::YVelocity)?;
        require_finite(yaw_radians_per_second, MotionField::YawVelocity)?;

        Ok(Self {
            frame,
            x_meters_per_second,
            y_meters_per_second,
            yaw_radians_per_second,
        })
    }

    /// Creates a stationary velocity in `frame`.
    #[must_use]
    pub const fn stationary(frame: FrameId) -> Self {
        Self {
            frame,
            x_meters_per_second: 0.0,
            y_meters_per_second: 0.0,
            yaw_radians_per_second: 0.0,
        }
    }

    /// Returns the coordinate frame in which the velocity is expressed.
    #[must_use]
    pub const fn frame(self) -> FrameId {
        self.frame
    }

    /// Returns the X velocity in meters per second.
    #[must_use]
    pub const fn x_meters_per_second(self) -> f64 {
        self.x_meters_per_second
    }

    /// Returns the Y velocity in meters per second.
    #[must_use]
    pub const fn y_meters_per_second(self) -> f64 {
        self.y_meters_per_second
    }

    /// Returns the yaw velocity in radians per second.
    #[must_use]
    pub const fn yaw_radians_per_second(self) -> f64 {
        self.yaw_radians_per_second
    }

    /// Returns whether all velocity components are exactly zero.
    #[must_use]
    pub fn is_stationary(self) -> bool {
        self.x_meters_per_second == 0.0
            && self.y_meters_per_second == 0.0
            && self.yaw_radians_per_second == 0.0
    }
}

/// A high-level desired motion outcome proposed to the trusted runtime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionIntent {
    /// Requests a bounded stop using the active capability's stop policy.
    Stop,
    /// Requests arrival at a target pose without prescribing actuator commands.
    MoveTo {
        /// Target pose in an explicit coordinate frame.
        target: PlanarPose,
    },
}

/// A distinct World-bound arrival intent retaining the complete selection.
///
/// It cannot be submitted as a coordinate `MotionIntent` through a conversion
/// API. A trusted World execution path must retain and recheck this evidence;
/// extracting the derived target alone is not sufficient execution authority.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionIntent {
    selection: WorldEntitySelection,
}

impl WorldMotionIntent {
    /// Creates the first supported World motion profile: a point landmark.
    ///
    /// This validates shape and class only. Configured confidence/frame limits,
    /// freshness, exact current scene and authority require runtime checks.
    ///
    /// # Errors
    ///
    /// Rejects non-landmarks and non-point geometry without altering evidence.
    pub fn new(selection: WorldEntitySelection) -> Result<Self, WorldMotionIntentError> {
        if selection.record().class() != WorldEntityClass::Landmark {
            return Err(WorldMotionIntentError::UnsupportedClass(
                selection.record().class(),
            ));
        }
        if !matches!(
            selection.record().geometry(),
            WorldEntityGeometry::Point { .. }
        ) {
            return Err(WorldMotionIntentError::UnsupportedGeometry);
        }
        Ok(Self { selection })
    }

    /// Returns the exact selected entity and scene revision.
    #[must_use]
    pub const fn selection(self) -> WorldEntitySelection {
        self.selection
    }

    /// Derives the target from retained point geometry, never caller coordinates.
    #[must_use]
    pub const fn target(self) -> PlanarPose {
        self.selection.record().geometry().pose()
    }
}

/// Failure to construct the initial World motion domain profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionIntentError {
    /// The first profile accepts only landmarks.
    UnsupportedClass(WorldEntityClass),
    /// The first profile accepts only point geometry.
    UnsupportedGeometry,
}

impl fmt::Display for WorldMotionIntentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedClass(class) => {
                write!(formatter, "World motion does not support class {class:?}")
            }
            Self::UnsupportedGeometry => {
                formatter.write_str("World motion requires point geometry")
            }
        }
    }
}

impl Error for WorldMotionIntentError {}

/// Decision boundary at which the owner rechecked World evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionCheckStage {
    /// Before activating an execution permit.
    Admission,
    /// Before one identified non-stop command reaches dispatch.
    Command {
        /// Candidate command whose dispatch depends on this check.
        action_id: crate::ActionId,
    },
    /// Before deciding that observed arrival is a verified success.
    Verification,
}

/// Exact reason a World motion check denied movement or success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionCheckFailure {
    /// Selected and current scene revisions differ.
    SceneChanged,
    /// No current record exists for the selected entity.
    AbsentEntity,
    /// Complete selected and retained records differ.
    RecordChanged,
    /// Decision time precedes observation or uses another clock.
    InvalidTime(crate::TimeError),
    /// The entity reached its exclusive validity deadline.
    Expired,
    /// Point geometry is outside the configured control frame.
    FrameMismatch,
    /// Confidence is below the configured inclusive threshold.
    InsufficientConfidence,
}

/// Derived outcome of one complete World precondition evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionCheckDecision {
    /// All configured World preconditions hold at the evaluated instant.
    Allowed,
    /// Movement or successful verification must be denied for this reason.
    Denied(WorldMotionCheckFailure),
}

/// Fixed-size, complete evidence of a World decision at one owner instant.
///
/// The decision is derived from all retained fields rather than supplied by a
/// caller. Construction grants no authority or scene reservation. Recorded
/// checks prove consistency of owner observations, not their authenticity or
/// collision freedom. Geometry is small domain evidence, never a sensor blob.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionCheck {
    intent: WorldMotionIntent,
    stage: WorldMotionCheckStage,
    control_frame: FrameId,
    minimum_confidence: crate::WorldEntityConfidence,
    current_revision: crate::WorldSceneRevision,
    current_entity: Option<crate::WorldEntityRecord>,
    checked_at: crate::Timestamp,
    decision: WorldMotionCheckDecision,
}

impl WorldMotionCheck {
    /// Evaluates the selected record against already available owner evidence.
    ///
    /// No allocation, transport access, model inference or service wait occurs.
    /// Each failure is retained as a typed denial, including incomparable time;
    /// a serializer must recompute the outcome rather than trust a wire flag.
    #[must_use]
    pub fn evaluate(
        intent: WorldMotionIntent,
        stage: WorldMotionCheckStage,
        control_frame: FrameId,
        minimum_confidence: crate::WorldEntityConfidence,
        current_revision: crate::WorldSceneRevision,
        current_entity: Option<crate::WorldEntityRecord>,
        checked_at: crate::Timestamp,
    ) -> Self {
        let selection = intent.selection();
        let record = selection.record();
        let failure = if selection.scene_revision() != current_revision {
            Some(WorldMotionCheckFailure::SceneChanged)
        } else if current_entity.is_none() {
            Some(WorldMotionCheckFailure::AbsentEntity)
        } else if current_entity != Some(record) {
            Some(WorldMotionCheckFailure::RecordChanged)
        } else {
            match record.is_stale_at(checked_at) {
                Err(error) => Some(WorldMotionCheckFailure::InvalidTime(error)),
                Ok(true) => Some(WorldMotionCheckFailure::Expired),
                Ok(false) if intent.target().frame() != control_frame => {
                    Some(WorldMotionCheckFailure::FrameMismatch)
                }
                Ok(false) if record.confidence().get() < minimum_confidence.get() => {
                    Some(WorldMotionCheckFailure::InsufficientConfidence)
                }
                Ok(false) => None,
            }
        };
        Self {
            intent,
            stage,
            control_frame,
            minimum_confidence,
            current_revision,
            current_entity,
            checked_at,
            decision: failure.map_or(
                WorldMotionCheckDecision::Allowed,
                WorldMotionCheckDecision::Denied,
            ),
        }
    }
    /// Returns the complete immutable selected intent.
    #[must_use]
    pub const fn intent(self) -> WorldMotionIntent {
        self.intent
    }
    /// Returns the boundary and, for commands, exact candidate identity.
    #[must_use]
    pub const fn stage(self) -> WorldMotionCheckStage {
        self.stage
    }
    /// Returns the registered control frame used for this decision.
    #[must_use]
    pub const fn control_frame(self) -> FrameId {
        self.control_frame
    }
    /// Returns the configured inclusive confidence threshold.
    #[must_use]
    pub const fn minimum_confidence(self) -> crate::WorldEntityConfidence {
        self.minimum_confidence
    }
    /// Returns the current owner scene revision, including on denial.
    #[must_use]
    pub const fn current_revision(self) -> crate::WorldSceneRevision {
        self.current_revision
    }
    /// Returns the complete current record or explicit absence.
    #[must_use]
    pub const fn current_entity(self) -> Option<crate::WorldEntityRecord> {
        self.current_entity
    }
    /// Returns the owner decision instant.
    #[must_use]
    pub const fn checked_at(self) -> crate::Timestamp {
        self.checked_at
    }
    /// Returns the computed decision; no public setter can substitute it.
    #[must_use]
    pub const fn decision(self) -> WorldMotionCheckDecision {
        self.decision
    }
}

/// A candidate planar motion action produced by a policy.
///
/// Candidate actions have no hardware authority until command safety accepts
/// them and the runtime binds them to an execution permit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionAction {
    /// Requests the device-specific bounded stop behavior.
    Stop,
    /// Proposes a planar velocity for command-safety evaluation.
    ApplyVelocity {
        /// Candidate velocity in an explicit coordinate frame.
        velocity: PlanarVelocity,
    },
}

fn require_finite(value: f64, field: MotionField) -> Result<(), MotionValueError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(MotionValueError::NonFinite(field))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: FrameId = FrameId::from_u128(1);

    fn assert_same_float_bits(actual: f64, expected: f64) {
        assert_eq!(actual.to_bits(), expected.to_bits());
    }

    #[test]
    fn test_planar_pose_preserves_frame_and_si_values() {
        let pose = PlanarPose::new(FRAME, 1.25, -2.5, 0.75).expect("finite in-range pose is valid");

        assert_eq!(pose.frame(), FRAME);
        assert_same_float_bits(pose.x_meters(), 1.25);
        assert_same_float_bits(pose.y_meters(), -2.5);
        assert_same_float_bits(pose.heading_radians(), 0.75);
    }

    #[test]
    fn test_planar_pose_accepts_heading_boundaries() {
        assert!(PlanarPose::new(FRAME, 0.0, 0.0, -PI).is_ok());
        assert!(PlanarPose::new(FRAME, 0.0, 0.0, PI).is_ok());
    }

    #[test]
    fn test_planar_pose_rejects_non_finite_coordinate() {
        assert_eq!(
            PlanarPose::new(FRAME, f64::NAN, 0.0, 0.0),
            Err(MotionValueError::NonFinite(MotionField::XPosition))
        );
    }

    #[test]
    fn test_planar_pose_rejects_heading_outside_canonical_range() {
        assert_eq!(
            PlanarPose::new(FRAME, 0.0, 0.0, PI + 0.01),
            Err(MotionValueError::HeadingOutOfRange)
        );
    }

    #[test]
    fn test_planar_velocity_preserves_frame_and_si_values() {
        let velocity =
            PlanarVelocity::new(FRAME, 1.0, -0.5, 0.25).expect("finite velocity is valid");

        assert_eq!(velocity.frame(), FRAME);
        assert_same_float_bits(velocity.x_meters_per_second(), 1.0);
        assert_same_float_bits(velocity.y_meters_per_second(), -0.5);
        assert_same_float_bits(velocity.yaw_radians_per_second(), 0.25);
    }

    #[test]
    fn test_planar_velocity_rejects_non_finite_component() {
        assert_eq!(
            PlanarVelocity::new(FRAME, 0.0, 0.0, f64::INFINITY),
            Err(MotionValueError::NonFinite(MotionField::YawVelocity))
        );
    }

    #[test]
    fn test_stationary_velocity_is_stationary() {
        assert!(PlanarVelocity::stationary(FRAME).is_stationary());
    }

    #[test]
    fn test_nonzero_velocity_is_not_stationary() {
        let velocity =
            PlanarVelocity::new(FRAME, 0.01, 0.0, 0.0).expect("finite velocity is valid");

        assert!(!velocity.is_stationary());
    }

    #[test]
    fn test_move_to_intent_contains_target_without_device_command() {
        let target = PlanarPose::new(FRAME, 1.0, 2.0, 0.0).expect("finite in-range pose is valid");
        let intent = MotionIntent::MoveTo { target };

        assert_eq!(intent, MotionIntent::MoveTo { target });
    }

    #[test]
    fn world_motion_retains_selection_and_rejects_unsupported_profiles() {
        use crate::{
            ClockDomain, StateSourceId, StateVersion, Timestamp, WorldEntityConfidence,
            WorldEntityId, WorldEntityRecord, WorldSceneRevision,
        };
        let clock = ClockDomain::monotonic(1).expect("non-zero clock");
        let pose = PlanarPose::new(FRAME, 1.0, 2.0, 0.5).expect("finite pose");
        for class in [
            WorldEntityClass::Landmark,
            WorldEntityClass::Human,
            WorldEntityClass::Object,
            WorldEntityClass::Obstacle,
            WorldEntityClass::Unknown,
        ] {
            for boxed in [false, true] {
                let geometry = if boxed {
                    WorldEntityGeometry::planar_box(pose, 0.1, 0.2).expect("finite extents")
                } else {
                    WorldEntityGeometry::point(pose)
                };
                let record = WorldEntityRecord::new(
                    WorldEntityId::from_u128(8),
                    class,
                    geometry,
                    WorldEntityConfidence::new(0.8).expect("valid confidence"),
                    StateVersion::new(3),
                    StateSourceId::from_u128(9),
                    Timestamp::from_nanos(clock, 10),
                    Timestamp::from_nanos(clock, 20),
                )
                .expect("coherent record");
                let selection = WorldEntitySelection::new(record, WorldSceneRevision::new(7));
                let result = WorldMotionIntent::new(selection);
                if class != WorldEntityClass::Landmark {
                    assert_eq!(result, Err(WorldMotionIntentError::UnsupportedClass(class)));
                } else if boxed {
                    assert_eq!(result, Err(WorldMotionIntentError::UnsupportedGeometry));
                } else {
                    let intent = result.expect("supported profile");
                    assert_eq!(intent.selection(), selection);
                    assert_eq!(intent.target(), pose);
                    let minimum = WorldEntityConfidence::new(0.8).expect("confidence");
                    for stage in [
                        WorldMotionCheckStage::Admission,
                        WorldMotionCheckStage::Command {
                            action_id: crate::ActionId::from_u128(12),
                        },
                        WorldMotionCheckStage::Verification,
                    ] {
                        let check = WorldMotionCheck::evaluate(
                            intent,
                            stage,
                            FRAME,
                            minimum,
                            selection.scene_revision(),
                            Some(record),
                            Timestamp::from_nanos(clock, 19),
                        );
                        assert_eq!(check.decision(), WorldMotionCheckDecision::Allowed);
                        assert_eq!(check.stage(), stage);
                        assert_eq!(check.intent(), intent);
                        assert_eq!(check.current_entity(), Some(record));
                        let expired = WorldMotionCheck::evaluate(
                            intent,
                            stage,
                            FRAME,
                            minimum,
                            selection.scene_revision(),
                            Some(record),
                            Timestamp::from_nanos(clock, 20),
                        );
                        assert_eq!(
                            expired.decision(),
                            WorldMotionCheckDecision::Denied(WorldMotionCheckFailure::Expired)
                        );
                    }

                    assert_eq!(
                        intent.selection().record().valid_until(),
                        Timestamp::from_nanos(clock, 20)
                    );
                }
            }
        }
    }

    #[test]
    fn test_velocity_action_contains_policy_candidate() {
        let velocity = PlanarVelocity::stationary(FRAME);
        let action = MotionAction::ApplyVelocity { velocity };

        assert_eq!(action, MotionAction::ApplyVelocity { velocity });
    }
}
