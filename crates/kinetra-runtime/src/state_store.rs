//! Fixed-capacity, single-writer stores for robot and world state fields.
//!
//! The stores keep only typed snapshots and ownership metadata. They do not
//! own devices, bulk payloads, an async runtime, or a blocking wait path.

use std::{error::Error, fmt};

use kinetra_core::{
    EventCreationError, EventId, ExecutionEventPayload, ExecutionId, StateFieldId, StateSnapshot,
    StateSourceId, StateVersion, TimeError, Timestamp,
};

use crate::recording::{BoundedEventRecorder, RecordOutcome, RecorderError};

pub use kinetra_core::{
    StateFieldLineage, StateViewBinding, StateViewLineage, StateViewLineageError,
};

/// Declares the sole producer allowed to publish one state field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateFieldDescriptor {
    field_id: StateFieldId,
    source: StateSourceId,
}

impl StateFieldDescriptor {
    /// Creates a field descriptor with an explicit owning source.
    #[must_use]
    pub const fn new(field_id: StateFieldId, source: StateSourceId) -> Self {
        Self { field_id, source }
    }

    /// Returns the logical field identity.
    #[must_use]
    pub const fn field_id(self) -> StateFieldId {
        self.field_id
    }

    /// Returns the sole source allowed to publish this field.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }
}

/// A fresh or stale value found in a bounded state store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateReadOutcome<'a, T> {
    /// The value is valid at the requested read time.
    Fresh(&'a StateSnapshot<T>),
    /// The field exists, but its validity deadline has passed.
    Stale(&'a StateSnapshot<T>),
}

impl<T> StateReadOutcome<'_, T> {
    /// Returns the retained snapshot regardless of freshness.
    #[must_use]
    pub const fn snapshot(&self) -> &StateSnapshot<T> {
        match self {
            Self::Fresh(snapshot) | Self::Stale(snapshot) => snapshot,
        }
    }

    /// Returns whether the snapshot is fresh at the requested time.
    #[must_use]
    pub const fn is_fresh(&self) -> bool {
        matches!(self, Self::Fresh(_))
    }
}

/// Failure to register, publish, or read a state field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateStoreError {
    /// A zero-capacity store cannot retain fields.
    ZeroCapacity,
    /// The field was already registered.
    DuplicateField(StateFieldId),
    /// The descriptor table has no remaining slot.
    CapacityExhausted,
    /// The requested field has no descriptor.
    UnknownField(StateFieldId),
    /// A registered field has not received a value yet.
    Absent(StateFieldId),
    /// The snapshot source does not own the field.
    SourceMismatch {
        /// The field being published.
        field_id: StateFieldId,
        /// The registered source.
        expected: StateSourceId,
        /// The source carried by the snapshot.
        actual: StateSourceId,
    },
    /// A publication would move the field version backwards or repeat it.
    VersionRegression {
        /// The field being published.
        field_id: StateFieldId,
        /// The retained version.
        retained: StateVersion,
        /// The attempted version.
        attempted: StateVersion,
    },
    /// A publication uses an observation time before the retained value.
    ObservationTimeRegression {
        /// The field being published.
        field_id: StateFieldId,
        /// The retained observation time.
        retained: Timestamp,
        /// The attempted observation time.
        attempted: Timestamp,
    },
    /// The retained and attempted observations use incomparable clocks.
    InvalidObservationTime(TimeError),
    /// The requested read time cannot be compared with the snapshot clock.
    InvalidReadTime(TimeError),
    /// The state was not published because its episode recorder was exhausted
    /// or rejected the compact provenance event.
    Recording(RecorderError),
}

/// Policy for assembling a bounded, all-fresh state view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateViewPolicy<const FIELDS: usize> {
    fields: [StateFieldId; FIELDS],
    at: Timestamp,
}

impl<const FIELDS: usize> StateViewPolicy<FIELDS> {
    /// Creates a policy that requires every listed field to be present and
    /// fresh at `at`.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewError::ZeroFields`] or
    /// [`StateViewError::DuplicateField`] when the requested field list is not
    /// a valid bounded view definition.
    pub fn new(fields: [StateFieldId; FIELDS], at: Timestamp) -> Result<Self, StateViewError> {
        if FIELDS == 0 {
            return Err(StateViewError::ZeroFields);
        }
        for (index, field) in fields.iter().enumerate() {
            if fields[..index].contains(field) {
                return Err(StateViewError::DuplicateField(*field));
            }
        }
        Ok(Self { fields, at })
    }

