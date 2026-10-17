use std::{error::Error, fmt, num::NonZeroU64, num::NonZeroU128};

use crate::{
    BulkDataDescriptor, BulkDataDigest, ExecutionId, InferenceId, MAX_BOUND_STATE_FIELDS,
    ModelBackendFailureCode, ModelId, ModelRevision, ModelStateInput, RuntimeGenerationId,
    StateFieldId, StateFieldLineage, StateViewBinding, TimeError, Timestamp,
};

/// Fixed number of state-lineage entries representable by the transport
/// metadata envelope.
pub const MAX_MODEL_STATE_TRANSPORT_FIELDS: usize = MAX_BOUND_STATE_FIELDS;

/// Erased, bounded lineage metadata used by a model adapter wire.
///
/// The envelope contains no state values or bulk bytes. It preserves the
/// exact ordered field/source/version/time evidence needed to validate a
/// receiving-side [`StateViewBinding`] without introducing an `Any` container
/// into the core contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelStateTransportLineage {
    at: Timestamp,
    field_count: u8,
    fields: [Option<StateFieldLineage>; MAX_MODEL_STATE_TRANSPORT_FIELDS],
}

impl ModelStateTransportLineage {
    /// Creates and validates a fixed-capacity transport lineage.
    ///
    /// Entries before `field_count` must be populated and entries after it
    /// must be empty. Every field must be fresh at `at` and all fields must
    /// use the same clock domain.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the field table is sparse, duplicated,
    /// stale, or uses incomparable clocks.
    pub fn new(
        at: Timestamp,
        field_count: u8,
        fields: [Option<StateFieldLineage>; MAX_MODEL_STATE_TRANSPORT_FIELDS],
    ) -> Result<Self, ModelStateTransportLineageError> {
        if field_count == 0 {
            return Err(ModelStateTransportLineageError::ZeroFields);
        }
        if usize::from(field_count) > MAX_MODEL_STATE_TRANSPORT_FIELDS {
            return Err(ModelStateTransportLineageError::TooManyFields { field_count });
        }

        let count = usize::from(field_count);
        let mut clock = None;
        for (index, field) in fields.iter().enumerate() {
            let Some(field) = field else {
                if index < count {
                    return Err(ModelStateTransportLineageError::SparseFields { index });
                }
                continue;
            };
            if index >= count {
                return Err(ModelStateTransportLineageError::TrailingField { index });
            }
            if fields[..index]
                .iter()
                .flatten()
                .any(|previous| previous.field_id() == field.field_id())
            {
                return Err(ModelStateTransportLineageError::DuplicateField(
                    field.field_id(),
                ));
            }
            field
                .valid_until()
                .checked_duration_since(field.observed_at())
                .map_err(ModelStateTransportLineageError::InvalidFieldTime)?;
            at.checked_duration_since(field.observed_at())
                .map_err(ModelStateTransportLineageError::InvalidFieldTime)?;
            if at.as_nanos() >= field.valid_until().as_nanos() {
                return Err(ModelStateTransportLineageError::StaleField(
                    field.field_id(),
                ));
            }
            if let Some(expected) = clock {
                if expected != field.observed_at().domain() {
                    return Err(ModelStateTransportLineageError::ClockMismatch {
                        field_id: field.field_id(),
                    });
                }
            } else {
                clock = Some(field.observed_at().domain());
            }
        }

        Ok(Self {
            at,
            field_count,
            fields,
        })
    }

    /// Converts a validated state binding into fixed-capacity wire metadata.
    ///
    /// # Errors
    ///
    /// Returns [`ModelStateTransportLineageError::TooManyFields`] when the
    /// compile-time binding exceeds the transport envelope capacity.
    pub fn from_binding<const FIELDS: usize>(
        binding: StateViewBinding<FIELDS>,
    ) -> Result<Self, ModelStateTransportLineageError> {
        if FIELDS == 0 {
            return Err(ModelStateTransportLineageError::ZeroFields);
        }
        if FIELDS > MAX_MODEL_STATE_TRANSPORT_FIELDS {
            let field_count = u8::try_from(FIELDS).unwrap_or(u8::MAX);
            return Err(ModelStateTransportLineageError::TooManyFields { field_count });
        }
        let mut fields = [None; MAX_MODEL_STATE_TRANSPORT_FIELDS];
        for (index, field) in binding.lineage().fields().into_iter().enumerate() {
            fields[index] = Some(field);
        }
        let field_count =
            u8::try_from(FIELDS).map_err(|_| ModelStateTransportLineageError::TooManyFields {
                field_count: u8::MAX,
            })?;
        Self::new(binding.at(), field_count, fields)
    }

