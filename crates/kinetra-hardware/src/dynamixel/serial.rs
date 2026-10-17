//! Startup-only serial configuration and a single-operation native transport.
use super::{Xl330Profile, Xl330WriteError};
use rustix::{
    fd::OwnedFd,
    fs::{FlockOperation, Mode, OFlags},
    termios::{
        ControlModes, InputModes, LocalModes, OptionalActions, OutputModes, SpecialCodeIndex,
        Termios,
    },
};
use std::{error::Error, fmt, io, io::Read, io::Write, path::Path};

/// Startup operation that failed before the resource became available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330SerialStage {
    /// Open without controlling-terminal acquisition or a blocking open.
    Open,
    /// Acquire the nonwaiting advisory owner lock.
    Lock,
    /// Request kernel terminal exclusivity; enforcement depends on the driver.
    Exclusive,
    /// Obtain the terminal settings.
    ReadSettings,
    /// Encode the exact commissioned baud; no fallback is allowed.
    Baud,
    /// Apply settings immediately, without drain or input discard.
    ApplySettings,
    /// Read back the applied settings.
    VerifySettings,
    /// Read back nonblocking and close-on-exec flags.
    VerifyFlags,
}

/// Serial startup rejection; no device readiness or actuation is implied.
#[derive(Debug)]
pub enum Xl330SerialError {
    /// The owner identity or response-window configuration is invalid.
    OwnerConfiguration(Xl330WriteError),
    /// Original operating-system error at a specific startup operation.
    Native {
        /// Operation whose native call failed.
        stage: Xl330SerialStage,
        /// Original error, including its OS code.
        source: io::Error,
    },
    /// The kernel did not retain the requested line settings or descriptor flags.
    ConfigurationMismatch,
}
impl fmt::Display for Xl330SerialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OwnerConfiguration(error) => error.fmt(f),
            Self::Native { stage, source } => write!(f, "XL330 serial {stage:?}: {source}"),
            Self::ConfigurationMismatch => {
                f.write_str("XL330 serial configuration readback differs")
            }
        }
    }
}
impl Error for Xl330SerialError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::OwnerConfiguration(error) => Some(error),
            Self::Native { source, .. } => Some(source),
            Self::ConfigurationMismatch => None,
        }
    }
}
fn native<T>(
    stage: Xl330SerialStage,
    result: rustix::io::Result<T>,
) -> Result<T, Xl330SerialError> {
    result.map_err(|source| Xl330SerialError::Native {
        stage,
        source: source.into(),
    })
}

/// Sole Linux/macOS terminal resource for the trusted actuator I/O owner.
///
/// [`super::Xl330SerialStartup::open`] constructs and retains this resource.
/// No public constructor, clone, or descriptor conversion is supplied. Each
/// `Read::read` / `Write::write` performs exactly one nonblocking kernel call,
/// preserving partial counts, `WouldBlock`, `Interrupted`, and other errors.
/// There is no readiness polling, internal retry, allocation, drain, or flush.
/// `Write::flush` returns `Unsupported` without touching the terminal.
///
/// Opening/configuration and Drop belong outside control and async executor
/// paths. Drop best-effort clears terminal exclusivity and then closes the
/// descriptor; it sends no Stop, torque command, or watchdog reset. Opening may
/// change electrical modem lines according to the driver. This adapter does not
/// control USB latency, prove physical baud, or qualify a hardware deadline.
///
/// The advisory lock excludes cooperating owners. Kernel terminal exclusivity is
/// also requested, but its enforcement depends on the driver and privileges;
/// macOS PTY qualification admits extra opens while retaining the owner lock.
/// Previously open or privileged descriptors cannot be revoked. Deployment must
/// enforce actuator-process ownership and access rights independently of this lock.
/// No reconnect or stale-input discard is performed. Opening never establishes
/// a fresh response lineage, commissioned device identity, or readiness.
#[derive(Debug)]
pub struct Xl330SerialTransport {
    fd: OwnedFd,
}
impl Xl330SerialTransport {
    /// Exclusively opens and verifies raw 8N1 with no flow control and exact baud.
    /// Uses immediate termios application, retaining any preexisting input for
    /// the owner's fail-closed quiet check. Does not read or write device bytes.
    /// Unsupported rates fail rather than selecting a nearby rate.
    ///
    /// # Errors
    /// Returns the original staged native error or a configuration mismatch.
    /// Every failure releases the acquired descriptor/lock and, once installed,
    /// terminal exclusivity. It does not restore changed settings or certify
    /// that reopening after a failed execution session is safe.
    pub(in crate::dynamixel) fn open(
        path: &Path,
        profile: &Xl330Profile,
    ) -> Result<Self, Xl330SerialError> {
        let resource = Self::acquire(path)?;
        resource.configure(profile.baud_rate())?;
        Ok(resource)
    }

