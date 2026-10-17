//! Mandatory native serial readback and locally gated resource handoff.
use super::{
    Xl330OwnerError, Xl330OwnerIo, Xl330OwnerPreflightCause, Xl330OwnerPreflightError,
    Xl330OwnerPreflightEvidence, Xl330OwnerPreflightFault, Xl330OwnerProgress,
};
use crate::{
    DynamixelId, JointIoAdmission, JointIoExchange, Xl330PreflightStep, Xl330Profile,
    Xl330SerialError, Xl330SerialTransport, Xl330WriteError,
};
use kinetra_core::{ClockKind, DeviceId, EventId, TimeError, Timestamp};
use std::{error::Error, fmt, path::Path, time::Duration};

/// Reviewed profile and finite native startup/ACK windows; no physical qualification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330SerialStartupConfig {
    profile: Xl330Profile,
    ack_timeout: Duration,
    budget: Duration,
    transaction_timeout: Duration,
}
impl Xl330SerialStartupConfig {
    /// Validates positive nanosecond-representable ACK, total and per-read windows.
    /// The total window starts at the actual pre-open gate and also bounds final
    /// resource handoff; configuration and completed polls never renew it.
    /// The per-read timeout is capped by that original deadline at each offer.
    /// # Errors
    /// Rejects zero or durations exceeding the timestamp representation before I/O.
    pub fn new(
        profile: Xl330Profile,
        ack_timeout: Duration,
        budget: Duration,
        transaction_timeout: Duration,
    ) -> Result<Self, Xl330SerialStartupError> {
        if [ack_timeout, budget, transaction_timeout]
            .into_iter()
            .any(|d| d.is_zero() || u64::try_from(d.as_nanos()).is_err())
        {
            return Err(Xl330SerialStartupError::Configuration);
        }
        Ok(Self {
            profile,
            ack_timeout,
            budget,
            transaction_timeout,
        })
    }
}
/// Serial startup rejection with original typed source; no implicit retry or readiness.
#[derive(Debug)]
pub enum Xl330SerialStartupError {
    /// A configured window is zero or unrepresentable.
    Configuration,
    /// Original exclusive-open/configuration error.
    Serial(Xl330SerialError),
    /// Original profile, native or ownership-gate failure.
    Owner(Xl330OwnerError),
    /// All seven readbacks have not completed; custody is preserved.
    Incomplete,
    /// Ownership was handed off, settled closed or permanently isolated.
    Closed,
}
impl fmt::Display for Xl330SerialStartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration => f.write_str("invalid XL330 serial startup windows"),
            Self::Serial(e) => e.fmt(f),
            Self::Owner(e) => e.fmt(f),
            Self::Incomplete => f.write_str("XL330 serial readback is incomplete"),
            Self::Closed => f.write_str("XL330 serial startup is closed"),
        }
    }
}
impl Error for Xl330SerialStartupError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Serial(e) => Some(e),
            Self::Owner(e) => Some(e),
            Self::Configuration | Self::Incomplete | Self::Closed => None,
        }
    }
}
/// Original startup readback and actual serialized resource-handoff sample.
/// Neither value establishes torque-on, sensor acquisition, State/Healthy or readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330SerialStartupHandoff {
    /// Historical seven-step readback, device/session and causal inspection event.
    pub readback: Xl330OwnerPreflightEvidence,
    /// Actual final owner gate sample, separate from readback completion time.
    pub handed_off_at: Timestamp,
    /// Original exclusive startup/handoff cutoff; not an actuator permit deadline.
    pub handoff_before: Timestamp,
}