    /// Returns the view read instant.
    #[must_use]
    pub const fn at(self) -> Timestamp {
        self.at
    }

    /// Returns the number of populated lineage entries.
    #[must_use]
    pub const fn field_count(self) -> u8 {
        self.field_count
    }

    /// Returns the fixed-capacity ordered lineage slots.
    #[must_use]
    pub const fn fields(self) -> [Option<StateFieldLineage>; MAX_MODEL_STATE_TRANSPORT_FIELDS] {
        self.fields
    }
}

/// Failure to validate bounded model state lineage metadata at a process
/// boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStateTransportLineageError {
    /// A state view must contain at least one field.
    ZeroFields,
    /// The fixed transport envelope cannot carry this many fields.
    TooManyFields {
        /// Number of fields requested by the sender.
        field_count: u8,
    },
    /// A required prefix entry was absent.
    SparseFields {
        /// Missing slot index.
        index: usize,
    },
    /// An entry appeared after the declared field count.
    TrailingField {
        /// Unexpected populated slot index.
        index: usize,
    },
    /// A field identity appeared more than once.
    DuplicateField(StateFieldId),
    /// A field validity interval or observation comparison was incoherent.
    InvalidFieldTime(TimeError),
    /// Fields used incomparable clock domains.
    ClockMismatch {
        /// Field whose clock differs from the first field.
        field_id: StateFieldId,
    },
    /// A field was stale at the transported view instant.
    StaleField(StateFieldId),
}

impl fmt::Display for ModelStateTransportLineageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroFields => formatter.write_str("model transport lineage must contain a field"),
            Self::TooManyFields { field_count } => {
                write!(
                    formatter,
                    "model transport lineage carries too many fields: {field_count}"
                )
            }
            Self::SparseFields { index } => {
                write!(
                    formatter,
                    "model transport lineage field {index} is missing"
                )
            }
            Self::TrailingField { index } => {
                write!(
                    formatter,
                    "model transport lineage has trailing field {index}"
                )
            }
            Self::DuplicateField(field_id) => {
                write!(formatter, "model transport lineage repeats {field_id}")
            }
            Self::InvalidFieldTime(error) => {
                write!(formatter, "invalid model transport time: {error}")
            }
            Self::ClockMismatch { field_id } => {
                write!(
                    formatter,
                    "model transport field {field_id} uses another clock"
                )
            }
            Self::StaleField(field_id) => {
                write!(formatter, "model transport field {field_id} is stale")
            }
        }
    }
}

impl Error for ModelStateTransportLineageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidFieldTime(error) => Some(error),
            Self::ZeroFields
            | Self::TooManyFields { .. }
            | Self::SparseFields { .. }
            | Self::TrailingField { .. }
            | Self::DuplicateField(_)
            | Self::ClockMismatch { .. }
            | Self::StaleField(_) => None,
        }
    }
}

/// Metadata-only request evidence for a cross-process heterogeneous model
/// adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelStateTransportInput {
    model_id: ModelId,
    model_revision: ModelRevision,
    inference_id: InferenceId,
    execution_id: ExecutionId,
    requested_at: Timestamp,
    deadline: Timestamp,
    state: ModelStateTransportLineage,
}

impl ModelStateTransportInput {
    /// Creates a metadata-only request after validating its identity, timing,
    /// and state-read instant.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the request window is empty, uses
    /// incomparable clocks, or does not match the lineage read instant.
    pub fn new(
        model_id: ModelId,
        model_revision: ModelRevision,
        inference_id: InferenceId,
        execution_id: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
        state: ModelStateTransportLineage,
    ) -> Result<Self, ModelStateTransportInputError> {
        let duration = deadline
            .checked_duration_since(requested_at)
            .map_err(ModelStateTransportInputError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(ModelStateTransportInputError::EmptyDeadline);
        }
        if state.at() != requested_at {
            return Err(ModelStateTransportInputError::StateTimeMismatch);
        }
        Ok(Self {
            model_id,
            model_revision,
            inference_id,
            execution_id,
            requested_at,
            deadline,
            state,
        })
    }

    /// Creates a transport request from a validated model state envelope.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the request window or fixed lineage cannot
    /// be represented by the transport contract.
    pub fn from_input<const FIELDS: usize>(
        input: ModelStateInput<FIELDS>,
    ) -> Result<Self, ModelStateTransportInputError> {
        let state = ModelStateTransportLineage::from_binding(input.state())
            .map_err(ModelStateTransportInputError::Lineage)?;
        Self::new(
            input.model_id(),
            input.model_revision(),
            input.inference_id(),
            input.execution_id(),
            input.requested_at(),
            input.deadline(),
            state,
        )
    }

