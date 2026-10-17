//! Vendor operational register decoding; no readiness or health inference.
//!
//! Reference: <https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/>.

use super::{DynamixelError, DynamixelStatus};
use std::time::Duration;

/// Reported Torque Enable(64), not permission to energize a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330TorqueState {
    /// Register reports torque disabled; this does not prove physical stopping.
    Off,
    /// Register reports torque enabled; this does not prove available torque.
    On,
}

/// Reported Status Return Level(68) for unicast instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330StatusReturnLevel {
    /// Status responses for PING only.
    PingOnly,
    /// Status responses for PING and READ.
    PingAndRead,
    /// Status responses for all instructions.
    All,
}

/// Reported Registered Instruction(69); this codec never sends `REG_WRITE`/ACTION.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330RegisteredInstruction {
    /// No registered instruction is reported.
    Clear,
    /// A registered instruction is reported; its contents are unknown.
    Pending,
}

/// Validated nonzero watchdog period in manufacturer units of 20 milliseconds.
/// Only a successfully decoded register can construct this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330WatchdogPeriod(u8);

impl Xl330WatchdogPeriod {
    /// Returns the original 1..=127 register value.
    #[must_use]
    pub const fn ticks(self) -> u8 {
        self.0
    }

    /// Returns the configured interval; no actual timing guarantee is inferred.
    #[must_use]
    pub fn duration(self) -> Duration {
        Duration::from_millis(u64::from(self.0) * 20)
    }
}

/// Reported Bus Watchdog(98); reading does not clear or reset a fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330BusWatchdog {
    /// Register value zero: the bus watchdog is disabled.
    Disabled,
    /// A configured period; supervision also depends on torque being enabled.
    Armed(Xl330WatchdogPeriod),
    /// Register value -1 (wire byte 255): watchdog fault, not a long period.
    Tripped,
}

/// Decoded XL330-M288-T operational registers from exactly READ(64, 35).
///
/// This is vendor evidence only. It provides no acquisition time, health,
/// commissioning, readiness, physical outcome or permission to enable torque.
/// Hardware error bits are retained verbatim, including unknown bits. A zero
/// byte does not establish Healthy. A separate joint read is neither atomic
/// with this block nor qualified by it. Successful framing cannot establish
/// device model identity or exclude a delayed response from an earlier read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OperationalStatus {
    torque: Xl330TorqueState,
    status_return: Xl330StatusReturnLevel,
    registered_instruction: Xl330RegisteredInstruction,
    hardware_error: u8,
    watchdog: Xl330BusWatchdog,
}

impl Xl330OperationalStatus {
    /// Returns the reported torque state without changing it.
    #[must_use]
    pub const fn torque(self) -> Xl330TorqueState {
        self.torque
    }

    /// Returns the reported unicast response configuration.
    #[must_use]
    pub const fn status_return(self) -> Xl330StatusReturnLevel {
        self.status_return
    }

    /// Returns whether a registered instruction is reported.
    #[must_use]
    pub const fn registered_instruction(self) -> Xl330RegisteredInstruction {
        self.registered_instruction
    }

    /// Returns every original Hardware Error Status(70) bit without masking.
    #[must_use]
    pub const fn hardware_error_raw(self) -> u8 {
        self.hardware_error
    }

    /// Returns the reported watchdog configuration or fault.
    #[must_use]
    pub const fn watchdog(self) -> Xl330BusWatchdog {
        self.watchdog
    }
}

impl DynamixelStatus {
    /// Decodes operational registers from exactly READ(64, 35).
    ///
    /// The recorded request window prevents reinterpreting a different block.
    /// It does not prove response causality, atomic sampling or model identity.
    /// The exclusive device owner must qualify those facts independently.
    /// Protocol status errors/alerts are rejected before this decoder is called.
    /// No command, automatic fault reset or health publication is performed.
    ///
    /// # Errors
    /// Returns [`DynamixelError::OperationalWindow`] for another request window,
    /// or [`DynamixelError::RegisterValue`] with the original address/value for
    /// undefined torque, status-return, registered-instruction or watchdog values.
    pub fn xl330_operational_status(&self) -> Result<Xl330OperationalStatus, DynamixelError> {
        if (self.address, self.length) != (Some(64), 35) {
            return Err(DynamixelError::OperationalWindow);
        }
        let p = self.parameters();
        let invalid = |address, value| DynamixelError::RegisterValue { address, value };
        let torque = match p[0] {
            0 => Xl330TorqueState::Off,
            1 => Xl330TorqueState::On,
            value => return Err(invalid(64, value)),
        };
        let status_return = match p[4] {
            0 => Xl330StatusReturnLevel::PingOnly,
            1 => Xl330StatusReturnLevel::PingAndRead,
            2 => Xl330StatusReturnLevel::All,
            value => return Err(invalid(68, value)),
        };
        let registered_instruction = match p[5] {
            0 => Xl330RegisteredInstruction::Clear,
            1 => Xl330RegisteredInstruction::Pending,
            value => return Err(invalid(69, value)),
        };
        let watchdog = match p[34] {
            0 => Xl330BusWatchdog::Disabled,
            value @ 1..=127 => Xl330BusWatchdog::Armed(Xl330WatchdogPeriod(value)),
            255 => Xl330BusWatchdog::Tripped,
            value => return Err(invalid(98, value)),
        };
        Ok(Xl330OperationalStatus {
            torque,
            status_return,
            registered_instruction,
            hardware_error: p[6],
            watchdog,
        })
    }
}
