use std::{cell::Cell, error::Error, fmt, marker::PhantomData, rc::Rc};

use kinetra_core::{
    BulkDataDescriptor, BulkDataDescriptorError, BulkDataDigest, BulkDataHandle, BulkDataKind,
    BulkDataModelInput, BulkDataSchemaRevision, BulkDataShape, StateSourceId, StateVersion,
    TimeError, Timestamp,
};
use sha2::{Digest, Sha256};

/// Fixed-capacity storage for one bulk payload kind and source.
///
/// The pool owns all payload bytes and never grows after construction. It is
/// intentionally a single-owner, synchronous type: a producer and its read
/// leases are coordinated by Rust borrows rather than a lock or an unbounded
/// queue. Cross-process sharing belongs to a future adapter.
#[derive(Debug)]
pub struct BulkDataPool<const SLOT_COUNT: usize, const MAX_PAYLOAD_BYTES: usize> {
    kind: BulkDataKind,
    source: StateSourceId,
    slots: Box<[BulkDataSlot]>,
}

#[derive(Debug)]
struct BulkDataSlot {
    bytes: Box<[u8]>,
    descriptor: Option<BulkDataDescriptor>,
    generation: u64,
    length: usize,
    state: Cell<BulkDataSlotState>,
    read_leases: Cell<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BulkDataSlotState {
    Free,
    Writing,
    Published,
    Leased,
}

impl<const SLOT_COUNT: usize, const MAX_PAYLOAD_BYTES: usize>
    BulkDataPool<SLOT_COUNT, MAX_PAYLOAD_BYTES>
{
    /// Creates a pool and preallocates every payload slot.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataPoolConfigError`] when a capacity is zero, the slot
    /// count cannot be represented by a handle, the total bound overflows, or
    /// a slot allocation cannot be reserved.
    pub fn new(kind: BulkDataKind, source: StateSourceId) -> Result<Self, BulkDataPoolConfigError> {
        if SLOT_COUNT == 0 {
            return Err(BulkDataPoolConfigError::ZeroSlotCapacity);
        }
        if MAX_PAYLOAD_BYTES == 0 {
            return Err(BulkDataPoolConfigError::ZeroPayloadCapacity);
        }
        if SLOT_COUNT > u32::MAX as usize {
            return Err(BulkDataPoolConfigError::TooManySlots);
        }
        SLOT_COUNT
            .checked_mul(MAX_PAYLOAD_BYTES)
            .ok_or(BulkDataPoolConfigError::TotalCapacityOverflow)?;

        let mut slots = Vec::new();
        slots
            .try_reserve_exact(SLOT_COUNT)
            .map_err(|_| BulkDataPoolConfigError::AllocationFailed)?;
        for _ in 0..SLOT_COUNT {
            slots.push(BulkDataSlot::new::<MAX_PAYLOAD_BYTES>()?);
        }

        Ok(Self {
            kind,
            source,
            slots: slots.into_boxed_slice(),
        })
    }

    /// Returns the one payload kind accepted by this pool.
    #[must_use]
    pub const fn kind(&self) -> BulkDataKind {
        self.kind
    }

    /// Returns the source identity bound to this pool.
    #[must_use]
    pub const fn source(&self) -> StateSourceId {
        self.source
    }

    /// Returns the number of fixed slots.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        SLOT_COUNT
    }

    /// Returns the maximum payload length in one slot.
    #[must_use]
    pub const fn max_payload_bytes(&self) -> usize {
        MAX_PAYLOAD_BYTES
    }