    /// Returns the model identity.
    #[must_use]
    pub const fn model_id(self) -> ModelId {
        self.model_id
    }

    /// Returns the model revision.
    #[must_use]
    pub const fn model_revision(self) -> ModelRevision {
        self.model_revision
    }

    /// Returns the inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }

    /// Returns the owning execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the request timestamp.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }

    /// Returns the exclusive inference deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }

    /// Returns the transported state lineage.
    #[must_use]
    pub const fn state(self) -> ModelStateTransportLineage {
        self.state
    }
}

/// Failure to construct cross-process model request evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStateTransportInputError {
    /// Request and deadline use incomparable clocks or are reversed.
    InvalidDeadline(TimeError),
    /// The request has no execution window.
    EmptyDeadline,
    /// State lineage and request do not share the exact read instant.
    StateTimeMismatch,
    /// The bounded lineage could not be represented or validated.
    Lineage(ModelStateTransportLineageError),
}

impl fmt::Display for ModelStateTransportInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDeadline(error) => {
                write!(formatter, "invalid model transport deadline: {error}")
            }
            Self::EmptyDeadline => formatter.write_str("model transport deadline is empty"),
            Self::StateTimeMismatch => {
                formatter.write_str("model transport state time differs from request")
            }
            Self::Lineage(error) => write!(formatter, "invalid model transport lineage: {error}"),
        }
    }
}

impl Error for ModelStateTransportInputError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidDeadline(error) => Some(error),
            Self::Lineage(error) => Some(error),
            Self::EmptyDeadline | Self::StateTimeMismatch => None,
        }
    }
}

/// Terminal status carried by a metadata-only heterogeneous model result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelStateTransportOutcome {
    /// Typed adapter output was completed inside the exclusive deadline.
    Completed {
        /// Time at which the adapter completed.
        completed_at: Timestamp,
    },
    /// Adapter rejected the request after accepting it.
    BackendFailed {
        /// Stable adapter failure category.
        code: ModelBackendFailureCode,
        /// Time at which the failure became authoritative.
        occurred_at: Timestamp,
    },
    /// The adapter completed too late to become eligible.
    DeadlineMissed {
        /// Time at which the deadline miss became authoritative.
        occurred_at: Timestamp,
    },
    /// The receiving runtime could not dispatch the request to a ready model.
    Unavailable {
        /// Time at which unavailability became authoritative.
        occurred_at: Timestamp,
    },
}

/// Replayable, metadata-only result evidence for one heterogeneous model
/// request crossing a process boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelStateTransportReceipt {
    input: ModelStateTransportInput,
    outcome: ModelStateTransportOutcome,
}

impl ModelStateTransportReceipt {
    /// Creates a completed result and verifies its exclusive deadline.
    ///
    /// # Errors
    ///
    /// Returns [`ModelStateTransportReceiptError`] when completion is before
    /// the request, uses another clock, or reaches the deadline.
    pub fn completed(
        input: ModelStateTransportInput,
        completed_at: Timestamp,
    ) -> Result<Self, ModelStateTransportReceiptError> {
        completed_at
            .checked_duration_since(input.requested_at())
            .map_err(ModelStateTransportReceiptError::InvalidOutcomeTime)?;
        if completed_at.domain() != input.deadline().domain()
            || completed_at.as_nanos() >= input.deadline().as_nanos()
        {
            return Err(ModelStateTransportReceiptError::CompletionOutsideWindow);
        }
        Ok(Self {
            input,
            outcome: ModelStateTransportOutcome::Completed { completed_at },
        })
    }

    /// Creates a terminal non-success result with a causally valid time.
    ///
    /// # Errors
    ///
    /// Returns [`ModelStateTransportReceiptError::InvalidOutcomeTime`] when
    /// the result time predates the request or uses another clock.
    pub fn terminal(
        input: ModelStateTransportInput,
        outcome: ModelStateTransportOutcome,
    ) -> Result<Self, ModelStateTransportReceiptError> {
        let occurred_at = match outcome {
            ModelStateTransportOutcome::Completed { completed_at } => {
                return Self::completed(input, completed_at);
            }
            ModelStateTransportOutcome::BackendFailed { occurred_at, .. }
            | ModelStateTransportOutcome::DeadlineMissed { occurred_at }
            | ModelStateTransportOutcome::Unavailable { occurred_at } => occurred_at,
        };
        occurred_at
            .checked_duration_since(input.requested_at())
            .map_err(ModelStateTransportReceiptError::InvalidOutcomeTime)?;
        Ok(Self { input, outcome })
    }

