//! Independent admission guard for a commissioned nonblocking joint endpoint.
use kinetra_core::{
    ClockKind, Device, DeviceId, Health, HealthStatus, JointAction, JointDevice,
    JointDeviceCompletion, JointLimits, JointObservation, JointState, PermittedAction,
    StateSourceId, StateVersion, TimeError, Timestamp,
};
use std::{cell::Cell, convert::Infallible, error::Error, fmt, time::Duration};

/// Independent physical envelope and half-open age limits for one joint owner.
/// Values require external commissioning; construction does not discover hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointHardwareLimits {
    physical: JointLimits,
    command_age: Duration,
    feedback_age: Duration,
}
impl JointHardwareLimits {
    /// Binds a validated physical envelope to positive command/feedback age bounds.
    /// # Errors
    /// Rejects zero ages. Measured current is electrical current, never torque.
    pub fn new(
        physical: JointLimits,
        command_age: Duration,
        feedback_age: Duration,
    ) -> Result<Self, JointHardwareError<Infallible>> {
        if command_age.is_zero() || feedback_age.is_zero() {
            return Err(JointHardwareError::InvalidLimits);
        }
        Ok(Self {
            physical,
            command_age,
            feedback_age,
        })
    }
}

/// Fixed classification of the first fault that inhibited this owner.
/// Original typed endpoint/feedback errors remain on the rejecting call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointHardwareFaultCause {
    /// Execution clock was unavailable, foreign or regressed.
    Clock,
    /// Cached feedback or source-local state publication was rejected.
    Feedback,
    /// The endpoint reported health other than Healthy.
    EndpointHealth,
    /// Endpoint admission refused a request without accepting a new write.
    Submission(kinetra_core::ActionId),
    /// Endpoint completion polling failed.
    CompletionPoll,
    /// Unvalidated raw failure evidence; runtime flight validation still applies.
    FailedCompletion(JointDeviceCompletion),
}

/// Immutable first-fault diagnostic for one commissioned owner incarnation.
/// This snapshot is not an execution receipt or proof of physical stopping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointHardwareFault {
    device: DeviceId,
    source: StateSourceId,
    last_verified_at: Timestamp,
    cause: JointHardwareFaultCause,
}
impl JointHardwareFault {
    /// Returns the commissioned device identity.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device
    }
    /// Returns this owner's state source, distinguishing recommissioned incarnations.
    #[must_use]
    pub const fn source_id(self) -> StateSourceId {
        self.source
    }
    /// Returns the last verified local clock sample when the fault was latched.
    /// This is an anchor, never an inferred fault occurrence or reception time.
    #[must_use]
    pub const fn last_verified_at(self) -> Timestamp {
        self.last_verified_at
    }
    /// Returns the classified fault, preserving raw failed completion when available.
    #[must_use]
    pub const fn cause(self) -> JointHardwareFaultCause {
        self.cause
    }
}

