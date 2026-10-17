use super::*;
use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
    CommandSafetyDecision, ExecutionId, ExecutionPermit, IntentId, IntentSafetyDecision,
    OrphanBehavior, PermitStateEvidence, PermitUseLimit, PermitValidity, PrincipalId,
    SafetyEvaluation, StateSourceId, StateVersion,
};
pub(super) const DEVICE: DeviceId = DeviceId::from_u128(1);

#[test]
fn flight_timeout_latches_without_traffic_and_retains_late_ack_without_success() {
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 90, 0, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(10),
    )
    .expect("submission");
    device.advance_to(time(1)).expect("physical stop");
    let ack = device
        .poll_completion()
        .expect("poll")
        .expect("retain delayed ACK");
    assert_eq!(
        flight.check_deadline(time(9)).expect("before deadline"),
        None
    );
    let timeout = flight
        .check_deadline(time(10))
        .expect("at exclusive deadline")
        .expect("timeout");
    assert_eq!(timeout.deadline(), time(10));
    assert_eq!(timeout.detected_at(), time(10));
    assert_eq!(timeout.phase(), JointFlightPhase::AwaitingCompletion);
    assert_eq!(flight.phase(), JointFlightPhase::TimedOut);
    assert_eq!(
        flight.completion(),
        None,
        "timeout does not invent device evidence"
    );
    assert!(flight.accept_completion(ack, time(0)).is_err());
    assert_eq!(flight.completion_received_at(), None);
    assert_eq!(
        flight
            .accept_completion(ack, time(11))
            .expect("late real ACK retained"),
        JointFlightPhase::TimedOut
    );
    assert_eq!(flight.completion(), Some(ack));
    assert_eq!(flight.completion_received_at(), Some(time(11)));
    assert_eq!(
        flight.check_deadline(time(20)).expect("still timed out"),
        Some(timeout)
    );
    assert_eq!(flight.timeout(), Some(timeout));
    assert!(flight.receipt(time(20)).is_err());
    assert!(
        flight.accept_completion(ack, time(20)).is_err(),
        "duplicate rejected"
    );
    assert_eq!(flight.completion_received_at(), Some(time(11)));
    device.advance_to(time(20)).expect("advance owner clock");
    let mut stop = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 95, 20, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(30),
    )
    .expect("independent stop deadline");
    device.advance_to(time(21)).expect("independent stop write");
    stop.accept_completion(
        device.poll_completion().expect("poll").expect("stop ACK"),
        time(21),
    )
    .expect("stop ACK");
    let state = kinetra_core::JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(3),
        time(50),
    )
    .expect("stop state");
    stop.observe(state, time(22)).expect("measured stop");
    assert!(stop.receipt(time(23)).is_ok());
    assert_eq!(
        flight.timeout(),
        Some(timeout),
        "stop proof cannot rewrite original failure"
    );
}

#[test]
fn late_ack_reception_detects_timeout_without_a_previous_supervision_tick() {
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 91, 0, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(10),
    )
    .expect("submission");
    device.advance_to(time(1)).expect("physical write");
    assert_eq!(
        flight
            .accept_completion(
                device.poll_completion().expect("poll").expect("ACK"),
                time(10)
            )
            .expect("late reception"),
        JointFlightPhase::TimedOut
    );
    assert_eq!(flight.timeout().expect("timeout").detected_at(), time(10));
}