    /// Returns the number of currently published slots.
    #[must_use]
    pub fn published_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.state.get() == BulkDataSlotState::Published)
            .count()
    }

    /// Reserves one slot for a complete producer publication.
    ///
    /// Only a free slot may be acquired. Published data remains retained until
    /// a reader takes and drops its lease; this prevents overwrite of unread
    /// data and makes pool exhaustion explicit.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataAcquireError::NoAvailableSlot`] when every slot is
    /// published, being written, or retained by a read lease, or
    /// [`BulkDataAcquireError::GenerationExhausted`] when a slot cannot receive
    /// another unique generation.
    pub fn acquire(
        &mut self,
    ) -> Result<BulkDataWriteLease<'_, SLOT_COUNT, MAX_PAYLOAD_BYTES>, BulkDataAcquireError> {
        let index = self
            .slots
            .iter()
            .position(|slot| slot.state.get() == BulkDataSlotState::Free)
            .ok_or(BulkDataAcquireError::NoAvailableSlot)?;
        let slot = &mut self.slots[index];
        let generation = slot
            .generation
            .checked_add(1)
            .ok_or(BulkDataAcquireError::GenerationExhausted)?;
        slot.generation = generation;
        slot.length = 0;
        slot.descriptor = None;
        slot.state.set(BulkDataSlotState::Writing);
        let slot_index =
            u32::try_from(index).map_err(|_| BulkDataAcquireError::SlotIndexOverflow)?;
        let handle = BulkDataHandle::new(slot_index, generation)
            .map_err(|_| BulkDataAcquireError::GenerationExhausted)?;
        Ok(BulkDataWriteLease {
            pool: self,
            index,
            handle,
            written_length: 0,
            committed: false,
        })
    }

    /// Borrows a published payload after checking its complete descriptor.
    ///
    /// The returned lease exposes immutable bytes only for as long as this
    /// borrow remains alive. Multiple leases may share one publication; the
    /// pool recycles the slot only after the last lease is dropped.
    ///
    /// # Errors
    ///
    /// Returns a typed error for a stale handle, a non-published slot, a
    /// substituted descriptor, an expired payload, or an incomparable time.
    pub fn read(
        &self,
        descriptor: BulkDataDescriptor,
        checked_at: Timestamp,
    ) -> Result<BulkDataReadLease<'_>, BulkDataReadError> {
        if descriptor.kind() != self.kind {
            return Err(BulkDataReadError::WrongKind {
                expected: self.kind,
                actual: descriptor.kind(),
            });
        }
        if descriptor.source() != self.source {
            return Err(BulkDataReadError::WrongSource {
                expected: self.source,
                actual: descriptor.source(),
            });
        }
        let index = usize::try_from(descriptor.handle().slot_index())
            .map_err(|_| BulkDataReadError::UnknownSlot)?;
        let slot = self
            .slots
            .get(index)
            .ok_or(BulkDataReadError::UnknownSlot)?;
        if !matches!(
            slot.state.get(),
            BulkDataSlotState::Published | BulkDataSlotState::Leased
        ) {
            return Err(BulkDataReadError::NotPublished);
        }
        if slot.generation != descriptor.handle().generation() {
            return Err(BulkDataReadError::StaleHandle);
        }
        let stored = slot.descriptor.ok_or(BulkDataReadError::NotPublished)?;
        if stored != descriptor {
            return Err(BulkDataReadError::DescriptorMismatch);
        }
        if descriptor
            .is_fresh_at(checked_at)
            .map_err(BulkDataReadError::InvalidCheckTime)?
        {
            let lease_count = slot
                .read_leases
                .get()
                .checked_add(1)
                .ok_or(BulkDataReadError::LeaseCountExhausted)?;
            slot.read_leases.set(lease_count);
            slot.state.set(BulkDataSlotState::Leased);
            let bytes = &slot.bytes[..slot.length];
            Ok(BulkDataReadLease {
                descriptor,
                bytes,
                state: &slot.state,
                read_leases: &slot.read_leases,
                _not_send: PhantomData,
            })
        } else {
            Err(BulkDataReadError::Expired)
        }
    }

    /// Borrows a payload for a model request after checking its deadline and
    /// exact descriptor lineage.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataModelReadError`] when the request is outside its
    /// exclusive window or the referenced generation is unavailable.
    pub fn read_for_model(
        &self,
        input: BulkDataModelInput,
        checked_at: Timestamp,
    ) -> Result<BulkDataReadLease<'_>, BulkDataModelReadError> {
        if !input
            .is_eligible_at(checked_at)
            .map_err(BulkDataModelReadError::InvalidCheckTime)?
        {
            return Err(BulkDataModelReadError::DeadlineReached);
        }
        self.read(input.descriptor(), checked_at)
            .map_err(BulkDataModelReadError::Payload)
    }

    /// Validates and copies one payload into caller-owned model scratch space.
    ///
    /// The scratch buffer must be allocated by the model adapter before this
    /// call. The pool lease is released before the returned buffer is exposed,
    /// so the model receives private bytes and never retains pool access.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataModelValidationError`] when the model window, schema,
    /// scratch capacity, or copied digest is invalid.
    pub fn copy_for_model<'a>(
        &self,
        input: BulkDataModelInput,
        checked_at: Timestamp,
        schema: BulkDataModelSchema,
        scratch: &'a mut [u8],
    ) -> Result<BulkDataModelBuffer<'a>, BulkDataModelValidationError> {
        let read = self
            .read_for_model(input, checked_at)
            .map_err(BulkDataModelValidationError::Read)?;
        let descriptor = read.descriptor();
        schema
            .validate(descriptor)
            .map_err(BulkDataModelValidationError::SchemaMismatch)?;
        let length = read.bytes().len();
        if scratch.len() < length {
            return Err(BulkDataModelValidationError::ScratchTooSmall {
                required: length,
                available: scratch.len(),
            });
        }
        scratch[..length].copy_from_slice(read.bytes());
        let actual_digest = BulkDataDigest::from_bytes(Sha256::digest(&scratch[..length]).into());
        if actual_digest != descriptor.digest() {
            return Err(BulkDataModelValidationError::DigestMismatch);
        }
        drop(read);
        Ok(BulkDataModelBuffer {
            descriptor,
            bytes: &scratch[..length],
        })
    }
}

