use super::tests::{DEVICE, command, flight_verifier, sim, time};
use super::*;
use kinetra_core::{ActionId, JointState, SessionId, StateSourceId, StateVersion};
use kinetra_runtime::{
    JointCommandFlight, JointCompletionRouter, JointExecutionWatchdog, JointFlightPhase,
    JointVerificationGoal, JointWatchdogCause, JointWatchdogError, JointWatchdogStatus,
    SessionLease,
};

const SESSION: SessionId = SessionId::from_u128(44);

#[test]
fn on_time_primary_stop_completion_is_not_reopened_by_late_supervision_or_cancellation() {
    use kinetra_core::CancellationReason;
    for (verification_time, lease_end, hold) in
        [(49, 50, 100), (50, 50, 100), (49, 100, 50), (50, 100, 50)]
    {
        let mut device = sim();
        let token = command(JointAction::Stop, 130, 0, 500);
        let mut watchdog = JointExecutionWatchdog::new(
            token.evidence(),
            command(JointAction::Stop, 131, 0, 500),
            SessionLease::new(SESSION, time(0), time(lease_end)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(hold),
        )
        .expect("watchdog");
        let mut primary = JointCommandFlight::submit(
            &mut device,
            token,
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(100),
        )
        .expect("primary Stop");
        device.advance_to(time(1)).expect("write");
        JointCompletionRouter::new(DEVICE)
            .route_one(&mut device, &mut primary, None)
            .expect("ACK");
        let state = JointState::new(
            device.observe().expect("feedback"),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(100),
        )
        .expect("state");
        primary
            .observe(state, time(verification_time))
            .expect("flight verifies within its own deadline");
        device
            .advance_to(time(50))
            .expect("supervision at lease boundary");
        let status = watchdog
            .supervise(&mut device, &mut primary)
            .expect("settle or stop");
        if verification_time == 49 {
            assert_eq!(status, JointWatchdogStatus::Completed);
            assert_eq!(watchdog.cause(), None);
            assert!(watchdog.stop().is_none());
            assert!(matches!(
                watchdog.renew(SESSION, time(50), time(80)),
                Err(JointWatchdogError::Completed)
            ));
            assert_eq!(
                watchdog
                    .cancel(
                        &mut device,
                        &mut primary,
                        SESSION,
                        CancellationReason::CallerRequested
                    )
                    .expect("late cancellation cannot rewrite completion"),
                JointWatchdogStatus::Completed
            );
            device
                .advance_to(time(600))
                .expect("later than reserve expiry");
            assert_eq!(
                watchdog
                    .supervise(&mut device, &mut primary)
                    .expect("terminal remains settled"),
                JointWatchdogStatus::Completed
            );
            assert_eq!(
                device
                    .poll_completion()
                    .expect("no additional physical Stop"),
                None
            );
        } else {
            assert!(matches!(status, JointWatchdogStatus::Stopping(_)));
            assert!(matches!(
                watchdog.cause(),
                Some(
                    JointWatchdogCause::SessionExpired { .. }
                        | JointWatchdogCause::HoldingDeadline { .. }
                )
            ));
        }
    }
}

#[test]
fn cancellation_before_write_suppresses_primary_and_verifies_one_independent_stop() {
    use kinetra_core::CancellationReason;
    let (mut device, mut primary, mut watchdog) = prepared(100);
    assert_eq!(
        watchdog
            .cancel(
                &mut device,
                &mut primary,
                SESSION,
                CancellationReason::CallerRequested
            )
            .expect("cancel queued motion"),
        JointWatchdogStatus::Stopping(JointFlightPhase::AwaitingCompletion)
    );
    let cause = watchdog.cause().expect("cancellation evidence");
    assert_eq!(
        cause,
        JointWatchdogCause::Cancelled {
            session_id: SESSION,
            reason: CancellationReason::CallerRequested,
            requested_at: time(0)
        }
    );
    watchdog
        .cancel(
            &mut device,
            &mut primary,
            SESSION,
            CancellationReason::Shutdown,
        )
        .expect("duplicate adopts existing Stop");
    assert_eq!(watchdog.cause(), Some(cause));
    assert_eq!(
        device
            .poll_completion()
            .expect("queue acceptance is not ACK"),
        None
    );
    device
        .advance_to(time(1))
        .expect("suppress primary then write Stop");
    finish_stop(&mut device, &mut primary, &mut watchdog, 1);
    assert_eq!(primary.phase(), JointFlightPhase::Superseded);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("physical stop"),
        JointWatchdogStatus::Stopped
    );
    watchdog
        .cancel(
            &mut device,
            &mut primary,
            SESSION,
            CancellationReason::Shutdown,
        )
        .expect("terminal cancellation is idempotent");
    assert_eq!(watchdog.cause(), Some(cause));
    assert_eq!(device.poll_completion().expect("no duplicate Stop"), None);
    assert!(primary.receipt(time(2)).is_err());
    assert!(watchdog.stop().expect("Stop").receipt(time(2)).is_ok());
}