#[test]
fn flight_observation_deadline_blocks_late_success_but_not_historical_receipts() {
    use kinetra_core::JointState;
    use kinetra_runtime::{
        JointCommandFlight, JointFlightError, JointFlightPhase, JointVerificationGoal,
    };
    for observed_at in [9, 10] {
        let mut device = sim();
        let mut flight = JointCommandFlight::submit(
            &mut device,
            command(JointAction::Stop, 92, 0, 100),
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(10),
        )
        .expect("submission");
        device.advance_to(time(1)).expect("write");
        flight
            .accept_completion(
                device.poll_completion().expect("poll").expect("ACK"),
                time(1),
            )
            .expect("on-time ACK");
        let state = JointState::new(
            device.observe().expect("feedback"),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(100),
        )
        .expect("fresh state");
        let result = flight.observe(state, time(observed_at));
        if observed_at == 9 {
            result.expect("on-time verification");
            assert_eq!(
                flight.check_deadline(time(20)).expect("already complete"),
                None
            );
            assert!(
                flight.receipt(time(20)).is_ok(),
                "reporting can follow completed physical verification"
            );
        } else {
            assert!(matches!(result, Err(JointFlightError::TimedOut(_))));
            assert_eq!(
                flight.timeout().expect("timeout").phase(),
                JointFlightPhase::AwaitingObservation
            );
            assert_eq!(flight.verification(), None, "late success is not committed");
            assert!(flight.receipt(time(20)).is_err());
        }
    }
}

#[test]
fn flight_deadline_rejects_foreign_or_backdated_clocks_without_timeout() {
    use kinetra_runtime::{JointCommandFlight, JointVerificationGoal};
    let mut device = sim();
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 10_000_000);
    for deadline in [time(0), foreign] {
        assert!(
            JointCommandFlight::submit(
                &mut device,
                command(JointAction::Stop, 93, 0, 100),
                flight_verifier(),
                JointVerificationGoal::Stopped,
                deadline
            )
            .is_err()
        );
    }
    assert_eq!(device.poll_completion().expect("no queue effect"), None);
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 94, 0, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(10),
    )
    .expect("submission");
    assert_eq!(flight.check_deadline(time(5)).expect("valid clock"), None);
    assert!(flight.check_deadline(time(4)).is_err());
    assert!(flight.check_deadline(foreign).is_err());
    assert_eq!(flight.timeout(), None);
    assert_eq!(
        flight.check_deadline(time(9)).expect("clock recovered"),
        None
    );
}

pub(super) fn flight_verifier() -> kinetra_runtime::JointVerifier {
    kinetra_runtime::JointVerifier::new(
        DEVICE,
        sim().limits,
        JointAngle::new(0.001).expect("tolerance"),
        JointVelocity::ZERO,
    )
    .expect("verifier")
}

#[test]
fn watchdog_stationarity_cannot_replace_an_explicit_stop_ack() {
    use kinetra_core::{JointState, VerificationConclusion, VerificationEvidence};
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            80,
            0,
            500,
        ),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("submission");
    device.advance_to(time(1)).expect("write");
    flight
        .accept_completion(
            device.poll_completion().expect("poll").expect("ACK"),
            time(1),
        )
        .expect("ACK");
    device
        .advance_to(time(201))
        .expect("device watchdog stops motion");
    let state = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(250),
    )
    .expect("state");
    assert_eq!(
        flight
            .observe(state, time(201))
            .expect("instantaneously stationary")
            .conclusion(),
        VerificationConclusion::Verified
    );
    assert_eq!(flight.phase(), JointFlightPhase::AwaitingObservation);
    assert!(
        flight.receipt(time(202)).is_err(),
        "watchdog stop is not an acknowledged runtime Stop"
    );
}