impl BulkDataSlot {
    fn new<const MAX_PAYLOAD_BYTES: usize>() -> Result<Self, BulkDataPoolConfigError> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(MAX_PAYLOAD_BYTES)
            .map_err(|_| BulkDataPoolConfigError::AllocationFailed)?;
        bytes.resize(MAX_PAYLOAD_BYTES, 0);
        Ok(Self {
            bytes: bytes.into_boxed_slice(),
            descriptor: None,
            generation: 0,
            length: 0,
            state: Cell::new(BulkDataSlotState::Free),
            read_leases: Cell::new(0),
        })
    }
}

/// A producer-owned reservation for one pool slot.
#[derive(Debug)]
pub struct BulkDataWriteLease<'a, const SLOT_COUNT: usize, const MAX_PAYLOAD_BYTES: usize> {
    pool: &'a mut BulkDataPool<SLOT_COUNT, MAX_PAYLOAD_BYTES>,
    index: usize,
    handle: BulkDataHandle,
    written_length: usize,
    committed: bool,
}

impl<const SLOT_COUNT: usize, const MAX_PAYLOAD_BYTES: usize>
    BulkDataWriteLease<'_, SLOT_COUNT, MAX_PAYLOAD_BYTES>
{
    /// Returns the handle that will identify this publication.
    #[must_use]
    pub const fn handle(&self) -> BulkDataHandle {
        self.handle
    }

    /// Copies one complete payload into the reserved slot.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataWriteError::EmptyPayload`] or
    /// [`BulkDataWriteError::CapacityExceeded`] without changing the reserved
    /// payload.
    pub fn write_payload(&mut self, payload: &[u8]) -> Result<(), BulkDataWriteError> {
        if payload.is_empty() {
            return Err(BulkDataWriteError::EmptyPayload);
        }
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(BulkDataWriteError::CapacityExceeded {
                attempted: payload.len(),
                maximum: MAX_PAYLOAD_BYTES,
            });
        }
        self.pool.slots[self.index].bytes[..payload.len()].copy_from_slice(payload);
        self.written_length = payload.len();
        Ok(())
    }

    /// Returns the length most recently written into this reservation.
    #[must_use]
    pub const fn written_length(&self) -> usize {
        self.written_length
    }

    /// Publishes the complete payload and computes its SHA-256 digest.
    ///
    /// Consuming the lease commits the slot only on success. Any validation
    /// failure drops the reservation back to `Free` without exposing bytes.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataPublishError`] when no payload was written or when
    /// the metadata validity interval is incoherent.
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        mut self,
        schema_revision: BulkDataSchemaRevision,
        shape: BulkDataShape,
        observed_at: Timestamp,
        valid_until: Timestamp,
        state_version: StateVersion,
        frame_id: Option<kinetra_core::FrameId>,
    ) -> Result<BulkDataDescriptor, BulkDataPublishError> {
        if self.written_length == 0 {
            return Err(BulkDataPublishError::EmptyPayload);
        }
        let bytes = &self.pool.slots[self.index].bytes[..self.written_length];
        let digest = Sha256::digest(bytes);
        let digest = kinetra_core::BulkDataDigest::from_bytes(digest.into());
        let byte_length =
            u64::try_from(self.written_length).map_err(|_| BulkDataPublishError::LengthOverflow)?;
        let descriptor = BulkDataDescriptor::new(
            self.handle,
            self.pool.kind,
            schema_revision,
            byte_length,
            shape,
            self.pool.source,
            observed_at,
            valid_until,
            state_version,
            digest,
            frame_id,
        )
        .map_err(BulkDataPublishError::InvalidDescriptor)?;
        let slot = &mut self.pool.slots[self.index];
        slot.length = self.written_length;
        slot.descriptor = Some(descriptor);
        slot.state.set(BulkDataSlotState::Published);
        self.committed = true;
        Ok(descriptor)
    }
}

impl<const SLOT_COUNT: usize, const MAX_PAYLOAD_BYTES: usize> Drop
    for BulkDataWriteLease<'_, SLOT_COUNT, MAX_PAYLOAD_BYTES>
{
    fn drop(&mut self) {
        if !self.committed {
            let slot = &mut self.pool.slots[self.index];
            slot.length = 0;
            slot.descriptor = None;
            slot.state.set(BulkDataSlotState::Free);
            slot.read_leases.set(0);
        }
    }
}