    /// Returns the exact metadata-only request evidence.
    #[must_use]
    pub const fn input(self) -> ModelStateTransportInput {
        self.input
    }

    /// Returns the terminal result status.
    #[must_use]
    pub const fn outcome(self) -> ModelStateTransportOutcome {
        self.outcome
    }

    /// Returns whether this result belongs to the exact request evidence.
    #[must_use]
    pub fn matches_input(self, input: ModelStateTransportInput) -> bool {
        self.input == input
    }
}

/// Failure to construct heterogeneous model result evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStateTransportReceiptError {
    /// Result time predates the request or uses another clock.
    InvalidOutcomeTime(TimeError),
    /// A completed result reached or crossed the exclusive deadline.
    CompletionOutsideWindow,
}

impl fmt::Display for ModelStateTransportReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidOutcomeTime(error) => {
                write!(formatter, "invalid model transport result time: {error}")
            }
            Self::CompletionOutsideWindow => {
                formatter.write_str("model transport completion is outside its deadline window")
            }
        }
    }
}

impl Error for ModelStateTransportReceiptError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidOutcomeTime(error) => Some(error),
            Self::CompletionOutsideWindow => None,
        }
    }
}

/// Identifies the Kinetra namespace that owns a cross-process bulk pool.
///
/// A namespace is deliberately separate from a slot handle. It prevents a
/// descriptor from one runtime or deployment from being mapped by another
/// runtime that happens to observe the same numeric slot and generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataNamespace(NonZeroU128);

impl BulkDataNamespace {
    /// Creates a namespace, rejecting the reserved zero value.
    #[must_use]
    pub const fn new(value: u128) -> Option<Self> {
        match NonZeroU128::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the stable numeric namespace value.
    #[must_use]
    pub const fn as_u128(self) -> u128 {
        self.0.get()
    }
}

impl fmt::Display for BulkDataNamespace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "bulk-namespace:{:032x}", self.0.get())
    }
}

/// Identifies one lifetime of a cross-process bulk pool.
///
/// A pool generation changes whenever the owning process recreates the pool.
/// It is distinct from the per-slot generation in [`crate::BulkDataHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BulkDataPoolGeneration(NonZeroU64);

impl BulkDataPoolGeneration {
    /// Creates a pool generation, rejecting the reserved zero value.
    #[must_use]
    pub const fn new(value: u64) -> Option<Self> {
        match NonZeroU64::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the stable numeric pool generation.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// An opaque, generation-bound reference suitable for a transport adapter.
///
/// The reference contains metadata only. It is not a pointer, file path,
/// socket address, transport token, device handle, or actuator capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataTransportReference {
    namespace: BulkDataNamespace,
    runtime_generation: RuntimeGenerationId,
    pool_generation: BulkDataPoolGeneration,
    descriptor: BulkDataDescriptor,
}

impl BulkDataTransportReference {
    /// Binds a validated descriptor to one namespace and pool lifetime.
    #[must_use]
    pub const fn new(
        namespace: BulkDataNamespace,
        runtime_generation: RuntimeGenerationId,
        pool_generation: BulkDataPoolGeneration,
        descriptor: BulkDataDescriptor,
    ) -> Self {
        Self {
            namespace,
            runtime_generation,
            pool_generation,
            descriptor,
        }
    }

    /// Returns the owning Kinetra namespace.
    #[must_use]
    pub const fn namespace(self) -> BulkDataNamespace {
        self.namespace
    }

    /// Returns the runtime process generation that owns the pool.
    #[must_use]
    pub const fn runtime_generation(self) -> RuntimeGenerationId {
        self.runtime_generation
    }

    /// Returns the pool lifetime that produced this reference.
    #[must_use]
    pub const fn pool_generation(self) -> BulkDataPoolGeneration {
        self.pool_generation
    }

    /// Returns the exact V0.4.2 descriptor lineage.
    #[must_use]
    pub const fn descriptor(self) -> BulkDataDescriptor {
        self.descriptor
    }

