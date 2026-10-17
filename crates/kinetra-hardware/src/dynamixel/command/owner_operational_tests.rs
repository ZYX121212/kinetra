use super::super::*;
use super::{fixture, frame, poll, quiet, stop};
use crate::dynamixel::command::tests::{ACK, DEVICE, time};
use crate::{DynamixelError, Xl330BusWatchdog, Xl330TorqueState};
use kinetra_core::{ActionId, JointDeviceCompletion, JointDeviceFailure, SessionId};

fn operational(watchdog: u8) -> Vec<u8> {
    let mut bytes = vec![255, 255, 253, 0, 1, 39, 0, 85, 0];
    let mut data = [0; 35];
    data[0] = 1;
    data[4] = 2;
    data[34] = watchdog;
    bytes.extend(data);
    bytes.extend(crate::dynamixel::crc16(&bytes).to_le_bytes());
    bytes
}

#[test]
fn operational_record_cannot_block_stop_or_be_promoted_to_feedback() {
    let (mut control, mut actor, writes) = fixture(vec![
        quiet(),
        Ok(operational(255)),
        quiet(),
        Ok(ACK.to_vec()),
    ]);
    let event = EventId::from_u128(78);
    actor
        .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
        .expect("reserve");
    assert_eq!(
        poll(&mut actor, 4),
        Xl330OwnerProgress::ReadingOperational {
            event_id: event,
            request_bytes_written: 0
        }
    );
    assert!(writes.borrow().is_empty());
    poll(&mut actor, 5);
    stop(&mut control, 8, 5);
    let Xl330OwnerProgress::OperationalPending(raw) = poll(&mut actor, 6) else {
        panic!("raw record")
    };
    assert_eq!(raw.event_id(), event);
    assert_eq!(raw.device_id(), DEVICE);
    assert_eq!(raw.session_id(), SessionId::from_u128(33));
    assert_eq!(raw.first_offer_at(), time(5));
    assert_eq!(raw.received_at(), time(6));
    assert_eq!(raw.status().torque(), Xl330TorqueState::On);
    assert_eq!(raw.status().watchdog(), Xl330BusWatchdog::Tripped);
    assert_eq!(actor.take_feedback(), None);
    assert!(matches!(
        actor.begin_feedback(event, Duration::from_nanos(30), || panic!(
            "retained before clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    assert!(matches!(
        actor.begin_operational_status(event, Duration::from_nanos(30), || panic!(
            "retained before clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
    let mut cadence = crate::Xl330FeedbackCadence::new(
        DEVICE,
        SessionId::from_u128(33),
        time(7),
        Duration::from_nanos(10),
        Duration::from_nanos(20),
    )
    .expect("cadence");
    assert!(matches!(
        actor
            .poll_with_feedback(&mut cadence, EventId::from_u128(80), || Ok(time(7)))
            .expect("Stop before cadence"),
        Xl330OwnerProgress::Executing {
            bytes_written: 0,
            ..
        }
    ));
    poll(&mut actor, 8);
    let Xl330OwnerProgress::CompletionPending(completion) = poll(&mut actor, 9) else {
        panic!("ACK")
    };
    poll(&mut actor, 10);
    assert_eq!(
        control.poll_completion().expect("completion"),
        Some(completion)
    );
    assert_eq!(
        actor
            .poll_with_feedback(&mut cadence, EventId::from_u128(81), || Ok(time(11)))
            .expect("retained before cadence"),
        Xl330OwnerProgress::OperationalPending(raw)
    );
    assert_eq!(cadence.next_release_at(), time(7));
    assert_eq!(actor.take_operational_status(), Some(raw));
    assert_eq!(actor.take_operational_status(), None);
    assert_eq!(
        writes
            .borrow()
            .iter()
            .map(|bytes| bytes[7])
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(&writes.borrow()[0][8..12], &[64, 0, 35, 0]);
}

#[test]
fn operational_unsent_reservation_yields_to_stop_before_or_after_quiet_check() {
    for verify_quiet in [false, true] {
        let responses = if verify_quiet {
            vec![quiet(), quiet(), Ok(ACK.to_vec())]
        } else {
            vec![quiet(), Ok(ACK.to_vec())]
        };
        let (mut control, mut actor, writes) = fixture(responses);
        let event = EventId::from_u128(78);
        actor
            .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
            .expect("reserve");
        if verify_quiet {
            poll(&mut actor, 4);
        }
        stop(&mut control, 8, 5);
        assert_eq!(
            poll(&mut actor, 6),
            Xl330OwnerProgress::OperationalDeferred {
                event_id: event,
                deferred_at: time(6)
            }
        );
        assert!(writes.borrow().is_empty());
        poll(&mut actor, 7);
        poll(&mut actor, 8);
        assert_eq!(writes.borrow().len(), 1);
        assert_eq!(writes.borrow()[0][7], 3);
        assert_eq!(actor.take_operational_status(), None);
    }
}

#[test]
fn operational_invalid_register_isolates_once_and_settles_accepted_stop_without_write() {
    let (mut control, mut actor, writes) = fixture(vec![quiet(), Ok(operational(128))]);
    let event = EventId::from_u128(78);
    actor
        .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
        .expect("reserve");
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    stop(&mut control, 8, 5);
    let cause = Xl330ReadFault::Protocol(DynamixelError::RegisterValue {
        address: 98,
        value: 128,
    });
    assert!(
        matches!(actor.poll(|| Ok(time(6))), Err(Xl330OwnerError::Read(Xl330ReadError::Fault(found))) if found == cause)
    );
    let fault = actor.read_fault().expect("first fault");
    assert_eq!(fault.event_id, event);
    assert_eq!(fault.cause, cause);
    assert_eq!(fault.request_bytes_written, 14);
    assert_eq!(fault.first_offer_at, Some(time(5)));
    assert_eq!(fault.last_verified_at, time(6));
    assert_eq!(
        poll(&mut actor, 7),
        Xl330OwnerProgress::FailureAwaitingClock {
            action_id: ActionId::from_u128(8)
        }
    );
    let completion = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(8),
        reason: JointDeviceFailure::Transport,
    };
    assert_eq!(
        poll(&mut actor, 8),
        Xl330OwnerProgress::CompletionPending(completion)
    );
    assert_eq!(
        poll(&mut actor, 9),
        Xl330OwnerProgress::CompletionPublished(completion)
    );
    assert_eq!(
        control.poll_completion().expect("settlement"),
        Some(completion)
    );
    assert_eq!(poll(&mut actor, 10), Xl330OwnerProgress::Closed);
    assert_eq!(actor.read_fault(), Some(fault));
    assert_eq!(actor.take_operational_status(), None);
    assert_eq!(writes.borrow().len(), 1);
    assert!(matches!(
        actor.begin_operational_status(event, Duration::from_nanos(30), || panic!(
            "isolated before clock"
        )),
        Err(Xl330OwnerError::Busy)
    ));
}

#[test]
fn operational_post_read_clock_failure_and_original_deadline_remain_first_faults() {
    for clock_failure in [false, true] {
        let (control, mut actor, writes) = fixture(vec![
            quiet(),
            if clock_failure {
                Ok(operational(5))
            } else {
                quiet()
            },
        ]);
        let _keep_control = control;
        let event = EventId::from_u128(78);
        actor
            .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
            .expect("reserve");
        poll(&mut actor, 4);
        poll(&mut actor, 5);
        let (cause, anchor) = if clock_failure {
            let mut calls = 0;
            assert!(
                actor
                    .poll(|| {
                        calls += 1;
                        if calls == 1 {
                            Ok(time(6))
                        } else {
                            Err(TimeError::Overflow)
                        }
                    })
                    .is_err()
            );
            (
                Xl330ReadFault::Exchange(crate::JointExchangeError::Clock(TimeError::Overflow)),
                time(6),
            )
        } else {
            poll(&mut actor, 6);
            assert!(actor.poll(|| Ok(time(35))).is_err());
            (Xl330ReadFault::Timeout, time(35))
        };
        let fault = actor.read_fault().expect("first fault");
        assert_eq!(fault.cause, cause);
        assert_eq!(fault.last_verified_at, anchor);
        assert_eq!(fault.request_bytes_written, 14);
        assert_eq!(poll(&mut actor, 36), Xl330OwnerProgress::Closed);
        assert_eq!(actor.read_fault(), Some(fault));
        assert_eq!(actor.take_operational_status(), None);
        assert_eq!(writes.borrow().len(), 1);
    }
}

#[test]
fn operational_and_joint_reads_share_custody_and_keep_separate_reception_evidence() {
    let (control, mut actor, writes) =
        fixture(vec![quiet(), Ok(operational(5)), quiet(), Ok(frame())]);
    let _keep_control = control;
    let event = EventId::from_u128(78);
    assert!(matches!(
        actor.begin_operational_status(event, Duration::ZERO, || panic!("limits before clock")),
        Err(Xl330OwnerError::Read(Xl330ReadError::Limits))
    ));
    actor
        .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
        .expect("reserve");
    poll(&mut actor, 4);
    poll(&mut actor, 5);
    poll(&mut actor, 6);
    let raw = actor.take_operational_status().expect("operational record");
    actor
        .begin_feedback(EventId::from_u128(79), Duration::from_nanos(30), || {
            Ok(time(7))
        })
        .expect("same custody");
    poll(&mut actor, 8);
    poll(&mut actor, 9);
    poll(&mut actor, 10);
    let joint = actor.take_feedback().expect("separate joint record");
    assert_eq!(raw.received_at(), time(6));
    assert_eq!(joint.received_at(), time(10));
    assert_ne!(raw.event_id(), joint.event_id());
    assert_eq!(raw.session_id(), joint.session_id());
    assert_eq!(
        writes
            .borrow()
            .iter()
            .map(|bytes| bytes[8..12].to_vec())
            .collect::<Vec<_>>(),
        [vec![64, 0, 35, 0], vec![126, 0, 10, 0]]
    );
}