/// An immutable, lifetime-bounded view of one published payload.
///
/// The lease is intentionally non-`Send`: the owning pool and its slot state
/// remain on one adapter thread until the lease is dropped.
#[derive(Debug, PartialEq, Eq)]
pub struct BulkDataReadLease<'a> {
    descriptor: BulkDataDescriptor,
    bytes: &'a [u8],
    state: &'a Cell<BulkDataSlotState>,
    read_leases: &'a Cell<u32>,
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for BulkDataReadLease<'_> {
    fn drop(&mut self) {
        let leases = self.read_leases.get();
        if leases <= 1 {
            self.read_leases.set(0);
            self.state.set(BulkDataSlotState::Free);
        } else {
            self.read_leases.set(leases - 1);
        }
    }
}

impl BulkDataReadLease<'_> {
    /// Returns the validated descriptor associated with the bytes.
    #[must_use]
    pub const fn descriptor(&self) -> BulkDataDescriptor {
        self.descriptor
    }

    /// Returns an immutable view of the payload bytes.
    #[must_use]
    pub const fn bytes(&self) -> &[u8] {
        self.bytes
    }
}

/// Failure to configure a fixed-capacity bulk-data pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataPoolConfigError {
    /// The pool must contain at least one slot.
    ZeroSlotCapacity,
    /// Every slot must accept at least one byte.
    ZeroPayloadCapacity,
    /// Slot count cannot be represented by the handle's u32 index.
    TooManySlots,
    /// `slot_count * max_payload_bytes` overflowed.
    TotalCapacityOverflow,
    /// The allocator could not reserve bounded storage.
    AllocationFailed,
}

impl fmt::Display for BulkDataPoolConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::ZeroSlotCapacity => "bulk-data pool slot capacity must be non-zero",
            Self::ZeroPayloadCapacity => "bulk-data pool payload capacity must be non-zero",
            Self::TooManySlots => "bulk-data pool has too many slots for a handle",
            Self::TotalCapacityOverflow => "bulk-data pool total capacity overflowed",
            Self::AllocationFailed => "bulk-data pool storage allocation failed",
        };
        formatter.write_str(message)
    }
}

impl Error for BulkDataPoolConfigError {}

/// Failure to reserve a pool slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataAcquireError {
    /// All slots are retained by live read leases.
    NoAvailableSlot,
    /// A slot's generation would wrap and be reused.
    GenerationExhausted,
    /// A slot index could not be represented by the opaque handle.
    SlotIndexOverflow,
}

impl fmt::Display for BulkDataAcquireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NoAvailableSlot => "no bulk-data slot is available",
            Self::GenerationExhausted => "bulk-data slot generation is exhausted",
            Self::SlotIndexOverflow => "bulk-data slot index overflowed its handle",
        })
    }
}

impl Error for BulkDataAcquireError {}

/// Failure to copy a complete payload into a reserved slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataWriteError {
    /// Empty payloads cannot be published.
    EmptyPayload,
    /// Payload is larger than the fixed slot bound.
    CapacityExceeded {
        /// Number of bytes supplied by the producer.
        attempted: usize,
        /// Maximum bytes accepted by the slot.
        maximum: usize,
    },
}

impl fmt::Display for BulkDataWriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPayload => formatter.write_str("bulk-data payload must be non-empty"),
            Self::CapacityExceeded { attempted, maximum } => {
                write!(
                    formatter,
                    "bulk-data payload is {attempted} bytes; maximum is {maximum}"
                )
            }
        }
    }
}

impl Error for BulkDataWriteError {}

/// Failure to publish a reserved payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataPublishError {
    /// No payload was written before publication.
    EmptyPayload,
    /// The written length cannot be represented in descriptor metadata.
    LengthOverflow,
    /// Descriptor provenance or validity was incoherent.
    InvalidDescriptor(BulkDataDescriptorError),
}

impl fmt::Display for BulkDataPublishError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPayload => formatter.write_str("cannot publish an empty bulk-data slot"),
            Self::LengthOverflow => formatter.write_str("bulk-data length overflowed descriptor"),
            Self::InvalidDescriptor(error) => {
                write!(formatter, "invalid bulk-data descriptor: {error}")
            }
        }
    }
}

impl Error for BulkDataPublishError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidDescriptor(error) => Some(error),
            Self::EmptyPayload | Self::LengthOverflow => None,
        }
    }
}

/// Failure to borrow a validated bulk-data payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataReadError {
    /// Handle slot index is outside this pool.
    UnknownSlot,
    /// Slot has not been published.
    NotPublished,
    /// Handle generation no longer names the current slot contents.
    StaleHandle,
    /// Supplied metadata does not exactly match the stored publication.
    DescriptorMismatch,
    /// Descriptor kind differs from this pool's configured kind.
    WrongKind {
        /// Kind configured for this pool.
        expected: BulkDataKind,
        /// Kind supplied by the descriptor.
        actual: BulkDataKind,
    },
    /// Descriptor source differs from this pool's configured source.
    WrongSource {
        /// Source configured for this pool.
        expected: StateSourceId,
        /// Source supplied by the descriptor.
        actual: StateSourceId,
    },
    /// Payload validity ended at or before the check time.
    Expired,
    /// Check timestamp cannot be compared to payload observation time.
    InvalidCheckTime(TimeError),
    /// The bounded read-lease count would overflow.
    LeaseCountExhausted,
}

