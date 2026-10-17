use super::*;
use std::{
    cell::Cell,
    io::{self, Read, Write},
    rc::Rc,
};

struct Scripted {
    writes: Rc<Cell<usize>>,
    reads: Rc<Cell<usize>>,
    write_result: Result<usize, io::ErrorKind>,
    read_result: Result<Vec<u8>, io::ErrorKind>,
}
impl Write for Scripted {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        self.writes.set(self.writes.get() + 1);
        self.write_result.map_err(io::Error::from)
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("native pump must not flush")
    }
}
impl Read for Scripted {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        let data = self
            .read_result
            .as_ref()
            .map_err(|kind| io::Error::from(*kind))?;
        out[..data.len()].copy_from_slice(data);
        Ok(data.len())
    }
}
fn port(
    write: Result<usize, io::ErrorKind>,
    read: Result<Vec<u8>, io::ErrorKind>,
) -> (Scripted, Rc<Cell<usize>>, Rc<Cell<usize>>) {
    let writes = Rc::new(Cell::new(0));
    let reads = Rc::new(Cell::new(0));
    (
        Scripted {
            writes: writes.clone(),
            reads: reads.clone(),
            write_result: write,
            read_result: read,
        },
        writes,
        reads,
    )
}
fn poll(
    pump: &mut Xl330WriteIo<Scripted>,
    n: u64,
) -> Result<Option<DeviceDispatchAck>, Xl330IoError<TimeError>> {
    pump.poll(|| Ok(time(n)))
}
#[test]
fn post_write_clock_failure_retains_progress_and_never_touches_io_again() {
    let (port, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(port, transaction(JointAction::Stop, 20)).unwrap();
    let mut samples = 0;
    let result = pump.poll(|| {
        samples += 1;
        if samples == 1 {
            Ok(time(4))
        } else {
            Err(TimeError::Overflow)
        }
    });
    assert!(matches!(
        result,
        Err(Xl330IoError::Clock(TimeError::Overflow))
    ));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.handoff_at(), Some(time(4)));
    assert_eq!(pump.last_verified_at(), time(4));
    assert_eq!(pump.fault(), Some(Xl330IoFault::Clock));
    assert_eq!(writes.get(), 1);
    assert_eq!(reads.get(), 0);
    assert!(matches!(
        pump.poll(|| -> Result<Timestamp, TimeError> { panic!("closed pump samples no clock") }),
        Err(Xl330IoError::Closed)
    ));
    assert_eq!(writes.get(), 1);
}
#[test]
fn all_write_errors_zero_and_oversize_counts_close_without_resending() {
    for result in [
        Err(io::ErrorKind::WouldBlock),
        Err(io::ErrorKind::Interrupted),
        Err(io::ErrorKind::BrokenPipe),
        Ok(0),
        Ok(17),
    ] {
        let (port, writes, reads) = port(result, Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(port, transaction(JointAction::Stop, 20)).unwrap();
        assert!(poll(&mut pump, 4).is_err());
        assert_eq!(pump.bytes_written(), 0);
        let fault = pump.fault();
        assert!(fault.is_some());
        assert!(matches!(poll(&mut pump, 5), Err(Xl330IoError::Closed)));
        assert_eq!(pump.fault(), fault);
        assert_eq!((writes.get(), reads.get()), (1, 0));
    }
}
#[test]
fn would_block_read_is_pending_but_cannot_extend_the_ack_deadline() {
    let (port, writes, reads) = port(Ok(16), Err(io::ErrorKind::WouldBlock));
    let mut pump = Xl330WriteIo::new(port, transaction(JointAction::Stop, 20)).unwrap();
    assert!(poll(&mut pump, 4).unwrap().is_none());
    assert!(poll(&mut pump, 33).unwrap().is_none());
    assert_eq!(pump.fault(), None);
    assert!(matches!(
        poll(&mut pump, 34),
        Err(Xl330IoError::Transaction(Xl330WriteError::AckTimeout))
    ));
    assert_eq!(pump.bytes_written(), 16);
    assert_eq!((writes.get(), reads.get()), (1, 1));
}
#[test]
fn eof_transport_fault_bad_status_and_late_post_read_cannot_acknowledge() {
    let mut bad = ACK.to_vec();
    bad[9] ^= 1;
    for read in [
        Ok(Vec::new()),
        Err(io::ErrorKind::Interrupted),
        Err(io::ErrorKind::ConnectionReset),
        Ok(bad),
    ] {
        let (port, writes, reads) = port(Ok(16), read);
        let mut pump = Xl330WriteIo::new(port, transaction(JointAction::Stop, 20)).unwrap();
        poll(&mut pump, 4).unwrap();
        assert!(poll(&mut pump, 5).is_err());
        assert!(pump.fault().is_some());
        assert!(matches!(poll(&mut pump, 6), Err(Xl330IoError::Closed)));
        assert_eq!((writes.get(), reads.get()), (1, 1));
    }
    let (port, _, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(port, transaction(JointAction::Stop, 20)).unwrap();
    poll(&mut pump, 4).unwrap();
    let mut n = 33;
    assert!(matches!(
        pump.poll(|| {
            let at = time(n);
            n += 1;
            Ok::<_, TimeError>(at)
        }),
        Err(Xl330IoError::Transaction(Xl330WriteError::AckTimeout))
    ));
    assert_eq!(reads.get(), 1);
}
#[test]
fn used_transaction_cannot_be_adopted_and_expired_transaction_performs_no_write() {
    let mut tx = transaction(JointAction::Stop, 20);
    tx.write_bytes(time(4)).unwrap();
    let (stream, _, _) = port(Ok(16), Ok(ACK.to_vec()));
    assert!(matches!(
        Xl330WriteIo::new(stream, tx),
        Err(Xl330WriteError::Sequence)
    ));
    let (stream, writes, _) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    assert!(matches!(
        poll(&mut pump, 20),
        Err(Xl330IoError::Transaction(Xl330WriteError::Expired))
    ));
    assert_eq!(writes.get(), 0);
}
#[cfg(unix)]
#[test]
fn kernel_nonblocking_stream_partial_writes_and_fragmented_status_preserve_causality() {
    use std::os::unix::net::UnixStream;
    struct Fragmented(UnixStream);
    impl Read for Fragmented {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            self.0.read(out)
        }
    }
    impl Write for Fragmented {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.write(&data[..data.len().min(3)])
        }
        fn flush(&mut self) -> io::Result<()> {
            panic!("no flush")
        }
    }
    let (native, mut peer) = UnixStream::pair().unwrap();
    native.set_nonblocking(true).unwrap();
    peer.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    peer.set_write_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut pump =
        Xl330WriteIo::new(Fragmented(native), transaction(JointAction::Stop, 90)).unwrap();
    let mut n = 4;
    let mut clock = || {
        let at = time(n);
        n += 1;
        Ok::<_, TimeError>(at)
    };
    for _ in 0..6 {
        assert!(
            pump.poll_guarded(&mut clock, |_| Ok(true))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(pump.bytes_written(), 16);
    let mut request = [0; 16];
    peer.read_exact(&mut request).unwrap();
    assert_eq!(
        request,
        [255, 255, 253, 0, 1, 9, 0, 3, 104, 0, 0, 0, 0, 0, 252, 41]
    );
    // Native WouldBlock is a pending read rather than EOF or a retransmission.
    assert!(
        pump.poll_guarded(&mut clock, |_| Ok(true))
            .unwrap()
            .is_none()
    );
    peer.write_all(&ACK[..7]).unwrap();
    assert!(
        pump.poll_guarded(&mut clock, |_| Ok(true))
            .unwrap()
            .is_none()
    );
    peer.write_all(&ACK[7..]).unwrap();
    let ack = pump
        .poll_guarded(&mut clock, |_| Ok(true))
        .unwrap()
        .unwrap();
    assert_eq!(ack.dispatched_at(), time(4));
    assert_eq!(ack.acknowledged_at(), time(21));
    assert_eq!(ack.action_id(), ActionId::from_u128(8));
    assert_eq!(pump.fault(), None);
    assert!(matches!(
        pump.poll_guarded(&mut clock, |_| Ok(true)),
        Err(Xl330IoError::Closed)
    ));
    // No device socket remains alive after the executor is dropped.
    drop(pump);
    assert_eq!(peer.read(&mut request).unwrap(), 0);
}

#[test]
fn actual_post_write_foreign_regressed_or_expired_samples_preserve_known_prefix() {
    for after in [
        Timestamp::from_nanos(ClockDomain::monotonic(9).unwrap(), 5),
        time(3),
        time(20),
    ] {
        let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
        let mut samples = 0;
        let result = pump.poll(|| {
            samples += 1;
            Ok::<_, TimeError>(if samples == 1 { time(4) } else { after })
        });
        assert!(matches!(result, Err(Xl330IoError::Transaction(_))));
        assert_eq!(pump.bytes_written(), 5);
        let anchor = if after == time(20) { time(20) } else { time(4) };
        assert_eq!(pump.last_verified_at(), anchor);
        assert_eq!((writes.get(), reads.get()), (1, 0));
        assert!(matches!(poll(&mut pump, 6), Err(Xl330IoError::Closed)));
    }
}

#[test]
fn authority_loss_isolates_partial_write_without_io_or_overwriting_first_fault() {
    let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    poll(&mut pump, 4).unwrap();
    pump.abort_for_authority_loss();
    assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.last_verified_at(), time(4));
    assert!(matches!(poll(&mut pump, 5), Err(Xl330IoError::Closed)));
    assert_eq!((writes.get(), reads.get()), (1, 0));
    let (stream, _, _) = port(Err(io::ErrorKind::BrokenPipe), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    assert!(poll(&mut pump, 4).is_err());
    let original = pump.fault();
    pump.abort_for_authority_loss();
    assert_eq!(pump.fault(), original);
}

#[test]
fn owner_session_expiry_aborts_partial_motion_and_returns_exact_failure() {
    use crate::{JointOwnerIo, JointOwnerMailbox, JointOwnerSessionFault};
    let mut queue = JointOwnerMailbox::with_session(
        DEVICE,
        time(0),
        SessionId::from_u128(33),
        Duration::from_nanos(10),
    )
    .unwrap();
    queue
        .submit(token(velocity(0.2)), time(90), time(4))
        .unwrap();
    let (permit, cutoff) = queue.take_next(time(6)).unwrap().unwrap().into_parts();
    let tx = Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        permit,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap();
    let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, tx).unwrap();
    assert!(queue.io_allowed(JointOwnerIo::Motion, time(7)).unwrap());
    poll(&mut pump, 7).unwrap();
    assert!(!queue.io_allowed(JointOwnerIo::Motion, time(10)).unwrap());
    pump.abort_for_authority_loss();
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
    assert!(matches!(poll(&mut pump, 11), Err(Xl330IoError::Closed)));
    assert_eq!((writes.get(), reads.get()), (1, 0));
    let failure = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(10),
        reason: JointDeviceFailure::Rejected,
    };
    queue.complete(failure, time(10)).unwrap();
    assert_eq!(queue.poll_completion(), Some(failure));
    assert!(
        matches!(queue.session_fault(),Some(JointOwnerSessionFault::Expired { deadline,detected_at }) if deadline==time(10) && detected_at==time(10))
    );
    assert!(
        !queue
            .io_allowed(JointOwnerIo::BackgroundRead, time(11))
            .unwrap()
    );
}