    fn acquire(path: &Path) -> Result<Self, Xl330SerialError> {
        let fd = native(
            Xl330SerialStage::Open,
            rustix::fs::open(
                path,
                OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            ),
        )?;
        native(
            Xl330SerialStage::Lock,
            rustix::fs::flock(&fd, FlockOperation::NonBlockingLockExclusive),
        )?;
        native(
            Xl330SerialStage::Exclusive,
            rustix::termios::ioctl_tiocexcl(&fd),
        )?;
        // Acquire RAII custody before any fallible configuration/readback.
        Ok(Self { fd })
    }

    fn configure(&self, baud: u32) -> Result<(), Xl330SerialError> {
        let mut settings = native(
            Xl330SerialStage::ReadSettings,
            rustix::termios::tcgetattr(&self.fd),
        )?;
        // Clear all inherited translation/flow/local flags, including BSD modem
        // flow-control bits that have no named rustix constant. set_speed below
        // installs the platform's baud encoding after this fixed 8N1 preset.
        settings.input_modes = InputModes::empty();
        settings.output_modes = OutputModes::empty();
        settings.local_modes = LocalModes::empty();
        settings.control_modes = ControlModes::CS8 | ControlModes::CREAD | ControlModes::CLOCAL;
        #[cfg(target_os = "linux")]
        {
            settings.line_discipline = 0;
        }
        // VMIN=1 distinguishes empty nonblocking input (EAGAIN) from EOF. No
        // terminal timer is allowed to introduce a synchronous wait.
        settings.special_codes[SpecialCodeIndex::VMIN] = 1;
        settings.special_codes[SpecialCodeIndex::VTIME] = 0;
        native(Xl330SerialStage::Baud, settings.set_speed(baud))?;
        native(
            Xl330SerialStage::ApplySettings,
            rustix::termios::tcsetattr(&self.fd, OptionalActions::Now, &settings),
        )?;
        let actual = native(
            Xl330SerialStage::VerifySettings,
            rustix::termios::tcgetattr(&self.fd),
        )?;
        let flags = native(
            Xl330SerialStage::VerifyFlags,
            rustix::fs::fcntl_getfl(&self.fd),
        )?;
        let fd_flags = native(
            Xl330SerialStage::VerifyFlags,
            rustix::io::fcntl_getfd(&self.fd),
        )?;
        if !matches_settings(&actual, &settings, baud)
            || !flags.contains(OFlags::NONBLOCK)
            || !fd_flags.contains(rustix::io::FdFlags::CLOEXEC)
        {
            return Err(Xl330SerialError::ConfigurationMismatch);
        }
        Ok(())
    }
}

fn matches_settings(actual: &Termios, expected: &Termios, baud: u32) -> bool {
    // Normalize only the OS baud-bit representation after checking both exact
    // rates. All other control bits, including unnamed modem flow flags, must
    // still equal the requested preset. This is startup-only fixed-size work.
    if actual.input_speed() != baud || actual.output_speed() != baud {
        return false;
    }
    let mut normalized = actual.clone();
    if normalized.set_speed(baud).is_err() {
        return false;
    }
    #[cfg(target_os = "linux")]
    if actual.line_discipline != 0 {
        return false;
    }
    actual.input_modes == expected.input_modes
        && actual.output_modes == expected.output_modes
        && actual.local_modes == expected.local_modes
        && normalized.control_modes == expected.control_modes
        && actual.special_codes[SpecialCodeIndex::VMIN] == 1
        && actual.special_codes[SpecialCodeIndex::VTIME] == 0
}

