use super::*;
use crate::dynamixel::command::tests::{ACK, DEVICE, profile, time, token_with_id, velocity};
use crate::{JointControlExchange, joint_owner_exchange};
use kinetra_core::{ActionId, SessionId};
use std::{
    cell::Cell,
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
};
struct Port {
    writes: Rc<Cell<usize>>,
    reads: Rc<Cell<usize>>,
    write_results: VecDeque<io::Result<usize>>,
    read_results: VecDeque<io::Result<Vec<u8>>>,
}
impl Write for Port {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        self.writes.set(self.writes.get() + 1);
        self.write_results.pop_front().unwrap()
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}
impl Read for Port {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        let bytes = self.read_results.pop_front().unwrap()?;
        out[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}
type Fixture = (
    JointControlExchange,
    Xl330OwnerIo<Port>,
    Rc<Cell<usize>>,
    Rc<Cell<usize>>,
);
fn fixture(writes: Vec<io::Result<usize>>, reads: Vec<io::Result<Vec<u8>>>) -> Fixture {
    let (control, owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let wc = Rc::new(Cell::new(0));
    let rc = Rc::new(Cell::new(0));
    let port = Port {
        writes: wc.clone(),
        reads: rc.clone(),
        write_results: writes.into(),
        read_results: reads.into(),
    };
    (
        control,
        Xl330OwnerIo::new(
            port,
            owner,
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            Duration::from_nanos(30),
        )
        .unwrap(),
        wc,
        rc,
    )
}
fn submit(
    control: &mut JointControlExchange,
    id: u128,
    action: kinetra_core::JointAction,
    at: u64,
) {
    control
        .submit(
            token_with_id(action, ActionId::from_u128(id)),
            time(90),
            || Ok(time(at)),
        )
        .unwrap();
}
fn poll(owner: &mut Xl330OwnerIo<Port>, n: u64) -> Xl330OwnerProgress {
    owner.poll(|| Ok(time(n))).unwrap()
}
#[test]
fn owner_retains_exact_ack_until_publication_then_reuses_native_resource() {
    let (mut control, mut owner, writes, reads) = fixture(
        vec![Ok(16), Ok(16)],
        vec![
            Ok(ACK.to_vec()),
            Err(io::Error::from(io::ErrorKind::WouldBlock)),
            Ok(ACK.to_vec()),
        ],
    );
    submit(&mut control, 8, velocity(0.1), 4);
    assert!(matches!(
        poll(&mut owner, 5),
        Xl330OwnerProgress::Executing {
            bytes_written: 0,
            ..
        }
    ));
    poll(&mut owner, 6);
    let Xl330OwnerProgress::CompletionPending(first) = poll(&mut owner, 7) else {
        panic!("expected ack")
    };
    assert_eq!(owner.pending_completion(), Some(first));
    assert_eq!(control.poll_completion().unwrap(), None);
    assert!(matches!(
        owner.poll(|| Err(TimeError::Overflow)),
        Err(Xl330OwnerError::Exchange(JointExchangeError::Clock(
            TimeError::Overflow
        )))
    ));
    assert_eq!(owner.pending_completion(), Some(first));
    assert_eq!((writes.get(), reads.get()), (1, 1));
    assert_eq!(
        poll(&mut owner, 8),
        Xl330OwnerProgress::CompletionPublished(first)
    );
    assert_eq!(control.poll_completion().unwrap(), Some(first));
    assert_eq!(control.poll_completion().unwrap(), None);
    submit(&mut control, 9, kinetra_core::JointAction::Stop, 9);
    poll(&mut owner, 10); // only quiet check, never next write in this poll
    assert_eq!((writes.get(), reads.get()), (1, 2));
    poll(&mut owner, 11);
    let Xl330OwnerProgress::CompletionPending(second) = poll(&mut owner, 12) else {
        panic!("expected second ack")
    };
    assert_ne!(first, second);
    assert_eq!(
        poll(&mut owner, 13),
        Xl330OwnerProgress::CompletionPublished(second)
    );
    assert_eq!(control.poll_completion().unwrap(), Some(second));
    assert_eq!(owner.fault(), None);
}
#[test]
fn partial_native_failure_closes_admission_without_dating_or_resending_until_clock_recovers() {
    let (mut control, mut owner, writes, reads) = fixture(
        vec![Ok(5), Err(io::Error::from(io::ErrorKind::BrokenPipe))],
        vec![],
    );
    submit(&mut control, 8, velocity(0.1), 4);
    poll(&mut owner, 5);
    poll(&mut owner, 6);
    submit(&mut control, 9, kinetra_core::JointAction::Stop, 6);
    assert!(matches!(
        owner.poll(|| Ok(time(7))),
        Err(Xl330OwnerError::Native(_))
    ));
    let fault = owner.fault().unwrap();
    assert_eq!(fault.bytes_written, 5);
    assert_eq!(fault.handoff_at, Some(time(6)));
    assert_eq!(fault.last_verified_at, time(7));
    assert_eq!(owner.pending_completion(), None);
    assert_eq!(control.poll_completion().unwrap(), None);
    assert_eq!(
        control.submit(
            token_with_id(kinetra_core::JointAction::Stop, ActionId::from_u128(10)),
            time(90),
            || panic!("closed admission clock")
        ),
        Err(JointExchangeError::Closed)
    );
    assert!(matches!(
        owner.poll(|| Err(TimeError::Overflow)),
        Err(Xl330OwnerError::Exchange(_))
    ));
    assert_eq!(owner.pending_completion(), None);
    assert_eq!(owner.fault(), Some(fault));
    let expected = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(8),
        reason: JointDeviceFailure::Transport,
    };
    assert_eq!(
        poll(&mut owner, 8),
        Xl330OwnerProgress::CompletionPending(expected)
    );
    assert_eq!(
        poll(&mut owner, 9),
        Xl330OwnerProgress::CompletionPublished(expected)
    );
    assert_eq!(control.poll_completion().unwrap(), Some(expected));
    assert_eq!(
        poll(&mut owner, 10),
        Xl330OwnerProgress::FailureAwaitingClock {
            action_id: ActionId::from_u128(9)
        }
    ); // no physical write
    let Xl330OwnerProgress::CompletionPending(stop) = poll(&mut owner, 11) else {
        panic!("stop failure")
    };
    assert!(
        matches!(stop,JointDeviceCompletion::Failed{action_id,reason:JointDeviceFailure::Transport,detected_at} if action_id==ActionId::from_u128(9)&&detected_at==time(11))
    );
    poll(&mut owner, 12);
    assert_eq!(control.poll_completion().unwrap(), Some(stop));
    assert_eq!(poll(&mut owner, 13), Xl330OwnerProgress::Closed);
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
    assert_eq!((writes.get(), reads.get()), (2, 0));
    assert_eq!(owner.fault(), Some(fault));
    assert_eq!(
        owner.poll(|| panic!("closed owner clock")).unwrap(),
        Xl330OwnerProgress::Closed
    );
}
#[test]
fn preparation_rejection_produces_one_exact_failure_without_native_calls() {
    let (mut control, mut owner, writes, reads) = fixture(vec![], vec![]);
    submit(&mut control, 8, velocity(0.0001), 4);
    assert!(matches!(
        owner.poll(|| Ok(time(5))),
        Err(Xl330OwnerError::Preparation(_))
    ));
    assert_eq!(owner.pending_completion(), None);
    let expected = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(6),
        reason: JointDeviceFailure::Rejected,
    };
    assert_eq!(
        poll(&mut owner, 6),
        Xl330OwnerProgress::CompletionPending(expected)
    );
    poll(&mut owner, 7);
    assert_eq!(control.poll_completion().unwrap(), Some(expected));
    assert_eq!(poll(&mut owner, 8), Xl330OwnerProgress::Closed);
    assert_eq!((writes.get(), reads.get()), (0, 0));
}
#[test]
fn idle_and_expired_queued_work_never_touch_native_transport() {
    let (mut control, mut owner, writes, reads) = fixture(vec![], vec![]);
    assert_eq!(poll(&mut owner, 1), Xl330OwnerProgress::Idle);
    control
        .submit(
            token_with_id(velocity(0.1), ActionId::from_u128(8)),
            time(5),
            || Ok(time(4)),
        )
        .unwrap();
    assert_eq!(poll(&mut owner, 5), Xl330OwnerProgress::Idle);
    assert!(
        matches!(control.poll_completion().unwrap(),Some(JointDeviceCompletion::Failed{reason:JointDeviceFailure::Expired,detected_at,..}) if detected_at==time(5))
    );
    assert_eq!((writes.get(), reads.get()), (0, 0));
}
#[test]
fn actual_clock_query_failure_after_positive_write_becomes_dated_clock_result_only_later() {
    let (mut control, mut owner, writes, reads) = fixture(vec![Ok(5)], vec![]);
    submit(&mut control, 8, velocity(0.1), 4);
    poll(&mut owner, 5);
    let mut calls = 0;
    assert!(matches!(
        owner.poll(|| {
            calls += 1;
            if calls == 1 {
                Ok(time(6))
            } else {
                Err(TimeError::Overflow)
            }
        }),
        Err(Xl330OwnerError::Native(_))
    ));
    assert_eq!(owner.fault().unwrap().bytes_written, 5);
    assert_eq!(owner.fault().unwrap().handoff_at, Some(time(6)));
    assert_eq!(owner.fault().unwrap().last_verified_at, time(6));
    assert_eq!(owner.pending_completion(), None);
    let expected = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(7),
        reason: JointDeviceFailure::Clock,
    };
    assert_eq!(
        poll(&mut owner, 7),
        Xl330OwnerProgress::CompletionPending(expected)
    );
    poll(&mut owner, 8);
    assert_eq!(control.poll_completion().unwrap(), Some(expected));
    assert_eq!((writes.get(), reads.get()), (1, 0));
}
#[test]
fn unreported_native_write_failure_retains_handoff_without_inventing_progress_or_ack() {
    let (mut control, mut owner, writes, reads) =
        fixture(vec![Err(io::ErrorKind::BrokenPipe.into())], vec![]);
    submit(&mut control, 8, velocity(0.1), 4);
    poll(&mut owner, 5);
    assert!(matches!(
        owner.poll(|| Ok(time(6))),
        Err(Xl330OwnerError::Native(_))
    ));
    let fault = owner.fault().unwrap();
    assert_eq!(fault.handoff_at, Some(time(6)));
    assert_eq!(fault.bytes_written, 0);
    assert_eq!(fault.last_verified_at, time(6));
    assert_eq!(
        fault.cause,
        Xl330IoFault::Transport(io::ErrorKind::BrokenPipe)
    );
    let failed = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(7),
        reason: JointDeviceFailure::Transport,
    };
    assert_eq!(
        poll(&mut owner, 7),
        Xl330OwnerProgress::CompletionPending(failed)
    );
    poll(&mut owner, 8);
    assert_eq!(control.poll_completion().unwrap(), Some(failed));
    assert_eq!(poll(&mut owner, 9), Xl330OwnerProgress::Closed);
    assert_eq!(owner.fault(), Some(fault));
    assert_eq!((writes.get(), reads.get()), (1, 0));
}
#[test]
fn authority_loss_distinguishes_no_write_rejection_from_partial_physical_uncertainty() {
    for started in [false, true] {
        let (mut control, mut owner, writes, reads) = fixture(vec![Ok(5)], vec![]);
        submit(&mut control, 8, velocity(0.1), 4);
        poll(&mut owner, 5);
        if started {
            poll(&mut owner, 6);
        }
        drop(control);
        assert!(matches!(
            owner.poll(|| Ok(time(7))),
            Err(Xl330OwnerError::Native(_))
        ));
        assert_eq!(
            owner.fault().unwrap().bytes_written,
            if started { 5 } else { 0 }
        );
        let expected = JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(8),
            detected_at: time(8),
            reason: if started {
                JointDeviceFailure::Transport
            } else {
                JointDeviceFailure::Rejected
            },
        };
        assert_eq!(
            poll(&mut owner, 8),
            Xl330OwnerProgress::CompletionPending(expected)
        );
        assert_eq!(
            poll(&mut owner, 9),
            Xl330OwnerProgress::CompletionPublished(expected)
        );
        assert_eq!((writes.get(), reads.get()), (usize::from(started), 0));
    }
}
#[test]
fn contended_completion_publication_retains_original_ack_without_native_retry() {
    let (mut control, mut owner, writes, reads) = fixture(vec![Ok(16)], vec![Ok(ACK.to_vec())]);
    submit(&mut control, 8, velocity(0.1), 4);
    poll(&mut owner, 5);
    poll(&mut owner, 6);
    let Xl330OwnerProgress::CompletionPending(ack) = poll(&mut owner, 7) else {
        panic!("ack")
    };
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        control
            .heartbeat(|| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(time(8))
            })
            .unwrap();
        control
    });
    entered_rx.recv().unwrap();
    assert!(matches!(
        owner.poll(|| panic!("contended publication clock")),
        Err(Xl330OwnerError::Exchange(JointExchangeError::Contended))
    ));
    release_tx.send(()).unwrap();
    let mut control = worker.join().unwrap();
    assert_eq!(owner.pending_completion(), Some(ack));
    assert_eq!((writes.get(), reads.get()), (1, 1));
    assert_eq!(
        poll(&mut owner, 9),
        Xl330OwnerProgress::CompletionPublished(ack)
    );
    assert_eq!(control.poll_completion().unwrap(), Some(ack));
}
#[cfg(unix)]
#[test]
fn kernel_transport_and_owner_role_run_on_dedicated_thread_with_one_shot_ack() {
    use std::os::unix::net::UnixStream;
    let (port, mut peer) = UnixStream::pair().unwrap();
    port.set_nonblocking(true).unwrap();
    peer.set_nonblocking(true).unwrap();
    let (mut control, owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    submit(&mut control, 8, velocity(0.1), 4);
    let (written_tx, written_rx) = std::sync::mpsc::channel();
    let (status_tx, status_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut owner = Xl330OwnerIo::new(
            port,
            owner,
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            Duration::from_nanos(30),
        )
        .unwrap();
        owner.poll(|| Ok(time(5))).unwrap();
        owner.poll(|| Ok(time(6))).unwrap();
        written_tx.send(()).unwrap();
        status_rx.recv().unwrap();
        let Xl330OwnerProgress::CompletionPending(result) = owner.poll(|| Ok(time(7))).unwrap()
        else {
            panic!("ack")
        };
        assert_eq!(
            owner.poll(|| Ok(time(8))).unwrap(),
            Xl330OwnerProgress::CompletionPublished(result)
        );
        result
    });
    written_rx.recv().unwrap();
    let mut packet = [0; 16];
    peer.read_exact(&mut packet).unwrap();
    assert_eq!(control.poll_completion().unwrap(), None);
    peer.write_all(&ACK).unwrap();
    status_tx.send(()).unwrap();
    let ack = worker.join().unwrap();
    assert_eq!(control.poll_completion().unwrap(), Some(ack));
    assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn invalid_owner_configuration_closes_role_without_native_activity() {
    for wrong_device in [false, true] {
        let (mut control, owner) = joint_owner_exchange(
            DEVICE,
            SessionId::from_u128(33),
            time(0),
            Duration::from_nanos(100),
        )
        .unwrap();
        let writes = Rc::new(Cell::new(0));
        let reads = Rc::new(Cell::new(0));
        let port = Port {
            writes: writes.clone(),
            reads: reads.clone(),
            write_results: VecDeque::new(),
            read_results: VecDeque::new(),
        };
        let result = Xl330OwnerIo::new(
            port,
            owner,
            if wrong_device {
                DeviceId::from_u128(99)
            } else {
                DEVICE
            },
            DynamixelId::new(1).unwrap(),
            profile(),
            if wrong_device {
                Duration::from_nanos(30)
            } else {
                Duration::ZERO
            },
        );
        if wrong_device {
            assert!(matches!(result, Err(Xl330WriteError::Identity)));
        } else {
            assert!(matches!(result, Err(Xl330WriteError::Limits)));
        }
        assert_eq!((writes.get(), reads.get()), (0, 0));
        assert_eq!(control.poll_completion(), Err(JointExchangeError::Closed));
    }
}
