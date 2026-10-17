use super::*;
use kinetra_core::*;
pub(in crate::dynamixel) const DEVICE: DeviceId = DeviceId::from_u128(1);
// Empty status fixture copied from ROBOTIS Protocol 2.0 Write example.
pub(in crate::dynamixel) const ACK: [u8; 11] = [255, 255, 253, 0, 1, 4, 0, 85, 0, 161, 12];
pub(in crate::dynamixel) fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), n)
}
pub(super) fn profile() -> Xl330Profile {
    Xl330Profile::new(
        51,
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
    .unwrap()
}
fn token(action: JointAction) -> PermittedAction<JointAction> {
    token_with_id(action, ActionId::from_u128(8))
}
pub(in crate::dynamixel) fn token_with_id(
    action: JointAction,
    action_id: ActionId,
) -> PermittedAction<JointAction> {
    let grant = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            PrincipalId::from_u128(3),
            CapabilityId::from_u128(4),
            DEVICE,
            time(0),
            time(100),
        )
        .unwrap(),
    }
    .into_grant()
    .unwrap();
    let intent = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation: SafetyEvaluation::new(
            time(0),
            StateSourceId::from_u128(5),
            StateVersion::new(1),
        ),
        intent: (),
    })
    .unwrap();
    let mut permit = ExecutionPermit::issue(
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        grant,
        OrphanBehavior::ControlledStop,
        PermitValidity::new(time(1), time(100), PermitUseLimit::new(1).unwrap()).unwrap(),
        intent,
    )
    .unwrap();
    let approved = CommandSafetyDecision::Allow {
        action,
        evaluation: SafetyEvaluation::new(
            time(2),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
        ),
    }
    .into_approved(action_id)
    .unwrap();
    permit.authorize(approved, time(3)).unwrap()
}
fn transaction(action: JointAction, cutoff: u64) -> Xl330WriteTransaction {
    Xl330WriteTransaction::new(
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile(),
        token(action),
        time(cutoff),
        Duration::from_nanos(30),
    )
    .unwrap()
}
pub(super) fn velocity(value: f64) -> JointAction {
    JointAction::Velocity(JointVelocity::new(value).unwrap())
}
fn transfer(tx: &mut Xl330WriteTransaction) {
    assert_eq!(tx.write_bytes(time(4)).unwrap().len(), 16);
    tx.record_write(16, time(5)).unwrap();
}
#[test]
fn exact_signed_packets_and_single_ack_preserve_identity_without_claiming_stop_measurement() {
    let unit = 0.229 * std::f64::consts::TAU / 60.0;
    for (action, expected) in [
        (
            JointAction::Stop,
            [255, 255, 253, 0, 1, 9, 0, 3, 104, 0, 0, 0, 0, 0, 252, 41],
        ),
        (
            velocity(unit),
            [255, 255, 253, 0, 1, 9, 0, 3, 104, 0, 1, 0, 0, 0, 255, 189],
        ),
        (
            velocity(-unit),
            [
                255, 255, 253, 0, 1, 9, 0, 3, 104, 0, 255, 255, 255, 255, 213, 169,
            ],
        ),
    ] {
        let mut tx = transaction(action, 20);
        assert_eq!(tx.write_bytes(time(4)).unwrap(), expected);
        assert_eq!(tx.bytes_written(), 0);
        tx.record_write(16, time(5)).unwrap();
        assert_eq!(tx.push_status(&ACK[..7], time(6)).unwrap(), None);
        let ack = tx.push_status(&ACK[7..], time(7)).unwrap().unwrap();
        assert_eq!(ack.device_id(), DEVICE);
        assert_eq!(ack.action_id(), ActionId::from_u128(8));
        assert_eq!(ack.execution_id(), ExecutionId::from_u128(6));
        assert_eq!(ack.intent_id(), IntentId::from_u128(7));
        assert_eq!(ack.dispatched_at(), time(4));
        assert_eq!(ack.acknowledged_at(), time(7));
        assert_eq!(tx.push_status(&ACK, time(8)), Err(Xl330WriteError::Closed));
        assert_eq!(tx.abort(), Xl330WriteError::Closed);
        assert_eq!(tx.fault(), None);
    }
}
#[test]
fn bounded_quantization_never_increases_signed_requested_speed() {
    let unit = 0.229 * std::f64::consts::TAU / 60.0;
    for sign in [-1.0, 1.0] {
        for units in 1..=20 {
            let magnitude = (f64::from(units) + 0.25) * unit;
            if magnitude > 20.0 * unit {
                continue;
            }
            let tx = transaction(velocity(sign * magnitude), 20);
            assert_eq!(tx.raw_velocity(), if sign < 0.0 { -units } else { units });
            assert!(f64::from(tx.raw_velocity()).abs() * unit <= magnitude);
        }
    }
    for value in [-unit / 2.0, unit / 2.0] {
        assert!(matches!(
            Xl330WriteTransaction::new(
                DEVICE,
                DynamixelId::new(1).unwrap(),
                profile(),
                token(velocity(value)),
                time(20),
                Duration::from_nanos(30)
            ),
            Err(Xl330WriteError::Quantization)
        ));
    }
    for value in [-1.0, 1.0, f64::MAX] {
        assert!(matches!(
            Xl330WriteTransaction::new(
                DEVICE,
                DynamixelId::new(1).unwrap(),
                profile(),
                token(velocity(value)),
                time(20),
                Duration::from_nanos(30)
            ),
            Err(Xl330WriteError::Limits)
        ));
    }
}
#[test]
fn partial_progress_late_or_foreign_clock_retains_the_actual_reported_prefix() {
    let mut tx = transaction(JointAction::Stop, 10);
    let packet = tx.write_bytes(time(4)).unwrap().to_vec();
    tx.record_write(3, time(5)).unwrap();
    assert_eq!(tx.write_bytes(time(6)).unwrap(), &packet[3..]);
    tx.record_write(4, time(7)).unwrap();
    assert_eq!(tx.write_bytes(time(8)).unwrap(), &packet[7..]);
    assert_eq!(tx.record_write(9, time(10)), Err(Xl330WriteError::Expired));
    assert_eq!(tx.bytes_written(), 16);
    assert_eq!(
        tx.push_status(&ACK, time(11)),
        Err(Xl330WriteError::Expired)
    );
    assert_eq!(tx.abort(), Xl330WriteError::Expired);
    let mut tx = transaction(JointAction::Stop, 20);
    tx.write_bytes(time(4)).unwrap();
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).unwrap(), 5);
    assert!(matches!(
        tx.record_write(5, foreign),
        Err(Xl330WriteError::Clock(_))
    ));
    assert_eq!(tx.bytes_written(), 5);
    assert_eq!(tx.last_verified_at(), time(4));
    let mut tx = transaction(JointAction::Stop, 20);
    tx.write_bytes(time(4)).unwrap();
    assert!(matches!(
        tx.record_write(5, time(3)),
        Err(Xl330WriteError::Clock(_))
    ));
    assert_eq!(tx.bytes_written(), 5);
}
#[test]
fn sequence_errors_and_native_failures_never_make_or_repeat_an_ack() {
    let mut tx = transaction(JointAction::Stop, 20);
    assert_eq!(
        tx.push_status(&ACK, time(4)),
        Err(Xl330WriteError::Sequence)
    );
    let mut tx = transaction(JointAction::Stop, 20);
    tx.write_bytes(time(4)).unwrap();
    assert_eq!(tx.write_bytes(time(5)), Err(Xl330WriteError::Sequence));
    for count in [0, 17] {
        let mut tx = transaction(JointAction::Stop, 20);
        tx.write_bytes(time(4)).unwrap();
        assert_eq!(
            tx.record_write(count, time(5)),
            Err(Xl330WriteError::Sequence)
        );
        assert_eq!(tx.bytes_written(), 0);
    }
    let mut tx = transaction(JointAction::Stop, 20);
    tx.write_bytes(time(4)).unwrap();
    tx.record_write(5, time(5)).unwrap();
    assert_eq!(tx.abort(), Xl330WriteError::Transport);
    assert_eq!(tx.bytes_written(), 5);
    assert_eq!(tx.write_bytes(time(6)), Err(Xl330WriteError::Transport));
}
#[test]
fn command_and_ack_exclusive_cutoffs_cannot_be_extended_by_progress() {
    let mut tx = transaction(JointAction::Stop, 10);
    assert_eq!(tx.write_bytes(time(10)), Err(Xl330WriteError::Expired));
    let mut tx = transaction(JointAction::Stop, 100);
    transfer(&mut tx);
    assert_eq!(tx.push_status(&ACK[..7], time(33)).unwrap(), None);
    assert_eq!(
        tx.push_status(&ACK[7..], time(34)),
        Err(Xl330WriteError::AckTimeout)
    );
    let mut tx = transaction(JointAction::Stop, 100);
    tx.write_bytes(time(4)).unwrap();
    tx.record_write(2, time(5)).unwrap();
    assert_eq!(tx.write_bytes(time(34)), Err(Xl330WriteError::AckTimeout));
    assert_eq!(tx.bytes_written(), 2);
    // A completed earlier write can be acknowledged after its write cutoff.
    let mut tx = transaction(JointAction::Stop, 6);
    transfer(&mut tx);
    assert!(tx.push_status(&ACK, time(7)).unwrap().is_some());
}
#[test]
fn malformed_device_error_or_wrong_status_identity_closes_without_ack() {
    for mode in 0..5 {
        let mut tx = transaction(JointAction::Stop, 20);
        transfer(&mut tx);
        let mut frame = ACK.to_vec();
        match mode {
            0 => frame[9] ^= 1,
            1 => frame[4] = 2,
            2 => {
                frame[8] = 0x80;
                let c = crc16(&frame[..9]);
                frame[9..].copy_from_slice(&c.to_le_bytes());
            }
            3 => frame.push(0),
            _ => {
                frame.insert(9, 0);
                frame[5] = 5;
                let c = crc16(&frame[..10]);
                frame[10..].copy_from_slice(&c.to_le_bytes());
            }
        }
        assert!(matches!(
            tx.push_status(&frame, time(6)),
            Err(Xl330WriteError::Protocol(_))
        ));
        let fault = tx.fault().unwrap();
        assert_eq!(tx.push_status(&ACK, time(7)), Err(fault));
    }
}
#[test]
fn construction_rejects_wrong_scope_invalid_deadline_and_timeout() {
    assert!(matches!(
        Xl330WriteTransaction::new(
            DeviceId::from_u128(2),
            DynamixelId::new(1).unwrap(),
            profile(),
            token(JointAction::Stop),
            time(20),
            Duration::from_nanos(30)
        ),
        Err(Xl330WriteError::Identity)
    ));
    assert!(matches!(
        Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            token(JointAction::Stop),
            time(101),
            Duration::from_nanos(30)
        ),
        Err(Xl330WriteError::Command(_))
    ));
    assert!(matches!(
        Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            profile(),
            token(JointAction::Stop),
            time(20),
            Duration::ZERO
        ),
        Err(Xl330WriteError::Limits)
    ));
    let mut tx = transaction(JointAction::Stop, 20);
    assert!(matches!(
        tx.write_bytes(time(2)),
        Err(Xl330WriteError::Clock(_))
    ));
}

