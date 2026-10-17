use super::*;

#[path = "owner_operational_serial_tests.rs"]
mod operational;
use crate::dynamixel::command::tests::{ACK, DEVICE, profile, time, token_with_id};
use crate::{JointControlExchange, joint_owner_exchange};
use kinetra_core::{ActionId, JointAction};
use rustix::fd::OwnedFd;
use std::{ffi::CString, io, os::unix::ffi::OsStrExt};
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

fn config() -> Xl330SerialStartupConfig {
    Xl330SerialStartupConfig::new(
        profile(),
        Duration::from_nanos(30),
        Duration::from_nanos(70),
        Duration::from_nanos(30),
    )
    .expect("config")
}
fn pty() -> (OwnedFd, CString) {
    let peer =
        rustix::pty::openpt(rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY)
            .expect("PTY");
    rustix::pty::grantpt(&peer).expect("grant");
    rustix::pty::unlockpt(&peer).expect("unlock");
    let name = rustix::pty::ptsname(&peer, Vec::new()).expect("name");
    let flags = rustix::fs::fcntl_getfl(&peer).expect("flags");
    rustix::fs::fcntl_setfl(&peer, flags | rustix::fs::OFlags::NONBLOCK).expect("nonblocking");
    (peer, name)
}
fn path(name: &CString) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(name.as_bytes()))
}
fn fixture() -> (OwnedFd, CString, JointControlExchange, Xl330SerialStartup) {
    let (peer, name) = pty();
    let (control, owner) = joint_owner_exchange(
        DEVICE,
        kinetra_core::SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let startup = Xl330SerialStartup::open(
        path(&name),
        owner,
        DEVICE,
        DynamixelId::new(1).expect("id"),
        config(),
        EventId::from_u128(77),
        || Ok(time(3)),
    )
    .expect("factory");
    (peer, name, control, startup)
}
fn empty(peer: &OwnedFd) {
    assert_eq!(
        rustix::io::read(peer, &mut [0_u8; 128][..])
            .expect_err("no native bytes")
            .kind(),
        io::ErrorKind::WouldBlock
    );
}
fn finish_reads(peer: &OwnedFd, startup: &mut Xl330SerialStartup) {
    let mut wire = [0_u8; 128];
    for step in 0..7 {
        let n = u64::try_from(step).expect("index");
        startup.poll(|| Ok(time(4 + 3 * n))).expect("quiet");
        empty(peer);
        startup.poll(|| Ok(time(5 + 3 * n))).expect("offer");
        let count = rustix::io::read(peer, &mut wire[..]).expect("request");
        assert_eq!(count, if step == 1 { 10 } else { 14 });
        assert_eq!(wire[7], if step == 1 { 1 } else { 2 });
        let response = status(&data(step));
        assert_eq!(
            rustix::io::write(peer, &response).expect("status"),
            response.len()
        );
        startup.poll(|| Ok(time(6 + 3 * n))).expect("inspect");
    }
}
fn stop(control: &mut JointControlExchange, at: u64) {
    control
        .submit(
            token_with_id(JointAction::Stop, ActionId::from_u128(8)),
            time(90),
            || Ok(time(at)),
        )
        .expect("Stop custody");
}
#[test]
fn mandatory_readback_precedes_one_shot_fresh_handoff_on_same_serial_resource() {
    let (peer, name, mut control, mut startup) = fixture();
    assert!(matches!(
        startup.try_finish(|| panic!("incomplete before clock")),
        Err(Xl330SerialStartupError::Incomplete)
    ));
    empty(&peer);
    assert_eq!(startup.readback(), None);
    finish_reads(&peer, &mut startup);
    let record = startup.readback().expect("historical readback");
    assert_eq!(record.readback.completed_at(), time(24));
    startup
        .poll(|| Ok(time(25)))
        .expect("completed gate without actuator");
    empty(&peer);
    let (mut owner, handoff) = startup.try_finish(|| Ok(time(26))).expect("fresh handoff");
    assert_eq!(handoff.readback, record);
    assert_eq!(handoff.handed_off_at, time(26));
    assert_eq!(startup.readback(), None);
    assert!(matches!(
        startup.try_finish(|| panic!("one shot")),
        Err(Xl330SerialStartupError::Closed)
    ));
    assert!(matches!(
        startup.poll(|| panic!("no owner")),
        Err(Xl330SerialStartupError::Closed)
    ));
    assert!(Xl330SerialTransport::open(path(&name), &profile()).is_err());
    stop(&mut control, 27);
    owner.poll(|| Ok(time(28))).expect("quiet");
    empty(&peer);
    owner.poll(|| Ok(time(29))).expect("Stop");
    let mut wire = [0; 128];
    assert_eq!(
        rustix::io::read(&peer, &mut wire[..]).expect("Stop bytes"),
        16
    );
    assert_eq!(&wire[7..14], &[3, 104, 0, 0, 0, 0, 0]);
    assert_eq!(rustix::io::write(&peer, &ACK).expect("ACK"), ACK.len());
    owner.poll(|| Ok(time(30))).expect("ACK");
    owner.poll(|| Ok(time(31))).expect("publication");
    assert!(control.poll_completion().expect("completion").is_some());
    drop(owner);
    let _next = Xl330SerialTransport::open(path(&name), &profile()).expect("released");
}
#[test]
fn queued_commands_before_or_after_readback_cannot_escape_startup_and_settle_failed() {
    for complete in [false, true] {
        let (peer, _name, mut control, mut startup) = fixture();
        if complete {
            finish_reads(&peer, &mut startup);
        }
        let at = if complete { 25 } else { 3 };
        stop(&mut control, at);
        let failed = if complete {
            startup.try_finish(|| Ok(time(26))).map(|_| ())
        } else {
            startup.poll(|| Ok(time(4))).map(|_| ())
        };
        assert!(matches!(
            failed,
            Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
                Xl330OwnerPreflightError::CommandQueued
            )))
        ));
        let fault = startup.fault().expect("first fault");
        assert_eq!(fault.request_bytes_written, 0);
        assert_eq!(
            fault.completed_steps.iter().filter(|s| s.is_some()).count(),
            if complete { 7 } else { 0 }
        );
        empty(&peer);
        let base = if complete { 27 } else { 5 };
        for t in base..base + 4 {
            startup.poll(|| Ok(time(t))).expect("settlement");
        }
        assert!(matches!(
            control.poll_completion().expect("failure"),
            Some(kinetra_core::JointDeviceCompletion::Failed { .. })
        ));
        assert_eq!(startup.fault(), Some(fault));
        empty(&peer);
        assert!(matches!(
            startup.try_finish(|| panic!("isolated")),
            Err(Xl330SerialStartupError::Closed)
        ));
    }
}
#[test]
fn control_loss_after_readback_denies_handoff_without_more_watchdog_feeding() {
    let (peer, _name, control, mut startup) = fixture();
    finish_reads(&peer, &mut startup);
    drop(control);
    assert!(matches!(
        startup.try_finish(|| Ok(time(26))),
        Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
            Xl330OwnerPreflightError::HandoffDenied
        )))
    ));
    let fault = startup.fault().expect("denied");
    assert_eq!(fault.cause, Xl330OwnerPreflightCause::HandoffDenied);
    assert_eq!(fault.first_offer_at, None);
    assert_eq!(fault.last_verified_at, time(26));
    assert!(startup.readback().is_some());
    empty(&peer);
    assert_eq!(
        startup.poll(|| Ok(time(27))).expect("close"),
        Xl330OwnerProgress::Closed
    );
    assert_eq!(startup.fault(), Some(fault));
    empty(&peer);
}
#[test]
fn handoff_clock_failure_retains_last_actual_gate_and_original_historical_evidence() {
    let (peer, _name, _control, mut startup) = fixture();
    finish_reads(&peer, &mut startup);
    startup.poll(|| Ok(time(25))).expect("actual gate");
    assert!(startup.try_finish(|| Err(TimeError::Overflow)).is_err());
    let fault = startup.fault().expect("clock fault");
    assert_eq!(
        fault.cause,
        Xl330OwnerPreflightCause::Handoff(crate::JointExchangeError::Clock(TimeError::Overflow))
    );
    assert_eq!(fault.last_verified_at, time(25));
    assert_eq!(
        startup
            .readback()
            .expect("retained")
            .readback
            .completed_at(),
        time(24)
    );
    empty(&peer);
    assert_eq!(
        startup.poll(|| Ok(time(26))).expect("close"),
        Xl330OwnerProgress::Closed
    );
    assert_eq!(startup.fault(), Some(fault));
}
#[test]
fn invalid_windows_and_identity_are_rejected_before_device_open_or_clock_use() {
    for which in 0..4 {
        let mut windows = [Duration::from_nanos(30); 3];
        if which < 3 {
            windows[which] = Duration::ZERO;
        } else {
            windows[0] = Duration::from_secs(u64::MAX);
        }
        assert!(matches!(
            Xl330SerialStartupConfig::new(profile(), windows[0], windows[1], windows[2]),
            Err(Xl330SerialStartupError::Configuration)
        ));
    }
    let (_control, q) = joint_owner_exchange(
        DEVICE,
        kinetra_core::SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let result = Xl330SerialStartup::open(
        Path::new("/kinetra-no-such-port"),
        q,
        DeviceId::from_u128(2),
        DynamixelId::new(1).expect("id"),
        config(),
        EventId::from_u128(77),
        || panic!("identity before clock"),
    );
    assert!(matches!(
        result,
        Err(Xl330SerialStartupError::Serial(
            Xl330SerialError::OwnerConfiguration(Xl330WriteError::Identity)
        ))
    ));
    let (_control, q) = joint_owner_exchange(
        DEVICE,
        kinetra_core::SessionId::from_u128(33),
        time(u64::MAX - 100),
        Duration::from_nanos(100),
    )
    .expect("finite session");
    let result = Xl330SerialStartup::open(
        Path::new("/kinetra-no-such-port"),
        q,
        DEVICE,
        DynamixelId::new(1).expect("id"),
        config(),
        EventId::from_u128(77),
        || Ok(time(u64::MAX - 10)),
    );
    assert!(matches!(
        result,
        Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
            Xl330OwnerPreflightError::Check(crate::Xl330PreflightError::Clock(TimeError::Overflow))
        )))
    ));
}

