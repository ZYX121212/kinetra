use std::{error::Error, fmt};

use kinetra_core::{
    BulkDataTransportFallbackReason, BulkDataTransportReference, BulkDataTransportValidationError,
    RuntimeGenerationId, TimeError, Timestamp,
};

/// A fixed-capacity supervisor-side registry for transport-owned bulk segments.
///
/// The registry owns metadata only. It never maps bytes, calls an operating
/// system API, or runs on the actuator-owning control path. A future platform
/// adapter uses the bounded cleanup batches to perform and record its own
/// cleanup operation.
#[derive(Debug)]
pub struct BulkDataSegmentRegistry<const CAPACITY: usize> {
    entries: [Option<BulkDataSegmentEntry>; CAPACITY],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BulkDataSegmentEntry {
    reference: BulkDataTransportReference,
    registered_at: Timestamp,
    last_observed_at: Timestamp,
    readers: u32,
    state: BulkDataSegmentState,
}

/// Lifecycle state recorded for one registered transport segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataSegmentState {
    /// The publisher is alive and no reader lease is currently retained.
    Published,
    /// The publisher generation was lost while readers may still exist.
    PublisherLost,
    /// All readers released a lost publication and cleanup is due.
    CleanupPending,
    /// The platform cannot perform the required cleanup operation.
    CleanupUnavailable,
    /// Cleanup was attempted and failed; an explicit retry is required.
    CleanupFailed,
    /// The backing segment was reclaimed and can be removed from the registry.
    Cleaned,
}

/// Result reported by a platform adapter after one bounded cleanup attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataCleanupOutcome {
    /// The backing segment was reclaimed.
    Reclaimed,
    /// The platform does not provide the required cleanup operation.
    Unavailable,
    /// Cleanup was attempted but did not succeed.
    Failed,
}

/// A fixed-capacity list of segments that need cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkDataCleanupBatch<const CAPACITY: usize> {
    references: [Option<BulkDataTransportReference>; CAPACITY],
    length: usize,
}

impl<const CAPACITY: usize> BulkDataCleanupBatch<CAPACITY> {
    fn new() -> Self {
        Self {
            references: [None; CAPACITY],
            length: 0,
        }
    }

    fn push(&mut self, reference: BulkDataTransportReference) {
        if self.length < CAPACITY {
            self.references[self.length] = Some(reference);
            self.length += 1;
        }
    }

    /// Returns the number of cleanup candidates in this batch.
    #[must_use]
    pub const fn len(self) -> usize {
        self.length
    }

    /// Returns whether this batch contains no cleanup candidates.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.length == 0
    }

    /// Returns one cleanup candidate by its bounded index.
    #[must_use]
    pub fn reference(self, index: usize) -> Option<BulkDataTransportReference> {
        self.references.get(index).copied().flatten()
    }

    /// Iterates over cleanup candidates in deterministic registry order.
    pub fn iter(self) -> impl Iterator<Item = BulkDataTransportReference> {
        self.references.into_iter().take(self.length).flatten()
    }
}

impl<const CAPACITY: usize> BulkDataSegmentRegistry<CAPACITY> {
    /// Creates an empty registry with a fixed number of metadata entries.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataRegistryConfigError::ZeroCapacity`] when the const
    /// capacity is zero.
    pub const fn new() -> Result<Self, BulkDataRegistryConfigError> {
        if CAPACITY == 0 {
            return Err(BulkDataRegistryConfigError::ZeroCapacity);
        }
        Ok(Self {
            entries: [None; CAPACITY],
        })
    }

