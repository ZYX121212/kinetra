use super::tests::{DEVICE, command, flight_verifier, sim, time};
use super::*;
use kinetra_core::{CancellationReason, JointState, SessionId, StateSourceId, StateVersion};
use kinetra_runtime::{
    JointCommandFlight, JointCompletionRouter, JointExecutionWatchdog, JointFlightPhase,
    JointVerificationGoal, JointWatchdogCause, JointWatchdogStatus, SessionLease,
};

const SESSION: SessionId = SessionId::from_u128(44);

fn prepared(direction: f64) -> (SimJoint, JointCommandFlight, JointExecutionWatchdog) {
    let mut device = sim();
    let token = command(
        JointAction::Velocity(JointVelocity::new(direction * 0.5).expect("speed")),
        210,
        0,
        500,
    );
    let mut watchdog = JointExecutionWatchdog::new(
        token.evidence(),
        command(JointAction::Stop, 211, 0, 500),
        SessionLease::new(SESSION, time(0), time(200)).expect("lease"),
        Duration::from_millis(20),
        flight_verifier(),
        Duration::from_millis(100),
    )
    .expect("watchdog");
    let mut primary = watchdog
        .submit_primary(
            &mut device,
            token,
            JointVerificationGoal::Arrive(JointAngle::new(direction * 0.025).expect("target")),
            time(150),
        )
        .expect("primary");
    device.advance_to(time(1)).expect("write");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, None)
        .expect("ACK");
    device.advance_to(time(51)).expect("at target while moving");
    primary
        .observe(state(&device, 2, 90), time(51))
        .expect("moving proof");
    (device, primary, watchdog)
}

fn state(device: &SimJoint, version: u64, until: u64) -> JointState {
    JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(version),
        time(until),
    )
    .expect("state")
}

fn finish(
    device: &mut SimJoint,
    primary: &mut JointCommandFlight,
    watchdog: &mut JointExecutionWatchdog,
    at: u64,
) {
    device.advance_to(time(at)).expect("Stop write");
    JointCompletionRouter::new(DEVICE)
        .route_one(device, primary, watchdog.stop_mut())
        .expect("Stop ACK");
    watchdog
        .stop_mut()
        .expect("Stop")
        .observe(state(device, 3, 90), time(at))
        .expect("new measured proof");
}

#[test]
fn target_feedback_automatically_stops_and_settles_both_directions_once() {
    for direction in [-1.0, 1.0] {
        let (mut device, mut primary, mut watchdog) = prepared(direction);
        assert!(
            primary.receipt(time(51)).is_err(),
            "moving arrival cannot finish"
        );
        assert!(matches!(
            watchdog
                .supervise(&mut device, &mut primary)
                .expect("automatic Stop"),
            JointWatchdogStatus::Stopping(_)
        ));
        assert_eq!(watchdog.cause(), None);
        assert_eq!(watchdog.stop().expect("Stop").deadline(), time(71));
        assert!(matches!(
            watchdog
                .supervise(&mut device, &mut primary)
                .expect("no duplicate"),
            JointWatchdogStatus::Stopping(_)
        ));
        finish(&mut device, &mut primary, &mut watchdog, 52);
        let receipt = watchdog
            .stop()
            .expect("Stop")
            .receipt(time(52))
            .expect("arrival proof");
        assert_eq!(
            receipt.action_evidence().action_id(),
            kinetra_core::ActionId::from_u128(211)
        );
        assert_eq!(
            watchdog
                .supervise(&mut device, &mut primary)
                .expect("normal completion"),
            JointWatchdogStatus::Completed
        );
        device.advance_to(time(600)).expect("after every deadline");
        assert_eq!(
            watchdog
                .cancel(
                    &mut device,
                    &mut primary,
                    SESSION,
                    CancellationReason::CallerRequested
                )
                .expect("settled"),
            JointWatchdogStatus::Completed
        );
        assert!(device.poll_completion().expect("no extra Stop").is_none());
        assert_eq!(watchdog.cause(), None);
    }
}

#[test]
fn stopping_outside_target_tolerance_times_out_without_normal_completion() {
    let (mut device, mut primary, mut watchdog) = prepared(1.0);
    watchdog
        .supervise(&mut device, &mut primary)
        .expect("automatic Stop");
    finish(&mut device, &mut primary, &mut watchdog, 56);
    assert!(watchdog.stop().expect("Stop").receipt(time(56)).is_err());
    device
        .advance_to(time(71))
        .expect("Stop completion deadline");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("failed arrival"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    assert!(matches!(
        watchdog.cause(),
        Some(JointWatchdogCause::CompletionDeadline(_))
    ));
    assert_eq!(
        device
            .observe()
            .expect("physically stopped, wrong target")
            .velocity(),
        JointVelocity::ZERO
    );
}

#[test]
fn cancellation_during_arrival_stop_remains_cancelled_after_verified_stopping() {
    let (mut device, mut primary, mut watchdog) = prepared(1.0);
    watchdog
        .supervise(&mut device, &mut primary)
        .expect("normal Stop begins");
    watchdog
        .cancel(
            &mut device,
            &mut primary,
            SESSION,
            CancellationReason::CallerRequested,
        )
        .expect("cancel while stopping");
    finish(&mut device, &mut primary, &mut watchdog, 52);
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("verified stop after cancellation"),
        JointWatchdogStatus::Stopped
    );
    assert!(matches!(
        watchdog.cause(),
        Some(JointWatchdogCause::Cancelled { .. })
    ));
    assert!(device.poll_completion().expect("one Stop").is_none());
}

#[test]
fn stale_target_feedback_does_not_start_normal_arrival_stop() {
    let (mut device, mut primary, mut watchdog) = prepared(1.0);
    device
        .advance_to(time(90))
        .expect("retained target sample is stale");
    assert_eq!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("no fresh arrival"),
        JointWatchdogStatus::Armed
    );
    assert!(watchdog.stop().is_none());
    device
        .advance_to(time(100))
        .expect("holding deadline still enforced");
    assert!(matches!(
        watchdog
            .supervise(&mut device, &mut primary)
            .expect("fault Stop"),
        JointWatchdogStatus::Stopping(_)
    ));
    assert!(matches!(
        watchdog.cause(),
        Some(JointWatchdogCause::HoldingDeadline { .. })
    ));
}

#[test]
fn missed_arrival_stop_deadline_precedes_later_cancellation_and_still_allows_safe_write() {
    let (mut device, mut primary, mut watchdog) = prepared(1.0);
    watchdog
        .supervise(&mut device, &mut primary)
        .expect("normal Stop queued");
    device
        .advance_to(time(71))
        .expect("late Stop still executes under its independent reserve");
    JointCompletionRouter::new(DEVICE)
        .route_one(&mut device, &mut primary, watchdog.stop_mut())
        .expect("late ACK retained");
    assert_eq!(
        watchdog
            .cancel(
                &mut device,
                &mut primary,
                SESSION,
                CancellationReason::CallerRequested
            )
            .expect("timeout wins"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    assert!(
        matches!(watchdog.cause(), Some(JointWatchdogCause::CompletionDeadline(timeout)) if timeout.deadline() == time(71) && timeout.action_id() == watchdog.stop().expect("timed out Stop").evidence().action_id())
    );
    assert_eq!(
        device.observe().expect("physically stopped").velocity(),
        JointVelocity::ZERO
    );
    assert!(watchdog.stop().expect("Stop").receipt(time(71)).is_err());
}
