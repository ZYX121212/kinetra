use std::{error::Error, fmt, num::NonZeroU32, num::NonZeroU64};

use crate::{FrameId, InferenceId, StateSourceId, StateVersion, TimeError, Timestamp};

/// The bounded payload classes supported by the first bulk-data contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataKind {
    /// A camera image or image plane.
    Image,
    /// A point-cloud or depth sample block.
    PointCloud,
    /// A bounded audio sample block.
    Audio,
    /// A tensor or other model input array.
    Tensor,
}

/// An opaque slot identity for one published bulk payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataHandle {
    slot_index: u32,
    generation: NonZeroU64,
}

impl BulkDataHandle {
    /// Creates a handle, rejecting the reserved zero generation.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataHandleError::ZeroGeneration`] when `generation` is
    /// zero.
    pub const fn new(slot_index: u32, generation: u64) -> Result<Self, BulkDataHandleError> {
        match NonZeroU64::new(generation) {
            Some(generation) => Ok(Self {
                slot_index,
                generation,
            }),
            None => Err(BulkDataHandleError::ZeroGeneration),
        }
    }

    /// Returns the fixed slot index.
    #[must_use]
    pub const fn slot_index(self) -> u32 {
        self.slot_index
    }

    /// Returns the non-zero slot generation.
    #[must_use]
    pub const fn generation(self) -> u64 {
        self.generation.get()
    }
}

/// Failure to construct an opaque bulk-data handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataHandleError {
    /// Generation zero is reserved for an absent or never-published slot.
    ZeroGeneration,
}

impl fmt::Display for BulkDataHandleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("bulk-data handle generation must be non-zero")
    }
}

impl Error for BulkDataHandleError {}

/// A non-zero schema revision for a bulk payload format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BulkDataSchemaRevision(NonZeroU32);

impl BulkDataSchemaRevision {
    /// Creates a schema revision, rejecting zero.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataSchemaRevisionError::Zero`] when `value` is zero.
    pub const fn new(value: u32) -> Result<Self, BulkDataSchemaRevisionError> {
        match NonZeroU32::new(value) {
            Some(value) => Ok(Self(value)),
            None => Err(BulkDataSchemaRevisionError::Zero),
        }
    }

    /// Returns the stable schema revision.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

/// Failure to construct a bulk-data schema revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataSchemaRevisionError {
    /// Revision zero is reserved for an unspecified schema.
    Zero,
}

impl fmt::Display for BulkDataSchemaRevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("bulk-data schema revision must be non-zero")
    }
}

impl Error for BulkDataSchemaRevisionError {}

/// A bounded shape with at most four dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataShape {
    rank: u8,
    dimensions: [u32; Self::MAX_RANK],
}

impl BulkDataShape {
    /// Maximum rank represented by the fixed metadata shape.
    pub const MAX_RANK: usize = 4;

    /// Creates a shape and rejects invalid rank, zero, or trailing dimensions.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataShapeError`] when rank or any dimension is invalid.
    pub fn new(rank: u8, dimensions: [u32; Self::MAX_RANK]) -> Result<Self, BulkDataShapeError> {
        if usize::from(rank) > Self::MAX_RANK {
            return Err(BulkDataShapeError::RankTooLarge { rank });
        }
        for (index, dimension) in dimensions.iter().copied().enumerate() {
            if index < usize::from(rank) {
                if dimension == 0 {
                    return Err(BulkDataShapeError::ZeroDimension { index });
                }
            } else if dimension != 0 {
                return Err(BulkDataShapeError::TrailingDimension { index });
            }
        }
        Ok(Self { rank, dimensions })
    }

    /// Returns a scalar shape with rank zero.
    #[must_use]
    pub const fn scalar() -> Self {
        Self {
            rank: 0,
            dimensions: [0; Self::MAX_RANK],
        }
    }

    /// Returns the number of meaningful dimensions.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self.rank
    }

    /// Returns the fixed dimension representation.
    #[must_use]
    pub const fn dimensions(self) -> [u32; Self::MAX_RANK] {
        self.dimensions
    }
}

/// Failure to construct a bounded bulk-data shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataShapeError {
    /// Rank exceeds the fixed metadata capacity.
    RankTooLarge {
        /// Rejected rank value.
        rank: u8,
    },
    /// A meaningful dimension is zero.
    ZeroDimension {
        /// Index of the zero dimension.
        index: usize,
    },
    /// A dimension beyond rank is non-zero.
    TrailingDimension {
        /// Index of the unexpected trailing dimension.
        index: usize,
    },
}