#[test]
fn serial_configuration_consumes_original_budget_without_reanchoring_readback() {
    let (peer, name) = pty();
    let (_control, q) = joint_owner_exchange(
        DEVICE,
        kinetra_core::SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let mut samples = [time(3), time(20)].into_iter();
    let mut startup = Xl330SerialStartup::open(
        path(&name),
        q,
        DEVICE,
        DynamixelId::new(1).expect("id"),
        config(),
        EventId::from_u128(77),
        || Ok(samples.next().expect("pre/post configuration gates")),
    )
    .expect("configuration within original deadline");
    assert_eq!(startup.deadline(), time(73));
    startup
        .poll(|| Ok(time(72)))
        .expect("last valid quiet check");
    empty(&peer);
    assert!(matches!(
        startup.poll(|| Ok(time(73))),
        Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
            Xl330OwnerPreflightError::Read(crate::Xl330ReadError::Fault(
                crate::Xl330ReadFault::Timeout
            ))
        )))
    ));
    let fault = startup.fault().expect("original deadline fault");
    assert_eq!(fault.last_verified_at, time(73));
    assert_eq!(fault.request_bytes_written, 0);
    assert_eq!(fault.completed_steps, [None; 7]);
    empty(&peer);
}

#[test]
fn configuration_returning_at_original_cutoff_releases_resource_without_probe_bytes() {
    for returned_at in [73, 74] {
        let (peer, name) = pty();
        let (_control, q) = joint_owner_exchange(
            DEVICE,
            kinetra_core::SessionId::from_u128(33),
            time(0),
            Duration::from_nanos(100),
        )
        .expect("exchange");
        let mut samples = [time(3), time(returned_at)].into_iter();
        let result = Xl330SerialStartup::open(
            path(&name),
            q,
            DEVICE,
            DynamixelId::new(1).expect("id"),
            config(),
            EventId::from_u128(77),
            || Ok(samples.next().expect("pre/post gates")),
        );
        assert!(matches!(
            result,
            Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
                Xl330OwnerPreflightError::Check(crate::Xl330PreflightError::Timeout)
            )))
        ));
        // PTY-only reacquisition proves RAII release, not safe physical reconnect.
        let _released = Xl330SerialTransport::open(path(&name), &profile()).expect("released lock");
        empty(&peer);
    }
}

