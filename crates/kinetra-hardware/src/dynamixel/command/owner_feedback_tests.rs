use super::*;

#[path = "owner_operational_tests.rs"]
mod operational;
use crate::dynamixel::command::tests::{ACK, DEVICE, profile, time, token_with_id};
use crate::joint_owner_exchange;
use kinetra_core::{ActionId, JointDeviceCompletion, JointDeviceFailure, SessionId};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Read, Write},
    rc::Rc,
};
fn frame() -> Vec<u8> {
    let mut v = vec![255, 255, 253, 0, 1, 14, 0, 85, 0];
    v.extend(20i16.to_le_bytes());
    v.extend(0i32.to_le_bytes());
    v.extend(512i32.to_le_bytes());
    let crc = crate::dynamixel::crc16(&v);
    v.extend(crc.to_le_bytes());
    v
}
struct Port {
    writes: Rc<RefCell<Vec<Vec<u8>>>>,
    responses: VecDeque<io::Result<Vec<u8>>>,
}
impl Write for Port {
    fn write(&mut self, p: &[u8]) -> io::Result<usize> {
        self.writes.borrow_mut().push(p.to_vec());
        Ok(p.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}
impl Read for Port {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let v = self.responses.pop_front().unwrap()?;
        out[..v.len()].copy_from_slice(&v);
        Ok(v.len())
    }
}
type Fixture = (
    crate::JointControlExchange,
    Xl330OwnerIo<Port>,
    Rc<RefCell<Vec<Vec<u8>>>>,
);
fn fixture(responses: Vec<io::Result<Vec<u8>>>) -> Fixture {
    let (control, owner) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .unwrap();
    let writes = Rc::new(RefCell::new(Vec::new()));
    let port = Port {
        writes: writes.clone(),
        responses: responses.into(),
    };
    (
        control,
        Xl330OwnerIo::new(
            port,
            owner,
            DEVICE,
            super::super::DynamixelId::new(1).unwrap(),
            profile(),
            Duration::from_nanos(30),
        )
        .unwrap(),
        writes,
    )
}
fn quiet() -> io::Result<Vec<u8>> {
    Err(io::Error::from(io::ErrorKind::WouldBlock))
}
fn poll(actor: &mut Xl330OwnerIo<Port>, n: u64) -> Xl330OwnerProgress {
    actor.poll(|| Ok(time(n))).unwrap()
}
fn stop(control: &mut crate::JointControlExchange, id: u128, n: u64) {
    control
        .submit(
            token_with_id(kinetra_core::JointAction::Stop, ActionId::from_u128(id)),
            time(90),
            || Ok(time(n)),
        )
        .unwrap();
}
#[test]
fn residual_input_closes_before_any_read_request_and_retains_original_event() {
    let (_control, mut actor, writes) = fixture(vec![Ok(ACK.to_vec())]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    assert!(matches!(
        actor.poll(|| Ok(time(4))),
        Err(Xl330OwnerError::Read(_))
    ));
    let fault = actor.read_fault().unwrap();
    assert_eq!(fault.event_id, EventId::from_u128(77));
    assert_eq!(
        fault.cause,
        Xl330ReadFault::UnexpectedInput { bytes: ACK.len() }
    );
    assert_eq!(fault.request_bytes_written, 0);
    assert_eq!(fault.first_offer_at, None);
    assert_eq!(fault.last_verified_at, time(4));
    assert!(writes.borrow().is_empty());
    assert_eq!(poll(&mut actor, 5), Xl330OwnerProgress::Closed);
    assert_eq!(actor.read_fault(), Some(fault));
}
#[test]
fn post_read_clock_failure_keeps_actual_command_take_anchor_without_new_write() {
    let (mut control, mut actor, writes) = fixture(vec![quiet(), Ok(frame())]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    poll(&mut actor, 6);
    stop(&mut control, 8, 7);
    let mut calls = 0;
    assert!(
        actor
            .poll(|| {
                calls += 1;
                if calls == 1 {
                    Ok(time(8))
                } else {
                    Err(TimeError::Overflow)
                }
            })
            .is_err()
    );
    let fault = actor.fault().unwrap();
    assert_eq!(fault.last_verified_at, time(8));
    assert_eq!(fault.bytes_written, 0);
    assert_eq!(fault.handoff_at, None);
    assert_eq!(writes.borrow().len(), 1);
    assert!(actor.take_feedback().is_some());
}
#[test]
fn read_frame_finishes_then_queued_stop_runs_while_raw_evidence_remains_retained() {
    let (mut control, mut actor, writes) =
        fixture(vec![quiet(), Ok(frame()), quiet(), Ok(ACK.to_vec())]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    assert!(writes.borrow().is_empty());
    poll(&mut actor, 5);
    stop(&mut control, 8, 5);
    assert!(matches!(
        actor.begin_feedback(EventId::from_u128(78), Duration::from_nanos(30), || panic!(
            "busy clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 6) else {
        panic!("feedback")
    };
    assert_eq!(raw.first_offer_at(), time(5));
    assert_eq!(raw.received_at(), time(6));
    assert!(matches!(
        poll(&mut actor, 7),
        Xl330OwnerProgress::Executing {
            bytes_written: 0,
            ..
        }
    ));
    assert_eq!(writes.borrow().len(), 1);
    poll(&mut actor, 8);
    let Xl330OwnerProgress::CompletionPending(ack) = poll(&mut actor, 9) else {
        panic!("ack")
    };
    poll(&mut actor, 10);
    assert_eq!(control.poll_completion().unwrap(), Some(ack));
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(actor.take_feedback(), None);
    assert_eq!(
        writes.borrow().iter().map(|p| p[7]).collect::<Vec<_>>(),
        vec![2, 3]
    );
}
#[test]
fn queued_command_and_unpublished_ack_prevent_starting_feedback_without_native_activity() {
    let (mut control, mut actor, writes) = fixture(vec![Ok(ACK.to_vec())]);
    stop(&mut control, 8, 4);
    assert!(matches!(
        actor.begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || Ok(
            time(4)
        )),
        Err(Xl330OwnerError::Busy)
    ));
    assert!(writes.borrow().is_empty());
    poll(&mut actor, 5);
    poll(&mut actor, 6);
    poll(&mut actor, 7);
    assert!(matches!(
        actor.begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || panic!(
            "pending clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn read_failure_preserves_event_and_settles_queued_command_without_actuator_write() {
    let mut corrupt = frame();
    corrupt[19] ^= 1;
    let (mut control, mut actor, writes) = fixture(vec![quiet(), Ok(corrupt)]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    stop(&mut control, 8, 5);
    assert!(matches!(
        actor.poll(|| Ok(time(6))),
        Err(Xl330OwnerError::Read(_))
    ));
    let fault = actor.read_fault().unwrap();
    assert_eq!(fault.event_id, EventId::from_u128(77));
    assert_eq!(fault.request_bytes_written, 14);
    assert_eq!(fault.last_verified_at, time(6));
    assert_eq!(actor.fault(), None);
    assert!(matches!(
        poll(&mut actor, 7),
        Xl330OwnerProgress::FailureAwaitingClock { .. }
    ));
    let expected = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(8),
        reason: JointDeviceFailure::Transport,
    };
    assert_eq!(
        poll(&mut actor, 8),
        Xl330OwnerProgress::CompletionPending(expected)
    );
    poll(&mut actor, 9);
    assert_eq!(control.poll_completion().unwrap(), Some(expected));
    assert_eq!(poll(&mut actor, 10), Xl330OwnerProgress::Closed);
    assert_eq!(actor.read_fault(), Some(fault));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn retained_feedback_blocks_next_read_and_explicit_publication_preserves_supplied_acquisition() {
    let (control, mut actor, writes) = fixture(vec![quiet(), Ok(frame())]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 6) else {
        panic!("feedback")
    };
    assert_eq!(
        poll(&mut actor, 7),
        Xl330OwnerProgress::FeedbackPending(raw)
    );
    assert!(matches!(
        actor.begin_feedback(EventId::from_u128(78), Duration::from_nanos(30), || panic!(
            "full raw slot clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    let observation = raw.feedback().observation(DEVICE, time(5)).unwrap();
    let state = JointState::new(
        observation,
        kinetra_core::StateSourceId::from_u128(44),
        kinetra_core::StateVersion::new(1),
        time(30),
    )
    .unwrap();
    let published_raw = actor
        .publish_feedback(
            state,
            Health::new(kinetra_core::HealthStatus::Healthy, time(6)),
            || Ok(time(8)),
        )
        .unwrap();
    assert_eq!(published_raw, raw);
    assert_eq!(actor.take_feedback(), None);
    let endpoint = crate::JointExchangeDevice::new(
        control,
        kinetra_core::StateSourceId::from_u128(44),
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        || Ok(time(9)),
    )
    .unwrap();
    assert_eq!(endpoint.cached_feedback().unwrap().state(), state);
    assert_eq!(
        endpoint
            .cached_feedback()
            .unwrap()
            .state()
            .observation()
            .observed_at(),
        time(5)
    );
    assert_ne!(state.observation().observed_at(), raw.received_at());
    assert_eq!(writes.borrow().len(), 1);
}
fn state_for(raw: Xl330ReadEvidence, acquired: Timestamp) -> JointState {
    JointState::new(
        raw.feedback().observation(DEVICE, acquired).unwrap(),
        kinetra_core::StateSourceId::from_u128(44),
        kinetra_core::StateVersion::new(1),
        acquired.checked_add(Duration::from_nanos(30)).unwrap(),
    )
    .unwrap()
}
fn read_fixture() -> Fixture {
    let (control, mut actor, writes) = fixture(vec![quiet(), Ok(frame())]);
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    poll(&mut actor, 6);
    (control, actor, writes)
}
fn healthy() -> Health {
    Health::new(kinetra_core::HealthStatus::Healthy, time(6))
}
#[test]
fn first_wrong_source_publication_retains_raw_and_reserved_stop_still_executes() {
    let (control, mut actor, writes) =
        fixture(vec![quiet(), Ok(frame()), quiet(), Ok(ACK.to_vec())]);
    let now = Rc::new(std::cell::Cell::new(1));
    let clock = now.clone();
    let mut endpoint = crate::JointExchangeDevice::new(
        control,
        kinetra_core::StateSourceId::from_u128(44),
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(3))
        })
        .unwrap();
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 6) else {
        panic!("raw")
    };
    let original = state_for(raw, time(5));
    let wrong = JointState::new(
        original.observation(),
        kinetra_core::StateSourceId::from_u128(55),
        original.version(),
        original.valid_until(),
    )
    .unwrap();
    assert!(matches!(
        actor.publish_feedback(wrong, healthy(), || Ok(time(8))),
        Err(Xl330OwnerError::FeedbackPublication(
            crate::JointEndpointError::Feedback(crate::JointFeedbackError::Identity)
        ))
    ));
    now.set(9);
    assert_eq!(
        endpoint.cached_feedback(),
        Err(crate::JointEndpointError::Feedback(
            crate::JointFeedbackError::Identity
        ))
    );
    now.set(10);
    kinetra_core::JointDevice::submit(
        &mut endpoint,
        token_with_id(kinetra_core::JointAction::Stop, ActionId::from_u128(8)),
    )
    .unwrap();
    poll(&mut actor, 11);
    poll(&mut actor, 12);
    let Xl330OwnerProgress::CompletionPending(ack) = poll(&mut actor, 13) else {
        panic!("ack")
    };
    assert_eq!(
        poll(&mut actor, 14),
        Xl330OwnerProgress::CompletionPublished(ack)
    );
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(actor.read_fault(), None);
    assert_eq!(actor.fault(), None);
    assert_eq!(
        writes.borrow().iter().map(|p| p[7]).collect::<Vec<_>>(),
        vec![2, 3]
    );
}
#[test]
fn taken_raw_cannot_be_republished_or_used_to_invent_another_native_record() {
    let (_control, mut actor, writes) = read_fixture();
    let raw = actor.take_feedback().unwrap();
    assert!(matches!(
        actor.publish_feedback(state_for(raw, time(5)), healthy(), || panic!(
            "no raw clock"
        )),
        Err(Xl330OwnerError::FeedbackBinding(
            Xl330FeedbackBindingError::Missing
        ))
    ));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn measurement_and_device_mismatch_retain_raw_without_sampling_or_publishing() {
    let (_control, mut actor, writes) = read_fixture();
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 7) else {
        panic!("raw")
    };
    let original = state_for(raw, time(5));
    for device in [DEVICE, kinetra_core::DeviceId::from_u128(99)] {
        let observation = kinetra_core::JointObservation::new(
            device,
            time(5),
            kinetra_core::JointAngle::new(0.0).unwrap(),
            original.observation().velocity(),
            original.observation().current(),
        );
        let wrong =
            JointState::new(observation, original.source(), original.version(), time(30)).unwrap();
        assert!(matches!(
            actor.publish_feedback(wrong, healthy(), || panic!("mismatch clock")),
            Err(Xl330OwnerError::FeedbackBinding(
                Xl330FeedbackBindingError::Observation
            ))
        ));
    }
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn future_and_foreign_acquisition_cannot_be_bound_to_earlier_local_reception() {
    let (_control, mut actor, writes) = read_fixture();
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 7) else {
        panic!("raw")
    };
    let foreign = Timestamp::from_nanos(kinetra_core::ClockDomain::monotonic(99).unwrap(), 5);
    for acquired in [time(7), foreign] {
        assert!(matches!(
            actor.publish_feedback(state_for(raw, acquired), healthy(), || panic!(
                "invalid time clock"
            )),
            Err(Xl330OwnerError::FeedbackBinding(
                Xl330FeedbackBindingError::Clock(_)
            ))
        ));
    }
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(writes.borrow().len(), 1);
}
#[test]
fn clock_failed_publication_retains_raw_and_valid_binding_preserves_pre_offer_acquisition() {
    let (control, mut actor, writes) = read_fixture();
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 7) else {
        panic!("raw")
    };
    let state = state_for(raw, time(2));
    assert!(matches!(
        actor.publish_feedback(state, healthy(), || Err(TimeError::Overflow)),
        Err(Xl330OwnerError::FeedbackPublication(_))
    ));
    // Shared clock failures are terminal; the original record remains inspectable,
    // and no failed publication consumes it or manufactures another read.
    assert_eq!(actor.take_feedback(), Some(raw));
    assert_eq!(writes.borrow().len(), 1);
    drop(control);
    let (control, mut actor, writes) = read_fixture();
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(&mut actor, 7) else {
        panic!("raw")
    };
    let state = state_for(raw, time(2));
    assert_eq!(
        actor
            .publish_feedback(state, healthy(), || Ok(time(8)))
            .unwrap(),
        raw
    );
    assert!(matches!(
        actor.publish_feedback(state, healthy(), || panic!("duplicate publication")),
        Err(Xl330OwnerError::FeedbackBinding(
            Xl330FeedbackBindingError::Missing
        ))
    ));
    let endpoint = crate::JointExchangeDevice::new(
        control,
        kinetra_core::StateSourceId::from_u128(44),
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        || Ok(time(9)),
    )
    .unwrap();
    assert_eq!(endpoint.cached_feedback().unwrap().state(), state);
    actor
        .begin_feedback(EventId::from_u128(78), Duration::from_nanos(30), || {
            Ok(time(10))
        })
        .unwrap();
    assert_eq!(writes.borrow().len(), 1);
}
#[cfg(unix)]
#[test]
fn kernel_stream_survives_command_read_command_ownership_transfers() {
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
    let mut actor = Xl330OwnerIo::new(
        port,
        owner,
        DEVICE,
        super::super::DynamixelId::new(1).unwrap(),
        profile(),
        Duration::from_nanos(30),
    )
    .unwrap();
    stop(&mut control, 8, 4);
    actor.poll(|| Ok(time(5))).unwrap();
    actor.poll(|| Ok(time(6))).unwrap();
    let mut command = [0; 16];
    peer.read_exact(&mut command).unwrap();
    peer.write_all(&ACK).unwrap();
    actor.poll(|| Ok(time(7))).unwrap();
    actor.poll(|| Ok(time(8))).unwrap();
    control.poll_completion().unwrap().unwrap();
    actor
        .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
            Ok(time(9))
        })
        .unwrap();
    actor.poll(|| Ok(time(10))).unwrap();
    actor.poll(|| Ok(time(11))).unwrap();
    let mut read = [0; 14];
    peer.read_exact(&mut read).unwrap();
    assert_eq!(read[7], 2);
    peer.write_all(&frame()).unwrap();
    actor.poll(|| Ok(time(12))).unwrap();
    stop(&mut control, 9, 13);
    actor.poll(|| Ok(time(14))).unwrap();
    actor.poll(|| Ok(time(15))).unwrap();
    peer.read_exact(&mut command).unwrap();
    assert_eq!(command[7], 3);
    peer.write_all(&ACK).unwrap();
    actor.poll(|| Ok(time(16))).unwrap();
    actor.poll(|| Ok(time(17))).unwrap();
    control.poll_completion().unwrap().unwrap();
    assert_eq!(actor.take_feedback().unwrap().received_at(), time(12));
    drop(actor);
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}