impl fmt::Display for BulkDataReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSlot => formatter.write_str("bulk-data handle names an unknown slot"),
            Self::NotPublished => formatter.write_str("bulk-data slot is not published"),
            Self::StaleHandle => formatter.write_str("bulk-data handle generation is stale"),
            Self::DescriptorMismatch => {
                formatter.write_str("bulk-data descriptor does not match slot")
            }
            Self::WrongKind { expected, actual } => {
                write!(
                    formatter,
                    "bulk-data kind mismatch: expected {expected:?}, got {actual:?}"
                )
            }
            Self::WrongSource { expected, actual } => {
                write!(
                    formatter,
                    "bulk-data source mismatch: expected {expected}, got {actual}"
                )
            }
            Self::Expired => formatter.write_str("bulk-data payload is expired"),
            Self::InvalidCheckTime(error) => {
                write!(formatter, "invalid bulk-data check time: {error}")
            }
            Self::LeaseCountExhausted => {
                formatter.write_str("bulk-data read lease count exhausted")
            }
        }
    }
}

impl Error for BulkDataReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidCheckTime(error) => Some(error),
            _ => None,
        }
    }
}

/// Failure to validate a bulk payload at the model boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelReadError {
    /// The model request is no longer inside its exclusive deadline or the
    /// payload validity interval.
    DeadlineReached,
    /// The check timestamp uses a different clock domain.
    InvalidCheckTime(TimeError),
    /// The descriptor or generation could not be read from the pool.
    Payload(BulkDataReadError),
}

impl fmt::Display for BulkDataModelReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeadlineReached => {
                formatter.write_str("bulk model input is outside its validity window")
            }
            Self::InvalidCheckTime(error) => {
                write!(formatter, "invalid bulk model check time: {error}")
            }
            Self::Payload(error) => write!(formatter, "bulk model payload unavailable: {error}"),
        }
    }
}

impl Error for BulkDataModelReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidCheckTime(error) => Some(error),
            Self::Payload(error) => Some(error),
            Self::DeadlineReached => None,
        }
    }
}

/// Expected schema and bound for one model-side bulk input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkDataModelSchema {
    kind: BulkDataKind,
    schema_revision: BulkDataSchemaRevision,
    shape: BulkDataShape,
    maximum_bytes: usize,
}

impl BulkDataModelSchema {
    /// Creates an expected schema with a non-zero private input bound.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataModelSchemaError::ZeroCapacity`] when no bytes are
    /// permitted for the model input.
    pub const fn new(
        kind: BulkDataKind,
        schema_revision: BulkDataSchemaRevision,
        shape: BulkDataShape,
        maximum_bytes: usize,
    ) -> Result<Self, BulkDataModelSchemaError> {
        if maximum_bytes == 0 {
            return Err(BulkDataModelSchemaError::ZeroCapacity);
        }
        Ok(Self {
            kind,
            schema_revision,
            shape,
            maximum_bytes,
        })
    }

    fn validate(self, descriptor: BulkDataDescriptor) -> Result<(), BulkDataModelSchemaField> {
        if descriptor.kind() != self.kind {
            return Err(BulkDataModelSchemaField::Kind);
        }
        if descriptor.schema_revision() != self.schema_revision {
            return Err(BulkDataModelSchemaField::SchemaRevision);
        }
        if descriptor.shape() != self.shape {
            return Err(BulkDataModelSchemaField::Shape);
        }
        if usize::try_from(descriptor.byte_length())
            .map_or(true, |length| length > self.maximum_bytes)
        {
            return Err(BulkDataModelSchemaField::ByteLength);
        }
        Ok(())
    }
}

/// A private, copied model buffer with exact descriptor lineage.
#[derive(Debug, PartialEq, Eq)]
pub struct BulkDataModelBuffer<'a> {
    descriptor: BulkDataDescriptor,
    bytes: &'a [u8],
}

impl BulkDataModelBuffer<'_> {
    /// Returns the descriptor that authorized this private copy.
    #[must_use]
    pub const fn descriptor(&self) -> BulkDataDescriptor {
        self.descriptor
    }

    /// Returns immutable bytes in the caller-owned model scratch buffer.
    #[must_use]
    pub const fn bytes(&self) -> &[u8] {
        self.bytes
    }
}