#[test]
fn handoff_checks_original_half_open_deadline_at_both_actual_gates() {
    for (samples, succeeds) in [
        ([72, 72], true),
        ([73, 73], false),
        ([72, 73], false),
        ([74, 74], false),
    ] {
        let (peer, _name, _control, mut startup) = fixture();
        finish_reads(&peer, &mut startup);
        let record = startup.readback().expect("original seven steps");
        let mut clock = samples.into_iter();
        let mut last = None;
        let result = startup.try_finish(|| {
            let at = time(clock.next().expect("at most two actual gates"));
            last = Some(at);
            Ok(at)
        });
        if succeeds {
            let (owner, handoff) = result.expect("last valid handoff");
            assert_eq!(handoff.handed_off_at, time(72));
            assert_eq!(handoff.handoff_before, time(73));
            assert_eq!(handoff.readback, record);
            empty(&peer);
            drop(owner);
        } else {
            assert!(matches!(
                result,
                Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
                    Xl330OwnerPreflightError::HandoffExpired
                )))
            ));
            let fault = startup.fault().expect("immutable handoff expiry");
            assert_eq!(fault.cause, Xl330OwnerPreflightCause::HandoffExpired);
            assert_eq!(Some(fault.last_verified_at), last);
            assert_eq!(fault.request_bytes_written, 0);
            assert_eq!(fault.completed_steps, record.steps.map(Some));
            assert_eq!(startup.readback(), Some(record));
            empty(&peer);
            assert_eq!(
                startup.poll(|| Ok(time(75))).expect("settled"),
                Xl330OwnerProgress::Closed
            );
            assert_eq!(startup.fault(), Some(fault));
            empty(&peer);
        }
    }
}