#[test]
fn every_native_signed_value_has_a_bounded_unstuffed_velocity_packet() {
    let full = Xl330Profile::new(
        51,
        57_600,
        500,
        2047,
        Duration::from_millis(100),
        JointLimits::new(
            JointAngle::new(-1.0).unwrap(),
            JointAngle::new(1.0).unwrap(),
            JointVelocity::new(100.0).unwrap(),
            JointCurrent::new(1.0).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    let unit = 0.229 * std::f64::consts::TAU / 60.0;
    for raw in -2047..=2047 {
        let mut tx = Xl330WriteTransaction::new(
            DEVICE,
            DynamixelId::new(1).unwrap(),
            full,
            token(velocity(f64::from(raw) * unit)),
            time(20),
            Duration::from_nanos(30),
        )
        .unwrap();
        assert_eq!(tx.raw_velocity(), raw);
        let packet = tx.write_bytes(time(4)).unwrap();
        assert_eq!(packet.len(), 16);
        assert!(
            !packet[7..14]
                .windows(3)
                .any(|window| window == [255, 255, 253])
        );
        assert_eq!(&packet[10..14], raw.to_le_bytes());
    }
    // Manufacturer Write example validates the shared CRC primitive independently.
    let official = [255, 255, 253, 0, 1, 9, 0, 3, 116, 0, 0, 2, 0, 0, 202, 137];
    assert_eq!(
        crc16(&official[..14]),
        u16::from_le_bytes([official[14], official[15]])
    );
}

#[path = "io_tests.rs"]
mod native_io;

#[path = "session_tests.rs"]
mod native_session;
