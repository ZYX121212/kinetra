use super::{id, status};
use crate::{
    DynamixelError, DynamixelReadRequest, Xl330BusWatchdog, Xl330RegisteredInstruction,
    Xl330StatusReturnLevel, Xl330TorqueState,
};
use std::time::Duration;

fn payload() -> [u8; 35] {
    let mut bytes = [0; 35];
    bytes[4] = 2;
    bytes[34] = 5;
    bytes
}

fn decode(bytes: &[u8; 35]) -> Result<crate::Xl330OperationalStatus, DynamixelError> {
    DynamixelReadRequest::registers(id(), 64, 35)
        .expect("bounded operational request")
        .response()
        .push(&status(bytes, 0))
        .expect("valid framing")
        .expect("complete")
        .xl330_operational_status()
}

#[test]
fn operational_discrete_states_preserve_all_defined_combinations() {
    for (torque, expected_torque) in [(0, Xl330TorqueState::Off), (1, Xl330TorqueState::On)] {
        for (level, expected_level) in [
            (0, Xl330StatusReturnLevel::PingOnly),
            (1, Xl330StatusReturnLevel::PingAndRead),
            (2, Xl330StatusReturnLevel::All),
        ] {
            for (registered, expected_registered) in [
                (0, Xl330RegisteredInstruction::Clear),
                (1, Xl330RegisteredInstruction::Pending),
            ] {
                let mut bytes = payload();
                bytes[0] = torque;
                bytes[4] = level;
                bytes[5] = registered;
                let decoded = decode(&bytes).expect("defined values");
                assert_eq!(decoded.torque(), expected_torque);
                assert_eq!(decoded.status_return(), expected_level);
                assert_eq!(decoded.registered_instruction(), expected_registered);
            }
        }
    }
}

#[test]
fn operational_watchdog_fault_is_never_interpreted_as_a_period() {
    let mut bytes = payload();
    bytes[34] = 0;
    assert_eq!(
        decode(&bytes).expect("disabled").watchdog(),
        Xl330BusWatchdog::Disabled
    );
    bytes[34] = 255;
    assert_eq!(
        decode(&bytes).expect("fault evidence").watchdog(),
        Xl330BusWatchdog::Tripped
    );
    for ticks in 1..=127 {
        bytes[34] = ticks;
        let Xl330BusWatchdog::Armed(period) = decode(&bytes).expect("period").watchdog() else {
            panic!("nonzero defined interval must be Armed");
        };
        assert_eq!(period.ticks(), ticks);
        assert_eq!(
            period.duration(),
            Duration::from_millis(u64::from(ticks) * 20)
        );
    }
}

#[test]
fn operational_undefined_discrete_values_retain_exact_register_evidence() {
    for (address, offset, first, last) in [
        (64, 0, 2, 255),
        (68, 4, 3, 255),
        (69, 5, 2, 255),
        (98, 34, 128, 254),
    ] {
        for value in first..=last {
            let mut bytes = payload();
            bytes[offset] = value;
            assert_eq!(
                decode(&bytes),
                Err(DynamixelError::RegisterValue { address, value })
            );
        }
    }
}

#[test]
fn operational_hardware_fault_bits_are_never_masked_or_promoted_to_health() {
    for bits in 0..=255 {
        let mut bytes = payload();
        bytes[6] = bits;
        let decoded = decode(&bytes).expect("all hardware bits retained");
        assert_eq!(decoded.hardware_error_raw(), bits);
        assert_eq!(decoded.torque(), Xl330TorqueState::Off);
    }
}

#[test]
fn operational_equal_length_wrong_address_and_other_sizes_cannot_be_reinterpreted() {
    for (address, count) in [(63, 35), (65, 35), (64, 34), (64, 36), (126, 10), (120, 27)] {
        let request = DynamixelReadRequest::registers(id(), address, count).expect("bounded");
        let bytes = vec![0; usize::from(count)];
        let decoded = request
            .response()
            .push(&status(&bytes, 0))
            .expect("valid frame")
            .expect("complete");
        assert_eq!(
            decoded.xl330_operational_status(),
            Err(DynamixelError::OperationalWindow)
        );
    }
    let request = DynamixelReadRequest::registers(id(), 64, 35).expect("bounded");
    let decoded = request
        .response()
        .push(&status(&payload(), 0))
        .expect("valid frame")
        .expect("complete");
    assert_eq!(
        decoded.xl330_feedback(),
        Err(DynamixelError::FeedbackWindow)
    );
    assert_eq!(
        DynamixelReadRequest::registers(id(), 64, 72),
        Err(DynamixelError::ReadRange)
    );
}

#[test]
fn operational_fragmented_stuffed_bytes_preserve_evidence_and_protocol_alert_rejection() {
    let mut bytes = payload();
    bytes[7..10].copy_from_slice(&[0xff, 0xff, 0xfd]);
    let frame = status(&bytes, 0);
    let request = DynamixelReadRequest::registers(id(), 64, 35).expect("bounded");
    for split in 0..frame.len() {
        let mut reader = request.response();
        assert_eq!(reader.push(&frame[..split]), Ok(None));
        let decoded = reader
            .push(&frame[split..])
            .expect("remaining frame")
            .expect("complete");
        assert_eq!(decoded.parameters(), bytes);
        assert_eq!(decoded.xl330_operational_status(), decode(&bytes));
    }
    for error in [1, 0x80, 0x81, 0xff] {
        assert_eq!(
            request.response().push(&status(&bytes, error)),
            Err(DynamixelError::DeviceStatus(error))
        );
    }
}
