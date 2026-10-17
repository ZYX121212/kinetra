use std::{error::Error, fmt};

use crate::{CapabilityId, DeviceId, Health, HealthStatus, LifecycleState, TimeError, Timestamp};

/// Revision of the local configuration used to expose a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConfigurationRevision(u64);

impl ConfigurationRevision {
    /// Creates a configuration revision from its monotonic numeric value.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Local operating mode considered when a capability is evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatingMode {
    /// Human-directed operation with autonomous effects disabled by default.
    Manual,
    /// Shared human and autonomous control under an assisting policy.
    Assisted,
    /// Autonomous execution under the active authority and safety policy.
    Autonomous,
    /// Maintenance operation that may expose diagnostic behavior only.
    Maintenance,
    /// A latched safe mode in which ordinary physical effects are unavailable.
    EmergencyStopped,
}

/// Static identity and local constraints for one semantic physical effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapabilityDescriptor {
    capability_id: CapabilityId,
    device_id: DeviceId,
    required_lifecycle: LifecycleState,
    required_mode: OperatingMode,
    requires_configuration: bool,
}

impl CapabilityDescriptor {
    /// Creates a capability descriptor without exposing a device handle.
    #[must_use]
    pub const fn new(
        capability_id: CapabilityId,
        device_id: DeviceId,
        required_lifecycle: LifecycleState,
        required_mode: OperatingMode,
        requires_configuration: bool,
    ) -> Self {
        Self {
            capability_id,
            device_id,
            required_lifecycle,
            required_mode,
            requires_configuration,
        }
    }

    /// Returns the stable capability identity.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }

    /// Returns the device identity associated with the effect.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns the lifecycle state required for availability.
    #[must_use]
    pub const fn required_lifecycle(self) -> LifecycleState {
        self.required_lifecycle
    }

    /// Returns the operating mode required for availability.
    #[must_use]
    pub const fn required_mode(self) -> OperatingMode {
        self.required_mode
    }

    /// Returns whether configuration evidence is mandatory.
    #[must_use]
    pub const fn requires_configuration(self) -> bool {
        self.requires_configuration
    }

    /// Evaluates timestamped local evidence against this descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityAvailabilityError`] if `evaluated_at` cannot be
    /// compared coherently with the evidence observation.
    pub fn evaluate(
        self,
        evidence: CapabilityEvidence,
        evaluated_at: Timestamp,
    ) -> Result<CapabilityAvailability, CapabilityAvailabilityError> {
        evaluated_at
            .checked_duration_since(evidence.health.observed_at())
            .map_err(CapabilityAvailabilityError::InvalidEvaluationTime)?;

        let reason = if evaluated_at.as_nanos() >= evidence.valid_until.as_nanos() {
            Some(CapabilityUnavailableReason::StaleEvidence)
        } else if evidence.health.status() != HealthStatus::Healthy {
            Some(CapabilityUnavailableReason::UnhealthyDevice)
        } else if evidence.lifecycle != self.required_lifecycle {
            Some(CapabilityUnavailableReason::InvalidLifecycleState)
        } else if evidence.operating_mode != self.required_mode {
            Some(CapabilityUnavailableReason::OperatingModeRestriction)
        } else if self.requires_configuration && evidence.configuration_revision.is_none() {
            Some(CapabilityUnavailableReason::MissingConfiguration)
        } else {
            None
        };

        Ok(CapabilityAvailability {
            capability_id: self.capability_id,
            evaluated_at,
            evidence: Some(evidence),
            status: reason.map_or(CapabilityStatus::Available, CapabilityStatus::Unavailable),
        })
    }
}

/// Timestamped local evidence used to derive capability availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapabilityEvidence {
    configuration_revision: Option<ConfigurationRevision>,
    health: Health,
    lifecycle: LifecycleState,
    operating_mode: OperatingMode,
    valid_until: Timestamp,
}

