//! Unix-only, read-only commissioning probe. Never run beside an actuator owner.
//! Even ping/read packets can feed a DYNAMIXEL bus watchdog. Start torque-off.

#[cfg(unix)]
mod unix {
    use kinetra_core::{
        ClockDomain, JointAngle, JointCurrent, JointLimits, JointVelocity, Timestamp,
    };
    use kinetra_hardware::{
        DynamixelId, DynamixelReadRequest, DynamixelStatus, Xl330Preflight, Xl330PreflightError,
        Xl330PreflightEvidence, Xl330PreflightStep, Xl330Profile,
    };
    use serial2::{CharSize, FlowControl, Parity, SerialPort, StopBits};
    use std::{
        error::Error,
        io,
        path::Path,
        time::{Duration, Instant},
    };

    const IO_SLICE: Duration = Duration::from_millis(10);
    const TRANSACTION_BUDGET: Duration = Duration::from_millis(500);

    struct TtyOwner {
        port: SerialPort,
    }

    impl TtyOwner {
        fn acquire(path: &Path) -> io::Result<Self> {
            let fd = rustix::fs::open(
                path,
                rustix::fs::OFlags::RDWR
                    | rustix::fs::OFlags::NOCTTY
                    | rustix::fs::OFlags::NONBLOCK
                    | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )?;
            rustix::fs::flock(&fd, rustix::fs::FlockOperation::NonBlockingLockExclusive)?;
            rustix::termios::ioctl_tiocexcl(&fd)?;
            let mut owner = Self {
                port: SerialPort::from(fd),
            };
            owner.port.set_read_timeout(IO_SLICE)?;
            owner.port.set_write_timeout(IO_SLICE)?;
            Ok(owner)
        }

        fn open(path: &Path, baud: u32) -> io::Result<Self> {
            // Configuration only starts after both ownership checks succeed.
            let mut owner = Self::acquire(path)?;
            let mut settings = owner.port.get_configuration()?;
            settings.set_raw();
            settings.set_baud_rate(baud)?;
            settings.set_char_size(CharSize::Bits8);
            settings.set_stop_bits(StopBits::One);
            settings.set_parity(Parity::None);
            settings.set_flow_control(FlowControl::None);
            owner.port.set_configuration(&settings)?;
            owner.port.set_read_timeout(IO_SLICE)?;
            owner.port.set_write_timeout(IO_SLICE)?;
            Ok(owner)
        }
    }
    impl Drop for TtyOwner {
        fn drop(&mut self) {
            // Best effort on shutdown; ownership of the descriptor is still
            // released normally. This performs no actuator command or drain.
            let _ = rustix::termios::ioctl_tiocnxcl(&self.port);
        }
    }

