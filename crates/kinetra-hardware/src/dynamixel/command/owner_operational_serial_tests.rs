use super::{
    ACK, DEVICE, Duration, EventId, data, empty, finish_reads, fixture, status, stop, time,
};
use crate::{
    DynamixelError, JointEndpointError, JointExchangeDevice, JointFeedbackError, Xl330OwnerError,
    Xl330OwnerProgress, Xl330ReadError, Xl330ReadFault, Xl330TorqueState,
};
use kinetra_core::{Device, HealthStatus, StateSourceId};

fn assert_missing_feedback(control: crate::JointControlExchange) {
    let endpoint = JointExchangeDevice::new(
        control,
        StateSourceId::from_u128(44),
        Duration::from_nanos(20),
        Duration::from_nanos(20),
        || Ok(time(37)),
    )
    .expect("cached endpoint");
    assert_eq!(
        endpoint.cached_feedback(),
        Err(JointEndpointError::Feedback(JointFeedbackError::Missing))
    );
    assert_eq!(endpoint.health().status(), HealthStatus::Unknown);
}

#[test]
fn public_serial_factory_operational_read_retains_stop_priority_and_semantic_fault_isolation() {
    for invalid in [false, true] {
        let (peer, _name, mut control, mut startup) = fixture();
        finish_reads(&peer, &mut startup);
        let (mut owner, handoff) = startup
            .try_finish(|| Ok(time(26)))
            .expect("same inspected resource");
        assert_eq!(handoff.readback.readback.completed_at(), time(24));
        let event = EventId::from_u128(78);
        owner
            .begin_operational_status(event, Duration::from_nanos(30), || Ok(time(27)))
            .expect("reserve");
        empty(&peer);
        owner.poll(|| Ok(time(28))).expect("quiet");
        empty(&peer);
        owner.poll(|| Ok(time(29))).expect("READ offer");
        let mut wire = [0; 128];
        assert_eq!(
            rustix::io::read(&peer, &mut wire[..]).expect("READ bytes"),
            14
        );
        assert_eq!(&wire[7..12], &[2, 64, 0, 35, 0]);
        let mut bytes = data(3);
        bytes[0] = 1;
        if invalid {
            bytes[34] = 128;
        }
        let response = status(&bytes);
        assert_eq!(
            rustix::io::write(&peer, &response[..9]).expect("header fragment"),
            9
        );
        assert_eq!(
            owner.poll(|| Ok(time(30))).expect("partial frame"),
            Xl330OwnerProgress::ReadingOperational {
                event_id: event,
                request_bytes_written: 14
            }
        );
        stop(&mut control, 30);
        assert_eq!(
            rustix::io::write(&peer, &response[9..]).expect("remainder"),
            response.len() - 9
        );
        if invalid {
            let cause = Xl330ReadFault::Protocol(DynamixelError::RegisterValue {
                address: 98,
                value: 128,
            });
            assert!(
                matches!(owner.poll(|| Ok(time(31))), Err(Xl330OwnerError::Read(Xl330ReadError::Fault(found))) if found == cause)
            );
            let fault = owner.read_fault().expect("immutable first fault");
            assert_eq!(fault.event_id, event);
            assert_eq!(fault.cause, cause);
            assert_eq!(fault.request_bytes_written, 14);
            assert_eq!(fault.first_offer_at, Some(time(29)));
            assert_eq!(fault.last_verified_at, time(31));
            for at in 32..=35 {
                owner
                    .poll(|| Ok(time(at)))
                    .expect("accepted custody settlement");
            }
            assert!(
                matches!(control.poll_completion().expect("settlement"), Some(kinetra_core::JointDeviceCompletion::Failed { detected_at, reason: kinetra_core::JointDeviceFailure::Transport, .. }) if detected_at == time(33))
            );
            assert_eq!(owner.read_fault(), Some(fault));
            assert_eq!(owner.take_operational_status(), None);
            empty(&peer);
        } else {
            let Xl330OwnerProgress::OperationalPending(raw) =
                owner.poll(|| Ok(time(31))).expect("record")
            else {
                panic!("operational record")
            };
            assert_eq!(raw.event_id(), event);
            assert_eq!(raw.device_id(), DEVICE);
            assert_eq!(raw.session_id(), kinetra_core::SessionId::from_u128(33));
            assert_eq!(raw.first_offer_at(), time(29));
            assert_eq!(raw.received_at(), time(31));
            assert_eq!(raw.status().torque(), Xl330TorqueState::On);
            assert_eq!(owner.take_feedback(), None);
            owner.poll(|| Ok(time(32))).expect("Stop quiet");
            empty(&peer);
            owner.poll(|| Ok(time(33))).expect("Stop offer");
            assert_eq!(
                rustix::io::read(&peer, &mut wire[..]).expect("Stop bytes"),
                16
            );
            assert_eq!(&wire[7..14], &[3, 104, 0, 0, 0, 0, 0]);
            assert_eq!(rustix::io::write(&peer, &ACK).expect("ACK"), ACK.len());
            owner.poll(|| Ok(time(34))).expect("ACK");
            owner.poll(|| Ok(time(35))).expect("publication");
            assert!(control.poll_completion().expect("completion").is_some());
            assert_eq!(owner.take_operational_status(), Some(raw));
            assert_eq!(owner.take_operational_status(), None);
            assert_missing_feedback(control);
            empty(&peer);
        }
    }
}
