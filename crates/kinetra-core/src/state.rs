use std::{error::Error, fmt, time::Duration};

use crate::{StateSourceId, TimeError, Timestamp};

/// Monotonic version of a state value within one owning source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateVersion(u64);

impl StateVersion {
    /// Creates a state version from its numeric representation.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric version.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next version without wrapping on overflow.
    ///
    /// # Errors
    ///
    /// Returns [`StateVersionError::Overflow`] when this version is `u64::MAX`.
    pub const fn checked_next(self) -> Result<Self, StateVersionError> {
        match self.0.checked_add(1) {
            Some(next) => Ok(Self(next)),
            None => Err(StateVersionError::Overflow),
        }
    }
}

/// Failure to produce a valid state version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateVersionError {
    /// Incrementing the version would wrap its numeric representation.
    Overflow,
}

impl fmt::Display for StateVersionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overflow => formatter.write_str("state version overflowed"),
        }
    }
}

impl Error for StateVersionError {}

/// A typed state value with ownership, version, observation time, and validity.
///
/// Validity uses a half-open interval: a snapshot is fresh before `valid_until`
/// and stale exactly at or after `valid_until`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateSnapshot<T> {
    observed_at: Timestamp,
    source: StateSourceId,
    state: T,
    valid_until: Timestamp,
    version: StateVersion,
}

impl<T> StateSnapshot<T> {
    /// Creates a snapshot with an explicit validity deadline.
    ///
    /// # Errors
    ///
    /// Returns [`StateSnapshotError::InvalidValidity`] when `valid_until` uses a
    /// different clock or occurs before `observed_at`.
    pub fn new(
        state: T,
        version: StateVersion,
        source: StateSourceId,
        observed_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, StateSnapshotError> {
        valid_until
            .checked_duration_since(observed_at)
            .map_err(StateSnapshotError::InvalidValidity)?;

        Ok(Self {
            observed_at,
            source,
            state,
            valid_until,
            version,
        })
    }

    /// Creates a snapshot whose deadline is derived from a time-to-live value.
    ///
    /// # Errors
    ///
    /// Returns [`StateSnapshotError::InvalidValidity`] when computing the
    /// deadline overflows the timestamp representation.
    pub fn with_ttl(
        state: T,
        version: StateVersion,
        source: StateSourceId,
        observed_at: Timestamp,
        time_to_live: Duration,
    ) -> Result<Self, StateSnapshotError> {
        let valid_until = observed_at
            .checked_add(time_to_live)
            .map_err(StateSnapshotError::InvalidValidity)?;

        Self::new(state, version, source, observed_at, valid_until)
    }

    /// Borrows the state value.
    #[must_use]
    pub const fn state(&self) -> &T {
        &self.state
    }

    /// Consumes the snapshot and returns its state value.
    #[must_use]
    pub fn into_state(self) -> T {
        self.state
    }

    /// Returns the state version assigned by its owning source.
    #[must_use]
    pub const fn version(&self) -> StateVersion {
        self.version
    }

    /// Returns the source that owns and produced this state value.
    #[must_use]
    pub const fn source(&self) -> StateSourceId {
        self.source
    }

    /// Returns when the state was observed.
    #[must_use]
    pub const fn observed_at(&self) -> Timestamp {
        self.observed_at
    }

    /// Returns the exclusive validity deadline.
    #[must_use]
    pub const fn valid_until(&self) -> Timestamp {
        self.valid_until
    }

    /// Computes the age of the observation at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError`] when `checked_at` uses another clock or occurs
    /// before the observation.
    pub fn age_at(&self, checked_at: Timestamp) -> Result<Duration, TimeError> {
        checked_at.checked_duration_since(self.observed_at)
    }

    /// Returns whether the snapshot is stale at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError`] when `checked_at` uses another clock or occurs
    /// before the observation.
    pub fn is_stale_at(&self, checked_at: Timestamp) -> Result<bool, TimeError> {
        self.age_at(checked_at)?;
        Ok(checked_at.as_nanos() >= self.valid_until.as_nanos())
    }

    /// Requires the snapshot to be fresh at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`StateFreshnessError::InvalidCheckTime`] when the time cannot be
    /// compared safely, or [`StateFreshnessError::Stale`] at and after the
    /// snapshot's validity deadline.
    pub fn require_fresh_at(&self, checked_at: Timestamp) -> Result<(), StateFreshnessError> {
        if self
            .is_stale_at(checked_at)
            .map_err(StateFreshnessError::InvalidCheckTime)?
        {
            return Err(StateFreshnessError::Stale {
                checked_at,
                valid_until: self.valid_until,
                version: self.version,
            });
        }

        Ok(())
    }
}

/// Failure to construct a state snapshot with coherent validity metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateSnapshotError {
    /// The observation and validity timestamps do not form a valid interval.
    InvalidValidity(TimeError),
}