    /// Returns the exact ordered field identities in this view.
    #[must_use]
    pub const fn fields(self) -> [StateFieldId; FIELDS] {
        self.fields
    }

    /// Returns the requested read instant.
    #[must_use]
    pub const fn at(self) -> Timestamp {
        self.at
    }
}

/// Failure to assemble an all-fresh bounded state view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateViewError {
    /// A view must contain at least one field.
    ZeroFields,
    /// A field identity appeared more than once.
    DuplicateField(StateFieldId),
    /// One requested field could not be read from the store.
    Store(StateStoreError),
    /// A field was present but stale at the requested instant.
    StaleField(StateFieldId),
    /// Fields in one view use incomparable clock domains.
    ClockMismatch {
        /// Field whose clock differed from the first field.
        field_id: StateFieldId,
    },
    /// A view accessor was given an index outside its fixed field list.
    FieldIndexOutOfRange {
        /// Requested array index.
        index: usize,
    },
}

impl fmt::Display for StateViewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroFields => formatter.write_str("state view must contain at least one field"),
            Self::DuplicateField(field_id) => write!(formatter, "state view repeats {field_id}"),
            Self::Store(error) => write!(formatter, "state view field unavailable: {error}"),
            Self::StaleField(field_id) => write!(formatter, "state view field {field_id} is stale"),
            Self::ClockMismatch { field_id } => {
                write!(formatter, "state view field {field_id} uses another clock")
            }
            Self::FieldIndexOutOfRange { index } => {
                write!(formatter, "state view field index {index} is out of range")
            }
        }
    }
}

impl Error for StateViewError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::ZeroFields
            | Self::DuplicateField(_)
            | Self::StaleField(_)
            | Self::ClockMismatch { .. }
            | Self::FieldIndexOutOfRange { .. } => None,
        }
    }
}

/// Immutable all-fresh read view over robot-state fields.
#[derive(Debug, Clone, Copy)]
pub struct RobotStateView<'a, T, const FIELDS: usize, const CAPACITY: usize> {
    store: &'a RobotStateStore<T, CAPACITY>,
    policy: StateViewPolicy<FIELDS>,
}

impl<T, const FIELDS: usize, const CAPACITY: usize> RobotStateView<'_, T, FIELDS, CAPACITY> {
    /// Returns the fixed ordered field identities used by this view.
    #[must_use]
    pub const fn fields(&self) -> [StateFieldId; FIELDS] {
        self.policy.fields()
    }

    /// Returns the instant at which all fields were required to be fresh.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.policy.at()
    }

    /// Returns exact source/version/time lineage for this view.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewError`] if a retained field is no longer readable.
    pub fn lineage(&self) -> Result<StateViewLineage<FIELDS>, StateViewError> {
        self.store.0.lineage(self.policy)
    }

    /// Reads one field from the already validated view.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewError::FieldIndexOutOfRange`] for an invalid fixed
    /// index, or a store error if the underlying value changed unexpectedly.
    pub fn read(&self, index: usize) -> Result<StateReadOutcome<'_, T>, StateViewError> {
        let field_id = *self
            .policy
            .fields()
            .get(index)
            .ok_or(StateViewError::FieldIndexOutOfRange { index })?;
        self.store
            .read(field_id, self.policy.at())
            .map_err(StateViewError::Store)
    }
}

/// Immutable all-fresh read view over world-state fields.
#[derive(Debug, Clone, Copy)]
pub struct WorldStateView<'a, T, const FIELDS: usize, const CAPACITY: usize> {
    store: &'a WorldStateStore<T, CAPACITY>,
    policy: StateViewPolicy<FIELDS>,
}

