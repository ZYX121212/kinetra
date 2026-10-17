//! Bounded DYNAMIXEL Protocol 2.0 read requests and status framing.
//!
//! Manufacturer reference: <https://emanual.robotis.com/docs/en/dxl/protocol2/>.
//! This is a codec, not a serial owner or actuator driver. Reads can feed a
//! device's bus watchdog; even read-only traffic belongs to the exclusive owner.

mod command;
#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
mod serial;
pub use command::{
    Xl330CadenceError, Xl330FeedbackBindingError, Xl330FeedbackCadence, Xl330IoError, Xl330IoFault,
    Xl330OperationalEvidence, Xl330OwnerError, Xl330OwnerFault, Xl330OwnerIo,
    Xl330OwnerPreflightCause, Xl330OwnerPreflightError, Xl330OwnerPreflightEvidence,
    Xl330OwnerPreflightFault, Xl330OwnerPreflightStepEvidence, Xl330OwnerProgress,
    Xl330OwnerReadFault, Xl330WriteError, Xl330WriteIo, Xl330WriteTransaction,
};
#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
pub use serial::{Xl330SerialError, Xl330SerialStage, Xl330SerialTransport};
mod operational;
mod profile;
pub use operational::{
    Xl330BusWatchdog, Xl330OperationalStatus, Xl330RegisteredInstruction, Xl330StatusReturnLevel,
    Xl330TorqueState, Xl330WatchdogPeriod,
};
pub use profile::{
    Xl330Preflight, Xl330PreflightError, Xl330PreflightEvidence, Xl330PreflightStep, Xl330Profile,
};

use std::{error::Error, fmt};

const HEADER: [u8; 4] = [0xff, 0xff, 0xfd, 0];
const MAX_PARAMETERS: usize = 64;
const MAX_FRAME: usize = 128;

/// A unicast bus address; broadcast and reserved addresses are forbidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamixelId(u8);

impl DynamixelId {
    /// Validates an address in the manufacturer's unicast range, 0 through 252.
    ///
    /// # Errors
    /// Returns [`DynamixelError::InvalidId`] for a reserved or broadcast value.
    pub fn new(id: u8) -> Result<Self, DynamixelError> {
        if id > 252 {
            return Err(DynamixelError::InvalidId);
        }
        Ok(Self(id))
    }

    /// Returns the wire address.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Encoded ping or bounded register-read request, never a write instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamixelReadRequest {
    id: DynamixelId,
    bytes: [u8; 14],
    length: usize,
    response_parameters: usize,
    address: Option<u16>,
}

impl DynamixelReadRequest {
    /// Creates a unicast ping requesting model number and firmware version.
    #[must_use]
    pub fn ping(id: DynamixelId) -> Self {
        let mut request = Self {
            id,
            bytes: [0; 14],
            length: 10,
            response_parameters: 3,
            address: None,
        };
        request.bytes[..4].copy_from_slice(&HEADER);
        request.bytes[4] = id.get();
        request.bytes[5] = 3;
        request.bytes[7] = 1;
        request.seal();
        request
    }

    /// Creates a read of 1 through 64 registers' bytes without address overflow.
    ///
    /// # Errors
    /// Returns [`DynamixelError::ReadRange`] for zero/oversized reads or overflow.
    pub fn registers(
        id: DynamixelId,
        address: u16,
        byte_count: u16,
    ) -> Result<Self, DynamixelError> {
        if byte_count == 0
            || usize::from(byte_count) > MAX_PARAMETERS
            || address.checked_add(byte_count - 1).is_none()
        {
            return Err(DynamixelError::ReadRange);
        }
        let mut request = Self {
            id,
            bytes: [0; 14],
            length: 14,
            response_parameters: usize::from(byte_count),
            address: Some(address),
        };
        request.bytes[..4].copy_from_slice(&HEADER);
        request.bytes[4] = id.get();
        request.bytes[5] = 7;
        request.bytes[7] = 2;
        request.bytes[8..10].copy_from_slice(&address.to_le_bytes());
        request.bytes[10..12].copy_from_slice(&byte_count.to_le_bytes());
        // With byte_count <= 64, instruction/address/count cannot contain
        // FF FF FD, so these two read-only request forms need no stuffing.
        request.seal();
        Ok(request)
    }

    fn seal(&mut self) {
        let end = self.length - 2;
        let crc = crc16(&self.bytes[..end]);
        self.bytes[end..self.length].copy_from_slice(&crc.to_le_bytes());
    }

