use crate::Timestamp;

/// Coarse health classification for a runtime component or device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HealthStatus {
    /// No trustworthy health observation is currently available.
    Unknown,
    /// The component satisfies its declared health contract.
    Healthy,
    /// The component can operate with a declared limitation or fallback.
    Degraded,
    /// The component does not satisfy its operational health contract.
    Unhealthy,
}

/// A health observation tied to the time at which it was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Health {
    observed_at: Timestamp,
    status: HealthStatus,
}

impl Health {
    /// Creates a timestamped health observation.
    #[must_use]
    pub const fn new(status: HealthStatus, observed_at: Timestamp) -> Self {
        Self {
            observed_at,
            status,
        }
    }

    /// Returns the observed health status.
    #[must_use]
    pub const fn status(self) -> HealthStatus {
        self.status
    }

    /// Returns when this health status was observed.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    #[test]
    fn test_health_preserves_status_and_observation_time() {
        let observed_at = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            42,
        );
        let health = Health::new(HealthStatus::Degraded, observed_at);

        assert_eq!(health.status(), HealthStatus::Degraded);
        assert_eq!(health.observed_at(), observed_at);
    }
}
