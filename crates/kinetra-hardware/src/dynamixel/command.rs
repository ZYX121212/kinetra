//! Unique-permit, fixed-storage velocity transaction for a qualified native owner.
use super::{DynamixelError, DynamixelId, DynamixelResponseReader, Xl330Profile, crc16};
use kinetra_core::{
    ActionId, ClockKind, DeviceDispatchAck, DeviceId, DispatchableAction, JointAction,
    JointCommandEvidence, PermittedAction, TimeError, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Linear velocity/Stop packet and status transaction; not a serial driver.
/// No raw register writer, torque enable, reconnect or arbitrary goal API exists.
/// The qualified owner must enforce commissioned readiness, feedback safety,
/// sole bus custody, liveness and reserved Stop capacity before construction.
/// Caller must sample immediately before each kernel write, use each offered
/// slice once, and report its actual transferred count or abort on native error.
/// This cannot prevent copying/reusing a slice or certify syscall timing. No
/// I/O occurs here, and no physical port is opened by constructing this codec.
/// A failed/ambiguous write closes permanently; its known prefix is retained.
/// A status ACK proves register acceptance only, never measured stopping.
#[derive(Debug)]
pub struct Xl330WriteTransaction {
    device: DeviceId,
    profile: Xl330Profile,
    command: JointCommandEvidence,
    action_id: ActionId,
    permitted: Option<PermittedAction<JointAction>>,
    dispatched: Option<DispatchableAction<JointAction>>,
    packet: [u8; 16],
    raw_velocity: i32,
    written: usize,
    offered: bool,
    dispatch_before: Timestamp,
    ack_timeout: Duration,
    ack_before: Option<Timestamp>,
    last_at: Timestamp,
    response: DynamixelResponseReader,
    closed: bool,
    fault: Option<Xl330WriteError>,
}
impl Xl330WriteTransaction {
    /// Prepares one unique permitted action for a commissioned device/bus mapping.
    /// Does not consume physical-dispatch authorization or expose bytes yet.
    /// Signed speed rounds toward zero without increasing approved magnitude;
    /// exact Stop encodes Goal Velocity zero, not Profile Velocity or torque-off.
    /// # Errors
    /// Rejects wrong scope, non-monotonic clock, invalid cutoff, zero ACK timeout,
    /// out-of-envelope speed or a nonzero speed below one vendor quantum.
    pub fn new(
        device: DeviceId,
        id: DynamixelId,
        profile: Xl330Profile,
        permitted: PermittedAction<JointAction>,
        dispatch_before: Timestamp,
        ack_timeout: Duration,
    ) -> Result<Self, Xl330WriteError> {
        if permitted.scope().device_id() != device {
            return Err(Xl330WriteError::Identity);
        }
        let used_at = permitted.used_at();
        if used_at.domain().kind() != ClockKind::Monotonic || ack_timeout.is_zero() {
            return Err(Xl330WriteError::Limits);
        }
        let command =
            JointCommandEvidence::new(*permitted.action(), permitted.evidence(), dispatch_before)
                .map_err(Xl330WriteError::Command)?;
        let raw_velocity = encode_speed(*permitted.action(), profile)?;
        let mut packet = [
            0xff,
            0xff,
            0xfd,
            0,
            id.get(),
            9,
            0,
            3,
            104,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        packet[10..14].copy_from_slice(&raw_velocity.to_le_bytes());
        // With signed magnitude <= 2047, instruction/address/value cannot contain
        // FF FF FD. CRC is outside the stuffed body; no stuffing is required.
        let crc = crc16(&packet[..14]);
        packet[14..].copy_from_slice(&crc.to_le_bytes());
        Ok(Self {
            device,
            profile,
            command,
            action_id: permitted.action_id(),
            permitted: Some(permitted),
            dispatched: None,
            packet,
            raw_velocity,
            written: 0,
            offered: false,
            dispatch_before,
            ack_timeout,
            ack_before: None,
            last_at: used_at,
            response: DynamixelResponseReader::expected(id, 0, None),
            closed: false,
            fault: None,
        })
    }
    /// Returns the exact action identity for diagnostic/completion routing.
    #[must_use]
    pub const fn action_id(&self) -> ActionId {
        self.action_id
    }
    /// Returns the actual signed native velocity value encoded in the packet.
    /// This records quantization; it is not a separate actuator authorization.
    #[must_use]
    pub const fn raw_velocity(&self) -> i32 {
        self.raw_velocity
    }
    /// Returns the prefix the owner actually reported as transferred.
    /// Native errors may have transferred additional unreported bytes.
    #[must_use]
    pub const fn bytes_written(&self) -> usize {
        self.written
    }
    /// Returns the immutable first fault, if any.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330WriteError> {
        self.fault
    }
    /// Returns the last verified clock anchor, never an inferred native fault time.
    #[must_use]
    pub const fn last_verified_at(&self) -> Timestamp {
        self.last_at
    }
    fn close(&mut self, error: Xl330WriteError) -> Xl330WriteError {
        let first = *self.fault.get_or_insert(error);
        self.closed = true;
        self.offered = false;
        first
    }
    fn sample(&mut self, at: Timestamp) -> Result<(), Xl330WriteError> {
        if let Some(error) = self.fault {
            return Err(error);
        }
        if self.closed {
            return Err(Xl330WriteError::Closed);
        }
        if let Err(error) = at.checked_duration_since(self.last_at) {
            return Err(self.close(Xl330WriteError::Clock(error)));
        }
        self.last_at = at;
        Ok(())
    }
    fn live_write(&mut self, at: Timestamp) -> Result<(), Xl330WriteError> {
        if self.ack_before.is_some_and(|deadline| {
            !deadline
                .checked_duration_since(at)
                .is_ok_and(|left| !left.is_zero())
        }) {
            return Err(self.close(Xl330WriteError::AckTimeout));
        }
        if !self
            .dispatch_before
            .checked_duration_since(at)
            .is_ok_and(|left| !left.is_zero())
        {
            return Err(self.close(Xl330WriteError::Expired));
        }
        Ok(())
    }
    /// Offers exactly the remaining prefix once for the next immediate kernel write.
    /// The first offer consumes the unique dispatch token at this handoff sample;
    /// ACK timeout is anchored here and never extended by fragments/progress.
    /// # Errors
    /// Rejects expiry, duplicate outstanding offers, completed writes and bad time.
    pub fn write_bytes(&mut self, at: Timestamp) -> Result<&[u8], Xl330WriteError> {
        self.sample(at)?;
        self.live_write(at)?;
        if self.offered || self.written == self.packet.len() {
            return Err(self.close(Xl330WriteError::Sequence));
        }
        if let Some(permitted) = self.permitted.take() {
            let ack_before = at
                .checked_add(self.ack_timeout)
                .map_err(|error| self.close(Xl330WriteError::Clock(error)))?;
            let token = permitted
                .authorize_dispatch(at)
                .map_err(|error| self.close(Xl330WriteError::Permit(error)))?;
            self.ack_before = Some(ack_before);
            self.dispatched = Some(token);
        }
        self.offered = true;
        Ok(&self.packet[self.written..])
    }
    /// Records actual positive kernel-write progress and its post-return sample.
    /// Progress is retained even if this sample is late/foreign/regressed: those
    /// failures cannot undo bytes that may already have reached the device.
    /// Zero progress/native errors must close; there is no automatic retry.
    /// # Errors
    /// Rejects no offer, invalid count, expiry or incoherent clock, preserving the
    /// known transferred prefix without ever manufacturing an ACK.
    pub fn record_write(
        &mut self,
        count: usize,
        observed_at: Timestamp,
    ) -> Result<(), Xl330WriteError> {
        if let Some(error) = self.fault {
            return Err(error);
        }
        if self.closed {
            return Err(Xl330WriteError::Closed);
        }
        self.retain_progress(count)?;
        self.sample(observed_at)?;
        self.live_write(observed_at)
    }
    // Native pump retains known progress before attempting a fallible clock read.
    fn retain_progress(&mut self, count: usize) -> Result<(), Xl330WriteError> {
        if !self.offered || count == 0 || count > self.packet.len() - self.written {
            return Err(self.close(Xl330WriteError::Sequence));
        }
        self.written += count;
        self.offered = false;
        Ok(())
    }
    /// Validates one bounded status stream after all 16 bytes were transferred.
    /// Returns one causal ACK only for an empty, successful status payload.
    /// The owner must qualify response causality: vendor status has no sequence
    /// echo, so matching ID/length/CRC cannot disambiguate stale write responses.
    /// # Errors
    /// Rejects premature responses, expired ACK window, malformed/error status
    /// or clock faults. A closed transaction cannot resume or acknowledge again.
    pub fn push_status(
        &mut self,
        fragment: &[u8],
        received_at: Timestamp,
    ) -> Result<Option<DeviceDispatchAck>, Xl330WriteError> {
        self.sample(received_at)?;
        if self.written != self.packet.len() || self.offered {
            return Err(self.close(Xl330WriteError::Sequence));
        }
        let deadline = self.ack_before.ok_or(Xl330WriteError::Sequence)?;
        if !deadline
            .checked_duration_since(received_at)
            .is_ok_and(|left| !left.is_zero())
        {
            return Err(self.close(Xl330WriteError::AckTimeout));
        }
        if self
            .response
            .push(fragment)
            .map_err(|error| self.close(Xl330WriteError::Protocol(error)))?
            .is_none()
        {
            return Ok(None);
        }
        let token = self.dispatched.as_ref().ok_or(Xl330WriteError::Sequence)?;
        let ack = DeviceDispatchAck::new(
            self.device,
            token.subject().execution_id(),
            token.subject().intent_id(),
            self.action_id,
            token.dispatched_at(),
            received_at,
        )
        .map_err(|error| self.close(Xl330WriteError::Acknowledgement(error)))?;
        self.closed = true;
        self.dispatched = None;
        Ok(Some(ack))
    }
    /// Closes after native I/O/custody failure without retry or assumed rollback.
    /// Returns the original fault when already rejected by this transaction.
    pub fn abort(&mut self) -> Xl330WriteError {
        if self.closed && self.fault.is_none() {
            return Xl330WriteError::Closed;
        }
        self.close(Xl330WriteError::Transport)
    }
}
fn encode_speed(action: JointAction, profile: Xl330Profile) -> Result<i32, Xl330WriteError> {
    let velocity = match action {
        JointAction::Stop => return Ok(0),
        JointAction::Velocity(value) => value.radians_per_second(),
    };
    if velocity.abs() > profile.physical().maximum_speed().radians_per_second() {
        return Err(Xl330WriteError::Limits);
    }
    let unit = 0.229 * std::f64::consts::TAU / 60.0;
    if velocity.abs() > f64::from(profile.speed_units()) * unit {
        return Err(Xl330WriteError::Limits);
    }
    // At most eleven comparisons, no float-to-integer cast or saturation.
    let (mut low, mut high) = (0, profile.speed_units());
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if f64::from(mid) * unit <= velocity.abs() {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    if low == 0 && velocity != 0.0 {
        return Err(Xl330WriteError::Quantization);
    }
    let raw = i32::try_from(low).map_err(|_| Xl330WriteError::Limits)?;
    Ok(if velocity < 0.0 { -raw } else { raw })
}
/// Fail-closed write transaction diagnostic; partial effects remain uncertain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330WriteError {
    /// Token scope differs from the commissioned device mapping.
    Identity,
    /// Invalid independent ceilings, clock kind or timeout.
    Limits,
    /// A nonzero approved speed cannot be represented without increasing it.
    Quantization,
    /// Invalid retained command/deadline binding.
    Command(kinetra_core::JointCommandEvidenceError),
    /// Actual first handoff cannot consume the unique permit token.
    Permit(kinetra_core::PermitDispatchError),
    /// A local sample is foreign, regressed or overflows the timeout anchor.
    Clock(TimeError),
    /// Dispatch/write progress reached the exclusive retained write cutoff.
    Expired,
    /// Missing/duplicate offer, invalid progress count or premature status.
    Sequence,
    /// ACK did not arrive before its first-handoff-anchored cutoff.
    AckTimeout,
    /// Malformed, unexpected or device-error status.
    Protocol(DynamixelError),
    /// Native I/O/custody failure may have partially reached hardware.
    Transport,
    /// Completed transaction cannot acknowledge or write again.
    Closed,
    /// Causal ACK could not be constructed.
    Acknowledgement(kinetra_core::DeviceDispatchAckError),
}
impl fmt::Display for Xl330WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "XL330 write transaction: {self:?}")
    }
}
impl Error for Xl330WriteError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Command(e) => Some(e),
            Self::Permit(e) => Some(e),
            Self::Clock(e) => Some(e),
            Self::Protocol(e) => Some(e),
            Self::Acknowledgement(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
pub(super) mod tests;

mod io;
pub use io::{Xl330IoError, Xl330IoFault, Xl330WriteIo};

mod owner;
pub use owner::{
    Xl330CadenceError, Xl330FeedbackBindingError, Xl330FeedbackCadence, Xl330OperationalEvidence,
    Xl330OwnerError, Xl330OwnerFault, Xl330OwnerIo, Xl330OwnerPreflightCause,
    Xl330OwnerPreflightError, Xl330OwnerPreflightEvidence, Xl330OwnerPreflightFault,
    Xl330OwnerPreflightStepEvidence, Xl330OwnerProgress, Xl330OwnerReadFault,
};

#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
pub use owner::{
    Xl330SerialStartup, Xl330SerialStartupConfig, Xl330SerialStartupError,
    Xl330SerialStartupHandoff,
};
