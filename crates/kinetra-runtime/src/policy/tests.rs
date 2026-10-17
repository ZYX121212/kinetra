use std::{f64::consts::PI, time::Duration};

use kinetra_core::{
    ClockDomain, MAX_BOUND_STATE_FIELDS, MotionAction, MotionIntent, PlanarPose, SafetyFinding,
    SafetyReason, SafetyRuleId, StateFieldId, StateFieldLineage, StateSourceId, StateVersion,
    StateViewBinding, StateViewLineage,
};

use super::*;
use crate::{MotionSafetyRuntime, VelocityLimitRule, WorkspaceLimitRule};

const ACTION: ActionId = ActionId::from_u128(1);
const POLICY: PolicyId = PolicyId::from_u128(2);
const SOURCE: StateSourceId = StateSourceId::from_u128(3);
const MAP_FRAME: FrameId = FrameId::from_u128(4);
const BODY_FRAME: FrameId = FrameId::from_u128(5);
const OTHER_FRAME: FrameId = FrameId::from_u128(6);

fn timestamp(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(frame: FrameId, x: f64, y: f64, heading: f64) -> PlanarPose {
    PlanarPose::new(frame, x, y, heading).expect("test pose is valid")
}

fn snapshot(current: PlanarPose) -> StateSnapshot<PlanarPose> {
    StateSnapshot::with_ttl(
        current,
        StateVersion::new(7),
        SOURCE,
        timestamp(100),
        Duration::from_nanos(100),
    )
    .expect("test snapshot validity is coherent")
}

fn linear_config() -> LinearControllerConfig {
    LinearControllerConfig::new(1.0, 1.0, 0.01).expect("test linear config is valid")
}

fn angular_config() -> AngularControllerConfig {
    AngularControllerConfig::new(0.5, 1.0, 0.01).expect("test angular config is valid")
}

fn policy() -> MoveToPolicy {
    MoveToPolicy::new(POLICY, BODY_FRAME, linear_config(), angular_config())
}

fn assert_close(actual: f64, expected: f64) {
    const TOLERANCE: f64 = 1.0e-12;
    assert!((actual - expected).abs() <= TOLERANCE);
}

#[test]
fn test_linear_config_rejects_non_finite_parameter() {
    assert_eq!(
        LinearControllerConfig::new(f64::INFINITY, 1.0, 0.01),
        Err(PolicyConfigError::NonFinite(
            PolicyConfigField::MaximumLinearSpeed
        ))
    );
}

#[test]
fn test_angular_config_rejects_negative_parameter() {
    assert_eq!(
        AngularControllerConfig::new(0.5, -1.0, 0.01),
        Err(PolicyConfigError::Negative(PolicyConfigField::HeadingGain))
    );
}

#[test]
fn test_stop_produces_stop_candidate_even_with_stale_state() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let output = policy()
        .evaluate(ACTION, &snapshot, timestamp(250), MotionIntent::Stop)
        .expect("stop does not require fresh state");

    assert_eq!(output.action(), &MotionAction::Stop);
    assert_eq!(output.action_id(), ACTION);
    assert_eq!(output.policy_id(), POLICY);
    assert_eq!(output.state_source(), SOURCE);
    assert_eq!(output.state_version(), StateVersion::new(7));
}

#[test]
fn test_policy_output_carries_exact_state_view_lineage() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let produced_at = timestamp(150);
    let lineage = StateViewLineage::new(
        produced_at,
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            snapshot.source(),
            snapshot.version(),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );
    let output = policy()
        .evaluate_with_lineage(ACTION, &snapshot, produced_at, MotionIntent::Stop, lineage)
        .expect("matching state lineage is accepted");

    assert_eq!(output.state_lineage(), Some(lineage));
}

#[test]
fn test_policy_rejects_substituted_state_view_lineage() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let lineage = StateViewLineage::new(
        timestamp(150),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            snapshot.source(),
            StateVersion::new(8),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );

    assert_eq!(
        policy().evaluate_with_lineage(
            ACTION,
            &snapshot,
            timestamp(150),
            MotionIntent::Stop,
            lineage,
        ),
        Err(MoveToPolicyError::StateLineageMismatch)
    );
}

