use super::*;
use crate::dynamixel::command::tests::{ACK, DEVICE, profile, time, token_with_id};
use crate::{Xl330ReadFault, joint_owner_exchange};
use kinetra_core::{ActionId, ClockDomain, JointAction};
use std::{cell::Cell, collections::VecDeque, io, rc::Rc};
const SESSION: SessionId = SessionId::from_u128(33);
fn cadence(timeout: u64) -> Xl330FeedbackCadence {
    Xl330FeedbackCadence::new(
        DEVICE,
        SESSION,
        time(3),
        Duration::from_nanos(10),
        Duration::from_nanos(timeout),
    )
    .unwrap()
}
#[test]
fn half_open_release_grid_skips_a_long_pause_without_catchup_or_drift() {
    let mut grid = cadence(3);
    assert!(grid.release(time(3)).unwrap());
    assert_eq!(grid.next_release_at(), time(13));
    assert!(!grid.release(time(12)).unwrap());
    assert!(grid.release(time(13)).unwrap());
    assert_eq!(grid.next_release_at(), time(23));
    assert!(grid.release(time(1003)).unwrap());
    assert_eq!(grid.next_release_at(), time(1013));
    assert!(!grid.release(time(1003)).unwrap());
}
#[test]
fn invalid_limits_and_first_clock_or_grid_failure_never_create_another_release() {
    for (start, period, timeout) in [
        (time(0), 0, 1),
        (time(0), 1, 0),
        (time(u64::MAX), 1, 1),
        (
            Timestamp::from_nanos(ClockDomain::realtime(1).unwrap(), 0),
            1,
            1,
        ),
    ] {
        assert!(matches!(
            Xl330FeedbackCadence::new(
                DEVICE,
                SESSION,
                start,
                Duration::from_nanos(period),
                Duration::from_nanos(timeout)
            ),
            Err(Xl330CadenceError::Limits)
        ));
    }
    for bad in [
        time(2),
        Timestamp::from_nanos(ClockDomain::monotonic(99).unwrap(), 3),
        time(u64::MAX),
    ] {
        let mut grid = cadence(3);
        let first = grid.release(bad).unwrap_err();
        assert_eq!(grid.fault(), Some(first));
        assert_eq!(grid.release(time(4)), Err(first));
        assert_eq!(grid.next_release_at(), time(3));
    }
    let mut grid = Xl330FeedbackCadence::new(
        DEVICE,
        SESSION,
        time(u64::MAX - 19),
        Duration::from_nanos(10),
        Duration::from_nanos(1),
    )
    .unwrap();
    assert_eq!(
        grid.release(time(u64::MAX - 1)),
        Err(Xl330CadenceError::Clock(TimeError::Overflow))
    );
}
struct Port {
    reads: Rc<Cell<usize>>,
    writes: Rc<Cell<usize>>,
    responses: VecDeque<io::Result<Vec<u8>>>,
}
impl Read for Port {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        let bytes = self
            .responses
            .pop_front()
            .expect("reviewed operation script")?;
        out[..bytes.len()].copy_from_slice(&bytes);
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
type Fixture = (
    crate::JointControlExchange,
    Xl330OwnerIo<Port>,
    Rc<Cell<usize>>,
    Rc<Cell<usize>>,
);
fn fixture(responses: Vec<io::Result<Vec<u8>>>) -> Fixture {
    let (control, owner) =
        joint_owner_exchange(DEVICE, SESSION, time(0), Duration::from_micros(1)).unwrap();
    let reads = Rc::new(Cell::new(0));
    let writes = Rc::new(Cell::new(0));
    let port = Port {
        reads: reads.clone(),
        writes: writes.clone(),
        responses: responses.into(),
    };
    (
        control,
        Xl330OwnerIo::new(
            port,
            owner,
            DEVICE,
            crate::DynamixelId::new(1).unwrap(),
            profile(),
            Duration::from_nanos(30),
        )
        .unwrap(),
        reads,
        writes,
    )
}
fn quiet() -> io::Result<Vec<u8>> {
    Err(io::ErrorKind::WouldBlock.into())
}
fn frame() -> Vec<u8> {
    let mut v = vec![255, 255, 253, 0, 1, 14, 0, 85, 0];
    v.extend([0u8; 10]);
    v.extend(crate::dynamixel::crc16(&v).to_le_bytes());
    v
}
fn poll(
    actor: &mut Xl330OwnerIo<Port>,
    grid: &mut Xl330FeedbackCadence,
    at: u64,
) -> Xl330OwnerProgress {
    actor
        .poll_with_feedback(grid, EventId::from_u128(u128::from(at) + 70), || {
            Ok(time(at))
        })
        .unwrap()
}
fn stop(control: &mut crate::JointControlExchange, at: u64) {
    control
        .submit(
            token_with_id(JointAction::Stop, ActionId::from_u128(8)),
            time(90),
            || Ok(time(at)),
        )
        .unwrap();
}
#[test]
fn scheduled_reads_wait_for_grid_and_retained_evidence_without_extra_native_work() {
    let (_control, mut actor, reads, writes) = fixture(vec![quiet(), Ok(frame())]);
    let mut grid = cadence(3);
    assert_eq!(
        poll(&mut actor, &mut grid, 3),
        Xl330OwnerProgress::ReadingFeedback {
            event_id: EventId::from_u128(73),
            request_bytes_written: 0
        }
    );
    assert_eq!((reads.get(), writes.get()), (0, 0));
    poll(&mut actor, &mut grid, 4);
    assert_eq!((reads.get(), writes.get()), (1, 0));
    poll(&mut actor, &mut grid, 5);
    assert_eq!((reads.get(), writes.get()), (1, 1));
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, &mut grid, 6) else {
        panic!("raw")
    };
    assert_eq!(raw.event_id(), EventId::from_u128(73));
    assert_eq!(raw.first_offer_at(), time(5));
    assert_eq!(
        poll(&mut actor, &mut grid, 7),
        Xl330OwnerProgress::FeedbackPending(raw)
    );
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(poll(&mut actor, &mut grid, 8), Xl330OwnerProgress::Idle);
    assert_eq!((reads.get(), writes.get()), (2, 1));
    assert!(matches!(
        poll(&mut actor, &mut grid, 13),
        Xl330OwnerProgress::ReadingFeedback { .. }
    ));
    assert_eq!((reads.get(), writes.get()), (2, 1));
    assert_eq!(grid.next_release_at(), time(23));
}
#[test]
fn stop_overtakes_unsent_read_reservation_and_keeps_exact_completion_priority() {
    let (mut control, mut actor, reads, writes) = fixture(vec![quiet(), Ok(ACK.to_vec())]);
    let mut grid = cadence(3);
    poll(&mut actor, &mut grid, 3);
    stop(&mut control, 4);
    assert_eq!(
        poll(&mut actor, &mut grid, 4),
        Xl330OwnerProgress::FeedbackDeferred {
            event_id: EventId::from_u128(73),
            deferred_at: time(4)
        }
    );
    assert_eq!((reads.get(), writes.get()), (0, 0));
    assert!(matches!(
        poll(&mut actor, &mut grid, 5),
        Xl330OwnerProgress::Executing { .. }
    ));
    assert_eq!((reads.get(), writes.get()), (1, 0));
    poll(&mut actor, &mut grid, 6);
    assert_eq!(writes.get(), 1);
    let Xl330OwnerProgress::CompletionPending(ack) = poll(&mut actor, &mut grid, 7) else {
        panic!("ack")
    };
    assert_eq!(
        poll(&mut actor, &mut grid, 8),
        Xl330OwnerProgress::CompletionPublished(ack)
    );
    assert_eq!(control.poll_completion().unwrap(), Some(ack));
    assert_eq!(actor.take_feedback(), None);
    assert_eq!(grid.next_release_at(), time(13));
}
#[test]
fn scheduled_polls_do_not_extend_original_response_timeout() {
    let (_control, mut actor, reads, writes) = fixture(vec![quiet(), quiet(), quiet()]);
    let mut grid = cadence(3);
    for n in 3..8 {
        poll(&mut actor, &mut grid, n);
    }
    assert!(matches!(
        actor.poll_with_feedback(&mut grid, EventId::from_u128(99), || Ok(time(8))),
        Err(Xl330OwnerError::Read(_))
    ));
    let fault = actor.read_fault().unwrap();
    assert_eq!(fault.event_id, EventId::from_u128(73));
    assert_eq!(fault.cause, Xl330ReadFault::Timeout);
    assert_eq!((reads.get(), writes.get()), (3, 1));
    assert_eq!(grid.next_release_at(), time(13));
}
#[test]
fn wrong_schedule_rejects_before_io_but_failed_grid_does_not_starve_accepted_stop() {
    let (mut control, mut actor, reads, writes) = fixture(vec![]);
    let mut wrong = Xl330FeedbackCadence::new(
        DEVICE,
        SessionId::from_u128(99),
        time(3),
        Duration::from_nanos(10),
        Duration::from_nanos(3),
    )
    .unwrap();
    assert!(matches!(
        actor.poll_with_feedback(&mut wrong, EventId::from_u128(73), || panic!("wrong clock")),
        Err(Xl330OwnerError::Cadence(Xl330CadenceError::Identity))
    ));
    let mut grid = cadence(3);
    assert!(grid.release(time(2)).is_err());
    stop(&mut control, 4);
    assert!(matches!(
        poll(&mut actor, &mut grid, 5),
        Xl330OwnerProgress::Executing { .. }
    ));
    poll(&mut actor, &mut grid, 6);
    assert_eq!((reads.get(), writes.get()), (0, 1));
}
