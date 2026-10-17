//! Stable, erased-free lineage contracts for bounded state read views.

use std::{error::Error, fmt};

use crate::{StateFieldId, StateSourceId, StateVersion, TimeError, Timestamp};

/// Maximum number of fields that a model or policy context may bind without
/// introducing an erased or unbounded state container.
pub const MAX_BOUND_STATE_FIELDS: usize = 8;

/// A validated, immutable binding of a model or policy decision to a fixed
/// heterogeneous state view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateViewBinding<const FIELDS: usize> {
    lineage: StateViewLineage<FIELDS>,
}

impl<const FIELDS: usize> StateViewBinding<FIELDS> {
    /// Creates a binding after validating shape, clocks, and freshness at the
    /// lineage's own read instant.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewLineageError`] when the lineage is malformed or any
    /// field is stale at the requested instant.
    pub fn new(lineage: StateViewLineage<FIELDS>) -> Result<Self, StateViewLineageError> {
        lineage.validate_at(lineage.at())?;
        Ok(Self { lineage })
    }

    /// Returns the exact validated lineage.
    #[must_use]
    pub const fn lineage(self) -> StateViewLineage<FIELDS> {
        self.lineage
    }

    /// Returns the view read instant.
    #[must_use]
    pub const fn at(self) -> Timestamp {
        self.lineage.at()
    }

    /// Returns whether the binding contains a field identity.
    #[must_use]
    pub fn contains(self, field_id: StateFieldId) -> bool {
        self.lineage.contains(field_id)
    }
}

/// Exact provenance retained for one field in a state read view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateFieldLineage {
    field_id: StateFieldId,
    source: StateSourceId,
    version: StateVersion,
    observed_at: Timestamp,
    valid_until: Timestamp,
}

impl StateFieldLineage {
    /// Creates a field lineage record from validated snapshot metadata.
    #[must_use]
    pub const fn new(
        field_id: StateFieldId,
        source: StateSourceId,
        version: StateVersion,
        observed_at: Timestamp,
        valid_until: Timestamp,
    ) -> Self {
        Self {
            field_id,
            source,
            version,
            observed_at,
            valid_until,
        }
    }

    /// Returns the logical field identity.
    #[must_use]
    pub const fn field_id(self) -> StateFieldId {
        self.field_id
    }
    /// Returns the source that produced the field.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }
    /// Returns the source-local monotonic version.
    #[must_use]
    pub const fn version(self) -> StateVersion {
        self.version
    }
    /// Returns when the field was observed.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns the exclusive freshness deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
}

/// Fixed-size, exact lineage for all fields in one immutable state view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateViewLineage<const FIELDS: usize> {
    at: Timestamp,
    fields: [StateFieldLineage; FIELDS],
}

impl<const FIELDS: usize> StateViewLineage<FIELDS> {
    /// Creates a lineage record in the view's policy order.
    #[must_use]
    pub const fn new(at: Timestamp, fields: [StateFieldLineage; FIELDS]) -> Self {
        Self { at, fields }
    }

    /// Returns the requested read instant.
    #[must_use]
    pub const fn at(self) -> Timestamp {
        self.at
    }
    /// Returns exact field/source/version/time provenance in policy order.
    #[must_use]
    pub const fn fields(self) -> [StateFieldLineage; FIELDS] {
        self.fields
    }

    /// Validates the fixed lineage shape and all timestamp relationships.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewLineageError`] for an empty view, duplicate field,
    /// incomparable clocks, or an invalid field validity interval.
    pub fn validate(self) -> Result<(), StateViewLineageError> {
        if FIELDS == 0 {
            return Err(StateViewLineageError::ZeroFields);
        }
        let mut clock = None;
        for (index, field) in self.fields.iter().enumerate() {
            if self.fields[..index]
                .iter()
                .any(|previous| previous.field_id() == field.field_id())
            {
                return Err(StateViewLineageError::DuplicateField(field.field_id()));
            }
            field
                .valid_until()
                .checked_duration_since(field.observed_at())
                .map_err(StateViewLineageError::InvalidFieldTime)?;
            if let Some(expected) = clock {
                if expected != field.observed_at().domain() {
                    return Err(StateViewLineageError::ClockMismatch {
                        field_id: field.field_id(),
                    });
                }
            } else {
                clock = Some(field.observed_at().domain());
            }
        }
        Ok(())
    }

    /// Validates that every field is fresh at the view's requested instant.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewLineageError`] when shape validation fails, a field
    /// is stale, or the requested time cannot be compared safely.
    pub fn validate_at(self, at: Timestamp) -> Result<(), StateViewLineageError> {
        self.validate()?;
        if self.at != at {
            return Err(StateViewLineageError::ViewTimeMismatch {
                expected: self.at,
                actual: at,
            });
        }
        for field in self.fields {
            at.checked_duration_since(field.observed_at())
                .map_err(StateViewLineageError::InvalidFieldTime)?;
            if at.as_nanos() >= field.valid_until().as_nanos() {
                return Err(StateViewLineageError::StaleField(field.field_id()));
            }
        }
        Ok(())
    }