    /// Returns the fixed metadata capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        CAPACITY
    }

    /// Registers a live publication after validating its observation time.
    ///
    /// # Errors
    ///
    /// Returns a typed error for duplicate/full registries or an observation
    /// time that is unrelated to, before, or after the descriptor's validity.
    pub fn register(
        &mut self,
        reference: BulkDataTransportReference,
        registered_at: Timestamp,
    ) -> Result<(), BulkDataRegistryError> {
        if self.contains(reference) {
            return Err(BulkDataRegistryError::DuplicateReference);
        }
        if !reference
            .descriptor()
            .is_fresh_at(registered_at)
            .map_err(BulkDataRegistryError::InvalidRegistrationTime)?
        {
            return Err(BulkDataRegistryError::ReferenceExpired);
        }
        let index = self
            .entries
            .iter()
            .position(Option::is_none)
            .ok_or(BulkDataRegistryError::Full)?;
        self.entries[index] = Some(BulkDataSegmentEntry {
            reference,
            registered_at,
            last_observed_at: registered_at,
            readers: 0,
            state: BulkDataSegmentState::Published,
        });
        Ok(())
    }

    /// Returns the lifecycle state for one registered reference.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataRegistryError::UnknownReference`] when the reference
    /// is not retained by this registry.
    pub fn state(
        &self,
        reference: BulkDataTransportReference,
    ) -> Result<BulkDataSegmentState, BulkDataRegistryError> {
        Ok(self.entry(reference)?.state)
    }

    /// Returns the number of active reader leases for one reference.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataRegistryError::UnknownReference`] when the reference
    /// is not retained by this registry.
    pub fn reader_count(
        &self,
        reference: BulkDataTransportReference,
    ) -> Result<u32, BulkDataRegistryError> {
        Ok(self.entry(reference)?.readers)
    }

    /// Returns the most recent monotonic observation retained for a reference.
    ///
    /// Platform adapters use this timestamp to evaluate their own bounded
    /// reader-lease policy. The registry reports the recorded evidence but
    /// never infers a timeout or mutates ownership from elapsed time alone.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataRegistryError::UnknownReference`] when the reference
    /// is not retained by this registry.
    pub fn last_observed_at(
        &self,
        reference: BulkDataTransportReference,
    ) -> Result<Timestamp, BulkDataRegistryError> {
        Ok(self.entry(reference)?.last_observed_at)
    }

    /// Retains one reader lease after identity and freshness validation.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the identity is wrong, the reference is
    /// stale, the publisher was lost, or the bounded reader count overflows.
    pub fn retain_reader(
        &mut self,
        reference: BulkDataTransportReference,
        expected_namespace: kinetra_core::BulkDataNamespace,
        expected_runtime_generation: RuntimeGenerationId,
        expected_pool_generation: kinetra_core::BulkDataPoolGeneration,
        observed_at: Timestamp,
    ) -> Result<(), BulkDataRegistryError> {
        let index = self.index(reference)?;
        reference
            .validate_at(
                expected_namespace,
                expected_runtime_generation,
                expected_pool_generation,
                observed_at,
            )
            .map_err(BulkDataRegistryError::Validation)?;
        let entry = self.entries[index]
            .as_mut()
            .ok_or(BulkDataRegistryError::UnknownReference)?;
        if entry.state != BulkDataSegmentState::Published {
            return Err(BulkDataRegistryError::PublisherLost);
        }
        entry.readers = entry
            .readers
            .checked_add(1)
            .ok_or(BulkDataRegistryError::ReaderCountExhausted)?;
        entry.last_observed_at = observed_at;
        Ok(())
    }

    /// Releases one reader lease and returns a cleanup candidate if it became
    /// eligible immediately after the last reader left.
    ///
    /// # Errors
    ///
    /// Returns a typed error for an unknown reference, a missing reader, or an
    /// invalid timestamp.
    pub fn release_reader(
        &mut self,
        reference: BulkDataTransportReference,
        observed_at: Timestamp,
    ) -> Result<Option<BulkDataTransportReference>, BulkDataRegistryError> {
        let index = self.index(reference)?;
        let entry = self.entries[index]
            .as_mut()
            .ok_or(BulkDataRegistryError::UnknownReference)?;
        observed_at
            .checked_duration_since(entry.last_observed_at)
            .map_err(BulkDataRegistryError::InvalidObservationTime)?;
        if entry.readers == 0 {
            return Err(BulkDataRegistryError::NoReaderLease);
        }
        entry.readers -= 1;
        entry.last_observed_at = observed_at;
        if entry.readers == 0 && entry.state == BulkDataSegmentState::PublisherLost {
            entry.state = BulkDataSegmentState::CleanupPending;
            return Ok(Some(reference));
        }
        Ok(None)
    }

    /// Records one reader lease as lost after an adapter proves reader
    /// termination or a bounded lease-timeout policy.
    ///
    /// This method does not infer process loss from elapsed time. The caller
    /// must have an ownership proof from its platform adapter or supervisor.
    /// It decrements exactly one bounded lease, and only the final lost reader
    /// on a lost publication makes cleanup pending.
    ///
    /// # Errors
    ///
    /// Returns a typed error for an unknown reference, an invalid timestamp,
    /// or an entry without an active reader lease.
    pub fn mark_reader_lost(
        &mut self,
        reference: BulkDataTransportReference,
        observed_at: Timestamp,
    ) -> Result<Option<BulkDataTransportReference>, BulkDataRegistryError> {
        let index = self.index(reference)?;
        let entry = self.entries[index]
            .as_mut()
            .ok_or(BulkDataRegistryError::UnknownReference)?;
        observed_at
            .checked_duration_since(entry.last_observed_at)
            .map_err(BulkDataRegistryError::InvalidObservationTime)?;
        if entry.readers == 0 {
            return Err(BulkDataRegistryError::NoReaderLease);
        }
        entry.readers -= 1;
        entry.last_observed_at = observed_at;
        if entry.readers == 0 && entry.state == BulkDataSegmentState::PublisherLost {
            entry.state = BulkDataSegmentState::CleanupPending;
            return Ok(Some(reference));
        }
        Ok(None)
    }

    /// Marks every publication owned by a lost runtime generation.
    ///
    /// The returned batch contains only entries that are immediately eligible
    /// for cleanup. Entries with live readers remain in `PublisherLost` until
    /// their final reader is released.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataRegistryError::InvalidObservationTime`] when the
    /// supplied time predates an entry's last transition or uses another
    /// clock.
    pub fn mark_publisher_lost(
        &mut self,
        runtime_generation: RuntimeGenerationId,
        observed_at: Timestamp,
    ) -> Result<BulkDataCleanupBatch<CAPACITY>, BulkDataRegistryError> {
        // Validate the complete transition before mutating any entry.  A
        // registry is supervisor-owned evidence: returning an error after
        // only some publications have been marked lost would make cleanup
        // behavior depend on array order and would leave a caller with no
        // atomic way to retry the generation transition.
        for entry in self.entries.iter().flatten() {
            if entry.reference.runtime_generation() == runtime_generation
                && entry.state == BulkDataSegmentState::Published
            {
                observed_at
                    .checked_duration_since(entry.last_observed_at)
                    .map_err(BulkDataRegistryError::InvalidObservationTime)?;
            }
        }

        let mut batch = BulkDataCleanupBatch::new();
        for entry in self.entries.iter_mut().flatten() {
            if entry.reference.runtime_generation() != runtime_generation
                || entry.state != BulkDataSegmentState::Published
            {
                continue;
            }
            entry.last_observed_at = observed_at;
            if entry.readers == 0 {
                entry.state = BulkDataSegmentState::CleanupPending;
                batch.push(entry.reference);
            } else {
                entry.state = BulkDataSegmentState::PublisherLost;
            }
        }
        Ok(batch)
    }

    /// Returns a bounded batch of entries waiting for cleanup or retry.
    #[must_use]
    pub fn cleanup_candidates(&self) -> BulkDataCleanupBatch<CAPACITY> {
        let mut batch = BulkDataCleanupBatch::new();
        for entry in self.entries.iter().flatten() {
            if matches!(
                entry.state,
                BulkDataSegmentState::CleanupPending
                    | BulkDataSegmentState::CleanupFailed
                    | BulkDataSegmentState::CleanupUnavailable
            ) {
                batch.push(entry.reference);
            }
        }
        batch
    }

    /// Records one adapter cleanup attempt.
    ///
    /// # Errors
    ///
    /// Returns a typed error for an unknown reference, live readers, or an
    /// invalid transition timestamp.
    pub fn record_cleanup(
        &mut self,
        reference: BulkDataTransportReference,
        outcome: BulkDataCleanupOutcome,
        observed_at: Timestamp,
    ) -> Result<(), BulkDataRegistryError> {
        let index = self.index(reference)?;
        let entry = self.entries[index]
            .as_mut()
            .ok_or(BulkDataRegistryError::UnknownReference)?;
        observed_at
            .checked_duration_since(entry.last_observed_at)
            .map_err(BulkDataRegistryError::InvalidObservationTime)?;
        if entry.readers != 0 {
            return Err(BulkDataRegistryError::ReadersStillActive);
        }
        if !matches!(
            entry.state,
            BulkDataSegmentState::CleanupPending
                | BulkDataSegmentState::CleanupFailed
                | BulkDataSegmentState::CleanupUnavailable
        ) {
            return Err(BulkDataRegistryError::CleanupNotPending);
        }
        entry.state = match outcome {
            BulkDataCleanupOutcome::Reclaimed => BulkDataSegmentState::Cleaned,
            BulkDataCleanupOutcome::Unavailable => BulkDataSegmentState::CleanupUnavailable,
            BulkDataCleanupOutcome::Failed => BulkDataSegmentState::CleanupFailed,
        };
        entry.last_observed_at = observed_at;
        Ok(())
    }

    /// Removes a reference only after its adapter reported successful cleanup.
    ///
    /// # Errors
    ///
    /// Returns a typed error when cleanup has not been recorded or readers are
    /// still active.
    pub fn remove_cleaned(
        &mut self,
        reference: BulkDataTransportReference,
    ) -> Result<(), BulkDataRegistryError> {
        let index = self.index(reference)?;
        let entry = self.entries[index]
            .as_ref()
            .ok_or(BulkDataRegistryError::UnknownReference)?;
        if entry.readers != 0 {
            return Err(BulkDataRegistryError::ReadersStillActive);
        }
        if entry.state != BulkDataSegmentState::Cleaned {
            return Err(BulkDataRegistryError::CleanupNotComplete);
        }
        self.entries[index] = None;
        Ok(())
    }

    fn contains(&self, reference: BulkDataTransportReference) -> bool {
        self.entries
            .iter()
            .flatten()
            .any(|entry| entry.reference == reference)
    }

    fn index(&self, reference: BulkDataTransportReference) -> Result<usize, BulkDataRegistryError> {
        self.entries
            .iter()
            .position(|entry| entry.is_some_and(|entry| entry.reference == reference))
            .ok_or(BulkDataRegistryError::UnknownReference)
    }

    fn entry(
        &self,
        reference: BulkDataTransportReference,
    ) -> Result<&BulkDataSegmentEntry, BulkDataRegistryError> {
        let index = self.index(reference)?;
        self.entries[index]
            .as_ref()
            .ok_or(BulkDataRegistryError::UnknownReference)
    }
}

