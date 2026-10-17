use super::*;
use crate::joint::tests::{DEVICE, time, token};
use kinetra_core::{ActionId, DeviceDispatchAck, JointDeviceFailure, JointVelocity};
const SESSION: SessionId = SessionId::from_u128(33);
fn pair() -> (JointControlExchange, JointIoExchange) {
    joint_owner_exchange(DEVICE, SESSION, time(0), Duration::from_nanos(30)).unwrap()
}
fn moving() -> JointAction {
    JointAction::Velocity(JointVelocity::new(0.2).unwrap())
}
#[test]
fn unique_stop_and_completions_cross_a_real_owner_thread() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(8, moving()), time(90), || Ok(time(4)))
        .unwrap();
    assert_eq!(
        control.submit(token(9, moving()), time(90), || Ok(time(4))),
        Err(JointExchangeError::Mailbox(JointMailboxError::Busy))
    );
    control
        .submit(token(10, JointAction::Stop), time(90), || Ok(time(5)))
        .unwrap();
    let (sent, received) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let request = owner.take_next(|| Ok(time(6))).unwrap().unwrap();
        let evidence = request.evidence();
        assert_eq!(evidence.action(), JointAction::Stop);
        assert_eq!(
            owner
                .check_io(evidence, JointOwnerHandoff::Unstarted, || Ok(time(7)))
                .unwrap(),
            JointIoAdmission::Allowed {
                sampled_at: time(7)
            }
        );
        let (permit, _) = request.into_parts();
        let dispatched = permit.authorize_dispatch(time(7)).unwrap();
        let ack = DeviceDispatchAck::new(
            DEVICE,
            dispatched.subject().execution_id(),
            dispatched.subject().intent_id(),
            dispatched.action_id(),
            time(7),
            time(8),
        )
        .unwrap();
        owner
            .complete(JointDeviceCompletion::Acknowledged(ack), || Ok(time(9)))
            .unwrap();
        sent.send(ack).unwrap();
    });
    let ack = received.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
    assert_eq!(
        control.poll_completion().unwrap(),
        Some(JointDeviceCompletion::Superseded {
            action_id: ActionId::from_u128(8),
            superseded_at: time(5)
        })
    );
    assert_eq!(
        control.poll_completion().unwrap(),
        Some(JointDeviceCompletion::Acknowledged(ack))
    );
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
}
#[test]
fn contention_never_queries_clock_or_accepts_a_request() {
    let (mut control, mut owner) = pair();
    let shared = Arc::clone(&owner.shared);
    let guard = shared.mailbox.try_lock().unwrap();
    assert_eq!(
        control.submit(token(8, moving()), time(90), || panic!(
            "clock before custody"
        )),
        Err(JointExchangeError::Contended)
    );
    assert!(matches!(
        owner.take_next(|| panic!("contended clock")),
        Err(JointExchangeError::Contended)
    ));
    assert_eq!(
        control.poll_completion(),
        Err(JointExchangeError::Contended)
    );
    drop(guard);
    control
        .submit(token(9, moving()), time(90), || Ok(time(4)))
        .unwrap();
    assert_eq!(
        owner
            .take_next(|| Ok(time(5)))
            .unwrap()
            .unwrap()
            .evidence()
            .permit()
            .action_id(),
        ActionId::from_u128(9)
    );
}
#[test]
fn control_half_loss_rejects_queued_motion_and_background_reads_at_real_detection_sample() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(8, moving()), time(90), || Ok(time(4)))
        .unwrap();
    let shared = Arc::clone(&control.shared);
    drop(control);
    assert_eq!(
        owner.check_background(|| Ok(time(5))).unwrap(),
        JointIoAdmission::Denied {
            sampled_at: time(5)
        }
    );
    assert!(owner.take_next(|| Ok(time(6))).unwrap().is_none());
    let mut q = shared.access().unwrap();
    assert_eq!(
        q.mailbox.session_fault(),
        Some(JointOwnerSessionFault::Revoked {
            revoked_at: time(5)
        })
    );
    assert_eq!(
        q.mailbox.poll_completion(),
        Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(8),
            detected_at: time(5),
            reason: JointDeviceFailure::Rejected
        })
    );
    assert!(q.mailbox.poll_completion().is_none());
}
#[test]
fn control_half_loss_keeps_independently_authorized_reserved_stop_eligible() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(10, JointAction::Stop), time(90), || Ok(time(4)))
        .unwrap();
    drop(control);
    let request = owner.take_next(|| Ok(time(5))).unwrap().unwrap();
    assert_eq!(
        owner
            .check_io(request.evidence(), JointOwnerHandoff::Unstarted, || Ok(
                time(6)
            ))
            .unwrap(),
        JointIoAdmission::Allowed {
            sampled_at: time(6)
        }
    );
    assert_eq!(
        owner.check_background(|| Ok(time(6))).unwrap(),
        JointIoAdmission::Denied {
            sampled_at: time(6)
        }
    );
}
#[test]
fn poisoned_custody_is_observable_and_never_recovered_or_resubmitted() {
    let (mut control, mut owner) = pair();
    let shared = Arc::clone(&owner.shared);
    let worker = std::thread::spawn(move || {
        let _guard = shared.mailbox.lock().unwrap();
        panic!("injected owner custody panic");
    });
    assert!(worker.join().is_err());
    assert_eq!(
        control.submit(token(8, moving()), time(90), || panic!("poisoned clock")),
        Err(JointExchangeError::Poisoned)
    );
    assert!(matches!(
        owner.take_next(|| panic!("poisoned clock")),
        Err(JointExchangeError::Poisoned)
    ));
    assert_eq!(control.session_fault(), Err(JointExchangeError::Poisoned));
}
#[test]
fn clock_failure_inhibits_session_and_owner_drop_never_fakes_missing_completion() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(8, moving()), time(90), || Ok(time(4)))
        .unwrap();
    assert!(matches!(
        owner.take_next(|| Err(TimeError::Overflow)),
        Err(JointExchangeError::Clock(TimeError::Overflow))
    ));
    assert!(
        matches!(control.session_fault().unwrap(),Some(JointOwnerSessionFault::Clock { last_verified_at,.. }) if last_verified_at==time(4))
    );
    assert_eq!(
        owner.check_background(|| Ok(time(5))).unwrap(),
        JointIoAdmission::Denied {
            sampled_at: time(5)
        }
    );
    let result = control.poll_completion().unwrap().unwrap();
    assert!(
        matches!(result,JointDeviceCompletion::Failed { action_id,detected_at,reason:JointDeviceFailure::Rejected } if action_id==ActionId::from_u128(8) && detected_at==time(5))
    );
    drop(owner);
    assert_eq!(
        control.submit(token(10, JointAction::Stop), time(90), || panic!(
            "closed clock"
        )),
        Err(JointExchangeError::Closed)
    );
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
}

