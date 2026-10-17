//! Feedback arbitration within the same native owner; no handle reaches control.
use super::{
    Duration, JointIoAdmission, Read, TimeError, Timestamp, Write, Xl330OwnerError, Xl330OwnerIo,
    Xl330OwnerProgress, Xl330ReadError, Xl330ReadEvidence, Xl330ReadFault, Xl330ReadIo,
};
use kinetra_core::{ClockKind, EventId, Health, JointState};
use std::{error::Error, fmt};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadKind {
    Joint,
    Operational,
}

/// Rejected binding of independently qualified state to retained native feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330FeedbackBindingError {
    /// No retained read exists, or the native owner is already isolated/closed.
    Missing,
    /// Retained read belongs to another device or owner session.
    Identity,
    /// Supplied measurement differs from the retained signed vendor-unit conversion.
    Observation,
    /// Supplied acquisition is foreign or later than complete local reception.
    Clock(TimeError),
}
impl fmt::Display for Xl330FeedbackBindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "XL330 feedback binding: {self:?}")
    }
}
impl Error for Xl330FeedbackBindingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            _ => None,
        }
    }
}

/// Immutable first background-read failure, independent of any command receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OwnerReadFault {
    /// Original causal read event identity.
    pub event_id: EventId,
    /// Original native/gate/protocol first cause.
    pub cause: Xl330ReadFault,
    /// Actual reported read-request write prefix, never an actuator command prefix.
    pub request_bytes_written: usize,
    /// Original authorized request-byte offer, not acceptance or acquisition.
    /// None means no offer; zero known prefix does not erase possible native effects.
    pub first_offer_at: Option<Timestamp>,
    /// Qualified local anchor, never inferred acquisition/failure occurrence time.
    pub last_verified_at: Timestamp,
}
impl<T: Read + Write> Xl330OwnerIo<T> {
    pub(super) fn is_isolated(&self) -> bool {
        self.fault.is_some() || self.read_fault.is_some() || self.preflight_fault.is_some()
    }
    /// Returns first raw-read fault without sampling or native activity.
    #[must_use]
    pub const fn read_fault(&self) -> Option<Xl330OwnerReadFault> {
        self.read_fault
    }
    /// Takes one retained raw read record exactly once without bus I/O.
    /// Holding the record prevents another read, but cannot block queued commands.
    #[must_use]
    pub fn take_feedback(&mut self) -> Option<Xl330ReadEvidence> {
        self.feedback.take()
    }
    /// Publishes independently qualified state bound to the retained native record.
    /// Reception evidence alone cannot supply qualified acquisition time. Caller
    /// owns acquisition/encoder/source qualification; values are not relabeled here.
    /// Measurement must match the retained vendor conversion for this device/session,
    /// and acquisition must be no later than reception. Acquisition may precede the
    /// request; this check alone does not prove sensor timing or response causality.
    /// Success clears the raw slot and returns its original causal record for recording.
    /// Failure retains the raw slot. No native I/O, lease renewal or reset occurs.
    /// # Errors
    /// Reports binding rejection before sampling; preserves exact cache/clock/storage
    /// rejection and cache first fault. Taking raw feedback first prevents publication.
    pub fn publish_feedback(
        &mut self,
        state: JointState,
        health: Health,
        clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330ReadEvidence, Xl330OwnerError> {
        let reject = Xl330OwnerError::FeedbackBinding;
        if self.closed || self.is_isolated() {
            return Err(reject(Xl330FeedbackBindingError::Missing));
        }
        let raw = self
            .feedback
            .ok_or_else(|| reject(Xl330FeedbackBindingError::Missing))?;
        if raw.device_id() != self.device || raw.session_id() != self.owner.session_id() {
            return Err(reject(Xl330FeedbackBindingError::Identity));
        }
        let acquired = state.observation().observed_at();
        raw.received_at()
            .checked_duration_since(acquired)
            .map_err(|error| reject(Xl330FeedbackBindingError::Clock(error)))?;
        let expected = raw
            .feedback()
            .observation(self.device, acquired)
            .map_err(|_| reject(Xl330FeedbackBindingError::Observation))?;
        if state.observation() != expected {
            return Err(reject(Xl330FeedbackBindingError::Observation));
        }
        self.owner
            .publish_feedback(state, health, clock)
            .map_err(Xl330OwnerError::FeedbackPublication)?;
        self.feedback = None;
        Ok(raw)
    }
    /// Reserves a read only at a settled bus boundary with no queued command work.
    /// No native operation occurs here. Poll first verifies quiet, then progresses
    /// the bounded request/response. An in-flight frame cannot be preempted; queued
    /// Stop gets priority when framing finishes, even with an unconsumed raw record.
    /// The caller assigns a fresh causal event and reviewed positive finite timeout.
    /// # Errors
    /// Busy/denied start preserves resource custody. Invalid limits are rejected
    /// before transfer. This does not establish freshness, acquisition or readiness.
    pub fn begin_feedback(
        &mut self,
        event: EventId,
        timeout: Duration,
        clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330OwnerError> {
        self.begin_background(event, timeout, clock, ReadKind::Joint)
    }
    pub(super) fn begin_background(
        &mut self,
        event: EventId,
        timeout: Duration,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
        kind: ReadKind,
    ) -> Result<(), Xl330OwnerError> {
        if self.closed
            || self.is_isolated()
            || self.active
            || self.pending.is_some()
            || self.read.is_some()
            || self.preflight.is_some()
            || self.feedback.is_some()
            || self.operational.is_some()
        {
            return Err(Xl330OwnerError::Busy);
        }
        if timeout.is_zero() {
            return Err(Xl330OwnerError::Read(Xl330ReadError::Limits));
        }
        let at = match self
            .owner
            .check_background_start(&mut clock)
            .map_err(Xl330OwnerError::Exchange)?
        {
            JointIoAdmission::Allowed { sampled_at } => sampled_at,
            JointIoAdmission::Denied { .. } => return Err(Xl330OwnerError::Busy),
        };
        self.begin_read_at(event, timeout, at, kind)
    }
    pub(super) fn begin_feedback_at(
        &mut self,
        event: EventId,
        timeout: Duration,
        at: Timestamp,
    ) -> Result<(), Xl330OwnerError> {
        self.begin_read_at(event, timeout, at, ReadKind::Joint)
    }
    fn begin_read_at(
        &mut self,
        event: EventId,
        timeout: Duration,
        at: Timestamp,
        kind: ReadKind,
    ) -> Result<(), Xl330OwnerError> {
        if at.domain().kind() != ClockKind::Monotonic || at.checked_add(timeout).is_err() {
            return Err(Xl330OwnerError::Read(Xl330ReadError::Limits));
        }
        let (address, count) = match kind {
            ReadKind::Joint => (126, 10),
            ReadKind::Operational => (64, 35),
        };
        let request = crate::DynamixelReadRequest::registers(self.id, address, count)
            .map_err(|_| Xl330OwnerError::Read(Xl330ReadError::Limits))?;
        let transport = if let Some(pump) = self.pump.take() {
            pump.into_successful_transport()
        } else {
            self.transport.take()
        };
        let Some(transport) = transport else {
            self.owner.close_admission();
            return Err(Xl330OwnerError::Read(Xl330ReadError::Closed));
        };
        let mut read =
            Xl330ReadIo::with_request(transport, self.device, request, event, at, timeout, None)
                .map_err(Xl330OwnerError::Read)?;
        read.require_quiet();
        self.startup = super::preflight::StartupBoundary::Used;
        self.read = Some(read);
        self.read_kind = kind;
        Ok(())
    }
    pub(super) fn poll_feedback(
        &mut self,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        if self.read_kind == ReadKind::Operational {
            return self.poll_operational(clock);
        }
        let Some(read) = self.read.as_mut() else {
            return Err(Xl330OwnerError::Read(Xl330ReadError::Closed));
        };
        match read.poll(&mut self.owner, clock) {
            Ok(Some(evidence)) => {
                self.feedback = Some(evidence);
                self.transport = self
                    .read
                    .take()
                    .and_then(Xl330ReadIo::into_successful_transport);
                self.quiet_before_write = true;
                Ok(Xl330OwnerProgress::FeedbackPending(evidence))
            }
            Ok(None) => Ok(Xl330OwnerProgress::ReadingFeedback {
                event_id: read.event_id(),
                request_bytes_written: read.bytes_written(),
            }),
            Err(error) => {
                self.read_fault.get_or_insert(Xl330OwnerReadFault {
                    event_id: read.event_id(),
                    cause: read.fault().unwrap_or(Xl330ReadFault::Progress),
                    request_bytes_written: read.bytes_written(),
                    first_offer_at: read.first_offer_at(),
                    last_verified_at: read.last_verified_at(),
                });
                self.owner.close_admission();
                Err(Xl330OwnerError::Read(error))
            }
        }
    }
}
#[cfg(test)]
#[path = "owner_feedback_tests.rs"]
mod tests;