/// Failure to configure a bounded segment registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataRegistryConfigError {
    /// A registry with no entries cannot provide a bounded ownership record.
    ZeroCapacity,
}

impl fmt::Display for BulkDataRegistryConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("bulk segment registry capacity must be non-zero")
    }
}

impl Error for BulkDataRegistryConfigError {}

/// Failure while recording bounded segment ownership or cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataRegistryError {
    /// No free metadata entry remains.
    Full,
    /// The exact reference is already registered.
    DuplicateReference,
    /// The reference is not registered.
    UnknownReference,
    /// Registration time uses another clock or is before observation.
    InvalidRegistrationTime(TimeError),
    /// The reference was already expired when registration was attempted.
    ReferenceExpired,
    /// Identity or freshness validation failed before reader retention.
    Validation(BulkDataTransportValidationError),
    /// The publisher generation was already marked lost.
    PublisherLost,
    /// The bounded reader count would overflow.
    ReaderCountExhausted,
    /// A release or cleanup timestamp regressed or changed clock domains.
    InvalidObservationTime(TimeError),
    /// No reader lease exists to release.
    NoReaderLease,
    /// Cleanup cannot proceed while a reader is still active.
    ReadersStillActive,
    /// The entry is not waiting for a cleanup attempt.
    CleanupNotPending,
    /// Cleanup has not completed successfully.
    CleanupNotComplete,
}