/// Schema field that failed model-side validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelSchemaField {
    /// Payload class differed from the expected model input.
    Kind,
    /// Format revision differed from the expected model input.
    SchemaRevision,
    /// Bounded dimensions differed from the expected model input.
    Shape,
    /// Payload length exceeded the expected model input bound.
    ByteLength,
}

/// Failure to configure a model-side bulk schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelSchemaError {
    /// Model scratch/input capacity must be non-zero.
    ZeroCapacity,
}

impl fmt::Display for BulkDataModelSchemaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("bulk model schema capacity must be non-zero")
    }
}

impl Error for BulkDataModelSchemaError {}

/// Failure while validating and copying a model-side payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataModelValidationError {
    /// Pool read or model deadline validation failed.
    Read(BulkDataModelReadError),
    /// A descriptor field did not match the expected model schema.
    SchemaMismatch(BulkDataModelSchemaField),
    /// Caller-provided scratch space was too small.
    ScratchTooSmall {
        /// Bytes required by the descriptor.
        required: usize,
        /// Bytes available in scratch space.
        available: usize,
    },
    /// Copied bytes did not hash to the descriptor digest.
    DigestMismatch,
}

impl fmt::Display for BulkDataModelValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(formatter, "bulk model read failed: {error}"),
            Self::SchemaMismatch(field) => {
                write!(formatter, "bulk model schema mismatch: {field:?}")
            }
            Self::ScratchTooSmall {
                required,
                available,
            } => write!(
                formatter,
                "bulk model scratch has {available} bytes; {required} required"
            ),
            Self::DigestMismatch => {
                formatter.write_str("bulk model copied payload digest mismatched")
            }
        }
    }
}