    /// Validates identity and freshness before a transport adapter maps bytes.
    ///
    /// The caller must supply the namespace, runtime generation, and pool
    /// generation it currently owns. A mismatch is rejected before any
    /// platform-specific mapping or permission operation is attempted.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataTransportValidationError`] when the namespace,
    /// runtime generation, or pool generation differs, the timestamp uses
    /// another clock, or the descriptor has expired.
    pub fn validate_at(
        self,
        expected_namespace: BulkDataNamespace,
        expected_runtime_generation: RuntimeGenerationId,
        expected_pool_generation: BulkDataPoolGeneration,
        checked_at: Timestamp,
    ) -> Result<(), BulkDataTransportValidationError> {
        if self.namespace != expected_namespace {
            return Err(BulkDataTransportValidationError::NamespaceMismatch);
        }
        if self.runtime_generation != expected_runtime_generation {
            return Err(BulkDataTransportValidationError::RuntimeGenerationMismatch);
        }
        if self.pool_generation != expected_pool_generation {
            return Err(BulkDataTransportValidationError::PoolGenerationMismatch);
        }
        if self
            .descriptor
            .is_fresh_at(checked_at)
            .map_err(BulkDataTransportValidationError::InvalidCheckTime)?
        {
            Ok(())
        } else {
            Err(BulkDataTransportValidationError::Expired)
        }
    }
}

/// Failure to validate a cross-process reference before mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataTransportValidationError {
    /// The reference belongs to another Kinetra namespace.
    NamespaceMismatch,
    /// The reference belongs to another runtime process generation.
    RuntimeGenerationMismatch,
    /// The reference belongs to an older or unrelated pool lifetime.
    PoolGenerationMismatch,
    /// The check timestamp cannot be compared with descriptor provenance.
    InvalidCheckTime(TimeError),
    /// The descriptor is no longer valid at the check time.
    Expired,
}

impl fmt::Display for BulkDataTransportValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NamespaceMismatch => formatter.write_str("bulk transport namespace mismatch"),
            Self::RuntimeGenerationMismatch => {
                formatter.write_str("bulk transport runtime generation mismatch")
            }
            Self::PoolGenerationMismatch => {
                formatter.write_str("bulk transport pool generation mismatch")
            }
            Self::InvalidCheckTime(error) => {
                write!(formatter, "invalid bulk transport check time: {error}")
            }
            Self::Expired => formatter.write_str("bulk transport reference is expired"),
        }
    }
}

impl Error for BulkDataTransportValidationError {}

/// Why a transport adapter could not expose a borrowed or copied payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataTransportFallbackReason {
    /// The descriptor's validity interval ended before mapping completed.
    Expired,
    /// The per-slot generation no longer exists.
    StaleHandle,
    /// The namespace did not identify this runtime.
    NamespaceMismatch,
    /// The pool lifetime did not identify this pool.
    PoolGenerationMismatch,
    /// The operating system denied access to the backing region.
    PermissionDenied,
    /// The backing region could not be mapped or validated.
    MappingFailed,
    /// The received payload digest differs from the descriptor lineage.
    DigestMismatch,
    /// The publisher process or pool disappeared.
    PublisherLost,
    /// The receiving process lost its reader lease.
    ReaderLost,
    /// A lease exceeded the adapter's bounded cleanup interval.
    LeaseTimeout,
    /// The platform cannot perform the required orphan cleanup operation.
    CleanupUnavailable,
    /// A required orphan cleanup operation was attempted and failed.
    CleanupFailed,
    /// The candidate transport does not support the current platform.
    UnsupportedPlatform,
    /// No bounded payload or copy fallback was available.
    Unavailable,
}

/// Terminal result of one cross-process transport access attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulkDataTransportOutcome {
    /// Bytes were borrowed through an immutable transport view.
    Borrowed {
        /// Digest verified by the receiving adapter.
        digest: BulkDataDigest,
        /// Time at which validation completed.
        completed_at: Timestamp,
    },
    /// Bytes were copied into bounded receiver-owned storage.
    Copied {
        /// Digest verified after the bounded copy.
        digest: BulkDataDigest,
        /// Time at which validation completed.
        completed_at: Timestamp,
    },
    /// The adapter selected an explicit, non-actuating fallback.
    Fallback {
        /// Typed reason for the fallback.
        reason: BulkDataTransportFallbackReason,
        /// Time at which the fallback became authoritative.
        occurred_at: Timestamp,
    },
}

/// Replayable evidence for one cross-process transport access attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDataTransportReceipt {
    reference: BulkDataTransportReference,
    outcome: BulkDataTransportOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BulkDataTransportSuccessKind {
    Borrowed,
    Copied,
}

impl BulkDataTransportReceipt {
    /// Creates evidence for an immutable borrowed view.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataTransportReceiptError`] when the digest does not
    /// match the reference or completion is outside its validity window.
    pub fn borrowed(
        reference: BulkDataTransportReference,
        digest: BulkDataDigest,
        completed_at: Timestamp,
    ) -> Result<Self, BulkDataTransportReceiptError> {
        Self::successful(
            reference,
            digest,
            completed_at,
            BulkDataTransportSuccessKind::Borrowed,
        )
    }

