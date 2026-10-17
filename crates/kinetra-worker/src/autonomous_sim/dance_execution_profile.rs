//! Fixed local simulation configuration, shared by execution and decision metadata.
//! No model chooses these values and this description grants no execution authority.
use super::{OwnerError, build};
use kinetra_core::{FrameId, PolicyId};
use kinetra_runtime::{AngularControllerConfig, LinearControllerConfig, MoveToPolicy};
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) const STEP: Duration = Duration::from_millis(10);
pub(crate) const RADIUS_MM: u16 = 250;
pub(crate) const LINEAR_MM_PER_SECOND: u16 = 250;
pub(crate) const ANGULAR_MILLIRADIANS_PER_SECOND: u16 = 250;
const GAIN_PER_SECOND: f64 = 4.0;
const POSITION_TOLERANCE_MM: u16 = 5;
const HEADING_TOLERANCE_MILLIRADIANS: u16 = 5;

#[derive(Clone, Copy)]
pub(crate) struct ExecutionProfile;
impl ExecutionProfile {
    pub(crate) fn policy(id: PolicyId, frame: FrameId) -> Result<MoveToPolicy, OwnerError> {
        Ok(MoveToPolicy::new(
            id,
            frame,
            build(
                "trial linear policy",
                LinearControllerConfig::new(
                    f64::from(LINEAR_MM_PER_SECOND) / 1000.0,
                    GAIN_PER_SECOND,
                    f64::from(POSITION_TOLERANCE_MM) / 1000.0,
                ),
            )?,
            build(
                "trial angular policy",
                AngularControllerConfig::new(
                    f64::from(ANGULAR_MILLIRADIANS_PER_SECOND) / 1000.0,
                    GAIN_PER_SECOND,
                    f64::from(HEADING_TOLERANCE_MILLIRADIANS) / 1000.0,
                ),
            )?,
        ))
    }
    pub(crate) fn description() -> Value {
        json!({"profile":"planar-move-to-execution-v1","configuration_revision":1,
            "scope":"original local simulation task","policy":"MoveToPolicy","kinematics":"holonomic",
            "step_nanos":STEP.as_nanos(),"radius_mm":RADIUS_MM,
            "linear_mm_per_second":LINEAR_MM_PER_SECOND,
            "angular_milliradians_per_second":ANGULAR_MILLIRADIANS_PER_SECOND,
            "position_gain_per_second":GAIN_PER_SECOND,"heading_gain_per_second":GAIN_PER_SECOND,
            "position_tolerance_mm":POSITION_TOLERANCE_MM,
            "heading_tolerance_milliradians":HEADING_TOLERANCE_MILLIRADIANS,
            "linear_rule":"min(maximum_linear_speed, position_gain * distance_error)",
            "angular_rule":"clamp(heading_gain * shortest_heading_error, -maximum_yaw_speed, maximum_yaw_speed)",
            "stop_rule":"both position and heading must be within policy tolerances before the policy emits Stop",
            "timing_rule":"speed-limit transit bounds are necessary only; reserve convergence and Stop/verification steps before arrive_ms, excluding previous hold time",
            "trial_required":true,"formal_execution_requires_passed_trial":true,
            "execution_authority":false,"current_observation":false,
            "fresh_state_required":true,"producer_authenticated":false})
    }
}