    fn timeout() -> io::Error {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "commissioning transaction deadline exceeded; no retry",
        )
    }

    fn transaction(
        port: &SerialPort,
        request: DynamixelReadRequest,
        budget: Duration,
    ) -> Result<DynamixelStatus, Box<dyn Error>> {
        let started = Instant::now();
        let mut written = 0;
        let mut response = request.response();
        let mut buffer = [0; 128];
        // Both elapsed time and work are bounded. Configured syscalls can exceed
        // their timeout under host scheduling: this is startup I/O, not RT work.
        for _ in 0..256 {
            if started.elapsed() >= budget {
                return Err(timeout().into());
            }
            if written < request.as_bytes().len() {
                match port.write(&request.as_bytes()[written..]) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "serial write made no progress",
                        )
                        .into());
                    }
                    Ok(count) => written += count,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(error.into()),
                }
                continue;
            }
            match port.read(&mut buffer) {
                Ok(0) => {
                    return Err(
                        io::Error::new(io::ErrorKind::UnexpectedEof, "serial peer closed").into(),
                    );
                }
                Ok(count) => {
                    if started.elapsed() >= budget {
                        return Err(timeout().into());
                    }
                    if let Some(status) = response.push(&buffer[..count])? {
                        return Ok(status);
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Err(io::Error::other("commissioning transaction work limit exhausted; no retry").into())
    }

    struct InspectionClock {
        origin: Instant,
        domain: ClockDomain,
    }
    impl InspectionClock {
        fn sample(&self) -> io::Result<Timestamp> {
            let nanos = u64::try_from(self.origin.elapsed().as_nanos())
                .map_err(|_| io::Error::other("inspection clock overflow"))?;
            Ok(Timestamp::from_nanos(self.domain, nanos))
        }
    }
    #[derive(Debug)]
    struct SerialPreflightError {
        step: Xl330PreflightStep,
        fault: Xl330PreflightError,
        anchor: Timestamp,
        source: Option<Box<dyn Error>>,
    }
    impl std::fmt::Display for SerialPreflightError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "preflight step={:?} fault={} last_verified_clock={} last_verified_nanos={}",
                self.step,
                self.fault,
                self.anchor.domain().id().get(),
                self.anchor.as_nanos()
            )?;
            if let Some(error) = &self.source {
                write!(f, " source={error}")?;
            }
            Ok(())
        }
    }
    impl Error for SerialPreflightError {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            self.source.as_deref().or(Some(&self.fault))
        }
    }
    fn serial_fault(
        check: &mut Xl330Preflight,
        step: Xl330PreflightStep,
        source: Option<Box<dyn Error>>,
    ) -> SerialPreflightError {
        let fault = check.abort();
        SerialPreflightError {
            step,
            fault,
            anchor: check.last_verified_at(),
            source,
        }
    }
    fn inspect_profile(
        port: &SerialPort,
        id: DynamixelId,
        profile: Xl330Profile,
        clock: &InspectionClock,
        budget: Duration,
    ) -> Result<Xl330PreflightEvidence, Box<dyn Error>> {
        let started_at = clock.sample()?;
        let deadline = started_at.checked_add(budget)?;
        let mut check = Xl330Preflight::new(id, profile, started_at, budget)?;
        for _ in 0..7 {
            let step = check.step().ok_or("preflight closed without evidence")?;
            let at = clock
                .sample()
                .map_err(|error| serial_fault(&mut check, step, Some(Box::new(error))))?;
            let request = check
                .next_request(at)
                .map_err(|_| serial_fault(&mut check, step, None))?;
            let remaining = deadline.checked_duration_since(at)?;
            let status = transaction(port, request, remaining.min(TRANSACTION_BUDGET))
                .map_err(|error| serial_fault(&mut check, step, Some(error)))?;
            let received_at = clock
                .sample()
                .map_err(|error| serial_fault(&mut check, step, Some(Box::new(error))))?;
            if let Some(evidence) = check
                .accept(&status, received_at)
                .map_err(|_| serial_fault(&mut check, step, None))?
            {
                return Ok(evidence);
            }
        }
        Err("preflight exhausted seven reads without evidence".into())
    }
    fn quiet_start(port: &SerialPort) -> Result<(), Box<dyn Error>> {
        // Reject observed traffic rather than draining and relabeling a late reply.
        let mut unexpected = [0; 128];
        match port.read(&mut unexpected) {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(())
            }
            Err(error) => Err(error.into()),
            Ok(_) => Err("unexpected startup traffic or closed port; stop commissioning".into()),
        }
    }
    fn required<T: std::str::FromStr>(
        args: &mut impl Iterator<Item = std::ffi::OsString>,
        name: &str,
    ) -> Result<T, Box<dyn Error>>
    where
        T::Err: Error + 'static,
    {
        let text = args
            .next()
            .ok_or_else(|| format!("missing preflight argument {name}"))?
            .into_string()
            .map_err(|_| format!("preflight argument {name} is not UTF-8"))?;
        text.parse::<T>()
            .map_err(|error| format!("invalid preflight argument {name}: {error}").into())
    }
    fn preflight_run(
        mut args: impl Iterator<Item = std::ffi::OsString>,
    ) -> Result<(), Box<dyn Error>> {
        let path = args.next().ok_or("missing preflight PORT")?;
        let id = DynamixelId::new(required(&mut args, "ID")?)?;
        let baud = required(&mut args, "BAUD")?;
        let firmware = required(&mut args, "FIRMWARE")?;
        let current = required(&mut args, "CURRENT_MA")?;
        let speed = required(&mut args, "SPEED_UNITS")?;
        let watchdog = Duration::from_millis(required(&mut args, "WATCHDOG_MS")?);
        let limits = JointLimits::new(
            JointAngle::new(required(&mut args, "MIN_RAD")?)?,
            JointAngle::new(required(&mut args, "MAX_RAD")?)?,
            JointVelocity::new(required(&mut args, "MAX_SPEED_RAD_S")?)?,
            JointCurrent::new(required(&mut args, "MAX_CURRENT_A")?)?,
        )?;
        let clock_id = required(&mut args, "CLOCK_ID")?;
        if args.next().is_some() {
            return Err("too many preflight arguments".into());
        }
        let domain = ClockDomain::monotonic(clock_id)
            .ok_or("CLOCK_ID must be nonzero and unique to this inspection")?;
        let profile = Xl330Profile::new(firmware, baud, current, speed, watchdog, limits)?;
        // All profile/argument checks precede opening or configuring the device.
        let owner = TtyOwner::open(Path::new(&path), baud)?;
        quiet_start(&owner.port)?;
        let clock = InspectionClock {
            origin: Instant::now(),
            domain,
        };
        let evidence = inspect_profile(&owner.port, id, profile, &clock, Duration::from_secs(2))?;
        let (feedback, received_at) = evidence.feedback();
        println!(
            "preflight=readback_complete id={} clock={} started_nanos={} completed_nanos={} feedback_received_nanos={} position_ticks={} velocity_raw={} current_mA={}",
            evidence.id().get(),
            domain.id().get(),
            evidence.started_at().as_nanos(),
            evidence.completed_at().as_nanos(),
            received_at.as_nanos(),
            feedback.position_ticks(),
            feedback.velocity_raw(),
            feedback.current_milliamperes()
        );
        println!(
            "profile firmware={firmware} baud={baud} current_limit_mA={current} speed_limit_raw={speed} watchdog_ms={} min_rad={} max_rad={} max_speed_rad_s={} max_current_A={}",
            watchdog.as_millis(),
            limits.minimum().radians(),
            limits.maximum().radians(),
            limits.maximum_speed().radians_per_second(),
            limits.maximum_current().amperes()
        );
        println!(
            "Historical torque-off readback; no device readiness, acquisition timestamp, actuator authority or physical safety qualification granted."
        );
        Ok(())
    }

    pub(super) fn run() -> Result<(), Box<dyn Error>> {
        let mut args = std::env::args_os().skip(1);
        let path = args.next().ok_or(
            "usage: dynamixel_probe PORT [ID=1] [BAUD=57600]; torque-off commissioning only",
        )?;
        if path == "--preflight" {
            return preflight_run(args);
        }
        let id = args
            .next()
            .map_or(Ok(1), |s| s.to_string_lossy().parse::<u8>())?;
        let baud = args
            .next()
            .map_or(Ok(57_600), |s| s.to_string_lossy().parse::<u32>())?;
        if args.next().is_some() {
            return Err("too many arguments".into());
        }
        if ![
            9_600, 57_600, 115_200, 1_000_000, 2_000_000, 3_000_000, 4_000_000,
        ]
        .contains(&baud)
        {
            return Err("baud rate is not in the XL330 documented table".into());
        }
        let id = DynamixelId::new(id)?;
        let owner = TtyOwner::open(Path::new(&path), baud)?;
        quiet_start(&owner.port)?;
        let identity = transaction(
            &owner.port,
            DynamixelReadRequest::ping(id),
            TRANSACTION_BUDGET,
        )?;
        let identity = identity.parameters();
        let model = u16::from_le_bytes([identity[0], identity[1]]);
        println!("id={} model={} firmware={}", id.get(), model, identity[2]);
        if model != 1200 {
            return Err("device is not the candidate XL330-M288-T (model 1200)".into());
        }
        let torque = transaction(
            &owner.port,
            DynamixelReadRequest::registers(id, 64, 1)?,
            TRANSACTION_BUDGET,
        )?;
        if torque.parameters() != [0] {
            return Err("torque is enabled or state is invalid; no further probing or automatic torque change".into());
        }
        let feedback = transaction(
            &owner.port,
            DynamixelReadRequest::registers(id, 120, 27)?,
            TRANSACTION_BUDGET,
        )?;
        let p = feedback.parameters();
        let joint = feedback.xl330_feedback()?;
        let position = joint.position_ticks();
        let velocity = joint.velocity_raw();
        let current = joint.current_milliamperes();
        println!(
            "torque=off position_ticks={position} velocity_raw={velocity} current_mA={current} voltage_decivolts={} temperature_C={}",
            u16::from_le_bytes([p[24], p[25]]),
            p[26]
        );
        println!(
            "Read-only protocol evidence; no motion, force calibration, watchdog configuration or hardware qualification performed."
        );
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        const RESPONSE: [u8; 14] = [
            0xff, 0xff, 0xfd, 0, 1, 7, 0, 0x55, 0, 6, 4, 0x26, 0x65, 0x5d,
        ];
        fn pair() -> (SerialPort, SerialPort) {
            // macOS PTYs do not support serial2's IOSSIOSPEED configuration.
            // Use safe rustix PTY/termios APIs for this kernel transport fixture;
            // physical USB baud configuration remains a separate hardware gate.
            let master = rustix::pty::openpt(
                rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY,
            )
            .expect("master");
            rustix::io::fcntl_setfd(&master, rustix::io::FdFlags::CLOEXEC).expect("close on exec");
            rustix::pty::grantpt(&master).expect("grant");
            rustix::pty::unlockpt(&master).expect("unlock");
            let name = rustix::pty::ptsname(&master, Vec::new()).expect("slave path");
            let slave = rustix::fs::open(
                name.as_c_str(),
                rustix::fs::OFlags::RDWR
                    | rustix::fs::OFlags::NOCTTY
                    | rustix::fs::OFlags::NONBLOCK
                    | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )
            .expect("slave");
            for fd in [&master, &slave] {
                let mut settings = rustix::termios::tcgetattr(fd).expect("termios");
                settings.make_raw();
                rustix::termios::tcsetattr(fd, rustix::termios::OptionalActions::Now, &settings)
                    .expect("raw PTY");
            }
            let (mut a, mut b) = (SerialPort::from(master), SerialPort::from(slave));
            for port in [&mut a, &mut b] {
                port.set_read_timeout(IO_SLICE).expect("read timeout");
                port.set_write_timeout(IO_SLICE).expect("write timeout");
            }
            (a, b)
        }
        #[test]
        fn real_kernel_serial_io_reads_fragmented_vendor_status() {
            let (a, mut b) = pair();
            b.set_read_timeout(Duration::from_secs(1))
                .expect("fixture scheduling budget");
            let peer = std::thread::spawn(move || {
                let mut bytes = [0; 10];
                b.read_exact(&mut bytes).expect("request");
                assert_eq!(bytes, [0xff, 0xff, 0xfd, 0, 1, 3, 0, 1, 0x19, 0x4e]);
                b.write_all(&RESPONSE[..7]).expect("first fragment");
                b.write_all(&RESPONSE[7..]).expect("second fragment");
                b // Keep peer open until host has consumed the response.
            });
            let result = transaction(
                &a,
                DynamixelReadRequest::ping(DynamixelId::new(1).expect("ID")),
                Duration::from_secs(1),
            );
            let _peer = peer.join().expect("peer thread");
            assert_eq!(
                result.expect("physical serial transport").parameters(),
                [6, 4, 0x26]
            );
        }
        #[test]
        fn silent_peer_expires_without_resending_request() {
            let (a, b) = pair();
            let result = transaction(
                &a,
                DynamixelReadRequest::ping(DynamixelId::new(1).expect("ID")),
                Duration::from_millis(30),
            );
            assert!(result.is_err());
            let mut bytes = [0; 32];
            assert_eq!(b.read(&mut bytes).expect("one request"), 10);
        }
        fn profile_fixture() -> Xl330Profile {
            let physical = JointLimits::new(
                JointAngle::new(-1.0).unwrap(),
                JointAngle::new(1.0).unwrap(),
                JointVelocity::new(1.0).unwrap(),
                JointCurrent::new(1.0).unwrap(),
            )
            .unwrap();
            Xl330Profile::new(51, 57_600, 500, 20, Duration::from_millis(100), physical).unwrap()
        }
        fn status_fixture(data: &[u8]) -> Vec<u8> {
            let mut frame = vec![0xff, 0xff, 0xfd, 0, 1, 0, 0, 0x55, 0];
            // These independent fixed register fixtures contain no stuffing marker.
            frame.extend_from_slice(data);
            let length = u16::try_from(frame.len() - 7 + 2).unwrap();
            frame[5..7].copy_from_slice(&length.to_le_bytes());
            let mut crc = 0_u16;
            for &byte in &frame {
                crc ^= u16::from(byte) << 8;
                for _ in 0..8 {
                    crc = if crc & 0x8000 == 0 {
                        crc << 1
                    } else {
                        (crc << 1) ^ 0x8005
                    };
                }
            }
            frame.extend_from_slice(&crc.to_le_bytes());
            frame
        }
        fn register_fixture(index: usize) -> Vec<u8> {
            match index {
                0 | 6 => vec![0],
                1 => vec![0xb0, 4, 51],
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
                    p[24] = 50;
                    p[26] = 25;
                    p
                }
                _ => panic!("seven-step fixture"),
            }
        }
        fn peer_read_request(port: &SerialPort, index: usize) {
            let mut bytes = vec![0; if index == 1 { 10 } else { 14 }];
            port.read_exact(&mut bytes).unwrap();
            assert_eq!(&bytes[..5], &[0xff, 0xff, 0xfd, 0, 1]);
            if index == 1 {
                assert_eq!(bytes[7], 1);
            } else {
                assert_eq!(bytes[7], 2);
                let (address, count) = [
                    (64_u16, 1_u16),
                    (0, 0),
                    (0, 64),
                    (64, 35),
                    (104, 4),
                    (120, 27),
                    (64, 1),
                ][index];
                assert_eq!(&bytes[8..10], address.to_le_bytes());
                assert_eq!(&bytes[10..12], count.to_le_bytes());
            }
        }
        #[test]
        fn real_kernel_preflight_reads_all_seven_steps_and_preserves_reception_evidence() {
            let (a, mut b) = pair();
            b.set_read_timeout(Duration::from_secs(1)).unwrap();
            let peer = std::thread::spawn(move || {
                for index in 0..7 {
                    peer_read_request(&b, index);
                    let frame = status_fixture(&register_fixture(index));
                    b.write_all(&frame[..7]).unwrap();
                    b.write_all(&frame[7..]).unwrap();
                }
                b
            });
            let clock = InspectionClock {
                origin: Instant::now(),
                domain: ClockDomain::monotonic(77).unwrap(),
            };
            let result = inspect_profile(
                &a,
                DynamixelId::new(1).unwrap(),
                profile_fixture(),
                &clock,
                Duration::from_secs(2),
            );
            let _peer = peer.join().unwrap();
            let evidence = result.unwrap();
            assert_eq!(evidence.id(), DynamixelId::new(1).unwrap());
            assert!(
                evidence
                    .completed_at()
                    .checked_duration_since(evidence.feedback().1)
                    .is_ok()
            );
            assert!(
                evidence
                    .feedback()
                    .1
                    .checked_duration_since(evidence.started_at())
                    .is_ok()
            );
            assert_eq!(evidence.completed_at().domain(), clock.domain);
        }
        #[test]
        fn real_kernel_preflight_stops_after_readback_refusal_or_bad_frame() {
            for malformed in [false, true] {
                let (a, mut b) = pair();
                b.set_read_timeout(Duration::from_secs(1)).unwrap();
                let peer = std::thread::spawn(move || {
                    for index in 0..4 {
                        peer_read_request(&b, index);
                        let mut data = register_fixture(index);
                        if index == 3 && !malformed {
                            data[34] = 0xff;
                        } // Latched drive watchdog fault.
                        let mut frame = status_fixture(&data);
                        if index == 3 && malformed {
                            frame[8] ^= 1;
                        }
                        b.write_all(&frame).unwrap();
                    }
                    b
                });
                let clock = InspectionClock {
                    origin: Instant::now(),
                    domain: ClockDomain::monotonic(78).unwrap(),
                };
                let result = inspect_profile(
                    &a,
                    DynamixelId::new(1).unwrap(),
                    profile_fixture(),
                    &clock,
                    Duration::from_secs(2),
                );
                let mut peer = peer.join().unwrap();
                let error = result.unwrap_err();
                let report = error.downcast_ref::<SerialPreflightError>().unwrap();
                assert_eq!(report.step, Xl330PreflightStep::Ram);
                if malformed {
                    assert_eq!(report.fault, Xl330PreflightError::Aborted);
                    assert!(report.source.is_some());
                } else {
                    assert!(matches!(
                        report.fault,
                        Xl330PreflightError::Readback {
                            address: 98,
                            actual: 255,
                            expected: 5,
                            ..
                        }
                    ));
                }
                peer.set_read_timeout(Duration::from_millis(30)).unwrap();
                let mut extra = [0; 14];
                assert!(
                    matches!(peer.read(&mut extra),Err(e) if matches!(e.kind(),io::ErrorKind::TimedOut|io::ErrorKind::WouldBlock))
                );
            }
        }
        #[test]
        fn real_kernel_preflight_timeout_does_not_continue_with_a_late_response() {
            let (a, mut b) = pair();
            b.set_read_timeout(Duration::from_secs(1)).unwrap();
            let peer = std::thread::spawn(move || {
                peer_read_request(&b, 0);
                b
            });
            let clock = InspectionClock {
                origin: Instant::now(),
                domain: ClockDomain::monotonic(79).unwrap(),
            };
            let result = inspect_profile(
                &a,
                DynamixelId::new(1).unwrap(),
                profile_fixture(),
                &clock,
                Duration::from_millis(30),
            );
            let mut peer = peer.join().unwrap();
            let error = result.unwrap_err();
            let report = error.downcast_ref::<SerialPreflightError>().unwrap();
            assert_eq!(report.step, Xl330PreflightStep::InitialTorque);
            assert!(report.source.is_some());
            peer.write_all(&status_fixture(&[0])).unwrap(); // Session already returned a fault; no resumption.
            peer.set_read_timeout(Duration::from_millis(30)).unwrap();
            let mut extra = [0; 14];
            assert!(
                matches!(peer.read(&mut extra),Err(e) if matches!(e.kind(),io::ErrorKind::TimedOut|io::ErrorKind::WouldBlock))
            );
        }
        #[test]
        fn preflight_arguments_are_validated_before_opening_the_named_port() {
            let values = [
                "/KINETRA_NONEXISTENT_PREFLIGHT_PORT",
                "1",
                "57600",
                "0",
                "500",
                "20",
                "100",
                "-1",
                "1",
                "1",
                "1",
                "80",
            ];
            let error =
                preflight_run(values.into_iter().map(std::ffi::OsString::from)).unwrap_err();
            assert_eq!(
                error.downcast_ref::<Xl330PreflightError>(),
                Some(&Xl330PreflightError::Profile)
            );
            assert!(
                preflight_run(
                    ["/KINETRA_NONEXISTENT_PREFLIGHT_PORT"]
                        .into_iter()
                        .map(std::ffi::OsString::from)
                )
                .is_err()
            );
        }
        #[test]
        fn exclusive_open_rejects_second_owner_and_releases_on_drop() {
            let (_master, slave) = pair();
            let name = rustix::termios::ttyname(&slave, Vec::new()).expect("PTY name");
            let path = Path::new(name.to_str().expect("local tty path"));
            drop(slave);
            let owner = TtyOwner::acquire(path).expect("first exclusive owner");
            assert!(TtyOwner::acquire(path).is_err());
            drop(owner);
            let _next = TtyOwner::acquire(path).expect("ownership released");
        }
    }
}

#[cfg(unix)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    unix::run()
}

#[cfg(not(unix))]
fn main() {
    eprintln!("This commissioning example currently supports Unix serial ownership only.");
    std::process::exit(1);
}