#[test]
fn cancellation_of_moving_joint_checks_session_and_cannot_be_renewed_away() {
    use kinetra_core::CancellationReason;
    let (mut device, mut primary, mut watchdog) = prepared(100);
    device.advance_to(time(1)).expect("primary write");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, None)
        .expect("primary ACK");
    device.advance_to(time(10)).expect("travel");
    assert!(
        watchdog
            .cancel(
                &mut device,
                &mut primary,
                SessionId::from_u128(99),
                CancellationReason::CallerRequested
            )
            .is_err()
    );
    assert_eq!(watchdog.cause(), None);
    assert!(watchdog.stop().is_none());
    watchdog
        .cancel(
            &mut device,
            &mut primary,
            SESSION,
            CancellationReason::Shutdown,
        )
        .expect("authorized session cancellation");
    assert_ne!(
        device.observe().expect("not yet stopped").velocity(),
        JointVelocity::ZERO
    );
    assert!(matches!(
        watchdog.renew(SESSION, time(10), time(80)),
        Err(JointWatchdogError::Latched)
    ));
    device.advance_to(time(11)).expect("Stop write");
    finish_stop(&mut device, &mut primary, &mut watchdog, 11);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("measured stop"),
        JointWatchdogStatus::Stopped
    );
    assert!(
        matches!(watchdog.cause(), Some(JointWatchdogCause::Cancelled { requested_at, reason: CancellationReason::Shutdown, .. }) if requested_at == time(10))
    );
}

#[test]
fn cancellation_does_not_mask_expiry_or_primary_deadline_at_the_same_check() {
    use kinetra_core::CancellationReason;
    for (deadline, at) in [(100, 50), (5, 6)] {
        let (mut device, mut primary, mut watchdog) = prepared(deadline);
        device.advance_to(time(at)).expect("late processing time");
        watchdog
            .cancel(
                &mut device,
                &mut primary,
                SESSION,
                CancellationReason::CallerRequested,
            )
            .expect("Stop still requested");
        let cause = watchdog.cause().expect("failure cause");
        if at == 50 {
            assert!(matches!(cause, JointWatchdogCause::SessionExpired { .. }));
        } else {
            assert!(matches!(cause, JointWatchdogCause::CompletionDeadline(_)));
        }
        watchdog
            .cancel(
                &mut device,
                &mut primary,
                SESSION,
                CancellationReason::Shutdown,
            )
            .expect("same Stop");
        assert_eq!(watchdog.cause(), Some(cause));
    }
}