#[test]
fn disappeared_owner_keeps_taken_action_uncertain_without_synthetic_completion() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(8, moving()), time(90), || Ok(time(4)))
        .unwrap();
    let _taken = owner.take_next(|| Ok(time(5))).unwrap().unwrap();
    drop(owner);
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
    assert_eq!(
        control.heartbeat(|| panic!("closed heartbeat clock")),
        Err(JointExchangeError::Closed)
    );
    assert_eq!(control.session_fault().unwrap(), None);
}

#[test]
fn admission_closure_preserves_live_completion_poll_until_settlement_finishes() {
    let (mut control, owner) = pair();
    owner.close_admission();
    assert_eq!(
        control.submit(token(8, moving()), time(90), || panic!(
            "closed admission clock"
        )),
        Err(JointExchangeError::Closed)
    );
    assert_eq!(
        control.heartbeat(|| panic!("closed heartbeat clock")),
        Err(JointExchangeError::Closed)
    );
    assert_eq!(control.poll_completion().unwrap(), None);
    owner.finish_settlement();
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
}

#[test]
fn closed_native_admission_denies_background_and_previously_taken_reserved_stop() {
    let (mut control, mut owner) = pair();
    control
        .submit(token(8, JointAction::Stop), time(90), || Ok(time(4)))
        .unwrap();
    let command = owner.take_next(|| Ok(time(5))).unwrap().unwrap().evidence();
    owner.close_admission();
    assert_eq!(
        owner.check_background(|| Ok(time(6))).unwrap(),
        JointIoAdmission::Denied {
            sampled_at: time(6)
        }
    );
    assert_eq!(
        owner
            .check_io(command, JointOwnerHandoff::Unstarted, || Ok(time(7)))
            .unwrap(),
        JointIoAdmission::Denied {
            sampled_at: time(7)
        }
    );
    assert_eq!(control.poll_completion().unwrap(), None);
}
