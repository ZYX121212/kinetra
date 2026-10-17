//! Fixed owner-side admission, reserved Stop and completion storage.
use kinetra_core::{
    ClockKind, DeviceId, JointAction, JointCommandEvidence, JointCommandEvidenceError,
    JointDeviceCompletion, JointDeviceFailure, PermittedAction, SessionId, TimeError, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Unique queued request transferred only to the trusted actuator owner.
/// Taking custody does not authorize a physical write: the owner must recheck
/// the retained cutoff and consume the permit at actual native handoff.
pub struct JointOwnerRequest {
    permitted: PermittedAction<JointAction>,
    cutoff: Timestamp,
    evidence_record: JointCommandEvidence,
    taken_at: Timestamp,
}
impl JointOwnerRequest {
    /// Returns the retained command and causal evidence without device authority.
    #[must_use]
    pub fn evidence(&self) -> JointCommandEvidence {
        self.evidence_record
    }
    /// Returns the actual serialized owner take sample; taking is not dispatch.
    #[must_use]
    pub const fn taken_at(&self) -> Timestamp {
        self.taken_at
    }
    /// Transfers the unique token and retained deadline to the owner executor.
    #[must_use]
    pub fn into_parts(self) -> (PermittedAction<JointAction>, Timestamp) {
        (self.permitted, self.cutoff)
    }
}

#[derive(Clone, Copy)]
struct Active {
    command: JointCommandEvidence,
    taken_at: Timestamp,
    lane: usize,
}

/// Two fixed admission lanes and two independently reserved completion slots.
/// Submission and completion polling perform no device I/O, allocation or waits.
/// One ordinary request is accepted; a distinct Stop slot remains available
/// while ordinary work or its completion is occupied. Stop admission suppresses
/// queued motion and advances a watermark that forbids older velocity tokens.
/// A request already taken by the owner is not retroactively superseded.
///
/// This owner-side storage is not a thread-safe channel or a `JointDevice`.
/// The actuator process must assemble nonblocking control/owner exchange, session
/// liveness, final feedback guards and native execution. No clock failure can
/// invent a timestamped completion; accepted work remains retained for diagnosis.
pub struct JointOwnerMailbox {
    device: DeviceId,
    queued: [Option<JointOwnerRequest>; 2],
    completions: [Option<JointDeviceCompletion>; 2],
    active: Option<Active>,
    last_at: Timestamp,
    last_stop: Option<Timestamp>,
    session: Option<OwnerSession>,
}
impl JointOwnerMailbox {
    /// Creates unsupervised storage at an actual owner startup sample.
    /// This alone cannot enable native execution; use `with_session` for the
    /// owner-side liveness gate and independently commission the device.
    /// # Errors
    /// Rejects a clock other than a qualified monotonic domain.
    pub fn new(device: DeviceId, initialized_at: Timestamp) -> Result<Self, JointMailboxError> {
        if initialized_at.domain().kind() != ClockKind::Monotonic {
            return Err(JointMailboxError::NonMonotonic);
        }
        Ok(Self {
            device,
            queued: [None, None],
            completions: [None, None],
            active: None,
            last_at: initialized_at,
            last_stop: None,
            session: None,
        })
    }
    /// Creates storage bound to one control-session incarnation and finite silence limit.
    /// The first deadline is startup plus timeout. Heartbeats are sampled locally;
    /// callers cannot supply a future deadline or revive a failed session.
    /// # Errors
    /// Rejects zero timeout, non-monotonic clock or deadline overflow.
    pub fn with_session(
        device: DeviceId,
        initialized_at: Timestamp,
        session_id: SessionId,
        silence: Duration,
    ) -> Result<Self, JointMailboxError> {
        if silence.is_zero() {
            return Err(JointMailboxError::SessionTimeout);
        }
        let mut owner = Self::new(device, initialized_at)?;
        let deadline = initialized_at
            .checked_add(silence)
            .map_err(JointMailboxError::Clock)?;
        owner.session = Some(OwnerSession {
            id: session_id,
            deadline,
            silence,
            heartbeat_at: initialized_at,
            fault: None,
        });
        Ok(owner)
    }
    /// Returns the bound control incarnation, if this storage is supervised.
    #[must_use]
    pub fn session_id(&self) -> Option<SessionId> {
        self.session.as_ref().map(|session| session.id)
    }
    /// Returns the immutable first liveness fault without time sampling or I/O.
    /// An active write is still retained; this snapshot is not a stop receipt.
    #[must_use]
    pub fn session_fault(&self) -> Option<JointOwnerSessionFault> {
        self.session.as_ref().and_then(|session| session.fault)
    }
    /// Renews only the exact live control session at a strictly newer actual sample.
    /// A heartbeat arriving at the old exclusive deadline is too late. Existing
    /// command deadlines are never changed by renewal.
    /// # Errors
    /// Rejects wrong incarnation, unavailable supervision, clock/time faults,
    /// duplicate heartbeat, overflow or a previously closed session.
    pub fn heartbeat(
        &mut self,
        session_id: SessionId,
        at: Timestamp,
    ) -> Result<(), JointMailboxError> {
        self.sample(at)?;
        let session = self
            .session
            .as_mut()
            .ok_or(JointMailboxError::SessionIdentity)?;
        if session.id != session_id {
            return Err(JointMailboxError::SessionIdentity);
        }
        if session.fault.is_some() {
            return Err(JointMailboxError::SessionClosed);
        }
        if !at
            .checked_duration_since(session.heartbeat_at)
            .is_ok_and(|age| !age.is_zero())
        {
            return Err(JointMailboxError::Heartbeat);
        }
        let deadline = at.checked_add(session.silence).map_err(|error| {
            session.fault = Some(JointOwnerSessionFault::Clock {
                last_verified_at: at,
                error,
            });
            JointMailboxError::Clock(error)
        })?;
        session.deadline = deadline;
        session.heartbeat_at = at;
        Ok(())
    }
    /// Explicitly revokes the exact control session without fabricating a Stop.
    /// The first fault is preserved and queued ordinary work receives rejection.
    /// # Errors
    /// Rejects wrong incarnation or incoherent local time.
    pub fn revoke_session(
        &mut self,
        session_id: SessionId,
        at: Timestamp,
    ) -> Result<(), JointMailboxError> {
        self.sample(at)?;
        let session = self
            .session
            .as_mut()
            .ok_or(JointMailboxError::SessionIdentity)?;
        if session.id != session_id {
            return Err(JointMailboxError::SessionIdentity);
        }
        session
            .fault
            .get_or_insert(JointOwnerSessionFault::Revoked { revoked_at: at });
        self.sample(at)
    }
    /// Checks a qualified local sample immediately before owner bus activity.
    /// Motion/ACK progress and background reads stop after authority loss; only
    /// an active uniquely permitted reserved Stop stays eligible. A false result
    /// requires executor abort and uncertainty retention, never automatic retry.
    /// This does not create a permit or prove native timing/custody.
    /// # Errors
    /// Rejects absent session supervision or an incoherent sample.
    pub fn io_allowed(
        &mut self,
        operation: JointOwnerIo,
        at: Timestamp,
    ) -> Result<bool, JointMailboxError> {
        self.sample(at)?;
        let session = self
            .session
            .as_ref()
            .ok_or(JointMailboxError::SessionIdentity)?;
        Ok(match operation {
            JointOwnerIo::ReservedStop => self.active.is_some_and(|active| active.lane == 1),
            JointOwnerIo::Motion => {
                session.fault.is_none() && self.active.is_some_and(|active| active.lane == 0)
            }
            JointOwnerIo::BackgroundRead => session.fault.is_none(),
        })
    }
    /// Checks exact active command binding and session liveness before owner I/O.
    /// Action, complete permit evidence and retained cutoff must match, including
    /// zero Velocity versus explicit Stop. Evidence alone cannot authorize a write.
    /// # Errors
    /// Rejects absent/wrong custody, missing supervision or clock incoherence.
    pub fn io_allowed_for(
        &mut self,
        command: JointCommandEvidence,
        at: Timestamp,
    ) -> Result<bool, JointMailboxError> {
        self.sample(at)?;
        let active = self.active.ok_or(JointMailboxError::NoActive)?;
        if active.command != command {
            return Err(JointMailboxError::RequestIdentity);
        }
        let operation = if command.action() == JointAction::Stop {
            JointOwnerIo::ReservedStop
        } else {
            JointOwnerIo::Motion
        };
        self.io_allowed(operation, at)
    }
    // Used by the native binding only before its first byte offer. A taken
    // request still owns its completion; queued Stop cannot erase that record.
    pub(crate) fn stop_pending(&self) -> bool {
        self.queued[1].is_some()
    }
    // Native clock query/coherence failure has no new trustworthy detection time.
    pub(crate) fn clock_failed(&mut self, error: TimeError) {
        if let Some(session) = &mut self.session {
            session.fault.get_or_insert(JointOwnerSessionFault::Clock {
                last_verified_at: self.last_at,
                error,
            });
        }
    }
    pub(super) fn has_work(&self) -> bool {
        self.active.is_some() || self.queued.iter().any(Option::is_some)
    }
    pub(super) fn sample(&mut self, at: Timestamp) -> Result<(), JointMailboxError> {
        if let Err(error) = at.checked_duration_since(self.last_at) {
            if let Some(session) = &mut self.session {
                session.fault.get_or_insert(JointOwnerSessionFault::Clock {
                    last_verified_at: self.last_at,
                    error,
                });
            }
            return Err(JointMailboxError::Clock(error));
        }
        self.last_at = at;
        if let Some(session) = &mut self.session {
            if !session
                .deadline
                .checked_duration_since(at)
                .is_ok_and(|left| !left.is_zero())
            {
                session
                    .fault
                    .get_or_insert(JointOwnerSessionFault::Expired {
                        deadline: session.deadline,
                        detected_at: at,
                    });
            }
            if session.fault.is_some() {
                if let Some(request) = self.queued[0].take() {
                    self.completions[0] = Some(JointDeviceCompletion::Failed {
                        action_id: request.permitted.action_id(),
                        detected_at: at,
                        reason: JointDeviceFailure::Rejected,
                    });
                }
            }
        }
        Ok(())
    }
    /// Admits one unique token without touching a bus or consuming dispatch use.
    /// The supplied sample is actual local admission time, never a permit time.
    /// # Errors
    /// Rejects wrong identity, invalid/live-window or clock binding, stale motion
    /// after Stop, or occupied storage. An error accepts no new request.
    pub fn submit(
        &mut self,
        permitted: PermittedAction<JointAction>,
        cutoff: Timestamp,
        at: Timestamp,
    ) -> Result<(), JointMailboxError> {
        self.sample(at)?;
        if permitted.scope().device_id() != self.device {
            return Err(JointMailboxError::Identity);
        }
        let evidence = JointCommandEvidence::new(*permitted.action(), permitted.evidence(), cutoff)
            .map_err(JointMailboxError::Command)?;
        at.checked_duration_since(permitted.used_at())
            .map_err(JointMailboxError::Clock)?;
        if !cutoff
            .checked_duration_since(at)
            .is_ok_and(|left| !left.is_zero())
        {
            return Err(JointMailboxError::Expired);
        }
        let id = permitted.action_id();
        let duplicate = self
            .queued
            .iter()
            .flatten()
            .any(|request| request.permitted.action_id() == id)
            || self
                .active
                .is_some_and(|active| active.command.permit().action_id() == id)
            || self
                .completions
                .iter()
                .flatten()
                .any(|completion| match completion {
                    JointDeviceCompletion::Acknowledged(ack) => ack.action_id() == id,
                    JointDeviceCompletion::Failed { action_id, .. }
                    | JointDeviceCompletion::Superseded { action_id, .. } => *action_id == id,
                });
        if duplicate {
            return Err(JointMailboxError::Duplicate);
        }
        let lane = usize::from(*permitted.action() == JointAction::Stop);
        if self.queued[lane].is_some()
            || self.completions[lane].is_some()
            || self.active.is_some_and(|active| active.lane == lane)
        {
            return Err(JointMailboxError::Busy);
        }
        if lane == 0 {
            if self
                .session
                .as_ref()
                .is_some_and(|session| session.fault.is_some())
            {
                return Err(JointMailboxError::SessionClosed);
            }
            if self.queued[1].is_some()
                || self.active.is_some_and(|a| a.lane == 1)
                || self.last_stop.is_some_and(|stop| {
                    !permitted
                        .used_at()
                        .checked_duration_since(stop)
                        .is_ok_and(|age| !age.is_zero())
                })
            {
                return Err(JointMailboxError::Stopped);
            }
        } else {
            if let Some(old) = self.queued[0].take() {
                self.completions[0] = Some(JointDeviceCompletion::Superseded {
                    action_id: old.permitted.action_id(),
                    superseded_at: at,
                });
            }
            self.last_stop = Some(at);
        }
        self.queued[lane] = Some(JointOwnerRequest {
            permitted,
            cutoff,
            evidence_record: evidence,
            taken_at: at,
        });
        Ok(())
    }
    /// Transfers at most one request to the owner, with reserved Stop priority.
    /// Expired requests generate exact failures without any physical write. Work
    /// is bounded to the two fixed slots. Only one taken request may be active.
    /// # Errors
    /// Rejects a foreign/regressed sample without losing queued or active work.
    pub fn take_next(
        &mut self,
        at: Timestamp,
    ) -> Result<Option<JointOwnerRequest>, JointMailboxError> {
        self.sample(at)?;
        if self.active.is_some() {
            return Ok(None);
        }
        for lane in [1, 0] {
            if let Some(mut request) = self.queued[lane].take() {
                if !request
                    .cutoff
                    .checked_duration_since(at)
                    .is_ok_and(|left| !left.is_zero())
                {
                    self.completions[lane] = Some(JointDeviceCompletion::Failed {
                        action_id: request.permitted.action_id(),
                        detected_at: at,
                        reason: JointDeviceFailure::Expired,
                    });
                    continue;
                }
                self.active = Some(Active {
                    command: request.evidence_record,
                    taken_at: at,
                    lane,
                });
                request.taken_at = at;
                return Ok(Some(request));
            }
        }
        Ok(None)
    }
    /// Stores exactly one validated completion for the currently taken request.
    /// ACK proves acceptance only; measured stopping is independently verified.
    /// # Errors
    /// Rejects wrong identity, time, fabricated supersession or an absent active
    /// request without consuming it or overwriting an existing completion.
    pub fn complete(
        &mut self,
        completion: JointDeviceCompletion,
        at: Timestamp,
    ) -> Result<(), JointMailboxError> {
        self.sample(at)?;
        let active = self.active.ok_or(JointMailboxError::NoActive)?;
        let (id, event_at) = match completion {
            JointDeviceCompletion::Acknowledged(ack) => {
                if ack.device_id() != self.device
                    || ack.execution_id() != active.command.permit().subject().execution_id()
                    || ack.intent_id() != active.command.permit().subject().intent_id()
                    || ack
                        .dispatched_at()
                        .checked_duration_since(active.taken_at)
                        .is_err()
                    || !active
                        .command
                        .dispatch_before()
                        .checked_duration_since(ack.dispatched_at())
                        .is_ok_and(|left| !left.is_zero())
                {
                    return Err(JointMailboxError::Completion);
                }
                (ack.action_id(), ack.acknowledged_at())
            }
            JointDeviceCompletion::Failed {
                action_id,
                detected_at,
                ..
            } => (action_id, detected_at),
            JointDeviceCompletion::Superseded { .. } => return Err(JointMailboxError::Completion),
        };
        if id != active.command.permit().action_id()
            || event_at.checked_duration_since(active.taken_at).is_err()
            || at.checked_duration_since(event_at).is_err()
        {
            return Err(JointMailboxError::Completion);
        }
        self.completions[active.lane] = Some(completion);
        self.active = None;
        Ok(())
    }
    /// Polls at most one retained completion without time sampling or I/O.
    /// Ordinary results precede reserved Stop results; neither is overwritten.
    pub fn poll_completion(&mut self) -> Option<JointDeviceCompletion> {
        self.completions[0]
            .take()
            .or_else(|| self.completions[1].take())
    }
    /// Returns the last verified clock anchor, never an inferred failure time.
    #[must_use]
    pub const fn last_verified_at(&self) -> Timestamp {
        self.last_at
    }
}
/// Typed owner-storage admission/completion rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointMailboxError {
    /// No positive finite session silence limit was supplied.
    SessionTimeout,
    /// Missing supervision or a different control-session incarnation.
    SessionIdentity,
    /// A session fault permanently inhibits new ordinary movement.
    SessionClosed,
    /// A heartbeat does not advance its actual local sample.
    Heartbeat,
    /// Owner storage requires an independently qualified monotonic clock.
    NonMonotonic,
    /// Token scope differs from the commissioned device.
    Identity,
    /// Incoherent retained command window.
    Command(JointCommandEvidenceError),
    /// Foreign, regressed or backdated time.
    Clock(TimeError),
    /// No live admission instant remains.
    Expired,
    /// An action identity is already queued, active or retained as completion.
    Duplicate,
    /// A lane's request or completion capacity is occupied.
    Busy,
    /// Stop priority/watermark forbids this velocity admission.
    Stopped,
    /// No taken request can receive completion.
    NoActive,
    /// Native command evidence differs from the exact taken request.
    RequestIdentity,
    /// Completion identity or time does not match the taken request.
    Completion,
}
impl fmt::Display for JointMailboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint owner mailbox: {self:?}")
    }
}
impl Error for JointMailboxError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Command(e) => Some(e),
            Self::Clock(e) => Some(e),
            _ => None,
        }
    }
}

struct OwnerSession {
    id: SessionId,
    deadline: Timestamp,
    silence: Duration,
    heartbeat_at: Timestamp,
    fault: Option<JointOwnerSessionFault>,
}
/// Owner bus operation class; a classification cannot itself grant actuator authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointOwnerIo {
    /// Active ordinary write or its ACK progress.
    Motion,
    /// Background state/read traffic that can feed a device watchdog.
    BackgroundRead,
    /// Active reserved Stop transaction with independent finite authorization.
    ReservedStop,
}
/// Immutable first control-session failure evidence; not a stopping outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointOwnerSessionFault {
    /// The actual sampled detection time reached the exclusive silence deadline.
    Expired {
        /// Original deadline, never inferred failure time.
        deadline: Timestamp,
        /// Actual owner detection sample.
        detected_at: Timestamp,
    },
    /// Explicit trusted control revocation.
    Revoked {
        /// Actual local revocation sample.
        revoked_at: Timestamp,
    },
    /// Clock coherence/overflow failed; no new fault timestamp is invented.
    Clock {
        /// Last verified local anchor.
        last_verified_at: Timestamp,
        /// Original typed clock rejection.
        error: TimeError,
    },
}