impl fmt::Display for BulkDataShapeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RankTooLarge { rank } => write!(formatter, "bulk-data rank {rank} exceeds four"),
            Self::ZeroDimension { index } => {
                write!(formatter, "bulk-data dimension {index} must be non-zero")
            }
            Self::TrailingDimension { index } => {
                write!(
                    formatter,
                    "bulk-data trailing dimension {index} must be zero"
                )
            }
        }
    }
}

impl Error for BulkDataShapeError {}

/// A fixed SHA-256 digest for one published payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataDigest([u8; 32]);

impl BulkDataDigest {
    /// Creates a digest from its exact 32-byte representation.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Borrows the exact digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Copyable metadata that identifies and bounds one published bulk payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataDescriptor {
    handle: BulkDataHandle,
    kind: BulkDataKind,
    schema_revision: BulkDataSchemaRevision,
    byte_length: u64,
    shape: BulkDataShape,
    source: StateSourceId,
    observed_at: Timestamp,
    valid_until: Timestamp,
    state_version: StateVersion,
    digest: BulkDataDigest,
    frame_id: Option<FrameId>,
}

impl BulkDataDescriptor {
    /// Creates metadata with an explicit provenance and half-open validity.
    ///
    /// # Errors
    ///
    /// Returns an error when the payload length is zero or when the validity
    /// timestamps use different clocks or are ordered backwards.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        handle: BulkDataHandle,
        kind: BulkDataKind,
        schema_revision: BulkDataSchemaRevision,
        byte_length: u64,
        shape: BulkDataShape,
        source: StateSourceId,
        observed_at: Timestamp,
        valid_until: Timestamp,
        state_version: StateVersion,
        digest: BulkDataDigest,
        frame_id: Option<FrameId>,
    ) -> Result<Self, BulkDataDescriptorError> {
        if byte_length == 0 {
            return Err(BulkDataDescriptorError::ZeroLength);
        }
        valid_until
            .checked_duration_since(observed_at)
            .map_err(BulkDataDescriptorError::InvalidValidity)?;
        Ok(Self {
            handle,
            kind,
            schema_revision,
            byte_length,
            shape,
            source,
            observed_at,
            valid_until,
            state_version,
            digest,
            frame_id,
        })
    }

    /// Returns the opaque slot identity.
    #[must_use]
    pub const fn handle(self) -> BulkDataHandle {
        self.handle
    }

    /// Returns the payload kind.
    #[must_use]
    pub const fn kind(self) -> BulkDataKind {
        self.kind
    }

    /// Returns the payload schema revision.
    #[must_use]
    pub const fn schema_revision(self) -> BulkDataSchemaRevision {
        self.schema_revision
    }

    /// Returns the exact payload length in bytes.
    #[must_use]
    pub const fn byte_length(self) -> u64 {
        self.byte_length
    }

    /// Returns the bounded payload shape.
    #[must_use]
    pub const fn shape(self) -> BulkDataShape {
        self.shape
    }

    /// Returns the source that owns the observation.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }

    /// Returns the payload observation timestamp.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }

    /// Returns the exclusive payload validity deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }

    /// Returns the state version associated with the payload.
    #[must_use]
    pub const fn state_version(self) -> StateVersion {
        self.state_version
    }

    /// Returns the exact payload digest.
    #[must_use]
    pub const fn digest(self) -> BulkDataDigest {
        self.digest
    }

    /// Returns the optional coordinate frame associated with the payload.
    #[must_use]
    pub const fn frame_id(self) -> Option<FrameId> {
        self.frame_id
    }

    /// Returns whether this descriptor is fresh at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError`] when `checked_at` cannot be compared with the
    /// descriptor's observation clock.
    pub fn is_fresh_at(self, checked_at: Timestamp) -> Result<bool, TimeError> {
        checked_at.checked_duration_since(self.observed_at)?;
        Ok(checked_at.as_nanos() < self.valid_until.as_nanos())
    }
}

/// A model-side request that carries bulk metadata without exposing storage.
///
/// The descriptor is copied into evidence and may be checked by a runtime
/// adapter. It contains no pool, pointer, lease, device, or mutable payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataModelInput {
    inference_id: InferenceId,
    descriptor: BulkDataDescriptor,
    requested_at: Timestamp,
    deadline: Timestamp,
}