impl<T, const FIELDS: usize, const CAPACITY: usize> WorldStateView<'_, T, FIELDS, CAPACITY> {
    /// Returns the fixed ordered field identities used by this view.
    #[must_use]
    pub const fn fields(&self) -> [StateFieldId; FIELDS] {
        self.policy.fields()
    }

    /// Returns the instant at which all fields were required to be fresh.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.policy.at()
    }

    /// Returns exact source/version/time lineage for this view.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewError`] if a retained field is no longer readable.
    pub fn lineage(&self) -> Result<StateViewLineage<FIELDS>, StateViewError> {
        self.store.0.lineage(self.policy)
    }

    /// Reads one field from the already validated view.
    ///
    /// # Errors
    ///
    /// Returns [`StateViewError::FieldIndexOutOfRange`] for an invalid fixed
    /// index, or a store error if the underlying value changed unexpectedly.
    pub fn read(&self, index: usize) -> Result<StateReadOutcome<'_, T>, StateViewError> {
        let field_id = *self
            .policy
            .fields()
            .get(index)
            .ok_or(StateViewError::FieldIndexOutOfRange { index })?;
        self.store
            .read(field_id, self.policy.at())
            .map_err(StateViewError::Store)
    }
}

impl fmt::Display for StateStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCapacity => formatter.write_str("state store capacity must be non-zero"),
            Self::DuplicateField(field_id) => {
                write!(formatter, "state field {field_id} is duplicated")
            }
            Self::CapacityExhausted => formatter.write_str("state store capacity is exhausted"),
            Self::UnknownField(field_id) => write!(formatter, "state field {field_id} is unknown"),
            Self::Absent(field_id) => write!(formatter, "state field {field_id} has no value"),
            Self::SourceMismatch {
                field_id,
                expected,
                actual,
            } => write!(
                formatter,
                "state field {field_id} belongs to {expected}, not {actual}"
            ),
            Self::VersionRegression {
                field_id,
                retained,
                attempted,
            } => write!(
                formatter,
                "state field {field_id} version regressed from {} to {}",
                retained.get(),
                attempted.get()
            ),
            Self::ObservationTimeRegression {
                field_id,
                retained,
                attempted,
            } => write!(
                formatter,
                "state field {field_id} observation regressed from {}ns to {}ns",
                retained.as_nanos(),
                attempted.as_nanos()
            ),
            Self::InvalidObservationTime(error) => {
                write!(formatter, "invalid state observation time: {error}")
            }
            Self::InvalidReadTime(error) => write!(formatter, "invalid state read time: {error}"),
            Self::Recording(error) => {
                write!(formatter, "state publication recording failed: {error}")
            }
        }
    }
}

impl Error for StateStoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ZeroCapacity
            | Self::DuplicateField(_)
            | Self::CapacityExhausted
            | Self::UnknownField(_)
            | Self::Absent(_)
            | Self::SourceMismatch { .. }
            | Self::VersionRegression { .. }
            | Self::ObservationTimeRegression { .. } => None,
            Self::InvalidObservationTime(error) | Self::InvalidReadTime(error) => Some(error),
            Self::Recording(error) => Some(error),
        }
    }
}

#[derive(Debug)]
struct StateSlot<T> {
    field_id: StateFieldId,
    snapshot: StateSnapshot<T>,
}

/// A fixed-capacity state store with one owner per registered field.
#[derive(Debug)]
pub struct BoundedStateStore<T, const CAPACITY: usize> {
    descriptors: Box<[Option<StateFieldDescriptor>]>,
    slots: Box<[Option<StateSlot<T>>]>,
}

impl<T, const CAPACITY: usize> BoundedStateStore<T, CAPACITY> {
    /// Creates an empty, preallocated store.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError::ZeroCapacity`] when `CAPACITY` is zero.
    pub fn new() -> Result<Self, StateStoreError> {
        if CAPACITY == 0 {
            return Err(StateStoreError::ZeroCapacity);
        }
        let descriptors = (0..CAPACITY)
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let slots = (0..CAPACITY)
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Ok(Self { descriptors, slots })
    }

    /// Registers one field without allocating or replacing an existing owner.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError::DuplicateField`] for a duplicate identity or
    /// [`StateStoreError::CapacityExhausted`] when no descriptor slot remains.
    pub fn register(&mut self, descriptor: StateFieldDescriptor) -> Result<(), StateStoreError> {
        if self
            .descriptors
            .iter()
            .flatten()
            .any(|registered| registered.field_id() == descriptor.field_id())
        {
            return Err(StateStoreError::DuplicateField(descriptor.field_id()));
        }
        let slot = self
            .descriptors
            .iter_mut()
            .find(|entry| entry.is_none())
            .ok_or(StateStoreError::CapacityExhausted)?;
        *slot = Some(descriptor);
        Ok(())
    }