#[test]
fn owner_failure_triggers_stop_before_session_or_completion_deadline() {
    let mut device = sim();
    let token = command(
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        120,
        0,
        2,
    );
    let mut watchdog = JointExecutionWatchdog::new(
        token.evidence(),
        command(JointAction::Stop, 121, 0, 500),
        SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
        Duration::from_millis(20),
        flight_verifier(),
        Duration::from_millis(100),
    )
    .expect("reserve");
    let mut primary = JointCommandFlight::submit(
        &mut device,
        token,
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(100),
    )
    .expect("queued before expiry");
    device.advance_to(time(2)).expect("expired primary handoff");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, None)
        .expect("exact owner failure");
    assert_eq!(primary.phase(), JointFlightPhase::Failed);
    assert!(matches!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("automatic failure stop"),
        JointWatchdogStatus::Stopping(_)
    ));
    assert!(
        matches!(watchdog.cause(), Some(JointWatchdogCause::OwnerCompletion { completion: JointDeviceCompletion::Failed { reason: JointDeviceFailure::Expired, .. }, detected_at }) if detected_at == time(2))
    );
    device.advance_to(time(3)).expect("Stop write");
    finish_stop(&mut device, &mut primary, &mut watchdog, 3);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("verified stopping"),
        JointWatchdogStatus::Stopped
    );
    assert_eq!(primary.phase(), JointFlightPhase::Failed);
}

#[test]
fn incoherent_owner_clock_never_consumes_stop_reserve_or_fabricates_fault_time() {
    let (mut device, mut primary, mut watchdog) = prepared(100);
    let original = device.observation;
    let foreign = Timestamp::from_nanos(
        kinetra_core::ClockDomain::simulation(99).expect("fault clock"),
        50_000_000,
    );
    device.observation = JointObservation::new(
        DEVICE,
        foreign,
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    );
    assert!(matches!(
        watchdog.supervise(&mut device, &mut primary),
        Err(JointWatchdogError::Time(_))
    ));
    assert_eq!(watchdog.cause(), None);
    assert!(watchdog.stop().is_none());
    device.observation = original;
    device
        .advance_to(time(50))
        .expect("coherent time recovered");
    assert!(matches!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("reserve survived clock fault"),
        JointWatchdogStatus::Stopping(_)
    ));
}

fn prepared(deadline: u64) -> (SimJoint, JointCommandFlight, JointExecutionWatchdog) {
    let mut device = sim();
    let token = command(
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        100,
        0,
        500,
    );
    let mut watchdog = JointExecutionWatchdog::new(
        token.evidence(),
        command(JointAction::Stop, 101, 0, 500),
        SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
        Duration::from_millis(20),
        flight_verifier(),
        Duration::from_millis(100),
    )
    .expect("preauthorized reserve");
    let primary = watchdog
        .submit_primary(
            &mut device,
            token,
            JointVerificationGoal::Arrive(JointAngle::new(0.5).expect("target")),
            time(deadline),
        )
        .expect("primary submission");
    (device, primary, watchdog)
}

fn finish_stop(
    device: &mut SimJoint,
    primary: &mut JointCommandFlight,
    watchdog: &mut JointExecutionWatchdog,
    at: u64,
) {
    let mut router = JointCompletionRouter::new(DEVICE);
    if primary.completion().is_none() {
        router
            .route_one(device, primary, watchdog.stop_mut())
            .expect("primary completion");
    }
    router
        .route_one(device, primary, watchdog.stop_mut())
        .expect("independent Stop ACK");
    let state = JointState::new(
        device.observe().expect("physical feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(at + 20),
    )
    .expect("fresh state");
    watchdog
        .stop_mut()
        .expect("stop flight")
        .observe(state, time(at))
        .expect("stationary verification");
}

#[test]
fn expired_session_automatically_queues_one_stop_and_retains_cause_after_physical_verification() {
    let (mut device, mut primary, mut watchdog) = prepared(100);
    device.advance_to(time(1)).expect("primary write");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, None)
        .expect("primary ACK");
    device.advance_to(time(49)).expect("travel");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("live session"),
        JointWatchdogStatus::Armed
    );
    device
        .advance_to(time(50))
        .expect("exclusive lease boundary");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("automatic Stop submission"),
        JointWatchdogStatus::Stopping(JointFlightPhase::AwaitingCompletion)
    );
    assert_ne!(
        device
            .observe()
            .expect("still moving until owner writes")
            .velocity(),
        JointVelocity::ZERO
    );
    let cause = watchdog.cause().expect("latched cause");
    assert_eq!(
        cause,
        JointWatchdogCause::SessionExpired {
            session_id: SESSION,
            expired_at: time(50),
            detected_at: time(50)
        }
    );
    assert!(watchdog.stop().expect("queued").receipt(time(50)).is_err());
    device.advance_to(time(51)).expect("actual Stop write");
    finish_stop(&mut device, &mut primary, &mut watchdog, 51);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("verified stop"),
        JointWatchdogStatus::Stopped
    );
    assert_eq!(watchdog.cause(), Some(cause));
    assert_eq!(
        watchdog
            .stop()
            .expect("stop evidence")
            .receipt(time(52))
            .expect("physical stop receipt")
            .action_evidence()
            .action_id(),
        ActionId::from_u128(101)
    );
    device.advance_to(time(52)).expect("later time");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("no resubmission"),
        JointWatchdogStatus::Stopped
    );
    assert_eq!(device.poll_completion().expect("no extra writes"), None);
}