impl fmt::Display for BulkDataRegistryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => formatter.write_str("bulk segment registry is full"),
            Self::DuplicateReference => formatter.write_str("bulk segment reference is duplicated"),
            Self::UnknownReference => formatter.write_str("bulk segment reference is unknown"),
            Self::InvalidRegistrationTime(error) => {
                write!(formatter, "invalid bulk segment registration time: {error}")
            }
            Self::ReferenceExpired => formatter.write_str("bulk segment reference is expired"),
            Self::Validation(error) => write!(formatter, "bulk segment validation failed: {error}"),
            Self::PublisherLost => {
                formatter.write_str("bulk segment publisher generation was lost")
            }
            Self::ReaderCountExhausted => {
                formatter.write_str("bulk segment reader count exhausted")
            }
            Self::InvalidObservationTime(error) => {
                write!(formatter, "invalid bulk segment observation time: {error}")
            }
            Self::NoReaderLease => formatter.write_str("bulk segment has no reader lease"),
            Self::ReadersStillActive => {
                formatter.write_str("bulk segment readers are still active")
            }
            Self::CleanupNotPending => formatter.write_str("bulk segment cleanup is not pending"),
            Self::CleanupNotComplete => formatter.write_str("bulk segment cleanup is not complete"),
        }
    }
}