    /// Creates evidence for a bounded receiver-owned copy.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataTransportReceiptError`] when the digest does not
    /// match the reference or completion is outside its validity window.
    pub fn copied(
        reference: BulkDataTransportReference,
        digest: BulkDataDigest,
        completed_at: Timestamp,
    ) -> Result<Self, BulkDataTransportReceiptError> {
        Self::successful(
            reference,
            digest,
            completed_at,
            BulkDataTransportSuccessKind::Copied,
        )
    }

    /// Creates evidence for an explicit transport fallback.
    ///
    /// # Errors
    ///
    /// Returns [`BulkDataTransportReceiptError::InvalidOutcomeTime`] when the
    /// fallback timestamp uses another clock or predates observation.
    pub fn fallback(
        reference: BulkDataTransportReference,
        reason: BulkDataTransportFallbackReason,
        occurred_at: Timestamp,
    ) -> Result<Self, BulkDataTransportReceiptError> {
        occurred_at
            .checked_duration_since(reference.descriptor().observed_at())
            .map_err(BulkDataTransportReceiptError::InvalidOutcomeTime)?;
        Ok(Self {
            reference,
            outcome: BulkDataTransportOutcome::Fallback {
                reason,
                occurred_at,
            },
        })
    }

    fn successful(
        reference: BulkDataTransportReference,
        digest: BulkDataDigest,
        completed_at: Timestamp,
        kind: BulkDataTransportSuccessKind,
    ) -> Result<Self, BulkDataTransportReceiptError> {
        if digest != reference.descriptor().digest() {
            return Err(BulkDataTransportReceiptError::DigestMismatch);
        }
        if !reference
            .descriptor()
            .is_fresh_at(completed_at)
            .map_err(BulkDataTransportReceiptError::InvalidOutcomeTime)?
        {
            return Err(BulkDataTransportReceiptError::CompletionOutsideWindow);
        }
        let outcome = match kind {
            BulkDataTransportSuccessKind::Borrowed => BulkDataTransportOutcome::Borrowed {
                digest,
                completed_at,
            },
            BulkDataTransportSuccessKind::Copied => BulkDataTransportOutcome::Copied {
                digest,
                completed_at,
            },
        };
        Ok(Self { reference, outcome })
    }

    /// Returns the exact reference lineage.
    #[must_use]
    pub const fn reference(self) -> BulkDataTransportReference {
        self.reference
    }

    /// Returns the terminal transport outcome.
    #[must_use]
    pub const fn outcome(self) -> BulkDataTransportOutcome {
        self.outcome
    }

    /// Returns whether this receipt can be replayed for `expected_reference`.
    #[must_use]
    pub fn matches_reference(self, expected_reference: BulkDataTransportReference) -> bool {
        self.reference == expected_reference
    }
}

/// Invalid cross-process transport receipt evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkDataTransportReceiptError {
    /// A transport-reported digest differs from descriptor lineage.
    DigestMismatch,
    /// A borrowed/copy outcome completed outside the descriptor validity window.
    CompletionOutsideWindow,
    /// Outcome time uses another clock or predates observation.
    InvalidOutcomeTime(TimeError),
}

impl fmt::Display for BulkDataTransportReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DigestMismatch => {
                formatter.write_str("bulk transport digest differs from descriptor")
            }
            Self::CompletionOutsideWindow => {
                formatter.write_str("bulk transport completion is outside validity window")
            }
            Self::InvalidOutcomeTime(error) => {
                write!(formatter, "invalid bulk transport outcome time: {error}")
            }
        }
    }
}