/// Sole public native serial factory, restricted to read-only startup until handoff.
/// No actuator command, feedback reservation, transport borrow or descriptor API
/// is exposed. All seven checks must succeed on this exact retained resource before
/// `try_finish` can hand it to trusted subsequent commissioning/execution assembly.
///
/// Opening and Drop belong outside control/async executor paths. `poll` never waits
/// or retries internally and performs at most one nonblocking native operation.
/// Completed readback remains historical; each attempted handoff rechecks the actual
/// owner session and queued work. Denied/failed gates isolate native admission and
/// preserve accepted custody for failed settlement by later polls. No torque enable,
/// automatic reconnect, State/Healthy publication or physical qualification occurs.
pub struct Xl330SerialStartup {
    owner: Option<Xl330OwnerIo<Xl330SerialTransport>>,
    handoff_anchor: Option<Timestamp>,
    deadline: Timestamp,
}
impl Xl330SerialStartup {
    /// Checks identity/clock/window validity before opening, then reserves mandatory
    /// seven-step preflight with a fresh actual sample after terminal configuration.
    /// Configuration consumes the original pre-open budget; no phase reanchors it.
    /// Configuration never flushes existing bytes; subsequent polls check quiet.
    /// # Errors
    /// Preserves original ownership, clock, configuration and serial-open failures.
    /// Failed construction releases resource custody without issuing device bytes.
    pub fn open(
        path: &Path,
        mut owner: JointIoExchange,
        device: DeviceId,
        id: DynamixelId,
        config: Xl330SerialStartupConfig,
        event: EventId,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Self, Xl330SerialStartupError> {
        if owner.device_id() != device {
            return Err(Xl330SerialStartupError::Serial(
                Xl330SerialError::OwnerConfiguration(Xl330WriteError::Identity),
            ));
        }
        let at = match owner
            .check_background_start(&mut clock)
            .map_err(|e| Xl330SerialStartupError::Owner(Xl330OwnerError::Exchange(e)))?
        {
            JointIoAdmission::Allowed { sampled_at } => sampled_at,
            JointIoAdmission::Denied { .. } => {
                return Err(Xl330SerialStartupError::Owner(Xl330OwnerError::Busy));
            }
        };
        if at.domain().kind() != ClockKind::Monotonic {
            return Err(Xl330SerialStartupError::Configuration);
        }
        let deadline = at.checked_add(config.budget).map_err(|e| {
            Xl330SerialStartupError::Owner(Xl330OwnerError::Preflight(
                Xl330OwnerPreflightError::Check(crate::Xl330PreflightError::Clock(e)),
            ))
        })?;
        let mut actor = Xl330OwnerIo::acquire_serial(
            path,
            owner,
            device,
            id,
            config.profile,
            config.ack_timeout,
        )
        .map_err(Xl330SerialStartupError::Serial)?;
        actor
            .begin_preflight_before(event, deadline, config.transaction_timeout, &mut clock)
            .map_err(Xl330SerialStartupError::Owner)?;
        Ok(Self {
            owner: Some(actor),
            handoff_anchor: None,
            deadline,
        })
    }
    /// Returns the original exclusive startup/handoff cutoff without sampling.
    /// It remains historical after isolation or handoff, and does not limit later
    /// separately permitted execution or establish physical readiness.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.deadline
    }
    /// Returns retained historical readback without native I/O, readiness or handoff.
    #[must_use]
    pub fn readback(&self) -> Option<Xl330OwnerPreflightEvidence> {
        self.owner.as_ref().and_then(|owner| owner.preflight_record)
    }
    /// Returns immutable startup first fault without sampling or native activity.
    #[must_use]
    pub fn fault(&self) -> Option<Xl330OwnerPreflightFault> {
        self.owner.as_ref().and_then(Xl330OwnerIo::preflight_fault)
    }
    /// Advances startup, or failed custody settlement, without actuator bytes.
    /// Complete readback is gated locally and never progresses command execution.
    /// # Errors
    /// Preserves original native/profile/ownership failure; later polls may settle
    /// accepted failed work, but never reset a failed startup or resend native bytes.
    pub fn poll(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330SerialStartupError> {
        let owner = self.owner.as_mut().ok_or(Xl330SerialStartupError::Closed)?;
        if !owner.is_isolated() && owner.preflight_record.is_some() {
            let record = owner
                .preflight_record
                .ok_or(Xl330SerialStartupError::Incomplete)?;
            completion_gate(owner, self.deadline, &mut self.handoff_anchor, &mut clock)
                .map_err(Xl330SerialStartupError::Owner)?;
            return Ok(Xl330OwnerProgress::ProfileReadbackPending {
                event_id: record.event_id,
                completed_at: record.readback.completed_at(),
            });
        }
        owner.poll(clock).map_err(Xl330SerialStartupError::Owner)
    }
    /// Hands off the same resource only after complete readback and a fresh gate.
    /// Returns historical readback and actual handoff time separately. This is an
    /// inspected owner for trusted subsequent commissioning, never automatic readiness.
    /// # Errors
    /// Incomplete/closed rejects before sampling and retains custody. Fresh gate
    /// failure permanently isolates startup; later polls settle accepted work.
    /// A successful handoff is one-shot; this object has no owner afterwards.
    pub fn try_finish(
        &mut self,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<
        (
            Xl330OwnerIo<Xl330SerialTransport>,
            Xl330SerialStartupHandoff,
        ),
        Xl330SerialStartupError,
    > {
        let owner = self.owner.as_mut().ok_or(Xl330SerialStartupError::Closed)?;
        if owner.closed || owner.is_isolated() {
            return Err(Xl330SerialStartupError::Closed);
        }
        if owner.preflight_record.is_none() {
            return Err(Xl330SerialStartupError::Incomplete);
        }
        let at = completion_gate(owner, self.deadline, &mut self.handoff_anchor, &mut clock)
            .map_err(Xl330SerialStartupError::Owner)?;
        let mut owner = self.owner.take().ok_or(Xl330SerialStartupError::Closed)?;
        let record = owner
            .take_preflight()
            .ok_or(Xl330SerialStartupError::Incomplete)?;
        Ok((
            owner,
            Xl330SerialStartupHandoff {
                readback: record,
                handed_off_at: at,
                handoff_before: self.deadline,
            },
        ))
    }
}
enum HandoffGateError {
    Exchange(crate::JointExchangeError),
    CommandQueued,
    Denied,
    Expired,
}
fn completion_gate(
    owner: &mut Xl330OwnerIo<Xl330SerialTransport>,
    deadline: Timestamp,
    anchor: &mut Option<Timestamp>,
    clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
) -> Result<Timestamp, Xl330OwnerError> {
    let record = owner.preflight_record.ok_or(Xl330OwnerError::Busy)?;
    let result = (|| {
        let (at, work) = owner
            .owner
            .queued_work(&mut *clock)
            .map_err(HandoffGateError::Exchange)?;
        *anchor = Some(at);
        if work {
            return Err(HandoffGateError::CommandQueued);
        }
        handoff_live(at, deadline)?;
        let gate = owner
            .owner
            .check_background_start(clock)
            .map_err(HandoffGateError::Exchange)?;
        match gate {
            JointIoAdmission::Allowed { sampled_at } => {
                *anchor = Some(sampled_at);
                handoff_live(sampled_at, deadline)?;
                Ok(sampled_at)
            }
            JointIoAdmission::Denied { sampled_at } => {
                *anchor = Some(sampled_at);
                Err(HandoffGateError::Denied)
            }
        }
    })();
    result.map_err(|failure| {
        let (cause, error) = match failure {
            HandoffGateError::Expired => (
                Xl330OwnerPreflightCause::HandoffExpired,
                Xl330OwnerError::Preflight(Xl330OwnerPreflightError::HandoffExpired),
            ),
            HandoffGateError::Exchange(e) => (
                Xl330OwnerPreflightCause::Handoff(e),
                Xl330OwnerError::Exchange(e),
            ),
            HandoffGateError::CommandQueued => (
                Xl330OwnerPreflightCause::CommandQueued,
                Xl330OwnerError::Preflight(Xl330OwnerPreflightError::CommandQueued),
            ),
            HandoffGateError::Denied => (
                Xl330OwnerPreflightCause::HandoffDenied,
                Xl330OwnerError::Preflight(Xl330OwnerPreflightError::HandoffDenied),
            ),
        };
        owner
            .preflight_fault
            .get_or_insert(Xl330OwnerPreflightFault {
                event_id: record.event_id,
                device_id: record.device_id,
                session_id: record.session_id,
                step: Xl330PreflightStep::FinalTorque,
                cause,
                request_bytes_written: 0,
                first_offer_at: None,
                last_verified_at: anchor.unwrap_or(record.readback.completed_at()),
                completed_steps: record.steps.map(Some),
            });
        owner.owner.close_admission();
        error
    })
}
fn handoff_live(at: Timestamp, deadline: Timestamp) -> Result<(), HandoffGateError> {
    if deadline
        .checked_duration_since(at)
        .is_ok_and(|remaining| !remaining.is_zero())
    {
        Ok(())
    } else {
        Err(HandoffGateError::Expired)
    }
}

#[cfg(test)]
#[path = "owner_serial_startup_tests.rs"]
mod tests;
