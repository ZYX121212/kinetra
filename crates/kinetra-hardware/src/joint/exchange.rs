//! Single-control/single-owner fixed exchange with one nonwaiting lock attempt.
use super::{
    JointMailboxError, JointOwnerIo, JointOwnerMailbox, JointOwnerRequest, JointOwnerSessionFault,
};
use kinetra_core::{
    DeviceId, JointAction, JointCommandEvidence, JointDeviceCompletion, PermittedAction, SessionId,
    TimeError, Timestamp,
};
use std::{
    error::Error,
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

struct Custody {
    mailbox: JointOwnerMailbox,
    feedback: Option<endpoint::JointCachedFeedback>,
    feedback_fault: Option<endpoint::JointFeedbackError>,
    feedback_limits: Option<endpoint::FeedbackLimits>,
}
struct Shared {
    mailbox: Mutex<Custody>,
    device: DeviceId,
    initialized_at: Timestamp,
    control_alive: AtomicBool,
    owner_alive: AtomicBool,
    owner_admitting: AtomicBool,
    session: SessionId,
}
impl Shared {
    fn access(&self) -> Result<MutexGuard<'_, Custody>, JointExchangeError> {
        self.mailbox.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => JointExchangeError::Contended,
            TryLockError::Poisoned(_) => JointExchangeError::Poisoned,
        })
    }
    fn sample(
        mailbox: &mut JointOwnerMailbox,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Timestamp, JointExchangeError> {
        clock().map_err(|error| {
            mailbox.clock_failed(error);
            JointExchangeError::Clock(error)
        })
    }
    fn owner_sample(
        &self,
        mailbox: &mut JointOwnerMailbox,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Timestamp, JointExchangeError> {
        let at = Self::sample(mailbox, clock)?;
        if !self.control_alive.load(Ordering::Acquire) {
            mailbox
                .revoke_session(self.session, at)
                .map_err(JointExchangeError::Mailbox)?;
        }
        Ok(at)
    }
}

/// Non-cloneable control half; contains no device/serial/owner handle.
/// Every method makes one `try_lock` attempt without waiting, spinning or retries.
/// Actual clock sampling occurs only after access is obtained. Clock callbacks
/// must be bounded local queries without I/O/waits/panics. Native I/O must never
/// occur inside those callbacks. Mutex contention is explicit backpressure;
/// this is not lock-free storage or a hard-real-time guarantee.
pub struct JointControlExchange {
    shared: Arc<Shared>,
}
/// Non-cloneable I/O-owner half; returns unique tokens to the trusted owner only.
/// No mailbox guard escapes. Native bus operations occur after these methods
/// return, so control never waits for a mutex held through serial I/O. Owner
/// assembly must gate every bus operation and preserve all accepted completions.
pub struct JointIoExchange {
    shared: Arc<Shared>,
}

/// Creates one control/owner pair and fixed ordinary/Stop/completion storage.
/// Allocates shared storage once at startup; exchange calls do not grow queues.
/// # Errors
/// Rejects invalid local clock, silence limit or deadline overflow.
pub fn joint_owner_exchange(
    device: DeviceId,
    session: SessionId,
    initialized_at: Timestamp,
    silence: Duration,
) -> Result<(JointControlExchange, JointIoExchange), JointExchangeError> {
    let mailbox = JointOwnerMailbox::with_session(device, initialized_at, session, silence)
        .map_err(JointExchangeError::Mailbox)?;
    let shared = Arc::new(Shared {
        mailbox: Mutex::new(Custody {
            mailbox,
            feedback: None,
            feedback_fault: None,
            feedback_limits: None,
        }),
        device,
        initialized_at,
        control_alive: AtomicBool::new(true),
        owner_alive: AtomicBool::new(true),
        owner_admitting: AtomicBool::new(true),
        session,
    });
    Ok((
        JointControlExchange {
            shared: Arc::clone(&shared),
        },
        JointIoExchange { shared },
    ))
}
impl JointControlExchange {
    /// Admits one unique request through fixed storage without physical I/O.
    /// # Errors
    /// Contention/closure/clock/storage rejection accepts no new request or write.
    pub fn submit(
        &mut self,
        permitted: PermittedAction<JointAction>,
        cutoff: Timestamp,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), JointExchangeError> {
        if !self.shared.owner_admitting.load(Ordering::Acquire) {
            return Err(JointExchangeError::Closed);
        }
        let mut custody = self.shared.access()?;
        if !self.shared.owner_admitting.load(Ordering::Acquire) {
            return Err(JointExchangeError::Closed);
        }
        let mailbox = &mut custody.mailbox;
        let at = Shared::sample(mailbox, &mut clock)?;
        mailbox
            .submit(permitted, cutoff, at)
            .map_err(JointExchangeError::Mailbox)
    }
    /// Renews the pair's exact live session with an actual local sample.
    /// # Errors
    /// Rejects contention, owner loss, clock failure or failed/expired session.
    pub fn heartbeat(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), JointExchangeError> {
        if !self.shared.owner_admitting.load(Ordering::Acquire) {
            return Err(JointExchangeError::Closed);
        }
        let mut custody = self.shared.access()?;
        if !self.shared.owner_admitting.load(Ordering::Acquire) {
            return Err(JointExchangeError::Closed);
        }
        let mailbox = &mut custody.mailbox;
        let at = Shared::sample(mailbox, &mut clock)?;
        mailbox
            .heartbeat(self.shared.session, at)
            .map_err(JointExchangeError::Mailbox)
    }
    /// Polls one exact retained completion, including after owner loss.
    /// # Errors
    /// Reports contention/poison, or owner closure with no retained completion;
    /// missing physical outcomes are never converted to success or synthetic failure.
    pub fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, JointExchangeError> {
        let mut custody = self.shared.access()?;
        let mailbox = &mut custody.mailbox;
        if let Some(result) = mailbox.poll_completion() {
            return Ok(Some(result));
        }
        if !self.shared.owner_alive.load(Ordering::Acquire) {
            return Err(JointExchangeError::Closed);
        }
        Ok(None)
    }
    /// Reads immutable first session fault without a clock query or device I/O.
    /// # Errors
    /// Reports contention or poison without resetting or recovering the mailbox.
    pub fn session_fault(&self) -> Result<Option<JointOwnerSessionFault>, JointExchangeError> {
        Ok(self.shared.access()?.mailbox.session_fault())
    }
}
impl JointIoExchange {
    pub(crate) fn device_id(&self) -> DeviceId {
        self.shared.device
    }
    pub(crate) fn close_admission(&self) {
        self.shared.owner_admitting.store(false, Ordering::Release);
    }
    pub(crate) fn finish_settlement(&self) {
        self.shared.owner_alive.store(false, Ordering::Release);
    }
    pub(crate) fn session_id(&self) -> SessionId {
        self.shared.session
    }
    /// Takes one unique live request with Stop priority, never dispatching it.
    /// Control-half drop is observed and revoked at this actual sample.
    /// # Errors
    /// Reports contention/poison/clock failures while retaining accepted work.
    pub fn take_next(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Option<JointOwnerRequest>, JointExchangeError> {
        let mut custody = self.shared.access()?;
        let mailbox = &mut custody.mailbox;
        let at = self.shared.owner_sample(mailbox, &mut clock)?;
        mailbox.take_next(at).map_err(JointExchangeError::Mailbox)
    }
    /// Stores one exact owner completion with an actual locally serialized sample.
    /// # Errors
    /// Invalid/contended completion cannot erase active custody or overwrite results.
    pub fn complete(
        &mut self,
        completion: JointDeviceCompletion,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), JointExchangeError> {
        let mut custody = self.shared.access()?;
        let mailbox = &mut custody.mailbox;
        let at = self.shared.owner_sample(mailbox, &mut clock)?;
        mailbox
            .complete(completion, at)
            .map_err(JointExchangeError::Mailbox)
    }
    pub(crate) fn check_background_start(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<JointIoAdmission, JointExchangeError> {
        let mut custody = self.shared.access()?;
        let at = self.shared.owner_sample(&mut custody.mailbox, &mut clock)?;
        let allowed = custody
            .mailbox
            .io_allowed(JointOwnerIo::BackgroundRead, at)
            .map_err(JointExchangeError::Mailbox)?
            && !custody.mailbox.has_work()
            && endpoint::feedback_allowed(&mut custody, at, true)
            && self.shared.owner_admitting.load(Ordering::Acquire);
        Ok(if allowed {
            JointIoAdmission::Allowed { sampled_at: at }
        } else {
            JointIoAdmission::Denied { sampled_at: at }
        })
    }
    pub(crate) fn queued_work(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(Timestamp, bool), JointExchangeError> {
        let mut custody = self.shared.access()?;
        let at = self.shared.owner_sample(&mut custody.mailbox, &mut clock)?;
        Ok((at, custody.mailbox.has_work()))
    }
    /// Checks background watchdog-feeding reads using actual sampled control liveness.
    /// Control-half loss denies such traffic without creating a Stop receipt.
    /// # Errors
    /// Reports contention, poison, clock or session validation failure.
    pub fn check_background(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<JointIoAdmission, JointExchangeError> {
        let mut custody = self.shared.access()?;
        let mailbox = &mut custody.mailbox;
        let at = self.shared.owner_sample(mailbox, &mut clock)?;
        let allowed = mailbox
            .io_allowed(JointOwnerIo::BackgroundRead, at)
            .map_err(JointExchangeError::Mailbox)?
            && endpoint::feedback_allowed(&mut custody, at, true)
            && self.shared.owner_admitting.load(Ordering::Acquire);
        Ok(if allowed {
            JointIoAdmission::Allowed { sampled_at: at }
        } else {
            JointIoAdmission::Denied { sampled_at: at }
        })
    }
    /// Samples and checks exact custody/liveness inside one short critical section.
    /// The result must be used for the immediate native operation outside the lock.
    /// Queued Stop denies unstarted motion; started framing retains its obligation.
    /// This does not consume the permit, certify timing or prove feedback safety.
    /// # Errors
    /// Reports contention, poison, clock or request/session binding failure.
    pub fn check_io(
        &mut self,
        command: JointCommandEvidence,
        handoff: JointOwnerHandoff,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<JointIoAdmission, JointExchangeError> {
        let mut custody = self.shared.access()?;
        let mailbox = &mut custody.mailbox;
        let at = self.shared.owner_sample(mailbox, &mut clock)?;
        let allowed = mailbox
            .io_allowed_for(command, at)
            .map_err(JointExchangeError::Mailbox)?
            && !(handoff == JointOwnerHandoff::Unstarted
                && command.action() != JointAction::Stop
                && mailbox.stop_pending())
            && (command.action() == JointAction::Stop
                || endpoint::feedback_allowed(&mut custody, at, false))
            && self.shared.owner_admitting.load(Ordering::Acquire);
        Ok(if allowed {
            JointIoAdmission::Allowed { sampled_at: at }
        } else {
            JointIoAdmission::Denied { sampled_at: at }
        })
    }
}
impl Drop for JointControlExchange {
    fn drop(&mut self) {
        self.shared.control_alive.store(false, Ordering::Release);
    }
}
impl Drop for JointIoExchange {
    fn drop(&mut self) {
        self.close_admission();
        self.shared.owner_alive.store(false, Ordering::Release);
    }
}
/// Actual native executor handoff state, supplied only by the trusted I/O owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointOwnerHandoff {
    /// No physical byte offer has consumed dispatch authorization yet.
    Unstarted,
    /// Native handoff began; queued Stop cannot undo that transaction.
    Started,
}
/// Owner gate result at an actual locally serialized clock sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointIoAdmission {
    /// Exact active request may continue under its separate native limits.
    Allowed {
        /// Actual local sample, not a dispatch receipt.
        sampled_at: Timestamp,
    },
    /// Progress must close without further native activity or invented ACK.
    Denied {
        /// Actual detection sample, not proof of a physical stop.
        sampled_at: Timestamp,
    },
}
/// Typed nonwaiting exchange rejection; contention never accepts new work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointExchangeError {
    /// Another bounded operation owns access; no wait/retry occurs here.
    Contended,
    /// A panic poisoned shared custody; no automatic recovery is allowed.
    Poisoned,
    /// I/O-owner half disappeared; incomplete accepted outcomes remain uncertain.
    Closed,
    /// Actual clock query failed, closing the supervised session at its last anchor.
    Clock(TimeError),
    /// Fixed-storage, session or evidence validation rejected this operation.
    Mailbox(JointMailboxError),
}
impl fmt::Display for JointExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint owner exchange: {self:?}")
    }
}
impl Error for JointExchangeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            Self::Mailbox(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;

#[path = "endpoint.rs"]
mod endpoint;
pub use endpoint::{
    JointCachedFeedback, JointEndpointError, JointExchangeDevice, JointFeedbackError,
};
