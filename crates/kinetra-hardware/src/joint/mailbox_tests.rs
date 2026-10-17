use super::*;
fn mailbox() -> JointOwnerMailbox {
    JointOwnerMailbox::new(DEVICE, time(0)).unwrap()
}
fn moving() -> JointAction {
    JointAction::Velocity(JointVelocity::new(0.2).unwrap())
}
fn failed(id: u128, at: u64) -> JointDeviceCompletion {
    JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(id),
        detected_at: time(at),
        reason: JointDeviceFailure::Transport,
    }
}
#[test]
fn full_ordinary_lane_cannot_consume_reserved_stop_or_overwrite_supersession() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    assert_eq!(
        q.submit(token(9, moving()), time(90), time(4)),
        Err(JointMailboxError::Busy)
    );
    q.submit(token(10, JointAction::Stop), time(90), time(5))
        .unwrap();
    let request = q.take_next(time(6)).unwrap().unwrap();
    assert_eq!(request.evidence().action(), JointAction::Stop);
    assert_eq!(
        request.evidence().permit().action_id(),
        ActionId::from_u128(10)
    );
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Superseded {
            action_id: ActionId::from_u128(8),
            superseded_at: time(5)
        })
    );
    assert!(q.poll_completion().is_none());
    let (unique, cutoff) = request.into_parts();
    let dispatched = unique.authorize_dispatch(time(7)).unwrap();
    let ack = DeviceDispatchAck::new(
        DEVICE,
        dispatched.subject().execution_id(),
        dispatched.subject().intent_id(),
        dispatched.action_id(),
        time(7),
        time(8),
    )
    .unwrap();
    q.complete(JointDeviceCompletion::Acknowledged(ack), time(8))
        .unwrap();
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Acknowledged(ack))
    );
    assert_eq!(cutoff, time(90));
    assert_eq!(
        q.submit(token_at(11, moving(), 5), time(90), time(9)),
        Err(JointMailboxError::Stopped)
    );
    q.submit(token_at(12, moving(), 9), time(90), time(9))
        .unwrap();
}
#[test]
fn stop_does_not_erase_taken_motion_and_has_independent_completion_capacity() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    let _active = q.take_next(time(5)).unwrap().unwrap();
    q.submit(token(10, JointAction::Stop), time(90), time(6))
        .unwrap();
    assert!(q.take_next(time(7)).unwrap().is_none());
    assert!(q.poll_completion().is_none());
    q.complete(failed(8, 8), time(8)).unwrap();
    // Ordinary completion backpressure cannot prevent the reserved Stop transfer.
    let stop = q.take_next(time(9)).unwrap().unwrap();
    assert_eq!(stop.evidence().action(), JointAction::Stop);
    q.complete(failed(10, 10), time(10)).unwrap();
    assert_eq!(q.poll_completion(), Some(failed(8, 8)));
    assert_eq!(q.poll_completion(), Some(failed(10, 10)));
    assert!(q.poll_completion().is_none());
}
#[test]
fn queued_expiry_produces_one_failure_without_handoff_and_preserves_stop_reservation() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(6), time(4)).unwrap();
    assert!(q.take_next(time(6)).unwrap().is_none());
    q.submit(token(10, JointAction::Stop), time(8), time(7))
        .unwrap();
    assert!(q.take_next(time(8)).unwrap().is_none());
    for (id, n) in [(8, 6), (10, 8)] {
        assert_eq!(
            q.poll_completion(),
            Some(JointDeviceCompletion::Failed {
                action_id: ActionId::from_u128(id),
                detected_at: time(n),
                reason: JointDeviceFailure::Expired
            })
        );
    }
    assert!(q.poll_completion().is_none());
}
#[test]
fn invalid_completion_cannot_steal_active_custody_or_overwrite_its_result() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(10), time(4)).unwrap();
    let _active = q.take_next(time(5)).unwrap().unwrap();
    for invalid in [
        failed(9, 6),
        failed(8, 4),
        failed(8, 9),
        JointDeviceCompletion::Superseded {
            action_id: ActionId::from_u128(8),
            superseded_at: time(6),
        },
    ] {
        assert_eq!(
            q.complete(invalid, time(6)),
            Err(JointMailboxError::Completion)
        );
        assert!(q.poll_completion().is_none());
    }
    for (device, execution, intent, dispatched_at) in [
        (2, 6, 7, 7),
        (1, 66, 7, 7),
        (1, 6, 77, 7),
        (1, 6, 7, 4),
        (1, 6, 7, 10),
    ] {
        let ack = DeviceDispatchAck::new(
            DeviceId::from_u128(device),
            ExecutionId::from_u128(execution),
            IntentId::from_u128(intent),
            ActionId::from_u128(8),
            time(dispatched_at),
            time(11),
        )
        .unwrap();
        assert_eq!(
            q.complete(JointDeviceCompletion::Acknowledged(ack), time(11)),
            Err(JointMailboxError::Completion)
        );
    }
    q.complete(failed(8, 12), time(12)).unwrap();
    assert_eq!(
        q.complete(failed(8, 12), time(12)),
        Err(JointMailboxError::NoActive)
    );
    assert_eq!(q.poll_completion(), Some(failed(8, 12)));
}
#[test]
fn clock_rejection_retains_pending_work_and_never_creates_a_completion() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(20), time(4)).unwrap();
    for bad in [
        time(3),
        Timestamp::from_nanos(ClockDomain::monotonic(9).unwrap(), 5),
    ] {
        assert!(matches!(q.take_next(bad), Err(JointMailboxError::Clock(_))));
        assert_eq!(q.last_verified_at(), time(4));
        assert!(q.poll_completion().is_none());
    }
    assert_eq!(
        q.take_next(time(5))
            .unwrap()
            .unwrap()
            .evidence()
            .permit()
            .action_id(),
        ActionId::from_u128(8)
    );
}
#[test]
fn duplicate_action_ids_cannot_cross_ordinary_and_stop_lanes_or_retained_results() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    assert_eq!(
        q.submit(token(8, JointAction::Stop), time(90), time(5)),
        Err(JointMailboxError::Duplicate)
    );
    let _taken = q.take_next(time(6)).unwrap().unwrap();
    assert_eq!(
        q.submit(token(8, JointAction::Stop), time(90), time(6)),
        Err(JointMailboxError::Duplicate)
    );
    q.complete(failed(8, 7), time(7)).unwrap();
    assert_eq!(
        q.submit(token(8, JointAction::Stop), time(90), time(8)),
        Err(JointMailboxError::Duplicate)
    );
    q.submit(token(9, JointAction::Stop), time(90), time(8))
        .unwrap();
}

