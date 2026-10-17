use super::*;

#[path = "operational_tests.rs"]
mod operational;

// Exact fixtures from ROBOTIS Protocol 2.0 Ping and Read examples, not frames
// synthesized by the implementation under test.
const PING: [u8; 10] = [0xff, 0xff, 0xfd, 0, 1, 3, 0, 1, 0x19, 0x4e];
const PING_STATUS: [u8; 14] = [
    0xff, 0xff, 0xfd, 0, 1, 7, 0, 0x55, 0, 6, 4, 0x26, 0x65, 0x5d,
];
const READ: [u8; 14] = [0xff, 0xff, 0xfd, 0, 1, 7, 0, 2, 0x84, 0, 4, 0, 0x1d, 0x15];
const READ_STATUS: [u8; 15] = [
    0xff, 0xff, 0xfd, 0, 1, 8, 0, 0x55, 0, 0xa6, 0, 0, 0, 0x8c, 0xc0,
];
fn id() -> DynamixelId {
    DynamixelId::new(1).expect("unicast")
}
fn ping() -> DynamixelReadRequest {
    DynamixelReadRequest::ping(id())
}
fn checksum(frame: &mut [u8]) {
    let end = frame.len() - 2;
    let crc = crc16(&frame[..end]);
    frame[end..].copy_from_slice(&crc.to_le_bytes());
}
fn status(data: &[u8], error: u8) -> Vec<u8> {
    let mut frame = vec![0xff, 0xff, 0xfd, 0, 1, 0, 0, 0x55, error];
    for &byte in data {
        frame.push(byte);
        if frame.ends_with(&[0xff, 0xff, 0xfd]) {
            frame.push(0xfd);
        }
    }
    let length = u16::try_from(frame.len() - 7 + 2).expect("small fixture");
    frame[5..7].copy_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&[0, 0]);
    checksum(&mut frame);
    frame
}

#[test]
fn official_ping_and_read_golden_packets_match_exactly() {
    assert_eq!(ping().as_bytes(), PING);
    let read = DynamixelReadRequest::registers(id(), 132, 4).expect("range");
    assert_eq!(read.as_bytes(), READ);
    let identity = ping()
        .response()
        .push(&PING_STATUS)
        .expect("golden CRC")
        .expect("complete");
    assert_eq!(identity.id(), id());
    assert_eq!(identity.parameters(), [6, 4, 0x26]);
    let position = read
        .response()
        .push(&READ_STATUS)
        .expect("golden CRC")
        .expect("complete");
    assert_eq!(position.parameters(), [0xa6, 0, 0, 0]);
}

#[test]
fn every_fragment_boundary_preserves_one_complete_response() {
    for split in 0..PING_STATUS.len() {
        let mut parser = ping().response();
        assert_eq!(parser.push(&PING_STATUS[..split]), Ok(None));
        let status = parser
            .push(&PING_STATUS[split..])
            .expect("remaining bytes")
            .expect("complete");
        assert_eq!(status.parameters(), [6, 4, 0x26]);
        assert_eq!(parser.push(&[]), Err(DynamixelError::TransactionClosed));
    }
    let mut parser = ping().response();
    for (index, &byte) in PING_STATUS.iter().enumerate() {
        let result = parser.push(&[byte]).expect("one-byte fragments");
        assert_eq!(result.is_some(), index == PING_STATUS.len() - 1);
    }
}

#[test]
fn stuffing_preserves_literal_sequences_and_all_bounded_payload_sizes() {
    for length in 1..=MAX_PARAMETERS {
        let pattern = [0xff, 0xff, 0xfd, 0xfd, 0xff, 0xff, 0xff, 0xfd];
        let data: Vec<_> = (0..length).map(|i| pattern[i % pattern.len()]).collect();
        let frame = status(&data, 0);
        let request =
            DynamixelReadRequest::registers(id(), 0, u16::try_from(length).expect("bounded"))
                .expect("read");
        let decoded = request
            .response()
            .push(&frame)
            .expect("stuffed CRC")
            .expect("complete");
        assert_eq!(decoded.parameters(), data);
    }
    let mut frame = status(&[0xff, 0xff, 0xfd], 0);
    frame.remove(12); // Drop the required stuffing byte while keeping a valid CRC.
    frame[5] -= 1;
    checksum(&mut frame);
    assert_eq!(
        ping().response().push(&frame),
        Err(DynamixelError::Stuffing)
    );
}

