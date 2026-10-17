//! Pure body adaptation of timed candidates. This module never dispatches devices.
use kinetra_core::{
    DanceCandidate, DeviceId, DeviceObservation, FrameId, MotionIntent, MotionObservation,
    PlanarPose, StateFreshnessError, StateSnapshot, StateVersion, TaskContractError, TaskIdentity,
    TimeError, Timestamp,
};
use std::{
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

/// Independently configured planar capability bounds, not a model-selected policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarDanceBody {
    device: DeviceId,
    version: StateVersion,
    local_frame: FrameId,
    radius_meters: f64,
    linear_meters_per_second: f64,
    angular_radians_per_second: f64,
}
impl PlanarDanceBody {
    /// Creates finite positive limits under a nonzero device/frame/version.
    ///
    /// # Errors
    /// Rejects invalid identities, nonpositive/nonfinite limits and a radius over
    /// five meters. These bounds do not replace workspace or command safety.
    pub fn new(
        device: DeviceId,
        version: StateVersion,
        local_frame: FrameId,
        radius_meters: f64,
        linear_meters_per_second: f64,
        angular_radians_per_second: f64,
    ) -> Result<Self, DanceCompileError> {
        if device.as_u128() == 0
            || version.get() == 0
            || local_frame.as_u128() == 0
            || !radius_meters.is_finite()
            || !(0.0..=5.0).contains(&radius_meters)
            || radius_meters == 0.0
            || !linear_meters_per_second.is_finite()
            || linear_meters_per_second <= 0.0
            || !angular_radians_per_second.is_finite()
            || angular_radians_per_second <= 0.0
        {
            return Err(DanceCompileError::InvalidBody);
        }
        Ok(Self {
            device,
            version,
            local_frame,
            radius_meters,
            linear_meters_per_second,
            angular_radians_per_second,
        })
    }
    /// Converts one bounded proposal using fresh, stationary, same-device feedback.
    ///
    /// # Errors
    /// Rejects owner/body mismatch, stale or incoherent origin, a nonlive task,
    /// out-of-radius targets, impossible speed lower bounds and schedule expiry.
    /// Passing is not a successful trial, executable skill or physical receipt.
    #[allow(clippy::too_many_lines)]
    pub fn compile(
        self,
        candidate: &DanceCandidate,
        task: TaskIdentity,
        origin: &StateSnapshot<MotionObservation>,
        at: Timestamp,
    ) -> Result<CompiledDance, DanceCompileError> {
        let scope = candidate.scope();
        if scope.task() != task
            || scope.device() != self.device
            || scope.body_version() != self.version
            || origin.state().device_id() != self.device
            || origin.source().as_u128() == 0
            || origin.version().get() == 0
            || origin.state().pose().frame().as_u128() == 0
            || origin.state().velocity().frame() != self.local_frame
        {
            return Err(DanceCompileError::ScopeMismatch);
        }
        task.require_live_at(at).map_err(DanceCompileError::Task)?;
        at.checked_duration_since(scope.created_at())
            .map_err(DanceCompileError::Time)?;
        origin
            .require_fresh_at(at)
            .map_err(DanceCompileError::Freshness)?;
        if origin.observed_at() != origin.state().observed_at() {
            return Err(DanceCompileError::ScopeMismatch);
        }
        if !origin.state().velocity().is_stationary() {
            return Err(DanceCompileError::MovingOrigin);
        }
        let end = at
            .checked_add(candidate.duration())
            .map_err(DanceCompileError::Time)?;
        task.require_live_at(end).map_err(DanceCompileError::Task)?;
        let anchor = origin.state().pose();
        let (sin, cos) = anchor.heading_radians().sin_cos();
        let mut previous_x = 0.0;
        let mut previous_y = 0.0;
        let mut previous_heading = 0.0;
        let mut previous_end = std::time::Duration::ZERO;
        let mut cues = Vec::with_capacity(candidate.cues().len());
        for (index, cue) in candidate.cues().iter().copied().enumerate() {
            let offset = cue.offset();
            if offset.frame() != self.local_frame {
                return Err(DanceCompileError::ScopeMismatch);
            }
            if offset.x_meters().hypot(offset.y_meters()) > self.radius_meters {
                return Err(DanceCompileError::OutsideBodyRange(index));
            }
            let seconds = cue
                .arrive_by()
                .checked_sub(previous_end)
                .filter(|duration| !duration.is_zero())
                .ok_or(DanceCompileError::ImpossibleTiming(index))?
                .as_secs_f64();
            let distance = (offset.x_meters() - previous_x).hypot(offset.y_meters() - previous_y);
            let turn = normalize_heading(offset.heading_radians() - previous_heading).abs();
            // A necessary kinematic bound only: acceleration, tracking, dynamics,
            // obstacles and required stopping must still pass an actual trial.
            if distance / seconds > self.linear_meters_per_second
                || turn / seconds > self.angular_radians_per_second
            {
                return Err(DanceCompileError::ImpossibleTiming(index));
            }
            let target = PlanarPose::new(
                anchor.frame(),
                anchor.x_meters() + cos * offset.x_meters() - sin * offset.y_meters(),
                anchor.y_meters() + sin * offset.x_meters() + cos * offset.y_meters(),
                normalize_heading(anchor.heading_radians() + offset.heading_radians()),
            )
            .map_err(DanceCompileError::Motion)?;
            cues.push(CompiledDanceCue {
                intent: MotionIntent::MoveTo { target },
                arrive_by: at
                    .checked_add(cue.arrive_by())
                    .map_err(DanceCompileError::Time)?,
                release_at: at
                    .checked_add(cue.end_at())
                    .map_err(DanceCompileError::Time)?,
            });
            previous_x = offset.x_meters();
            previous_y = offset.y_meters();
            previous_heading = offset.heading_radians();
            previous_end = cue.end_at();
        }
        Ok(CompiledDance {
            candidate: candidate.clone(),
            origin: origin.clone(),
            compiled_at: at,
            cues: cues.into_boxed_slice(),
        })
    }
}
fn normalize_heading(radians: f64) -> f64 {
    (radians + PI).rem_euclid(TAU) - PI
}

