//! Read-only profile inspection inside the retained native owner.
use super::{
    DeviceId, Duration, Error, JointIoAdmission, Read, TimeError, Timestamp, Write,
    Xl330OwnerError, Xl330OwnerIo, Xl330OwnerProgress, Xl330ReadError, Xl330ReadFault, Xl330ReadIo,
    fmt,
};
use crate::{Xl330Preflight, Xl330PreflightError, Xl330PreflightEvidence, Xl330PreflightStep};
use kinetra_core::{ClockKind, EventId, SessionId};

/// First native startup rejection, never a physical stopping conclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330OwnerPreflightCause {
    /// The original public serial startup deadline elapsed before resource handoff.
    HandoffExpired,
    /// Original nonwaiting owner gate error after complete readback, before handoff.
    Handoff(crate::JointExchangeError),
    /// Actual owner gate denied handoff after complete readback.
    HandoffDenied,
    /// Original native read, protocol, custody or clock classification.
    Read(Xl330ReadFault),
    /// Original exact installed-profile readback rejection.
    Check(Xl330PreflightError),
    /// Accepted command work arrived before startup qualification completed.
    CommandQueued,
}
/// Immutable startup fault, separate from any actuator command's prefix or ACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OwnerPreflightFault {
    /// Original causal inspection event.
    pub event_id: EventId,
    /// Exact device identity held by the native owner.
    pub device_id: DeviceId,
    /// Exact owner/control incarnation.
    pub session_id: SessionId,
    /// Current/last inspected step; handoff failures occur after the final step.
    pub step: Xl330PreflightStep,
    /// Immutable first cause.
    pub cause: Xl330OwnerPreflightCause,
    /// Reported prefix of this step's READ/PING, never an actuator WRITE.
    pub request_bytes_written: usize,
    /// Original authorized offer of the reported READ/PING, never acceptance.
    /// None for a pre-offer/boundary failure; earlier completed steps can still
    /// retain offers. Zero known prefix does not rule out native watchdog effects.
    pub first_offer_at: Option<Timestamp>,
    /// Last actual qualified local sample; not an inferred failure date.
    pub last_verified_at: Timestamp,
    /// Successfully inspected earlier steps, preserving their original local times.
    pub completed_steps: [Option<Xl330OwnerPreflightStepEvidence>; 7],
}
/// Seven-step readback bound to the same resource and exact owner incarnation.
/// This does not authorize motion, infer acquisition time or establish readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OwnerPreflightEvidence {
    /// Original causal inspection event.
    pub event_id: EventId,
    /// Exact domain device identity.
    pub device_id: DeviceId,
    /// Exact control/owner incarnation retained throughout inspection.
    pub session_id: SessionId,
    /// Original torque-off profile/readback and local reception evidence.
    pub readback: Xl330PreflightEvidence,
    /// All seven actual ordered step records under this event/session.
    pub steps: [Xl330OwnerPreflightStepEvidence; 7],
}
/// Startup progression failure; original native errors remain on the failing call.
#[derive(Debug)]
pub enum Xl330OwnerPreflightError {
    /// The original public serial startup deadline elapsed before resource handoff.
    HandoffExpired,
    /// Actual owner gate denied handoff after complete readback.
    HandoffDenied,
    /// Invalid limits, original profile mismatch, ordering or total window error.
    Check(Xl330PreflightError),
    /// Original native/gate/parser read failure.
    Read(Xl330ReadError),
    /// Queued actuator work cannot execute during unqualified startup.
    CommandQueued,
}
impl fmt::Display for Xl330OwnerPreflightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HandoffExpired => f.write_str("XL330 serial startup handoff deadline elapsed"),
            Self::HandoffDenied => f.write_str("XL330 inspected owner handoff denied"),
            Self::Check(e) => e.fmt(f),
            Self::Read(e) => e.fmt(f),
            Self::CommandQueued => f.write_str("command queued before XL330 startup completed"),
        }
    }
}
impl Error for Xl330OwnerPreflightError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Check(e) => Some(e),
            Self::Read(e) => Some(e),
            Self::CommandQueued | Self::HandoffDenied | Self::HandoffExpired => None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StartupBoundary {
    Pristine,
    Used,
}
enum PreflightWindow {
    Duration(Duration),
    #[cfg(all(
        feature = "xl330-serial",
        any(target_os = "linux", target_os = "macos")
    ))]
    Before(Timestamp),
}