#[test]
fn asynchronous_flight_retains_ack_then_measured_stop_and_receipt() {
    use kinetra_core::{JointState, VerificationConclusion, VerificationEvidence};
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let goal = JointVerificationGoal::Arrive(JointAngle::new(0.05).expect("target"));
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            30,
            0,
            500,
        ),
        flight_verifier(),
        goal,
        time(500),
    )
    .expect("submission");
    assert_eq!(flight.phase(), JointFlightPhase::AwaitingCompletion);
    assert_eq!(flight.submitted_at(), time(0));
    assert_eq!(flight.evidence().action_id(), ActionId::from_u128(30));
    assert_eq!(flight.completion(), None);
    assert!(flight.receipt(time(0)).is_err());
    assert_eq!(device.poll_completion().expect("poll"), None);
    device.advance_to(time(1)).expect("physical write");
    let completion = device.poll_completion().expect("poll").expect("ACK");
    assert_eq!(
        flight
            .accept_completion(completion, time(1))
            .expect("routed ACK"),
        JointFlightPhase::AwaitingObservation
    );
    assert_eq!(flight.completion(), Some(completion));
    assert!(
        flight.accept_completion(completion, time(1)).is_err(),
        "duplicates fail"
    );
    device.advance_to(time(101)).expect("travel");
    let moving = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(150),
    )
    .expect("state");
    assert_eq!(
        flight
            .observe(moving, time(101))
            .expect("comparison")
            .conclusion(),
        VerificationConclusion::OutcomeMismatch
    );
    assert_eq!(flight.phase(), JointFlightPhase::AwaitingObservation);
    assert!(flight.receipt(time(101)).is_err());
    let mut stop = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 31, 101, 500),
        flight_verifier(),
        goal,
        time(500),
    )
    .expect("stop submission");
    assert_eq!(stop.action(), JointAction::Stop);
    device.advance_to(time(102)).expect("stop write");
    stop.accept_completion(
        device.poll_completion().expect("poll").expect("stop ACK"),
        time(102),
    )
    .expect("accept ACK");
    assert!(
        stop.observe(moving, time(102)).is_err(),
        "old feedback is not a stop proof"
    );
    let stopped = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(3),
        time(160),
    )
    .expect("state");
    let proof = stop.observe(stopped, time(103)).expect("actual stop");
    assert_eq!(proof.conclusion(), VerificationConclusion::Verified);
    assert_eq!(stop.verification(), Some(proof));
    assert!(stop.receipt(time(102)).is_err());
    assert_eq!(
        stop.receipt(time(104))
            .expect("receipt")
            .action_evidence()
            .action_id(),
        ActionId::from_u128(31)
    );
    assert!(
        stop.observe(stopped, time(104)).is_err(),
        "terminal evidence is immutable"
    );
}

#[test]
fn reserved_stop_suppression_and_expired_write_are_not_successful_flights() {
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut motion = JointCommandFlight::submit(
        &mut device,
        command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            40,
            0,
            100,
        ),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("motion");
    let mut stop = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 41, 0, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("stop");
    device.advance_to(time(1)).expect("suppress then stop");
    assert_eq!(
        motion
            .accept_completion(
                device
                    .poll_completion()
                    .expect("poll")
                    .expect("suppression"),
                time(1)
            )
            .expect("suppressed"),
        JointFlightPhase::Superseded
    );
    assert!(motion.receipt(time(1)).is_err());
    assert_eq!(
        stop.accept_completion(
            device.poll_completion().expect("poll").expect("ACK"),
            time(1)
        )
        .expect("stop ACK"),
        JointFlightPhase::AwaitingObservation
    );
    let mut device = sim();
    let mut expired = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 42, 0, 10),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("queued before expiry");
    device
        .advance_to(time(10))
        .expect("expired physical handoff");
    let failure = device.poll_completion().expect("poll").expect("failure");
    assert_eq!(
        expired
            .accept_completion(failure, time(10))
            .expect("typed failure"),
        JointFlightPhase::Failed
    );
    assert_eq!(expired.completion(), Some(failure));
    assert!(expired.receipt(time(10)).is_err());
}

