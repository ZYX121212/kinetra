//! Public serial startup composed with the existing runtime fixture on a PTY.
use super::*;
use rustix::{fd::OwnedFd, fs::OFlags};
use std::{ffi::CString, io, os::unix::ffi::OsStrExt, path::Path};

struct Peer(OwnedFd);
impl Read for Peer {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        rustix::io::read(&self.0, bytes).map_err(Into::into)
    }
}
impl Write for Peer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        rustix::io::write(&self.0, bytes).map_err(Into::into)
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
fn path(name: &CString) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(name.as_bytes()))
}
fn peer() -> (Peer, CString) {
    let fd = rustix::pty::openpt(rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY)
        .unwrap();
    rustix::pty::grantpt(&fd).unwrap();
    rustix::pty::unlockpt(&fd).unwrap();
    let name = rustix::pty::ptsname(&fd, Vec::new()).unwrap();
    let flags = rustix::fs::fcntl_getfl(&fd).unwrap();
    rustix::fs::fcntl_setfl(&fd, flags | OFlags::NONBLOCK).unwrap();
    (Peer(fd), name)
}
fn empty(peer: &mut Peer) {
    assert_eq!(
        peer.read(&mut [0; 128]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}
fn exclusive(name: &CString) {
    // Some PTY drivers admit an open despite TIOCEXCL. Cooperating owners must
    // still be unable to acquire the lock before any configuration or bytes.
    match rustix::fs::open(
        path(name),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK,
        rustix::fs::Mode::empty(),
    ) {
        Err(error) => assert_eq!(error, rustix::io::Errno::BUSY),
        Ok(fd) => assert_eq!(
            rustix::fs::flock(&fd, rustix::fs::FlockOperation::NonBlockingLockExclusive),
            Err(rustix::io::Errno::WOULDBLOCK),
            "same serial resource retains cooperating-owner exclusivity"
        ),
    }
}
fn status(data: &[u8]) -> Vec<u8> {
    let mut body = vec![85, 0];
    for byte in data {
        body.push(*byte);
        if body.ends_with(&[255, 255, 253]) {
            body.push(253);
        }
    }
    let mut out = vec![255, 255, 253, 0, 1];
    out.extend(u16::try_from(body.len() + 2).unwrap().to_le_bytes());
    out.extend(body);
    out.extend(crc(&out).to_le_bytes());
    out
}
fn startup_data(step: usize) -> Vec<u8> {
    match step {
        0 | 6 => vec![0],
        1 => vec![176, 4, 51],
        2 => {
            let mut data = vec![0; 64];
            data[..2].copy_from_slice(&1200_u16.to_le_bytes());
            data[6] = 51;
            data[7] = 1;
            data[8] = 1;
            data[11] = 1;
            data[12] = 255;
            data[13] = 2;
            data[31] = 70;
            data[32] = 60;
            data[34] = 37;
            data[38..40].copy_from_slice(&500_u16.to_le_bytes());
            data[44..48].copy_from_slice(&41_u32.to_le_bytes());
            data[63] = 53;
            data
        }
        3 => {
            let mut data = vec![0; 35];
            data[4] = 2;
            data[34] = 5;
            data
        }
        4 => vec![0; 4],
        5 => {
            let mut data = vec![0; 27];
            data[24] = 50;
            data[26] = 25;
            data
        }
        _ => panic!("exactly seven profile steps"),
    }
}
fn finish_readback(peer: &mut Peer, name: &CString, startup: &mut Xl330SerialStartup) {
    for (step, (address, count)) in [
        (64, 1),
        (0, 0),
        (0, 64),
        (64, 35),
        (104, 4),
        (120, 27),
        (64, 1),
    ]
    .into_iter()
    .enumerate()
    {
        exclusive(name);
        startup.poll(|| Ok(time(0))).unwrap();
        empty(peer);
        startup.poll(|| Ok(time(0))).unwrap();
        let ping = step == 1;
        let request = packet(peer, if ping { 10 } else { 14 }, if ping { 1 } else { 2 });
        if !ping {
            assert_eq!(&request[8..12], &[address, 0, count, 0]);
        }
        peer.write_all(&status(&startup_data(step))).unwrap();
        startup.poll(|| Ok(time(0))).unwrap();
    }
}
fn bench() -> Bench<Xl330SerialTransport, Peer, impl Fn() -> Result<Timestamp, TimeError>> {
    let (mut peer, name) = peer();
    let (control, io) =
        joint_owner_exchange(DEVICE, SESSION, time(0), Duration::from_secs(1)).unwrap();
    let now = Rc::new(Cell::new(0u64));
    let clock = now.clone();
    let endpoint = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_millis(100),
        Duration::from_millis(100),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    let profile =
        Xl330Profile::new(51, 57_600, 500, 41, Duration::from_millis(100), limits()).unwrap();
    let config = Xl330SerialStartupConfig::new(
        profile,
        Duration::from_millis(10),
        Duration::from_millis(50),
        Duration::from_millis(10),
    )
    .unwrap();
    // This deterministic clock stays at the origin during startup. It does not
    // measure PTY latency or establish physical/USB response timing or lineage.
    let mut startup = Xl330SerialStartup::open(
        path(&name),
        io,
        DEVICE,
        DynamixelId::new(1).unwrap(),
        config,
        EventId::from_u128(100),
        || Ok(time(0)),
    )
    .unwrap();
    assert!(matches!(
        startup.try_finish(|| panic!("incomplete rejects before sampling")),
        Err(Xl330SerialStartupError::Incomplete)
    ));
    assert!(matches!(
        endpoint.cached_feedback(),
        Err(JointEndpointError::Feedback(JointFeedbackError::Missing))
    ));
    assert_eq!(endpoint.health().status(), HealthStatus::Unknown);
    finish_readback(&mut peer, &name, &mut startup);
    assert!(
        matches!(
            endpoint.cached_feedback(),
            Err(JointEndpointError::Feedback(JointFeedbackError::Missing))
        ),
        "readback never publishes State"
    );
    assert_eq!(endpoint.health().status(), HealthStatus::Unknown);
    let (mut owner, handoff) = startup.try_finish(|| Ok(time(0))).unwrap();
    assert_eq!(handoff.readback.device_id, DEVICE);
    assert_eq!(handoff.readback.session_id, SESSION);
    assert_eq!(handoff.readback.event_id, EventId::from_u128(100));
    assert_eq!(handoff.readback.readback.profile(), profile);
    assert_eq!(handoff.handed_off_at, time(0));
    assert_eq!(handoff.handoff_before, time(50));
    exclusive(&name);
    empty(&mut peer);
    let device = JointHardware::new(
        endpoint,
        DEVICE,
        SOURCE,
        JointHardwareLimits::new(
            limits(),
            Duration::from_millis(100),
            Duration::from_millis(100),
        )
        .unwrap(),
        time(0),
    )
    .unwrap();
    // The peer now supplies synthetic execution samples as a domain fixture.
    // No torque-on transition or commissioned physical readiness is inferred.
    let initial = read_state(&mut owner, &mut peer, 0, 101, 1, 0, 0);
    now.set(5);
    Bench {
        owner,
        peer,
        device,
        now,
        initial,
    }
}
fn closed(peer: &mut Peer) {
    match peer.read(&mut [0]) {
        Ok(0) => (),
        Err(error) if error.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => (),
        result => panic!("closed PTY slave must return EOF or EIO: {result:?}"),
    }
}
#[test]
fn public_serial_startup_preserves_skill_to_measured_receipt_and_replay() {
    run_bench(bench(), false, closed);
}
#[test]
fn public_serial_startup_preserves_cancelled_measured_stop_without_task_success() {
    run_bench(bench(), true, closed);
}
#[test]
fn public_serial_startup_preserves_written_effect_after_corrupt_ack_and_replay() {
    failed_response_bench(bench(), false, |peer| {
        let mut bad = ACK;
        bad[10] ^= 1;
        peer.write_all(&bad).unwrap();
    });
}