#[test]
fn primary_deadline_without_ack_traffic_still_triggers_stop_and_late_ack_is_retained() {
    let (mut device, mut primary, mut watchdog) = prepared(5);
    device
        .advance_to(time(5))
        .expect("write with ACK not yet routed");
    assert!(matches!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("deadline triggers stop"),
        JointWatchdogStatus::Stopping(_)
    ));
    assert!(
        matches!(watchdog.cause(), Some(JointWatchdogCause::CompletionDeadline(timeout)) if timeout.detected_at() == time(5) && timeout.action_id() == primary.evidence().action_id())
    );
    device.advance_to(time(6)).expect("stop write");
    finish_stop(&mut device, &mut primary, &mut watchdog, 6);
    assert_eq!(primary.phase(), JointFlightPhase::TimedOut);
    assert!(primary.completion().is_some());
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("physical stop"),
        JointWatchdogStatus::Stopped
    );
    assert!(primary.receipt(time(7)).is_err());
}

#[test]
fn renewal_extends_live_lease_but_cannot_exceed_stop_reserve_or_revive_latched_fault() {
    let (mut device, mut primary, mut watchdog) = prepared(200);
    let original = watchdog.lease();
    assert!(
        watchdog
            .renew(SessionId::from_u128(99), time(10), time(80))
            .is_err()
    );
    assert!(watchdog.renew(SESSION, time(10), time(490)).is_err());
    assert_eq!(watchdog.lease(), original);
    watchdog
        .renew(SESSION, time(25), time(80))
        .expect("bounded renewal");
    assert_eq!(watchdog.lease().valid_until(), time(80));
    assert!(watchdog.renew(SESSION, time(24), time(90)).is_err());
    device
        .advance_to(time(50))
        .expect("original lease boundary");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("renewal retained"),
        JointWatchdogStatus::Armed
    );
    device.advance_to(time(80)).expect("new expiry");
    watchdog
        .supervise(&mut device, &mut primary)
        .expect("expired renewed session");
    assert!(matches!(
        watchdog.renew(SESSION, time(81), time(100)),
        Err(JointWatchdogError::Latched)
    ));
    assert_eq!(watchdog.lease().valid_until(), time(80));
}