impl Error for BulkDataModelValidationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            Self::SchemaMismatch(_) | Self::ScratchTooSmall { .. } | Self::DigestMismatch => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        BulkDataModelFallbackReason, BulkDataModelInput, BulkDataModelReceipt, BulkDataShape,
        ClockDomain, InferenceId,
    };

    fn times() -> (Timestamp, Timestamp) {
        let clock = ClockDomain::monotonic(55).expect("non-zero clock id");
        (
            Timestamp::from_nanos(clock, 10),
            Timestamp::from_nanos(clock, 20),
        )
    }

    #[test]
    fn pool_preallocates_and_publishes_digest_checked_bytes() {
        let source = StateSourceId::from_u128(7);
        let mut pool = BulkDataPool::<2, 8>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[1, 2, 3]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::new(1, [3, 0, 0, 0]).expect("shape"),
                observed_at,
                valid_until,
                StateVersion::new(4),
                None,
            )
            .expect("publish");
        {
            let read = pool.read(descriptor, observed_at).expect("read");
            assert_eq!(read.bytes(), &[1, 2, 3]);
            assert_eq!(read.descriptor(), descriptor);
        }
        assert_eq!(
            descriptor.digest().as_bytes(),
            &[
                0x03, 0x90, 0x58, 0xc6, 0xf2, 0xc0, 0xcb, 0x49, 0x2c, 0x53, 0x3b, 0x0a, 0x4d, 0x14,
                0xef, 0x77, 0xcc, 0x0f, 0x78, 0xab, 0xcc, 0xce, 0xd5, 0x28, 0x7d, 0x84, 0xa1, 0xa2,
                0x01, 0x1c, 0xfb, 0x81,
            ]
        );
        assert_eq!(pool.published_count(), 0);
    }

    #[test]
    fn pool_rejects_empty_or_oversized_writes() {
        let mut pool = BulkDataPool::<1, 2>::new(BulkDataKind::Image, StateSourceId::from_u128(1))
            .expect("pool");
        let mut writer = pool.acquire().expect("slot");
        assert_eq!(
            writer.write_payload(&[]),
            Err(BulkDataWriteError::EmptyPayload)
        );
        assert_eq!(
            writer.write_payload(&[1, 2, 3]),
            Err(BulkDataWriteError::CapacityExceeded {
                attempted: 3,
                maximum: 2,
            })
        );
    }

    #[test]
    fn pool_reports_exhaustion_until_published_payload_is_read() {
        let source = StateSourceId::from_u128(2);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Image, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[1]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("publish");
        assert!(matches!(
            pool.acquire(),
            Err(BulkDataAcquireError::NoAvailableSlot)
        ));
        {
            let read = pool.read(descriptor, observed_at).expect("read");
            assert_eq!(read.bytes(), &[1]);
        }
        assert!(pool.acquire().is_ok());
    }

    #[test]
    fn recycling_increments_generation_and_rejects_old_descriptor() {
        let source = StateSourceId::from_u128(1);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Audio, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut first = pool.acquire().expect("first slot");
        first.write_payload(&[4]).expect("first payload");
        let old = first
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("first publish");
        {
            let read = pool.read(old, observed_at).expect("read first slot");
            assert_eq!(read.bytes(), &[4]);
        }
        let mut second = pool.acquire().expect("recycled slot");
        second.write_payload(&[5]).expect("second payload");
        let current = second
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(2),
                None,
            )
            .expect("second publish");
        assert!(current.handle().generation() > old.handle().generation());
        assert_eq!(
            pool.read(old, observed_at),
            Err(BulkDataReadError::StaleHandle)
        );
        assert_eq!(
            pool.read(current, observed_at).expect("current").bytes(),
            &[5]
        );
    }

    #[test]
    fn active_read_lease_prevents_recycling() {
        let source = StateSourceId::from_u128(1);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[1]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("publish");
        {
            let read = pool.read(descriptor, observed_at).expect("lease");
            assert_eq!(read.bytes(), &[1]);
        }
        assert_eq!(pool.published_count(), 0);
    }

    #[test]
    fn multiple_read_leases_retain_slot_until_last_drop() {
        let source = StateSourceId::from_u128(3);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[2]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("publish");
        let first = pool.read(descriptor, observed_at).expect("first lease");
        let second = pool.read(descriptor, observed_at).expect("second lease");
        assert_eq!(first.bytes(), &[2]);
        assert_eq!(second.bytes(), &[2]);
        drop(first);
        assert_eq!(pool.published_count(), 0);
        drop(second);
        assert!(pool.acquire().is_ok());
    }

    #[test]
    fn read_rejects_exact_validity_deadline_and_substitution() {
        let source = StateSourceId::from_u128(1);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[1]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("publish");
        assert_eq!(
            pool.read(descriptor, valid_until),
            Err(BulkDataReadError::Expired)
        );
        let substituted = BulkDataDescriptor::new(
            descriptor.handle(),
            descriptor.kind(),
            descriptor.schema_revision(),
            descriptor.byte_length(),
            descriptor.shape(),
            descriptor.source(),
            descriptor.observed_at(),
            descriptor.valid_until(),
            StateVersion::new(2),
            descriptor.digest(),
            descriptor.frame_id(),
        )
        .expect("substituted metadata remains structurally valid");
        assert_eq!(
            pool.read(substituted, observed_at),
            Err(BulkDataReadError::DescriptorMismatch)
        );
    }

    #[test]
    fn read_rejects_length_shape_digest_kind_and_source_substitution() {
        let source = StateSourceId::from_u128(1);
        let mut pool = BulkDataPool::<1, 4>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[1]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(1).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("publish");
        let rebuild = |kind, length, shape, source, digest| {
            BulkDataDescriptor::new(
                descriptor.handle(),
                kind,
                descriptor.schema_revision(),
                length,
                shape,
                source,
                descriptor.observed_at(),
                descriptor.valid_until(),
                descriptor.state_version(),
                digest,
                descriptor.frame_id(),
            )
            .expect("substituted metadata remains structurally valid")
        };
        for substituted in [
            rebuild(
                descriptor.kind(),
                descriptor.byte_length() + 1,
                descriptor.shape(),
                descriptor.source(),
                descriptor.digest(),
            ),
            rebuild(
                descriptor.kind(),
                descriptor.byte_length(),
                BulkDataShape::new(1, [1, 0, 0, 0]).expect("changed shape"),
                descriptor.source(),
                descriptor.digest(),
            ),
            rebuild(
                descriptor.kind(),
                descriptor.byte_length(),
                descriptor.shape(),
                descriptor.source(),
                BulkDataDigest::from_bytes([7; 32]),
            ),
        ] {
            assert_eq!(
                pool.read(substituted, observed_at),
                Err(BulkDataReadError::DescriptorMismatch)
            );
        }
        let wrong_kind = rebuild(
            BulkDataKind::Audio,
            descriptor.byte_length(),
            descriptor.shape(),
            descriptor.source(),
            descriptor.digest(),
        );
        assert_eq!(
            pool.read(wrong_kind, observed_at),
            Err(BulkDataReadError::WrongKind {
                expected: BulkDataKind::Tensor,
                actual: BulkDataKind::Audio,
            })
        );
        let wrong_source = rebuild(
            descriptor.kind(),
            descriptor.byte_length(),
            descriptor.shape(),
            StateSourceId::from_u128(99),
            descriptor.digest(),
        );
        assert_eq!(
            pool.read(wrong_source, observed_at),
            Err(BulkDataReadError::WrongSource {
                expected: source,
                actual: StateSourceId::from_u128(99),
            })
        );
    }

    #[test]
    fn model_read_preserves_descriptor_and_fails_closed_at_deadline_or_stale_handle() {
        let source = StateSourceId::from_u128(9);
        let mut pool = BulkDataPool::<1, 8>::new(BulkDataKind::Tensor, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[8, 13]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(2).expect("revision"),
                BulkDataShape::new(1, [2, 0, 0, 0]).expect("shape"),
                observed_at,
                valid_until,
                StateVersion::new(3),
                None,
            )
            .expect("publish");
        let input = BulkDataModelInput::new(
            InferenceId::from_u128(44),
            descriptor,
            Timestamp::from_nanos(observed_at.domain(), 11),
            Timestamp::from_nanos(observed_at.domain(), 15),
        )
        .expect("model input");
        {
            let read = pool
                .read_for_model(input, Timestamp::from_nanos(observed_at.domain(), 12))
                .expect("model payload");
            assert_eq!(read.descriptor(), input.descriptor());
            assert_eq!(read.bytes(), &[8, 13]);
        }
        assert_eq!(
            pool.read_for_model(input, Timestamp::from_nanos(observed_at.domain(), 15)),
            Err(BulkDataModelReadError::DeadlineReached)
        );

        let mut replacement = pool.acquire().expect("recycle");
        replacement
            .write_payload(&[21])
            .expect("replacement payload");
        replacement
            .publish(
                BulkDataSchemaRevision::new(2).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(4),
                None,
            )
            .expect("replacement publish");
        assert_eq!(
            pool.read_for_model(input, Timestamp::from_nanos(observed_at.domain(), 12)),
            Err(BulkDataModelReadError::Payload(
                BulkDataReadError::StaleHandle
            ))
        );
        let fallback = BulkDataModelReceipt::fallback(
            input,
            BulkDataModelFallbackReason::StaleHandle,
            Timestamp::from_nanos(observed_at.domain(), 12),
        )
        .expect("stale payload fallback");
        assert!(fallback.matches_input(input));
    }

    #[test]
    fn copy_for_model_validates_schema_digest_and_private_scratch() {
        let source = StateSourceId::from_u128(12);
        let mut pool = BulkDataPool::<1, 8>::new(BulkDataKind::Image, source).expect("pool");
        let (observed_at, valid_until) = times();
        let mut writer = pool.acquire().expect("slot");
        writer.write_payload(&[9, 7, 5]).expect("payload");
        let descriptor = writer
            .publish(
                BulkDataSchemaRevision::new(3).expect("revision"),
                BulkDataShape::new(1, [3, 0, 0, 0]).expect("shape"),
                observed_at,
                valid_until,
                StateVersion::new(5),
                None,
            )
            .expect("publish");
        let input = BulkDataModelInput::new(
            InferenceId::from_u128(45),
            descriptor,
            Timestamp::from_nanos(observed_at.domain(), 11),
            Timestamp::from_nanos(observed_at.domain(), 19),
        )
        .expect("model input");
        let schema = BulkDataModelSchema::new(
            BulkDataKind::Image,
            BulkDataSchemaRevision::new(3).expect("revision"),
            BulkDataShape::new(1, [3, 0, 0, 0]).expect("shape"),
            3,
        )
        .expect("schema");
        let mut scratch = [0_u8; 3];
        {
            let buffer = pool
                .copy_for_model(
                    input,
                    Timestamp::from_nanos(observed_at.domain(), 12),
                    schema,
                    &mut scratch,
                )
                .expect("private model copy");
            assert_eq!(buffer.descriptor(), descriptor);
            assert_eq!(buffer.bytes(), &[9, 7, 5]);
        }
        assert_eq!(&scratch, &[9, 7, 5]);

        let mut replacement = pool.acquire().expect("slot released after copy");
        replacement
            .write_payload(&[1])
            .expect("replacement payload");
        let replacement_descriptor = replacement
            .publish(
                BulkDataSchemaRevision::new(3).expect("revision"),
                BulkDataShape::scalar(),
                observed_at,
                valid_until,
                StateVersion::new(6),
                None,
            )
            .expect("replacement publish");
        let replacement_input = BulkDataModelInput::new(
            InferenceId::from_u128(46),
            replacement_descriptor,
            Timestamp::from_nanos(observed_at.domain(), 11),
            Timestamp::from_nanos(observed_at.domain(), 19),
        )
        .expect("replacement input");
        let bad_schema = BulkDataModelSchema::new(
            BulkDataKind::Image,
            BulkDataSchemaRevision::new(3).expect("revision"),
            BulkDataShape::new(1, [1, 0, 0, 0]).expect("shape"),
            1,
        )
        .expect("schema");
        let mut small_scratch = [0_u8; 1];
        assert_eq!(
            pool.copy_for_model(
                replacement_input,
                Timestamp::from_nanos(observed_at.domain(), 12),
                bad_schema,
                &mut small_scratch,
            ),
            Err(BulkDataModelValidationError::SchemaMismatch(
                BulkDataModelSchemaField::Shape
            ))
        );
    }
}