    /// Borrows the exact vendor packet, including its CRC.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// Starts a fresh, single-response accumulator bound to this ID and length.
    ///
    /// The vendor status packet has no request sequence or echoed read address.
    /// This binding cannot identify a delayed response to an earlier same-size
    /// request. A future serial owner must enforce one outstanding transaction
    /// and explicitly qualify stale-response handling across timeouts/reconnects.
    #[must_use]
    pub fn response(self) -> DynamixelResponseReader {
        DynamixelResponseReader::expected(self.id, self.response_parameters, self.address)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReaderState {
    Receiving,
    Closed,
}

#[derive(Debug, Clone, Copy)]
struct ResponseExpectation {
    id: DynamixelId,
    parameters: usize,
    address: Option<u16>,
}

/// Single-response parser with fixed storage and fail-closed framing.
///
/// Each call copies at most 128 bytes and final validation scans at most that
/// many bytes. No allocation, retry, resynchronization loop or I/O occurs.
/// A complete or failed transaction cannot accept more data. Empty/incomplete
/// input is not a timeout; the serial owner must enforce its own deadline.
#[derive(Debug)]
pub struct DynamixelResponseReader {
    request: ResponseExpectation,
    bytes: [u8; MAX_FRAME],
    received: usize,
    state: ReaderState,
}

impl DynamixelResponseReader {
    fn expected(id: DynamixelId, parameters: usize, address: Option<u16>) -> Self {
        Self {
            request: ResponseExpectation {
                id,
                parameters,
                address,
            },
            bytes: [0; MAX_FRAME],
            received: 0,
            state: ReaderState::Receiving,
        }
    }
    /// Appends a bounded fragment and validates one complete status response.
    ///
    /// # Errors
    /// Returns a typed error for malformed/oversized frames, wrong identity,
    /// device error, CRC/stuffing faults, unexpected response size or any bytes
    /// after a complete frame. All errors close this transaction permanently.
    pub fn push(&mut self, fragment: &[u8]) -> Result<Option<DynamixelStatus>, DynamixelError> {
        if self.state == ReaderState::Closed {
            return Err(DynamixelError::TransactionClosed);
        }
        let result = self.append(fragment);
        if !matches!(result, Ok(None)) {
            self.state = ReaderState::Closed;
        }
        result
    }

    fn append(&mut self, fragment: &[u8]) -> Result<Option<DynamixelStatus>, DynamixelError> {
        if fragment.len() > MAX_FRAME - self.received {
            return Err(DynamixelError::FrameTooLarge);
        }
        self.bytes[self.received..self.received + fragment.len()].copy_from_slice(fragment);
        self.received += fragment.len();
        let prefix = self.received.min(HEADER.len());
        if self.bytes[..prefix] != HEADER[..prefix] {
            return Err(DynamixelError::Header);
        }
        if self.received < 7 {
            return Ok(None);
        }
        if self.bytes[4] != self.request.id.get() {
            return Err(DynamixelError::UnexpectedId);
        }
        let total = 7 + usize::from(u16::from_le_bytes([self.bytes[5], self.bytes[6]]));
        if total < 11 {
            return Err(DynamixelError::Length);
        }
        if total > MAX_FRAME {
            return Err(DynamixelError::FrameTooLarge);
        }
        if self.received > total {
            return Err(DynamixelError::TrailingBytes);
        }
        if self.received < total {
            return Ok(None);
        }
        decode(&self.bytes[..total], self.request).map(Some)
    }
}

/// Validated successful status payload, with stuffing removed.
///
/// These bytes retain vendor units. They are not a Kinetra state observation,
/// proof of freshness, force measurement or physical execution receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamixelStatus {
    id: DynamixelId,
    parameters: [u8; MAX_PARAMETERS],
    length: usize,
    address: Option<u16>,
}

impl DynamixelStatus {
    /// Returns the responding device address.
    #[must_use]
    pub const fn id(&self) -> DynamixelId {
        self.id
    }
    /// Borrows only the validated parameter bytes.
    #[must_use]
    pub fn parameters(&self) -> &[u8] {
        &self.parameters[..self.length]
    }
    /// Decodes XL330-M288-T signed feedback from an exact supported read window.
    /// Supports registers 126..136 or the commissioning probe's 120..147 block.
    /// The recorded request address prevents another equal-sized read from being
    /// reinterpreted. It does not prove model identity, acquisition time or that
    /// a response belongs to the active transaction; the exclusive owner must
    /// independently qualify those facts and close a session after timeout.
    /// # Errors
    /// Rejects any other request window, including untyped same-length payloads.
    pub fn xl330_feedback(&self) -> Result<Xl330JointFeedback, DynamixelError> {
        let offset = match (self.address, self.length) {
            (Some(126), 10) => 0,
            (Some(120), 27) => 6,
            _ => return Err(DynamixelError::FeedbackWindow),
        };
        let p = &self.parameters[offset..offset + 10];
        Ok(Xl330JointFeedback {
            current: i16::from_le_bytes([p[0], p[1]]),
            velocity: i32::from_le_bytes([p[2], p[3], p[4], p[5]]),
            position: i32::from_le_bytes([p[6], p[7], p[8], p[9]]),
        })
    }
}

/// Signed XL330-M288-T encoder, velocity and electrical-current feedback.
/// Manufacturer units: 4096 pulses/revolution, 0.229 rpm, and 1 mA.
/// This is a unit adapter, not commissioning or physical outcome verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330JointFeedback {
    position: i32,
    velocity: i32,
    current: i16,
}
impl Xl330JointFeedback {
    /// Returns signed continuous encoder pulses without implicit turn wrapping.
    #[must_use]
    pub const fn position_ticks(self) -> i32 {
        self.position
    }
    /// Returns signed velocity in manufacturer units of 0.229 rpm.
    #[must_use]
    pub const fn velocity_raw(self) -> i32 {
        self.velocity
    }
    /// Returns signed measured electrical current in milliamperes, never torque.
    #[must_use]
    pub const fn current_milliamperes(self) -> i16 {
        self.current
    }
    /// Converts signed units into the vendor-independent joint observation.
    /// `acquired_at` must be the owner's qualified acquisition sample, never an
    /// offline decode/read time. This method preserves it unchanged and cannot
    /// establish freshness, identity, snapshot atomicity or encoder lineage.
    /// The commissioned domain must use this encoder frame, including its
    /// homing offset/direction. No implicit zeroing, reversal or unwrap occurs.
    /// Mode/torque/reboot discontinuities require a new source incarnation.
    /// # Errors
    /// Returns the typed quantity error if a converted value is not finite.
    pub fn observation(
        self,
        device: kinetra_core::DeviceId,
        acquired_at: kinetra_core::Timestamp,
    ) -> Result<kinetra_core::JointObservation, kinetra_core::JointValueError> {
        use kinetra_core::{JointAngle, JointCurrent, JointObservation, JointVelocity};
        let position = JointAngle::new(f64::from(self.position) * std::f64::consts::TAU / 4096.0)?;
        let velocity =
            JointVelocity::new(f64::from(self.velocity) * 0.229 * std::f64::consts::TAU / 60.0)?;
        let current = JointCurrent::new(f64::from(self.current) / 1000.0)?;
        Ok(JointObservation::new(
            device,
            acquired_at,
            position,
            velocity,
            current,
        ))
    }
}

