//! Bounded history references, never a restored warehouse or physical permission.
use super::ContextContractError;
use crate::{
    CorrelationId, MemoryExclusions, MemoryId, MemoryQuery, MemoryRecord, MemoryRevision,
    MemorySourceKind, MemorySourceReference, Timestamp, WorldEntityId,
};

/// Full original record identity/integrity assertion; checksum is not authentication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextRecordReference {
    cause: CorrelationId,
    version: u32,
    digest: [u8; 32],
}
impl ContextRecordReference {
    /// Retains original record metadata without opening its bytes.
    /// # Errors
    /// Rejects zero identities, version and digest.
    pub fn new(
        cause: CorrelationId,
        version: u32,
        digest: [u8; 32],
    ) -> Result<Self, ContextContractError> {
        if cause.as_u128() == 0 || version == 0 || digest == [0; 32] {
            return Err(ContextContractError::InvalidIdentity);
        }
        Ok(Self {
            cause,
            version,
            digest,
        })
    }
    /// Original causal ID.
    #[must_use]
    pub const fn cause(self) -> CorrelationId {
        self.cause
    }
    /// Original independent record schema version.
    #[must_use]
    pub const fn version(self) -> u32 {
        self.version
    }
    /// Original complete-byte integrity assertion.
    #[must_use]
    pub const fn digest(self) -> [u8; 32] {
        self.digest
    }
}
/// Original child classification, never rewritten to success by safe stopping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextReceiptOutcome {
    /// Original child passed its independently commissioned verification.
    Success,
    /// Original child failed.
    Failure,
    /// Original child was cancelled, without claiming the goal complete.
    Cancelled,
    /// Original child requires intervention or lacks a definite physical outcome.
    Unknown,
}
/// Historical physical child reference. It contains no permit or authority grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextReceiptReference {
    source: MemorySourceReference,
    outcome: ContextReceiptOutcome,
    settled_at: Timestamp,
    adopted_at: Timestamp,
    execution: crate::ExecutionId,
}
impl ContextReceiptReference {
    /// Retains source assertions; external composition still verifies original bytes.
    /// # Errors
    /// Rejects task-only sources or backward/incomparable settlement/adoption windows.
    pub fn new(
        source: MemorySourceReference,
        outcome: ContextReceiptOutcome,
        settled_at: Timestamp,
        adopted_at: Timestamp,
    ) -> Result<Self, ContextContractError> {
        let MemorySourceKind::Episode { execution, .. } = source.kind() else {
            return Err(ContextContractError::Binding);
        };
        if settled_at
            .checked_duration_since(source.task().declared_at())
            .is_err()
            || adopted_at.checked_duration_since(settled_at).is_err()
        {
            return Err(ContextContractError::Binding);
        }
        Ok(Self {
            source,
            outcome,
            settled_at,
            adopted_at,
            execution,
        })
    }
    /// Original Episode/task/execution/time/version/digest assertions.
    #[must_use]
    pub const fn source(self) -> MemorySourceReference {
        self.source
    }
    /// Original physical child execution, independent from any archive identity.
    #[must_use]
    pub const fn execution(self) -> crate::ExecutionId {
        self.execution
    }
    /// Original sealed child settlement time, separately from source recording and adoption.
    #[must_use]
    pub const fn settled_at(self) -> Timestamp {
        self.settled_at
    }
    /// Original task-journal adoption time; receiving old evidence never refreshes it.
    #[must_use]
    pub const fn adopted_at(self) -> Timestamp {
        self.adopted_at
    }
    /// Original physical child classification.
    #[must_use]
    pub const fn outcome(self) -> ContextReceiptOutcome {
        self.outcome
    }
}
/// Historical applicability; even eligible history is never current observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMemoryUse {
    /// Current repository/retention/source checks allow historical reference use.
    Historical,
    /// Trusted comparison contradicts this history with the named current observation.
    Contradicted(WorldEntityId),
}
/// Why a historical body is withheld from the current context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMemoryExclusion {
    /// Latest repository no longer contains this revision or contains different bytes.
    WithdrawnOrChanged,
    /// Current body/skill conditions differ.
    ConditionsChanged,
    /// Trusted retention anchor reached expiry.
    Expired,
    /// Trusted retention clock is absent, backward or incomparable.
    ClockUncertain,
    /// Current independently captured original source is absent.
    SourceMissing,
    /// Current independently captured original source is inconsistent.
    SourceCorrupt,
    /// Current original source has not been checked.
    SourceUnchecked,
}
/// Up to eight historical slots; excluded/deleted bodies cannot be represented there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMemoryEntry {
    /// Unchanged eligible historical body with explicit applicability.
    Historical {
        /// Original record, not a current sensor observation.
        record: Box<MemoryRecord>,
        /// Explicit historical/contradicted use.
        usage: ContextMemoryUse,
    },
    /// Original identity only; no rejected historical body or source payload is copied.
    Excluded {
        /// Original immutable memory ID.
        id: MemoryId,
        /// Original read revision.
        revision: MemoryRevision,
        /// Typed exclusion.
        reason: ContextMemoryExclusion,
    },
}
impl ContextMemoryEntry {
    /// Original immutable record ID, whether or not its body was retained.
    #[must_use]
    pub fn id(&self) -> MemoryId {
        match self {
            Self::Historical { record, .. } => record.id(),
            Self::Excluded { id, .. } => *id,
        }
    }
}
/// Explicit missing Memory data, independent of current observation availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMemoryUnavailable {
    /// Store load/validation failed.
    Storage,
    /// Original source capture failed.
    Source,
    /// Bounded queue or data capacity prevented completion.
    Capacity,
}
/// History health. Available never means that history is current physical state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMemoryHealth {
    /// No memory read was requested; not a healthy empty repository.
    NotRequested,
    /// Original read and current checks had no source/retention uncertainty.
    Available,
    /// Original or current checks withheld uncertain/invalid history.
    Degraded,
    /// No current trusted warehouse/source view was available.
    Unavailable(ContextMemoryUnavailable),
}
/// Original charged query ordinals, never new owner authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextMemoryCharge {
    memory: u16,
    total: u16,
}
impl ContextMemoryCharge {
    /// Validates original subset/total relationships; packet compares live cumulative counts.
    /// # Errors
    /// Rejects zero, reversed or excessive query ordinals.
    pub fn new(memory: u16, total: u16) -> Result<Self, ContextContractError> {
        if memory == 0
            || memory > crate::MAX_MEMORY_QUERIES_PER_TASK
            || total < memory
            || total > 128
        {
            return Err(ContextContractError::Binding);
        }
        Ok(Self { memory, total })
    }
    /// Original memory subset ordinal.
    #[must_use]
    pub const fn memory(self) -> u16 {
        self.memory
    }
    /// Original shared total query ordinal.
    #[must_use]
    pub const fn total(self) -> u16 {
        self.total
    }
}
/// Current context's bounded historical slice, referring to an original query record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMemory {
    health: ContextMemoryHealth,
    charge: Option<ContextMemoryCharge>,
    query: Option<MemoryQuery>,
    reference: Option<ContextRecordReference>,
    queried_at: Option<Timestamp>,
    loaded_generation: Option<MemoryRevision>,
    checked_generation: Option<MemoryRevision>,
    entries: Box<[ContextMemoryEntry]>,
    omitted: usize,
    exclusions: MemoryExclusions,
}
/// Unvalidated construction data. A value alone is neither source proof nor a query receipt.
#[derive(Debug, Clone, Copy)]
pub struct ContextMemoryData<'a> {
    /// Original paid query, never charged again by copying history.
    pub charge: ContextMemoryCharge,
    /// Original complete query parameters and task binding.
    pub query: &'a MemoryQuery,
    /// Original query-record integrity assertion, separately checked by composition.
    pub reference: ContextRecordReference,
    /// Original query completion time; never renewed by assembly.
    pub queried_at: Timestamp,
    /// Original queried generation.
    pub loaded_generation: MemoryRevision,
    /// Latest independently loaded repository generation used for rechecking.
    pub checked_generation: MemoryRevision,
    /// At most eight immutable historical/excluded slots, sorted by ID.
    pub entries: &'a [ContextMemoryEntry],
    /// Original query result-capacity omissions.
    pub omitted: usize,
    /// Original query first-exclusion counters.
    pub exclusions: MemoryExclusions,
}
impl ContextMemory {
    /// Constructs explicit absence, without fabricating a healthy empty query.
    #[must_use]
    pub fn unavailable(reason: ContextMemoryUnavailable) -> Self {
        Self::absent(ContextMemoryHealth::Unavailable(reason))
    }
    /// Preserves a real unavailable query's causal reference, without a fake generation.
    /// Packet construction separately checks original task/time/scope.
    #[must_use]
    pub fn unavailable_from_query(
        reason: ContextMemoryUnavailable,
        query: &MemoryQuery,
        reference: ContextRecordReference,
        queried_at: Timestamp,
        charge: ContextMemoryCharge,
    ) -> Self {
        let mut value = Self::unavailable(reason);
        value.query = Some(query.clone());
        value.reference = Some(reference);
        value.queried_at = Some(queried_at);
        value.charge = Some(charge);
        value
    }
    /// Constructs explicit no-read state.
    #[must_use]
    pub fn not_requested() -> Self {
        Self::absent(ContextMemoryHealth::NotRequested)
    }
    fn absent(health: ContextMemoryHealth) -> Self {
        Self {
            health,
            charge: None,
            query: None,
            reference: None,
            queried_at: None,
            loaded_generation: None,
            checked_generation: None,
            entries: Box::new([]),
            omitted: 0,
            exclusions: MemoryExclusions::default(),
        }
    }
    /// Builds a bounded history assertion; current source truth belongs to trusted composition.
    /// # Errors
    /// Rejects excessive/unordered/foreign history and impossible generations/counts.
    pub fn new(data: ContextMemoryData<'_>) -> Result<Self, ContextContractError> {
        if data.checked_generation < data.loaded_generation {
            return Err(ContextContractError::Binding);
        }
        if data.entries.len() > crate::MAX_MEMORY_HITS {
            return Err(ContextContractError::Capacity);
        }
        let c = data.exclusions;
        let counts = [
            c.task_scope,
            c.conditions,
            c.expired,
            c.clock_uncertain,
            c.source_missing,
            c.source_corrupt,
            c.source_unchecked,
            c.keywords,
        ];
        let scanned = counts
            .into_iter()
            .try_fold(data.entries.len(), usize::checked_add)
            .and_then(|n| n.checked_add(data.omitted))
            .ok_or(ContextContractError::Capacity)?;
        if scanned > crate::MAX_MEMORY_RECORDS
            || (data.omitted > 0 && data.entries.len() != crate::MAX_MEMORY_HITS)
        {
            return Err(ContextContractError::Capacity);
        }
        let mut prior = None;
        for entry in data.entries {
            if prior.is_some_and(|id| id >= entry.id()) {
                return Err(ContextContractError::Binding);
            }
            if let ContextMemoryEntry::Historical { record, .. } = entry {
                if record.scope() != data.query.scope()
                    || matches!(record.kind(),crate::MemoryKind::Task(t) if t != data.query.task())
                {
                    return Err(ContextContractError::Binding);
                }
            }
            prior = Some(entry.id());
        }
        let degraded = c.clock_uncertain > 0
            || c.source_missing > 0
            || c.source_corrupt > 0
            || c.source_unchecked > 0
            || data.entries.iter().any(|e| {
                !matches!(
                    e,
                    ContextMemoryEntry::Historical {
                        usage: ContextMemoryUse::Historical,
                        ..
                    }
                )
            });
        Ok(Self {
            charge: Some(data.charge),
            health: if degraded {
                ContextMemoryHealth::Degraded
            } else {
                ContextMemoryHealth::Available
            },
            query: Some(data.query.clone()),
            reference: Some(data.reference),
            queried_at: Some(data.queried_at),
            loaded_generation: Some(data.loaded_generation),
            checked_generation: Some(data.checked_generation),
            entries: data.entries.into(),
            omitted: data.omitted,
            exclusions: data.exclusions,
        })
    }
    /// Explicit health, never observation freshness.
    #[must_use]
    pub const fn health(&self) -> ContextMemoryHealth {
        self.health
    }
    /// Original paid query, if an actual query result was supplied.
    #[must_use]
    pub const fn charge(&self) -> Option<ContextMemoryCharge> {
        self.charge
    }
    /// Original query parameters, if a read was actually supplied.
    #[must_use]
    pub const fn query(&self) -> Option<&MemoryQuery> {
        self.query.as_ref()
    }
    /// Original query-record causal reference.
    #[must_use]
    pub const fn reference(&self) -> Option<ContextRecordReference> {
        self.reference
    }
    /// Original query completion time.
    #[must_use]
    pub const fn queried_at(&self) -> Option<Timestamp> {
        self.queried_at
    }
    /// Original queried generation.
    #[must_use]
    pub const fn loaded_generation(&self) -> Option<MemoryRevision> {
        self.loaded_generation
    }
    /// Current independently loaded generation.
    #[must_use]
    pub const fn checked_generation(&self) -> Option<MemoryRevision> {
        self.checked_generation
    }
    /// At most eight slots; rejected bodies are absent.
    #[must_use]
    pub fn entries(&self) -> &[ContextMemoryEntry] {
        &self.entries
    }
    /// Original result-capacity omissions.
    #[must_use]
    pub const fn omitted_count(&self) -> usize {
        self.omitted
    }
    /// Original query filtering counters.
    #[must_use]
    pub const fn exclusions(&self) -> MemoryExclusions {
        self.exclusions
    }
}

/// Bounded independently captured receipt fact view; never performs IO or model work.
/// A checksum/record shape alone must not return Verified.
pub trait ContextReceiptSource {
    /// Checks original scope/task/child/physical fact agreement against commissioned sources.
    /// Implementations must be bounded, nonblocking and use already captured immutable data.
    fn inspect(&self, reference: &ContextReceiptReference) -> crate::MemorySourceStatus;
}