#[test]
fn guarded_pre_write_denial_or_error_touches_no_transport_and_closes_once() {
    for source_error in [false, true] {
        let (stream, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
        let result = pump.poll_guarded(
            || Ok(time(4)),
            |_| {
                if source_error {
                    Err(TimeError::Overflow)
                } else {
                    Ok(false)
                }
            },
        );
        if source_error {
            assert!(matches!(
                result,
                Err(Xl330IoError::Authority(TimeError::Overflow))
            ));
        } else {
            assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
        }
        assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
        assert_eq!(pump.bytes_written(), 0);
        assert_eq!((writes.get(), reads.get()), (0, 0));
        assert!(matches!(
            pump.poll_guarded(
                || -> Result<Timestamp, TimeError> { panic!("closed clock") },
                |_| { panic!("closed gate") }
            ),
            Err(Xl330IoError::Closed)
        ));
    }
}
#[test]
fn guarded_post_write_denial_preserves_reported_prefix_and_actual_time() {
    let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    let mut n = 4;
    let mut checks = Vec::new();
    let result = pump.poll_guarded(
        || {
            let at = time(n);
            n += 1;
            Ok::<_, TimeError>(at)
        },
        |at| {
            checks.push(at);
            Ok(at == time(4))
        },
    );
    assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
    assert_eq!(checks, vec![time(4), time(5)]);
    assert_eq!(pump.last_verified_at(), time(5));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!((writes.get(), reads.get()), (1, 0));
}
#[test]
fn guarded_ack_denial_before_or_after_read_never_returns_ack() {
    for post_read in [false, true] {
        let (stream, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
        pump.poll_guarded(|| Ok::<_, TimeError>(time(4)), |_| Ok(true))
            .unwrap();
        let mut checks = 0;
        let result = pump.poll_guarded(
            || Ok::<_, TimeError>(time(5)),
            |_| {
                checks += 1;
                Ok(post_read && checks == 1)
            },
        );
        assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
        assert_eq!(pump.bytes_written(), 16);
        assert_eq!((writes.get(), reads.get()), (1, usize::from(post_read)));
        assert!(matches!(poll(&mut pump, 6), Err(Xl330IoError::Closed)));
    }
}
#[test]
fn guarded_native_progress_detects_session_expiry_without_manual_abort() {
    use crate::{JointMailboxError, JointOwnerIo, JointOwnerMailbox, JointOwnerSessionFault};
    let mut queue = JointOwnerMailbox::with_session(
        DEVICE,
        time(0),
        SessionId::from_u128(33),
        Duration::from_nanos(10),
    )
    .unwrap();
    queue
        .submit(token(velocity(0.2)), time(90), time(4))
        .unwrap();
    let (permit, cutoff) = queue.take_next(time(6)).unwrap().unwrap().into_parts();
    let tx = Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        permit,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap();
    let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, tx).unwrap();
    let mut n = 9;
    let result = pump.poll_guarded(
        || {
            let at = time(n);
            n += 1;
            Ok::<_, JointMailboxError>(at)
        },
        |at| queue.io_allowed(JointOwnerIo::Motion, at),
    );
    assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.last_verified_at(), time(10));
    assert_eq!((writes.get(), reads.get()), (1, 0));
    assert!(
        matches!(queue.session_fault(),Some(JointOwnerSessionFault::Expired { deadline,detected_at }) if deadline==time(10) && detected_at==time(10))
    );
    assert!(matches!(poll(&mut pump, 11), Err(Xl330IoError::Closed)));
}
#[test]
fn guarded_success_keeps_exact_ack_and_does_not_call_gate_after_completion() {
    let (stream, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    assert_eq!(pump.handoff_at(), None);
    let mut n = 4;
    let mut clock = || {
        let at = time(n);
        n += 1;
        Ok::<_, TimeError>(at)
    };
    let mut calls = 0;
    pump.poll_guarded(&mut clock, |_| {
        calls += 1;
        Ok(true)
    })
    .unwrap();
    let ack = pump
        .poll_guarded(&mut clock, |_| {
            calls += 1;
            Ok(true)
        })
        .unwrap()
        .unwrap();
    assert_eq!(calls, 4);
    assert_eq!(ack.dispatched_at(), time(4));
    assert_eq!(ack.acknowledged_at(), time(7));
    assert_eq!(pump.handoff_at(), None);
    assert_eq!((writes.get(), reads.get()), (1, 1));
    assert!(matches!(
        pump.poll_guarded(
            || -> Result<Timestamp, TimeError> { panic!("completed clock") },
            |_| { panic!("completed gate") }
        ),
        Err(Xl330IoError::Closed)
    ));
    pump.abort_for_authority_loss();
    assert_eq!(pump.fault(), None);
}

#[test]
fn direct_owner_binding_refuses_wrong_action_or_shortened_cutoff_without_io() {
    use crate::{JointMailboxError, JointOwnerMailbox};
    for wrong_cutoff in [false, true] {
        let mut owner = JointOwnerMailbox::with_session(
            DEVICE,
            time(0),
            SessionId::from_u128(33),
            Duration::from_nanos(30),
        )
        .unwrap();
        owner
            .submit(token(velocity(0.1)), time(20), time(4))
            .unwrap();
        let request = owner.take_next(time(5)).unwrap().unwrap();
        let (permit, cutoff) = if wrong_cutoff {
            let (permit, _) = request.into_parts();
            (permit, time(90))
        } else {
            (token(velocity(0.2)), time(20))
        };
        let tx = Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            permit,
            cutoff,
            Duration::from_nanos(30),
        )
        .unwrap();
        let (stream, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(stream, tx).unwrap();
        assert!(matches!(
            pump.poll_with_owner(&mut owner, || Ok(time(6))),
            Err(Xl330IoError::Authority(JointMailboxError::RequestIdentity))
        ));
        assert_eq!((writes.get(), reads.get()), (0, 0));
        assert_eq!(pump.bytes_written(), 0);
        assert!(owner.take_next(time(7)).unwrap().is_none());
        assert!(owner.poll_completion().is_none());
    }
}
#[test]
fn direct_owner_binding_rejects_absent_custody_and_closes_on_actual_session_expiry() {
    use crate::{JointMailboxError, JointOwnerMailbox};
    let mut owner = JointOwnerMailbox::with_session(
        DEVICE,
        time(0),
        SessionId::from_u128(33),
        Duration::from_nanos(10),
    )
    .unwrap();
    let (stream, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, transaction(JointAction::Stop, 20)).unwrap();
    assert!(matches!(
        pump.poll_with_owner(&mut owner, || Ok(time(4))),
        Err(Xl330IoError::Authority(JointMailboxError::NoActive))
    ));
    assert_eq!((writes.get(), reads.get()), (0, 0));
    owner
        .submit(token(velocity(0.2)), time(90), time(4))
        .unwrap();
    let (permit, cutoff) = owner.take_next(time(5)).unwrap().unwrap().into_parts();
    let tx = Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        permit,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap();
    let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(stream, tx).unwrap();
    let mut n = 9;
    assert!(matches!(
        pump.poll_with_owner(&mut owner, || {
            let at = time(n);
            n += 1;
            Ok(at)
        }),
        Err(Xl330IoError::AuthorityLost)
    ));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.last_verified_at(), time(10));
    assert_eq!((writes.get(), reads.get()), (1, 0));
}

