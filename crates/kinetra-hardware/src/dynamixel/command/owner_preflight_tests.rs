use super::*;
use crate::dynamixel::command::tests::{ACK, DEVICE, profile, time, token_with_id};
use crate::{DynamixelId, joint_owner_exchange};
use kinetra_core::{ActionId, JointAction};
use std::{cell::RefCell, collections::VecDeque, io, rc::Rc};
struct Port {
    writes: Rc<RefCell<Vec<Vec<u8>>>>,
    reads: VecDeque<io::Result<Vec<u8>>>,
}
impl Read for Port {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let b = self.reads.pop_front().expect("one planned operation")?;
        out[..b.len()].copy_from_slice(&b);
        Ok(b.len())
    }
}
impl Write for Port {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.writes.borrow_mut().push(b.to_vec());
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}
fn quiet() -> io::Result<Vec<u8>> {
    Err(io::ErrorKind::WouldBlock.into())
}
fn status(data: &[u8]) -> Vec<u8> {
    let mut body = vec![85, 0];
    for b in data {
        body.push(*b);
        if body.ends_with(&[255, 255, 253]) {
            body.push(253);
        }
    }
    let mut v = vec![255, 255, 253, 0, 1];
    v.extend(
        u16::try_from(body.len() + 2)
            .expect("bounded status")
            .to_le_bytes(),
    );
    v.extend(body);
    v.extend(crate::dynamixel::crc16(&v).to_le_bytes());
    v
}
fn data(step: usize) -> Vec<u8> {
    match step {
        0 | 6 => vec![0],
        1 => vec![176, 4, 51],
        2 => {
            let mut p = vec![0; 64];
            p[..2].copy_from_slice(&1200_u16.to_le_bytes());
            p[6] = 51;
            p[7] = 1;
            p[8] = 1;
            p[11] = 1;
            p[12] = 255;
            p[13] = 2;
            p[31] = 70;
            p[32] = 60;
            p[34] = 37;
            p[38..40].copy_from_slice(&500_u16.to_le_bytes());
            p[44..48].copy_from_slice(&20_u32.to_le_bytes());
            p[63] = 53;
            p
        }
        3 => {
            let mut p = vec![0; 35];
            p[4] = 2;
            p[34] = 5;
            p
        }
        4 => vec![0; 4],
        5 => {
            let mut p = vec![0; 27];
            p[12..16].copy_from_slice(&512_i32.to_le_bytes());
            p[24] = 50;
            p[26] = 25;
            p
        }
        _ => panic!("seven steps"),
    }
}
type Fixture = (
    crate::JointControlExchange,
    Xl330OwnerIo<Port>,
    Rc<RefCell<Vec<Vec<u8>>>>,
);
fn fixture(reads: Vec<io::Result<Vec<u8>>>) -> Fixture {
    let (c, q) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let writes = Rc::new(RefCell::new(Vec::new()));
    let a = Xl330OwnerIo::new(
        Port {
            writes: writes.clone(),
            reads: reads.into(),
        },
        q,
        DEVICE,
        DynamixelId::new(1).expect("id"),
        profile(),
        Duration::from_nanos(30),
    )
    .expect("owner");
    (c, a, writes)
}
fn begin(a: &mut Xl330OwnerIo<Port>, budget: u64) {
    a.begin_preflight(
        EventId::from_u128(77),
        Duration::from_nanos(budget),
        Duration::from_nanos(30),
        || Ok(time(3)),
    )
    .expect("reserve");
}
fn poll(a: &mut Xl330OwnerIo<Port>, t: u64) -> Xl330OwnerProgress {
    a.poll(|| Ok(time(t))).expect("poll")
}
#[test]
fn seven_checks_retain_same_resource_and_readback_without_health_promotion() {
    let mut reads = Vec::new();
    for s in 0..7 {
        reads.push(quiet());
        reads.push(Ok(status(&data(s))));
    }
    reads.push(quiet());
    reads.push(Ok(ACK.to_vec()));
    let (mut control, mut actor, writes) = fixture(reads);
    begin(&mut actor, 70);
    assert!(writes.borrow().is_empty());
    assert!(matches!(
        actor.begin_feedback(EventId::from_u128(78), Duration::from_nanos(20), || panic!(
            "busy before sampling"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    for t in 4..25 {
        poll(&mut actor, t);
    }
    let evidence = actor.take_preflight().expect("single record");
    assert_eq!(evidence.event_id, EventId::from_u128(77));
    assert_eq!(evidence.device_id, DEVICE);
    assert_eq!(evidence.session_id, SessionId::from_u128(33));
    assert_eq!(evidence.readback.started_at(), time(3));
    assert_eq!(evidence.readback.completed_at(), time(24));
    assert_eq!(evidence.readback.feedback().1, time(21));
    assert_eq!(evidence.readback.profile(), profile());
    for (index, step) in evidence.steps.iter().enumerate() {
        let n = u64::try_from(index).expect("seven steps");
        assert_eq!(step.first_offer_at, time(5 + 3 * n));
        assert_eq!(step.received_at, time(6 + 3 * n));
        assert_eq!(step.request_bytes_written, if index == 1 { 10 } else { 14 });
    }
    assert_eq!(actor.take_preflight(), None);
    assert_eq!(writes.borrow().len(), 7);
    assert!(writes.borrow().iter().all(|b| b[7] == 1 || b[7] == 2));
    assert!(matches!(
        actor.begin_preflight(
            EventId::from_u128(79),
            Duration::from_nanos(20),
            Duration::from_nanos(10),
            || panic!("no restart")
        ),
        Err(Xl330OwnerError::Busy)
    ));
    control
        .submit(
            token_with_id(JointAction::Stop, ActionId::from_u128(8)),
            time(90),
            || Ok(time(25)),
        )
        .expect("Stop");
    poll(&mut actor, 26);
    poll(&mut actor, 27);
    poll(&mut actor, 28);
    poll(&mut actor, 29);
    assert_eq!(writes.borrow().len(), 8);
    assert_eq!(&writes.borrow()[7][7..14], &[3, 104, 0, 0, 0, 0, 0]);
    assert!(control.poll_completion().expect("completion").is_some());
}
#[test]
fn torque_enabled_or_crc_rejection_retains_first_fault_and_never_retries() {
    for corrupt in [false, true] {
        let mut response = status(&[u8::from(!corrupt)]);
        if corrupt {
            response[9] ^= 1;
        }
        let (_c, mut actor, writes) = fixture(vec![quiet(), Ok(response)]);
        begin(&mut actor, 70);
        poll(&mut actor, 4);
        poll(&mut actor, 5);
        assert!(matches!(
            actor.poll(|| Ok(time(6))),
            Err(Xl330OwnerError::Preflight(_))
        ));
        let fault = actor.preflight_fault().expect("first fault");
        assert_eq!(fault.step, Xl330PreflightStep::InitialTorque);
        assert_eq!(fault.request_bytes_written, 14);
        assert_eq!(fault.first_offer_at, Some(time(5)));
        assert_eq!(fault.last_verified_at, time(6));
        assert!(matches!(
            fault.cause,
            Xl330OwnerPreflightCause::Check(Xl330PreflightError::Readback { address: 64, .. })
                | Xl330OwnerPreflightCause::Read(Xl330ReadFault::Protocol(_))
        ));
        assert_eq!(poll(&mut actor, 7), Xl330OwnerProgress::Closed);
        assert_eq!(actor.preflight_fault(), Some(fault));
        assert_eq!(writes.borrow().len(), 1);
        assert_eq!(actor.take_preflight(), None);
    }
}
#[test]
fn original_total_deadline_caps_a_delayed_first_offer_and_silent_reply() {
    let (_c, mut actor, writes) = fixture(vec![quiet(), quiet()]);
    begin(&mut actor, 7);
    poll(&mut actor, 4);
    poll(&mut actor, 8);
    poll(&mut actor, 9);
    assert!(matches!(
        actor.poll(|| Ok(time(10))),
        Err(Xl330OwnerError::Preflight(_))
    ));
    let f = actor.preflight_fault().expect("deadline");
    assert_eq!(
        f.cause,
        Xl330OwnerPreflightCause::Read(Xl330ReadFault::Timeout)
    );
    assert_eq!(f.last_verified_at, time(10));
    assert_eq!(f.first_offer_at, Some(time(8)));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn queued_stop_is_settled_as_failed_without_unqualified_actuator_bytes() {
    let (mut c, mut a, writes) = fixture(vec![quiet()]);
    begin(&mut a, 70);
    poll(&mut a, 4);
    poll(&mut a, 5);
    c.submit(
        token_with_id(JointAction::Stop, ActionId::from_u128(8)),
        time(90),
        || Ok(time(6)),
    )
    .expect("Stop custody");
    assert!(matches!(
        a.poll(|| Ok(time(7))),
        Err(Xl330OwnerError::Preflight(
            Xl330OwnerPreflightError::CommandQueued
        ))
    ));
    let f = a.preflight_fault().expect("fault");
    assert_eq!(f.cause, Xl330OwnerPreflightCause::CommandQueued);
    assert_eq!(f.request_bytes_written, 14);
    assert_eq!(f.last_verified_at, time(7));
    for t in 8..12 {
        poll(&mut a, t);
    }
    assert!(matches!(
        c.poll_completion().expect("settlement"),
        Some(kinetra_core::JointDeviceCompletion::Failed { .. })
    ));
    assert_eq!(poll(&mut a, 12), Xl330OwnerProgress::Closed);
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn invalid_limits_preserve_resource_and_reject_before_sampling() {
    let (_c, mut a, writes) = fixture(vec![quiet()]);
    assert!(matches!(
        a.begin_preflight(
            EventId::from_u128(77),
            Duration::ZERO,
            Duration::from_nanos(30),
            || panic!("invalid before clock")
        ),
        Err(Xl330OwnerError::Preflight(_))
    ));
    assert!(writes.borrow().is_empty());
    begin(&mut a, 70);
    poll(&mut a, 4);
}

#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
#[test]
fn kernel_serial_preflight_transfers_no_handle_and_keeps_exclusive_custody() {
    use std::os::unix::ffi::OsStrExt;
    let peer =
        rustix::pty::openpt(rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY)
            .expect("PTY");
    rustix::pty::grantpt(&peer).expect("grant");
    rustix::pty::unlockpt(&peer).expect("unlock");
    let name = rustix::pty::ptsname(&peer, Vec::new()).expect("name");
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(name.as_bytes()));
    let flags = rustix::fs::fcntl_getfl(&peer).expect("flags");
    rustix::fs::fcntl_setfl(&peer, flags | rustix::fs::OFlags::NONBLOCK).expect("nonblocking peer");
    let (mut control, q) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let mut actor = Xl330OwnerIo::acquire_serial(
        path,
        q,
        DEVICE,
        DynamixelId::new(1).expect("id"),
        profile(),
        Duration::from_nanos(30),
    )
    .expect("serial owner");
    actor
        .begin_preflight(
            EventId::from_u128(77),
            Duration::from_nanos(70),
            Duration::from_nanos(30),
            || Ok(time(3)),
        )
        .expect("reserve");
    let mut wire = [0; 128];
    for (i, address) in [
        Some(64_u16),
        None,
        Some(0),
        Some(64),
        Some(104),
        Some(120),
        Some(64),
    ]
    .into_iter()
    .enumerate()
    {
        let n = u64::try_from(i).expect("bounded index");
        actor.poll(|| Ok(time(4 + 3 * n))).expect("quiet");
        assert_eq!(
            rustix::io::read(&peer, &mut wire[..])
                .expect_err("no request yet")
                .kind(),
            io::ErrorKind::WouldBlock
        );
        actor.poll(|| Ok(time(5 + 3 * n))).expect("request");
        let bytes = rustix::io::read(&peer, &mut wire[..]).expect("request bytes");
        assert_eq!(bytes, if address.is_none() { 10 } else { 14 });
        if let Some(address) = address {
            assert_eq!(wire[7], 2);
            assert_eq!(u16::from_le_bytes([wire[8], wire[9]]), address);
        } else {
            assert_eq!(wire[7], 1);
        }
        let response = status(&data(i));
        assert_eq!(
            rustix::io::write(&peer, &response).expect("status"),
            response.len()
        );
        actor.poll(|| Ok(time(6 + 3 * n))).expect("inspect");
        assert!(crate::Xl330SerialTransport::open(path, &profile()).is_err());
    }
    let evidence = actor.take_preflight().expect("readback");
    assert_eq!(evidence.steps[6].received_at, time(24));
    control
        .submit(
            token_with_id(JointAction::Stop, ActionId::from_u128(8)),
            time(90),
            || Ok(time(25)),
        )
        .expect("Stop custody");
    actor.poll(|| Ok(time(26))).expect("quiet before Stop");
    actor.poll(|| Ok(time(27))).expect("Stop write");
    assert_eq!(
        rustix::io::read(&peer, &mut wire[..]).expect("Stop bytes"),
        16
    );
    assert_eq!(&wire[7..14], &[3, 104, 0, 0, 0, 0, 0]);
    assert_eq!(rustix::io::write(&peer, &ACK).expect("ACK"), ACK.len());
    actor.poll(|| Ok(time(28))).expect("ACK inspect");
    actor.poll(|| Ok(time(29))).expect("publish");
    assert!(control.poll_completion().expect("completion").is_some());
    drop(actor);
    let _next =
        crate::Xl330SerialTransport::open(path, &profile()).expect("Drop releases serial custody");
}

#[test]
fn post_request_clock_failure_keeps_prefix_and_previous_anchor_without_more_io() {
    let (_c, mut actor, writes) = fixture(vec![quiet()]);
    begin(&mut actor, 70);
    poll(&mut actor, 4);
    let mut samples = 0;
    let result = actor.poll(|| {
        samples += 1;
        if samples == 3 {
            Err(TimeError::Overflow)
        } else {
            Ok(time(5))
        }
    });
    assert!(matches!(result, Err(Xl330OwnerError::Preflight(_))));
    let fault = actor.preflight_fault().expect("first fault");
    assert_eq!(
        fault.cause,
        Xl330OwnerPreflightCause::Read(Xl330ReadFault::Exchange(crate::JointExchangeError::Clock(
            TimeError::Overflow
        )))
    );
    assert_eq!(fault.request_bytes_written, 14);
    assert_eq!(fault.first_offer_at, Some(time(5)));
    assert_eq!(fault.last_verified_at, time(5));
    assert!(fault.completed_steps.iter().all(Option::is_none));
    assert_eq!(writes.borrow().len(), 1);
    assert_eq!(poll(&mut actor, 6), Xl330OwnerProgress::Closed);
    assert_eq!(actor.preflight_fault(), Some(fault));
}

#[test]
fn later_readback_failure_preserves_prior_step_times_without_publishing_success() {
    let mut reads = Vec::new();
    for step in 0..4 {
        let mut p = data(step);
        if step == 3 {
            p[0] = 1;
        }
        reads.push(quiet());
        reads.push(Ok(status(&p)));
    }
    let (_c, mut a, writes) = fixture(reads);
    begin(&mut a, 70);
    for t in 4..15 {
        poll(&mut a, t);
    }
    assert!(matches!(
        a.poll(|| Ok(time(15))),
        Err(Xl330OwnerError::Preflight(_))
    ));
    let f = a.preflight_fault().expect("first RAM rejection");
    assert_eq!(f.step, Xl330PreflightStep::Ram);
    assert!(matches!(
        f.cause,
        Xl330OwnerPreflightCause::Check(Xl330PreflightError::Readback {
            address: 64,
            actual: 1,
            expected: 0,
            ..
        })
    ));
    for i in 0..3 {
        assert_eq!(
            f.completed_steps[i].expect("prior step").received_at,
            time(6 + 3 * u64::try_from(i).expect("index"))
        );
    }
    assert!(f.completed_steps[3..].iter().all(Option::is_none));
    assert_eq!(f.last_verified_at, time(15));
    assert_eq!(writes.borrow().len(), 4);
    assert_eq!(a.take_preflight(), None);
    assert_eq!(poll(&mut a, 16), Xl330OwnerProgress::Closed);
    assert_eq!(a.preflight_fault(), Some(f));
}

#[test]
fn failed_pre_io_clock_keeps_the_actual_queued_work_sample_without_inventing_time() {
    let (_c, mut a, writes) = fixture(vec![quiet()]);
    begin(&mut a, 70);
    poll(&mut a, 4);
    let mut count = 0;
    assert!(
        a.poll(|| {
            count += 1;
            if count == 1 {
                Ok(time(5))
            } else {
                Err(TimeError::Overflow)
            }
        })
        .is_err()
    );
    let f = a.preflight_fault().expect("clock fault");
    assert_eq!(f.last_verified_at, time(5));
    assert_eq!(f.request_bytes_written, 0);
    assert!(writes.borrow().is_empty());
    assert_eq!(poll(&mut a, 6), Xl330OwnerProgress::Closed);
    assert_eq!(a.preflight_fault(), Some(f));
}