    /// Returns whether the view contains the given field identity.
    #[must_use]
    pub fn contains(self, field_id: StateFieldId) -> bool {
        self.fields.iter().any(|field| field.field_id() == field_id)
    }
}

/// Failure to validate a fixed heterogeneous state lineage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateViewLineageError {
    /// A state view must contain at least one field.
    ZeroFields,
    /// One field identity appeared more than once.
    DuplicateField(StateFieldId),
    /// A field's validity interval is malformed or uses another clock.
    InvalidFieldTime(TimeError),
    /// Fields use incomparable observation clocks.
    ClockMismatch {
        /// Field whose observation clock differed from the first field.
        field_id: StateFieldId,
    },
    /// The view was checked at a different instant than its lineage declares.
    ViewTimeMismatch {
        /// Time encoded in the lineage.
        expected: Timestamp,
        /// Time supplied to validation.
        actual: Timestamp,
    },
    /// A field is stale at the requested view instant.
    StaleField(StateFieldId),
}

impl fmt::Display for StateViewLineageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroFields => formatter.write_str("state lineage must contain a field"),
            Self::DuplicateField(field_id) => write!(formatter, "state lineage repeats {field_id}"),
            Self::InvalidFieldTime(error) => {
                write!(formatter, "invalid state lineage time: {error}")
            }
            Self::ClockMismatch { field_id } => {
                write!(
                    formatter,
                    "state lineage field {field_id} uses another clock"
                )
            }
            Self::ViewTimeMismatch { expected, actual } => write!(
                formatter,
                "state lineage view time mismatch: expected {expected:?}, got {actual:?}"
            ),
            Self::StaleField(field_id) => {
                write!(formatter, "state lineage field {field_id} is stale")
            }
        }
    }
}

impl Error for StateViewLineageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidFieldTime(error) => Some(error),
            Self::ZeroFields
            | Self::DuplicateField(_)
            | Self::ClockMismatch { .. }
            | Self::ViewTimeMismatch { .. }
            | Self::StaleField(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    #[test]
    fn lineage_retains_ordered_provenance() {
        let time = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            10,
        );
        let first = StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
            StateVersion::new(3),
            time,
            time,
        );
        let second = StateFieldLineage::new(
            StateFieldId::from_u128(4),
            StateSourceId::from_u128(5),
            StateVersion::new(6),
            time,
            time,
        );
        let lineage = StateViewLineage::new(time, [first, second]);
        assert_eq!(lineage.at(), time);
        assert_eq!(lineage.fields(), [first, second]);
    }

    #[test]
    fn lineage_validates_heterogeneous_freshness_and_shape() {
        let observed = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            10,
        );
        let at = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            20,
        );
        let first = StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
            StateVersion::new(3),
            observed,
            Timestamp::from_nanos(observed.domain(), 40),
        );
        let second = StateFieldLineage::new(
            StateFieldId::from_u128(4),
            StateSourceId::from_u128(5),
            StateVersion::new(6),
            observed,
            Timestamp::from_nanos(observed.domain(), 50),
        );
        let lineage = StateViewLineage::new(at, [first, second]);
        assert!(lineage.validate_at(at).is_ok());
        assert!(lineage.contains(StateFieldId::from_u128(4)));
        assert!(matches!(
            lineage.validate_at(Timestamp::from_nanos(observed.domain(), 40)),
            Err(StateViewLineageError::ViewTimeMismatch { .. })
        ));
    }

    #[test]
    fn lineage_rejects_duplicate_or_mixed_clock_fields() {
        let first_time = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            10,
        );
        let second_time = Timestamp::from_nanos(
            ClockDomain::simulation(1).expect("test clock identity is non-zero"),
            10,
        );
        let first = StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
            StateVersion::new(1),
            first_time,
            first_time,
        );
        let duplicate = StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(3),
            StateVersion::new(2),
            first_time,
            first_time,
        );
        assert!(matches!(
            StateViewLineage::new(first_time, [first, duplicate]).validate(),
            Err(StateViewLineageError::DuplicateField(_))
        ));
        let mixed = StateFieldLineage::new(
            StateFieldId::from_u128(4),
            StateSourceId::from_u128(5),
            StateVersion::new(1),
            second_time,
            second_time,
        );
        assert!(matches!(
            StateViewLineage::new(first_time, [first, mixed]).validate(),
            Err(StateViewLineageError::ClockMismatch { .. })
        ));
    }

    #[test]
    fn state_view_binding_is_the_validated_policy_model_boundary() {
        let observed = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            10,
        );
        let valid_until = Timestamp::from_nanos(observed.domain(), 50);
        let first = StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
            StateVersion::new(1),
            observed,
            valid_until,
        );
        let second = StateFieldLineage::new(
            StateFieldId::from_u128(3),
            StateSourceId::from_u128(4),
            StateVersion::new(2),
            observed,
            valid_until,
        );
        let binding = StateViewBinding::new(StateViewLineage::new(observed, [first, second]))
            .expect("lineage is fresh at its read instant");
        assert_eq!(binding.at(), observed);
        assert!(binding.contains(StateFieldId::from_u128(3)));
        assert_eq!(binding.lineage().fields(), [first, second]);
    }
}