#[test]
fn test_policy_output_carries_bounded_heterogeneous_state_context() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let produced_at = timestamp(150);
    let fields = std::array::from_fn(|index| {
        let version = if index == 0 {
            snapshot.version()
        } else {
            StateVersion::new(index as u64)
        };
        let field_id = if index == 0 {
            StateFieldId::from_u128(90)
        } else {
            StateFieldId::from_u128(index as u128 + 100)
        };
        StateFieldLineage::new(
            field_id,
            snapshot.source(),
            version,
            snapshot.observed_at(),
            snapshot.valid_until(),
        )
    });
    let binding = StateViewBinding::new(StateViewLineage::new(produced_at, fields))
        .expect("all heterogeneous context fields are fresh");
    let output = policy()
        .evaluate_with_state_context(
            ACTION,
            &snapshot,
            produced_at,
            MotionIntent::Stop,
            binding.lineage(),
        )
        .expect("policy accepts the matching heterogeneous context");

    assert_eq!(output.state_context(), Some(binding));
    assert_eq!(
        output
            .state_context()
            .map(|value| value.lineage().fields().len()),
        Some(MAX_BOUND_STATE_FIELDS)
    );
}

#[test]
fn test_move_to_rejects_stale_state() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let target = pose(MAP_FRAME, 1.0, 0.0, 0.0);
    let result = policy().evaluate(
        ACTION,
        &snapshot,
        timestamp(200),
        MotionIntent::MoveTo { target },
    );

    assert!(matches!(
        result,
        Err(MoveToPolicyError::StateFreshness(
            StateFreshnessError::Stale { .. }
        ))
    ));
}

#[test]
fn test_move_to_rejects_mismatched_target_frame() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let target = pose(OTHER_FRAME, 1.0, 0.0, 0.0);
    let result = policy().evaluate(
        ACTION,
        &snapshot,
        timestamp(150),
        MotionIntent::MoveTo { target },
    );

    assert_eq!(
        result,
        Err(MoveToPolicyError::FrameMismatch {
            state_frame: MAP_FRAME,
            target_frame: OTHER_FRAME,
        })
    );
}

#[test]
fn test_move_to_returns_stop_when_pose_is_within_tolerances() {
    let current = pose(MAP_FRAME, 1.0, 2.0, 0.25);
    let snapshot = snapshot(current);
    let output = policy()
        .evaluate(
            ACTION,
            &snapshot,
            timestamp(150),
            MotionIntent::MoveTo { target: current },
        )
        .expect("fresh matching pose is valid");

    assert_eq!(output.action(), &MotionAction::Stop);
}

#[test]
fn test_move_to_produces_limited_forward_body_velocity() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let target = pose(MAP_FRAME, 2.0, 0.0, 0.0);
    let output = policy()
        .evaluate(
            ACTION,
            &snapshot,
            timestamp(150),
            MotionIntent::MoveTo { target },
        )
        .expect("fresh matching pose is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("distant target must produce a velocity candidate");
    };

    assert_eq!(velocity.frame(), BODY_FRAME);
    assert_close(velocity.x_meters_per_second(), 1.0);
    assert_close(velocity.y_meters_per_second(), 0.0);
    assert_close(velocity.yaw_radians_per_second(), 0.0);
}

#[test]
fn test_move_to_rotates_world_error_into_body_frame() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, PI / 2.0));
    let target = pose(MAP_FRAME, 0.0, 2.0, PI / 2.0);
    let output = policy()
        .evaluate(
            ACTION,
            &snapshot,
            timestamp(150),
            MotionIntent::MoveTo { target },
        )
        .expect("fresh matching pose is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("distant target must produce a velocity candidate");
    };

    assert_close(velocity.x_meters_per_second(), 1.0);
    assert_close(velocity.y_meters_per_second(), 0.0);
}

#[test]
fn test_move_to_uses_shortest_heading_path_across_pi_boundary() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 3.1));
    let target = pose(MAP_FRAME, 0.0, 0.0, -3.1);
    let output = policy()
        .evaluate(
            ACTION,
            &snapshot,
            timestamp(150),
            MotionIntent::MoveTo { target },
        )
        .expect("fresh matching pose is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("heading error outside tolerance must produce a velocity candidate");
    };

    assert!(velocity.yaw_radians_per_second() > 0.0);
    assert_close(velocity.yaw_radians_per_second(), 2.0 * PI - 6.2);
}

