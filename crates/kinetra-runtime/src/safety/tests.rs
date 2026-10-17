use std::time::Duration;

use kinetra_core::{
    ClockDomain, MotionAction, MotionIntent, PlanarPose, PlanarVelocity, SafetyFinding,
    SafetyReason, SafetyRuleId, StateSnapshot, StateSourceId, StateVersion, Timestamp,
};

use super::*;

const BODY_FRAME: FrameId = FrameId::from_u128(1);
const MAP_FRAME: FrameId = FrameId::from_u128(2);
const OTHER_FRAME: FrameId = FrameId::from_u128(3);
const FRESHNESS_RULE: SafetyRuleId = SafetyRuleId::from_u128(10);
const WORKSPACE_RULE: SafetyRuleId = SafetyRuleId::from_u128(11);
const VELOCITY_RULE: SafetyRuleId = SafetyRuleId::from_u128(12);
const SOURCE: StateSourceId = StateSourceId::from_u128(20);

fn timestamp(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn snapshot() -> StateSnapshot<()> {
    StateSnapshot::with_ttl(
        (),
        StateVersion::new(4),
        SOURCE,
        timestamp(100),
        Duration::from_nanos(100),
    )
    .expect("test snapshot validity is coherent")
}

fn evaluation() -> SafetyEvaluation {
    SafetyEvaluation::new(timestamp(150), SOURCE, StateVersion::new(4))
}

fn workspace_rule() -> WorkspaceLimitRule {
    WorkspaceLimitRule::new(WORKSPACE_RULE, MAP_FRAME, -2.0, 2.0, -1.0, 1.0)
        .expect("test workspace bounds are valid")
}

fn velocity_rule() -> VelocityLimitRule {
    VelocityLimitRule::new(VELOCITY_RULE, BODY_FRAME, 1.0, 0.5, 0.25)
        .expect("test velocity bounds are valid")
}

fn runtime() -> MotionSafetyRuntime {
    MotionSafetyRuntime::new(FRESHNESS_RULE, workspace_rule(), velocity_rule())
}

fn assert_same_float_bits(actual: f64, expected: f64) {
    assert_eq!(actual.to_bits(), expected.to_bits());
}

#[test]
fn test_workspace_rule_rejects_non_finite_configuration() {
    assert_eq!(
        WorkspaceLimitRule::new(WORKSPACE_RULE, MAP_FRAME, f64::NAN, 2.0, -1.0, 1.0),
        Err(SafetyRuleConfigError::NonFinite(
            SafetyRuleConfigField::MinimumX
        ))
    );
}

#[test]
fn test_workspace_rule_rejects_reversed_range() {
    assert_eq!(
        WorkspaceLimitRule::new(WORKSPACE_RULE, MAP_FRAME, 2.0, -2.0, -1.0, 1.0),
        Err(SafetyRuleConfigError::InvalidRange {
            minimum: SafetyRuleConfigField::MinimumX,
            maximum: SafetyRuleConfigField::MaximumX,
        })
    );
}

#[test]
fn test_workspace_rule_allows_target_inside_bounds() {
    let target = PlanarPose::new(MAP_FRAME, 1.0, 0.5, 0.0).expect("test target is valid");
    let intent = MotionIntent::MoveTo { target };
    let decision = workspace_rule().evaluate(evaluation(), intent);

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_intent(), Some(&intent));
    assert_eq!(decision.finding(), None);
}

#[test]
fn test_workspace_rule_clamps_target_outside_bounds() {
    let target = PlanarPose::new(MAP_FRAME, 4.0, -3.0, 0.5).expect("test target is valid");
    let decision = workspace_rule().evaluate(evaluation(), MotionIntent::MoveTo { target });

    let Some(MotionIntent::MoveTo { target }) = decision.permitted_intent() else {
        panic!("clamped workspace target must remain permitted");
    };
    assert_same_float_bits(target.x_meters(), 2.0);
    assert_same_float_bits(target.y_meters(), -1.0);
    assert_same_float_bits(target.heading_radians(), 0.5);
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::WorkspaceLimit)
    );
}

#[test]
fn test_workspace_rule_rejects_wrong_frame() {
    let target = PlanarPose::new(OTHER_FRAME, 0.0, 0.0, 0.0).expect("test target is valid");
    let decision = workspace_rule().evaluate(evaluation(), MotionIntent::MoveTo { target });

    assert!(!decision.is_permitted());
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::FrameMismatch)
    );
}