#[test]
fn flight_rejects_foreign_or_backdated_completions_without_losing_the_real_ack() {
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 50, 0, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("submit");
    for ids in [
        (99, 6, 7, 50),
        (1, 99, 7, 50),
        (1, 6, 99, 50),
        (1, 6, 7, 99),
    ] {
        let ack = DeviceDispatchAck::new(
            DeviceId::from_u128(ids.0),
            ExecutionId::from_u128(ids.1),
            IntentId::from_u128(ids.2),
            ActionId::from_u128(ids.3),
            time(1),
            time(1),
        )
        .expect("ack");
        assert!(
            flight
                .accept_completion(JointDeviceCompletion::Acknowledged(ack), time(1))
                .is_err()
        );
        assert_eq!(flight.phase(), JointFlightPhase::AwaitingCompletion);
        assert_eq!(flight.completion(), None);
    }
    let expired = DeviceDispatchAck::new(
        DEVICE,
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        ActionId::from_u128(50),
        time(100),
        time(100),
    )
    .expect("expired ACK");
    assert!(
        flight
            .accept_completion(JointDeviceCompletion::Acknowledged(expired), time(100))
            .is_err()
    );
    device.advance_to(time(1)).expect("write");
    let ack = device.poll_completion().expect("poll").expect("ACK");
    assert!(flight.accept_completion(ack, time(0)).is_err());
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 1_000_000);
    assert!(flight.accept_completion(ack, foreign).is_err());
    assert_eq!(
        flight
            .accept_completion(ack, time(1))
            .expect("retry retained ACK"),
        JointFlightPhase::AwaitingObservation
    );
}

#[test]
fn flight_rejects_conflicting_state_lineage_and_preserves_previous_mismatch() {
    use kinetra_core::JointState;
    use kinetra_runtime::{JointCommandFlight, JointFlightPhase, JointVerificationGoal};
    let mut device = sim();
    let mut flight = JointCommandFlight::submit(
        &mut device,
        command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            60,
            0,
            500,
        ),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("submit");
    device.advance_to(time(1)).expect("write");
    flight
        .accept_completion(
            device.poll_completion().expect("poll").expect("ACK"),
            time(1),
        )
        .expect("ACK");
    let observation = device.observe().expect("feedback");
    let state = JointState::new(
        observation,
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(100),
    )
    .expect("state");
    let first = flight.observe(state, time(2)).expect("moving");
    for bad in [
        JointState::new(
            observation,
            StateSourceId::from_u128(99),
            StateVersion::new(3),
            time(100),
        )
        .expect("foreign source"),
        JointState::new(
            observation,
            StateSourceId::from_u128(5),
            StateVersion::new(1),
            time(100),
        )
        .expect("old version"),
        JointState::new(
            observation,
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(110),
        )
        .expect("conflicting validity"),
    ] {
        assert!(flight.observe(bad, time(3)).is_err());
        assert_eq!(flight.verification(), Some(first));
    }
    assert!(flight.observe(state, time(1)).is_err());
    assert!(flight.observe(state, time(100)).is_err());
    assert_eq!(flight.phase(), JointFlightPhase::AwaitingObservation);
}

#[test]
fn flight_submission_rejects_invalid_entry_before_queuing() {
    use kinetra_runtime::{JointCommandFlight, JointVerificationGoal};
    let mut device = sim();
    device.advance_to(time(10)).expect("clock");
    assert!(
        JointCommandFlight::submit(
            &mut device,
            command(JointAction::Stop, 70, 0, 10),
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(500),
        )
        .is_err()
    );
    assert!(
        JointCommandFlight::submit(
            &mut device,
            command(JointAction::Stop, 71, 11, 100),
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(500),
        )
        .is_err()
    );
    assert!(
        JointCommandFlight::submit(
            &mut device,
            command(JointAction::Stop, 72, 10, 100),
            flight_verifier(),
            JointVerificationGoal::Arrive(JointAngle::new(2.0).expect("invalid target")),
            time(500),
        )
        .is_err()
    );
    assert_eq!(device.poll_completion().expect("no submission"), None);
    let _first = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 73, 10, 100),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(500),
    )
    .expect("reserved slot");
    assert!(
        JointCommandFlight::submit(
            &mut device,
            command(JointAction::Stop, 74, 10, 100),
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(500),
        )
        .is_err(),
        "bounded slot refuses second stop"
    );
}

