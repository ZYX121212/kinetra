//! Operational read evidence within the same exclusive bounded owner.
use super::{
    Duration, Read, TimeError, Timestamp, Write, Xl330OwnerError, Xl330OwnerIo, Xl330OwnerProgress,
    Xl330OwnerReadFault, Xl330ReadError, Xl330ReadFault, Xl330ReadIo,
};
use crate::Xl330OperationalStatus;
use kinetra_core::{DeviceId, EventId, SessionId};

/// Original causal and local timing evidence for one operational READ(64, 35).
/// No acquisition, state version, source validity, health or readiness is inferred.
/// Retaining this record cannot obstruct queued commands/Stop. Separate joint and
/// operational reads are not an atomic snapshot or proof of response causality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330OperationalEvidence {
    event: EventId,
    device: DeviceId,
    session: SessionId,
    first_offer_at: Timestamp,
    received_at: Timestamp,
    status: Xl330OperationalStatus,
}

impl Xl330OperationalEvidence {
    /// Returns the original caller-assigned causal read identity.
    #[must_use]
    pub const fn event_id(self) -> EventId {
        self.event
    }
    /// Returns the commissioned device identity supplied to the owner.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device
    }
    /// Returns the original exclusive owner session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session
    }
    /// Returns the actual authorized first request-byte offer, not byte acceptance.
    #[must_use]
    pub const fn first_offer_at(self) -> Timestamp {
        self.first_offer_at
    }
    /// Returns complete local reception time, not sensor acquisition time.
    #[must_use]
    pub const fn received_at(self) -> Timestamp {
        self.received_at
    }
    /// Returns decoded vendor evidence without promoting it to Healthy/ready.
    #[must_use]
    pub const fn status(self) -> Xl330OperationalStatus {
        self.status
    }
}

impl<T: Read + Write> Xl330OwnerIo<T> {
    /// Reserves a bounded operational read at a settled boundary without commands.
    /// Uses the same exclusive resource and quiet check as joint feedback. No
    /// native operation occurs here; polls perform at most one native operation.
    /// Queued work overtakes an unsent read. An offered request cannot be preempted;
    /// Stop resumes after finite framing even with an unconsumed evidence record.
    /// Reads can feed the device watchdog; caller must review cadence and use a
    /// fresh event with a positive finite response timeout. No reset/torque write.
    /// # Errors
    /// Busy or invalid limits preserve custody; exchange rejection is retained.
    /// This read establishes neither acquisition freshness nor physical readiness.
    pub fn begin_operational_status(
        &mut self,
        event: EventId,
        timeout: Duration,
        clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), Xl330OwnerError> {
        self.begin_background(
            event,
            timeout,
            clock,
            super::feedback::ReadKind::Operational,
        )
    }

    /// Takes the retained operational record exactly once without sampling or I/O.
    /// While retained it prevents another background read, never queued commands.
    #[must_use]
    pub fn take_operational_status(&mut self) -> Option<Xl330OperationalEvidence> {
        self.operational.take()
    }

    pub(super) fn poll_operational(
        &mut self,
        clock: &mut impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<Xl330OwnerProgress, Xl330OwnerError> {
        let read = self
            .read
            .as_mut()
            .ok_or(Xl330OwnerError::Read(Xl330ReadError::Closed))?;
        match read.poll_status(&mut self.owner, clock) {
            Ok(Some(response)) => {
                let status = match response.status.xl330_operational_status() {
                    Ok(status) => status,
                    Err(error) => {
                        let cause = Xl330ReadFault::Protocol(error);
                        self.read_fault.get_or_insert(Xl330OwnerReadFault {
                            event_id: read.event_id(),
                            cause,
                            request_bytes_written: read.bytes_written(),
                            first_offer_at: read.first_offer_at(),
                            last_verified_at: read.last_verified_at(),
                        });
                        self.owner.close_admission();
                        return Err(Xl330OwnerError::Read(Xl330ReadError::Fault(cause)));
                    }
                };
                let evidence = Xl330OperationalEvidence {
                    event: read.event_id(),
                    device: self.device,
                    session: self.owner.session_id(),
                    first_offer_at: response.first_offer_at,
                    received_at: response.received_at,
                    status,
                };
                self.operational = Some(evidence);
                self.transport = self
                    .read
                    .take()
                    .and_then(Xl330ReadIo::into_successful_transport);
                self.quiet_before_write = true;
                Ok(Xl330OwnerProgress::OperationalPending(evidence))
            }
            Ok(None) => Ok(Xl330OwnerProgress::ReadingOperational {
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