#[test]
fn corrupt_crc_errors_alerts_and_wrong_instruction_never_yield_payload() {
    for index in 7..PING_STATUS.len() {
        let mut frame = PING_STATUS;
        frame[index] ^= 1;
        assert_eq!(ping().response().push(&frame), Err(DynamixelError::Crc));
    }
    for error in [1, 7, 0x80, 0x87, 0xff] {
        assert_eq!(
            ping().response().push(&status(&[], error)),
            Err(DynamixelError::DeviceStatus(error))
        );
    }
    let mut frame = PING_STATUS;
    frame[7] = 2;
    checksum(&mut frame);
    assert_eq!(
        ping().response().push(&frame),
        Err(DynamixelError::Instruction)
    );
}

#[test]
fn bad_identity_lengths_headers_and_extra_bytes_close_transaction() {
    let mut wrong_id = PING_STATUS;
    wrong_id[4] = 2;
    let mut header = PING_STATUS;
    header[3] = 0xfd;
    let mut short = PING_STATUS;
    short[5] = 3;
    let mut large = PING_STATUS;
    large[5] = 0xff;
    large[6] = 0xff;
    for (frame, error) in [
        (wrong_id, DynamixelError::UnexpectedId),
        (header, DynamixelError::Header),
        (short, DynamixelError::Length),
        (large, DynamixelError::FrameTooLarge),
    ] {
        let mut parser = ping().response();
        assert_eq!(parser.push(&frame), Err(error));
        assert_eq!(
            parser.push(&PING_STATUS),
            Err(DynamixelError::TransactionClosed)
        );
    }
    let mut extra = PING_STATUS.to_vec();
    extra.push(0);
    assert_eq!(
        ping().response().push(&extra),
        Err(DynamixelError::TrailingBytes)
    );
    assert_eq!(
        ping().response().push(&[0; MAX_FRAME + 1]),
        Err(DynamixelError::FrameTooLarge)
    );
    assert_eq!(
        ping().response().push(&status(&[0, 0], 0)),
        Err(DynamixelError::ResponseLength)
    );
    assert_eq!(
        ping().response().push(&status(&[0; 65], 0)),
        Err(DynamixelError::ResponseLength)
    );
}

#[test]
fn request_bounds_forbid_broadcast_overflow_and_unbounded_reads() {
    for raw in 0..=252 {
        assert_eq!(DynamixelId::new(raw).expect("unicast").get(), raw);
    }
    for raw in [253, 254, 255] {
        assert_eq!(DynamixelId::new(raw), Err(DynamixelError::InvalidId));
    }
    for (address, length) in [(0, 0), (0, 65), (0, u16::MAX), (u16::MAX, 2)] {
        assert_eq!(
            DynamixelReadRequest::registers(id(), address, length),
            Err(DynamixelError::ReadRange)
        );
    }
    assert!(DynamixelReadRequest::registers(id(), u16::MAX, 1).is_ok());
}

