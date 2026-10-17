use super::*;
use crate::{JointControlExchange, JointExchangeDevice, joint_owner_exchange};
use kinetra_core::{ClockDomain, JointDevice, StateSourceId};
use std::{cell::Cell, collections::VecDeque, rc::Rc};
const DEVICE: DeviceId = DeviceId::from_u128(1);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), n)
}
fn frame() -> Vec<u8> {
    let mut bytes = vec![255, 255, 253, 0, 1, 14, 0, 85, 0];
    bytes.extend(20i16.to_le_bytes());
    bytes.extend(3i32.to_le_bytes());
    bytes.extend(1024i32.to_le_bytes());
    let crc = super::super::crc16(&bytes);
    bytes.extend(crc.to_le_bytes());
    bytes
}
struct Port {
    writes: Rc<Cell<usize>>,
    reads: Rc<Cell<usize>>,
    write_results: VecDeque<io::Result<usize>>,
    read_results: VecDeque<io::Result<Vec<u8>>>,
}
impl Write for Port {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.writes.set(self.writes.get() + 1);
        if self.writes.get() == 1 {
            assert_eq!(&data[7..12], &[2, 126, 0, 10, 0]);
        }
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
    JointIoExchange,
    Xl330ReadIo<Port>,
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
    let read = Xl330ReadIo::new(
        port,
        DEVICE,
        DynamixelId::new(1).unwrap(),
        EventId::from_u128(8),
        time(0),
        Duration::from_nanos(10),
    )
    .unwrap();
    (control, owner, read, wc, rc)
}
#[test]
fn partial_native_request_and_fragmented_status_preserve_raw_causal_reception_without_publishing_state()
 {
    let data = frame();
    let (control, mut owner, mut read, writes, reads) = fixture(
        vec![Ok(3), Ok(11)],
        vec![Ok(data[..15].to_vec()), Ok(data[15..].to_vec())],
    );
    for n in [4, 5, 6] {
        assert_eq!(read.poll(&mut owner, || Ok(time(n))).unwrap(), None);
    }
    let evidence = read.poll(&mut owner, || Ok(time(7))).unwrap().unwrap();
    assert_eq!(evidence.event_id(), EventId::from_u128(8));
    assert_eq!(evidence.device_id(), DEVICE);
    assert_eq!(evidence.session_id(), SessionId::from_u128(33));
    assert_eq!(evidence.first_offer_at(), time(4));
    assert_eq!(evidence.received_at(), time(7));
    assert_eq!(evidence.feedback().position_ticks(), 1024);
    assert_eq!(evidence.feedback().velocity_raw(), 3);
    assert_eq!(evidence.feedback().current_milliamperes(), 20);
    assert_eq!(read.bytes_written(), 14);
    assert_eq!((writes.get(), reads.get()), (2, 2));
    let endpoint = JointExchangeDevice::new(
        control,
        StateSourceId::from_u128(44),
        Duration::from_nanos(10),
        Duration::from_nanos(10),
        || Ok(time(8)),
    )
    .unwrap();
    assert!(matches!(
        endpoint.observe(),
        Err(crate::JointEndpointError::Feedback(
            crate::JointFeedbackError::Missing
        ))
    ));
    assert!(matches!(
        read.poll(&mut owner, || panic!("completed query")),
        Err(Xl330ReadError::Closed)
    ));
}
#[test]
fn pending_read_cannot_extend_first_offer_timeout_and_closed_admission_denies_bus_gates() {
    let (mut control, mut owner, mut read, writes, reads) = fixture(
        vec![Ok(14)],
        vec![
            Err(io::Error::from(io::ErrorKind::WouldBlock)),
            Err(io::Error::from(io::ErrorKind::WouldBlock)),
        ],
    );
    for n in [4, 5, 13] {
        assert_eq!(read.poll(&mut owner, || Ok(time(n))).unwrap(), None);
    }
    assert!(matches!(
        read.poll(&mut owner, || Ok(time(14))),
        Err(Xl330ReadError::Fault(Xl330ReadFault::Timeout))
    ));
    assert_eq!((writes.get(), reads.get()), (1, 2));
    assert_eq!(control.poll_completion().unwrap(), None);
    assert_eq!(
        control.heartbeat(|| panic!("closed admission query")),
        Err(JointExchangeError::Closed)
    );
    assert!(matches!(
        owner.check_background(|| Ok(time(15))).unwrap(),
        JointIoAdmission::Denied { .. }
    ));
    assert_eq!(read.last_verified_at(), time(14));
}
#[test]
fn positive_request_prefix_survives_post_write_clock_failure_without_resend() {
    let (_control, mut owner, mut read, writes, reads) = fixture(vec![Ok(5)], vec![]);
    let mut calls = 0;
    assert!(
        read.poll(&mut owner, || {
            calls += 1;
            if calls == 1 {
                Ok(time(4))
            } else {
                Err(TimeError::Overflow)
            }
        })
        .is_err()
    );
    assert_eq!(read.bytes_written(), 5);
    assert_eq!(read.first_offer_at(), Some(time(4)));
    assert_eq!(read.last_verified_at(), time(4));
    assert_eq!(read.event_id(), EventId::from_u128(8));
    let fault = read.fault();
    assert!(matches!(
        read.poll(&mut owner, || panic!("closed query")),
        Err(Xl330ReadError::Closed)
    ));
    assert_eq!(read.fault(), fault);
    assert_eq!((writes.get(), reads.get()), (1, 0));
}
#[test]
fn invalid_write_counts_and_native_write_errors_close_without_retry() {
    for result in [
        Ok(0),
        Ok(15),
        Err(io::Error::from(io::ErrorKind::WouldBlock)),
        Err(io::Error::from(io::ErrorKind::Interrupted)),
    ] {
        let (_control, mut owner, mut read, writes, reads) = fixture(vec![result], vec![]);
        assert!(read.poll(&mut owner, || Ok(time(4))).is_err());
        assert_eq!(read.bytes_written(), 0);
        assert_eq!(read.first_offer_at(), Some(time(4)));
        assert!(matches!(
            read.poll(&mut owner, || panic!("closed query")),
            Err(Xl330ReadError::Closed)
        ));
        assert_eq!((writes.get(), reads.get()), (1, 0));
    }
}