impl Read for Xl330SerialTransport {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        rustix::io::read(&self.fd, buffer).map_err(Into::into)
    }
}
impl Write for Xl330SerialTransport {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        rustix::io::write(&self.fd, buffer).map_err(Into::into)
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "XL330 serial flush is forbidden",
        ))
    }
}
impl Drop for Xl330SerialTransport {
    fn drop(&mut self) {
        let _ = rustix::termios::ioctl_tiocnxcl(&self.fd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynamixel::command::tests::{ACK, DEVICE, time, token_with_id};
    use crate::{DynamixelId, Xl330OwnerIo, Xl330OwnerProgress, joint_owner_exchange};
    use kinetra_core::{ActionId, DeviceId, EventId, JointAction, SessionId};
    use kinetra_core::{JointAngle, JointCurrent, JointLimits, JointVelocity};
    use std::{ffi::CString, time::Duration};

    fn profile(baud: u32) -> Xl330Profile {
        Xl330Profile::new(
            51,
            baud,
            500,
            41,
            Duration::from_millis(100),
            JointLimits::new(
                JointAngle::new(-1.0).expect("min"),
                JointAngle::new(1.0).expect("max"),
                JointVelocity::new(1.0).expect("speed"),
                JointCurrent::new(1.0).expect("current"),
            )
            .expect("limits"),
        )
        .expect("reviewed profile")
    }
    fn pty() -> (OwnedFd, CString) {
        let master =
            rustix::pty::openpt(rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY)
                .expect("PTY master");
        rustix::pty::grantpt(&master).expect("grant");
        rustix::pty::unlockpt(&master).expect("unlock");
        let flags = rustix::fs::fcntl_getfl(&master).expect("master flags");
        rustix::fs::fcntl_setfl(&master, flags | OFlags::NONBLOCK).expect("nonblocking peer");
        let name = rustix::pty::ptsname(&master, Vec::new()).expect("slave path");
        (master, name)
    }
    fn path(name: &CString) -> &Path {
        use std::os::unix::ffi::OsStrExt;
        Path::new(std::ffi::OsStr::from_bytes(name.as_bytes()))
    }

    fn actor(
        name: &CString,
    ) -> (
        crate::JointControlExchange,
        Xl330OwnerIo<Xl330SerialTransport>,
    ) {
        let (control, owner) = joint_owner_exchange(
            DEVICE,
            SessionId::from_u128(33),
            time(0),
            Duration::from_nanos(100),
        )
        .expect("exchange");
        let actor = Xl330OwnerIo::acquire_serial(
            path(name),
            owner,
            DEVICE,
            DynamixelId::new(1).expect("id"),
            profile(57_600),
            Duration::from_nanos(30),
        )
        .expect("serial actor");
        (control, actor)
    }
    fn stop(control: &mut crate::JointControlExchange, id: u128, at: u64) {
        control
            .submit(
                token_with_id(JointAction::Stop, ActionId::from_u128(id)),
                time(90),
                || Ok(time(at)),
            )
            .expect("trusted Stop admission");
    }
    fn poll(actor: &mut Xl330OwnerIo<Xl330SerialTransport>, at: u64) -> Xl330OwnerProgress {
        actor
            .poll(|| Ok(time(at)))
            .expect("bounded owner progression")
    }

    #[test]
    fn native_owner_keeps_exclusive_resource_across_write_read_write() {
        let (peer, name) = pty();
        let (mut control, mut actor) = actor(&name);
        stop(&mut control, 8, 4);
        poll(&mut actor, 5); // First guarded quiet check, without WRITE.
        let mut wire = [0; 32];
        assert_eq!(
            rustix::io::read(&peer, &mut wire[..])
                .expect_err("unsent")
                .kind(),
            io::ErrorKind::WouldBlock
        );
        poll(&mut actor, 6);
        assert_eq!(rustix::io::read(&peer, &mut wire[..]).expect("WRITE"), 16);
        assert_eq!(&wire[7..14], &[3, 104, 0, 0, 0, 0, 0]);
        assert_eq!(rustix::io::write(&peer, &ACK).expect("ACK"), ACK.len());
        let Xl330OwnerProgress::CompletionPending(ack) = poll(&mut actor, 7) else {
            panic!("ACK")
        };
        assert_eq!(
            poll(&mut actor, 8),
            Xl330OwnerProgress::CompletionPublished(ack)
        );
        assert_eq!(control.poll_completion().expect("completion"), Some(ack));
        actor
            .begin_feedback(EventId::from_u128(77), Duration::from_nanos(30), || {
                Ok(time(9))
            })
            .expect("READ reservation");
        poll(&mut actor, 10); // Quiet boundary before READ.
        poll(&mut actor, 11);
        assert_eq!(rustix::io::read(&peer, &mut wire[..]).expect("READ"), 14);
        assert_eq!(&wire[7..12], &[2, 126, 0, 10, 0]);
        let mut status = vec![255, 255, 253, 0, 1, 14, 0, 85, 0];
        status.extend(20_i16.to_le_bytes());
        status.extend(0_i32.to_le_bytes());
        status.extend(512_i32.to_le_bytes());
        status.extend(crate::dynamixel::crc16(&status).to_le_bytes());
        assert_eq!(
            rustix::io::write(&peer, &status).expect("feedback"),
            status.len()
        );
        poll(&mut actor, 12);
        assert!(Xl330SerialTransport::open(path(&name), &profile(57_600)).is_err());
        stop(&mut control, 9, 13); // Retained raw feedback cannot obstruct Stop.
        poll(&mut actor, 14);
        poll(&mut actor, 15);
        assert_eq!(
            rustix::io::read(&peer, &mut wire[..]).expect("second WRITE"),
            16
        );
        assert_eq!(&wire[7..14], &[3, 104, 0, 0, 0, 0, 0]);
        assert_eq!(
            rustix::io::write(&peer, &ACK).expect("second ACK"),
            ACK.len()
        );
        poll(&mut actor, 16);
        poll(&mut actor, 17);
        assert!(
            control
                .poll_completion()
                .expect("second completion")
                .is_some()
        );
        let raw = actor.take_feedback().expect("original raw evidence");
        assert_eq!(raw.event_id(), EventId::from_u128(77));
        assert_eq!(raw.received_at(), time(12));
        assert_eq!(raw.feedback().position_ticks(), 512);
        assert!(actor.fault().is_none());
        drop(actor);
        let _next = Xl330SerialTransport::open(path(&name), &profile(57_600))
            .expect("owner drop closes resource");
    }

    #[test]
    fn residual_status_survives_configuration_and_closes_before_first_write() {
        let (peer, name) = pty();
        // The existing terminal descriptor represents buffered input from an
        // earlier session. New startup must not flush it into apparent quiet.
        let prior = rustix::fs::open(
            name.as_c_str(),
            OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .expect("prior slave");
        let mut raw = rustix::termios::tcgetattr(&prior).expect("prior settings");
        raw.make_raw();
        rustix::termios::tcsetattr(&prior, OptionalActions::Now, &raw).expect("prior raw");
        assert_eq!(
            rustix::io::write(&peer, &ACK).expect("stale ACK"),
            ACK.len()
        );
        let (mut control, mut actor) = actor(&name);
        stop(&mut control, 8, 4);
        assert!(matches!(
            actor.poll(|| Ok(time(5))),
            Err(crate::Xl330OwnerError::Native(_))
        ));
        let fault = actor.fault().expect("first fault retained");
        assert_eq!(
            fault.cause,
            crate::Xl330IoFault::UnexpectedInput { bytes: ACK.len() }
        );
        assert_eq!(fault.bytes_written, 0);
        assert_eq!(fault.handoff_at, None);
        assert_eq!(fault.last_verified_at, time(5));
        let mut wire = [0; 16];
        assert_eq!(
            rustix::io::read(&peer, &mut wire[..])
                .expect_err("no WRITE")
                .kind(),
            io::ErrorKind::WouldBlock
        );
        poll(&mut actor, 6);
        poll(&mut actor, 7);
        assert!(matches!(
            control.poll_completion().expect("failed completion"),
            Some(kinetra_core::JointDeviceCompletion::Failed { .. })
        ));
        assert_eq!(poll(&mut actor, 8), Xl330OwnerProgress::Closed);
        assert_eq!(actor.fault(), Some(fault));
        drop(prior);
    }

    #[test]
    fn invalid_owner_configuration_is_rejected_before_attempting_open() {
        for (device, timeout, expected) in [
            (
                DeviceId::from_u128(2),
                Duration::from_nanos(30),
                Xl330WriteError::Identity,
            ),
            (DEVICE, Duration::ZERO, Xl330WriteError::Limits),
        ] {
            let (_control, owner) = joint_owner_exchange(
                DEVICE,
                SessionId::from_u128(33),
                time(0),
                Duration::from_nanos(100),
            )
            .expect("exchange");
            let result = Xl330OwnerIo::acquire_serial(
                Path::new("/kinetra-nonexistent-serial"),
                owner,
                device,
                DynamixelId::new(1).expect("id"),
                profile(57_600),
                timeout,
            );
            assert!(
                matches!(result, Err(Xl330SerialError::OwnerConfiguration(error)) if error == expected)
            );
        }
    }

    #[test]
    fn exact_profile_rates_are_preserved_without_rounding() {
        for baud in [
            9_600, 57_600, 115_200, 1_000_000, 2_000_000, 3_000_000, 4_000_000,
        ] {
            assert_eq!(profile(baud).baud_rate(), baud);
        }
    }
    #[test]
    fn kernel_serial_round_trip_is_raw_nonblocking_and_never_flushes() {
        let (peer, name) = pty();
        let mut owner = Xl330SerialTransport::open(path(&name), &profile(57_600)).expect("owner");
        let mut received = [0; 32];
        assert_eq!(
            owner.read(&mut received).expect_err("empty input").kind(),
            io::ErrorKind::WouldBlock
        );
        let bytes = [0, 0xff, 0xfd, 0x11, 0x13, b'\r', b'\n', 0x7f];
        assert_eq!(
            rustix::io::write(&peer, &bytes).expect("peer bytes"),
            bytes.len()
        );
        assert_eq!(
            owner.read(&mut received).expect("one native read"),
            bytes.len()
        );
        assert_eq!(&received[..bytes.len()], &bytes);
        assert_eq!(owner.write(&bytes).expect("one native write"), bytes.len());
        assert_eq!(
            owner.flush().expect_err("no drain").kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            rustix::io::read(&peer, &mut received[..]).expect("peer read"),
            bytes.len()
        );
        assert_eq!(&received[..bytes.len()], &bytes);
        assert_eq!(
            owner.read(&mut received).expect_err("no residual").kind(),
            io::ErrorKind::WouldBlock
        );
    }
    #[test]
    fn exclusive_owner_rejects_second_open_and_drop_releases_custody() {
        let (_peer, name) = pty();
        let owner = Xl330SerialTransport::open(path(&name), &profile(57_600)).expect("first owner");
        let error =
            Xl330SerialTransport::open(path(&name), &profile(115_200)).expect_err("second owner");
        assert!(matches!(
            error,
            Xl330SerialError::Native {
                stage: Xl330SerialStage::Open | Xl330SerialStage::Lock,
                ..
            }
        ));
        assert_eq!(
            rustix::termios::tcgetattr(&owner.fd)
                .expect("retained settings")
                .output_speed(),
            57_600
        );
        drop(owner);
        let _next =
            Xl330SerialTransport::open(path(&name), &profile(115_200)).expect("released owner");
    }
    #[test]
    fn non_terminal_is_rejected_with_original_stage_and_source() {
        let error = Xl330SerialTransport::open(Path::new("/dev/null"), &profile(57_600))
            .expect_err("not serial");
        assert!(matches!(
            error,
            Xl330SerialError::Native {
                stage: Xl330SerialStage::Exclusive,
                ..
            }
        ));
        assert!(error.source().is_some());
    }
    #[test]
    fn failed_startup_readback_releases_exclusivity_and_advisory_lock() {
        let (_peer, name) = pty();
        let rejected = (|| -> Result<Xl330SerialTransport, Xl330SerialError> {
            let resource = Xl330SerialTransport::acquire(path(&name))?;
            // Inject a descriptor whose kernel flags violate startup admission.
            let flags = rustix::fs::fcntl_getfl(&resource.fd).expect("flags");
            rustix::fs::fcntl_setfl(&resource.fd, flags - OFlags::NONBLOCK)
                .expect("fixture mutation");
            resource.configure(57_600)?;
            Ok(resource)
        })();
        assert!(matches!(
            rejected,
            Err(Xl330SerialError::ConfigurationMismatch)
        ));
        let _next = Xl330SerialTransport::open(path(&name), &profile(57_600))
            .expect("failed startup released both ownership guards");
    }
    #[test]
    fn readback_rejects_baud_flow_timer_and_blocking_line_mutations() {
        let (_peer, name) = pty();
        let owner = Xl330SerialTransport::open(path(&name), &profile(57_600)).expect("owner");
        let expected = rustix::termios::tcgetattr(&owner.fd).expect("settings");
        assert!(matches_settings(&expected, &expected, 57_600));
        assert!(!matches_settings(&expected, &expected, 115_200));
        let mut changed = expected.clone();
        changed.input_modes.insert(InputModes::IXOFF);
        assert!(!matches_settings(&changed, &expected, 57_600));
        let mut changed = expected.clone();
        changed.control_modes.insert(ControlModes::CSTOPB);
        assert!(!matches_settings(&changed, &expected, 57_600));
        let mut changed = expected.clone();
        changed.control_modes.insert(ControlModes::CRTSCTS);
        assert!(!matches_settings(&changed, &expected, 57_600));
        let mut changed = expected.clone();
        changed.special_codes[SpecialCodeIndex::VTIME] = 1;
        assert!(!matches_settings(&changed, &expected, 57_600));
        let mut changed = expected.clone();
        changed.special_codes[SpecialCodeIndex::VMIN] = 0;
        assert!(!matches_settings(&changed, &expected, 57_600));
    }
}