/// Owns one nonblocking endpoint behind an independent admission guard.
///
/// No driver handle is exposed. Checks use fixed storage and bounded work without
/// allocation or bus I/O. The wrapped owner must satisfy `JointDevice`: separate
/// reserved Stop storage, exactly one completion per accepted token, and final
/// permit/deadline checking at physical write. This guard shortens that retained
/// velocity deadline to the command-age bound. Reserved Stop uses its original
/// live dispatch/permit window, so preparation age cannot disable the stop path.
/// This cannot turn a blocking driver into a
/// nonblocking one or prove commissioning, bus timing or physical stopping.
///
/// Endpoint/clock/feedback failures and failed completions inhibit new velocity
/// requests until explicit construction of a new commissioned owner. Fresh Stop
/// tokens remain eligible despite stale feedback or this latch. A Stop ACK never
/// resets the latch or proves physical quiescence. Once Stop is accepted, a
/// velocity token authorized at or before that admission cannot restart motion.
/// Velocity authorization predating this owner's startup is also rejected.
/// No reconnection/reset occurs. `fault()` retains the first classified fault in
/// fixed storage, with a last-verified-clock anchor rather than an invented
/// failure time. Failed completions remain raw until runtime flight validation.
/// Latched health uses a fresh qualified clock sample; if unavailable it returns
/// Unknown at the last verified anchor. This does not clear movement inhibition.
pub struct JointHardware<D: JointDevice> {
    driver: D,
    device: DeviceId,
    limits: JointHardwareLimits,
    last_clock: Cell<Timestamp>,
    fault: Cell<Option<JointHardwareFault>>,
    last_stop: Option<Timestamp>,
    initialized_at: Timestamp,
    source: StateSourceId,
    last_state: Cell<Option<JointState>>,
}
impl<D: JointDevice> JointHardware<D> {
    /// Takes exclusive ownership after independent identity/profile commissioning.
    /// `initialized_at` is an actual local monotonic startup sample. `source`
    /// identifies this owner incarnation; callers must assign a fresh source on
    /// restart/recommissioning instead of continuing the old state lineage.
    /// # Errors
    /// Rejects wrong identity, non-monotonic/foreign/regressed clocks or clock failure.
    pub fn new(
        driver: D,
        device: DeviceId,
        source: StateSourceId,
        limits: JointHardwareLimits,
        initialized_at: Timestamp,
    ) -> Result<Self, JointHardwareError<D::Error>> {
        if driver.id() != device {
            return Err(JointHardwareError::DeviceMismatch);
        }
        if initialized_at.domain().kind() != ClockKind::Monotonic {
            return Err(JointHardwareError::NonMonotonicClock);
        }
        let owner = Self {
            driver,
            device,
            limits,
            last_clock: Cell::new(initialized_at),
            fault: Cell::new(None),
            last_stop: None,
            initialized_at,
            source,
            last_state: Cell::new(None),
        };
        owner.sample()?;
        Ok(owner)
    }
    fn sample(&self) -> Result<Timestamp, JointHardwareError<D::Error>> {
        let result = self
            .driver
            .execution_timestamp()
            .map_err(JointHardwareError::Adapter)
            .and_then(|at| {
                at.checked_duration_since(self.last_clock.get())
                    .map_err(JointHardwareError::Clock)?;
                self.last_clock.set(at);
                Ok(at)
            });
        if result.is_err() {
            self.latch(JointHardwareFaultCause::Clock);
        }
        result
    }
    fn feedback(&self, at: Timestamp) -> Result<JointState, JointHardwareError<D::Error>> {
        let observation = self.driver.observe().map_err(JointHardwareError::Adapter)?;
        if observation.device_id() != self.device {
            return Err(JointHardwareError::DeviceMismatch);
        }
        observation
            .observed_at()
            .checked_duration_since(self.initialized_at)
            .map_err(JointHardwareError::Clock)?;
        let age = at
            .checked_duration_since(observation.observed_at())
            .map_err(JointHardwareError::Clock)?;
        if age >= self.limits.feedback_age {
            return Err(JointHardwareError::FeedbackExpired);
        }
        let limits = self.limits.physical;
        if observation.position() < limits.minimum()
            || observation.position() > limits.maximum()
            || observation.velocity().radians_per_second().abs()
                > limits.maximum_speed().radians_per_second()
            || observation.current().amperes().abs() > limits.maximum_current().amperes()
        {
            return Err(JointHardwareError::PhysicalLimit);
        }
        self.publish_state(observation)
    }
    fn publish_state(
        &self,
        observation: JointObservation,
    ) -> Result<JointState, JointHardwareError<D::Error>> {
        let version = if let Some(previous) = self.last_state.get() {
            let elapsed = observation
                .observed_at()
                .checked_duration_since(previous.observation().observed_at())
                .map_err(JointHardwareError::Clock)?;
            if elapsed.is_zero() {
                if observation != previous.observation() {
                    return Err(JointHardwareError::FeedbackConflict);
                }
                return Ok(previous);
            }
            previous
                .version()
                .checked_next()
                .map_err(JointHardwareError::Version)?
        } else {
            StateVersion::new(1)
        };
        let valid_until = observation
            .observed_at()
            .checked_add(self.limits.feedback_age)
            .map_err(JointHardwareError::Clock)?;
        let state = JointState::new(observation, self.source, version, valid_until)
            .map_err(JointHardwareError::State)?;
        self.last_state.set(Some(state));
        Ok(state)
    }
    fn latch(&self, cause: JointHardwareFaultCause) {
        if self.fault.get().is_none() {
            self.fault.set(Some(JointHardwareFault {
                device: self.device,
                source: self.source,
                last_verified_at: self.last_clock.get(),
                cause,
            }));
        }
    }
    /// Returns the first inhibition fault without clock sampling or endpoint I/O.
    /// Later faults, successful samples and Stop acknowledgments cannot replace it.
    #[must_use]
    pub fn fault(&self) -> Option<JointHardwareFault> {
        self.fault.get()
    }
    /// Publishes a bounded source-local state view without bus I/O or allocation.
    /// Original acquisition time and half-open validity are preserved. Repeated
    /// measurements keep the same version/deadline; a strictly later acquisition
    /// advances the version. Measurements predating startup are not relabeled.
    /// # Errors
    /// Rejects stale/unsafe feedback, time regression, changed data at the same
    /// acquisition instant and version exhaustion; these inhibit new movement.
    pub fn state(&self) -> Result<JointState, JointHardwareError<D::Error>> {
        let result = self.sample().and_then(|at| self.feedback(at));
        if result.is_err() {
            self.latch(JointHardwareFaultCause::Feedback);
        }
        result
    }
}
impl<D: JointDevice> Device for JointHardware<D> {
    fn id(&self) -> DeviceId {
        self.device
    }
    fn health(&self) -> Health {
        if self.fault.get().is_some() {
            // Observe the latched status at an actual qualified read-time sample.
            // An unavailable clock cannot timestamp a new health observation.
            match self.sample() {
                Ok(at) => Health::new(HealthStatus::Unhealthy, at),
                Err(_) => Health::new(HealthStatus::Unknown, self.last_clock.get()),
            }
        } else {
            self.driver.health()
        }
    }
}
impl<D: JointDevice> JointDevice for JointHardware<D> {
    type Error = JointHardwareError<D::Error>;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        self.sample()
    }
    fn submit_before(
        &mut self,
        permitted: PermittedAction<JointAction>,
        dispatch_before: Timestamp,
    ) -> Result<(), Self::Error> {
        let evidence = permitted.evidence();
        if permitted.scope().device_id() != self.device || self.driver.id() != self.device {
            return Err(JointHardwareError::DeviceMismatch);
        }
        let command =
            kinetra_core::JointCommandEvidence::new(*permitted.action(), evidence, dispatch_before)
                .map_err(JointHardwareError::Command)?;
        let cutoff = match command.action() {
            JointAction::Stop => command.dispatch_before(),
            JointAction::Velocity(_) => {
                let age_cutoff = evidence
                    .used_at()
                    .checked_add(self.limits.command_age)
                    .map_err(JointHardwareError::Clock)?;
                if dispatch_before.checked_duration_since(age_cutoff).is_ok() {
                    age_cutoff
                } else {
                    command.dispatch_before()
                }
            }
        };
        let at = self.sample()?;
        at.checked_duration_since(evidence.used_at())
            .map_err(JointHardwareError::Clock)?;
        let mut checked_feedback = None;
        if let JointAction::Velocity(velocity) = command.action() {
            if self.driver.health().status() != HealthStatus::Healthy {
                self.latch(JointHardwareFaultCause::EndpointHealth);
            }
            if self.fault.get().is_some() {
                return Err(JointHardwareError::MovementInhibited);
            }
            if evidence
                .used_at()
                .checked_duration_since(self.initialized_at)
                .is_err()
            {
                return Err(JointHardwareError::CommandExpired);
            }
            if self.last_stop.is_some_and(|stop| {
                !evidence
                    .used_at()
                    .checked_duration_since(stop)
                    .is_ok_and(|age| !age.is_zero())
            }) {
                return Err(JointHardwareError::CommandExpired);
            }
            if velocity.radians_per_second().abs()
                > self.limits.physical.maximum_speed().radians_per_second()
            {
                return Err(JointHardwareError::PhysicalLimit);
            }
            let observation = match self.feedback(at) {
                Ok(state) => state.observation(),
                Err(error) => {
                    self.latch(JointHardwareFaultCause::Feedback);
                    return Err(error);
                }
            };
            checked_feedback = Some(observation);
            if (observation.position() == self.limits.physical.minimum()
                && velocity.radians_per_second() < 0.0)
                || (observation.position() == self.limits.physical.maximum()
                    && velocity.radians_per_second() > 0.0)
            {
                return Err(JointHardwareError::PhysicalLimit);
            }
        }
        // Sample again after local checks; the owner still rechecks at actual write.
        let now = self.sample()?;
        if let Some(observation) = checked_feedback {
            let age = now
                .checked_duration_since(observation.observed_at())
                .map_err(JointHardwareError::Clock)?;
            if age >= self.limits.feedback_age {
                self.latch(JointHardwareFaultCause::Feedback);
                return Err(JointHardwareError::FeedbackExpired);
            }
        }
        if !cutoff
            .checked_duration_since(now)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(JointHardwareError::CommandExpired);
        }
        match self.driver.submit_before(permitted, cutoff) {
            Ok(()) => {
                if command.action() == JointAction::Stop {
                    self.last_stop = Some(now);
                }
                Ok(())
            }
            Err(error) => {
                self.latch(JointHardwareFaultCause::Submission(evidence.action_id()));
                Err(JointHardwareError::Adapter(error))
            }
        }
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        match self.driver.poll_completion() {
            Ok(result) => {
                if let Some(failure @ JointDeviceCompletion::Failed { .. }) = result {
                    self.latch(JointHardwareFaultCause::FailedCompletion(failure));
                }
                Ok(result)
            }
            Err(error) => {
                self.latch(JointHardwareFaultCause::CompletionPoll);
                Err(JointHardwareError::Adapter(error))
            }
        }
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        self.state().map(JointState::observation)
    }
}

