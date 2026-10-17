use super::*;
use crate::joint::tests::{DEVICE, time, token};
use crate::{JointIoAdmission, JointOwnerHandoff, joint_owner_exchange};
use kinetra_core::{ClockDomain, JointAngle, JointCurrent, JointVelocity, SessionId, StateVersion};
use std::{rc::Rc, sync::Arc};
const SOURCE: StateSourceId = StateSourceId::from_u128(44);
#[test]
fn configured_source_rejects_first_wrong_publication_before_any_cache_read() {
    let (control, mut owner) = pair();
    let shared = Arc::clone(&owner.shared);
    let now = Rc::new(Cell::new(1));
    let clock = Rc::clone(&now);
    let mut device = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    let wrong = JointState::new(
        state(2, 1, 30).observation(),
        StateSourceId::from_u128(55),
        StateVersion::new(1),
        time(30),
    )
    .unwrap();
    let expected = JointEndpointError::Feedback(JointFeedbackError::Identity);
    assert_eq!(
        owner.publish_feedback(wrong, healthy(2), || Ok(time(3))),
        Err(expected)
    );
    assert!(shared.access().unwrap().feedback.is_none());
    assert_eq!(
        owner.publish_feedback(state(4, 2, 30), healthy(4), || Ok(time(5))),
        Err(expected)
    );
    assert!(matches!(
        owner.check_background(|| Ok(time(6))).unwrap(),
        JointIoAdmission::Denied { .. }
    ));
    now.set(7);
    assert_eq!(device.submit(token(8, moving())), Err(expected));
    now.set(8);
    device.submit(token(9, JointAction::Stop)).unwrap();
    let request = owner.take_next(|| Ok(time(9))).unwrap().unwrap();
    assert!(matches!(
        owner
            .check_io(request.evidence(), JointOwnerHandoff::Unstarted, || Ok(
                time(10)
            ))
            .unwrap(),
        JointIoAdmission::Allowed { .. }
    ));
    assert_eq!(
        shared.access().unwrap().feedback_fault,
        Some(JointFeedbackError::Identity)
    );
}
fn state(n: u64, version: u64, until: u64) -> JointState {
    JointState::new(
        JointObservation::new(
            DEVICE,
            time(n),
            JointAngle::new(0.1).unwrap(),
            JointVelocity::new(0.0).unwrap(),
            JointCurrent::new(0.2).unwrap(),
        ),
        SOURCE,
        StateVersion::new(version),
        time(until),
    )
    .unwrap()
}
fn healthy(n: u64) -> Health {
    Health::new(HealthStatus::Healthy, time(n))
}
fn moving() -> JointAction {
    JointAction::Velocity(JointVelocity::new(0.1).unwrap())
}
fn pair() -> (JointControlExchange, JointIoExchange) {
    joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap()
}
#[test]
fn cached_endpoint_preserves_source_versions_and_original_times_without_fake_ack() {
    let (control, mut owner) = pair();
    let n = Rc::new(Cell::new(1));
    let clock = Rc::clone(&n);
    let mut device = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    assert_eq!(device.health(), Health::new(HealthStatus::Unknown, time(1)));
    assert_eq!(
        device.observe(),
        Err(JointEndpointError::Feedback(JointFeedbackError::Missing))
    );
    assert_eq!(device.fault(), None);
    owner
        .publish_feedback(state(2, 1, 30), healthy(3), || Ok(time(4)))
        .unwrap();
    n.set(5);
    let cached = device.cached_feedback().unwrap();
    assert_eq!(cached.state(), state(2, 1, 30));
    assert_eq!(cached.health(), healthy(3));
    assert_eq!(cached.published_at(), time(4));
    assert_eq!(device.observe().unwrap().observed_at(), time(2));
    assert_eq!(device.health(), healthy(3));
    device.submit_before(token(8, moving()), time(90)).unwrap();
    assert_eq!(device.poll_completion().unwrap(), None);
    let request = owner.take_next(|| Ok(time(6))).unwrap().unwrap();
    assert_eq!(
        request.evidence().permit().action_id(),
        kinetra_core::ActionId::from_u128(8)
    );
    assert_eq!(device.poll_completion().unwrap(), None);
}
#[test]
fn stale_cache_cannot_be_renewed_by_heartbeat_or_new_publication_and_stop_remains_eligible() {
    let (control, mut owner) = pair();
    owner
        .publish_feedback(state(2, 1, 12), healthy(2), || Ok(time(3)))
        .unwrap();
    let n = Rc::new(Cell::new(4));
    let clock = Rc::clone(&n);
    let mut device = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_nanos(50),
        Duration::from_nanos(50),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    n.set(12);
    assert_eq!(
        device.observe(),
        Err(JointEndpointError::Feedback(JointFeedbackError::Stale))
    );
    assert_eq!(
        device.health(),
        Health::new(HealthStatus::Unhealthy, time(12))
    );
    device.heartbeat().unwrap();
    assert_eq!(
        owner.publish_feedback(state(13, 2, 30), healthy(13), || Ok(time(14))),
        Err(JointEndpointError::Feedback(JointFeedbackError::Stale))
    );
    n.set(15);
    assert_eq!(
        device.submit(token(8, moving())),
        Err(JointEndpointError::Feedback(JointFeedbackError::Stale))
    );
    device.submit(token(9, JointAction::Stop)).unwrap();
    let request = owner.take_next(|| Ok(time(16))).unwrap().unwrap();
    assert_eq!(request.evidence().action(), JointAction::Stop);
    assert_eq!(device.fault(), Some(JointFeedbackError::Stale));
}
#[test]
fn independent_acquisition_and_health_age_bounds_are_half_open() {
    for health_old in [false, true] {
        let (control, mut owner) = pair();
        owner
            .publish_feedback(
                state(if health_old { 4 } else { 2 }, 1, 80),
                healthy(if health_old { 2 } else { 4 }),
                || Ok(time(5)),
            )
            .unwrap();
        let n = Rc::new(Cell::new(6));
        let clock = Rc::clone(&n);
        let device = JointExchangeDevice::new(
            control,
            SOURCE,
            Duration::from_nanos(10),
            Duration::from_nanos(10),
            move || Ok(time(clock.get())),
        )
        .unwrap();
        n.set(11);
        assert!(device.observe().is_ok());
        n.set(12);
        assert_eq!(
            device.observe(),
            Err(JointEndpointError::Feedback(JointFeedbackError::Stale))
        );
    }
}
#[test]
fn invalid_publication_retains_first_fault_and_prior_source_evidence() {
    for case in 0..6 {
        let (mut control, mut owner) = pair();
        owner
            .publish_feedback(state(2, 1, 30), healthy(2), || Ok(time(3)))
            .unwrap();
        let bad = match case {
            0 => state(2, 1, 40), // equal acquisition cannot extend validity
            1 => state(4, 1, 40), // later acquisition needs a greater version
            2 => JointState::new(
                state(4, 2, 40).observation(),
                StateSourceId::from_u128(55),
                StateVersion::new(2),
                time(40),
            )
            .unwrap(),
            3 => state(1, 2, 40),
            4 => state(6, 2, 40), // future acquisition at publication
            _ => state(4, 2, 5),  // exclusive expiry at publication
        };
        let error = owner
            .publish_feedback(bad, healthy(4), || Ok(time(5)))
            .unwrap_err();
        assert!(matches!(error, JointEndpointError::Feedback(_)));
        assert_eq!(
            owner.publish_feedback(state(6, 3, 40), healthy(6), || Ok(time(7))),
            Err(error)
        );
        let shared = Arc::clone(&control.shared);
        assert_eq!(
            shared.access().unwrap().feedback.unwrap().state(),
            state(2, 1, 30)
        );
        // Reserved Stop remains independent of failed cached feedback.
        control
            .submit(token(9, JointAction::Stop), time(90), || Ok(time(8)))
            .unwrap();
        let command = owner.take_next(|| Ok(time(9))).unwrap().unwrap().evidence();
        assert!(matches!(
            owner
                .check_io(command, JointOwnerHandoff::Unstarted, || Ok(time(10)))
                .unwrap(),
            JointIoAdmission::Allowed { .. }
        ));
    }
}
#[test]
fn owner_loss_contention_and_clock_failure_do_not_relabel_healthy_cache() {
    let (control, mut owner) = pair();
    owner
        .publish_feedback(state(2, 1, 40), healthy(2), || Ok(time(3)))
        .unwrap();
    let n = Rc::new(Cell::new(4));
    let clock = Rc::clone(&n);
    let device = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_nanos(30),
        Duration::from_nanos(30),
        move || {
            if clock.get() == 99 {
                Err(TimeError::Overflow)
            } else {
                Ok(time(clock.get()))
            }
        },
    )
    .unwrap();
    let shared = Arc::clone(&device.control.shared);
    let guard = shared.mailbox.try_lock().unwrap();
    n.set(5);
    assert_eq!(device.health(), Health::new(HealthStatus::Unknown, time(4)));
    assert_eq!(
        device.observe(),
        Err(JointEndpointError::Exchange(JointExchangeError::Contended))
    );
    drop(guard);
    n.set(99);
    assert_eq!(device.health(), Health::new(HealthStatus::Unknown, time(4)));
    assert!(matches!(
        owner.check_background(|| Ok(time(6))).unwrap(),
        JointIoAdmission::Denied { .. }
    ));
    assert!(
        matches!(device.session_fault().unwrap(), Some(crate::JointOwnerSessionFault::Clock {last_verified_at, error: TimeError::Overflow}) if last_verified_at==time(4))
    );
    n.set(7);
    drop(owner);
    assert_eq!(
        device.observe(),
        Err(JointEndpointError::Exchange(JointExchangeError::Closed))
    );
    assert_eq!(device.health(), Health::new(HealthStatus::Unknown, time(7)));
}
#[test]
fn wrong_endpoint_source_and_nonhealthy_owner_health_inhibit_velocity() {
    for wrong_source in [false, true] {
        let (control, mut owner) = pair();
        owner
            .publish_feedback(
                state(2, 1, 40),
                Health::new(
                    if wrong_source {
                        HealthStatus::Healthy
                    } else {
                        HealthStatus::Unhealthy
                    },
                    time(2),
                ),
                || Ok(time(3)),
            )
            .unwrap();
        let mut device = JointExchangeDevice::new(
            control,
            if wrong_source {
                StateSourceId::from_u128(55)
            } else {
                SOURCE
            },
            Duration::from_nanos(30),
            Duration::from_nanos(30),
            || Ok(time(4)),
        )
        .unwrap();
        assert!(matches!(
            device.submit(token(8, moving())),
            Err(JointEndpointError::Feedback(_))
        ));
        device.submit(token(9, JointAction::Stop)).unwrap();
        assert_eq!(
            owner
                .take_next(|| Ok(time(5)))
                .unwrap()
                .unwrap()
                .evidence()
                .action(),
            JointAction::Stop
        );
    }
}
#[test]
fn invalid_bounds_and_regressed_or_foreign_local_clock_reject_endpoint_startup() {
    let (control, _owner) = pair();
    assert!(matches!(
        JointExchangeDevice::new(
            control,
            SOURCE,
            Duration::ZERO,
            Duration::from_nanos(1),
            || Ok(time(0))
        ),
        Err(JointEndpointError::Limits)
    ));
    let (control, _owner) = pair();
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).unwrap(), 1);
    assert!(matches!(
        JointExchangeDevice::new(
            control,
            SOURCE,
            Duration::from_nanos(1),
            Duration::from_nanos(1),
            || Ok(foreign)
        ),
        Err(JointEndpointError::Exchange(JointExchangeError::Mailbox(_)))
    ));
}

#[test]
fn physical_owner_gate_rechecks_feedback_expiry_without_control_polling() {
    let (control, mut owner) = pair();
    owner
        .publish_feedback(state(2, 1, 8), healthy(2), || Ok(time(3)))
        .unwrap();
    let mut device = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_nanos(30),
        Duration::from_nanos(30),
        || Ok(time(4)),
    )
    .unwrap();
    device.submit(token(8, moving())).unwrap();
    let command = owner.take_next(|| Ok(time(5))).unwrap().unwrap().evidence();
    assert!(matches!(
        owner
            .check_io(command, JointOwnerHandoff::Unstarted, || Ok(time(7)))
            .unwrap(),
        JointIoAdmission::Allowed { .. }
    ));
    assert!(matches!(
        owner
            .check_io(command, JointOwnerHandoff::Started, || Ok(time(8)))
            .unwrap(),
        JointIoAdmission::Denied { .. }
    ));
    assert!(matches!(
        owner.check_background(|| Ok(time(9))).unwrap(),
        JointIoAdmission::Denied { .. }
    ));
    assert_eq!(
        owner.publish_feedback(state(10, 2, 40), healthy(10), || Ok(time(11))),
        Err(JointEndpointError::Feedback(JointFeedbackError::Stale))
    );
}