#[test]
fn test_differential_drive_policy_turns_toward_a_lateral_goal_without_sideslip() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let target = pose(MAP_FRAME, 0.0, 2.0, 0.0);
    let output =
        MoveToPolicy::new_differential_drive(POLICY, BODY_FRAME, linear_config(), angular_config())
            .evaluate(
                ACTION,
                &snapshot,
                timestamp(150),
                MotionIntent::MoveTo { target },
            )
            .expect("fresh differential-drive target is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("distant target must produce a velocity candidate");
    };

    assert_close(velocity.x_meters_per_second(), 0.0);
    assert_close(velocity.y_meters_per_second(), 0.0);
    assert_close(velocity.yaw_radians_per_second(), 0.5);
}

#[test]
fn test_differential_drive_policy_drives_forward_when_aligned_to_goal() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, PI / 4.0));
    let target = pose(MAP_FRAME, 2.0, 2.0, PI / 4.0);
    let output =
        MoveToPolicy::new_differential_drive(POLICY, BODY_FRAME, linear_config(), angular_config())
            .evaluate(
                ACTION,
                &snapshot,
                timestamp(150),
                MotionIntent::MoveTo { target },
            )
            .expect("aligned differential-drive target is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("distant target must produce a velocity candidate");
    };

    assert_close(velocity.x_meters_per_second(), 1.0);
    assert_close(velocity.y_meters_per_second(), 0.0);
    assert_close(velocity.yaw_radians_per_second(), 0.0);
}

#[test]
fn test_differential_drive_policy_settles_heading_after_reaching_position() {
    let snapshot = snapshot(pose(MAP_FRAME, 1.0, 2.0, 0.0));
    let target = pose(MAP_FRAME, 1.0, 2.0, 0.25);
    let output =
        MoveToPolicy::new_differential_drive(POLICY, BODY_FRAME, linear_config(), angular_config())
            .evaluate(
                ACTION,
                &snapshot,
                timestamp(150),
                MotionIntent::MoveTo { target },
            )
            .expect("heading settlement target is valid");
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("heading error must produce a velocity candidate");
    };

    assert_close(velocity.x_meters_per_second(), 0.0);
    assert_close(velocity.y_meters_per_second(), 0.0);
    assert_close(velocity.yaw_radians_per_second(), 0.25);
}

#[test]
fn test_full_path_runs_intent_policy_and_command_safety_in_order() {
    let snapshot = snapshot(pose(MAP_FRAME, 0.0, 0.0, 0.0));
    let workspace =
        WorkspaceLimitRule::new(SafetyRuleId::from_u128(10), MAP_FRAME, -5.0, 5.0, -5.0, 5.0)
            .expect("test workspace is valid");
    let velocity =
        VelocityLimitRule::new(SafetyRuleId::from_u128(11), BODY_FRAME, 0.25, 0.25, 0.25)
            .expect("test velocity limit is valid");
    let safety = MotionSafetyRuntime::new(SafetyRuleId::from_u128(12), workspace, velocity);
    let target = pose(MAP_FRAME, 2.0, 0.0, 0.0);
    let intent_decision =
        safety.evaluate_intent(&snapshot, timestamp(140), MotionIntent::MoveTo { target });
    let approved_intent = *intent_decision
        .permitted_intent()
        .expect("safe intent must proceed to policy");
    let output = policy()
        .evaluate(ACTION, &snapshot, timestamp(150), approved_intent)
        .expect("fresh approved intent must produce a candidate");
    let command_decision = safety.evaluate_command(&snapshot, timestamp(160), *output.action());

    assert!(command_decision.is_permitted());
    assert_eq!(
        command_decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::VelocityLimit)
    );
    let Some(MotionAction::ApplyVelocity { velocity }) = command_decision.permitted_action() else {
        panic!("clamped command must remain dispatchable");
    };
    assert_close(velocity.x_meters_per_second(), 0.25);
}
