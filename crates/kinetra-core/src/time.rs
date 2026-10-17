use std::{error::Error, fmt, time::Duration};

/// Identifies one concrete clock instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockId([u8; 16]);

impl ClockId {
    /// Creates a clock identifier, rejecting the reserved zero value.
    #[must_use]
    pub const fn new(value: u128) -> Option<Self> {
        if value == 0 {
            None
        } else {
            Some(Self(value.to_be_bytes()))
        }
    }

    /// Returns the numeric clock identifier.
    #[must_use]
    pub const fn get(self) -> u128 {
        u128::from_be_bytes(self.0)
    }
}

/// Classifies how a clock progresses without identifying its epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClockKind {
    /// A process or system monotonic clock suitable for measuring intervals.
    Monotonic,
    /// A civil or wall clock that may be adjusted.
    Realtime,
    /// A simulation clock controlled by a simulator.
    Simulation,
    /// A clock supplied by an external device or subsystem.
    External,
}

/// The concrete clock whose epoch and progression give a timestamp meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClockDomain {
    kind: ClockKind,
    id: ClockId,
}

impl ClockDomain {
    /// Creates a domain from a clock kind and explicit instance identity.
    #[must_use]
    pub const fn new(kind: ClockKind, id: ClockId) -> Self {
        Self { kind, id }
    }

    /// Creates a monotonic clock domain with an explicit instance identity.
    #[must_use]
    pub const fn monotonic(id: u128) -> Option<Self> {
        Self::from_raw(ClockKind::Monotonic, id)
    }

    /// Creates a realtime clock domain with an explicit instance identity.
    #[must_use]
    pub const fn realtime(id: u128) -> Option<Self> {
        Self::from_raw(ClockKind::Realtime, id)
    }

    /// Creates a simulation clock domain with an explicit instance identity.
    #[must_use]
    pub const fn simulation(id: u128) -> Option<Self> {
        Self::from_raw(ClockKind::Simulation, id)
    }

    /// Creates an external clock domain with an explicit instance identity.
    #[must_use]
    pub const fn external(id: u128) -> Option<Self> {
        Self::from_raw(ClockKind::External, id)
    }

    const fn from_raw(kind: ClockKind, id: u128) -> Option<Self> {
        match ClockId::new(id) {
            Some(id) => Some(Self::new(kind, id)),
            None => None,
        }
    }

    /// Returns the clock's progression kind.
    #[must_use]
    pub const fn kind(self) -> ClockKind {
        self.kind
    }

    /// Returns the identity of the concrete clock instance.
    #[must_use]
    pub const fn id(self) -> ClockId {
        self.id
    }
}

/// A nanosecond timestamp tied to an explicit clock domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timestamp {
    domain: ClockDomain,
    nanos: u64,
}

impl Timestamp {
    /// Creates a timestamp in `domain` at `nanos` from that clock's epoch.
    #[must_use]
    pub const fn from_nanos(domain: ClockDomain, nanos: u64) -> Self {
        Self { domain, nanos }
    }

    /// Returns the timestamp's clock domain.
    #[must_use]
    pub const fn domain(self) -> ClockDomain {
        self.domain
    }

    /// Returns nanoseconds from the clock domain's epoch.
    #[must_use]
    pub const fn as_nanos(self) -> u64 {
        self.nanos
    }

    /// Computes the elapsed duration from `earlier` to this timestamp.
    ///
    /// Timestamps from different clock domains are never compared implicitly.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError::ClockDomainMismatch`] when the timestamps use
    /// different clocks, or [`TimeError::BeforeStart`] when this timestamp is
    /// earlier than `earlier`.
    pub fn checked_duration_since(self, earlier: Self) -> Result<Duration, TimeError> {
        if self.domain != earlier.domain {
            return Err(TimeError::ClockDomainMismatch {
                start: earlier.domain,
                end: self.domain,
            });
        }

        let nanos = self
            .nanos
            .checked_sub(earlier.nanos)
            .ok_or(TimeError::BeforeStart {
                start_nanos: earlier.nanos,
                end_nanos: self.nanos,
            })?;

        Ok(Duration::from_nanos(nanos))
    }