#[test]
fn stop_deadline_reports_unverified_stop_without_fabricating_stationary_evidence() {
    let (mut device, mut primary, mut watchdog) = prepared(100);
    device.advance_to(time(50)).expect("lease expires");
    watchdog
        .supervise(&mut device, &mut primary)
        .expect("Stop queued");
    device
        .advance_to(time(70))
        .expect("physical Stop but completion not routed");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("stop deadline detected"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    assert!(watchdog.stop().expect("stop").completion().is_none());
    assert!(watchdog.stop().expect("stop").receipt(time(71)).is_err());
}

#[test]
fn expired_reserved_token_is_never_recreated_after_submission_failure() {
    let (mut device, mut primary, mut watchdog) = prepared(100);
    device
        .advance_to(time(600))
        .expect("severe host cadence loss");
    assert!(matches!(
        watchdog.supervise(&mut device, &mut primary),
        Err(JointWatchdogError::Submission(_))
    ));
    assert!(watchdog.cause().is_some());
    assert!(watchdog.stop().is_none());
    assert!(matches!(
        watchdog.supervise(&mut device, &mut primary),
        Err(JointWatchdogError::StopUnavailable)
    ));
    assert!(
        matches!(device.poll_completion().expect("only primary result"), Some(JointDeviceCompletion::Failed { action_id, .. }) if action_id == ActionId::from_u128(100))
    );
    assert_eq!(
        device.poll_completion().expect("no invented Stop write"),
        None
    );
}

#[test]
fn invalid_stop_binding_budget_and_scope_are_rejected_before_primary_submission() {
    let primary = command(JointAction::Stop, 110, 0, 500).evidence();
    let lease = SessionLease::new(SESSION, time(0), time(50)).expect("lease");
    for (stop, budget) in [
        (
            command(JointAction::Stop, 110, 0, 500),
            Duration::from_millis(20),
        ),
        (
            command(JointAction::Velocity(JointVelocity::ZERO), 111, 0, 500),
            Duration::from_millis(20),
        ),
        (
            command(JointAction::Stop, 111, 0, 60),
            Duration::from_millis(20),
        ),
        (command(JointAction::Stop, 111, 0, 500), Duration::ZERO),
    ] {
        assert!(
            JointExecutionWatchdog::new(
                primary,
                stop,
                lease,
                budget,
                flight_verifier(),
                Duration::from_millis(100)
            )
            .is_err()
        );
    }
    let (mut device, _primary, mut watchdog) = prepared(100);
    let mut other_device = sim();
    let mut unrelated = JointCommandFlight::submit(
        &mut other_device,
        command(JointAction::Stop, 999, 0, 500),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(100),
    )
    .expect("other flight");
    assert!(matches!(
        watchdog.supervise(&mut device, &mut unrelated),
        Err(JointWatchdogError::PrimaryBinding)
    ));
    assert_eq!(watchdog.cause(), None);
    assert!(watchdog.stop().is_none());
}

#[test]
fn renewal_and_missing_ack_do_not_extend_command_holding_deadline() {
    let (mut device, mut primary, mut watchdog) = prepared(400);
    watchdog
        .renew(SESSION, time(25), time(300))
        .expect("longer session");
    assert_eq!(watchdog.holding_deadline(), time(100));
    device.advance_to(time(1)).expect("movement dispatch");
    // Leave the real ACK queued: safety supervision cannot wait on evidence traffic.
    device
        .advance_to(time(99))
        .expect("before holding boundary");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("armed"),
        JointWatchdogStatus::Armed
    );
    device.advance_to(time(100)).expect("holding boundary");
    assert!(matches!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("stop requested"),
        JointWatchdogStatus::Stopping(_)
    ));
    let cause = watchdog.cause();
    assert_eq!(
        cause,
        Some(JointWatchdogCause::HoldingDeadline {
            deadline: time(100),
            detected_at: time(100),
        })
    );
    assert!(watchdog.renew(SESSION, time(100), time(350)).is_err());
    assert!(watchdog.stop().expect("stop").receipt(time(100)).is_err());
    device
        .advance_to(time(101))
        .expect("independent stop dispatch");
    finish_stop(&mut device, &mut primary, &mut watchdog, 101);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("verified stop"),
        JointWatchdogStatus::Stopped
    );
    assert_eq!(watchdog.cause(), cause);
    assert!(device.poll_completion().expect("one stop only").is_none());
}

#[test]
fn holding_interval_rejects_zero_and_time_consumed_before_authorization() {
    for (used, hold) in [(0, 0), (10, 10), (11, 10)] {
        let token = command(JointAction::Stop, 140, used, 500);
        let result = JointExecutionWatchdog::new(
            token.evidence(),
            command(JointAction::Stop, 141, used, 500),
            SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(hold),
        );
        assert!(matches!(
            result,
            Err(kinetra_runtime::JointWatchdogConfigError::HoldingInterval)
        ));
    }
}