    /// Publishes a newer snapshot for its registered owning field.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the field is unknown, the snapshot source is
    /// not its owner, the version regresses, or all value slots are occupied.
    pub fn publish(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
    ) -> Result<(), StateStoreError> {
        let descriptor = self
            .descriptor(field_id)
            .ok_or(StateStoreError::UnknownField(field_id))?;
        if descriptor.source() != snapshot.source() {
            return Err(StateStoreError::SourceMismatch {
                field_id,
                expected: descriptor.source(),
                actual: snapshot.source(),
            });
        }

        if let Some(slot) = self
            .slots
            .iter()
            .flatten()
            .find(|slot| slot.field_id == field_id)
        {
            if snapshot.version() <= slot.snapshot.version() {
                return Err(StateStoreError::VersionRegression {
                    field_id,
                    retained: slot.snapshot.version(),
                    attempted: snapshot.version(),
                });
            }
            match snapshot
                .observed_at()
                .checked_duration_since(slot.snapshot.observed_at())
            {
                Ok(_) => {}
                Err(TimeError::BeforeStart { .. }) => {
                    return Err(StateStoreError::ObservationTimeRegression {
                        field_id,
                        retained: slot.snapshot.observed_at(),
                        attempted: snapshot.observed_at(),
                    });
                }
                Err(error) => return Err(StateStoreError::InvalidObservationTime(error)),
            }
        }

        if let Some(slot) = self
            .slots
            .iter_mut()
            .flatten()
            .find(|slot| slot.field_id == field_id)
        {
            slot.snapshot = snapshot;
            return Ok(());
        }

        let slot = self
            .slots
            .iter_mut()
            .find(|entry| entry.is_none())
            .ok_or(StateStoreError::CapacityExhausted)?;
        *slot = Some(StateSlot { field_id, snapshot });
        Ok(())
    }

    /// Publishes a snapshot and appends only its compact provenance to an
    /// episode recorder. The state value and any bulk payload are never copied
    /// into the event stream. `recorded_at` is the local ingestion time and
    /// must not precede the snapshot observation.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError`] when publication validation fails or the
    /// recorder cannot accept another event.
    pub fn publish_with_recording(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
        recorder: &mut BoundedEventRecorder,
        event_id: EventId,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
    ) -> Result<RecordOutcome, StateStoreError> {
        if recorder.is_sequence_exhausted() {
            return Err(StateStoreError::Recording(RecorderError::SequenceExhausted));
        }
        let payload = ExecutionEventPayload::StatePublished {
            field_id,
            source: snapshot.source(),
            version: snapshot.version(),
            observed_at: snapshot.observed_at(),
            valid_until: snapshot.valid_until(),
        };
        recorded_at
            .checked_duration_since(snapshot.observed_at())
            .map_err(|error| {
                StateStoreError::Recording(RecorderError::InvalidEvent(
                    EventCreationError::InvalidRecordedTime(error),
                ))
            })?;
        self.publish(field_id, snapshot)?;
        recorder
            .record(event_id, execution_id, recorded_at, payload)
            .map_err(StateStoreError::Recording)
    }