#[cfg(unix)]
#[test]
fn reserved_stop_flows_through_native_executor_back_to_exact_completion_slot() {
    use crate::{DynamixelId, Xl330Profile, Xl330WriteIo, Xl330WriteTransaction};
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
    };
    let mut q = JointOwnerMailbox::with_session(
        DEVICE,
        time(0),
        SessionId::from_u128(33),
        Duration::from_nanos(30),
    )
    .unwrap();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    q.submit(token(10, JointAction::Stop), time(90), time(5))
        .unwrap();
    let (permitted, cutoff) = q.take_next(time(6)).unwrap().unwrap().into_parts();
    let profile =
        Xl330Profile::new(51, 57_600, 500, 20, Duration::from_millis(100), physical()).unwrap();
    let tx = Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile,
        permitted,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap();
    let (native, mut peer) = UnixStream::pair().unwrap();
    native.set_nonblocking(true).unwrap();
    peer.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    peer.set_write_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut executor = Xl330WriteIo::new(native, tx).unwrap();
    let mut n = 7;
    let mut clock = || {
        let at = time(n);
        n += 1;
        Ok::<_, TimeError>(at)
    };
    assert!(
        executor
            .poll_with_owner(&mut q, &mut clock)
            .unwrap()
            .is_none()
    );
    let mut packet = [0; 16];
    peer.read_exact(&mut packet).unwrap();
    assert_eq!(
        packet,
        [255, 255, 253, 0, 1, 9, 0, 3, 104, 0, 0, 0, 0, 0, 252, 41]
    );
    peer.write_all(&[255, 255, 253, 0, 1, 4, 0, 85, 0, 161, 12])
        .unwrap();
    let ack = executor
        .poll_with_owner(&mut q, &mut clock)
        .unwrap()
        .unwrap();
    assert_eq!(ack.action_id(), ActionId::from_u128(10));
    assert_eq!(ack.dispatched_at(), time(7));
    q.complete(JointDeviceCompletion::Acknowledged(ack), time(11))
        .unwrap();
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Superseded {
            action_id: ActionId::from_u128(8),
            superseded_at: time(5)
        })
    );
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Acknowledged(ack))
    );
    assert!(q.poll_completion().is_none());
}

#[test]
fn reserved_stop_prevents_unstarted_motion_but_preserves_started_transaction() {
    use crate::{DynamixelId, Xl330IoError, Xl330Profile, Xl330WriteIo, Xl330WriteTransaction};
    use std::io::{Read, Write};
    struct Counter(Rc<Cell<usize>>);
    impl Write for Counter {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            self.0.set(self.0.get() + 1);
            Ok(5)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            panic!("no flush")
        }
    }
    impl Read for Counter {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("no read before full write")
        }
    }
    for started in [false, true] {
        let mut owner = JointOwnerMailbox::with_session(
            DEVICE,
            time(0),
            SessionId::from_u128(33),
            Duration::from_nanos(30),
        )
        .unwrap();
        owner.submit(token(8, moving()), time(90), time(4)).unwrap();
        let (permit, cutoff) = owner.take_next(time(5)).unwrap().unwrap().into_parts();
        let profile =
            Xl330Profile::new(51, 57_600, 500, 20, Duration::from_millis(100), physical()).unwrap();
        let tx = Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile,
            permit,
            cutoff,
            Duration::from_nanos(30),
        )
        .unwrap();
        let writes = Rc::new(Cell::new(0));
        let mut pump = Xl330WriteIo::new(Counter(writes.clone()), tx).unwrap();
        if started {
            assert!(
                pump.poll_with_owner(&mut owner, || Ok(time(6)))
                    .unwrap()
                    .is_none()
            );
        }
        owner
            .submit(token(10, JointAction::Stop), time(90), time(7))
            .unwrap();
        let result = pump.poll_with_owner(&mut owner, || Ok(time(8)));
        if started {
            assert!(result.unwrap().is_none());
            assert_eq!(pump.bytes_written(), 10);
            assert_eq!(writes.get(), 2);
        } else {
            assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
            assert_eq!(pump.bytes_written(), 0);
            assert_eq!(writes.get(), 0);
        }
        assert!(owner.take_next(time(9)).unwrap().is_none());
        assert!(owner.poll_completion().is_none());
    }
}
