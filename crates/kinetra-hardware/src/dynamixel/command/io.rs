//! One-operation native I/O progression without a response wait or raw handle API.
use super::{Xl330WriteError, Xl330WriteTransaction};
use crate::{
    JointExchangeError, JointIoAdmission, JointIoExchange, JointMailboxError, JointOwnerHandoff,
    JointOwnerMailbox,
};
use kinetra_core::{DeviceDispatchAck, SessionId, TimeError, Timestamp};
use std::{
    cell::Cell,
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Fixed first-fault classification; native error details remain on the failing call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330IoFault {
    /// Trusted owner detected control-authority loss and stopped further bus activity.
    AuthorityLost,
    /// Local clock sampling failed after zero or more physical bytes.
    Clock,
    /// Native transport failed; effects may exceed the known transferred prefix.
    Transport(io::ErrorKind),
    /// Native quiet boundary saw residual input; it cannot be assigned to a new request.
    UnexpectedInput {
        /// Bounded bytes observed, never a discarded/resynchronized ACK.
        bytes: usize,
    },
    /// Token, progress, clock coherence, deadline or status was rejected.
    Transaction(Xl330WriteError),
}

/// Owns one commissioned transport and one unique permitted write transaction.
/// No transport handle is exposed or returned, including after ACK or failure.
/// This is a native transaction executor, not a ready joint device or scheduler.
/// A successful transaction may be followed through `begin_next_with_exchange`;
/// no transport handle escapes and no failed session can be restarted.
///
/// `T` must be independently configured/qualified nonblocking and exclusively
/// owned by the actuator process. `Read`/`Write` alone cannot prove those facts;
/// wrapping a blocking stream does not make it safe for a control thread. Call
/// from the dedicated I/O owner, never synchronously await responses in control.
/// Each poll performs at most one native write/read, never flush/drain/retry.
/// Read `WouldBlock` can remain pending inside the original ACK window. Any write
/// error, including `WouldBlock`/`Interrupted`, closes without resending bytes.
/// Owner commissioning, response freshness, session watchdog and reserved Stop
/// admission remain external requirements. Drop closes owned native resources;
/// generic transport destruction is not a certified physical stop.
pub struct Xl330WriteIo<T> {
    transport: T,
    transaction: Xl330WriteTransaction,
    receive: [u8; 128],
    fault: Option<Xl330IoFault>,
    completed: bool,
    native_anchor: Timestamp,
    exchange_session: Option<SessionId>,
}
impl<T: Read + Write> Xl330WriteIo<T> {
    /// Takes custody of the transport before any byte offer or token consumption.
    /// # Errors
    /// Rejects an already offered, progressed, faulted or completed transaction.
    pub fn new(transport: T, transaction: Xl330WriteTransaction) -> Result<Self, Xl330WriteError> {
        if transaction.closed
            || transaction.offered
            || transaction.permitted.is_none()
            || transaction.written != 0
        {
            return Err(transaction.fault.unwrap_or(Xl330WriteError::Sequence));
        }
        let native_anchor = transaction.last_verified_at();
        Ok(Self {
            transport,
            transaction,
            receive: [0; 128],
            fault: None,
            completed: false,
            native_anchor,
            exchange_session: None,
        })
    }
    pub(super) fn retain_anchor(&mut self, at: Timestamp) -> Result<(), Xl330WriteError> {
        if self.native_anchor.checked_duration_since(at).is_err() {
            at.checked_duration_since(self.native_anchor)
                .map_err(Xl330WriteError::Clock)?;
            self.native_anchor = at;
        }
        Ok(())
    }
    pub(super) fn into_successful_transport(self) -> Option<T> {
        if self.completed && self.fault.is_none() {
            Some(self.transport)
        } else {
            None
        }
    }
    pub(super) fn command(&self) -> kinetra_core::JointCommandEvidence {
        self.transaction.command
    }
    /// Returns the immutable first fault without native I/O or clock sampling.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330IoFault> {
        self.fault
    }
    /// Returns only the transferred prefix actually reported by the transport.
    #[must_use]
    pub const fn bytes_written(&self) -> usize {
        self.transaction.bytes_written()
    }
    /// Returns the active/failed token's actual pre-offer handoff sample.
    /// This is neither kernel completion time nor proof of bytes/physical outcome.
    /// Before authorization and after successful ACK it is None; an ACK retains
    /// its own dispatch sample. Native errors may have unreported effects even
    /// when the known write prefix is zero. No sampling or native I/O occurs.
    #[must_use]
    pub fn handoff_at(&self) -> Option<Timestamp> {
        self.transaction
            .dispatched
            .as_ref()
            .map(kinetra_core::DispatchableAction::dispatched_at)
    }
    /// Returns the last qualified local time anchor, not an inferred fault time.
    #[must_use]
    pub const fn last_verified_at(&self) -> Timestamp {
        self.native_anchor
    }
    /// Permanently isolates an unfinished transaction after control-authority loss.
    /// Retains actual reported bytes and the last verified local clock anchor;
    /// performs no native I/O, timestamp invention or implicit Stop write.
    /// Completed ACK evidence and any earlier fault remain unchanged.
    pub fn abort_for_authority_loss(&mut self) {
        if !self.completed {
            self.fail(Xl330IoFault::AuthorityLost);
        }
    }
    fn fail(&mut self, fault: Xl330IoFault) {
        if self.fault.is_none() {
            self.fault = Some(fault);
        }
        self.transaction.abort();
    }
    fn clock<E: Error + 'static>(
        &mut self,
        sample: &mut impl FnMut() -> Result<Timestamp, E>,
        is_clock_error: fn(&E) -> bool,
    ) -> Result<Timestamp, Xl330IoError<E>> {
        sample().map_err(|error| {
            if is_clock_error(&error) {
                self.fail(Xl330IoFault::Clock);
                Xl330IoError::Clock(error)
            } else {
                self.abort_for_authority_loss();
                Xl330IoError::Authority(error)
            }
        })
    }
    fn sample_at<E: Error + 'static>(&mut self, at: Timestamp) -> Result<(), Xl330IoError<E>> {
        let coherent = at
            .checked_duration_since(self.native_anchor)
            .map_err(Xl330WriteError::Clock);
        self.checked(coherent)?;
        let coherent = self.transaction.sample(at);
        self.checked(coherent)?;
        self.native_anchor = at;
        Ok(())
    }
    fn checked<E: Error + 'static, V>(
        &mut self,
        result: Result<V, Xl330WriteError>,
    ) -> Result<V, Xl330IoError<E>> {
        result.map_err(|error| {
            self.fail(Xl330IoFault::Transaction(error));
            Xl330IoError::Transaction(error)
        })
    }
    fn transport_error<E: Error + 'static>(&mut self, error: io::Error) -> Xl330IoError<E> {
        self.fail(Xl330IoFault::Transport(error.kind()));
        Xl330IoError::Transport(error)
    }
    /// Advances by at most one native operation and two actual clock samples.
    /// This primitive has no authority gate; native owner assembly should use
    /// `poll_guarded` to bind its control-session liveness check.
    /// Returns one register-acceptance ACK, never a verified physical outcome.
    /// `sample` must query the actual local execution clock immediately when called.
    /// Positive write counts are retained before the fallible post-return sample.
    /// # Errors
    /// Permanently closes on native, clock, token, ordering, deadline or status
    /// failure. Later calls return Closed without touching transport or clock.
    pub fn poll<E: Error + 'static>(
        &mut self,
        mut sample: impl FnMut() -> Result<Timestamp, E>,
    ) -> Result<Option<DeviceDispatchAck>, Xl330IoError<E>> {
        self.advance(&mut sample, &mut |_| Ok(true), |_| true)
    }
    /// Advances with a trusted bounded authority check before and after native I/O.
    /// `authority` must check the exact active request/session at the supplied
    /// actual sample without I/O, allocation, waits or renewing its lease.
    /// A false result or gate error permanently closes the executor. Reported
    /// write progress is retained before post-return sampling/checking; rejected
    /// post-read authority cannot manufacture an ACK. This does not certify
    /// native custody/timing, or make a blocking transport safe for control.
    /// # Errors
    /// Includes the ordinary poll failures plus authority denial/source errors.
    /// Later calls touch neither transport, clock nor authority callback.
    pub fn poll_guarded<E: Error + 'static>(
        &mut self,
        mut sample: impl FnMut() -> Result<Timestamp, E>,
        mut authority: impl FnMut(Timestamp) -> Result<bool, E>,
    ) -> Result<Option<DeviceDispatchAck>, Xl330IoError<E>> {
        self.advance(&mut sample, &mut authority, |_| true)
    }
    /// Advances with this transaction's exact owner request and session gate.
    /// Derives ordinary versus reserved Stop from retained typed command evidence;
    /// callers cannot accidentally select another lane or compare only action ID.
    /// Still requires independent physical commissioning, feedback guarding and
    /// qualified nonblocking sole transport custody on the dedicated I/O owner.
    /// # Errors
    /// Rejects wrong active evidence, absent supervision, authority loss, native
    /// errors or incoherent clock/window; closes without retry or fabricated ACK.
    pub fn poll_with_owner(
        &mut self,
        owner: &mut JointOwnerMailbox,
        mut sample: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Option<DeviceDispatchAck>, Xl330IoError<JointMailboxError>> {
        let command = self.transaction.command;
        let unstarted_motion = command.action() != kinetra_core::JointAction::Stop
            && self.transaction.dispatched.is_none();
        let result = self.poll_guarded(
            || sample().map_err(JointMailboxError::Clock),
            |at| {
                let allowed = owner.io_allowed_for(command, at)?;
                Ok(allowed && !(unstarted_motion && owner.stop_pending()))
            },
        );
        if let Err(
            Xl330IoError::Clock(JointMailboxError::Clock(error))
            | Xl330IoError::Transaction(Xl330WriteError::Clock(error)),
        ) = &result
        {
            owner.clock_failed(*error);
        }
        result
    }
    /// Advances through the exact cross-thread owner gate without holding shared
    /// custody across a native read/write. Each actual clock query and gate run
    /// inside one nonwaiting exchange operation; its guard drops before I/O.
    /// Handoff state comes from this transaction, never from the caller. A queued
    /// Stop prevents the first motion offer but cannot undo an already started
    /// frame. Control loss, contention or poison permanently isolate this pump;
    /// reported positive prefixes remain physically uncertain, never resent.
    /// Clock callbacks must be bounded local queries, with no device I/O/waits.
    /// Requires qualified sole native custody and independent feedback safety.
    /// # Errors
    /// Preserves typed exchange failures; contention/identity failures are
    /// authority errors, actual clock failures are clock errors. Neither fabricates
    /// a completion. The owner must separately retain/report the resulting outcome.
    pub fn poll_with_exchange(
        &mut self,
        owner: &mut JointIoExchange,
        mut sample: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Option<DeviceDispatchAck>, Xl330IoError<JointExchangeError>> {
        if self.fault.is_some() || self.completed {
            return Err(Xl330IoError::Closed);
        }
        let session = owner.session_id();
        if self
            .exchange_session
            .is_some_and(|previous| previous != session)
        {
            self.abort_for_authority_loss();
            return Err(Xl330IoError::Authority(JointExchangeError::Mailbox(
                JointMailboxError::SessionIdentity,
            )));
        }
        self.exchange_session = Some(session);
        let command = self.transaction.command;
        let handoff = Cell::new(if self.transaction.dispatched.is_some() {
            JointOwnerHandoff::Started
        } else {
            JointOwnerHandoff::Unstarted
        });
        let allowed = Cell::new(false);
        self.advance(
            &mut || {
                let admission = owner.check_io(command, handoff.get(), &mut sample)?;
                // A second sample in this poll occurs only after a native offer.
                handoff.set(JointOwnerHandoff::Started);
                match admission {
                    JointIoAdmission::Allowed { sampled_at } => {
                        allowed.set(true);
                        Ok(sampled_at)
                    }
                    JointIoAdmission::Denied { sampled_at } => {
                        allowed.set(false);
                        Ok(sampled_at)
                    }
                }
            },
            &mut |_| Ok(allowed.get()),
            |error| {
                matches!(
                    error,
                    JointExchangeError::Clock(_)
                        | JointExchangeError::Mailbox(JointMailboxError::Clock(_))
                )
            },
        )
    }
    /// Begins the next unique transaction while retaining the same sole transport.
    /// Requires the previous register ACK, a different action ID, unchanged profile/
    /// ACK bound and exact new active exchange custody;
    /// the mailbox cannot take that new request until the prior completion settles.
    /// One native quiet read rejects any residual/unsolicited bytes without drain,
    /// resynchronization, retry or reconnection. Only `WouldBlock` establishes this
    /// instantaneous software quiet check; it cannot prove absence of a later
    /// duplicated response. Physical status freshness still requires qualification.
    /// Both actual local samples and request gates occur outside native I/O.
    /// This method is only for the trusted native owner, never a control callback.
    /// # Errors
    /// A faulted/unfinished executor cannot restart. Wrong mapping, non-pristine
    /// transaction, authority/clock/native failure or unexpected bytes permanently
    /// isolate the retained transport. No permit is dispatched by the quiet check.
    pub fn begin_next_with_exchange(
        &mut self,
        transaction: Xl330WriteTransaction,
        owner: &mut JointIoExchange,
        mut sample: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330IoError<JointExchangeError>> {
        if self.fault.is_some() {
            return Err(Xl330IoError::Closed);
        }
        if !self.completed {
            return Err(Xl330IoError::Busy);
        }
        if self.exchange_session != Some(owner.session_id()) {
            self.fail(Xl330IoFault::AuthorityLost);
            return Err(Xl330IoError::Authority(JointExchangeError::Mailbox(
                JointMailboxError::SessionIdentity,
            )));
        }
        let same_mapping = transaction.device == self.transaction.device
            && transaction.packet[4] == self.transaction.packet[4]
            && transaction.profile == self.transaction.profile
            && transaction.ack_timeout == self.transaction.ack_timeout
            && transaction.action_id != self.transaction.action_id;
        let pristine = !transaction.closed
            && !transaction.offered
            && transaction.permitted.is_some()
            && transaction.written == 0;
        self.transaction = transaction;
        self.completed = false;
        self.receive.fill(0);
        if !same_mapping {
            self.fail(Xl330IoFault::Transaction(Xl330WriteError::Identity));
            return Err(Xl330IoError::Transaction(Xl330WriteError::Identity));
        }
        if !pristine {
            self.fail(Xl330IoFault::Transaction(Xl330WriteError::Sequence));
            return Err(Xl330IoError::Transaction(Xl330WriteError::Sequence));
        }
        self.quiet_before_first(owner, &mut sample)
    }
    pub(super) fn quiet_before_first(
        &mut self,
        owner: &mut JointIoExchange,
        mut sample: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330IoError<JointExchangeError>> {
        if self.fault.is_some() || self.completed || self.transaction.written != 0 {
            return Err(Xl330IoError::Closed);
        }
        let session = owner.session_id();
        if self
            .exchange_session
            .is_some_and(|previous| previous != session)
        {
            self.abort_for_authority_loss();
            return Err(Xl330IoError::Authority(JointExchangeError::Mailbox(
                JointMailboxError::SessionIdentity,
            )));
        }
        self.exchange_session = Some(session);
        let before = self.exchange_sample(owner, &mut sample)?;
        self.sample_at(before)?;
        let live = self.transaction.live_write(before);
        self.checked(live)?;
        let count = match self.transport.read(&mut self.receive) {
            Ok(0) => {
                return Err(self.transport_error(io::Error::from(io::ErrorKind::UnexpectedEof)));
            }
            Ok(count) if count <= self.receive.len() => count,
            Ok(_) => return Err(self.transport_error(io::Error::from(io::ErrorKind::InvalidData))),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => 0,
            Err(error) => return Err(self.transport_error(error)),
        };
        // Unexpected input is the first physical failure even if a later clock
        // query would fail. It never becomes an ACK for the new transaction.
        if count != 0 {
            self.fail(Xl330IoFault::UnexpectedInput { bytes: count });
            return Err(Xl330IoError::UnexpectedInput { bytes: count });
        }
        let after = self.exchange_sample(owner, &mut sample)?;
        self.sample_at(after)?;
        let live = self.transaction.live_write(after);
        self.checked(live)?;
        Ok(())
    }
    fn exchange_sample(
        &mut self,
        owner: &mut JointIoExchange,
        sample: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Timestamp, Xl330IoError<JointExchangeError>> {
        match owner.check_io(
            self.transaction.command,
            JointOwnerHandoff::Unstarted,
            sample,
        ) {
            Ok(JointIoAdmission::Allowed { sampled_at }) => Ok(sampled_at),
            Ok(JointIoAdmission::Denied { .. }) => {
                self.abort_for_authority_loss();
                Err(Xl330IoError::AuthorityLost)
            }
            Err(error) => {
                if matches!(
                    error,
                    JointExchangeError::Clock(_)
                        | JointExchangeError::Mailbox(JointMailboxError::Clock(_))
                ) {
                    self.fail(Xl330IoFault::Clock);
                    Err(Xl330IoError::Clock(error))
                } else {
                    self.abort_for_authority_loss();
                    Err(Xl330IoError::Authority(error))
                }
            }
        }
    }
    fn authority<E: Error + 'static>(
        &mut self,
        at: Timestamp,
        gate: &mut impl FnMut(Timestamp) -> Result<bool, E>,
    ) -> Result<(), Xl330IoError<E>> {
        match gate(at) {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.abort_for_authority_loss();
                Err(Xl330IoError::AuthorityLost)
            }
            Err(error) => {
                self.abort_for_authority_loss();
                Err(Xl330IoError::Authority(error))
            }
        }
    }
    fn advance<E: Error + 'static>(
        &mut self,
        sample: &mut impl FnMut() -> Result<Timestamp, E>,
        authority: &mut impl FnMut(Timestamp) -> Result<bool, E>,
        is_clock_error: fn(&E) -> bool,
    ) -> Result<Option<DeviceDispatchAck>, Xl330IoError<E>> {
        if self.fault.is_some() || self.completed {
            return Err(Xl330IoError::Closed);
        }
        let before = self.clock(sample, is_clock_error)?;
        self.sample_at(before)?;
        self.authority(before, authority)?;
        if self.transaction.bytes_written() < 16 {
            let packet = self.transaction.write_bytes(before);
            // Keep the packet borrow inside this scope; it cannot escape the pump.
            let transferred = match packet {
                Ok(packet) => self.transport.write(packet),
                Err(error) => {
                    self.fail(Xl330IoFault::Transaction(error));
                    return Err(Xl330IoError::Transaction(error));
                }
            };
            let count = transferred.map_err(|error| self.transport_error(error))?;
            let progress = self.transaction.retain_progress(count);
            self.checked(progress)?;
            let after = self.clock(sample, is_clock_error)?;
            self.sample_at(after)?;
            let live = self.transaction.live_write(after);
            self.checked(live)?;
            self.authority(after, authority)?;
            return Ok(None);
        }
        let ready = self.transaction.push_status(&[], before);
        self.checked(ready)?;
        let count = match self.transport.read(&mut self.receive) {
            Ok(0) => {
                return Err(self.transport_error(io::Error::from(io::ErrorKind::UnexpectedEof)));
            }
            Ok(count) if count <= self.receive.len() => count,
            Ok(_) => return Err(self.transport_error(io::Error::from(io::ErrorKind::InvalidData))),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => 0,
            Err(error) => return Err(self.transport_error(error)),
        };
        let after = self.clock(sample, is_clock_error)?;
        self.sample_at(after)?;
        self.authority(after, authority)?;
        let status = self.transaction.push_status(&self.receive[..count], after);
        let ack = self.checked(status)?;
        if ack.is_some() {
            self.completed = true;
        }
        Ok(ack)
    }
}

/// Typed native execution failure retaining the original source on its first call.
#[derive(Debug)]
pub enum Xl330IoError<E: Error + 'static> {
    /// Trusted authority gate denied progress; known physical effects are retained.
    AuthorityLost,
    /// Trusted authority gate failed with its original source.
    Authority(E),
    /// The first clock sampling failure; no failure timestamp is invented.
    Clock(E),
    /// Native error may leave uncertain physical effects.
    Transport(io::Error),
    /// Native quiet boundary observed unassignable residual/unsolicited bytes.
    UnexpectedInput {
        /// Actual bounded read count, not successful response evidence.
        bytes: usize,
    },
    /// Transaction validation permanently rejected further dispatch/ACK.
    Transaction(Xl330WriteError),
    /// A new transaction cannot replace the still unfinished current transaction.
    Busy,
    /// Completed or faulted executor cannot be polled again.
    Closed,
}
impl<E: Error + 'static> fmt::Display for Xl330IoError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AuthorityLost => f.write_str("XL330 control authority lost"),
            Self::Authority(error) => write!(f, "XL330 authority gate: {error}"),
            Self::Clock(error) => write!(f, "XL330 native clock: {error}"),
            Self::Transport(error) => write!(f, "XL330 native transport: {error}"),
            Self::UnexpectedInput { bytes } => write!(f, "XL330 residual input: {bytes} bytes"),
            Self::Transaction(error) => error.fmt(f),
            Self::Busy => f.write_str("XL330 native transaction is still unfinished"),
            Self::Closed => f.write_str("XL330 native transaction is closed"),
        }
    }
}
impl<E: Error + 'static> Error for Xl330IoError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Authority(e) | Self::Clock(e) => Some(e),
            Self::Transport(e) => Some(e),
            Self::Transaction(e) => Some(e),
            Self::AuthorityLost | Self::Busy | Self::Closed | Self::UnexpectedInput { .. } => None,
        }
    }
}