    /// Reads a field and distinguishes fresh from stale retained evidence.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError::UnknownField`], [`StateStoreError::Absent`],
    /// or [`StateStoreError::InvalidReadTime`] when the requested value cannot
    /// be established.
    pub fn read(
        &self,
        field_id: StateFieldId,
        at: Timestamp,
    ) -> Result<StateReadOutcome<'_, T>, StateStoreError> {
        if self.descriptor(field_id).is_none() {
            return Err(StateStoreError::UnknownField(field_id));
        }
        let snapshot = self
            .slots
            .iter()
            .flatten()
            .find(|slot| slot.field_id == field_id)
            .map(|slot| &slot.snapshot)
            .ok_or(StateStoreError::Absent(field_id))?;
        let stale = snapshot
            .is_stale_at(at)
            .map_err(StateStoreError::InvalidReadTime)?;
        Ok(if stale {
            StateReadOutcome::Stale(snapshot)
        } else {
            StateReadOutcome::Fresh(snapshot)
        })
    }

    fn validate_view<const FIELDS: usize>(
        &self,
        policy: StateViewPolicy<FIELDS>,
    ) -> Result<(), StateViewError> {
        let mut domain = None;
        for field_id in policy.fields() {
            let outcome = self
                .read(field_id, policy.at())
                .map_err(StateViewError::Store)?;
            if !outcome.is_fresh() {
                return Err(StateViewError::StaleField(field_id));
            }
            let field_domain = outcome.snapshot().observed_at().domain();
            if let Some(expected) = domain {
                if expected != field_domain {
                    return Err(StateViewError::ClockMismatch { field_id });
                }
            } else {
                domain = Some(field_domain);
            }
        }
        Ok(())
    }

    fn lineage<const FIELDS: usize>(
        &self,
        policy: StateViewPolicy<FIELDS>,
    ) -> Result<StateViewLineage<FIELDS>, StateViewError> {
        let mut fields = [StateFieldLineage::new(
            StateFieldId::from_u128(0),
            StateSourceId::from_u128(0),
            StateVersion::new(0),
            policy.at(),
            policy.at(),
        ); FIELDS];
        for (index, field_id) in policy.fields().into_iter().enumerate() {
            let outcome = self
                .read(field_id, policy.at())
                .map_err(StateViewError::Store)?;
            if !outcome.is_fresh() {
                return Err(StateViewError::StaleField(field_id));
            }
            let snapshot = outcome.snapshot();
            fields[index] = StateFieldLineage::new(
                field_id,
                snapshot.source(),
                snapshot.version(),
                snapshot.observed_at(),
                snapshot.valid_until(),
            );
        }
        Ok(StateViewLineage::new(policy.at(), fields))
    }

    /// Returns the descriptor for a registered field.
    #[must_use]
    pub fn descriptor(&self, field_id: StateFieldId) -> Option<StateFieldDescriptor> {
        self.descriptors
            .iter()
            .flatten()
            .copied()
            .find(|descriptor| descriptor.field_id() == field_id)
    }

    /// Returns the number of registered fields.
    #[must_use]
    pub fn registered_count(&self) -> usize {
        self.descriptors.iter().flatten().count()
    }

    /// Returns the number of fields with a published value.
    #[must_use]
    pub fn published_count(&self) -> usize {
        self.slots.iter().flatten().count()
    }
}

/// Bounded store for compact robot/control state fields.
#[derive(Debug)]
pub struct RobotStateStore<T, const CAPACITY: usize>(BoundedStateStore<T, CAPACITY>);

impl<T, const CAPACITY: usize> RobotStateStore<T, CAPACITY> {
    /// Creates an empty robot-state store.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError::ZeroCapacity`] when `CAPACITY` is zero.
    pub fn new() -> Result<Self, StateStoreError> {
        BoundedStateStore::new().map(Self)
    }

    /// Registers one robot-state field.
    ///
    /// # Errors
    ///
    /// Returns a typed registration error when the identity is duplicated or
    /// the fixed descriptor capacity is exhausted.
    pub fn register(&mut self, descriptor: StateFieldDescriptor) -> Result<(), StateStoreError> {
        self.0.register(descriptor)
    }

    /// Publishes a robot-state snapshot.
    ///
    /// # Errors
    ///
    /// Returns a typed publication error when ownership, version, or capacity
    /// validation fails.
    pub fn publish(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
    ) -> Result<(), StateStoreError> {
        self.0.publish(field_id, snapshot)
    }

    /// Publishes a robot snapshot and records compact provenance in an episode.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError`] when publication validation fails or the
    /// recorder cannot accept another event.
    pub fn publish_with_recording(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
        recorder: &mut BoundedEventRecorder,
        event_id: EventId,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
    ) -> Result<RecordOutcome, StateStoreError> {
        self.0.publish_with_recording(
            field_id,
            snapshot,
            recorder,
            event_id,
            execution_id,
            recorded_at,
        )
    }

    /// Reads one robot-state field.
    ///
    /// # Errors
    ///
    /// Returns a typed read error when the field is unknown, absent, or its
    /// timestamp cannot be compared.
    pub fn read(
        &self,
        field_id: StateFieldId,
        at: Timestamp,
    ) -> Result<StateReadOutcome<'_, T>, StateStoreError> {
        self.0.read(field_id, at)
    }

    /// Assembles an immutable, all-fresh robot-state view without waiting.
    ///
    /// # Errors
    ///
    /// Returns a typed view error when any field is absent, stale, unknown, or
    /// uses an incomparable clock.
    pub fn read_view<const FIELDS: usize>(
        &self,
        policy: StateViewPolicy<FIELDS>,
    ) -> Result<RobotStateView<'_, T, FIELDS, CAPACITY>, StateViewError> {
        self.0.validate_view(policy)?;
        Ok(RobotStateView {
            store: self,
            policy,
        })
    }

    /// Returns the number of registered robot-state fields.
    #[must_use]
    pub fn registered_count(&self) -> usize {
        self.0.registered_count()
    }
}

