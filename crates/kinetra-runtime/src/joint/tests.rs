use super::*;
use kinetra_core::{
    ActionId, DeviceDispatchAck, ExecutionId, IntentId, VerificationConclusion,
    VerificationEvidence,
};

fn verifier() -> JointVerifier {
    JointVerifier::new(
        DEVICE,
        limits(),
        JointAngle::new(0.01).expect("tolerance"),
        JointVelocity::new(0.01).expect("tolerance"),
    )
    .expect("verifier")
}

#[test]
fn verifier_rejects_foreign_observation_and_overflowing_position_error() {
    let other = JointState::new(
        JointObservation::new(
            DeviceId::from_u128(99),
            time(10),
            JointAngle::ZERO,
            JointVelocity::ZERO,
            JointCurrent::ZERO,
        ),
        StateSourceId::from_u128(10),
        StateVersion::new(1),
        time(20),
    )
    .expect("foreign state");
    assert_eq!(
        verifier().verify(
            JointVerificationGoal::Stopped,
            ack(DEVICE, time(10)),
            other,
            time(10)
        ),
        Err(JointVerificationError::DeviceMismatch)
    );
    let huge = JointLimits::new(
        JointAngle::new(-f64::MAX).expect("min"),
        JointAngle::new(f64::MAX).expect("max"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    let verifier =
        JointVerifier::new(DEVICE, huge, JointAngle::ZERO, JointVelocity::ZERO).expect("verifier");
    assert_eq!(
        verifier.verify(
            JointVerificationGoal::Arrive(JointAngle::new(f64::MAX).expect("target")),
            ack(DEVICE, time(10)),
            state(-f64::MAX, 0.0, 0.0),
            time(10)
        ),
        Err(JointVerificationError::InvalidArithmetic)
    );
}

fn ack(device: DeviceId, at: Timestamp) -> DeviceDispatchAck {
    DeviceDispatchAck::new(
        device,
        ExecutionId::from_u128(1),
        IntentId::from_u128(2),
        ActionId::from_u128(3),
        at,
        at,
    )
    .expect("ack")
}

#[test]
fn arrival_requires_fresh_stationary_measurement_not_position_alone() {
    let goal = JointVerificationGoal::Arrive(JointAngle::ZERO);
    for speed in [-0.02, 0.02] {
        let proof = verifier()
            .verify(goal, ack(DEVICE, time(9)), state(0.0, speed, 0.0), time(10))
            .expect("coherent");
        assert_eq!(proof.conclusion(), VerificationConclusion::OutcomeMismatch);
        assert_eq!(proof.mismatch(), Some(JointVerificationMismatch::Moving));
    }
    let feedback = state(0.0, -0.01, -0.5);
    let proof = verifier()
        .verify(goal, ack(DEVICE, time(10)), feedback, time(10))
        .expect("proof");
    assert_eq!(proof.conclusion(), VerificationConclusion::Verified);
    assert_eq!(proof.state(), feedback);
    assert_eq!(proof.configuration(), verifier());
    assert_eq!(proof.configuration().device_id(), DEVICE);
    assert_eq!(proof.configuration().limits(), limits());
    assert_eq!(
        proof.configuration().position_tolerance(),
        JointAngle::new(0.01).expect("tolerance")
    );
    assert_eq!(
        proof.configuration().stationary_tolerance(),
        JointVelocity::new(0.01).expect("tolerance")
    );
    assert_eq!(proof.goal(), goal);
    assert_eq!(proof.verified_at(), time(10));
}

#[test]
fn stop_has_no_target_but_retains_position_and_current_health_requirements() {
    for (feedback, mismatch) in [
        (state(0.5, 0.0, 0.0), None),
        (
            state(1.01, 0.0, 0.0),
            Some(JointVerificationMismatch::PositionEnvelope),
        ),
        (
            state(-1.01, 0.0, 0.0),
            Some(JointVerificationMismatch::PositionEnvelope),
        ),
        (
            state(0.0, 0.0, -0.51),
            Some(JointVerificationMismatch::CurrentEnvelope),
        ),
        (
            state(0.0, 0.0, 0.51),
            Some(JointVerificationMismatch::CurrentEnvelope),
        ),
    ] {
        let proof = verifier()
            .verify(
                JointVerificationGoal::Stopped,
                ack(DEVICE, time(10)),
                feedback,
                time(10),
            )
            .expect("coherent");
        assert_eq!(proof.mismatch(), mismatch);
    }
    let proof = verifier()
        .verify(
            JointVerificationGoal::Arrive(JointAngle::ZERO),
            ack(DEVICE, time(10)),
            state(0.02, 0.0, 0.0),
            time(10),
        )
        .expect("coherent");
    assert_eq!(proof.mismatch(), Some(JointVerificationMismatch::Target));
}

#[test]
fn verification_rejects_stale_pre_ack_future_and_foreign_clock_evidence() {
    let feedback = state(0.0, 0.0, 0.0);
    let goal = JointVerificationGoal::Stopped;
    assert_eq!(
        verifier().verify(goal, ack(DEVICE, time(10)), feedback, time(1000)),
        Err(JointVerificationError::StaleState)
    );
    assert!(matches!(
        verifier().verify(goal, ack(DEVICE, time(11)), feedback, time(11)),
        Err(JointVerificationError::ObservationTime(_))
    ));
    assert!(matches!(
        verifier().verify(goal, ack(DEVICE, time(9)), feedback, time(9)),
        Err(JointVerificationError::VerificationTime(_))
    ));
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 10_000_000);
    assert!(matches!(
        verifier().verify(goal, ack(DEVICE, foreign), feedback, time(10)),
        Err(JointVerificationError::ObservationTime(_))
    ));
    assert!(matches!(
        verifier().verify(goal, ack(DEVICE, time(9)), feedback, foreign),
        Err(JointVerificationError::VerificationTime(_))
    ));
    assert_eq!(
        verifier().verify(
            goal,
            ack(DeviceId::from_u128(99), time(10)),
            feedback,
            time(10)
        ),
        Err(JointVerificationError::DeviceMismatch)
    );
}

#[test]
fn verification_configuration_and_targets_cannot_weaken_commissioned_bounds() {
    assert_eq!(
        JointVerifier::new(
            DEVICE,
            limits(),
            JointAngle::new(-0.1).expect("value"),
            JointVelocity::ZERO
        ),
        Err(JointVerificationConfigError::NegativePositionTolerance)
    );
    for speed in [-0.1, 1.01] {
        assert_eq!(
            JointVerifier::new(
                DEVICE,
                limits(),
                JointAngle::ZERO,
                JointVelocity::new(speed).expect("value")
            ),
            Err(JointVerificationConfigError::InvalidStationaryTolerance)
        );
    }
    assert!(JointVerifier::new(DEVICE, limits(), JointAngle::ZERO, JointVelocity::ZERO).is_ok());
    assert_eq!(
        verifier().verify(
            JointVerificationGoal::Arrive(JointAngle::new(1.01).expect("target")),
            ack(DEVICE, time(10)),
            state(1.0, 0.0, 0.0),
            time(10)
        ),
        Err(JointVerificationError::TargetOutsideEnvelope)
    );
}
use kinetra_core::{
    ClockDomain, JointAngle, JointCurrent, JointObservation, StateSourceId, StateVersion,
};

const DEVICE: DeviceId = DeviceId::from_u128(8);

fn time(millis: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock"),
        millis * 1_000_000,
    )
}