#[test]
fn first_offer_evidence_is_absent_when_clock_rejects_before_any_native_offer() {
    let (_control, mut owner, mut read, writes, reads) = fixture(vec![], vec![]);
    assert_eq!(read.first_offer_at(), None);
    assert!(read.poll(&mut owner, || Err(TimeError::Overflow)).is_err());
    assert_eq!(read.first_offer_at(), None);
    assert_eq!(read.bytes_written(), 0);
    assert_eq!(read.last_verified_at(), time(0));
    let fault = read.fault();
    assert!(matches!(
        read.poll(&mut owner, || panic!("isolated before clock")),
        Err(Xl330ReadError::Closed)
    ));
    assert_eq!(read.first_offer_at(), None);
    assert_eq!(read.fault(), fault);
    assert_eq!((writes.get(), reads.get()), (0, 0));
}
#[test]
fn corrupt_status_eof_and_post_read_authority_loss_cannot_publish_feedback() {
    let mut corrupt = frame();
    corrupt[19] ^= 1;
    for response in [
        Ok(corrupt),
        Ok(Vec::new()),
        Err(io::Error::from(io::ErrorKind::ConnectionReset)),
    ] {
        let (_control, mut owner, mut read, writes, reads) = fixture(vec![Ok(14)], vec![response]);
        read.poll(&mut owner, || Ok(time(4))).unwrap();
        assert!(read.poll(&mut owner, || Ok(time(5))).is_err());
        assert_eq!((writes.get(), reads.get()), (1, 1));
        assert!(read.fault().is_some());
    }
    let (control, mut owner, mut read, writes, reads) = fixture(vec![Ok(14)], vec![Ok(frame())]);
    let mut control = Some(control);
    read.poll(&mut owner, || Ok(time(4))).unwrap();
    let mut calls = 0;
    assert!(matches!(
        read.poll(&mut owner, || {
            calls += 1;
            if calls == 2 {
                control.take();
            }
            Ok(time(5))
        }),
        Err(Xl330ReadError::Fault(Xl330ReadFault::AuthorityLost))
    ));
    assert_eq!(read.last_verified_at(), time(5));
    assert_eq!((writes.get(), reads.get()), (1, 1));
}
#[test]
fn wrong_device_or_new_owner_incarnation_rejects_before_native_activity() {
    let (_control, mut owner, mut read, writes, reads) = fixture(vec![Ok(3)], vec![]);
    read.poll(&mut owner, || Ok(time(4))).unwrap();
    let (_control, mut other) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(44),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    assert!(
        read.poll(&mut other, || panic!("foreign session query"))
            .is_err()
    );
    assert_eq!((writes.get(), reads.get()), (1, 0));
    let (_control, _owner, mut read, writes, reads) = fixture(vec![], vec![]);
    let (_control, mut other) = joint_owner_exchange(
        DeviceId::from_u128(99),
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    assert!(
        read.poll(&mut other, || panic!("foreign device query"))
            .is_err()
    );
    assert_eq!((writes.get(), reads.get()), (0, 0));
}
#[cfg(unix)]
#[test]
fn real_nonblocking_kernel_stream_returns_feedback_and_closes_on_drop() {
    use std::os::unix::net::UnixStream;
    let (port, mut peer) = UnixStream::pair().unwrap();
    port.set_nonblocking(true).unwrap();
    peer.set_nonblocking(true).unwrap();
    let (_control, mut owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let mut read = Xl330ReadIo::new(
        port,
        DEVICE,
        DynamixelId::new(1).unwrap(),
        EventId::from_u128(8),
        time(0),
        Duration::from_nanos(10),
    )
    .unwrap();
    read.poll(&mut owner, || Ok(time(4))).unwrap();
    let mut request = [0; 14];
    peer.read_exact(&mut request).unwrap();
    assert_eq!(&request[7..12], &[2, 126, 0, 10, 0]);
    assert_eq!(read.poll(&mut owner, || Ok(time(5))).unwrap(), None);
    peer.write_all(&frame()).unwrap();
    assert_eq!(
        read.poll(&mut owner, || Ok(time(6)))
            .unwrap()
            .unwrap()
            .received_at(),
        time(6)
    );
    drop(read);
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn nonmonotonic_zero_and_overflowing_read_initialization_never_access_transport() {
    for case in 0..3 {
        let writes = Rc::new(Cell::new(0));
        let reads = Rc::new(Cell::new(0));
        let port = Port {
            writes: writes.clone(),
            reads: reads.clone(),
            write_results: VecDeque::new(),
            read_results: VecDeque::new(),
        };
        let at = match case {
            0 => Timestamp::from_nanos(ClockDomain::simulation(1).unwrap(), 0),
            1 => time(0),
            _ => time(u64::MAX - 1),
        };
        let timeout = if case == 1 {
            Duration::ZERO
        } else {
            Duration::from_nanos(10)
        };
        assert!(matches!(
            Xl330ReadIo::new(
                port,
                DEVICE,
                DynamixelId::new(1).unwrap(),
                EventId::from_u128(8),
                at,
                timeout
            ),
            Err(Xl330ReadError::Limits)
        ));
        assert_eq!((writes.get(), reads.get()), (0, 0));
    }
}