impl PreflightWindow {
    fn resolve(self, at: Timestamp) -> Result<(Duration, Timestamp), Xl330PreflightError> {
        match self {
            PreflightWindow::Duration(budget) => Ok((
                budget,
                at.checked_add(budget).map_err(Xl330PreflightError::Clock)?,
            )),
            #[cfg(all(
                feature = "xl330-serial",
                any(target_os = "linux", target_os = "macos")
            ))]
            PreflightWindow::Before(deadline) => {
                if at.domain() != deadline.domain() {
                    return Err(Xl330PreflightError::Clock(TimeError::ClockDomainMismatch {
                        start: at.domain(),
                        end: deadline.domain(),
                    }));
                }
                let budget = deadline
                    .checked_duration_since(at)
                    .ok()
                    .filter(|remaining| !remaining.is_zero())
                    .ok_or(Xl330PreflightError::Timeout)?;
                Ok((budget, deadline))
            }
        }
    }
}

/// One actual read-only step's local handoff and complete reception evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OwnerPreflightStepEvidence {
    /// Ordered step under its inspection event.
    pub step: Xl330PreflightStep,
    /// Actual first READ/PING byte-offer sample, never sensor acquisition.
    pub first_offer_at: Timestamp,
    /// Actual complete successful status reception sample.
    pub received_at: Timestamp,
    /// Exact reported READ/PING prefix for this completed step.
    pub request_bytes_written: usize,
}

