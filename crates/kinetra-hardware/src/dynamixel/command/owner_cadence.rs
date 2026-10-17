//! Fixed feedback release grid inside the existing native owner boundary.
use super::{Xl330OwnerError, Xl330OwnerIo, Xl330OwnerProgress};
use crate::JointIoAdmission;
use kinetra_core::{ClockKind, DeviceId, EventId, SessionId, TimeError, Timestamp};
use std::{
    error::Error,
    fmt,
    io::{Read, Write},
    time::Duration,
};

/// Rejected feedback cadence; no release becomes native I/O on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330CadenceError {
    /// Period/response timeout is zero, overflowing or startup is not monotonic.
    Limits,
    /// Schedule belongs to another device or control/owner incarnation.
    Identity,
    /// First grid/sample arithmetic or clock coherence failure.
    Clock(TimeError),
}
impl fmt::Display for Xl330CadenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "XL330 feedback cadence: {self:?}")
    }
}
impl Error for Xl330CadenceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(e) => Some(e),
            _ => None,
        }
    }
}
/// Non-cloneable fixed release grid for exactly one commissioned owner session.
/// First release is startup; late polling skips missed releases in constant work.
/// No thread, timer, catch-up queue, heartbeat, acquisition or readiness is created.
/// Period/timeout and actual poll cadence require independent installation review;
/// this cannot establish syscall bounds, hard real time or physical watchdog safety.
#[derive(Debug)]
pub struct Xl330FeedbackCadence {
    device: DeviceId,
    session: SessionId,
    period: Duration,
    timeout: Duration,
    next: Timestamp,
    last: Timestamp,
    fault: Option<Xl330CadenceError>,
}
impl Xl330FeedbackCadence {
    /// Configures an explicit grid using actual monotonic startup and finite bounds.
    /// # Errors
    /// Rejects zero/unrepresentable periods/timeouts or next timestamp overflow.
    pub fn new(
        device: DeviceId,
        session: SessionId,
        initialized_at: Timestamp,
        period: Duration,
        timeout: Duration,
    ) -> Result<Self, Xl330CadenceError> {
        if initialized_at.domain().kind() != ClockKind::Monotonic
            || period.is_zero()
            || timeout.is_zero()
            || initialized_at.checked_add(period).is_err()
            || initialized_at.checked_add(timeout).is_err()
        {
            return Err(Xl330CadenceError::Limits);
        }
        Ok(Self {
            device,
            session,
            period,
            timeout,
            next: initialized_at,
            last: initialized_at,
            fault: None,
        })
    }
    /// Returns original next grid release, not a physical deadline or acquisition.
    #[must_use]
    pub const fn next_release_at(&self) -> Timestamp {
        self.next
    }
    /// Returns first scheduling failure without sampling or changing custody.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330CadenceError> {
        self.fault
    }
    fn release(&mut self, at: Timestamp) -> Result<bool, Xl330CadenceError> {
        if let Some(error) = self.fault {
            return Err(error);
        }
        let result = self.release_checked(at);
        if let Err(error) = result {
            self.fault = Some(error);
        }
        result
    }
    fn release_checked(&mut self, at: Timestamp) -> Result<bool, Xl330CadenceError> {
        at.checked_duration_since(self.last)
            .map_err(Xl330CadenceError::Clock)?;
        self.last = at;
        if at.as_nanos() < self.next.as_nanos() {
            return Ok(false);
        }
        at.checked_add(self.timeout)
            .map_err(Xl330CadenceError::Clock)?;
        let period = u64::try_from(self.period.as_nanos())
            .map_err(|_| Xl330CadenceError::Clock(TimeError::Overflow))?;
        let elapsed = at
            .checked_duration_since(self.next)
            .map_err(Xl330CadenceError::Clock)?;
        let elapsed = u64::try_from(elapsed.as_nanos())
            .map_err(|_| Xl330CadenceError::Clock(TimeError::Overflow))?;
        let advance = (elapsed / period)
            .checked_add(1)
            .and_then(|n| n.checked_mul(period))
            .ok_or(Xl330CadenceError::Clock(TimeError::Overflow))?;
        let next = self
            .next
            .checked_add(Duration::from_nanos(advance))
            .map_err(Xl330CadenceError::Clock)?;
        self.next = next;
        Ok(true)
    }
}
impl<T: Read + Write> Xl330OwnerIo<T> {
    /// Advances existing native work first, otherwise reserves one due feedback read.
    /// Queued commands, pending ACK publication and retained raw evidence take
    /// precedence. Two bounded exchange access attempts may occur on an idle poll;
    /// no native operation occurs when reserving a read. Later polls progress it
    /// under its original first-offer response deadline. No sleep/retry/catch-up.
    /// Caller supplies a fresh causal event if this poll starts a read; ignored
    /// events are not recorded. Event allocation must be bounded and local.
    /// # Errors
    /// Preserves original owner/exchange errors. Wrong session rejects before any
    /// sampling/native work. Cadence clock/arithmetic errors retain their first cause
    /// and disable future background releases; command settlement remains available.
    pub fn poll_with_feedback(
        &mut self,
        cadence: &mut Xl330FeedbackCadence,
        event: EventId,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        if cadence.device != self.device || cadence.session != self.owner.session_id() {
            return Err(Xl330OwnerError::Cadence(Xl330CadenceError::Identity));
        }
        let progress = self.poll(&mut clock)?;
        if progress != Xl330OwnerProgress::Idle {
            return Ok(progress);
        }
        let at = match self
            .owner
            .check_background_start(&mut clock)
            .map_err(Xl330OwnerError::Exchange)?
        {
            JointIoAdmission::Denied { .. } => return Ok(Xl330OwnerProgress::Idle),
            JointIoAdmission::Allowed { sampled_at } => sampled_at,
        };
        if !cadence.release(at).map_err(Xl330OwnerError::Cadence)? {
            return Ok(Xl330OwnerProgress::Idle);
        }
        self.begin_feedback_at(event, cadence.timeout, at)?;
        Ok(Xl330OwnerProgress::ReadingFeedback {
            event_id: event,
            request_bytes_written: 0,
        })
    }
}

#[cfg(test)]
#[path = "owner_cadence_tests.rs"]
mod tests;