#[test]
fn measured_arrival_requires_a_separate_acknowledged_stop_before_receipt() {
    use kinetra_core::{JointState, VerificationConclusion, VerificationEvidence};
    use kinetra_runtime::{JointVerificationGoal, JointVerificationMismatch, JointVerifier};

    let mut device = sim();
    let limits = JointLimits::new(
        JointAngle::new(-1.0).expect("min"),
        JointAngle::new(1.0).expect("max"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    let verifier = JointVerifier::new(
        DEVICE,
        limits,
        JointAngle::new(0.001).expect("position tolerance"),
        JointVelocity::ZERO,
    )
    .expect("verifier");
    let goal = JointVerificationGoal::Arrive(JointAngle::new(0.05).expect("target"));
    device
        .submit(command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            20,
            0,
            500,
        ))
        .expect("queued");
    assert_eq!(device.poll_completion().expect("nonblocking poll"), None);
    device.advance_to(time(1)).expect("write");
    let Some(JointDeviceCompletion::Acknowledged(motion_ack)) =
        device.poll_completion().expect("poll")
    else {
        panic!("physical ACK required")
    };
    device.advance_to(time(101)).expect("travel");
    let moving = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(150),
    )
    .expect("state");
    let proof = verifier
        .verify(goal, motion_ack, moving, time(101))
        .expect("coherent arrival");
    assert_eq!(proof.mismatch(), Some(JointVerificationMismatch::Moving));
    let stop = command(JointAction::Stop, 21, 101, 500);
    let stop_evidence = stop.evidence();
    device.submit(stop).expect("stop slot");
    assert_eq!(device.poll_completion().expect("poll"), None);
    device.advance_to(time(102)).expect("actual stop write");
    let Some(JointDeviceCompletion::Acknowledged(stop_ack)) =
        device.poll_completion().expect("poll")
    else {
        panic!("stop ACK required")
    };
    assert!(
        verifier.verify(goal, stop_ack, moving, time(102)).is_err(),
        "pre-stop feedback cannot verify stop"
    );
    let stopped = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(3),
        time(160),
    )
    .expect("state");
    let proof = verifier
        .verify(goal, stop_ack, stopped, time(103))
        .expect("fresh stopped observation");
    assert_eq!(proof.conclusion(), VerificationConclusion::Verified);
    assert!(
        proof.into_receipt(stop_evidence, time(102)).is_err(),
        "record cannot predate verification"
    );
    let wrong_action = command(JointAction::Stop, 22, 101, 500).evidence();
    assert!(
        proof.into_receipt(wrong_action, time(104)).is_err(),
        "cannot substitute an unrelated permitted action"
    );
    let receipt = proof
        .into_receipt(stop_evidence, time(104))
        .expect("causal receipt");
    assert_eq!(*receipt.observation(), stopped.observation());
    assert_eq!(receipt.acknowledgement(), stop_ack);
    assert_eq!(receipt.verification().state(), stopped);
}
pub(super) fn time(ms: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), ms * 1_000_000)
}
pub(super) fn sim() -> SimJoint {
    let limits = JointLimits::new(
        JointAngle::new(-1.0).expect("angle"),
        JointAngle::new(1.0).expect("angle"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    SimJoint::new(
        DEVICE,
        limits,
        JointAngle::ZERO,
        time(0),
        Duration::from_millis(200),
    )
    .expect("sim")
}
pub(super) fn command(
    action: JointAction,
    id: u128,
    used: u64,
    expires: u64,
) -> PermittedAction<JointAction> {
    let grant = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            PrincipalId::from_u128(3),
            CapabilityId::from_u128(4),
            DEVICE,
            time(0),
            time(expires),
        )
        .expect("authority"),
    }
    .into_grant()
    .expect("grant");
    let evaluation =
        SafetyEvaluation::new(time(0), StateSourceId::from_u128(5), StateVersion::new(1));
    let evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation,
        intent: (),
    })
    .expect("intent");
    let validity = PermitValidity::new(
        time(0),
        time(expires),
        PermitUseLimit::new(1).expect("uses"),
    )
    .expect("validity");
    let mut permit = ExecutionPermit::issue(
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        evidence,
    )
    .expect("permit");
    let action = CommandSafetyDecision::Allow { evaluation, action }
        .into_approved(ActionId::from_u128(id))
        .expect("safety");
    permit.authorize(action, time(used)).expect("authorize")
}
#[test]
fn submission_is_not_physical_ack_and_stop_supersedes_queued_movement() {
    let mut device = sim();
    device
        .submit(command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            10,
            0,
            100,
        ))
        .expect("submit");
    assert_eq!(device.poll_completion().expect("poll"), None);
    assert_eq!(
        device.observe().expect("state").velocity(),
        JointVelocity::ZERO
    );
    device
        .submit(command(JointAction::Stop, 11, 0, 100))
        .expect("reserved stop");
    device.advance_to(time(1)).expect("advance");
    assert!(
        matches!(device.poll_completion().expect("poll"),Some(JointDeviceCompletion::Superseded{action_id,..}) if action_id==ActionId::from_u128(10))
    );
    assert!(
        matches!(device.poll_completion().expect("poll"),Some(JointDeviceCompletion::Acknowledged(ack)) if ack.action_id()==ActionId::from_u128(11))
    );
    assert_eq!(
        device.observe().expect("state").position(),
        JointAngle::ZERO
    );
}
#[test]
fn queued_action_expiry_never_changes_physical_velocity() {
    for action in [
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        JointAction::Stop,
    ] {
        let mut device = sim();
        device.submit(command(action, 10, 0, 10)).expect("submit");
        device.advance_to(time(10)).expect("advance");
        assert!(matches!(
            device.poll_completion().expect("poll"),
            Some(JointDeviceCompletion::Failed {
                reason: JointDeviceFailure::Expired,
                ..
            })
        ));
        assert_eq!(
            device.observe().expect("state").velocity(),
            JointVelocity::ZERO
        );
    }
}
#[test]
fn watchdog_stops_at_exact_deadline_and_latches_movement() {
    let mut device = sim();
    device
        .submit(command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            10,
            0,
            1000,
        ))
        .expect("submit");
    device.advance_to(time(1)).expect("write");
    device.poll_completion().expect("poll");
    device.advance_to(time(101)).expect("move");
    assert!((device.observe().expect("state").position().radians() - 0.05).abs() < 1e-12);
    device.advance_to(time(301)).expect("watchdog");
    let observed = device.observe().expect("state");
    assert!((observed.position().radians() - 0.1).abs() < 1e-12);
    assert_eq!(observed.velocity(), JointVelocity::ZERO);
    assert_eq!(device.health().status(), HealthStatus::Unhealthy);
    assert!(matches!(
        device.submit(command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            11,
            301,
            1000
        )),
        Err(SimJointError::DriveFault)
    ));
}

