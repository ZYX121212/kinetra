//! Fixed-storage routing for the ordinary and reserved-stop completion paths.

use super::{JointCommandFlight, JointFlightError, JointFlightPhase};
use kinetra_core::{
    ActionId, DeviceId, JointAction, JointDevice, JointDeviceCompletion, TimeError, Timestamp,
};
use std::{error::Error, fmt};

/// Exact owner completion retained across clock or routing faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointPendingCompletion {
    completion: JointDeviceCompletion,
    poll_started_at: Timestamp,
}
impl JointPendingCompletion {
    /// Returns the unmodified owner-reported completion, not routing approval.
    #[must_use]
    pub const fn completion(self) -> JointDeviceCompletion {
        self.completion
    }
    /// Returns the sampled lower time bound before the nonblocking queue poll.
    #[must_use]
    pub const fn poll_started_at(self) -> Timestamp {
        self.poll_started_at
    }
}

/// Result of one bounded completion-routing operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointCompletionProgress {
    /// No completion was available; the caller must still supervise deadlines.
    Idle {
        /// Owner clock sampled immediately before the empty nonblocking poll.
        checked_at: Timestamp,
    },
    /// One exact completion was accepted by its unique flight.
    Routed {
        /// Unmodified completion and original poll boundary for event recording.
        evidence: JointPendingCompletion,
        /// Actual clock at successful routing, including a later retry if needed.
        received_at: Timestamp,
        /// Resulting flight phase; a late ACK may leave a flight timed out.
        phase: JointFlightPhase,
    },
}

/// Routing fault; a consumed completion remains available until accepted or taken.
#[derive(Debug)]
pub enum JointCompletionError<E> {
    /// Device or flight set violates the bound ordinary/stop execution scope.
    FlightSetMismatch,
    /// Completion does not match either submitted action.
    UnknownAction(ActionId),
    /// Actual owner-clock sampling or bounded polling failed.
    Device(E),
    /// Owner time changed domains or regressed across routing operations.
    Clock(TimeError),
    /// The matching flight rejected the exact completion evidence.
    Flight(JointFlightError),
}
impl<E: Error> fmt::Display for JointCompletionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint completion routing: {self:?}")
    }
}
impl<E: Error + 'static> Error for JointCompletionError<E> {}

/// One-completion cache and router for a single joint execution owner.
///
/// One call polls at most one owner completion and samples at most two clocks.
/// A retry with retained evidence samples one clock and never repolls. There is
/// no allocation, loop, wait, device handle storage or implicit resubmission.
/// The caller retains ownership of the ordinary and optional reserved Stop
/// flights and must run deadline/session supervision independently of traffic.
#[derive(Debug)]
pub struct JointCompletionRouter {
    device_id: DeviceId,
    latest_at: Option<Timestamp>,
    pending: Option<JointPendingCompletion>,
}
impl JointCompletionRouter {
    /// Creates empty fixed storage bound to one device identity.
    #[must_use]
    pub const fn new(device_id: DeviceId) -> Self {
        Self {
            device_id,
            latest_at: None,
            pending: None,
        }
    }

    /// Returns retained raw evidence; this does not mean a flight accepted it.
    #[must_use]
    pub const fn pending(&self) -> Option<JointPendingCompletion> {
        self.pending
    }

    /// Transfers retained raw evidence to the owner for fault recording/handling.
    ///
    /// This explicit handoff permits the reserved Stop ACK behind a malformed
    /// completion to be polled next. The caller must preserve and handle this
    /// evidence as a fault, not silently discard it or classify it as accepted.
    #[must_use]
    pub fn take_pending(&mut self) -> Option<JointPendingCompletion> {
        self.pending.take()
    }

    /// Routes one actual completion to the ordinary or independently reserved Stop.
    ///
    /// Both flights must share the exact permit subject and scope, have distinct
    /// action IDs, and target this device. The optional second flight must be Stop.
    /// Checks occur before consuming the shared queue. Owner time is sampled
    /// before polling and after acquisition; failures after polling retain the
    /// original completion and poll start for retry or explicit fault handoff.
    ///
    /// # Errors
    /// Rejects a wrong flight set, device/clock failure, unknown action, duplicate
    /// completion or invalid causal evidence without losing a consumed completion.
    pub fn route_one<D: JointDevice>(
        &mut self,
        device: &mut D,
        ordinary: &mut JointCommandFlight,
        mut stop: Option<&mut JointCommandFlight>,
    ) -> Result<JointCompletionProgress, JointCompletionError<D::Error>> {
        let ordinary_evidence = ordinary.evidence();
        if device.id() != self.device_id || ordinary_evidence.scope().device_id() != self.device_id
        {
            return Err(JointCompletionError::FlightSetMismatch);
        }
        if let Some(stop) = stop.as_ref() {
            if stop.action() != JointAction::Stop
                || stop.evidence().action_id() == ordinary_evidence.action_id()
                || stop.evidence().subject() != ordinary_evidence.subject()
                || stop.evidence().scope() != ordinary_evidence.scope()
            {
                return Err(JointCompletionError::FlightSetMismatch);
            }
        }
        if self.pending.is_none() {
            let start = device
                .execution_timestamp()
                .map_err(JointCompletionError::Device)?;
            self.validate_time(start, ordinary, stop.as_deref())?;
            self.latest_at = Some(start);
            let completion = device
                .poll_completion()
                .map_err(JointCompletionError::Device)?;
            let Some(completion) = completion else {
                return Ok(JointCompletionProgress::Idle { checked_at: start });
            };
            self.pending = Some(JointPendingCompletion {
                completion,
                poll_started_at: start,
            });
        }
        let received_at = device
            .execution_timestamp()
            .map_err(JointCompletionError::Device)?;
        self.validate_time(received_at, ordinary, stop.as_deref())?;
        self.latest_at = Some(received_at);
        let Some(pending) = self.pending else {
            return Ok(JointCompletionProgress::Idle {
                checked_at: received_at,
            });
        };
        let id = match pending.completion {
            JointDeviceCompletion::Acknowledged(ack) => ack.action_id(),
            JointDeviceCompletion::Failed { action_id, .. }
            | JointDeviceCompletion::Superseded { action_id, .. } => action_id,
        };
        let flight = if id == ordinary_evidence.action_id() {
            ordinary
        } else if let Some(stop) = stop
            .as_mut()
            .filter(|stop| stop.evidence().action_id() == id)
        {
            stop
        } else {
            return Err(JointCompletionError::UnknownAction(id));
        };
        let phase = flight
            .accept_completion(pending.completion, received_at)
            .map_err(JointCompletionError::Flight)?;
        self.pending = None;
        Ok(JointCompletionProgress::Routed {
            evidence: pending,
            received_at,
            phase,
        })
    }

    fn validate_time<E>(
        &self,
        at: Timestamp,
        ordinary: &JointCommandFlight,
        stop: Option<&JointCommandFlight>,
    ) -> Result<(), JointCompletionError<E>> {
        at.checked_duration_since(ordinary.submitted_at())
            .map_err(JointCompletionError::Clock)?;
        if let Some(stop) = stop {
            at.checked_duration_since(stop.submitted_at())
                .map_err(JointCompletionError::Clock)?;
        }
        if let Some(previous) = self.latest_at {
            at.checked_duration_since(previous)
                .map_err(JointCompletionError::Clock)?;
        }
        Ok(())
    }
}