pub(super) struct PreflightIo<T> {
    steps: [Option<Xl330OwnerPreflightStepEvidence>; 7],
    completed: usize,
    read: Option<Xl330ReadIo<T>>,
    check: Xl330Preflight,
    step: Xl330PreflightStep,
    deadline: Timestamp,
    timeout: Duration,
}
impl<T: Read + Write> Xl330OwnerIo<T> {
    /// Reserves one seven-step read-only profile check before any command or read.
    /// The same exclusive native resource remains in this owner throughout.
    /// No I/O occurs here; later polls perform one quiet/read/write operation.
    /// Every step retains the original half-open total budget and has a separate
    /// first-offer response window capped by that original total deadline.
    ///
    /// Completion records torque-off readback only. It does not publish State or
    /// Healthy, infer sensor acquisition time, reset faults, or enable torque.
    /// Subsequent trusted commissioning/encoder lineage, freshness and physical
    /// safety qualification remain necessary before execution readiness.
    /// If command work arrives during startup, this session is isolated and all
    /// accepted custody settles without actuator bytes or fabricated Stop ACK.
    ///
    /// # Errors
    /// Busy/invalid limits preserve custody and perform no I/O. Native failures
    /// permanently isolate admission; no inspection retry or reopen is provided.
    pub fn begin_preflight(
        &mut self,
        event: EventId,
        budget: Duration,
        transaction_timeout: Duration,
        clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330OwnerError> {
        self.begin_preflight_window(
            event,
            PreflightWindow::Duration(budget),
            transaction_timeout,
            clock,
        )
    }
    #[cfg(all(
        feature = "xl330-serial",
        any(target_os = "linux", target_os = "macos")
    ))]
    pub(super) fn begin_preflight_before(
        &mut self,
        event: EventId,
        deadline: Timestamp,
        transaction_timeout: Duration,
        clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330OwnerError> {
        self.begin_preflight_window(
            event,
            PreflightWindow::Before(deadline),
            transaction_timeout,
            clock,
        )
    }
    fn begin_preflight_window(
        &mut self,
        event: EventId,
        window: PreflightWindow,
        transaction_timeout: Duration,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330OwnerError> {
        if self.startup != StartupBoundary::Pristine
            || self.closed
            || self.is_isolated()
            || self.preflight.is_some()
            || self.preflight_record.is_some()
            || self.pump.is_some()
            || self.read.is_some()
            || self.feedback.is_some()
            || self.operational.is_some()
            || self.active
            || self.pending.is_some()
            || self.transport.is_none()
        {
            return Err(Xl330OwnerError::Busy);
        }
        let reject = |e| Xl330OwnerError::Preflight(Xl330OwnerPreflightError::Check(e));
        if matches!(window, PreflightWindow::Duration(d) if d.is_zero())
            || transaction_timeout.is_zero()
        {
            return Err(reject(Xl330PreflightError::Profile));
        }
        let at = match self
            .owner
            .check_background_start(&mut clock)
            .map_err(Xl330OwnerError::Exchange)?
        {
            JointIoAdmission::Allowed { sampled_at } => sampled_at,
            JointIoAdmission::Denied { .. } => return Err(Xl330OwnerError::Busy),
        };
        if at.domain().kind() != ClockKind::Monotonic {
            return Err(reject(Xl330PreflightError::Profile));
        }
        let (budget, deadline) = window.resolve(at).map_err(reject)?;
        let mut check = Xl330Preflight::new(self.id, self.profile, at, budget).map_err(reject)?;
        let request = check.next_request(at).map_err(reject)?;
        let transport = self.transport.take().ok_or(Xl330OwnerError::Busy)?;
        let mut read = Xl330ReadIo::with_request(
            transport,
            self.device,
            request,
            event,
            at,
            transaction_timeout.min(budget),
            Some(deadline),
        )
        .map_err(|error| {
            self.owner.close_admission();
            self.preflight_fault = Some(Xl330OwnerPreflightFault {
                event_id: event,
                device_id: self.device,
                session_id: self.owner.session_id(),
                step: Xl330PreflightStep::InitialTorque,
                cause: Xl330OwnerPreflightCause::Read(Xl330ReadFault::Progress),
                request_bytes_written: 0,
                first_offer_at: None,
                last_verified_at: at,
                completed_steps: [None; 7],
            });
            Xl330OwnerError::Preflight(Xl330OwnerPreflightError::Read(error))
        })?;
        read.require_quiet();
        self.startup = StartupBoundary::Used;
        self.preflight = Some(PreflightIo {
            steps: [None; 7],
            completed: 0,
            read: Some(read),
            check,
            step: Xl330PreflightStep::InitialTorque,
            deadline,
            timeout: transaction_timeout,
        });
        Ok(())
    }
    /// Returns immutable first startup rejection without sampling or native I/O.
    #[must_use]
    pub const fn preflight_fault(&self) -> Option<Xl330OwnerPreflightFault> {
        self.preflight_fault
    }
    /// Takes the original readback record once, without readiness promotion or I/O.
    /// Taking this record does not change profile, health, torque or resource custody.
    #[must_use]
    pub fn take_preflight(&mut self) -> Option<Xl330OwnerPreflightEvidence> {
        self.preflight_record.take()
    }

    pub(super) fn poll_preflight(
        &mut self,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        let check = self.preflight.as_mut().ok_or(Xl330OwnerError::Busy)?;
        let read = check.read.as_ref().ok_or(Xl330OwnerError::Busy)?;
        let mut fault = Xl330OwnerPreflightFault {
            event_id: read.event_id(),
            device_id: self.device,
            session_id: self.owner.session_id(),
            step: check.step,
            cause: Xl330OwnerPreflightCause::Read(Xl330ReadFault::Progress),
            request_bytes_written: read.bytes_written(),
            first_offer_at: read.first_offer_at(),
            last_verified_at: read.last_verified_at(),
            completed_steps: check.steps,
        };
        let result = check.poll(&mut self.owner, self.device, clock, &mut fault);
        match result {
            Ok(Some(record)) => {
                self.transport = check
                    .read
                    .take()
                    .and_then(Xl330ReadIo::into_successful_transport);
                self.preflight = None;
                self.preflight_record = Some(record);
                self.quiet_before_write = true;
                Ok(Xl330OwnerProgress::ProfileReadbackPending {
                    event_id: record.event_id,
                    completed_at: record.readback.completed_at(),
                })
            }
            Ok(None) => Ok(Xl330OwnerProgress::CheckingProfile {
                event_id: fault.event_id,
                step: check.step,
                request_bytes_written: check.read.as_ref().map_or(0, Xl330ReadIo::bytes_written),
            }),
            Err(error) => {
                match &error {
                    Xl330OwnerPreflightError::Check(e) => {
                        fault.cause = Xl330OwnerPreflightCause::Check(*e);
                    }
                    Xl330OwnerPreflightError::Read(
                        Xl330ReadError::Limits | Xl330ReadError::Closed,
                    ) => fault.cause = Xl330OwnerPreflightCause::Read(Xl330ReadFault::Progress),
                    _ => {}
                }
                check.check.abort();
                self.preflight_fault.get_or_insert(fault);
                self.owner.close_admission();
                Err(Xl330OwnerError::Preflight(error))
            }
        }
    }
}

#[cfg(test)]
#[path = "owner_preflight_tests.rs"]
mod tests;

impl<T: Read + Write> PreflightIo<T> {
    fn completed_evidence(
        &self,
        event_id: EventId,
        device_id: DeviceId,
        session_id: SessionId,
        readback: Xl330PreflightEvidence,
    ) -> Result<Xl330OwnerPreflightEvidence, Xl330OwnerPreflightError> {
        let [
            Some(initial),
            Some(identity),
            Some(eeprom),
            Some(ram),
            Some(goal),
            Some(feedback),
            Some(final_torque),
        ] = self.steps
        else {
            return Err(Xl330OwnerPreflightError::Check(
                Xl330PreflightError::Sequence,
            ));
        };
        Ok(Xl330OwnerPreflightEvidence {
            event_id,
            device_id,
            session_id,
            readback,
            steps: [initial, identity, eeprom, ram, goal, feedback, final_torque],
        })
    }
    fn poll(
        &mut self,
        owner: &mut crate::JointIoExchange,
        device: DeviceId,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
        fault: &mut Xl330OwnerPreflightFault,
    ) -> Result<Option<Xl330OwnerPreflightEvidence>, Xl330OwnerPreflightError> {
        let (at, work) = owner.queued_work(&mut *clock).map_err(|e| {
            fault.cause = Xl330OwnerPreflightCause::Read(Xl330ReadFault::Exchange(e));
            Xl330OwnerPreflightError::Read(Xl330ReadError::Fault(Xl330ReadFault::Exchange(e)))
        })?;
        fault.last_verified_at = at;
        if work {
            fault.cause = Xl330OwnerPreflightCause::CommandQueued;
            return Err(Xl330OwnerPreflightError::CommandQueued);
        }
        let read = self
            .read
            .as_mut()
            .ok_or(Xl330OwnerPreflightError::Read(Xl330ReadError::Closed))?;
        let reply = read.poll_status(owner, &mut *clock).map_err(|e| {
            fault.cause =
                Xl330OwnerPreflightCause::Read(read.fault().unwrap_or(Xl330ReadFault::Progress));
            fault.request_bytes_written = read.bytes_written();
            fault.first_offer_at = read.first_offer_at();
            // Both anchors are actual qualified samples. A failed native gate
            // cannot erase the earlier-in-this-poll queued-work sample or supply
            // an invented timestamp of its own.
            let native_anchor = read.last_verified_at();
            if native_anchor
                .checked_duration_since(fault.last_verified_at)
                .is_ok()
            {
                fault.last_verified_at = native_anchor;
            }
            Xl330OwnerPreflightError::Read(e)
        })?;
        let Some(reply) = reply else {
            return Ok(None);
        };
        fault.last_verified_at = reply.received_at;
        fault.request_bytes_written = read.bytes_written();
        fault.first_offer_at = read.first_offer_at();
        let record = self
            .check
            .accept(&reply.status, reply.received_at)
            .map_err(|e| {
                fault.cause = Xl330OwnerPreflightCause::Check(e);
                Xl330OwnerPreflightError::Check(e)
            })?;
        let slot = self
            .steps
            .get_mut(self.completed)
            .ok_or(Xl330OwnerPreflightError::Check(
                Xl330PreflightError::Sequence,
            ))?;
        *slot = Some(Xl330OwnerPreflightStepEvidence {
            step: self.step,
            first_offer_at: reply.first_offer_at,
            received_at: reply.received_at,
            request_bytes_written: read.bytes_written(),
        });
        self.completed += 1;
        fault.completed_steps = self.steps;
        if let Some(readback) = record {
            let event = read.event_id();
            return self
                .completed_evidence(event, device, owner.session_id(), readback)
                .map(Some);
        }
        let event = read.event_id();
        self.next_read(device, event, reply.received_at)?;
        Ok(None)
    }
    fn next_read(
        &mut self,
        device: DeviceId,
        event: EventId,
        at: Timestamp,
    ) -> Result<(), Xl330OwnerPreflightError> {
        let request = self
            .check
            .next_request(at)
            .map_err(Xl330OwnerPreflightError::Check)?;
        let remaining = self
            .deadline
            .checked_duration_since(at)
            .map_err(|e| Xl330OwnerPreflightError::Check(Xl330PreflightError::Clock(e)))?;
        let transport = self
            .read
            .take()
            .and_then(Xl330ReadIo::into_successful_transport)
            .ok_or(Xl330OwnerPreflightError::Read(Xl330ReadError::Closed))?;
        let mut next = Xl330ReadIo::with_request(
            transport,
            device,
            request,
            event,
            at,
            self.timeout.min(remaining),
            Some(self.deadline),
        )
        .map_err(Xl330OwnerPreflightError::Read)?;
        next.require_quiet();
        self.step = self.check.step().ok_or(Xl330OwnerPreflightError::Check(
            Xl330PreflightError::Sequence,
        ))?;
        self.read = Some(next);
        Ok(())
    }
}