impl BulkDataModelInput {
    /// Binds one descriptor to an inference identity and exclusive deadline.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataModelInputError`] when timestamps are incomparable,
    /// the deadline is empty, or the payload is already stale at request time.
    pub fn new(
        inference_id: InferenceId,
        descriptor: BulkDataDescriptor,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<Self, BulkDataModelInputError> {
        let duration = deadline
            .checked_duration_since(requested_at)
            .map_err(BulkDataModelInputError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(BulkDataModelInputError::EmptyDeadline);
        }
        descriptor
            .is_fresh_at(requested_at)
            .map_err(BulkDataModelInputError::InvalidRequestTime)?
            .then_some(())
            .ok_or(BulkDataModelInputError::PayloadUnavailable)?;
        Ok(Self {
            inference_id,
            descriptor,
            requested_at,
            deadline,
        })
    }

    /// Returns the inference identity carrying this payload reference.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }

    /// Returns the exact descriptor lineage.
    #[must_use]
    pub const fn descriptor(self) -> BulkDataDescriptor {
        self.descriptor
    }

    /// Returns when the model request was admitted.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }

    /// Returns the exclusive model deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }

    /// Checks that model work is still eligible at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError`] when `checked_at` uses another clock domain.
    pub fn is_eligible_at(self, checked_at: Timestamp) -> Result<bool, TimeError> {
        if checked_at.domain() != self.deadline.domain() {
            return Err(TimeError::ClockDomainMismatch {
                start: self.deadline.domain(),
                end: checked_at.domain(),
            });
        }
        if checked_at.as_nanos() >= self.deadline.as_nanos()
            || checked_at.as_nanos() < self.requested_at.as_nanos()
        {
            return Ok(false);
        }
        self.descriptor.is_fresh_at(checked_at)
    }
}

/// Invalid lineage or timing for a bulk-data model input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelInputError {
    /// Request and deadline use unrelated clocks or are reversed.
    InvalidDeadline(TimeError),
    /// The exclusive deadline equals the request time.
    EmptyDeadline,
    /// Request time cannot be compared to the descriptor validity interval.
    InvalidRequestTime(TimeError),
    /// The referenced payload is already expired at request time.
    PayloadUnavailable,
}

impl fmt::Display for BulkDataModelInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDeadline(error) => {
                write!(formatter, "invalid bulk model deadline: {error}")
            }
            Self::EmptyDeadline => formatter.write_str("bulk model deadline must be after request"),
            Self::InvalidRequestTime(error) => {
                write!(formatter, "invalid bulk model request time: {error}")
            }
            Self::PayloadUnavailable => {
                formatter.write_str("bulk-data payload is unavailable at model request time")
            }
        }
    }
}

impl Error for BulkDataModelInputError {}

/// Why a bulk-data model request selected its declared non-actuating fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataModelFallbackReason {
    /// The model request or payload validity window ended.
    DeadlineReached,
    /// The referenced slot was not available for reading.
    PayloadUnavailable,
    /// The descriptor named an older slot generation.
    StaleHandle,
    /// Metadata did not match the retained publication.
    DescriptorMismatch,
}

/// Terminal result retained for one bulk-data model request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataModelOutcome {
    /// Model-side validation consumed bytes with the declared digest.
    Consumed {
        /// Digest calculated or verified by the model adapter.
        digest: BulkDataDigest,
        /// Completion time of the bounded model-side validation.
        completed_at: Timestamp,
    },
    /// The adapter selected a deterministic fallback without touching a
    /// device or actuator owner.
    Fallback {
        /// Typed reason for the fallback decision.
        reason: BulkDataModelFallbackReason,
        /// Time at which the fallback became authoritative.
        occurred_at: Timestamp,
    },
}

/// Replayable lineage for a bulk-data model request and its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataModelReceipt {
    input: BulkDataModelInput,
    outcome: BulkDataModelOutcome,
}

impl BulkDataModelReceipt {
    /// Creates evidence for successful model-side consumption.
    ///
    /// # Errors
    ///
    /// Rejects a digest substitution, an incomparable completion time, or a
    /// completion outside the input's exclusive validity window.
    pub fn consumed(
        input: BulkDataModelInput,
        digest: BulkDataDigest,
        completed_at: Timestamp,
    ) -> Result<Self, BulkDataModelReceiptError> {
        if digest != input.descriptor().digest() {
            return Err(BulkDataModelReceiptError::DigestMismatch);
        }
        if !input
            .is_eligible_at(completed_at)
            .map_err(BulkDataModelReceiptError::InvalidCompletionTime)?
        {
            return Err(BulkDataModelReceiptError::CompletionOutsideWindow);
        }
        Ok(Self {
            input,
            outcome: BulkDataModelOutcome::Consumed {
                digest,
                completed_at,
            },
        })
    }