#[test]
fn direct_owner_clock_query_and_coherence_failure_inhibit_other_bus_traffic() {
    use crate::{JointOwnerIo, JointOwnerMailbox, JointOwnerSessionFault};
    for coherence in [false, true] {
        let mut owner = JointOwnerMailbox::with_session(
            DEVICE,
            time(0),
            SessionId::from_u128(33),
            Duration::from_nanos(30),
        )
        .unwrap();
        owner
            .submit(token(velocity(0.2)), time(90), time(4))
            .unwrap();
        let (permit, cutoff) = owner.take_next(time(5)).unwrap().unwrap().into_parts();
        let tx = Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            permit,
            cutoff,
            Duration::from_nanos(30),
        )
        .unwrap();
        let (stream, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(stream, tx).unwrap();
        let mut calls = 0;
        let result = pump.poll_with_owner(&mut owner, || {
            calls += 1;
            if calls == 1 {
                Ok(time(6))
            } else if coherence {
                Ok(time(5))
            } else {
                Err(TimeError::Overflow)
            }
        });
        assert!(result.is_err());
        assert_eq!(pump.bytes_written(), 5);
        assert!(
            matches!(owner.session_fault(),Some(JointOwnerSessionFault::Clock { last_verified_at, .. }) if last_verified_at==time(6))
        );
        assert!(
            !owner
                .io_allowed(JointOwnerIo::BackgroundRead, time(7))
                .unwrap()
        );
        assert_eq!((writes.get(), reads.get()), (1, 0));
        assert!(matches!(poll(&mut pump, 8), Err(Xl330IoError::Closed)));
    }
}