impl CapabilityEvidence {
    /// Creates evidence with a half-open validity interval.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityAvailabilityError::InvalidValidity`] when the
    /// validity deadline uses another clock or precedes the health observation.
    pub fn new(
        health: Health,
        lifecycle: LifecycleState,
        operating_mode: OperatingMode,
        configuration_revision: Option<ConfigurationRevision>,
        valid_until: Timestamp,
    ) -> Result<Self, CapabilityAvailabilityError> {
        valid_until
            .checked_duration_since(health.observed_at())
            .map_err(CapabilityAvailabilityError::InvalidValidity)?;
        Ok(Self {
            configuration_revision,
            health,
            lifecycle,
            operating_mode,
            valid_until,
        })
    }

    /// Returns the device health observation.
    #[must_use]
    pub const fn health(self) -> Health {
        self.health
    }

    /// Returns the lifecycle evidence.
    #[must_use]
    pub const fn lifecycle(self) -> LifecycleState {
        self.lifecycle
    }

    /// Returns the operating-mode evidence.
    #[must_use]
    pub const fn operating_mode(self) -> OperatingMode {
        self.operating_mode
    }

    /// Returns the optional configuration revision.
    #[must_use]
    pub const fn configuration_revision(self) -> Option<ConfigurationRevision> {
        self.configuration_revision
    }

    /// Returns the exclusive evidence-validity deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
}

/// Closed reason that a semantic capability cannot currently be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CapabilityUnavailableReason {
    /// No descriptor is registered for the requested capability.
    UnknownCapability,
    /// The associated device is not reported healthy.
    UnhealthyDevice,
    /// The component lifecycle does not satisfy the descriptor.
    InvalidLifecycleState,
    /// The current operating mode disallows the semantic effect.
    OperatingModeRestriction,
    /// Required local configuration evidence is absent.
    MissingConfiguration,
    /// The evidence reached or passed its exclusive validity deadline.
    StaleEvidence,
}

/// Result of one capability evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CapabilityStatus {
    /// The evaluated evidence satisfies the descriptor at the evaluation time.
    Available,
    /// The semantic effect is unavailable for a typed reason.
    Unavailable(CapabilityUnavailableReason),
}

/// Immutable timestamped result of evaluating one capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapabilityAvailability {
    capability_id: CapabilityId,
    evaluated_at: Timestamp,
    evidence: Option<CapabilityEvidence>,
    status: CapabilityStatus,
}

impl CapabilityAvailability {
    /// Reconstructs original recorded assertions without reevaluating at a newer time.
    /// This validates shape/time/health, not authentication or descriptor provenance;
    /// trusted consumers still require current commissioned discovery evidence.
    /// # Errors
    /// Rejects zero identity, absent/inconsistent evidence and invalid original evaluation time.
    pub fn from_recorded(
        capability_id: CapabilityId,
        evaluated_at: Timestamp,
        evidence: Option<CapabilityEvidence>,
        status: CapabilityStatus,
    ) -> Result<Self, CapabilityAvailabilityError> {
        if capability_id.as_u128() == 0 {
            return Err(CapabilityAvailabilityError::InvalidRecordedAvailability);
        }
        match evidence {
            None if status
                == CapabilityStatus::Unavailable(
                    CapabilityUnavailableReason::UnknownCapability,
                ) => {}
            None => return Err(CapabilityAvailabilityError::InvalidRecordedAvailability),
            Some(e) => {
                evaluated_at
                    .checked_duration_since(e.health().observed_at())
                    .map_err(CapabilityAvailabilityError::InvalidEvaluationTime)?;
                let stale = evaluated_at.as_nanos() >= e.valid_until().as_nanos();
                let unhealthy = e.health().status() != HealthStatus::Healthy;
                let consistent = match status {
                    CapabilityStatus::Unavailable(
                        CapabilityUnavailableReason::UnknownCapability,
                    ) => false,
                    CapabilityStatus::Unavailable(CapabilityUnavailableReason::StaleEvidence) => {
                        stale
                    }
                    CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnhealthyDevice) => {
                        !stale && unhealthy
                    }
                    CapabilityStatus::Unavailable(
                        CapabilityUnavailableReason::MissingConfiguration,
                    ) => !stale && !unhealthy && e.configuration_revision().is_none(),
                    CapabilityStatus::Available
                    | CapabilityStatus::Unavailable(
                        CapabilityUnavailableReason::InvalidLifecycleState
                        | CapabilityUnavailableReason::OperatingModeRestriction,
                    ) => !stale && !unhealthy,
                };
                if !consistent {
                    return Err(CapabilityAvailabilityError::InvalidRecordedAvailability);
                }
            }
        }
        Ok(Self {
            capability_id,
            evaluated_at,
            evidence,
            status,
        })
    }
    /// Creates an unavailable result for an unregistered capability.
    #[must_use]
    pub const fn unknown(capability_id: CapabilityId, evaluated_at: Timestamp) -> Self {
        Self {
            capability_id,
            evaluated_at,
            evidence: None,
            status: CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability),
        }
    }

    /// Returns the evaluated capability identity.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }

    /// Returns when this availability result was derived.
    #[must_use]
    pub const fn evaluated_at(self) -> Timestamp {
        self.evaluated_at
    }

    /// Returns the typed availability status.
    #[must_use]
    pub const fn status(self) -> CapabilityStatus {
        self.status
    }

    /// Returns local evidence, or `None` for an unknown capability.
    #[must_use]
    pub const fn evidence(self) -> Option<CapabilityEvidence> {
        self.evidence
    }

    /// Requires this result to prove availability and freshness at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns a typed unavailable reason or an incoherent check-time error.
    pub fn require_available_at(
        self,
        checked_at: Timestamp,
    ) -> Result<(), CapabilityAvailabilityError> {
        checked_at
            .checked_duration_since(self.evaluated_at)
            .map_err(CapabilityAvailabilityError::InvalidCheckTime)?;
        if let CapabilityStatus::Unavailable(reason) = self.status {
            return Err(CapabilityAvailabilityError::Unavailable(reason));
        }
        let evidence = self
            .evidence
            .ok_or(CapabilityAvailabilityError::Unavailable(
                CapabilityUnavailableReason::UnknownCapability,
            ))?;
        if checked_at.as_nanos() >= evidence.valid_until.as_nanos() {
            return Err(CapabilityAvailabilityError::Unavailable(
                CapabilityUnavailableReason::StaleEvidence,
            ));
        }
        Ok(())
    }
}