    /// Creates evidence for a deterministic, non-actuating fallback.
    ///
    /// # Errors
    ///
    /// Rejects an occurrence time from another clock or before the request.
    pub fn fallback(
        input: BulkDataModelInput,
        reason: BulkDataModelFallbackReason,
        occurred_at: Timestamp,
    ) -> Result<Self, BulkDataModelReceiptError> {
        occurred_at
            .checked_duration_since(input.requested_at())
            .map_err(BulkDataModelReceiptError::InvalidFallbackTime)?;
        Ok(Self {
            input,
            outcome: BulkDataModelOutcome::Fallback {
                reason,
                occurred_at,
            },
        })
    }

    /// Returns the exact model input lineage.
    #[must_use]
    pub const fn input(self) -> BulkDataModelInput {
        self.input
    }

    /// Returns the terminal model-side outcome.
    #[must_use]
    pub const fn outcome(self) -> BulkDataModelOutcome {
        self.outcome
    }

    /// Returns whether this evidence can be replayed for `expected_input`.
    #[must_use]
    pub fn matches_input(self, expected_input: BulkDataModelInput) -> bool {
        self.input == expected_input
    }
}

/// Invalid bulk-data model receipt evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelReceiptError {
    /// Adapter-reported digest differed from descriptor lineage.
    DigestMismatch,
    /// Completion time uses another clock domain.
    InvalidCompletionTime(TimeError),
    /// Completion was at or after the request/deadline/payload boundary.
    CompletionOutsideWindow,
    /// Fallback occurrence uses another clock domain or predates the request.
    InvalidFallbackTime(TimeError),
}

impl fmt::Display for BulkDataModelReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DigestMismatch => {
                formatter.write_str("bulk model digest differs from descriptor")
            }
            Self::InvalidCompletionTime(error) => {
                write!(formatter, "invalid bulk model completion time: {error}")
            }
            Self::CompletionOutsideWindow => {
                formatter.write_str("bulk model completion is outside its validity window")
            }
            Self::InvalidFallbackTime(error) => {
                write!(formatter, "invalid bulk model fallback time: {error}")
            }
        }
    }
}

impl Error for BulkDataModelReceiptError {}

/// Failure to construct coherent bulk-data metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataDescriptorError {
    /// The payload must contain at least one byte.
    ZeroLength,
    /// Observation and validity timestamps are incomparable or reversed.
    InvalidValidity(TimeError),
}

impl fmt::Display for BulkDataDescriptorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroLength => formatter.write_str("bulk-data payload length must be non-zero"),
            Self::InvalidValidity(error) => {
                write!(formatter, "invalid bulk-data validity: {error}")
            }
        }
    }
}