fn exchange_transaction(
    action: JointAction,
    silence: u64,
) -> (
    crate::JointControlExchange,
    crate::JointIoExchange,
    Xl330WriteTransaction,
) {
    let (mut control, mut owner) = crate::joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(silence),
    )
    .unwrap();
    control
        .submit(token(action), time(90), || Ok(time(4)))
        .unwrap();
    let (permit, cutoff) = owner
        .take_next(|| Ok(time(5)))
        .unwrap()
        .unwrap()
        .into_parts();
    let tx = Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        permit,
        cutoff,
        Duration::from_nanos(30),
    )
    .unwrap();
    (control, owner, tx)
}
struct ControlDuringIo {
    control: Option<crate::JointControlExchange>,
    writes: Rc<Cell<usize>>,
    reads: Rc<Cell<usize>>,
    drop_on_write: bool,
    drop_on_read: bool,
    queue_stop: bool,
}
impl Write for ControlDuringIo {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        self.writes.set(self.writes.get() + 1);
        if self.drop_on_write {
            self.control.take();
            return Ok(5);
        }
        let control = self.control.as_mut().unwrap();
        // This would return Contended if the pump held custody through I/O.
        control.heartbeat(|| Ok(time(7))).unwrap();
        if self.queue_stop {
            control
                .submit(
                    token_with_id(JointAction::Stop, ActionId::from_u128(9)),
                    time(90),
                    || Ok(time(7)),
                )
                .unwrap();
        }
        Ok(16)
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}
impl Read for ControlDuringIo {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        if self.drop_on_read {
            self.control.take();
        } else {
            self.control
                .as_mut()
                .unwrap()
                .heartbeat(|| Ok(time(10)))
                .unwrap();
        }
        out[..ACK.len()].copy_from_slice(&ACK);
        Ok(ACK.len())
    }
}
#[test]
fn exchange_releases_custody_during_native_io_and_keeps_started_frame_with_queued_stop() {
    for queue_stop in [false, true] {
        let (control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
        let writes = Rc::new(Cell::new(0));
        let reads = Rc::new(Cell::new(0));
        let port = ControlDuringIo {
            control: Some(control),
            writes: writes.clone(),
            reads: reads.clone(),
            drop_on_write: false,
            drop_on_read: false,
            queue_stop,
        };
        let mut pump = Xl330WriteIo::new(port, tx).unwrap();
        let mut stamps = [6, 8, 9, 11].into_iter();
        assert!(
            pump.poll_with_exchange(&mut owner, || Ok(time(stamps.next().unwrap())))
                .unwrap()
                .is_none()
        );
        let ack = pump
            .poll_with_exchange(&mut owner, || Ok(time(stamps.next().unwrap())))
            .unwrap()
            .unwrap();
        assert_eq!(ack.dispatched_at(), time(6));
        assert_eq!(ack.acknowledged_at(), time(11));
        assert_eq!((writes.get(), reads.get()), (1, 1));
        owner
            .complete(JointDeviceCompletion::Acknowledged(ack), || Ok(time(12)))
            .unwrap();
        if queue_stop {
            let request = owner.take_next(|| Ok(time(13))).unwrap().unwrap();
            assert_eq!(request.evidence().action(), JointAction::Stop);
        }
        assert!(matches!(
            pump.poll_with_exchange(&mut owner, || panic!("completed query")),
            Err(Xl330IoError::Closed)
        ));
    }
}
#[test]
fn exchange_control_drop_during_write_preserves_prefix_without_read_or_ack() {
    let (control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
    let writes = Rc::new(Cell::new(0));
    let reads = Rc::new(Cell::new(0));
    let port = ControlDuringIo {
        control: Some(control),
        writes: writes.clone(),
        reads: reads.clone(),
        drop_on_write: true,
        drop_on_read: false,
        queue_stop: false,
    };
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    let mut n = 6;
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || {
            let at = time(n);
            n += 1;
            Ok(at)
        }),
        Err(Xl330IoError::AuthorityLost)
    ));
    assert_eq!(pump.bytes_written(), 5);
    assert_eq!(pump.last_verified_at(), time(7));
    assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
    assert_eq!((writes.get(), reads.get()), (1, 0));
    assert!(
        matches!(owner.check_background(|| Ok(time(8))).unwrap(), crate::JointIoAdmission::Denied { sampled_at } if sampled_at==time(8))
    );
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || panic!("closed query")),
        Err(Xl330IoError::Closed)
    ));
}
#[test]
fn exchange_contention_is_authority_failure_without_clock_or_native_operation() {
    let (mut control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        // Deliberately hold custody in this test fixture, never in production.
        control
            .heartbeat(|| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(time(6))
            })
            .unwrap();
        control
    });
    entered_rx.recv().unwrap();
    let (port, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    let result = pump.poll_with_exchange(&mut owner, || panic!("contended query"));
    release_tx.send(()).unwrap();
    let _control = worker.join().unwrap();
    assert!(matches!(
        result,
        Err(Xl330IoError::Authority(
            crate::JointExchangeError::Contended
        ))
    ));
    assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
    assert_eq!((writes.get(), reads.get()), (0, 0));
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || panic!("closed query")),
        Err(Xl330IoError::Closed)
    ));
}
#[test]
fn exchange_post_write_clock_errors_close_session_at_original_anchor() {
    for coherence in [false, true] {
        let (control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
        let (port, writes, reads) = port(Ok(5), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(port, tx).unwrap();
        let mut calls = 0;
        let result = pump.poll_with_exchange(&mut owner, || {
            calls += 1;
            if calls == 1 {
                Ok(time(6))
            } else if coherence {
                Ok(time(5))
            } else {
                Err(TimeError::Overflow)
            }
        });
        assert!(matches!(result, Err(Xl330IoError::Clock(_))));
        assert_eq!(pump.fault(), Some(Xl330IoFault::Clock));
        assert_eq!(pump.bytes_written(), 5);
        assert_eq!(pump.last_verified_at(), time(6));
        assert!(
            matches!(control.session_fault().unwrap(), Some(crate::JointOwnerSessionFault::Clock {last_verified_at, ..}) if last_verified_at==time(6))
        );
        assert!(matches!(
            owner.check_background(|| Ok(time(7))).unwrap(),
            crate::JointIoAdmission::Denied { .. }
        ));
        assert_eq!((writes.get(), reads.get()), (1, 0));
    }
}
#[test]
fn exchange_binding_rejects_wrong_evidence_and_unstarted_motion_behind_stop() {
    for wrong_evidence in [false, true] {
        let (mut control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
        let tx = if wrong_evidence {
            transaction(velocity(0.3), 90)
        } else {
            control
                .submit(
                    token_with_id(JointAction::Stop, ActionId::from_u128(9)),
                    time(90),
                    || Ok(time(6)),
                )
                .unwrap();
            tx
        };
        let (port, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
        let mut pump = Xl330WriteIo::new(port, tx).unwrap();
        let result = pump.poll_with_exchange(&mut owner, || Ok(time(7)));
        if wrong_evidence {
            assert!(matches!(
                result,
                Err(Xl330IoError::Authority(crate::JointExchangeError::Mailbox(
                    crate::JointMailboxError::RequestIdentity
                )))
            ));
        } else {
            assert!(matches!(result, Err(Xl330IoError::AuthorityLost)));
        }
        assert_eq!((writes.get(), reads.get()), (0, 0));
        assert_eq!(pump.bytes_written(), 0);
    }
}

#[test]
fn exchange_post_read_control_loss_cannot_publish_received_ack() {
    let (control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
    let writes = Rc::new(Cell::new(0));
    let reads = Rc::new(Cell::new(0));
    let port = ControlDuringIo {
        control: Some(control),
        writes: writes.clone(),
        reads: reads.clone(),
        drop_on_write: false,
        drop_on_read: true,
        queue_stop: false,
    };
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    let mut stamps = [6, 8, 9, 11].into_iter();
    pump.poll_with_exchange(&mut owner, || Ok(time(stamps.next().unwrap())))
        .unwrap();
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || Ok(time(stamps.next().unwrap()))),
        Err(Xl330IoError::AuthorityLost)
    ));
    assert_eq!(pump.bytes_written(), 16);
    assert_eq!((writes.get(), reads.get()), (1, 1));
    assert!(owner.take_next(|| Ok(time(12))).unwrap().is_none());
}
#[test]
fn exchange_poison_is_authority_failure_and_cannot_query_clock_or_write() {
    let (_control, mut owner, tx) = exchange_transaction(velocity(0.2), 30);
    let injected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = owner.check_background(|| panic!("injected clock panic under custody"));
    }));
    assert!(injected.is_err());
    let (port, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    assert!(matches!(
        pump.poll_with_exchange(&mut owner, || panic!("poisoned query")),
        Err(Xl330IoError::Authority(crate::JointExchangeError::Poisoned))
    ));
    assert_eq!(pump.fault(), Some(Xl330IoFault::AuthorityLost));
    assert_eq!((writes.get(), reads.get()), (0, 0));
}
#[test]
fn exchange_live_reserved_stop_remains_finitely_eligible_after_control_drop() {
    let (control, mut owner, tx) = exchange_transaction(JointAction::Stop, 30);
    drop(control);
    let (port, writes, reads) = port(Ok(16), Ok(ACK.to_vec()));
    let mut pump = Xl330WriteIo::new(port, tx).unwrap();
    pump.poll_with_exchange(&mut owner, || Ok(time(6))).unwrap();
    let ack = pump
        .poll_with_exchange(&mut owner, || Ok(time(7)))
        .unwrap()
        .unwrap();
    assert_eq!(ack.dispatched_at(), time(6));
    assert_eq!(ack.acknowledged_at(), time(7));
    assert_eq!((writes.get(), reads.get()), (1, 1));
    owner
        .complete(JointDeviceCompletion::Acknowledged(ack), || Ok(time(8)))
        .unwrap();
}