fn joint_payload(current: i16, velocity: i32, position: i32) -> [u8; 10] {
    let mut data = [0; 10];
    data[..2].copy_from_slice(&current.to_le_bytes());
    data[2..6].copy_from_slice(&velocity.to_le_bytes());
    data[6..].copy_from_slice(&position.to_le_bytes());
    data
}
fn feedback_from(address: u16, data: &[u8]) -> DynamixelStatus {
    DynamixelReadRequest::registers(id(), address, u16::try_from(data.len()).unwrap())
        .unwrap()
        .response()
        .push(&status(data, 0))
        .unwrap()
        .unwrap()
}
#[test]
fn xl330_signed_units_preserve_negative_turns_current_and_acquisition_identity() {
    use kinetra_core::{ClockDomain, DeviceId, Timestamp};
    let raw = feedback_from(126, &joint_payload(-1750, -60, -4096))
        .xl330_feedback()
        .unwrap();
    assert_eq!(raw.position_ticks(), -4096);
    assert_eq!(raw.velocity_raw(), -60);
    assert_eq!(raw.current_milliamperes(), -1750);
    let acquired = Timestamp::from_nanos(ClockDomain::monotonic(33).unwrap(), 71);
    let observation = raw.observation(DeviceId::from_u128(44), acquired).unwrap();
    assert_eq!(observation.device_id(), DeviceId::from_u128(44));
    assert_eq!(observation.observed_at(), acquired);
    assert!((observation.position().radians() + std::f64::consts::TAU).abs() < 1e-12);
    assert!((observation.velocity().radians_per_second() + 1.438_849_435_344_125).abs() < 1e-12);
    assert!((observation.current().amperes() + 1.75).abs() < 1e-12);
    // A full turn stays a full turn, instead of wrapping into apparent arrival.
    let positive = feedback_from(126, &joint_payload(0, 0, 8192))
        .xl330_feedback()
        .unwrap();
    let observation = positive
        .observation(DeviceId::from_u128(44), acquired)
        .unwrap();
    assert!((observation.position().radians() - 2.0 * std::f64::consts::TAU).abs() < 1e-12);
}

#[test]
fn xl330_feedback_requires_the_retained_exact_read_window() {
    let block = joint_payload(1, 2, 3);
    let exact = feedback_from(126, &block).xl330_feedback().unwrap();
    let mut probe = [0; 27];
    probe[6..16].copy_from_slice(&block);
    assert_eq!(feedback_from(120, &probe).xl330_feedback().unwrap(), exact);
    for address in [0, 64, 120, 125, 127, 128, 132] {
        assert_eq!(
            feedback_from(address, &block).xl330_feedback(),
            Err(DynamixelError::FeedbackWindow)
        );
    }
    for count in [1, 9, 11, 27, 64] {
        assert_eq!(
            feedback_from(126, &vec![0; count]).xl330_feedback(),
            Err(DynamixelError::FeedbackWindow)
        );
    }
    assert_eq!(
        feedback_from(121, &probe).xl330_feedback(),
        Err(DynamixelError::FeedbackWindow)
    );
    let ping_status = ping().response().push(&PING_STATUS).unwrap().unwrap();
    assert_eq!(
        ping_status.xl330_feedback(),
        Err(DynamixelError::FeedbackWindow)
    );
}

#[test]
fn xl330_extreme_twos_complement_values_remain_finite_without_clipping() {
    use kinetra_core::{ClockDomain, DeviceId, Timestamp};
    let at = Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), 0);
    for (current, velocity, position) in [
        (i16::MIN, i32::MIN, i32::MIN),
        (i16::MAX, i32::MAX, i32::MAX),
        (0, 0, 0),
    ] {
        let decoded = feedback_from(126, &joint_payload(current, velocity, position))
            .xl330_feedback()
            .unwrap();
        assert_eq!(decoded.position_ticks(), position);
        assert_eq!(decoded.velocity_raw(), velocity);
        assert_eq!(decoded.current_milliamperes(), current);
        let observation = decoded.observation(DeviceId::from_u128(1), at).unwrap();
        assert!(observation.position().radians().is_finite());
        assert!(observation.velocity().radians_per_second().is_finite());
        assert!((observation.current().amperes() - f64::from(current) / 1000.0).abs() < 1e-12);
        if position == i32::MIN {
            assert!(observation.position().radians() < -3_000_000.0);
            assert!(observation.velocity().radians_per_second() < -50_000_000.0);
        }
    }
}