impl Error for BulkDataDescriptorError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error) => Some(error),
            Self::ZeroLength => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClockDomain, StateSourceId};

    fn timestamps() -> (Timestamp, Timestamp) {
        let domain = ClockDomain::monotonic(1).expect("non-zero clock id");
        (
            Timestamp::from_nanos(domain, 10),
            Timestamp::from_nanos(domain, 20),
        )
    }

    fn descriptor() -> BulkDataDescriptor {
        let (observed_at, valid_until) = timestamps();
        BulkDataDescriptor::new(
            BulkDataHandle::new(2, 1).expect("non-zero generation"),
            BulkDataKind::Tensor,
            BulkDataSchemaRevision::new(1).expect("non-zero revision"),
            4,
            BulkDataShape::new(1, [4, 0, 0, 0]).expect("valid shape"),
            StateSourceId::from_u128(3),
            observed_at,
            valid_until,
            StateVersion::new(7),
            BulkDataDigest::from_bytes([9; 32]),
            None,
        )
        .expect("valid descriptor")
    }

    #[test]
    fn handle_rejects_zero_generation() {
        assert_eq!(
            BulkDataHandle::new(0, 0),
            Err(BulkDataHandleError::ZeroGeneration)
        );
    }

    #[test]
    fn shape_rejects_zero_and_trailing_dimensions() {
        assert!(matches!(
            BulkDataShape::new(2, [3, 0, 0, 0]),
            Err(BulkDataShapeError::ZeroDimension { index: 1 })
        ));
        assert!(matches!(
            BulkDataShape::new(1, [3, 0, 1, 0]),
            Err(BulkDataShapeError::TrailingDimension { index: 2 })
        ));
    }

    #[test]
    fn descriptor_preserves_provenance_and_is_fresh_before_deadline() {
        let descriptor = descriptor();
        assert_eq!(descriptor.handle().slot_index(), 2);
        assert_eq!(descriptor.byte_length(), 4);
        let (observed_at, valid_until) = timestamps();
        assert!(descriptor.is_fresh_at(observed_at).expect("same clock"));
        assert!(!descriptor.is_fresh_at(valid_until).expect("same clock"));
    }

    #[test]
    fn descriptor_rejects_zero_length_and_mixed_clocks() {
        let (observed_at, valid_until) = timestamps();
        let handle = BulkDataHandle::new(0, 1).expect("non-zero generation");
        let revision = BulkDataSchemaRevision::new(1).expect("non-zero revision");
        let shape = BulkDataShape::scalar();
        let source = StateSourceId::from_u128(3);
        let digest = BulkDataDigest::from_bytes([0; 32]);
        assert_eq!(
            BulkDataDescriptor::new(
                handle,
                BulkDataKind::Audio,
                revision,
                0,
                shape,
                source,
                observed_at,
                valid_until,
                StateVersion::new(1),
                digest,
                None,
            ),
            Err(BulkDataDescriptorError::ZeroLength)
        );
        let other_clock = ClockDomain::monotonic(2).expect("non-zero clock id");
        let mixed_deadline = Timestamp::from_nanos(other_clock, 30);
        assert!(matches!(
            BulkDataDescriptor::new(
                handle,
                BulkDataKind::Audio,
                revision,
                1,
                shape,
                source,
                observed_at,
                mixed_deadline,
                StateVersion::new(1),
                digest,
                None,
            ),
            Err(BulkDataDescriptorError::InvalidValidity(_))
        ));
    }

    #[test]
    fn model_input_preserves_descriptor_and_exclusive_window() {
        let descriptor = descriptor();
        let (observed_at, _) = timestamps();
        let domain = observed_at.domain();
        let input = BulkDataModelInput::new(
            InferenceId::from_u128(11),
            descriptor,
            Timestamp::from_nanos(domain, 12),
            Timestamp::from_nanos(domain, 18),
        )
        .expect("fresh model input");
        assert_eq!(input.inference_id(), InferenceId::from_u128(11));
        assert_eq!(input.descriptor(), descriptor);
        assert!(
            input
                .is_eligible_at(Timestamp::from_nanos(domain, 17))
                .expect("same clock")
        );
        assert!(
            !input
                .is_eligible_at(Timestamp::from_nanos(domain, 18))
                .expect("same clock")
        );
    }

    #[test]
    fn model_input_rejects_expired_payload_and_empty_deadline() {
        let descriptor = descriptor();
        let domain = descriptor.observed_at().domain();
        assert_eq!(
            BulkDataModelInput::new(
                InferenceId::from_u128(12),
                descriptor,
                Timestamp::from_nanos(domain, 20),
                Timestamp::from_nanos(domain, 21),
            ),
            Err(BulkDataModelInputError::PayloadUnavailable)
        );
        assert_eq!(
            BulkDataModelInput::new(
                InferenceId::from_u128(12),
                descriptor,
                Timestamp::from_nanos(domain, 12),
                Timestamp::from_nanos(domain, 12),
            ),
            Err(BulkDataModelInputError::EmptyDeadline)
        );
    }

    #[test]
    fn model_receipt_preserves_digest_and_replays_exact_input_or_fallback() {
        let descriptor = descriptor();
        let domain = descriptor.observed_at().domain();
        let input = BulkDataModelInput::new(
            InferenceId::from_u128(13),
            descriptor,
            Timestamp::from_nanos(domain, 12),
            Timestamp::from_nanos(domain, 18),
        )
        .expect("model input");
        let consumed = BulkDataModelReceipt::consumed(
            input,
            descriptor.digest(),
            Timestamp::from_nanos(domain, 14),
        )
        .expect("consumed receipt");
        assert!(consumed.matches_input(input));
        assert_eq!(
            consumed.outcome(),
            BulkDataModelOutcome::Consumed {
                digest: descriptor.digest(),
                completed_at: Timestamp::from_nanos(domain, 14),
            }
        );
        let fallback = BulkDataModelReceipt::fallback(
            input,
            BulkDataModelFallbackReason::StaleHandle,
            Timestamp::from_nanos(domain, 15),
        )
        .expect("fallback receipt");
        assert!(fallback.matches_input(input));
        assert_eq!(
            fallback.outcome(),
            BulkDataModelOutcome::Fallback {
                reason: BulkDataModelFallbackReason::StaleHandle,
                occurred_at: Timestamp::from_nanos(domain, 15),
            }
        );
        assert_eq!(
            BulkDataModelReceipt::consumed(
                input,
                BulkDataDigest::from_bytes([1; 32]),
                Timestamp::from_nanos(domain, 14),
            ),
            Err(BulkDataModelReceiptError::DigestMismatch)
        );
    }
}