#[test]
fn primary_admission_rejects_expired_lease_or_holding_before_queueing() {
    for (lease_end, hold, entered) in [(50, 100, 50), (100, 50, 50), (50, 100, 51)] {
        let mut device = sim();
        let token = command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            150,
            0,
            500,
        );
        let mut watchdog = JointExecutionWatchdog::new(
            token.evidence(),
            command(JointAction::Stop, 151, 0, 500),
            SessionLease::new(SESSION, time(0), time(lease_end)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(hold),
        )
        .expect("prepared before expiry");
        device.advance_to(time(entered)).expect("admission delayed");
        assert!(matches!(
            watchdog.submit_primary(
                &mut device,
                token,
                JointVerificationGoal::Stopped,
                time(200)
            ),
            Err(JointWatchdogError::Submission(
                kinetra_runtime::JointSubmissionError::Contract(
                    kinetra_runtime::JointFlightError::AdmissionExpired
                )
            ))
        ));
        device
            .advance_to(time(entered + 1))
            .expect("would dispatch queued work");
        assert!(
            device
                .poll_completion()
                .expect("no command queued")
                .is_none()
        );
        assert_eq!(
            device.observe().expect("stationary").velocity(),
            JointVelocity::ZERO
        );
        assert!(watchdog.stop().is_none());
    }
}

#[test]
fn primary_admission_checks_binding_and_rejects_repeated_submission() {
    let mut device = sim();
    let token = command(JointAction::Stop, 160, 0, 500);
    let mut watchdog = JointExecutionWatchdog::new(
        token.evidence(),
        command(JointAction::Stop, 161, 0, 500),
        SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
        Duration::from_millis(20),
        flight_verifier(),
        Duration::from_millis(100),
    )
    .expect("watchdog");
    assert!(matches!(
        watchdog.submit_primary(
            &mut device,
            command(JointAction::Stop, 162, 0, 500),
            JointVerificationGoal::Stopped,
            time(100)
        ),
        Err(JointWatchdogError::PrimaryBinding)
    ));
    device.advance_to(time(49)).expect("last live millisecond");
    let primary = watchdog
        .submit_primary(
            &mut device,
            token,
            JointVerificationGoal::Stopped,
            time(100),
        )
        .expect("live admission");
    assert_eq!(primary.submitted_at(), time(49));
    assert!(matches!(
        watchdog.submit_primary(
            &mut device,
            command(JointAction::Stop, 160, 0, 500),
            JointVerificationGoal::Stopped,
            time(100)
        ),
        Err(JointWatchdogError::PrimaryAlreadySubmitted)
    ));
    device.advance_to(time(50)).expect("physical write");
    assert!(device.poll_completion().expect("single ACK").is_some());
    assert!(
        device
            .poll_completion()
            .expect("no second command")
            .is_none()
    );
}

#[test]
fn supervising_an_existing_flight_prevents_later_duplicate_primary_admission() {
    let mut device = sim();
    let token = command(JointAction::Stop, 180, 0, 500);
    let mut watchdog = JointExecutionWatchdog::new(
        token.evidence(),
        command(JointAction::Stop, 181, 0, 500),
        SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
        Duration::from_millis(20),
        flight_verifier(),
        Duration::from_millis(100),
    )
    .expect("watchdog");
    let mut primary = JointCommandFlight::submit(
        &mut device,
        token,
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(100),
    )
    .expect("lower-level flight");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("bound flight"),
        JointWatchdogStatus::Armed
    );
    assert!(matches!(
        watchdog.submit_primary(
            &mut device,
            command(JointAction::Stop, 180, 0, 500),
            JointVerificationGoal::Stopped,
            time(100),
        ),
        Err(JointWatchdogError::PrimaryAlreadySubmitted)
    ));
}