#[test]
fn dispatch_window_rejection_preserves_watchdog_age_and_rejects_foreign_admission() {
    let mut device = sim();
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("foreign"), 10_000_000);
    assert!(
        device
            .submit_before(command(JointAction::Stop, 200, 0, 500), foreign)
            .is_err()
    );
    assert!(
        device
            .submit_before(command(JointAction::Stop, 201, 0, 500), time(0))
            .is_err()
    );
    device
        .submit(command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            202,
            0,
            500,
        ))
        .expect("movement");
    device.advance_to(time(1)).expect("write");
    assert!(device.poll_completion().expect("movement ACK").is_some());
    device
        .submit_before(command(JointAction::Stop, 203, 1, 500), time(10))
        .expect("live stop window");
    device
        .advance_to(time(100))
        .expect("expired stop is not written");
    assert!(matches!(
        device.poll_completion().expect("expired result"),
        Some(JointDeviceCompletion::Failed {
            reason: JointDeviceFailure::Expired,
            ..
        })
    ));
    assert_eq!(
        device.last_write,
        time(1),
        "expiry does not feed the drive watchdog"
    );
    assert_ne!(
        device.observe().expect("still moving").velocity(),
        JointVelocity::ZERO
    );
    device
        .advance_to(time(201))
        .expect("original drive watchdog deadline");
    assert_eq!(
        device.observe().expect("independent stop").velocity(),
        JointVelocity::ZERO
    );
    assert_eq!(device.drive, DriveState::WatchdogTripped);
}