    /// Adds a duration without silently overflowing the timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError::Overflow`] when the duration or resulting timestamp
    /// cannot be represented in nanoseconds by a `u64`.
    pub fn checked_add(self, duration: Duration) -> Result<Self, TimeError> {
        let additional_nanos =
            u64::try_from(duration.as_nanos()).map_err(|_| TimeError::Overflow)?;
        let nanos = self
            .nanos
            .checked_add(additional_nanos)
            .ok_or(TimeError::Overflow)?;

        Ok(Self::from_nanos(self.domain, nanos))
    }
}

/// Failure produced by a time operation that would be ambiguous or invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeError {
    /// The operation attempted to compare unrelated clocks.
    ClockDomainMismatch {
        /// Clock domain of the earlier timestamp.
        start: ClockDomain,
        /// Clock domain of the later timestamp.
        end: ClockDomain,
    },
    /// The timestamp expected to be later was before the start timestamp.
    BeforeStart {
        /// Nanoseconds of the expected start.
        start_nanos: u64,
        /// Nanoseconds of the expected end.
        end_nanos: u64,
    },
    /// The result cannot be represented by a Kinetra timestamp.
    Overflow,
}

impl fmt::Display for TimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClockDomainMismatch { start, end } => {
                write!(formatter, "clock domain mismatch: {start:?} != {end:?}")
            }
            Self::BeforeStart {
                start_nanos,
                end_nanos,
            } => write!(
                formatter,
                "end timestamp {end_nanos}ns is before start timestamp {start_nanos}ns"
            ),
            Self::Overflow => formatter.write_str("timestamp operation overflowed"),
        }
    }
}

impl Error for TimeError {}

#[cfg(test)]
const fn clock(kind: ClockKind, id: u128) -> ClockDomain {
    let Some(id) = ClockId::new(id) else {
        panic!("test clock identity must be non-zero");
    };
    ClockDomain::new(kind, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_checked_duration_since_same_clock_returns_duration() {
        let start = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 10);
        let end = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 25);

        assert_eq!(
            end.checked_duration_since(start),
            Ok(Duration::from_nanos(15))
        );
    }

    #[test]
    fn test_checked_duration_since_different_clocks_rejects_comparison() {
        let start = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 10);
        let end = Timestamp::from_nanos(clock(ClockKind::Simulation, 2), 25);

        assert_eq!(
            end.checked_duration_since(start),
            Err(TimeError::ClockDomainMismatch {
                start: clock(ClockKind::Monotonic, 1),
                end: clock(ClockKind::Simulation, 2),
            })
        );
    }

    #[test]
    fn test_checked_duration_since_earlier_end_rejects_order() {
        let start = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 25);
        let end = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 10);

        assert_eq!(
            end.checked_duration_since(start),
            Err(TimeError::BeforeStart {
                start_nanos: 25,
                end_nanos: 10,
            })
        );
    }

    #[test]
    fn test_checked_add_preserves_clock_domain() {
        let domain = clock(ClockKind::Simulation, 1);
        let timestamp = Timestamp::from_nanos(domain, 10);

        assert_eq!(
            timestamp.checked_add(Duration::from_nanos(5)),
            Ok(Timestamp::from_nanos(domain, 15))
        );
    }

    #[test]
    fn test_checked_add_rejects_overflow() {
        let timestamp = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), u64::MAX);

        assert_eq!(
            timestamp.checked_add(Duration::from_nanos(1)),
            Err(TimeError::Overflow)
        );
    }

    #[test]
    fn test_same_kind_different_instance_rejects_comparison() {
        let start = Timestamp::from_nanos(clock(ClockKind::Monotonic, 1), 10);
        let end = Timestamp::from_nanos(clock(ClockKind::Monotonic, 2), 25);

        assert!(matches!(
            end.checked_duration_since(start),
            Err(TimeError::ClockDomainMismatch { .. })
        ));
    }
}
