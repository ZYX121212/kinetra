//! Bounded native owner progression and exact completion retention.
use super::{DynamixelId, Xl330Profile, Xl330WriteError, Xl330WriteIo, Xl330WriteTransaction};
use crate::{
    JointEndpointError, JointExchangeError, JointIoAdmission, JointIoExchange, Xl330IoError,
    Xl330IoFault, Xl330ReadError, Xl330ReadEvidence, Xl330ReadFault, Xl330ReadIo,
};
use kinetra_core::{
    ActionId, DeviceId, JointCommandEvidence, JointDeviceCompletion, JointDeviceFailure, TimeError,
    Timestamp,
};
use std::{
    error::Error,
    fmt,
    io::{Read, Write},
    time::Duration,
};

/// Immutable native first fault; anchor is not an invented fault occurrence time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OwnerFault {
    /// Complete original causal request evidence.
    pub command: JointCommandEvidence,
    /// First native/preparation cause, never cleared after publication.
    pub cause: Xl330IoFault,
    /// Actual reported write prefix; unreported effects may remain uncertain.
    pub bytes_written: usize,
    /// Actual authorized first byte-offer sample, separate from fault dating.
    /// None means no handoff was authorized for this command. Some does not prove
    /// a transferred byte, register acceptance or physical outcome; native errors
    /// can have unreported effects even with zero known prefix.
    pub handoff_at: Option<Timestamp>,
    /// Last qualified local anchor known to the native executor.
    pub last_verified_at: Timestamp,
}
/// Fixed native-owner progress, not a physical outcome receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330OwnerProgress {
    /// Startup readback is progressing; no actuator WRITE or readiness claim.
    CheckingProfile {
        /// Original inspection event.
        event_id: kinetra_core::EventId,
        /// Current bounded check step.
        step: crate::Xl330PreflightStep,
        /// Reported prefix of this step's READ/PING.
        request_bytes_written: usize,
    },
    /// Original readback is retained; no State/Healthy/torque promotion occurred.
    ProfileReadbackPending {
        /// Original causal inspection event.
        event_id: kinetra_core::EventId,
        /// Original final readback reception sample, never readiness time.
        completed_at: Timestamp,
    },
    /// No request was available; no native I/O occurred.
    Idle,
    /// Raw feedback transaction is active under its original finite response window.
    ReadingFeedback {
        /// Exact causal read identity.
        event_id: kinetra_core::EventId,
        /// Actual reported READ request prefix, never an actuator command prefix.
        request_bytes_written: usize,
    },
    /// A bounded operational-register transaction is active; no health inference.
    ReadingOperational {
        /// Original causal read identity.
        event_id: kinetra_core::EventId,
        /// Actual reported READ prefix, never an actuator command prefix.
        request_bytes_written: usize,
    },
    /// Queued command work overtook a reserved joint read before any READ byte offer.
    FeedbackDeferred {
        /// Original causal identity of the unsent reservation.
        event_id: kinetra_core::EventId,
        /// Actual locally serialized deferral sample, never acquisition time.
        deferred_at: Timestamp,
    },
    /// Queued work overtook an operational read before any READ byte offer.
    OperationalDeferred {
        /// Original causal identity of the unsent operational reservation.
        event_id: kinetra_core::EventId,
        /// Actual locally serialized deferral sample, never acquisition time.
        deferred_at: Timestamp,
    },
    /// Current request remains under its original finite native windows.
    Executing {
        /// Exact active action identity.
        action_id: ActionId,
        /// Actual reported prefix.
        bytes_written: usize,
    },
    /// Accepted work cannot execute on the isolated bus; dating needs a real sample.
    FailureAwaitingClock {
        /// Exact accepted action awaiting its timestamped failure result.
        action_id: ActionId,
    },
    /// Exact result is retained until a later bounded publication attempt.
    CompletionPending(JointDeviceCompletion),
    /// Exact result was stored once in the control completion lane.
    CompletionPublished(JointDeviceCompletion),
    /// One raw feedback record remains retained; this is not a state/readiness claim.
    FeedbackPending(Xl330ReadEvidence),
    /// Retained operational evidence; this is not a state/readiness claim.
    OperationalPending(Xl330OperationalEvidence),
    /// Native isolation and all previously accepted custody have settled.
    Closed,
}
/// Original owner progression failure; retained evidence remains inspectable.
#[derive(Debug)]
pub enum Xl330OwnerError {
    /// Original startup readback/native/custody failure.
    Preflight(Xl330OwnerPreflightError),
    /// Original feedback release-grid rejection; no release sent native bytes.
    Cadence(Xl330CadenceError),
    /// State could not be bound to the exact retained native read record.
    FeedbackBinding(Xl330FeedbackBindingError),
    /// Another transaction, retained read evidence, or queued work prevents a read.
    Busy,
    /// Original background-read progression or decoding failure.
    Read(Xl330ReadError),
    /// Original state publication rejection; no freshness is manufactured.
    FeedbackPublication(JointEndpointError),
    /// Nonwaiting exchange/clock rejection; pending results remain retained.
    Exchange(JointExchangeError),
    /// Preparation failed for an already accepted request, without a new write.
    Preparation(Xl330WriteError),
    /// Original native failure, possibly after reported positive progress.
    Native(Xl330IoError<JointExchangeError>),
}
impl fmt::Display for Xl330OwnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Preflight(e) => e.fmt(f),
            Self::Cadence(e) => e.fmt(f),
            Self::FeedbackBinding(e) => e.fmt(f),
            Self::Busy => f.write_str("XL330 owner cannot begin a background read now"),
            Self::Read(e) => e.fmt(f),
            Self::FeedbackPublication(e) => e.fmt(f),
            Self::Exchange(e) => e.fmt(f),
            Self::Preparation(e) => e.fmt(f),
            Self::Native(e) => e.fmt(f),
        }
    }
}
impl Error for Xl330OwnerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Preflight(e) => Some(e),
            Self::Cadence(e) => Some(e),
            Self::FeedbackBinding(e) => Some(e),
            Self::Busy => None,
            Self::Read(e) => Some(e),
            Self::FeedbackPublication(e) => Some(e),
            Self::Exchange(e) => Some(e),
            Self::Preparation(e) => Some(e),
            Self::Native(e) => Some(e),
        }
    }
}
/// Sole native command owner with one fixed pending result and no handle escape.
/// Run on the independently qualified dedicated I/O owner, never on control or
/// an async executor. Generic Read/Write must already be nonblocking and held
/// exclusively by the actuator process. No thread/port is opened here.
///
/// One poll performs at most one native operation or one completion publication.
/// Results cannot be overwritten by new work. Contention makes no internal retry;
/// a later explicit poll may attempt publication of the same retained evidence.
/// Native fault closes admission immediately, performs no further bus activity,
/// and settles accepted work with actual later local samples. Clock failure never
/// invents a detection timestamp; physical uncertainty remains explicit until a
/// trustworthy sample exists. No reset, reconnect, torque enable or implicit Stop.
/// Feedback acquisition, commissioning, scheduling cadence and independent
/// watchdog/physical safety remain separate requirements.
pub struct Xl330OwnerIo<T> {
    startup: preflight::StartupBoundary,
    preflight: Option<preflight::PreflightIo<T>>,
    preflight_record: Option<Xl330OwnerPreflightEvidence>,
    preflight_fault: Option<Xl330OwnerPreflightFault>,
    transport: Option<T>,
    pump: Option<Xl330WriteIo<T>>,
    owner: JointIoExchange,
    device: DeviceId,
    id: DynamixelId,
    profile: Xl330Profile,
    ack_timeout: Duration,
    active: bool,
    pending: Option<JointDeviceCompletion>,
    undated: Option<(ActionId, JointDeviceFailure)>,
    fault: Option<Xl330OwnerFault>,
    closed: bool,
    read: Option<Xl330ReadIo<T>>,
    read_kind: feedback::ReadKind,
    feedback: Option<Xl330ReadEvidence>,
    operational: Option<Xl330OperationalEvidence>,
    read_fault: Option<Xl330OwnerReadFault>,
    quiet_before_write: bool,
}
#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
impl Xl330OwnerIo<crate::Xl330SerialTransport> {
    /// Exclusively opens a serial resource inside the trusted actuator process.
    /// Validates owner identity and positive ACK timeout before opening, then
    /// applies and reads back the profile's exact baud and raw 8N1 configuration.
    /// No descriptor or transport can escape the returned native owner.
    ///
    /// Before its first command it performs one guarded nonblocking quiet read.
    /// Residual input closes admission without a WRITE or authorized handoff;
    /// it is never discarded to proceed with execution. An instantaneous empty
    /// read does not qualify late-response causality across failed sessions.
    /// Construction sends no device bytes and establishes no readiness, torque
    /// state, acquisition time, or physical watchdog qualification. Open and Drop
    /// must run outside control and async executor paths.
    ///
    /// # Errors
    /// Returns typed owner configuration errors or the original serial startup
    /// failure. All acquired resources are released on construction failure.
    pub(in crate::dynamixel) fn acquire_serial(
        path: &std::path::Path,
        owner: JointIoExchange,
        device: DeviceId,
        id: DynamixelId,
        profile: Xl330Profile,
        ack_timeout: Duration,
    ) -> Result<Self, crate::Xl330SerialError> {
        if owner.device_id() != device {
            return Err(crate::Xl330SerialError::OwnerConfiguration(
                Xl330WriteError::Identity,
            ));
        }
        if ack_timeout.is_zero() {
            return Err(crate::Xl330SerialError::OwnerConfiguration(
                Xl330WriteError::Limits,
            ));
        }
        let transport = crate::Xl330SerialTransport::open(path, &profile)?;
        let mut actor = Self::new(transport, owner, device, id, profile, ack_timeout)
            .map_err(crate::Xl330SerialError::OwnerConfiguration)?;
        actor.quiet_before_write = true;
        Ok(actor)
    }
}
impl<T: Read + Write> Xl330OwnerIo<T> {
    /// Takes sole resource/exchange custody with externally reviewed native config.
    /// # Errors
    /// Rejects zero ACK timeout or mismatched exchange/device identity. Construction
    /// commands nothing and proves no readiness.
    pub fn new(
        transport: T,
        owner: JointIoExchange,
        device: DeviceId,
        id: DynamixelId,
        profile: Xl330Profile,
        ack_timeout: Duration,
    ) -> Result<Self, Xl330WriteError> {
        if owner.device_id() != device {
            return Err(Xl330WriteError::Identity);
        }
        if ack_timeout.is_zero() {
            return Err(Xl330WriteError::Limits);
        }
        Ok(Self {
            startup: preflight::StartupBoundary::Pristine,
            preflight: None,
            preflight_record: None,
            preflight_fault: None,
            transport: Some(transport),
            pump: None,
            owner,
            device,
            id,
            profile,
            ack_timeout,
            active: false,
            pending: None,
            undated: None,
            fault: None,
            closed: false,
            read: None,
            read_kind: feedback::ReadKind::Joint,
            feedback: None,
            operational: None,
            read_fault: None,
            quiet_before_write: false,
        })
    }
    /// Returns immutable first fault without sampling, native I/O or publication.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330OwnerFault> {
        self.fault
    }
    /// Returns retained exact completion, without clearing or relabeling it.
    #[must_use]
    pub const fn pending_completion(&self) -> Option<JointDeviceCompletion> {
        self.pending
    }
    fn isolate(
        &mut self,
        command: &JointCommandEvidence,
        cause: Xl330IoFault,
        bytes: usize,
        anchor: Timestamp,
        handoff_at: Option<Timestamp>,
    ) {
        self.owner.close_admission();
        if self.fault.is_none() {
            self.fault = Some(Xl330OwnerFault {
                command: *command,
                cause,
                bytes_written: bytes,
                handoff_at,
                last_verified_at: anchor,
            });
        }
        self.active = false;
        self.undated = Some((command.permit().action_id(), failure(cause, bytes)));
    }
    /// Advances one fixed stage; queue acceptance never produces an ACK here.
    /// # Errors
    /// Original native/preparation failures isolate the resource. Exchange failure
    /// retains active custody/pending result; no later poll repeats native bytes.
    pub fn poll(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        if self.closed {
            return Ok(Xl330OwnerProgress::Closed);
        }
        if let Some(completion) = self.pending {
            self.owner
                .complete(completion, &mut clock)
                .map_err(Xl330OwnerError::Exchange)?;
            self.pending = None;
            self.active = false;
            return Ok(Xl330OwnerProgress::CompletionPublished(completion));
        }
        if let Some((action_id, reason)) = self.undated {
            let admission = self
                .owner
                .check_background(&mut clock)
                .map_err(Xl330OwnerError::Exchange)?;
            let detected_at = match admission {
                JointIoAdmission::Allowed { sampled_at }
                | JointIoAdmission::Denied { sampled_at } => sampled_at,
            };
            let completion = JointDeviceCompletion::Failed {
                action_id,
                detected_at,
                reason,
            };
            self.pending = Some(completion);
            self.undated = None;
            return Ok(Xl330OwnerProgress::CompletionPending(completion));
        }
        if self.preflight.is_some() && self.preflight_fault.is_none() {
            return self.poll_preflight(&mut clock);
        }
        if self.read.is_some() && self.read_fault.is_none() {
            if self.read.as_ref().is_some_and(Xl330ReadIo::can_defer) {
                let (at, work) = self
                    .owner
                    .queued_work(&mut clock)
                    .map_err(Xl330OwnerError::Exchange)?;
                if work {
                    let event_id = self
                        .read
                        .as_ref()
                        .map(Xl330ReadIo::event_id)
                        .ok_or(Xl330OwnerError::Read(Xl330ReadError::Closed))?;
                    self.transport = self
                        .read
                        .take()
                        .and_then(Xl330ReadIo::into_unstarted_transport);
                    self.quiet_before_write = true;
                    return Ok(match self.read_kind {
                        feedback::ReadKind::Joint => Xl330OwnerProgress::FeedbackDeferred {
                            event_id,
                            deferred_at: at,
                        },
                        feedback::ReadKind::Operational => {
                            Xl330OwnerProgress::OperationalDeferred {
                                event_id,
                                deferred_at: at,
                            }
                        }
                    });
                }
            }
            return self.poll_feedback(&mut clock);
        }
        if self.active {
            if let Some(pump) = &mut self.pump {
                let command = pump.command();
                match pump.poll_with_exchange(&mut self.owner, &mut clock) {
                    Ok(Some(ack)) => {
                        let completion = JointDeviceCompletion::Acknowledged(ack);
                        self.pending = Some(completion);
                        return Ok(Xl330OwnerProgress::CompletionPending(completion));
                    }
                    Ok(None) => {
                        return Ok(Xl330OwnerProgress::Executing {
                            action_id: command.permit().action_id(),
                            bytes_written: pump.bytes_written(),
                        });
                    }
                    Err(error) => {
                        let cause = pump.fault().unwrap_or(Xl330IoFault::AuthorityLost);
                        let bytes = pump.bytes_written();
                        let anchor = pump.last_verified_at();
                        let handoff_at = pump.handoff_at();
                        self.isolate(&command, cause, bytes, anchor, handoff_at);
                        return Err(Xl330OwnerError::Native(error));
                    }
                }
            }
        }
        self.take_request(&mut clock)
    }
    fn take_request(
        &mut self,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        let request = self
            .owner
            .take_next(&mut *clock)
            .map_err(Xl330OwnerError::Exchange)?;
        let Some(request) = request else {
            if self.is_isolated() {
                self.owner.finish_settlement();
                self.closed = true;
                return Ok(Xl330OwnerProgress::Closed);
            }
            if let Some(record) = self.operational {
                return Ok(Xl330OwnerProgress::OperationalPending(record));
            }
            return Ok(self.feedback.map_or(
                self.preflight_record
                    .map_or(Xl330OwnerProgress::Idle, |record| {
                        Xl330OwnerProgress::ProfileReadbackPending {
                            event_id: record.event_id,
                            completed_at: record.readback.completed_at(),
                        }
                    }),
                Xl330OwnerProgress::FeedbackPending,
            ));
        };
        let sampled = request.taken_at();
        let command = request.evidence();
        if self.is_isolated() {
            self.undated = Some((command.permit().action_id(), JointDeviceFailure::Transport));
            return Ok(Xl330OwnerProgress::FailureAwaitingClock {
                action_id: command.permit().action_id(),
            });
        }
        let (permit, cutoff) = request.into_parts();
        let transaction = match Xl330WriteTransaction::new(
            self.device,
            self.id,
            self.profile,
            permit,
            cutoff,
            self.ack_timeout,
        ) {
            Ok(tx) => tx,
            Err(error) => {
                self.isolate(&command, Xl330IoFault::Transaction(error), 0, sampled, None);
                return Err(Xl330OwnerError::Preparation(error));
            }
        };
        if let Some(pump) = &mut self.pump {
            if let Err(error) = pump.begin_next_with_exchange(transaction, &mut self.owner, clock) {
                let cause = pump.fault().unwrap_or(Xl330IoFault::AuthorityLost);
                let bytes = pump.bytes_written();
                let anchor = pump.last_verified_at();
                let handoff_at = pump.handoff_at();
                self.isolate(&command, cause, bytes, anchor, handoff_at);
                return Err(Xl330OwnerError::Native(error));
            }
        } else if let Some(transport) = self.transport.take() {
            match Xl330WriteIo::new(transport, transaction) {
                Ok(mut pump) => {
                    if let Err(error) = pump.retain_anchor(sampled) {
                        self.isolate(&command, Xl330IoFault::Transaction(error), 0, sampled, None);
                        self.pump = Some(pump);
                        return Err(Xl330OwnerError::Preparation(error));
                    }
                    if self.quiet_before_write {
                        if let Err(error) = pump.quiet_before_first(&mut self.owner, clock) {
                            let cause = pump.fault().unwrap_or(Xl330IoFault::AuthorityLost);
                            self.isolate(
                                &command,
                                cause,
                                pump.bytes_written(),
                                pump.last_verified_at(),
                                pump.handoff_at(),
                            );
                            self.pump = Some(pump);
                            return Err(Xl330OwnerError::Native(error));
                        }
                    }
                    self.quiet_before_write = false;
                    self.pump = Some(pump);
                }
                Err(error) => {
                    self.isolate(&command, Xl330IoFault::Transaction(error), 0, sampled, None);
                    return Err(Xl330OwnerError::Preparation(error));
                }
            }
        }
        self.active = true;
        Ok(Xl330OwnerProgress::Executing {
            action_id: command.permit().action_id(),
            bytes_written: 0,
        })
    }
}
fn failure(cause: Xl330IoFault, bytes: usize) -> JointDeviceFailure {
    match cause {
        Xl330IoFault::Clock | Xl330IoFault::Transaction(Xl330WriteError::Clock(_)) => {
            JointDeviceFailure::Clock
        }
        Xl330IoFault::Transaction(Xl330WriteError::AckTimeout) => JointDeviceFailure::Timeout,
        Xl330IoFault::Transaction(Xl330WriteError::Expired) if bytes == 0 => {
            JointDeviceFailure::Expired
        }
        Xl330IoFault::AuthorityLost | Xl330IoFault::Transaction(_) if bytes == 0 => {
            JointDeviceFailure::Rejected
        }
        _ => JointDeviceFailure::Transport,
    }
}
#[cfg(test)]
#[path = "owner_tests.rs"]
mod tests;

#[path = "owner_feedback.rs"]
mod feedback;
pub use feedback::{Xl330FeedbackBindingError, Xl330OwnerReadFault};

#[path = "owner_operational.rs"]
mod operational;
pub use operational::Xl330OperationalEvidence;

#[cfg(test)]
#[path = "owner_read_offer_tests.rs"]
mod read_offer_tests;

#[path = "owner_cadence.rs"]
mod cadence;
pub use cadence::{Xl330CadenceError, Xl330FeedbackCadence};

#[path = "owner_preflight.rs"]
mod preflight;
pub use preflight::{
    Xl330OwnerPreflightCause, Xl330OwnerPreflightError, Xl330OwnerPreflightEvidence,
    Xl330OwnerPreflightFault, Xl330OwnerPreflightStepEvidence,
};

#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
#[path = "owner_serial_startup.rs"]
mod serial_startup;
#[cfg(all(
    feature = "xl330-serial",
    any(target_os = "linux", target_os = "macos")
))]
pub use serial_startup::{
    Xl330SerialStartup, Xl330SerialStartupConfig, Xl330SerialStartupError,
    Xl330SerialStartupHandoff,
};