/// One adapted typed intent with its original timing still attached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledDanceCue {
    intent: MotionIntent,
    arrive_by: Timestamp,
    release_at: Timestamp,
}
impl CompiledDanceCue {
    /// Returns a proposal for ordinary trusted admission, never a motor command.
    #[must_use]
    pub const fn intent(self) -> MotionIntent {
        self.intent
    }
    /// Returns the absolute proposed arrival deadline.
    #[must_use]
    pub const fn arrive_by(self) -> Timestamp {
        self.arrive_by
    }
    /// Returns the earliest next-segment start after this stationary hold.
    #[must_use]
    pub const fn release_at(self) -> Timestamp {
        self.release_at
    }
}
/// Prepared proposal preserving reference, body version and exact original origin.
///
/// No public constructor, approval, execution permit or success claim is exposed.
/// A task owner must revalidate before trial/execution and independently schedule
/// holds; passing these static bounds does not prove the declared timing achievable.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledDance {
    candidate: DanceCandidate,
    origin: StateSnapshot<MotionObservation>,
    compiled_at: Timestamp,
    cues: Box<[CompiledDanceCue]>,
}
impl CompiledDance {
    /// Borrows the immutable reference-linked candidate.
    #[must_use]
    pub const fn candidate(&self) -> &DanceCandidate {
        &self.candidate
    }
    /// Borrows original feedback lineage; its validity is never renewed here.
    #[must_use]
    pub const fn origin(&self) -> &StateSnapshot<MotionObservation> {
        &self.origin
    }
    /// Returns the original adaptation instant and clock.
    #[must_use]
    pub const fn compiled_at(&self) -> Timestamp {
        self.compiled_at
    }
    /// Borrows all bounded typed targets and timing.
    #[must_use]
    pub fn cues(&self) -> &[CompiledDanceCue] {
        &self.cues
    }
}
/// Rejection before adaptation yields any proposal for a physical execution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DanceCompileError {
    /// Body limits or identity are invalid.
    InvalidBody,
    /// Full task/body/frame/origin provenance does not match.
    ScopeMismatch,
    /// Initial feedback is not stationary.
    MovingOrigin,
    /// Indexed target exceeds independently configured local radius.
    OutsideBodyRange(usize),
    /// Indexed segment requires at least one speed above the body limit.
    ImpossibleTiming(usize),
    /// Original task deadline or owner declaration failed.
    Task(TaskContractError),
    /// Original feedback expired or has an invalid clock/time.
    Freshness(StateFreshnessError),
    /// Original timestamps cannot be compared or added.
    Time(TimeError),
    /// Transformed coordinates are nonfinite or invalid.
    Motion(kinetra_core::MotionValueError),
}
impl fmt::Display for DanceCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "dance adaptation rejected: {self:?}")
    }
}
impl Error for DanceCompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(e) => Some(e),
            Self::Freshness(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Motion(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