/// Admission/feedback rejection; an error from submission means no new write.
#[derive(Debug)]
pub enum JointHardwareError<E: Error + Send + Sync + 'static> {
    /// Zero age bounds cannot define a usable commissioned profile.
    InvalidLimits,
    /// Endpoint/token/feedback identity differs from the commissioned device.
    DeviceMismatch,
    /// Hardware control requires a qualified local monotonic clock.
    NonMonotonicClock,
    /// A previous endpoint or feedback failure requires recommissioning.
    MovementInhibited,
    /// Command or measured state violates the independent physical envelope.
    PhysicalLimit,
    /// Cached acquisition time has reached its exclusive age cutoff.
    FeedbackExpired,
    /// Different data claims the same source acquisition instant.
    FeedbackConflict,
    /// Source-local state version cannot advance without wrapping.
    Version(kinetra_core::StateVersionError),
    /// State binding/validity could not be constructed.
    State(kinetra_core::JointValueError),
    /// No live physical-write instant remains in the retained deadline.
    CommandExpired,
    /// Invalid permit/deadline binding.
    Command(kinetra_core::JointCommandEvidenceError),
    /// Foreign, regressed or overflowing timestamp.
    Clock(TimeError),
    /// Wrapped endpoint failure; accepted-request bus failures use completions.
    Adapter(E),
}
impl<E: Error + Send + Sync + 'static> fmt::Display for JointHardwareError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint hardware admission: {self:?}")
    }
}
impl<E: Error + Send + Sync + 'static> Error for JointHardwareError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Adapter(e) => Some(e),
            Self::Clock(e) => Some(e),
            Self::Command(e) => Some(e),
            Self::Version(e) => Some(e),
            Self::State(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;

mod mailbox;
pub use mailbox::{
    JointMailboxError, JointOwnerIo, JointOwnerMailbox, JointOwnerRequest, JointOwnerSessionFault,
};

mod exchange;
pub use exchange::{
    JointCachedFeedback, JointControlExchange, JointEndpointError, JointExchangeDevice,
    JointExchangeError, JointFeedbackError, JointIoAdmission, JointIoExchange, JointOwnerHandoff,
    joint_owner_exchange,
};