fn limits() -> JointLimits {
    JointLimits::new(
        JointAngle::new(-1.0).expect("angle"),
        JointAngle::new(1.0).expect("angle"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(0.5).expect("current"),
    )
    .expect("limits")
}

fn runtime() -> JointSafetyRuntime {
    JointSafetyRuntime::new(
        DEVICE,
        limits(),
        Duration::from_millis(100),
        SafetyRuleId::from_u128(9),
    )
    .expect("config")
}

fn state(position: f64, velocity: f64, current: f64) -> JointState {
    JointState::new(
        JointObservation::new(
            DEVICE,
            time(10),
            JointAngle::new(position).expect("angle"),
            JointVelocity::new(velocity).expect("velocity"),
            JointCurrent::new(current).expect("current"),
        ),
        StateSourceId::from_u128(10),
        StateVersion::new(42),
        time(1000),
    )
    .expect("state")
}

fn intent(target: f64) -> JointIntent {
    JointIntent::MoveTo(JointAngle::new(target).expect("target"))
}

fn action(velocity: f64) -> JointAction {
    JointAction::Velocity(JointVelocity::new(velocity).expect("velocity"))
}

#[test]
fn rejects_zero_holding_interval() {
    assert_eq!(
        JointSafetyRuntime::new(DEVICE, limits(), Duration::ZERO, SafetyRuleId::from_u128(9)),
        Err(JointSafetyConfigError::ZeroHoldingInterval)
    );
}

#[test]
fn position_policy_is_signed_bounded_and_stops_at_target_even_while_moving() {
    for (target, expected) in [(-1.0, -1.0), (-0.025, -0.25), (0.025, 0.25), (1.0, 1.0)] {
        let feedback = state(0.0, 0.0, 0.0);
        let candidate = runtime()
            .policy_action(feedback, time(10), intent(target))
            .expect("candidate");
        assert_eq!(candidate, action(expected));
        let decision = runtime().evaluate_command(feedback, time(10), candidate);
        assert!(decision.is_permitted());
        assert_eq!(
            decision.evaluation(),
            SafetyEvaluation::new(time(10), feedback.source(), feedback.version())
        );
    }
    assert_eq!(
        runtime().policy_action(state(0.0, 0.8, 0.1), time(10), intent(0.0)),
        Ok(JointAction::Stop)
    );
}

#[test]
fn intent_and_policy_reject_targets_outside_commissioned_range() {
    for target in [-1.01, 1.01] {
        let feedback = state(0.0, 0.0, 0.0);
        assert_eq!(
            runtime()
                .evaluate_intent(feedback, time(10), intent(target))
                .finding()
                .expect("finding")
                .reason(),
            SafetyReason::JointLimit
        );
        assert_eq!(
            runtime()
                .policy_action(feedback, time(10), intent(target))
                .expect_err("blocked")
                .reason(),
            SafetyReason::JointLimit
        );
    }
}

#[test]
fn feedback_health_uses_signed_magnitudes_and_preserves_lineage() {
    for (feedback, reason) in [
        (state(-1.01, 0.0, 0.0), SafetyReason::JointLimit),
        (state(1.01, 0.0, 0.0), SafetyReason::JointLimit),
        (state(0.0, -1.01, 0.0), SafetyReason::VelocityLimit),
        (state(0.0, 1.01, 0.0), SafetyReason::VelocityLimit),
        (state(0.0, 0.0, -0.51), SafetyReason::DeviceUnhealthy),
        (state(0.0, 0.0, 0.51), SafetyReason::DeviceUnhealthy),
    ] {
        let finding = runtime()
            .evaluate_intent(feedback, time(10), intent(0.0))
            .finding()
            .expect("blocked");
        assert_eq!(finding.reason(), reason);
        assert_eq!(finding.evaluation().state_version(), feedback.version());
        assert!(matches!(
            runtime().evaluate_command(feedback, time(10), action(0.0)),
            CommandSafetyDecision::Interrupt { .. }
        ));
        assert!(
            runtime()
                .evaluate_command(feedback, time(10), JointAction::Stop)
                .is_permitted()
        );
    }
    assert!(
        runtime()
            .evaluate_intent(state(0.0, -1.0, -0.5), time(10), intent(0.0))
            .is_permitted()
    );
}

#[test]
fn command_independently_rejects_policy_speed_and_predicted_travel() {
    for speed in [-1.01, 1.01] {
        assert_eq!(
            runtime()
                .evaluate_command(state(0.0, 0.0, 0.0), time(10), action(speed))
                .finding()
                .expect("blocked")
                .reason(),
            SafetyReason::VelocityLimit
        );
    }
    for (position, candidate, measured) in [
        (0.95, 1.0, 0.0),
        (-0.95, -1.0, 0.0),
        (0.95, -0.1, 1.0),
        (-0.95, 0.1, -1.0),
    ] {
        assert_eq!(
            runtime()
                .evaluate_command(state(position, measured, 0.0), time(10), action(candidate))
                .finding()
                .expect("travel")
                .reason(),
            SafetyReason::JointLimit
        );
    }
}

#[test]
fn acquisition_age_expands_the_envelope_even_for_inward_commands() {
    let feedback = state(0.95, -1.0, 0.0);
    assert!(
        runtime()
            .evaluate_command(feedback, time(10), action(-1.0))
            .is_permitted()
    );
    assert_eq!(
        runtime()
            .evaluate_command(feedback, time(110), action(-1.0))
            .finding()
            .expect("uncertain origin")
            .reason(),
        SafetyReason::JointLimit
    );
}

#[test]
fn stale_feedback_allows_only_explicit_stop_and_bad_clocks_allow_neither() {
    let feedback = state(0.0, 0.0, 0.0);
    assert_eq!(
        runtime()
            .evaluate_intent(feedback, time(1000), intent(0.0))
            .finding()
            .expect("expired")
            .reason(),
        SafetyReason::StaleState
    );
    assert!(
        !runtime()
            .evaluate_command(feedback, time(1000), action(0.0))
            .is_permitted()
    );
    assert!(
        runtime()
            .evaluate_command(feedback, time(1000), JointAction::Stop)
            .is_permitted()
    );
    for at in [
        time(9),
        Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 10_000_000),
    ] {
        for candidate in [action(0.0), JointAction::Stop] {
            assert_eq!(
                runtime()
                    .evaluate_command(feedback, at, candidate)
                    .finding()
                    .expect("clock")
                    .reason(),
                SafetyReason::InvalidStateTime
            );
        }
        assert!(runtime().policy_action(feedback, at, intent(0.0)).is_err());
    }
}

