//! Single bounded native feedback read with explicit local reception evidence.
use super::{
    DynamixelError, DynamixelId, DynamixelReadRequest, DynamixelResponseReader, DynamixelStatus,
    Xl330JointFeedback,
};
use crate::{JointExchangeError, JointIoAdmission, JointIoExchange};
use kinetra_core::{ClockKind, DeviceId, EventId, SessionId, TimeError, Timestamp};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
    time::Duration,
};

/// Raw feedback reception; not acquisition-time proof, state freshness or readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330ReadEvidence {
    event: EventId,
    device: DeviceId,
    session: SessionId,
    first_offer_at: Timestamp,
    received_at: Timestamp,
    feedback: Xl330JointFeedback,
}
impl Xl330ReadEvidence {
    /// Returns the independently assigned causal event identity.
    #[must_use]
    pub const fn event_id(self) -> EventId {
        self.event
    }
    /// Returns the retained domain device identity.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device
    }
    /// Returns the gated control/owner incarnation.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session
    }
    /// Returns actual first native offer time, not proof of sensor acquisition.
    #[must_use]
    pub const fn first_offer_at(self) -> Timestamp {
        self.first_offer_at
    }
    /// Returns actual local complete-status reception sample, never acquisition time.
    #[must_use]
    pub const fn received_at(self) -> Timestamp {
        self.received_at
    }
    /// Returns signed raw vendor feedback without manufacturing a state snapshot.
    #[must_use]
    pub const fn feedback(self) -> Xl330JointFeedback {
        self.feedback
    }
}
/// Immutable first read fault, with original source available on the failing call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330ReadFault {
    /// Exact owner/session, contention, poison or shared clock failed.
    Exchange(JointExchangeError),
    /// Actual gate denied watchdog-feeding traffic.
    AuthorityLost,
    /// Local clock coherence/deadline arithmetic failed.
    Clock(TimeError),
    /// Native error may have transferred more bytes than its return reports.
    Transport(io::ErrorKind),
    /// Quiet boundary found unassignable residual bytes; no new request was sent.
    UnexpectedInput {
        /// Actual bounded read count.
        bytes: usize,
    },
    /// Invalid native transferred count.
    Progress,
    /// Original finite response window expired.
    Timeout,
    /// Fixed framing/identity/status validation failed.
    Protocol(DynamixelError),
}
/// Typed read failure; no physical/acquisition outcome is invented.
#[derive(Debug)]
pub enum Xl330ReadError {
    /// Invalid monotonic initialization, timeout or bounded request.
    Limits,
    /// Permanent first fault other than native original error details.
    Fault(Xl330ReadFault),
    /// Original native error, with its permanent classification retained.
    Transport(io::Error),
    /// Completed/faulted transaction cannot resume.
    Closed,
}
impl fmt::Display for Xl330ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limits => f.write_str("invalid XL330 read limits"),
            Self::Fault(e) => write!(f, "XL330 read: {e:?}"),
            Self::Transport(e) => e.fmt(f),
            Self::Closed => f.write_str("XL330 read is closed"),
        }
    }
}
impl Error for Xl330ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transport(e) => Some(e),
            Self::Fault(Xl330ReadFault::Clock(e)) => Some(e),
            Self::Fault(Xl330ReadFault::Exchange(e)) => Some(e),
            Self::Fault(Xl330ReadFault::Protocol(e)) => Some(e),
            _ => None,
        }
    }
}
/// One fixed 126/10 register read on an exclusively owned qualified native resource.
/// No raw transport handle escapes. Run on the dedicated I/O owner, never control
/// or an async executor. The generic resource must already be nonblocking and
/// independently commissioned. One poll performs at most one native read/write,
/// two actual local clock/gates, and bounded frame validation. No flush, drain,
/// retry, reconnect or implicit Stop. Each write error closes without resending.
///
/// Returned evidence is raw feedback/local reception only. Qualified sensor
/// acquisition time, response freshness, profile/encoder lineage and physical
/// limits are separate prerequisites for publishing State/Healthy readiness.
/// The caller must assign a unique causal `EventId` and enforce one outstanding
/// transaction, settle accepted work after faults, and retire the owner when done.
/// Protocol status lacks sequence/address echo; this cannot prove
/// that matching bytes were not delayed from an earlier same-size request.
pub struct Xl330ReadIo<T> {
    transport: T,
    request: DynamixelReadRequest,
    reader: DynamixelResponseReader,
    device: DeviceId,
    event: EventId,
    timeout: Duration,
    anchor: Timestamp,
    first_offer: Option<Timestamp>,
    deadline: Option<Timestamp>,
    hard_deadline: Option<Timestamp>,
    session: Option<SessionId>,
    written: usize,
    receive: [u8; 128],
    fault: Option<Xl330ReadFault>,
    completed: bool,
    quiet: bool,
}
pub(super) struct Xl330ReadStatus {
    pub(super) first_offer_at: Timestamp,
    pub(super) received_at: Timestamp,
    pub(super) status: DynamixelStatus,
}
impl<T: Read + Write> Xl330ReadIo<T> {
    /// Takes sole native custody without issuing a request or implying readiness.
    /// `initialized_at` must be an actual qualified local monotonic sample.
    /// # Errors
    /// Rejects non-monotonic initialization, zero timeout or deadline overflow.
    pub fn new(
        transport: T,
        device: DeviceId,
        id: DynamixelId,
        event: EventId,
        initialized_at: Timestamp,
        timeout: Duration,
    ) -> Result<Self, Xl330ReadError> {
        let request =
            DynamixelReadRequest::registers(id, 126, 10).map_err(|_| Xl330ReadError::Limits)?;
        Self::with_request(
            transport,
            device,
            request,
            event,
            initialized_at,
            timeout,
            None,
        )
    }
    pub(super) fn with_request(
        transport: T,
        device: DeviceId,
        request: DynamixelReadRequest,
        event: EventId,
        initialized_at: Timestamp,
        timeout: Duration,
        hard_deadline: Option<Timestamp>,
    ) -> Result<Self, Xl330ReadError> {
        if initialized_at.domain().kind() != ClockKind::Monotonic
            || timeout.is_zero()
            || initialized_at.checked_add(timeout).is_err()
            || hard_deadline.is_some_and(|at| {
                !at.checked_duration_since(initialized_at)
                    .is_ok_and(|left| !left.is_zero())
            })
        {
            return Err(Xl330ReadError::Limits);
        }
        Ok(Self {
            transport,
            reader: request.response(),
            request,
            device,
            event,
            timeout,
            anchor: initialized_at,
            first_offer: None,
            deadline: None,
            hard_deadline,
            session: None,
            written: 0,
            receive: [0; 128],
            fault: None,
            completed: false,
            quiet: false,
        })
    }
    pub(super) fn require_quiet(&mut self) {
        self.quiet = true;
    }
    pub(super) fn can_defer(&self) -> bool {
        self.first_offer.is_none() && self.fault.is_none() && !self.completed
    }
    pub(super) fn into_unstarted_transport(self) -> Option<T> {
        self.can_defer().then_some(self.transport)
    }
    pub(super) fn into_successful_transport(self) -> Option<T> {
        if self.completed && self.fault.is_none() {
            Some(self.transport)
        } else {
            None
        }
    }
    /// Returns the independently assigned causal identity, including after failure.
    #[must_use]
    pub const fn event_id(&self) -> EventId {
        self.event
    }
    /// Returns first fault without sampling, native I/O or recovery.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330ReadFault> {
        self.fault
    }
    /// Returns only the request prefix actually reported by native writes.
    #[must_use]
    pub const fn bytes_written(&self) -> usize {
        self.written
    }
    /// Returns the original authorized first request-byte offer, including failure.
    /// None means no offer was authorized. Some does not prove transferred bytes,
    /// watchdog effects or register acceptance; a native error may have effects
    /// even with a zero known prefix. No sampling, retry or timestamp renewal occurs.
    #[must_use]
    pub const fn first_offer_at(&self) -> Option<Timestamp> {
        self.first_offer
    }
    /// Returns last qualified local anchor, never an invented failure time.
    #[must_use]
    pub const fn last_verified_at(&self) -> Timestamp {
        self.anchor
    }
    fn fail(&mut self, owner: &JointIoExchange, cause: Xl330ReadFault) -> Xl330ReadError {
        if self.fault.is_none() {
            self.fault = Some(cause);
        }
        owner.close_admission();
        Xl330ReadError::Fault(cause)
    }
    fn sample(
        &mut self,
        owner: &mut JointIoExchange,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Timestamp, Xl330ReadError> {
        let admission = owner
            .check_background(clock)
            .map_err(|e| self.fail(owner, Xl330ReadFault::Exchange(e)))?;
        let (at, allowed) = match admission {
            JointIoAdmission::Allowed { sampled_at } => (sampled_at, true),
            JointIoAdmission::Denied { sampled_at } => (sampled_at, false),
        };
        at.checked_duration_since(self.anchor)
            .map_err(|e| self.fail(owner, Xl330ReadFault::Clock(e)))?;
        self.anchor = at;
        if !allowed {
            return Err(self.fail(owner, Xl330ReadFault::AuthorityLost));
        }
        if self
            .deadline
            .into_iter()
            .chain(self.hard_deadline)
            .any(|deadline| {
                !deadline
                    .checked_duration_since(at)
                    .is_ok_and(|left| !left.is_zero())
            })
        {
            return Err(self.fail(owner, Xl330ReadFault::Timeout));
        }
        Ok(at)
    }
    fn native(&mut self, owner: &JointIoExchange, e: io::Error) -> Xl330ReadError {
        self.fail(owner, Xl330ReadFault::Transport(e.kind()));
        Xl330ReadError::Transport(e)
    }
    /// Advances one bounded feedback step under actual pre/post owner gates.
    /// # Errors
    /// Native, clock, custody or protocol failures permanently close admission.
    pub fn poll(
        &mut self,
        owner: &mut JointIoExchange,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Option<Xl330ReadEvidence>, Xl330ReadError> {
        let Some(reply) = self.poll_status(owner, &mut clock)? else {
            return Ok(None);
        };
        let feedback = reply
            .status
            .xl330_feedback()
            .map_err(|e| self.fail(owner, Xl330ReadFault::Protocol(e)))?;
        Ok(Some(Xl330ReadEvidence {
            event: self.event,
            device: self.device,
            session: owner.session_id(),
            first_offer_at: reply.first_offer_at,
            received_at: reply.received_at,
            feedback,
        }))
    }
    fn poll_quiet(
        &mut self,
        owner: &mut JointIoExchange,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330ReadError> {
        match self.transport.read(&mut self.receive) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(self.native(owner, e)),
            Ok(0) => return Err(self.native(owner, io::Error::from(io::ErrorKind::UnexpectedEof))),
            Ok(bytes) => return Err(self.fail(owner, Xl330ReadFault::UnexpectedInput { bytes })),
        }
        self.sample(owner, clock)?;
        self.quiet = false;
        Ok(())
    }
    /// Advances under exact session and watchdog-feeding read gates outside I/O.
    /// Positive request-write counts are retained before fallible post sampling.
    /// # Errors
    /// Any native/gate/time/protocol failure permanently closes this read and
    /// shared new admission. Later polls touch no clock, gate or transport.
    pub(super) fn poll_status(
        &mut self,
        owner: &mut JointIoExchange,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Option<Xl330ReadStatus>, Xl330ReadError> {
        if self.fault.is_some() || self.completed {
            return Err(Xl330ReadError::Closed);
        }
        if owner.device_id() != self.device
            || self
                .session
                .is_some_and(|session| session != owner.session_id())
        {
            return Err(self.fail(
                owner,
                Xl330ReadFault::Exchange(JointExchangeError::Mailbox(
                    crate::JointMailboxError::SessionIdentity,
                )),
            ));
        }
        self.session = Some(owner.session_id());
        let before = self.sample(owner, &mut clock)?;
        if self.quiet {
            self.poll_quiet(owner, &mut clock)?;
            return Ok(None);
        }
        if self.written < self.request.as_bytes().len() {
            if self.first_offer.is_none() {
                let timeout = if let Some(deadline) = self.hard_deadline {
                    self.timeout.min(
                        deadline
                            .checked_duration_since(before)
                            .map_err(|e| self.fail(owner, Xl330ReadFault::Clock(e)))?,
                    )
                } else {
                    self.timeout
                };
                self.deadline = Some(
                    before
                        .checked_add(timeout)
                        .map_err(|e| self.fail(owner, Xl330ReadFault::Clock(e)))?,
                );
                self.first_offer = Some(before);
            }
            let remaining = &self.request.as_bytes()[self.written..];
            let offered = remaining.len();
            let count = self
                .transport
                .write(remaining)
                .map_err(|e| self.native(owner, e))?;
            if count == 0 || count > offered {
                return Err(self.fail(owner, Xl330ReadFault::Progress));
            }
            self.written += count;
            self.sample(owner, &mut clock)?;
            return Ok(None);
        }
        let count = match self.transport.read(&mut self.receive) {
            Ok(0) => return Err(self.native(owner, io::Error::from(io::ErrorKind::UnexpectedEof))),
            Ok(n) if n <= self.receive.len() => n,
            Ok(_) => return Err(self.fail(owner, Xl330ReadFault::Progress)),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
            Err(e) => return Err(self.native(owner, e)),
        };
        let received_at = self.sample(owner, &mut clock)?;
        let status = self
            .reader
            .push(&self.receive[..count])
            .map_err(|e| self.fail(owner, Xl330ReadFault::Protocol(e)))?;
        let Some(status) = status else {
            return Ok(None);
        };
        let first_offer_at = self
            .first_offer
            .ok_or_else(|| self.fail(owner, Xl330ReadFault::Progress))?;
        self.completed = true;
        Ok(Some(Xl330ReadStatus {
            first_offer_at,
            received_at,
            status,
        }))
    }
}
#[cfg(test)]
#[path = "read_io_tests.rs"]
mod tests;