/// Failure to construct, evaluate, or consume capability evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityAvailabilityError {
    /// Recorded status and original evidence are structurally inconsistent.
    InvalidRecordedAvailability,
    /// The evidence validity interval is incoherent.
    InvalidValidity(TimeError),
    /// The evaluation precedes or uses another clock than the observation.
    InvalidEvaluationTime(TimeError),
    /// A later availability check uses incoherent time.
    InvalidCheckTime(TimeError),
    /// The capability does not prove current availability.
    Unavailable(CapabilityUnavailableReason),
}

impl fmt::Display for CapabilityAvailabilityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRecordedAvailability => {
                formatter.write_str("invalid recorded capability assertions")
            }
            Self::InvalidValidity(error) => write!(formatter, "invalid evidence validity: {error}"),
            Self::InvalidEvaluationTime(error) => {
                write!(formatter, "invalid capability evaluation time: {error}")
            }
            Self::InvalidCheckTime(error) => {
                write!(formatter, "invalid capability check time: {error}")
            }
            Self::Unavailable(reason) => write!(formatter, "capability unavailable: {reason:?}"),
        }
    }
}

impl Error for CapabilityAvailabilityError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error)
            | Self::InvalidEvaluationTime(error)
            | Self::InvalidCheckTime(error) => Some(error),
            Self::Unavailable(_) | Self::InvalidRecordedAvailability => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
    const DEVICE: DeviceId = DeviceId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn descriptor() -> CapabilityDescriptor {
        CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        )
    }

    fn evidence(status: HealthStatus, valid_until: u64) -> CapabilityEvidence {
        CapabilityEvidence::new(
            Health::new(status, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(3)),
            time(valid_until),
        )
        .expect("test evidence has coherent validity")
    }

    #[test]
    fn test_evaluate_matching_fresh_evidence_is_available() {
        let availability = descriptor()
            .evaluate(evidence(HealthStatus::Healthy, 30), time(20))
            .expect("evaluation time is coherent");

        assert_eq!(availability.status(), CapabilityStatus::Available);
        assert_eq!(availability.capability_id(), CAPABILITY);
        assert!(availability.require_available_at(time(29)).is_ok());
    }

    #[test]
    fn test_evaluate_unhealthy_device_is_unavailable() {
        let availability = descriptor()
            .evaluate(evidence(HealthStatus::Unhealthy, 30), time(20))
            .expect("evaluation time is coherent");

        assert_eq!(
            availability.status(),
            CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnhealthyDevice)
        );
    }

    #[test]
    fn test_evaluate_stale_evidence_has_precedence() {
        let availability = descriptor()
            .evaluate(evidence(HealthStatus::Unhealthy, 20), time(20))
            .expect("evaluation time is coherent");

        assert_eq!(
            availability.status(),
            CapabilityStatus::Unavailable(CapabilityUnavailableReason::StaleEvidence)
        );
    }

    #[test]
    fn test_require_available_at_rejects_evidence_that_became_stale() {
        let availability = descriptor()
            .evaluate(evidence(HealthStatus::Healthy, 30), time(20))
            .expect("evaluation time is coherent");

        assert_eq!(
            availability.require_available_at(time(30)),
            Err(CapabilityAvailabilityError::Unavailable(
                CapabilityUnavailableReason::StaleEvidence
            ))
        );
    }

    #[test]
    fn test_evaluate_missing_required_configuration_is_unavailable() {
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            None,
            time(30),
        )
        .expect("test evidence has coherent validity");

        assert_eq!(
            descriptor()
                .evaluate(evidence, time(20))
                .expect("evaluation time is coherent")
                .status(),
            CapabilityStatus::Unavailable(CapabilityUnavailableReason::MissingConfiguration)
        );
    }
    #[test]
    fn recorded_capability_preserves_original_evaluation_and_every_closed_reason() {
        let healthy = evidence(HealthStatus::Healthy, 30);
        let inactive = CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Stopped,
            OperatingMode::Autonomous,
            true,
        );
        let manual = CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Manual,
            true,
        );
        let unconfigured = CapabilityEvidence::new(
            healthy.health(),
            healthy.lifecycle(),
            healthy.operating_mode(),
            None,
            healthy.valid_until(),
        )
        .expect("original evidence");
        let originals = [
            descriptor().evaluate(healthy, time(20)).expect("available"),
            CapabilityAvailability::unknown(CAPABILITY, time(20)),
            descriptor()
                .evaluate(evidence(HealthStatus::Unhealthy, 30), time(20))
                .expect("unhealthy"),
            descriptor().evaluate(healthy, time(30)).expect("stale"),
            inactive.evaluate(healthy, time(20)).expect("lifecycle"),
            manual.evaluate(healthy, time(20)).expect("mode"),
            descriptor()
                .evaluate(unconfigured, time(20))
                .expect("configuration"),
        ];
        for original in originals {
            let reopened = CapabilityAvailability::from_recorded(
                original.capability_id(),
                original.evaluated_at(),
                original.evidence(),
                original.status(),
            )
            .expect("recorded shape");
            assert_eq!(reopened, original);
            assert_eq!(reopened.evaluated_at(), original.evaluated_at());
        }
    }
    #[test]
    fn recorded_capability_rejects_inconsistent_absence_health_expiry_and_time() {
        let healthy = evidence(HealthStatus::Healthy, 30);
        for (at, evidence, status) in [
            (time(20), None, CapabilityStatus::Available),
            (
                time(20),
                Some(healthy),
                CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability),
            ),
            (time(30), Some(healthy), CapabilityStatus::Available),
            (
                time(20),
                Some(evidence(HealthStatus::Unhealthy, 30)),
                CapabilityStatus::Available,
            ),
            (
                time(20),
                Some(healthy),
                CapabilityStatus::Unavailable(CapabilityUnavailableReason::StaleEvidence),
            ),
            (
                time(20),
                Some(healthy),
                CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnhealthyDevice),
            ),
            (
                time(20),
                Some(healthy),
                CapabilityStatus::Unavailable(CapabilityUnavailableReason::MissingConfiguration),
            ),
            (time(9), Some(healthy), CapabilityStatus::Available),
        ] {
            assert!(
                CapabilityAvailability::from_recorded(CAPABILITY, at, evidence, status).is_err()
            );
        }
        assert!(
            CapabilityAvailability::from_recorded(
                CapabilityId::from_u128(0),
                time(20),
                None,
                CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability)
            )
            .is_err()
        );
    }
}