#[test]
fn queued_primary_cannot_cross_lease_or_holding_deadline_at_physical_write() {
    for (lease_end, hold, written_at) in
        [(50, 100, 49), (50, 100, 50), (100, 50, 50), (50, 100, 51)]
    {
        let mut device = sim();
        let token = command(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            190,
            0,
            500,
        );
        let mut watchdog = JointExecutionWatchdog::new(
            token.evidence(),
            command(JointAction::Stop, 191, 0, 500),
            SessionLease::new(SESSION, time(0), time(lease_end)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(hold),
        )
        .expect("watchdog");
        let mut primary = watchdog
            .submit_primary(
                &mut device,
                token,
                JointVerificationGoal::Stopped,
                time(200),
            )
            .expect("accepted while live");
        assert_eq!(primary.dispatch_before(), time(50));
        watchdog
            .renew(SESSION, time(10), time(300))
            .expect("renew session only");
        device
            .advance_to(time(written_at))
            .expect("delayed physical handoff");
        JointCompletionRouter::new(DEVICE)
            .route_one(&mut device, &mut primary, None)
            .expect("route exact result");
        if written_at < 50 {
            assert!(matches!(
                primary.completion(),
                Some(JointDeviceCompletion::Acknowledged(_))
            ));
            assert_eq!(
                device.observe().expect("motion").velocity(),
                JointVelocity::new(0.5).expect("speed")
            );
        } else {
            assert!(
                matches!(primary.completion(), Some(JointDeviceCompletion::Failed {
                action_id, detected_at, reason: JointDeviceFailure::Expired,
            }) if action_id == ActionId::from_u128(190) && detected_at == time(written_at))
            );
            assert_eq!(
                device.observe().expect("no motion").velocity(),
                JointVelocity::ZERO
            );
            assert!(primary.receipt(time(written_at)).is_err());
            assert!(matches!(
                watchdog
                    .supervise(&mut device, &mut primary)
                    .expect("independent stop"),
                JointWatchdogStatus::Stopping(_)
            ));
            device
                .advance_to(time(written_at + 1))
                .expect("stop has its own live deadline");
            finish_stop(&mut device, &mut primary, &mut watchdog, written_at + 1);
            assert_eq!(
                watchdog
                    .supervise(&mut device, &mut primary)
                    .expect("stop verified"),
                JointWatchdogStatus::Stopped
            );
        }
    }
}

#[test]
fn forged_ack_after_bound_dispatch_window_is_rejected_without_losing_real_failure() {
    let (mut device, mut primary, _watchdog) = prepared(200);
    let evidence = primary.evidence();
    let ack = kinetra_core::DeviceDispatchAck::new(
        DEVICE,
        evidence.subject().execution_id(),
        evidence.subject().intent_id(),
        evidence.action_id(),
        time(50),
        time(50),
    )
    .expect("well-formed but outside window");
    assert!(matches!(
        primary.accept_completion(JointDeviceCompletion::Acknowledged(ack), time(50)),
        Err(kinetra_runtime::JointFlightError::Expired)
    ));
    assert!(primary.completion().is_none());
    device.advance_to(time(50)).expect("actual expired handoff");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, None)
        .expect("real failure retained");
    assert_eq!(primary.phase(), JointFlightPhase::Failed);
}

#[test]
fn command_record_retains_effective_permit_cutoff_and_exact_action() {
    for action in [
        JointAction::Stop,
        JointAction::Velocity(JointVelocity::ZERO),
        JointAction::Velocity(JointVelocity::new(-0.5).expect("signed speed")),
    ] {
        let mut device = sim();
        let token = command(action, 210, 0, 20);
        let evidence = token.evidence();
        let mut watchdog = JointExecutionWatchdog::new(
            evidence,
            command(JointAction::Stop, 211, 0, 500),
            SessionLease::new(SESSION, time(0), time(50)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(100),
        )
        .expect("watchdog");
        let mut primary = watchdog
            .submit_primary(
                &mut device,
                token,
                JointVerificationGoal::Stopped,
                time(200),
            )
            .expect("admitted");
        let record = primary.command_evidence();
        assert_eq!(record.action(), action);
        assert_eq!(record.permit(), evidence);
        assert_eq!(record.dispatch_before(), time(20));
        device.advance_to(time(20)).expect("exclusive deadline");
        JointCompletionRouter::new(DEVICE)
            .route_one(&mut device, &mut primary, None)
            .expect("route rejection");
        assert!(matches!(
            primary.completion(),
            Some(JointDeviceCompletion::Failed {
                reason: JointDeviceFailure::Expired,
                ..
            })
        ));
        assert_eq!(primary.command_evidence(), record);
        assert_eq!(
            device.observe().expect("no write").velocity(),
            JointVelocity::ZERO
        );
    }
}
