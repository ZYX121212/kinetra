//! Device-owner guards for hardware adapters behind Kinetra's trusted HAL.
//!
//! The optional `xl330-serial` feature supplies a sole nonblocking serial
//! resource on Linux/macOS. Neither opening a resource nor the owner guards
//! certify a bus deadline, physical stopping behavior, or a hardware watchdog.

mod dynamixel;
mod gripper;
mod joint;

#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
pub use dynamixel::{
    Xl330SerialError, Xl330SerialStage, Xl330SerialStartup, Xl330SerialStartupConfig,
    Xl330SerialStartupError, Xl330SerialStartupHandoff, Xl330SerialTransport,
};

pub use dynamixel::{
    DynamixelError, DynamixelId, DynamixelReadRequest, DynamixelResponseReader, DynamixelStatus,
    Xl330BusWatchdog, Xl330CadenceError, Xl330FeedbackBindingError, Xl330FeedbackCadence,
    Xl330IoError, Xl330IoFault, Xl330JointFeedback, Xl330OperationalEvidence,
    Xl330OperationalStatus, Xl330OwnerError, Xl330OwnerFault, Xl330OwnerIo,
    Xl330OwnerPreflightCause, Xl330OwnerPreflightError, Xl330OwnerPreflightEvidence,
    Xl330OwnerPreflightFault, Xl330OwnerPreflightStepEvidence, Xl330OwnerProgress,
    Xl330OwnerReadFault, Xl330Preflight, Xl330PreflightError, Xl330PreflightEvidence,
    Xl330PreflightStep, Xl330Profile, Xl330ReadError, Xl330ReadEvidence, Xl330ReadFault,
    Xl330ReadIo, Xl330RegisteredInstruction, Xl330StatusReturnLevel, Xl330TorqueState,
    Xl330WatchdogPeriod, Xl330WriteError, Xl330WriteIo, Xl330WriteTransaction,
};

pub use gripper::{GripperHardware, GripperHardwareError, GripperHardwareLimits};

pub use joint::{
    JointCachedFeedback, JointControlExchange, JointEndpointError, JointExchangeDevice,
    JointExchangeError, JointFeedbackError, JointHardware, JointHardwareError, JointHardwareFault,
    JointHardwareFaultCause, JointHardwareLimits, JointIoAdmission, JointIoExchange,
    JointMailboxError, JointOwnerHandoff, JointOwnerIo, JointOwnerMailbox, JointOwnerRequest,
    JointOwnerSessionFault, joint_owner_exchange,
};