impl fmt::Display for StateSnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValidity(error) => write!(formatter, "invalid state validity: {error}"),
        }
    }
}

impl Error for StateSnapshotError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error) => Some(error),
        }
    }
}

/// Failure to prove that a state snapshot is fresh at a requested time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateFreshnessError {
    /// The check time cannot be compared safely with the snapshot.
    InvalidCheckTime(TimeError),
    /// The snapshot reached or passed its exclusive validity deadline.
    Stale {
        /// Time at which freshness was checked.
        checked_at: Timestamp,
        /// Exclusive deadline carried by the snapshot.
        valid_until: Timestamp,
        /// Version of the stale state.
        version: StateVersion,
    },
}

impl fmt::Display for StateFreshnessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCheckTime(error) => {
                write!(formatter, "cannot evaluate state freshness: {error}")
            }
            Self::Stale {
                checked_at,
                valid_until,
                version,
            } => write!(
                formatter,
                "state version {} is stale at {}ns; validity ended at {}ns",
                version.get(),
                checked_at.as_nanos(),
                valid_until.as_nanos()
            ),
        }
    }
}

impl Error for StateFreshnessError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidCheckTime(error) => Some(error),
            Self::Stale { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    const SOURCE: StateSourceId = StateSourceId::from_u128(7);
    const VERSION: StateVersion = StateVersion::new(3);

    fn timestamp(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn snapshot() -> StateSnapshot<&'static str> {
        StateSnapshot::new("ready", VERSION, SOURCE, timestamp(100), timestamp(200))
            .expect("test snapshot has a coherent validity interval")
    }

    #[test]
    fn test_state_version_checked_next_increments() {
        assert_eq!(
            StateVersion::new(9).checked_next(),
            Ok(StateVersion::new(10))
        );
    }

    #[test]
    fn test_state_version_checked_next_rejects_overflow() {
        assert_eq!(
            StateVersion::new(u64::MAX).checked_next(),
            Err(StateVersionError::Overflow)
        );
    }

    #[test]
    fn test_snapshot_preserves_state_and_metadata() {
        let snapshot = snapshot();

        assert_eq!(snapshot.state(), &"ready");
        assert_eq!(snapshot.version(), VERSION);
        assert_eq!(snapshot.source(), SOURCE);
        assert_eq!(snapshot.observed_at(), timestamp(100));
        assert_eq!(snapshot.valid_until(), timestamp(200));
    }

    #[test]
    fn test_snapshot_rejects_mixed_clock_domains() {
        let result = StateSnapshot::new(
            "ready",
            VERSION,
            SOURCE,
            timestamp(100),
            Timestamp::from_nanos(
                ClockDomain::simulation(1).expect("clock identity is non-zero"),
                200,
            ),
        );

        assert_eq!(
            result,
            Err(StateSnapshotError::InvalidValidity(
                TimeError::ClockDomainMismatch {
                    start: ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                    end: ClockDomain::simulation(1).expect("clock identity is non-zero"),
                }
            ))
        );
    }

    #[test]
    fn test_snapshot_rejects_deadline_before_observation() {
        let result = StateSnapshot::new("ready", VERSION, SOURCE, timestamp(100), timestamp(99));

        assert_eq!(
            result,
            Err(StateSnapshotError::InvalidValidity(
                TimeError::BeforeStart {
                    start_nanos: 100,
                    end_nanos: 99,
                }
            ))
        );
    }

    #[test]
    fn test_with_ttl_derives_deadline_from_observation() {
        let snapshot = StateSnapshot::with_ttl(
            "ready",
            VERSION,
            SOURCE,
            timestamp(100),
            Duration::from_nanos(50),
        )
        .expect("small TTL fits the timestamp representation");

        assert_eq!(snapshot.valid_until(), timestamp(150));
    }

    #[test]
    fn test_age_at_returns_elapsed_time() {
        assert_eq!(
            snapshot().age_at(timestamp(125)),
            Ok(Duration::from_nanos(25))
        );
    }

    #[test]
    fn test_is_stale_at_returns_false_before_deadline() {
        assert_eq!(snapshot().is_stale_at(timestamp(199)), Ok(false));
    }

    #[test]
    fn test_is_stale_at_returns_true_at_deadline() {
        assert_eq!(snapshot().is_stale_at(timestamp(200)), Ok(true));
    }

    #[test]
    fn test_is_stale_at_rejects_time_before_observation() {
        assert_eq!(
            snapshot().is_stale_at(timestamp(99)),
            Err(TimeError::BeforeStart {
                start_nanos: 100,
                end_nanos: 99,
            })
        );
    }

    #[test]
    fn test_require_fresh_at_returns_stale_context() {
        assert_eq!(
            snapshot().require_fresh_at(timestamp(250)),
            Err(StateFreshnessError::Stale {
                checked_at: timestamp(250),
                valid_until: timestamp(200),
                version: VERSION,
            })
        );
    }
}