#[test]
fn completed_polls_cannot_renew_startup_deadline_or_escape_after_expiry() {
    let (peer, _name, _control, mut startup) = fixture();
    finish_reads(&peer, &mut startup);
    let record = startup.readback().expect("readback");
    startup
        .poll(|| Ok(time(72)))
        .expect("last valid completed gate");
    assert!(matches!(
        startup.poll(|| Ok(time(73))),
        Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
            Xl330OwnerPreflightError::HandoffExpired
        )))
    ));
    let fault = startup.fault().expect("expiry");
    assert_eq!(fault.last_verified_at, time(73));
    assert_eq!(startup.readback(), Some(record));
    assert!(matches!(
        startup.try_finish(|| panic!("isolated before clock")),
        Err(Xl330SerialStartupError::Closed)
    ));
    empty(&peer);
    assert_eq!(
        startup.poll(|| Ok(time(74))).expect("close"),
        Xl330OwnerProgress::Closed
    );
    assert_eq!(startup.fault(), Some(fault));
    empty(&peer);
}

#[test]
fn zero_velocity_cannot_override_asserted_or_invalid_moving_register_in_startup() {
    for moving in [1, 2, 255] {
        let (peer, _name, _control, mut startup) = fixture();
        let mut wire = [0; 128];
        for step in 0..6 {
            let base = 4 + 3 * u64::try_from(step).expect("bounded step");
            startup.poll(|| Ok(time(base))).expect("quiet");
            empty(&peer);
            startup.poll(|| Ok(time(base + 1))).expect("offer");
            assert_eq!(
                rustix::io::read(&peer, &mut wire[..]).expect("request"),
                if step == 1 { 10 } else { 14 }
            );
            let mut payload = data(step);
            if step == 5 {
                assert_eq!(&wire[8..12], &[120, 0, 27, 0]);
                payload[2] = moving;
                assert_eq!(&payload[8..12], &[0; 4], "sampled velocity is zero");
            }
            let response = status(&payload);
            assert_eq!(
                rustix::io::write(&peer, &response).expect("status"),
                response.len()
            );
            let result = startup.poll(|| Ok(time(base + 2)));
            if step < 5 {
                result.expect("earlier profile steps");
            } else {
                assert!(matches!(result,
                    Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
                        Xl330OwnerPreflightError::Check(crate::Xl330PreflightError::Readback {
                            step: Xl330PreflightStep::Feedback, address: 122, actual, expected: 0,
                        })
                    ))) if actual == u32::from(moving)
                ));
            }
        }
        let fault = startup.fault().expect("immutable moving rejection");
        assert_eq!(fault.step, Xl330PreflightStep::Feedback);
        assert_eq!(fault.request_bytes_written, 14);
        assert_eq!(fault.last_verified_at, time(21));
        assert_eq!(
            fault
                .completed_steps
                .iter()
                .filter(|step| step.is_some())
                .count(),
            5
        );
        assert_eq!(startup.readback(), None);
        assert!(matches!(
            startup.try_finish(|| panic!("isolated before sampling")),
            Err(Xl330SerialStartupError::Closed)
        ));
        empty(&peer);
        assert_eq!(
            startup.poll(|| Ok(time(22))).expect("settle"),
            Xl330OwnerProgress::Closed
        );
        assert_eq!(startup.fault(), Some(fault));
        empty(&peer);
    }
}