fn decode(frame: &[u8], request: ResponseExpectation) -> Result<DynamixelStatus, DynamixelError> {
    let end = frame.len() - 2;
    let received_crc = u16::from_le_bytes([frame[end], frame[end + 1]]);
    if crc16(&frame[..end]) != received_crc {
        return Err(DynamixelError::Crc);
    }
    let mut body = [0_u8; MAX_PARAMETERS + 2];
    let mut count = 0;
    let mut cursor = 7;
    while cursor < end {
        if count == body.len() {
            return Err(DynamixelError::ResponseLength);
        }
        body[count] = frame[cursor];
        count += 1;
        cursor += 1;
        if count >= 3 && body[count - 3..count] == [0xff, 0xff, 0xfd] {
            if cursor == end || frame[cursor] != 0xfd {
                return Err(DynamixelError::Stuffing);
            }
            cursor += 1;
        }
    }
    if count < 2 || body[0] != 0x55 {
        return Err(DynamixelError::Instruction);
    }
    if body[1] != 0 {
        return Err(DynamixelError::DeviceStatus(body[1]));
    }
    if count - 2 != request.parameters {
        return Err(DynamixelError::ResponseLength);
    }
    let mut status = DynamixelStatus {
        id: request.id,
        parameters: [0; MAX_PARAMETERS],
        length: count - 2,
        address: request.address,
    };
    status.parameters[..status.length].copy_from_slice(&body[2..count]);
    Ok(status)
}

fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0_u16;
    for byte in bytes {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x8005
            };
        }
    }
    crc
}

/// Read-only protocol boundary rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamixelError {
    /// Reserved/broadcast addresses cannot identify one commissioned device.
    InvalidId,
    /// Read count is outside 1..=64 or its address range overflows.
    ReadRange,
    /// Invalid fixed header or reserved header byte.
    Header,
    /// Response address differs from the expected device.
    UnexpectedId,
    /// Declared status length is too short.
    Length,
    /// Received or declared frame exceeds fixed storage.
    FrameTooLarge,
    /// Additional data follows the declared single response.
    TrailingBytes,
    /// A failed or completed response cannot be resumed.
    TransactionClosed,
    /// Wire CRC does not match the stuffed frame.
    Crc,
    /// Required vendor byte stuffing was missing.
    Stuffing,
    /// Received instruction is not a status packet.
    Instruction,
    /// The actuator reported an error or hardware-alert bit; raw bits retained.
    DeviceStatus(u8),
    /// Unstuffed response data length differs from the exact request.
    ResponseLength,
    /// Read window does not contain one supported XL330 feedback block.
    FeedbackWindow,
    /// Read window is not the exact XL330 operational block at address 64, length 35.
    OperationalWindow,
    /// A discrete XL330 register contained an undefined value; original evidence retained.
    RegisterValue {
        /// Address of the rejected register.
        address: u16,
        /// Original unmodified register byte.
        value: u8,
    },
}
impl fmt::Display for DynamixelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DYNAMIXEL read response rejected: {self:?}")
    }
}
impl Error for DynamixelError {}

#[cfg(test)]
mod tests;

mod read_io;
pub use read_io::{Xl330ReadError, Xl330ReadEvidence, Xl330ReadFault, Xl330ReadIo};

#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
pub use command::{
    Xl330SerialStartup, Xl330SerialStartupConfig, Xl330SerialStartupError,
    Xl330SerialStartupHandoff,
};