impl Error for BulkDataTransportReceiptError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BulkDataHandle, BulkDataKind, BulkDataSchemaRevision, BulkDataShape, StateSourceId,
        StateVersion,
    };

    fn fixture() -> (BulkDataTransportReference, Timestamp, Timestamp) {
        let Some(clock) = crate::ClockDomain::monotonic(7) else {
            panic!("test clock identity must be non-zero");
        };
        let observed_at = Timestamp::from_nanos(clock, 10);
        let valid_until = Timestamp::from_nanos(clock, 100);
        let descriptor = BulkDataDescriptor::new(
            BulkDataHandle::new(2, 3).expect("test generation must be non-zero"),
            BulkDataKind::Image,
            BulkDataSchemaRevision::new(1).expect("test schema must be non-zero"),
            3,
            BulkDataShape::new(1, [3, 0, 0, 0]).expect("test shape must be valid"),
            StateSourceId::from_u128(5),
            observed_at,
            valid_until,
            StateVersion::new(1),
            BulkDataDigest::from_bytes([9; 32]),
            None,
        )
        .expect("test descriptor must be valid");
        let reference = BulkDataTransportReference::new(
            BulkDataNamespace::new(11).expect("test namespace must be non-zero"),
            RuntimeGenerationId::new(13).expect("test runtime generation must be non-zero"),
            BulkDataPoolGeneration::new(12).expect("test pool generation must be non-zero"),
            descriptor,
        );
        (reference, observed_at, valid_until)
    }

    fn model_time(nanos: u64) -> Timestamp {
        let Some(clock) = crate::ClockDomain::monotonic(7) else {
            panic!("test clock identity must be non-zero");
        };
        Timestamp::from_nanos(clock, nanos)
    }

    fn model_binding() -> StateViewBinding<2> {
        StateViewBinding::new(crate::StateViewLineage::new(
            model_time(20),
            [
                crate::StateFieldLineage::new(
                    crate::StateFieldId::from_u128(21),
                    StateSourceId::from_u128(22),
                    StateVersion::new(3),
                    model_time(10),
                    model_time(80),
                ),
                crate::StateFieldLineage::new(
                    crate::StateFieldId::from_u128(23),
                    StateSourceId::from_u128(24),
                    StateVersion::new(4),
                    model_time(15),
                    model_time(90),
                ),
            ],
        ))
        .expect("model binding is fresh and coherent")
    }

    fn model_input() -> crate::ModelStateInput<2> {
        crate::ModelStateInput::new(
            crate::ModelId::from_u128(25),
            crate::ModelRevision::new(1).expect("model revision is non-zero"),
            crate::InferenceId::from_u128(26),
            crate::ExecutionId::from_u128(27),
            model_time(20),
            model_time(80),
            model_binding(),
        )
        .expect("model input is coherent")
    }

    #[test]
    fn model_state_transport_lineage_preserves_exact_bounded_metadata() {
        let binding = model_binding();
        let transport = ModelStateTransportLineage::from_binding(binding)
            .expect("two-field binding fits the fixed transport envelope");

        assert_eq!(transport.at(), binding.at());
        assert_eq!(transport.field_count(), 2);
        assert_eq!(transport.fields()[0], Some(binding.lineage().fields()[0]));
        assert_eq!(transport.fields()[1], Some(binding.lineage().fields()[1]));
        assert!(transport.fields()[2..].iter().all(Option::is_none));
    }

    #[test]
    fn model_state_transport_lineage_rejects_shape_and_freshness_failures() {
        let binding = model_binding();
        let mut fields = [None; MAX_MODEL_STATE_TRANSPORT_FIELDS];
        fields[0] = Some(binding.lineage().fields()[0]);
        assert_eq!(
            ModelStateTransportLineage::new(model_time(20), 2, fields),
            Err(ModelStateTransportLineageError::SparseFields { index: 1 })
        );

        fields[1] = fields[0];
        assert!(matches!(
            ModelStateTransportLineage::new(model_time(20), 2, fields),
            Err(ModelStateTransportLineageError::DuplicateField(_))
        ));

        assert!(matches!(
            ModelStateTransportLineage::new(
                model_time(80),
                2,
                [
                    Some(binding.lineage().fields()[0]),
                    Some(binding.lineage().fields()[1]),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
            ),
            Err(ModelStateTransportLineageError::StaleField(_))
        ));
    }

    #[test]
    fn model_state_transport_receipt_binds_input_and_deadline() {
        let input = ModelStateTransportInput::from_input(model_input())
            .expect("validated model input fits transport metadata");
        let completed = ModelStateTransportReceipt::completed(input, model_time(30))
            .expect("completion is inside the exclusive deadline");
        assert!(completed.matches_input(input));
        assert!(matches!(
            completed.outcome(),
            ModelStateTransportOutcome::Completed { completed_at } if completed_at == model_time(30)
        ));

        assert_eq!(
            ModelStateTransportReceipt::completed(input, model_time(80)),
            Err(ModelStateTransportReceiptError::CompletionOutsideWindow)
        );
        let failed = ModelStateTransportReceipt::terminal(
            input,
            ModelStateTransportOutcome::BackendFailed {
                code: ModelBackendFailureCode::Inference,
                occurred_at: model_time(30),
            },
        )
        .expect("terminal backend failure keeps causal time");
        assert!(matches!(
            failed.outcome(),
            ModelStateTransportOutcome::BackendFailed {
                code: ModelBackendFailureCode::Inference,
                ..
            }
        ));
        assert!(matches!(
            ModelStateTransportReceipt::terminal(
                input,
                ModelStateTransportOutcome::Unavailable {
                    occurred_at: model_time(10),
                },
            ),
            Err(ModelStateTransportReceiptError::InvalidOutcomeTime(_))
        ));
    }

    #[test]
    fn identity_must_match_before_freshness_is_checked() {
        let (reference, _, _) = fixture();
        let checked_at = Timestamp::from_nanos(reference.descriptor().observed_at().domain(), 20);

        assert_eq!(
            reference.validate_at(
                BulkDataNamespace::new(99).expect("test namespace must be non-zero"),
                reference.runtime_generation(),
                reference.pool_generation(),
                checked_at,
            ),
            Err(BulkDataTransportValidationError::NamespaceMismatch)
        );
        assert_eq!(
            reference.validate_at(
                reference.namespace(),
                RuntimeGenerationId::new(99).expect("test runtime generation must be non-zero"),
                reference.pool_generation(),
                checked_at,
            ),
            Err(BulkDataTransportValidationError::RuntimeGenerationMismatch)
        );
        assert_eq!(
            reference.validate_at(
                reference.namespace(),
                reference.runtime_generation(),
                BulkDataPoolGeneration::new(99).expect("test generation must be non-zero"),
                checked_at,
            ),
            Err(BulkDataTransportValidationError::PoolGenerationMismatch)
        );
    }

    #[test]
    fn reference_validation_rejects_expiry_and_unrelated_clock() {
        let (reference, _, valid_until) = fixture();
        let expired_at = Timestamp::from_nanos(reference.descriptor().observed_at().domain(), 100);
        assert_eq!(
            reference.validate_at(
                reference.namespace(),
                reference.runtime_generation(),
                reference.pool_generation(),
                expired_at,
            ),
            Err(BulkDataTransportValidationError::Expired)
        );

        let Some(other_clock) = crate::ClockDomain::monotonic(8) else {
            panic!("test clock identity must be non-zero");
        };
        let unrelated_time = Timestamp::from_nanos(other_clock, valid_until.as_nanos());
        assert!(matches!(
            reference.validate_at(
                reference.namespace(),
                reference.runtime_generation(),
                reference.pool_generation(),
                unrelated_time,
            ),
            Err(BulkDataTransportValidationError::InvalidCheckTime(
                TimeError::ClockDomainMismatch { .. }
            ))
        ));
    }

    #[test]
    fn successful_receipts_verify_digest_and_are_replayable() {
        let (reference, _, _) = fixture();
        let completed_at = Timestamp::from_nanos(reference.descriptor().observed_at().domain(), 20);

        let receipt = BulkDataTransportReceipt::copied(
            reference,
            reference.descriptor().digest(),
            completed_at,
        )
        .expect("matching digest in validity window must be accepted");
        assert!(receipt.matches_reference(reference));
        assert!(matches!(
            receipt.outcome(),
            BulkDataTransportOutcome::Copied { .. }
        ));
        assert_eq!(
            BulkDataTransportReceipt::borrowed(
                reference,
                BulkDataDigest::from_bytes([1; 32]),
                completed_at
            ),
            Err(BulkDataTransportReceiptError::DigestMismatch)
        );
    }

    #[test]
    fn fallback_receipts_allow_post_expiry_failure_evidence() {
        let (reference, _, valid_until) = fixture();
        let receipt = BulkDataTransportReceipt::fallback(
            reference,
            BulkDataTransportFallbackReason::PublisherLost,
            valid_until,
        )
        .expect("fallback can be observed at the validity boundary");

        assert!(matches!(
            receipt.outcome(),
            BulkDataTransportOutcome::Fallback {
                reason: BulkDataTransportFallbackReason::PublisherLost,
                ..
            }
        ));

        let cleanup_receipt = BulkDataTransportReceipt::fallback(
            reference,
            BulkDataTransportFallbackReason::CleanupUnavailable,
            valid_until,
        )
        .expect("unsupported platform cleanup must remain replayable evidence");
        assert!(matches!(
            cleanup_receipt.outcome(),
            BulkDataTransportOutcome::Fallback {
                reason: BulkDataTransportFallbackReason::CleanupUnavailable,
                ..
            }
        ));

        let digest_receipt = BulkDataTransportReceipt::fallback(
            reference,
            BulkDataTransportFallbackReason::DigestMismatch,
            valid_until,
        )
        .expect("digest substitution must remain replayable evidence");
        assert!(matches!(
            digest_receipt.outcome(),
            BulkDataTransportOutcome::Fallback {
                reason: BulkDataTransportFallbackReason::DigestMismatch,
                ..
            }
        ));
    }
}