/// Bounded store for semantic world-state fields.
#[derive(Debug)]
pub struct WorldStateStore<T, const CAPACITY: usize>(BoundedStateStore<T, CAPACITY>);

impl<T, const CAPACITY: usize> WorldStateStore<T, CAPACITY> {
    /// Creates an empty world-state store.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError::ZeroCapacity`] when `CAPACITY` is zero.
    pub fn new() -> Result<Self, StateStoreError> {
        BoundedStateStore::new().map(Self)
    }

    /// Registers one world-state field.
    ///
    /// # Errors
    ///
    /// Returns a typed registration error when the identity is duplicated or
    /// the fixed descriptor capacity is exhausted.
    pub fn register(&mut self, descriptor: StateFieldDescriptor) -> Result<(), StateStoreError> {
        self.0.register(descriptor)
    }

    /// Publishes a world-state snapshot.
    ///
    /// # Errors
    ///
    /// Returns a typed publication error when ownership, version, or capacity
    /// validation fails.
    pub fn publish(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
    ) -> Result<(), StateStoreError> {
        self.0.publish(field_id, snapshot)
    }

    /// Publishes a world snapshot and records compact provenance in an episode.
    ///
    /// # Errors
    ///
    /// Returns [`StateStoreError`] when publication validation fails or the
    /// recorder cannot accept another event.
    pub fn publish_with_recording(
        &mut self,
        field_id: StateFieldId,
        snapshot: StateSnapshot<T>,
        recorder: &mut BoundedEventRecorder,
        event_id: EventId,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
    ) -> Result<RecordOutcome, StateStoreError> {
        self.0.publish_with_recording(
            field_id,
            snapshot,
            recorder,
            event_id,
            execution_id,
            recorded_at,
        )
    }