#[test]
fn foreign_device_cannot_supply_even_stop_evaluation_evidence() {
    let other = JointSafetyRuntime::new(
        DeviceId::from_u128(99),
        limits(),
        Duration::from_millis(100),
        SafetyRuleId::from_u128(9),
    )
    .expect("runtime");
    let feedback = state(0.0, 0.0, 0.0);
    assert!(
        !other
            .evaluate_intent(feedback, time(10), intent(0.0))
            .is_permitted()
    );
    assert!(
        !other
            .evaluate_command(feedback, time(10), JointAction::Stop)
            .is_permitted()
    );
}

#[test]
fn finite_extreme_limits_do_not_turn_arithmetic_overflow_into_approval() {
    let huge = JointLimits::new(
        JointAngle::new(-f64::MAX).expect("min"),
        JointAngle::new(f64::MAX).expect("max"),
        JointVelocity::new(f64::MAX).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    let safety = JointSafetyRuntime::new(
        DEVICE,
        huge,
        Duration::from_secs(2),
        SafetyRuleId::from_u128(9),
    )
    .expect("runtime");
    assert!(
        safety
            .policy_action(state(-f64::MAX, 0.0, 0.0), time(10), intent(f64::MAX))
            .is_err()
    );
    assert!(
        !safety
            .evaluate_command(state(0.0, 0.0, 0.0), time(10), action(f64::MAX))
            .is_permitted()
    );
}