impl Error for BulkDataRegistryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidRegistrationTime(error) | Self::InvalidObservationTime(error) => {
                Some(error)
            }
            Self::Validation(error) => Some(error),
            _ => None,
        }
    }
}

impl From<BulkDataTransportFallbackReason> for BulkDataCleanupOutcome {
    fn from(reason: BulkDataTransportFallbackReason) -> Self {
        match reason {
            BulkDataTransportFallbackReason::CleanupUnavailable
            | BulkDataTransportFallbackReason::UnsupportedPlatform => Self::Unavailable,
            _ => Self::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        BulkDataDigest, BulkDataHandle, BulkDataKind, BulkDataNamespace, BulkDataPoolGeneration,
        BulkDataSchemaRevision, BulkDataShape, RuntimeGenerationId, StateSourceId, StateVersion,
    };

    fn fixture() -> (
        BulkDataTransportReference,
        Timestamp,
        Timestamp,
        RuntimeGenerationId,
    ) {
        let clock = kinetra_core::ClockDomain::monotonic(91).expect("test clock must be non-zero");
        let observed_at = Timestamp::from_nanos(clock, 10);
        let valid_until = Timestamp::from_nanos(clock, 1_000);
        let descriptor = kinetra_core::BulkDataDescriptor::new(
            BulkDataHandle::new(1, 1).expect("test handle generation must be non-zero"),
            BulkDataKind::Tensor,
            BulkDataSchemaRevision::new(1).expect("test schema must be non-zero"),
            4,
            BulkDataShape::new(1, [4, 0, 0, 0]).expect("test shape must be valid"),
            StateSourceId::from_u128(2),
            observed_at,
            valid_until,
            StateVersion::new(1),
            BulkDataDigest::from_bytes([4; 32]),
            None,
        )
        .expect("test descriptor must be valid");
        let runtime_generation =
            RuntimeGenerationId::new(3).expect("test generation must be non-zero");
        let reference = BulkDataTransportReference::new(
            BulkDataNamespace::new(4).expect("test namespace must be non-zero"),
            runtime_generation,
            BulkDataPoolGeneration::new(5).expect("test pool generation must be non-zero"),
            descriptor,
        );
        (reference, observed_at, valid_until, runtime_generation)
    }

    #[test]
    fn registry_defers_cleanup_until_last_reader_releases() {
        let (reference, observed_at, _, runtime_generation) = fixture();
        let mut registry = BulkDataSegmentRegistry::<2>::new().expect("capacity must be non-zero");
        registry
            .register(reference, observed_at)
            .expect("fresh reference must register");
        let check = Timestamp::from_nanos(observed_at.domain(), 20);
        registry
            .retain_reader(
                reference,
                reference.namespace(),
                runtime_generation,
                reference.pool_generation(),
                check,
            )
            .expect("matching reader must be retained");
        let batch = registry
            .mark_publisher_lost(
                runtime_generation,
                Timestamp::from_nanos(observed_at.domain(), 30),
            )
            .expect("publisher loss must be recordable");
        assert!(batch.is_empty());
        assert_eq!(
            registry.state(reference),
            Ok(BulkDataSegmentState::PublisherLost)
        );

        let cleanup = registry
            .release_reader(reference, Timestamp::from_nanos(observed_at.domain(), 40))
            .expect("reader release must be recordable");
        assert_eq!(cleanup, Some(reference));
        assert_eq!(
            registry.state(reference),
            Ok(BulkDataSegmentState::CleanupPending)
        );
    }

    #[test]
    fn cleanup_outcomes_are_bounded_and_retryable() {
        let (reference, observed_at, valid_until, runtime_generation) = fixture();
        let mut registry = BulkDataSegmentRegistry::<1>::new().expect("capacity must be non-zero");
        registry
            .register(reference, observed_at)
            .expect("fresh reference must register");
        let batch = registry
            .mark_publisher_lost(
                runtime_generation,
                Timestamp::from_nanos(observed_at.domain(), 20),
            )
            .expect("publisher loss must be recordable");
        assert_eq!(batch.reference(0), Some(reference));
        assert_eq!(batch.iter().collect::<Vec<_>>(), vec![reference]);
        assert_eq!(
            registry.last_observed_at(reference),
            Ok(Timestamp::from_nanos(observed_at.domain(), 20))
        );
        registry
            .record_cleanup(
                reference,
                BulkDataCleanupOutcome::Unavailable,
                Timestamp::from_nanos(observed_at.domain(), 30),
            )
            .expect("cleanup unavailability must be recorded");
        assert_eq!(registry.cleanup_candidates().reference(0), Some(reference));
        registry
            .record_cleanup(reference, BulkDataCleanupOutcome::Reclaimed, valid_until)
            .expect("a retry can record successful cleanup");
        registry
            .remove_cleaned(reference)
            .expect("cleaned entry can be removed");
        assert_eq!(
            registry.state(reference),
            Err(BulkDataRegistryError::UnknownReference)
        );
    }

    #[test]
    fn identity_mismatch_is_rejected_before_reader_retention() {
        let (reference, observed_at, _, runtime_generation) = fixture();
        let mut registry = BulkDataSegmentRegistry::<1>::new().expect("capacity must be non-zero");
        registry
            .register(reference, observed_at)
            .expect("fresh reference must register");
        let error = registry.retain_reader(
            reference,
            BulkDataNamespace::new(99).expect("test namespace must be non-zero"),
            runtime_generation,
            reference.pool_generation(),
            Timestamp::from_nanos(observed_at.domain(), 20),
        );
        assert_eq!(
            error,
            Err(BulkDataRegistryError::Validation(
                BulkDataTransportValidationError::NamespaceMismatch
            ))
        );
        assert_eq!(registry.reader_count(reference), Ok(0));
    }

    #[test]
    fn identity_mismatch_precedes_lost_publisher_state() {
        let (reference, observed_at, _, runtime_generation) = fixture();
        let mut registry = BulkDataSegmentRegistry::<1>::new().expect("capacity must be non-zero");
        registry
            .register(reference, observed_at)
            .expect("fresh reference must register");
        registry
            .mark_publisher_lost(
                runtime_generation,
                Timestamp::from_nanos(observed_at.domain(), 20),
            )
            .expect("publisher loss must be recordable");

        let error = registry.retain_reader(
            reference,
            BulkDataNamespace::new(99).expect("test namespace must be non-zero"),
            runtime_generation,
            reference.pool_generation(),
            Timestamp::from_nanos(observed_at.domain(), 30),
        );
        assert_eq!(
            error,
            Err(BulkDataRegistryError::Validation(
                BulkDataTransportValidationError::NamespaceMismatch
            ))
        );
    }

    #[test]
    fn publisher_loss_is_atomic_when_one_entry_has_an_unrelated_clock() {
        let (first, observed_at, _, runtime_generation) = fixture();
        let second_clock =
            kinetra_core::ClockDomain::monotonic(92).expect("test clock must be non-zero");
        let second_observed_at = Timestamp::from_nanos(second_clock, 10);
        let second_descriptor = kinetra_core::BulkDataDescriptor::new(
            BulkDataHandle::new(2, 1).expect("test handle generation must be non-zero"),
            BulkDataKind::Tensor,
            BulkDataSchemaRevision::new(1).expect("test schema must be non-zero"),
            4,
            BulkDataShape::new(1, [4, 0, 0, 0]).expect("test shape must be valid"),
            StateSourceId::from_u128(2),
            second_observed_at,
            Timestamp::from_nanos(second_clock, 1_000),
            StateVersion::new(1),
            BulkDataDigest::from_bytes([4; 32]),
            None,
        )
        .expect("test descriptor must be valid");
        let second = BulkDataTransportReference::new(
            first.namespace(),
            runtime_generation,
            first.pool_generation(),
            second_descriptor,
        );
        let mut registry = BulkDataSegmentRegistry::<2>::new().expect("capacity must be non-zero");
        registry
            .register(first, observed_at)
            .expect("first publication must register");
        registry
            .register(second, second_observed_at)
            .expect("second publication must register");

        let error = registry.mark_publisher_lost(
            runtime_generation,
            Timestamp::from_nanos(observed_at.domain(), 20),
        );
        assert!(matches!(
            error,
            Err(BulkDataRegistryError::InvalidObservationTime(_))
        ));
        assert_eq!(registry.state(first), Ok(BulkDataSegmentState::Published));
        assert_eq!(registry.state(second), Ok(BulkDataSegmentState::Published));
    }
}