    /// Reads one world-state field.
    ///
    /// # Errors
    ///
    /// Returns a typed read error when the field is unknown, absent, or its
    /// timestamp cannot be compared.
    pub fn read(
        &self,
        field_id: StateFieldId,
        at: Timestamp,
    ) -> Result<StateReadOutcome<'_, T>, StateStoreError> {
        self.0.read(field_id, at)
    }

    /// Assembles an immutable, all-fresh world-state view without waiting.
    ///
    /// # Errors
    ///
    /// Returns a typed view error when any field is absent, stale, unknown, or
    /// uses an incomparable clock.
    pub fn read_view<const FIELDS: usize>(
        &self,
        policy: StateViewPolicy<FIELDS>,
    ) -> Result<WorldStateView<'_, T, FIELDS, CAPACITY>, StateViewError> {
        self.0.validate_view(policy)?;
        Ok(WorldStateView {
            store: self,
            policy,
        })
    }

    /// Returns the number of registered world-state fields.
    #[must_use]
    pub fn registered_count(&self) -> usize {
        self.0.registered_count()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::recording::EventBufferCapacity;
    use kinetra_core::{
        ClockDomain, EpisodeId, EventId, ExecutionEventKind, ExecutionId, StateVersion,
    };

    use super::*;

    const FIELD: StateFieldId = StateFieldId::from_u128(1);
    const OTHER_FIELD: StateFieldId = StateFieldId::from_u128(2);
    const SOURCE: StateSourceId = StateSourceId::from_u128(3);
    const OTHER_SOURCE: StateSourceId = StateSourceId::from_u128(4);
    const EXECUTION: ExecutionId = ExecutionId::from_u128(5);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            nanos,
        )
    }

    fn snapshot(version: u64, valid_for: u64, source: StateSourceId) -> StateSnapshot<u32> {
        StateSnapshot::with_ttl(
            u32::try_from(version).expect("test version fits in u32"),
            StateVersion::new(version),
            source,
            time(10),
            Duration::from_nanos(valid_for),
        )
        .expect("test snapshot is coherent")
    }

    #[test]
    fn store_enforces_owner_and_monotonic_versions() {
        let mut store = RobotStateStore::<u32, 1>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");

        assert!(matches!(
            store.publish(FIELD, snapshot(1, 100, OTHER_SOURCE)),
            Err(StateStoreError::SourceMismatch { .. })
        ));
        store
            .publish(FIELD, snapshot(2, 100, SOURCE))
            .expect("first owned value is accepted");
        assert!(matches!(
            store.publish(FIELD, snapshot(2, 100, SOURCE)),
            Err(StateStoreError::VersionRegression { .. })
        ));
        let regressed_time = StateSnapshot::with_ttl(
            3_u32,
            StateVersion::new(3),
            SOURCE,
            time(9),
            Duration::from_nanos(100),
        )
        .expect("test snapshot is coherent");
        assert!(matches!(
            store.publish(FIELD, regressed_time),
            Err(StateStoreError::ObservationTimeRegression { .. })
        ));
        assert_eq!(store.registered_count(), 1);
    }

    #[test]
    fn store_distinguishes_fresh_stale_absent_and_unknown() {
        let mut store = WorldStateStore::<u32, 2>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        store
            .register(StateFieldDescriptor::new(OTHER_FIELD, SOURCE))
            .expect("field fits");

        assert!(matches!(
            store.read(OTHER_FIELD, time(10)),
            Err(StateStoreError::Absent(OTHER_FIELD))
        ));
        assert!(matches!(
            store.read(StateFieldId::from_u128(99), time(10)),
            Err(StateStoreError::UnknownField(_))
        ));

        store
            .publish(FIELD, snapshot(1, 10, SOURCE))
            .expect("value is accepted");
        assert!(matches!(
            store.read(FIELD, time(19)),
            Ok(StateReadOutcome::Fresh(_))
        ));
        assert!(matches!(
            store.read(FIELD, time(20)),
            Ok(StateReadOutcome::Stale(_))
        ));
    }

    #[test]
    fn store_has_fixed_registration_capacity() {
        let mut store = RobotStateStore::<u32, 1>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        assert!(matches!(
            store.register(StateFieldDescriptor::new(OTHER_FIELD, SOURCE)),
            Err(StateStoreError::CapacityExhausted)
        ));
        assert!(matches!(
            RobotStateStore::<u32, 0>::new(),
            Err(StateStoreError::ZeroCapacity)
        ));
    }

    #[test]
    fn robot_view_is_all_fresh_and_keeps_exact_field_order() {
        let mut store = RobotStateStore::<u32, 2>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        store
            .register(StateFieldDescriptor::new(OTHER_FIELD, SOURCE))
            .expect("field fits");
        store
            .publish(FIELD, snapshot(1, 100, SOURCE))
            .expect("first value is accepted");
        store
            .publish(OTHER_FIELD, snapshot(1, 100, SOURCE))
            .expect("second value is accepted");

        let policy = StateViewPolicy::new([OTHER_FIELD, FIELD], time(20)).expect("valid policy");
        let view = store.read_view(policy).expect("all fields are fresh");
        assert_eq!(view.fields(), [OTHER_FIELD, FIELD]);
        assert_eq!(
            view.read(0).expect("field is retained").snapshot().state(),
            &1
        );
        assert!(matches!(
            view.read(2),
            Err(StateViewError::FieldIndexOutOfRange { index: 2 })
        ));
    }

    #[test]
    fn view_exposes_exact_field_lineage_without_copying_state() {
        let mut store = RobotStateStore::<u32, 2>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        store
            .register(StateFieldDescriptor::new(OTHER_FIELD, OTHER_SOURCE))
            .expect("field fits");
        store
            .publish(FIELD, snapshot(3, 100, SOURCE))
            .expect("first value is accepted");
        store
            .publish(OTHER_FIELD, snapshot(4, 100, OTHER_SOURCE))
            .expect("second value is accepted");

        let policy = StateViewPolicy::new([FIELD, OTHER_FIELD], time(20)).expect("valid policy");
        let lineage = store
            .read_view(policy)
            .expect("all fields are fresh")
            .lineage()
            .expect("lineage is coherent");
        assert_eq!(lineage.at(), time(20));
        assert_eq!(lineage.fields()[0].field_id(), FIELD);
        assert_eq!(lineage.fields()[0].source(), SOURCE);
        assert_eq!(lineage.fields()[0].version(), StateVersion::new(3));
        assert_eq!(lineage.fields()[1].field_id(), OTHER_FIELD);
        assert_eq!(lineage.fields()[1].source(), OTHER_SOURCE);
        assert_eq!(lineage.fields()[1].version(), StateVersion::new(4));
    }

    #[test]
    fn view_rejects_duplicate_and_stale_fields_before_returning_a_view() {
        assert!(matches!(
            StateViewPolicy::new([FIELD, FIELD], time(20)),
            Err(StateViewError::DuplicateField(FIELD))
        ));

        let mut store = WorldStateStore::<u32, 2>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        store
            .register(StateFieldDescriptor::new(OTHER_FIELD, SOURCE))
            .expect("field fits");
        store
            .publish(FIELD, snapshot(1, 10, SOURCE))
            .expect("value is accepted");
        store
            .publish(OTHER_FIELD, snapshot(1, 100, SOURCE))
            .expect("value is accepted");
        let policy = StateViewPolicy::new([FIELD, OTHER_FIELD], time(20)).expect("valid policy");
        assert!(matches!(
            store.read_view(policy),
            Err(StateViewError::StaleField(FIELD))
        ));
    }

    #[test]
    fn accepted_publication_records_provenance_without_state_payload() {
        let mut store = RobotStateStore::<Vec<u8>, 1>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(6),
            EventBufferCapacity::new(2).expect("capacity is non-zero"),
        );
        let result = store
            .publish_with_recording(
                FIELD,
                StateSnapshot::with_ttl(
                    vec![1, 2, 3],
                    StateVersion::new(7),
                    SOURCE,
                    time(10),
                    Duration::from_nanos(100),
                )
                .expect("snapshot is coherent"),
                &mut recorder,
                EventId::from_u128(8),
                EXECUTION,
                time(12),
            )
            .expect("publication and evidence are accepted");

        assert_eq!(result.sequence().get(), 0);
        let event = recorder
            .events()
            .next()
            .expect("publication event retained");
        assert_eq!(event.kind(), ExecutionEventKind::StatePublished);
        assert_eq!(event.execution_id(), EXECUTION);
        assert_eq!(event.evidence_at(), time(10));
        assert_eq!(event.recorded_at(), time(12));
        assert!(matches!(
            event.payload(),
            ExecutionEventPayload::StatePublished {
                field_id: FIELD,
                source: SOURCE,
                version,
                observed_at,
                valid_until,
            } if version == StateVersion::new(7)
                && observed_at == time(10)
                && valid_until == time(110)
        ));
        assert_eq!(
            store
                .read(FIELD, time(20))
                .expect("value exists")
                .snapshot()
                .state(),
            &[1, 2, 3]
        );
    }

    #[test]
    fn rejected_publication_does_not_emit_episode_evidence() {
        let mut store = RobotStateStore::<u32, 1>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(9),
            EventBufferCapacity::new(2).expect("capacity is non-zero"),
        );
        let error = store
            .publish_with_recording(
                FIELD,
                snapshot(1, 100, OTHER_SOURCE),
                &mut recorder,
                EventId::from_u128(10),
                EXECUTION,
                time(12),
            )
            .expect_err("foreign source is rejected");
        assert!(matches!(error, StateStoreError::SourceMismatch { .. }));
        assert!(recorder.is_empty());
    }

    #[test]
    fn backdated_publication_recording_is_atomic() {
        let mut store = RobotStateStore::<u32, 1>::new().expect("capacity is non-zero");
        store
            .register(StateFieldDescriptor::new(FIELD, SOURCE))
            .expect("field fits");
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(11),
            EventBufferCapacity::new(2).expect("capacity is non-zero"),
        );
        let error = store
            .publish_with_recording(
                FIELD,
                snapshot(1, 100, SOURCE),
                &mut recorder,
                EventId::from_u128(12),
                EXECUTION,
                time(9),
            )
            .expect_err("recording cannot predate observation");
        assert!(matches!(
            error,
            StateStoreError::Recording(RecorderError::InvalidEvent(
                EventCreationError::InvalidRecordedTime(_)
            ))
        ));
        assert!(matches!(
            store.read(FIELD, time(10)),
            Err(StateStoreError::Absent(FIELD))
        ));
        assert!(recorder.is_empty());
    }
}
