//! Cached control endpoint; serial custody remains exclusively on the owner role.
use super::{Custody, JointControlExchange, JointExchangeError, JointIoExchange, Shared};
use kinetra_core::{
    Device, DeviceId, Health, HealthStatus, JointAction, JointDevice, JointDeviceCompletion,
    JointObservation, JointState, PermittedAction, StateSourceId, TimeError, Timestamp,
};
use std::{cell::Cell, error::Error, fmt, time::Duration};

#[derive(Clone, Copy)]
pub(super) struct FeedbackLimits {
    source: StateSourceId,
    feedback_age: Duration,
    health_age: Duration,
}
fn validate_fresh(
    feedback: JointCachedFeedback,
    at: Timestamp,
    limits: FeedbackLimits,
) -> Result<(), JointFeedbackError> {
    if feedback.state.source() != limits.source {
        return Err(JointFeedbackError::Identity);
    }
    let state_age = at
        .checked_duration_since(feedback.state.observation().observed_at())
        .map_err(JointFeedbackError::Clock)?;
    let health_age = at
        .checked_duration_since(feedback.health.observed_at())
        .map_err(JointFeedbackError::Clock)?;
    if !feedback.state.is_fresh_at(at)
        || state_age >= limits.feedback_age
        || health_age >= limits.health_age
    {
        return Err(JointFeedbackError::Stale);
    }
    if feedback.health.status() != HealthStatus::Healthy {
        return Err(JointFeedbackError::Health);
    }
    Ok(())
}
pub(super) fn feedback_allowed(custody: &mut Custody, at: Timestamp, background: bool) -> bool {
    if custody.feedback_fault.is_some() {
        return false;
    }
    let Some(limits) = custody.feedback_limits else {
        return true;
    };
    let Some(feedback) = custody.feedback else {
        // Initial owner reads acquire feedback; absence never enables motion.
        return background;
    };
    if let Err(error) = validate_fresh(feedback, at, limits) {
        custody.feedback_fault = Some(error);
        return false;
    }
    true
}
/// One coherent fixed owner publication, preserving source evidence unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointCachedFeedback {
    state: JointState,
    health: Health,
    published_at: Timestamp,
}
impl JointCachedFeedback {
    /// Returns original acquisition, source, version and exclusive validity.
    #[must_use]
    pub const fn state(self) -> JointState {
        self.state
    }
    /// Returns original health status/time, never a relabeled fresh observation.
    #[must_use]
    pub const fn health(self) -> Health {
        self.health
    }
    /// Returns the actual locally serialized publication sample.
    #[must_use]
    pub const fn published_at(self) -> Timestamp {
        self.published_at
    }
}
/// Rejected cached feedback; recovery requires a new commissioned incarnation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointFeedbackError {
    /// Publication belongs to a different device or source incarnation.
    Identity,
    /// Acquisition/health timestamp is foreign, future, regressed or pre-startup.
    Clock(TimeError),
    /// Original validity or independently bounded age has elapsed.
    Stale,
    /// Same acquisition was changed, or a later acquisition did not advance version.
    Lineage,
    /// No owner-acquired feedback has been published.
    Missing,
    /// Owner health is not Healthy.
    Health,
    /// Exact supervised session is no longer live.
    Session,
}
impl fmt::Display for JointFeedbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint feedback: {self:?}")
    }
}
impl Error for JointFeedbackError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(e) => Some(e),
            _ => None,
        }
    }
}
/// Nonblocking endpoint failure; no rejected submission became a physical write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointEndpointError {
    /// Invalid positive finite freshness bounds.
    Limits,
    /// Original nonwaiting exchange failure.
    Exchange(JointExchangeError),
    /// Original immutable feedback inhibition.
    Feedback(JointFeedbackError),
}
impl fmt::Display for JointEndpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint cached endpoint: {self:?}")
    }
}
impl Error for JointEndpointError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Exchange(e) => Some(e),
            Self::Feedback(e) => Some(e),
            Self::Limits => None,
        }
    }
}
impl JointIoExchange {
    /// Publishes already acquired state/health together into one fixed cache slot.
    /// Queries the actual local clock under short custody, with no native I/O.
    /// Equal acquisition must retain identical state/version/validity. Later
    /// acquisitions require strictly larger versions from the same source. No
    /// reset, relabeling, validity extension or reconnect is performed.
    /// # Errors
    /// Invalid publication latches its first feedback error and retains prior
    /// evidence. Contention/clock failure publishes nothing; original exchange
    /// errors remain typed. This does not certify physical commissioning/readiness. Non-Healthy publication
    /// also permanently inhibits ordinary/watchdog-feeding I/O; Stop remains separate.
    pub fn publish_feedback(
        &mut self,
        state: JointState,
        health: Health,
        mut clock: impl FnMut() -> Result<Timestamp, TimeError>,
    ) -> Result<(), JointEndpointError> {
        let mut custody = self.shared.access().map_err(JointEndpointError::Exchange)?;
        let at = self
            .shared
            .owner_sample(&mut custody.mailbox, &mut clock)
            .map_err(JointEndpointError::Exchange)?;
        custody
            .mailbox
            .sample(at)
            .map_err(|e| JointEndpointError::Exchange(JointExchangeError::Mailbox(e)))?;
        if let Some(error) = custody.feedback_fault {
            return Err(JointEndpointError::Feedback(error));
        }
        let validate = || {
            let observed = state.observation().observed_at();
            if state.observation().device_id() != self.shared.device
                || custody
                    .feedback_limits
                    .is_some_and(|limits| state.source() != limits.source)
            {
                return Err(JointFeedbackError::Identity);
            }
            observed
                .checked_duration_since(self.shared.initialized_at)
                .map_err(JointFeedbackError::Clock)?;
            at.checked_duration_since(observed)
                .map_err(JointFeedbackError::Clock)?;
            health
                .observed_at()
                .checked_duration_since(self.shared.initialized_at)
                .map_err(JointFeedbackError::Clock)?;
            at.checked_duration_since(health.observed_at())
                .map_err(JointFeedbackError::Clock)?;
            if !state.is_fresh_at(at) {
                return Err(JointFeedbackError::Stale);
            }
            if let Some(previous) = custody.feedback {
                if state.source() != previous.state.source() {
                    return Err(JointFeedbackError::Identity);
                }
                let elapsed = observed
                    .checked_duration_since(previous.state.observation().observed_at())
                    .map_err(JointFeedbackError::Clock)?;
                health
                    .observed_at()
                    .checked_duration_since(previous.health.observed_at())
                    .map_err(JointFeedbackError::Clock)?;
                if (elapsed.is_zero() && state != previous.state)
                    || (!elapsed.is_zero() && state.version() <= previous.state.version())
                    || (health.observed_at() == previous.health.observed_at()
                        && health != previous.health)
                {
                    return Err(JointFeedbackError::Lineage);
                }
            }
            Ok(())
        };
        if let Err(error) = validate() {
            custody.feedback_fault = Some(error);
            return Err(JointEndpointError::Feedback(error));
        }
        if health.status() != HealthStatus::Healthy {
            custody
                .feedback_fault
                .get_or_insert(JointFeedbackError::Health);
        }
        custody.feedback = Some(JointCachedFeedback {
            state,
            health,
            published_at: at,
        });
        Ok(())
    }
}
/// Control-side HAL endpoint with fixed cached feedback and local clock queries.
/// Owns only the non-cloneable control exchange, never a native handle/owner.
/// Observation, health, admission and completion calls never perform bus I/O.
/// Wrap with `JointHardware` for independently commissioned physical limits;
/// this endpoint alone cannot prove readiness, safe travel or physical stopping.
///
/// `clock` must be an actual bounded local query, without waits/I/O/panics. Its
/// samples are serialized with exchange custody. Source identifies exactly one
/// commissioned owner generation. Freshness is half-open and never extended on
/// cache reads. The owner rechecks these same bounds at every native gate;
/// initial background acquisition is allowed while feedback is absent, but motion
/// is denied until fresh Healthy feedback exists. First observed feedback fault permanently inhibits new velocity;
/// fresh Stop tokens remain separately eligible. No reset or implicit heartbeat.
pub struct JointExchangeDevice<C> {
    control: JointControlExchange,
    clock: C,
    source: StateSourceId,
    feedback_age: Duration,
    health_age: Duration,
    last_clock: Cell<Timestamp>,
    fault: Cell<Option<JointFeedbackError>>,
}
impl<C: Fn() -> Result<Timestamp, TimeError>> JointExchangeDevice<C> {
    /// Takes the control role with externally reviewed positive age bounds/source.
    /// Startup queries the actual clock; missing feedback remains Unknown and
    /// cannot accept velocity until the owner has published fresh Healthy state.
    /// # Errors
    /// Rejects zero/overflowing age bounds or unavailable/coherence-failed clock.
    pub fn new(
        control: JointControlExchange,
        source: StateSourceId,
        feedback_age: Duration,
        health_age: Duration,
        clock: C,
    ) -> Result<Self, JointEndpointError> {
        let start = control.shared.initialized_at;
        if feedback_age.is_zero()
            || health_age.is_zero()
            || start.checked_add(feedback_age).is_err()
            || start.checked_add(health_age).is_err()
        {
            return Err(JointEndpointError::Limits);
        }
        let endpoint = Self {
            control,
            clock,
            source,
            feedback_age,
            health_age,
            last_clock: Cell::new(start),
            fault: Cell::new(None),
        };
        {
            let mut custody = endpoint
                .control
                .shared
                .access()
                .map_err(JointEndpointError::Exchange)?;
            let at = Shared::sample(&mut custody.mailbox, &mut || (endpoint.clock)())
                .map_err(JointEndpointError::Exchange)?;
            custody
                .mailbox
                .sample(at)
                .map_err(|e| JointEndpointError::Exchange(JointExchangeError::Mailbox(e)))?;
            endpoint.last_clock.set(at);
            custody.feedback_limits = Some(FeedbackLimits {
                source,
                feedback_age,
                health_age,
            });
        }
        Ok(endpoint)
    }
    /// Returns immutable local feedback inhibition, without sampling or I/O.
    #[must_use]
    pub fn fault(&self) -> Option<JointFeedbackError> {
        self.fault.get()
    }
    /// Reads the exchange's original first session fault without clock/device I/O.
    /// # Errors
    /// Returns typed contention or poison without recovering shared custody.
    pub fn session_fault(
        &self,
    ) -> Result<Option<super::super::JointOwnerSessionFault>, JointEndpointError> {
        self.control
            .session_fault()
            .map_err(JointEndpointError::Exchange)
    }
    /// Renews only the exact live control session; never cached evidence/deadlines.
    /// # Errors
    /// Preserves nonwaiting exchange rejection and cannot revive a closed session.
    pub fn heartbeat(&mut self) -> Result<(), JointEndpointError> {
        self.control
            .heartbeat(&self.clock)
            .map_err(JointEndpointError::Exchange)
    }
    fn inhibit(&self, error: JointFeedbackError) -> JointEndpointError {
        if self.fault.get().is_none() {
            self.fault.set(Some(error));
        }
        JointEndpointError::Feedback(self.fault.get().unwrap_or(error))
    }
    /// Reads exact source/version/validity evidence without acquiring new feedback.
    /// # Errors
    /// Rejects missing/stale/faulted feedback, failed session, owner loss or contention.
    pub fn cached_feedback(&self) -> Result<JointCachedFeedback, JointEndpointError> {
        let mut custody = self
            .control
            .shared
            .access()
            .map_err(JointEndpointError::Exchange)?;
        let at = Shared::sample(&mut custody.mailbox, &mut || (self.clock)())
            .map_err(JointEndpointError::Exchange)?;
        custody
            .mailbox
            .sample(at)
            .map_err(|e| JointEndpointError::Exchange(JointExchangeError::Mailbox(e)))?;
        self.last_clock.set(at);
        if !self
            .control
            .shared
            .owner_admitting
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(JointEndpointError::Exchange(JointExchangeError::Closed));
        }
        if let Some(error) = self.fault.get().or(custody.feedback_fault) {
            return Err(self.inhibit(error));
        }
        if custody.mailbox.session_fault().is_some() {
            return Err(self.inhibit(JointFeedbackError::Session));
        }
        let feedback = custody
            .feedback
            .ok_or(JointEndpointError::Feedback(JointFeedbackError::Missing))?;
        if let Err(error) = validate_fresh(
            feedback,
            at,
            FeedbackLimits {
                source: self.source,
                feedback_age: self.feedback_age,
                health_age: self.health_age,
            },
        ) {
            custody.feedback_fault.get_or_insert(error);
            return Err(self.inhibit(error));
        }
        Ok(feedback)
    }
}
impl<C: Fn() -> Result<Timestamp, TimeError>> Device for JointExchangeDevice<C> {
    fn id(&self) -> DeviceId {
        self.control.shared.device
    }
    fn health(&self) -> Health {
        match self.cached_feedback() {
            Ok(feedback) => feedback.health,
            Err(JointEndpointError::Feedback(JointFeedbackError::Missing)) => {
                Health::new(HealthStatus::Unknown, self.last_clock.get())
            }
            Err(JointEndpointError::Feedback(_)) => {
                Health::new(HealthStatus::Unhealthy, self.last_clock.get())
            }
            Err(_) => Health::new(HealthStatus::Unknown, self.last_clock.get()),
        }
    }
}
impl<C: Fn() -> Result<Timestamp, TimeError>> JointDevice for JointExchangeDevice<C> {
    type Error = JointEndpointError;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        let mut custody = self
            .control
            .shared
            .access()
            .map_err(JointEndpointError::Exchange)?;
        let at = Shared::sample(&mut custody.mailbox, &mut || (self.clock)())
            .map_err(JointEndpointError::Exchange)?;
        custody
            .mailbox
            .sample(at)
            .map_err(|e| JointEndpointError::Exchange(JointExchangeError::Mailbox(e)))?;
        self.last_clock.set(at);
        Ok(at)
    }
    fn submit_before(
        &mut self,
        permitted: PermittedAction<JointAction>,
        cutoff: Timestamp,
    ) -> Result<(), Self::Error> {
        if permitted.action() != &JointAction::Stop {
            self.cached_feedback()?;
        }
        self.control
            .submit(permitted, cutoff, &self.clock)
            .map_err(JointEndpointError::Exchange)
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        self.control
            .poll_completion()
            .map_err(JointEndpointError::Exchange)
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        Ok(self.cached_feedback()?.state.observation())
    }
}

#[cfg(test)]
#[path = "endpoint_tests.rs"]
mod tests;
