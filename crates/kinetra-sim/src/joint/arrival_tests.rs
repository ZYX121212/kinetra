//! Composition tests use real joint policy/safety decisions, not synthetic approvals.
use super::tests::{DEVICE, flight_verifier, sim, time};
use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ExecutionId,
    ExecutionPermit, IntentId, JointAction, JointAngle, JointDevice, JointIntent, JointState,
    OrphanBehavior, PermitStateEvidence, PermitUseLimit, PermitValidity, PrincipalId, SafetyRuleId,
    StateSourceId, StateVersion, VerificationConclusion, VerificationEvidence,
};
use kinetra_runtime::{
    JointCommandFlight, JointCompletionRouter, JointSafetyRuntime, JointVerificationGoal,
};
use std::time::Duration;

fn safety() -> JointSafetyRuntime {
    JointSafetyRuntime::new(
        DEVICE,
        sim().limits,
        Duration::from_millis(100),
        SafetyRuleId::from_u128(8),
    )
    .expect("commissioned envelope")
}

fn state(device: &mut super::SimJoint, version: u64) -> JointState {
    JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(version),
        time(500),
    )
    .expect("versioned feedback")
}

fn permit(initial: JointState, intent: JointIntent) -> ExecutionPermit {
    let grant = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            PrincipalId::from_u128(3),
            CapabilityId::from_u128(4),
            DEVICE,
            time(0),
            time(500),
        )
        .expect("authority"),
    }
    .into_grant()
    .expect("grant");
    let decision = safety().evaluate_intent(initial, time(0), intent);
    ExecutionPermit::issue(
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        grant,
        OrphanBehavior::ControlledStop,
        PermitValidity::new(
            time(0),
            time(500),
            PermitUseLimit::new(2).expect("two uses"),
        )
        .expect("finite validity"),
        PermitStateEvidence::from_intent_decision(&decision).expect("real intent approval"),
    )
    .expect("permit")
}

#[test]
fn policy_arrival_requires_separate_checked_stop_and_target_proof_in_both_directions() {
    for target in [-0.05, 0.05] {
        exercise_arrival(target, 101, VerificationConclusion::Verified);
    }
}

#[test]
fn delayed_stop_outside_target_tolerance_cannot_issue_success_in_either_direction() {
    for target in [-0.05, 0.05] {
        exercise_arrival(target, 105, VerificationConclusion::OutcomeMismatch);
    }
}

fn exercise_arrival(target: f64, stop_at: u64, expected: VerificationConclusion) {
    let mut device = sim();
    let initial = state(&mut device, 1);
    let intent = JointIntent::MoveTo(JointAngle::new(target).expect("target"));
    let JointIntent::MoveTo(target) = intent;
    let goal = JointVerificationGoal::Arrive(target);
    let mut permit = permit(initial, intent);
    let candidate = safety()
        .policy_action(initial, time(0), intent)
        .expect("policy");
    let approved = safety()
        .evaluate_command(initial, time(0), candidate)
        .into_approved(ActionId::from_u128(10))
        .expect("independent command safety");
    let token = permit
        .authorize(approved, time(0))
        .expect("first permit use");
    let mut movement =
        JointCommandFlight::submit(&mut device, token, flight_verifier(), goal, time(150))
            .expect("submit movement");
    let mut router = JointCompletionRouter::new(DEVICE);
    assert!(movement.receipt(time(0)).is_err());
    device.advance_to(time(1)).expect("actual movement write");
    router
        .route_one(&mut device, &mut movement, None)
        .expect("movement ACK");
    device
        .advance_to(time(101))
        .expect("travel for holding interval");
    let moving = state(&mut device, 2);
    assert_eq!(
        movement
            .observe(moving, time(101))
            .expect("measure")
            .conclusion(),
        VerificationConclusion::OutcomeMismatch
    );
    assert!(movement.receipt(time(101)).is_err());
    let candidate = safety()
        .policy_action(moving, time(101), intent)
        .expect("arrival policy");
    assert_eq!(candidate, JointAction::Stop);
    let approved = safety()
        .evaluate_command(moving, time(101), candidate)
        .into_approved(ActionId::from_u128(11))
        .expect("independent stop safety");
    let token = permit
        .authorize(approved, time(101))
        .expect("second permit use");
    assert_eq!(permit.remaining_uses(), 0);
    let mut stop =
        JointCommandFlight::submit(&mut device, token, flight_verifier(), goal, time(150))
            .expect("submit separate stop");
    device.advance_to(time(stop_at)).expect("actual stop write");
    router
        .route_one(&mut device, &mut movement, Some(&mut stop))
        .expect("stop ACK");
    assert!(
        stop.receipt(time(stop_at)).is_err(),
        "ACK alone is insufficient"
    );
    let stopped = state(&mut device, 3);
    assert_eq!(
        stop.observe(stopped, time(stop_at))
            .expect("target and stationarity proof")
            .conclusion(),
        expected
    );
    if expected == VerificationConclusion::Verified {
        let receipt = stop
            .receipt(time(stop_at))
            .expect("measured arrival receipt");
        assert_eq!(
            receipt.action_evidence().action_id(),
            ActionId::from_u128(11)
        );
        assert_eq!(*receipt.observation(), stopped.observation());
    } else {
        assert!(stop.receipt(time(stop_at)).is_err());
    }
    let extra = safety()
        .evaluate_command(stopped, time(stop_at), JointAction::Stop)
        .into_approved(ActionId::from_u128(12))
        .expect("safe but unauthorized third action");
    assert!(permit.authorize(extra, time(stop_at)).is_err());
    assert!(device.poll_completion().expect("drained").is_none());
}