fn preflight_profile() -> Xl330Profile {
    use kinetra_core::{JointAngle, JointCurrent, JointLimits, JointVelocity};
    let limits = JointLimits::new(
        JointAngle::new(-1.0).unwrap(),
        JointAngle::new(1.0).unwrap(),
        JointVelocity::new(1.0).unwrap(),
        JointCurrent::new(1.0).unwrap(),
    )
    .unwrap();
    Xl330Profile::new(
        51,
        57_600,
        500,
        20,
        std::time::Duration::from_millis(100),
        limits,
    )
    .unwrap()
}
fn local_time(n: u64) -> kinetra_core::Timestamp {
    kinetra_core::Timestamp::from_nanos(kinetra_core::ClockDomain::monotonic(1).unwrap(), n)
}
fn preflight() -> Xl330Preflight {
    Xl330Preflight::new(
        id(),
        preflight_profile(),
        local_time(0),
        std::time::Duration::from_nanos(30),
    )
    .unwrap()
}
fn readback(step: Xl330PreflightStep) -> Vec<u8> {
    match step {
        Xl330PreflightStep::InitialTorque | Xl330PreflightStep::FinalTorque => vec![0],
        Xl330PreflightStep::Identity => vec![0xb0, 4, 51],
        Xl330PreflightStep::Eeprom => {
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
        Xl330PreflightStep::Ram => {
            let mut p = vec![0; 35];
            p[4] = 2;
            p[34] = 5;
            p
        }
        Xl330PreflightStep::Goal => vec![0; 4],
        Xl330PreflightStep::Feedback => {
            let mut p = vec![0; 27];
            p[24] = 50;
            p[26] = 25;
            p
        }
    }
}
fn response_for(request: DynamixelReadRequest, data: &[u8]) -> DynamixelStatus {
    request.response().push(&status(data, 0)).unwrap().unwrap()
}
fn advance_preflight(check: &mut Xl330Preflight, target: Xl330PreflightStep) {
    while check.step().unwrap() != target {
        let step = check.step().unwrap();
        let request = check.next_request(local_time(1)).unwrap();
        assert_eq!(
            check
                .accept(&response_for(request, &readback(step)), local_time(1))
                .unwrap(),
            None
        );
    }
}
#[test]
fn preflight_requires_seven_ordered_readbacks_and_emits_one_historical_evidence() {
    let mut check = preflight();
    let expected = [
        (Some(64), 1),
        (None, 3),
        (Some(0), 64),
        (Some(64), 35),
        (Some(104), 4),
        (Some(120), 27),
        (Some(64), 1),
    ];
    let mut evidence = None;
    for (index, (address, count)) in expected.into_iter().enumerate() {
        let at = local_time(u64::try_from(index).unwrap() + 1);
        let step = check.step().unwrap();
        let request = check.next_request(at).unwrap();
        assert_eq!(request.address, address);
        assert_eq!(request.response_parameters, count);
        assert!([1, 2].contains(&request.as_bytes()[7])); // Never a write, reboot or reset.
        evidence = check
            .accept(&response_for(request, &readback(step)), at)
            .unwrap();
        assert_eq!(evidence.is_some(), index == 6);
    }
    let evidence = evidence.unwrap();
    assert_eq!(evidence.id(), id());
    assert_eq!(evidence.profile(), preflight_profile());
    assert_eq!(evidence.started_at(), local_time(0));
    assert_eq!(evidence.completed_at(), local_time(7));
    assert_eq!(evidence.feedback().1, local_time(6));
    assert_eq!(evidence.feedback().0.velocity_raw(), 0);
    assert_eq!(check.fault(), None);
    assert_eq!(check.step(), None);
    assert_eq!(
        check.next_request(local_time(8)),
        Err(Xl330PreflightError::Closed)
    );
    assert_eq!(check.last_verified_at(), local_time(7));
}
#[test]
fn preflight_field_mutations_retain_exact_first_readback_and_close_without_retry() {
    for (step, offset, address) in [
        (Xl330PreflightStep::InitialTorque, 0, 64),
        (Xl330PreflightStep::Identity, 0, 0),
        (Xl330PreflightStep::Identity, 2, 6),
        (Xl330PreflightStep::FinalTorque, 0, 64),
    ]
    .into_iter()
    .chain(
        [0, 6, 7, 8, 10, 11, 12, 13, 20, 31, 32, 34, 38, 44, 60, 63]
            .into_iter()
            .map(|a| (Xl330PreflightStep::Eeprom, a, u16::try_from(a).unwrap())),
    )
    .chain(
        [0, 4, 5, 6, 34]
            .into_iter()
            .map(|o| (Xl330PreflightStep::Ram, o, 64 + u16::try_from(o).unwrap())),
    )
    .chain([(Xl330PreflightStep::Goal, 0, 104)])
    {
        let mut check = preflight();
        advance_preflight(&mut check, step);
        let request = check.next_request(local_time(2)).unwrap();
        let mut data = readback(step);
        data[offset] ^= 1;
        let error = check
            .accept(&response_for(request, &data), local_time(3))
            .unwrap_err();
        assert!(
            matches!(error,Xl330PreflightError::Readback{step:s,address:a,actual,expected} if s==step && a==address && actual!=expected)
        );
        assert_eq!(check.fault(), Some(error));
        assert_eq!(check.last_verified_at(), local_time(3));
        assert_eq!(check.next_request(local_time(4)), Err(error));
        assert_eq!(check.abort(), error);
        assert_eq!(
            check.accept(&response_for(request, &readback(step)), local_time(5)),
            Err(error)
        );
        assert_eq!(check.last_verified_at(), local_time(3));
    }
}
#[test]
fn preflight_clock_deadline_and_pending_order_fail_closed() {
    let mut check = preflight();
    let request = check.next_request(local_time(2)).unwrap();
    assert_eq!(
        check.accept(&response_for(request, &[0]), local_time(30)),
        Err(Xl330PreflightError::Timeout)
    );
    assert_eq!(check.fault(), Some(Xl330PreflightError::Timeout));
    let mut check = preflight();
    check.next_request(local_time(2)).unwrap();
    assert_eq!(
        check.next_request(local_time(3)),
        Err(Xl330PreflightError::Sequence)
    );
    let mut check = preflight();
    let unsolicited = response_for(DynamixelReadRequest::registers(id(), 64, 1).unwrap(), &[0]);
    assert_eq!(
        check.accept(&unsolicited, local_time(1)),
        Err(Xl330PreflightError::Sequence)
    );
    let mut check = preflight();
    check.next_request(local_time(2)).unwrap();
    let wrong = feedback_from(65, &[0]); // Equal length still cannot pass the pending read.
    assert_eq!(
        check.accept(&wrong, local_time(3)),
        Err(Xl330PreflightError::Sequence)
    );
    let mut check = preflight();
    check.next_request(local_time(2)).unwrap();
    let other = DynamixelReadRequest::registers(DynamixelId::new(2).unwrap(), 64, 1).unwrap();
    let mut frame = status(&[0], 0);
    frame[4] = 2;
    checksum(&mut frame);
    let wrong_id = other.response().push(&frame).unwrap().unwrap();
    assert_eq!(
        check.accept(&wrong_id, local_time(3)),
        Err(Xl330PreflightError::Sequence)
    );
    let mut check = preflight();
    check.next_request(local_time(2)).unwrap();
    assert_eq!(
        check.next_request(local_time(30)),
        Err(Xl330PreflightError::Timeout)
    );
    let mut check = preflight();
    let request = check.next_request(local_time(2)).unwrap();
    assert!(matches!(
        check.accept(&response_for(request, &[0]), local_time(1)),
        Err(Xl330PreflightError::Clock(_))
    ));
    assert_eq!(check.last_verified_at(), local_time(2));
    let mut check = preflight();
    let request = check.next_request(local_time(2)).unwrap();
    let foreign =
        kinetra_core::Timestamp::from_nanos(kinetra_core::ClockDomain::monotonic(2).unwrap(), 3);
    assert!(matches!(
        check.accept(&response_for(request, &[0]), foreign),
        Err(Xl330PreflightError::Clock(_))
    ));
    let mut check = preflight();
    assert_eq!(check.abort(), Xl330PreflightError::Aborted);
    assert_eq!(
        check.next_request(local_time(1)),
        Err(Xl330PreflightError::Aborted)
    );
}
#[test]
fn preflight_rejects_motion_and_unsafe_environment_before_final_torque_check() {
    for mode in 0..8 {
        let mut check = preflight();
        advance_preflight(&mut check, Xl330PreflightStep::Feedback);
        let request = check.next_request(local_time(2)).unwrap();
        let mut data = readback(Xl330PreflightStep::Feedback);
        match mode {
            0 => data[8] = 1,
            1 => data[8..12].copy_from_slice(&(-1_i32).to_le_bytes()),
            2 => data[6..8].copy_from_slice(&1001_i16.to_le_bytes()),
            3 => data[12..16].copy_from_slice(&4096_i32.to_le_bytes()),
            4 => data[24] = 36,
            5 => data[24] = 61,
            6 => data[26] = 70,
            _ => data[25] = 1,
        }
        assert_eq!(
            check.accept(&response_for(request, &data), local_time(3)),
            Err(Xl330PreflightError::Feedback)
        );
        assert_eq!(check.step(), None);
    }
}
#[test]
fn preflight_profile_rejects_unreviewed_or_unrepresentable_settings() {
    use kinetra_core::{JointAngle, JointCurrent, JointLimits, JointVelocity};
    let limits = JointLimits::new(
        JointAngle::new(-1.0).unwrap(),
        JointAngle::new(1.0).unwrap(),
        JointVelocity::new(1.0).unwrap(),
        JointCurrent::new(1.0).unwrap(),
    )
    .unwrap();
    for (firmware, baud, current, speed, ms) in [
        (0, 57_600, 500, 20, 100),
        (51, 38_400, 500, 20, 100),
        (51, 57_600, 0, 20, 100),
        (51, 57_600, 1751, 20, 100),
        (51, 57_600, 1001, 20, 100),
        (51, 57_600, 500, 0, 100),
        (51, 57_600, 500, 2048, 100),
        (51, 57_600, 500, 42, 100),
        (51, 57_600, 500, 20, 0),
        (51, 57_600, 500, 20, 21),
        (51, 57_600, 500, 20, 2560),
    ] {
        assert_eq!(
            Xl330Profile::new(
                firmware,
                baud,
                current,
                speed,
                std::time::Duration::from_millis(ms),
                limits
            ),
            Err(Xl330PreflightError::Profile)
        );
    }
    for baud in [
        9600, 57_600, 115_200, 1_000_000, 2_000_000, 3_000_000, 4_000_000,
    ] {
        assert!(
            Xl330Profile::new(
                51,
                baud,
                500,
                20,
                std::time::Duration::from_millis(2540),
                limits
            )
            .is_ok()
        );
    }
    let simulated =
        kinetra_core::Timestamp::from_nanos(kinetra_core::ClockDomain::simulation(1).unwrap(), 0);
    assert!(
        Xl330Preflight::new(
            id(),
            preflight_profile(),
            simulated,
            std::time::Duration::from_nanos(1)
        )
        .is_err()
    );
    let submillisecond = std::time::Duration::from_nanos(20_000_001);
    assert!(Xl330Profile::new(51, 57_600, 500, 20, submillisecond, limits).is_err());
    assert!(
        Xl330Preflight::new(
            id(),
            preflight_profile(),
            local_time(0),
            std::time::Duration::ZERO
        )
        .is_err()
    );
    assert!(
        Xl330Preflight::new(
            id(),
            preflight_profile(),
            local_time(u64::MAX),
            std::time::Duration::from_nanos(1)
        )
        .is_err()
    );
}
