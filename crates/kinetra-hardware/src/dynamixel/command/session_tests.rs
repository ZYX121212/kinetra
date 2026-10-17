use super::*;
use crate::{JointControlExchange, JointExchangeError, JointIoExchange, joint_owner_exchange};
use std::{
    cell::Cell,
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
};
struct Port {
    reads: Rc<Cell<usize>>,
    writes: Rc<Cell<usize>>,
    responses: VecDeque<Result<Vec<u8>, io::ErrorKind>>,
}
impl Read for Port {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        let bytes = self
            .responses
            .pop_front()
            .unwrap()
            .map_err(io::Error::from)?;
        buffer[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}
impl Write for Port {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.writes.set(self.writes.get() + 1);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}
fn request(
    control: &mut JointControlExchange,
    owner: &mut JointIoExchange,
    id: u128,
    action: JointAction,
    cutoff: u64,
    at: u64,
) -> Xl330WriteTransaction {
    control
        .submit(
            token_with_id(action, ActionId::from_u128(id)),
            time(cutoff),
            || Ok(time(at)),
        )
        .unwrap();
    let (permit, cutoff) = owner
        .take_next(|| Ok(time(at + 1)))
        .unwrap()
        .unwrap()
        .into_parts();
    Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        permit,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap()
}
type CompletedFixture = (
    JointControlExchange,
    JointIoExchange,
    Xl330WriteIo<Port>,
    Rc<Cell<usize>>,
    Rc<Cell<usize>>,
);
fn completed(responses: Vec<Result<Vec<u8>, io::ErrorKind>>) -> CompletedFixture {
    let (mut control, mut owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let tx = request(&mut control, &mut owner, 8, velocity(0.1), 90, 4);
    let reads = Rc::new(Cell::new(0));
    let writes = Rc::new(Cell::new(0));
    let port = Port {
        reads: reads.clone(),
        writes: writes.clone(),
        responses: responses.into(),
    };
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    pump.poll_with_exchange(&mut owner, || Ok(time(6))).unwrap();
    let ack = pump
        .poll_with_exchange(&mut owner, || Ok(time(7)))
        .unwrap()
        .unwrap();
    owner
        .complete(JointDeviceCompletion::Acknowledged(ack), || Ok(time(8)))
        .unwrap();
    assert_eq!(
        control.poll_completion().unwrap(),
        Some(JointDeviceCompletion::Acknowledged(ack))
    );
    (control, owner, pump, reads, writes)
}
#[test]
fn successful_next_transaction_preserves_transport_and_uses_new_causal_ack() {
    let (mut control, mut owner, mut pump, reads, writes) = completed(vec![
        Ok(ACK.to_vec()),
        Err(io::ErrorKind::WouldBlock),
        Ok(ACK.to_vec()),
    ]);
    let tx = request(&mut control, &mut owner, 9, JointAction::Stop, 90, 9);
    pump.begin_next_with_exchange(tx, &mut owner, || Ok(time(11)))
        .unwrap();
    assert_eq!(pump.bytes_written(), 0);
    assert_eq!((reads.get(), writes.get()), (2, 1));
    assert_eq!(control.poll_completion().unwrap(), None);
    pump.poll_with_exchange(&mut owner, || Ok(time(12)))
        .unwrap();
    let ack = pump
        .poll_with_exchange(&mut owner, || Ok(time(13)))
        .unwrap()
        .unwrap();
    assert_eq!(ack.action_id(), ActionId::from_u128(9));
    assert_eq!(ack.dispatched_at(), time(12));
    assert_eq!(ack.acknowledged_at(), time(13));
    owner
        .complete(JointDeviceCompletion::Acknowledged(ack), || Ok(time(14)))
        .unwrap();
    assert_eq!(
        control.poll_completion().unwrap(),
        Some(JointDeviceCompletion::Acknowledged(ack))
    );
    assert_eq!((reads.get(), writes.get()), (3, 2));
}
#[test]
fn residual_or_eof_or_native_error_closes_without_new_dispatch_or_retry() {
    for residual in [
        Ok(ACK.to_vec()),
        Ok(vec![255]),
        Ok(Vec::new()),
        Err(io::ErrorKind::Interrupted),
    ] {
        let (mut control, mut owner, mut pump, reads, writes) =
            completed(vec![Ok(ACK.to_vec()), residual]);
        let tx = request(&mut control, &mut owner, 9, JointAction::Stop, 90, 9);
        assert!(
            pump.begin_next_with_exchange(tx, &mut owner, || Ok(time(11)))
                .is_err()
        );
        assert_eq!(pump.bytes_written(), 0);
        assert_eq!((reads.get(), writes.get()), (2, 1));
        let fault = pump.fault();
        assert!(fault.is_some());
        assert!(matches!(
            pump.poll_with_exchange(&mut owner, || panic!("closed query")),
            Err(Xl330IoError::Closed)
        ));
        assert!(matches!(
            pump.begin_next_with_exchange(
                transaction(JointAction::Stop, 90),
                &mut owner,
                || panic!("closed query")
            ),
            Err(Xl330IoError::Closed)
        ));
        assert_eq!(pump.fault(), fault);
        assert_eq!(control.poll_completion().unwrap(), None);
    }
}
#[test]
fn new_request_must_bind_exact_active_custody_and_same_commissioned_mapping() {
    for mapping in 0..4 {
        let (mut control, mut owner, mut pump, reads, writes) = completed(vec![Ok(ACK.to_vec())]);
        let mut tx = request(&mut control, &mut owner, 9, JointAction::Stop, 90, 9);
        if mapping == 1 {
            tx.packet[4] = 2;
        } else if mapping == 2 {
            tx.ack_timeout = Duration::from_nanos(31);
        } else if mapping == 3 {
            tx.profile = Xl330Profile::new(
                52,
                57_600,
                500,
                20,
                Duration::from_millis(100),
                JointLimits::new(
                    JointAngle::new(-1.0).unwrap(),
                    JointAngle::new(1.0).unwrap(),
                    JointVelocity::new(1.0).unwrap(),
                    JointCurrent::new(1.0).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        } else {
            tx = Xl330WriteTransaction::new(
                DEVICE,
                DynamixelId::new(1).unwrap(),
                profile(),
                token_with_id(velocity(0.2), ActionId::from_u128(10)),
                time(90),
                Duration::from_nanos(30),
            )
            .unwrap();
        }
        let result = pump.begin_next_with_exchange(tx, &mut owner, || Ok(time(11)));
        if mapping != 0 {
            assert!(matches!(
                result,
                Err(Xl330IoError::Transaction(Xl330WriteError::Identity))
            ));
        } else {
            assert!(matches!(
                result,
                Err(Xl330IoError::Authority(JointExchangeError::Mailbox(
                    crate::JointMailboxError::RequestIdentity
                )))
            ));
        }
        assert_eq!((reads.get(), writes.get()), (1, 1));
    }
}
#[test]
fn quiet_check_retains_exclusive_deadline_and_no_dispatch_on_post_clock_failure() {
    for post_clock in [false, true] {
        let (mut control, mut owner, mut pump, reads, writes) =
            completed(vec![Ok(ACK.to_vec()), Err(io::ErrorKind::WouldBlock)]);
        let tx = request(&mut control, &mut owner, 9, JointAction::Stop, 12, 9);
        let mut calls = 0;
        let result = pump.begin_next_with_exchange(tx, &mut owner, || {
            calls += 1;
            if calls == 1 {
                Ok(time(11))
            } else if post_clock {
                Err(TimeError::Overflow)
            } else {
                Ok(time(12))
            }
        });
        if post_clock {
            assert!(matches!(result, Err(Xl330IoError::Clock(_))));
        } else {
            assert!(matches!(
                result,
                Err(Xl330IoError::Transaction(Xl330WriteError::Expired))
            ));
        }
        assert_eq!(pump.bytes_written(), 0);
        assert_eq!((reads.get(), writes.get()), (2, 1));
        assert!(matches!(
            pump.poll_with_exchange(&mut owner, || panic!("closed query")),
            Err(Xl330IoError::Closed)
        ));
    }
}
#[test]
fn unfinished_transaction_cannot_be_replaced_or_resend_its_prefix() {
    let (mut control, mut owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let tx = request(&mut control, &mut owner, 8, velocity(0.1), 90, 4);
    let reads = Rc::new(Cell::new(0));
    let writes = Rc::new(Cell::new(0));
    let mut pump = Xl330WriteIo::new(
        Port {
            reads: reads.clone(),
            writes: writes.clone(),
            responses: VecDeque::new(),
        },
        tx,
    )
    .unwrap();
    pump.poll_with_exchange(&mut owner, || Ok(time(6))).unwrap();
    assert!(matches!(
        pump.begin_next_with_exchange(transaction(JointAction::Stop, 90), &mut owner, || panic!(
            "unfinished query"
        )),
        Err(Xl330IoError::Busy)
    ));
    assert_eq!(pump.bytes_written(), 16);
    assert_eq!((reads.get(), writes.get()), (0, 1));
}
#[cfg(unix)]
#[test]
fn kernel_stream_is_retained_across_success_and_closed_on_executor_drop() {
    use std::os::unix::net::UnixStream;
    let (native_port, mut peer) = UnixStream::pair().unwrap();
    native_port.set_nonblocking(true).unwrap();
    peer.set_nonblocking(true).unwrap();
    let (mut control, mut owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let tx = request(&mut control, &mut owner, 8, velocity(0.1), 90, 4);
    let mut pump = Xl330WriteIo::new(native_port, tx).unwrap();
    for n in [0, 1] {
        let base = 6 + n * 6;
        pump.poll_with_exchange(&mut owner, || Ok(time(base)))
            .unwrap();
        let mut packet = [0; 16];
        peer.read_exact(&mut packet).unwrap();
        assert_eq!(&packet[7..10], &[3, 104, 0]);
        peer.write_all(&ACK).unwrap();
        let ack = pump
            .poll_with_exchange(&mut owner, || Ok(time(base + 1)))
            .unwrap()
            .unwrap();
        owner
            .complete(JointDeviceCompletion::Acknowledged(ack), || {
                Ok(time(base + 2))
            })
            .unwrap();
        control.poll_completion().unwrap().unwrap();
        if n == 0 {
            let tx = request(&mut control, &mut owner, 9, JointAction::Stop, 90, 9);
            pump.begin_next_with_exchange(tx, &mut owner, || Ok(time(11)))
                .unwrap();
        }
    }
    drop(pump);
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn reused_action_or_previously_offered_token_cannot_start_next_native_transaction() {
    for offered in [false, true] {
        let (mut control, mut owner, mut pump, reads, writes) = completed(vec![Ok(ACK.to_vec())]);
        let mut tx = request(
            &mut control,
            &mut owner,
            if offered { 9 } else { 8 },
            velocity(0.2),
            90,
            9,
        );
        if offered {
            tx.write_bytes(time(11)).unwrap();
        }
        let error = pump
            .begin_next_with_exchange(tx, &mut owner, || panic!("invalid next samples no clock"));
        if offered {
            assert!(matches!(
                error,
                Err(Xl330IoError::Transaction(Xl330WriteError::Sequence))
            ));
        } else {
            assert!(matches!(
                error,
                Err(Xl330IoError::Transaction(Xl330WriteError::Identity))
            ));
        }
        assert_eq!((reads.get(), writes.get()), (1, 1));
    }
}
#[test]
fn lost_control_authority_denies_next_motion_before_quiet_read_or_write() {
    let (mut control, mut owner, mut pump, reads, writes) = completed(vec![Ok(ACK.to_vec())]);
    let tx = request(&mut control, &mut owner, 9, velocity(0.2), 90, 9);
    drop(control);
    assert!(matches!(
        pump.begin_next_with_exchange(tx, &mut owner, || Ok(time(11))),
        Err(Xl330IoError::AuthorityLost)
    ));
    assert_eq!(pump.bytes_written(), 0);
    assert_eq!((reads.get(), writes.get()), (1, 1));
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || panic!("closed query")),
        Err(Xl330IoError::Closed)
    ));
}

#[test]
fn next_transaction_cannot_switch_owner_incarnation_or_regress_native_clock_anchor() {
    let (_control, _owner, mut pump, reads, writes) = completed(vec![Ok(ACK.to_vec())]);
    let (mut control, mut other) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(44),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let tx = request(&mut control, &mut other, 9, JointAction::Stop, 90, 9);
    assert!(matches!(
        pump.begin_next_with_exchange(tx, &mut other, || panic!("foreign owner query")),
        Err(Xl330IoError::Authority(JointExchangeError::Mailbox(
            crate::JointMailboxError::SessionIdentity
        )))
    ));
    assert_eq!(pump.last_verified_at(), time(7));
    assert_eq!((reads.get(), writes.get()), (1, 1));
    let (mut control, mut owner, mut pump, reads, writes) =
        completed(vec![Ok(ACK.to_vec()), Err(io::ErrorKind::WouldBlock)]);
    let tx = request(&mut control, &mut owner, 9, JointAction::Stop, 90, 9);
    assert!(matches!(
        pump.begin_next_with_exchange(tx, &mut owner, || Err(TimeError::Overflow)),
        Err(Xl330IoError::Clock(_))
    ));
    assert_eq!(pump.last_verified_at(), time(7));
    assert_eq!((reads.get(), writes.get()), (1, 1));
}