#[test]
fn test_velocity_rule_rejects_negative_configuration() {
    assert_eq!(
        VelocityLimitRule::new(VELOCITY_RULE, BODY_FRAME, -1.0, 0.5, 0.25),
        Err(SafetyRuleConfigError::NegativeLimit(
            SafetyRuleConfigField::MaximumXVelocity
        ))
    );
}

#[test]
fn test_velocity_rule_allows_action_inside_limits() {
    let velocity =
        PlanarVelocity::new(BODY_FRAME, 0.5, -0.25, 0.1).expect("test velocity is valid");
    let action = MotionAction::ApplyVelocity { velocity };
    let decision = velocity_rule().evaluate(evaluation(), action);

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_action(), Some(&action));
    assert_eq!(decision.finding(), None);
}

#[test]
fn test_velocity_rule_clamps_all_exceeded_components() {
    let velocity = PlanarVelocity::new(BODY_FRAME, 2.0, -1.0, 0.5).expect("test velocity is valid");
    let decision = velocity_rule().evaluate(evaluation(), MotionAction::ApplyVelocity { velocity });

    let Some(MotionAction::ApplyVelocity { velocity }) = decision.permitted_action() else {
        panic!("clamped velocity must remain permitted");
    };
    assert_same_float_bits(velocity.x_meters_per_second(), 1.0);
    assert_same_float_bits(velocity.y_meters_per_second(), -0.5);
    assert_same_float_bits(velocity.yaw_radians_per_second(), 0.25);
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::VelocityLimit)
    );
}

#[test]
fn test_velocity_rule_rejects_wrong_frame() {
    let velocity = PlanarVelocity::new(OTHER_FRAME, 0.1, 0.0, 0.0).expect("test velocity is valid");
    let decision = velocity_rule().evaluate(evaluation(), MotionAction::ApplyVelocity { velocity });

    assert!(!decision.is_permitted());
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::FrameMismatch)
    );
}

#[test]
fn test_runtime_rejects_non_stop_intent_when_state_is_stale() {
    let target = PlanarPose::new(MAP_FRAME, 0.0, 0.0, 0.0).expect("test target is valid");
    let decision =
        runtime().evaluate_intent(&snapshot(), timestamp(200), MotionIntent::MoveTo { target });

    assert!(!decision.is_permitted());
    let finding = decision.finding().expect("stale rejection has evidence");
    assert_eq!(finding.rule_id(), FRESHNESS_RULE);
    assert_eq!(finding.reason(), SafetyReason::StaleState);
}

#[test]
fn test_runtime_routes_fresh_intent_through_workspace_rule() {
    let target = PlanarPose::new(MAP_FRAME, 4.0, 0.0, 0.0).expect("test target is valid");
    let decision =
        runtime().evaluate_intent(&snapshot(), timestamp(150), MotionIntent::MoveTo { target });

    assert!(decision.is_permitted());
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::WorkspaceLimit)
    );
}

#[test]
fn test_runtime_interrupts_non_stop_action_when_state_is_stale() {
    let velocity = PlanarVelocity::stationary(BODY_FRAME);
    let decision = runtime().evaluate_command(
        &snapshot(),
        timestamp(200),
        MotionAction::ApplyVelocity { velocity },
    );

    assert!(matches!(decision, CommandSafetyDecision::Interrupt { .. }));
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::StaleState)
    );
}

#[test]
fn test_runtime_routes_fresh_action_through_velocity_rule() {
    let velocity = PlanarVelocity::new(BODY_FRAME, 2.0, 0.0, 0.0).expect("test velocity is valid");
    let decision = runtime().evaluate_command(
        &snapshot(),
        timestamp(150),
        MotionAction::ApplyVelocity { velocity },
    );

    assert!(decision.is_permitted());
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::VelocityLimit)
    );
}

#[test]
fn test_runtime_allows_stop_intent_when_state_is_stale() {
    let decision = runtime().evaluate_intent(&snapshot(), timestamp(250), MotionIntent::Stop);

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_intent(), Some(&MotionIntent::Stop));
}

#[test]
fn test_runtime_allows_stop_action_when_state_is_stale() {
    let decision = runtime().evaluate_command(&snapshot(), timestamp(250), MotionAction::Stop);

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_action(), Some(&MotionAction::Stop));
}

#[test]
fn test_runtime_rejects_incomparable_state_time() {
    let target = PlanarPose::new(MAP_FRAME, 0.0, 0.0, 0.0).expect("test target is valid");
    let simulation_time = Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        150,
    );
    let decision = runtime().evaluate_intent(
        &snapshot(),
        simulation_time,
        MotionIntent::MoveTo { target },
    );

    assert!(!decision.is_permitted());
    assert_eq!(
        decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::InvalidStateTime)
    );
}
