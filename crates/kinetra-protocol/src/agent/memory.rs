//! Explicitly versioned historical reads. These values authenticate nothing.
#[path = "../memory_query_codec.rs"]
mod codec;
pub use codec::{
    decode_agent_memory_query, decode_agent_memory_rejected, decode_agent_memory_response,
    encode_agent_memory_query, encode_agent_memory_rejected, encode_agent_memory_response,
};
use kinetra_core::{
    CorrelationId, MAX_MEMORY_HITS, MAX_MEMORY_RECORDS, MemoryConditions, MemoryContractError,
    MemoryExclusions, MemoryKind, MemoryRetentionStatus, MemoryScope, MemorySearchTerms,
    MemorySnapshot, TaskDeclaration, Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Independent read-body version. Does not change `MemoryArchive` v1 or old records.
pub const AGENT_MEMORY_QUERY_VERSION: u32 = 1;
/// Maximum encoded standalone query/result/rejection body, before decoding.
pub const MAX_AGENT_MEMORY_QUERY_BYTES: usize = 64 * 1024;
/// Original live task's memory subset ceiling; total task queries also apply.
pub const MAX_AGENT_MEMORY_READS: u16 = kinetra_core::MAX_MEMORY_QUERIES_PER_TASK;

/// Finite caller data; principal/robot/conditions are not caller-selected query fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMemoryQueryRequest {
    query_id: CorrelationId,
    declaration: TaskDeclaration,
    requested_at: Timestamp,
    terms: MemorySearchTerms,
}
impl AgentMemoryQueryRequest {
    /// Preserves full original task and finite keywords; conveys no authentication or admission.
    /// # Errors
    /// Refuses reserved IDs, excessive/control text and invalid original request clocks/windows.
    pub fn new(
        query_id: CorrelationId,
        declaration: TaskDeclaration,
        requested_at: Timestamp,
        terms: &str,
    ) -> Result<Self, AgentMemoryWireError> {
        if query_id.as_u128() == 0
            || declaration
                .identity()
                .require_live_at(requested_at)
                .is_err()
        {
            return Err(AgentMemoryWireError::Binding);
        }
        Ok(Self {
            query_id,
            declaration,
            requested_at,
            terms: MemorySearchTerms::new(terms)?,
        })
    }
    /// Original causal query ID; trusted receiver must prevent reuse within its session.
    #[must_use]
    pub const fn query_id(&self) -> CorrelationId {
        self.query_id
    }
    /// Whole original task; receivers compare their authenticated original declaration.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        &self.declaration
    }
    /// Original task-domain request time, never refreshed when reopening.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.requested_at
    }
    /// Finite literal keywords, never a file path or instructions to execute.
    #[must_use]
    pub fn terms(&self) -> &str {
        self.terms.as_str()
    }
}
/// Read health supplied by trusted composition; not current-state freshness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMemoryReadHealth {
    /// Eligible filtering complete; zero keyword hits is a real empty result.
    Available,
    /// At least one source/retention uncertainty excluded history.
    Degraded,
    /// Loading could not obtain a valid store.
    StorageUnavailable,
    /// Original source capture could not complete.
    SourceUnavailable,
    /// Bounded data/IO queue prevented loading.
    CapacityUnavailable,
}
impl AgentMemoryReadHealth {
    fn unavailable(self) -> bool {
        matches!(
            self,
            Self::StorageUnavailable | Self::SourceUnavailable | Self::CapacityUnavailable
        )
    }
}
/// Unvalidated trusted projection input; construction alone proves no result.
#[derive(Debug)]
pub struct AgentMemoryReadCompletion {
    /// Original memory subset ordinal, including unavailable attempts.
    pub ordinal: u16,
    /// Original shared `StateQuery` ordinal; must cover this subset charge.
    pub query_ordinal: u16,
    /// Original task-domain completion time.
    pub completed_at: Timestamp,
    /// Measured original local wall wait, without translating an Instant into source time.
    pub wall_elapsed: Duration,
    /// Independently commissioned body/skill applicability.
    pub conditions: Option<MemoryConditions>,
    /// Independent trusted retention time, never a refreshed observation.
    pub retention_now: Option<Timestamp>,
    /// Explicit read health, not physical success.
    pub health: AgentMemoryReadHealth,
    /// Historical hit snapshot only: at most eight records, no tombstones; none when unavailable.
    pub hits: Option<MemorySnapshot>,
    /// Matching records omitted solely for result capacity.
    pub omitted: usize,
    /// First-rejection filtering counters, collectively bounded by the original scan.
    pub exclusions: MemoryExclusions,
}
/// Validated historical read receipt; not a restored owner, source proof or execution permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMemoryQueryResponse {
    request: AgentMemoryQueryRequest,
    scope: MemoryScope,
    completion: Completion,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Completion {
    ordinal: u16,
    query_ordinal: u16,
    completed_at: Timestamp,
    wall_elapsed: Duration,
    conditions: Option<MemoryConditions>,
    retention_now: Option<Timestamp>,
    health: AgentMemoryReadHealth,
    hits: Option<MemorySnapshot>,
    omitted: usize,
    exclusions: MemoryExclusions,
}
impl AgentMemoryQueryResponse {
    /// Validates original task/time/budget/scope and finite historical eligibility.
    /// Decoding never checks actual source bytes or authenticates these assertions.
    /// # Errors
    /// Refuses deadline extension, inconsistent health/counts, foreign/ineligible hits,
    /// excessive records, tombstones or fabricated unavailable snapshots.
    pub fn new(
        request: AgentMemoryQueryRequest,
        scope: MemoryScope,
        value: AgentMemoryReadCompletion,
    ) -> Result<Self, AgentMemoryWireError> {
        let identity = request.declaration.identity();
        let elapsed = value
            .completed_at
            .checked_duration_since(request.requested_at)
            .map_err(|_| AgentMemoryWireError::Binding)?;
        let remaining = identity
            .deadline()
            .checked_duration_since(request.requested_at)
            .map_err(|_| AgentMemoryWireError::Binding)?
            .min(Duration::from_millis(100));
        if scope.principal() != identity.principal()
            || value.ordinal == 0
            || value.ordinal > MAX_AGENT_MEMORY_READS
            || value.query_ordinal < value.ordinal
            || value.query_ordinal > request.declaration.limits().queries()
            || elapsed >= remaining
            || value.wall_elapsed >= remaining
            || identity.require_live_at(value.completed_at).is_err()
        {
            return Err(AgentMemoryWireError::Binding);
        }
        let counts = value.exclusions;
        let filtered = [
            counts.task_scope,
            counts.conditions,
            counts.expired,
            counts.clock_uncertain,
            counts.source_missing,
            counts.source_corrupt,
            counts.source_unchecked,
            counts.keywords,
        ];
        let degraded = counts.clock_uncertain > 0
            || counts.source_missing > 0
            || counts.source_corrupt > 0
            || counts.source_unchecked > 0;
        let count = value.hits.as_ref().map_or(0, |s| s.records().len());
        let scanned = filtered
            .iter()
            .try_fold(count, |n, c| n.checked_add(*c))
            .and_then(|n| n.checked_add(value.omitted))
            .ok_or(AgentMemoryWireError::Capacity)?;
        if count > MAX_MEMORY_HITS
            || scanned > MAX_MEMORY_RECORDS
            || (value.omitted > 0 && count != MAX_MEMORY_HITS)
        {
            return Err(AgentMemoryWireError::Capacity);
        }
        if value.health.unavailable() {
            if value.hits.is_some() || value.retention_now.is_some() || scanned != 0 {
                return Err(AgentMemoryWireError::Invalid);
            }
        } else {
            if degraded != (value.health == AgentMemoryReadHealth::Degraded) {
                return Err(AgentMemoryWireError::Invalid);
            }
            let snapshot = value.hits.as_ref().ok_or(AgentMemoryWireError::Invalid)?;
            if snapshot.scope() != scope || !snapshot.tombstones().is_empty() {
                return Err(AgentMemoryWireError::Binding);
            }
            let mut prior = None;
            for record in snapshot.records() {
                if prior.is_some_and(|id| id >= record.id())
                    || matches!(record.kind(), MemoryKind::Task(task) if task != identity)
                    || (record.conditions().is_some() && record.conditions() != value.conditions)
                    || record.retention().status(value.retention_now)
                        != MemoryRetentionStatus::Retained
                    || (!request.terms().is_empty()
                        && !record.body().contains(request.terms())
                        && !record
                            .tags()
                            .iter()
                            .any(|tag| tag.contains(request.terms())))
                {
                    return Err(AgentMemoryWireError::Binding);
                }
                prior = Some(record.id());
            }
        }
        Ok(Self {
            request,
            scope,
            completion: Completion {
                ordinal: value.ordinal,
                query_ordinal: value.query_ordinal,
                completed_at: value.completed_at,
                wall_elapsed: value.wall_elapsed,
                conditions: value.conditions,
                retention_now: value.retention_now,
                health: value.health,
                hits: value.hits,
                omitted: value.omitted,
                exclusions: value.exclusions,
            },
        })
    }
    /// Original request, including causal ID, whole declaration and keywords.
    #[must_use]
    pub const fn request(&self) -> &AgentMemoryQueryRequest {
        &self.request
    }
    /// Operator-bound historical scope; not selected by caller keywords.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Original subset charge.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.completion.ordinal
    }
    /// Original shared total query charge.
    #[must_use]
    pub const fn query_ordinal(&self) -> u16 {
        self.completion.query_ordinal
    }
    /// Original completion time, without renewing history.
    #[must_use]
    pub const fn completed_at(&self) -> Timestamp {
        self.completion.completed_at
    }
    /// Original measured wall wait.
    #[must_use]
    pub const fn wall_elapsed(&self) -> Duration {
        self.completion.wall_elapsed
    }
    /// Independently selected body/skill version.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.completion.conditions
    }
    /// Retention check anchor used at original completion.
    #[must_use]
    pub const fn retention_now(&self) -> Option<Timestamp> {
        self.completion.retention_now
    }
    /// Explicit historical read health, not physical/task success.
    #[must_use]
    pub const fn health(&self) -> AgentMemoryReadHealth {
        self.completion.health
    }
    /// At most eight historical hits; unavailable has no snapshot or generation.
    #[must_use]
    pub const fn hits(&self) -> Option<&MemorySnapshot> {
        self.completion.hits.as_ref()
    }
    /// Capacity-only omissions.
    #[must_use]
    pub const fn omitted_count(&self) -> usize {
        self.completion.omitted
    }
    /// Exact first-rejection counters.
    #[must_use]
    pub const fn exclusions(&self) -> MemoryExclusions {
        self.completion.exclusions
    }
}
/// Deterministic trusted admission/completion rejection, never healthy-empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMemoryRejectionCode {
    /// Request/session/original owner association differs, or causal ID was already used.
    Binding,
    /// Original/substep deadline expired or clock mismatched.
    Expired,
    /// Original task is closed to new reads/results.
    Closed,
    /// Original memory/general query budget is exhausted.
    Exhausted,
    /// Current commissioned body/skill changed.
    ConditionsChanged,
    /// Bounded encoded/query data cannot fit.
    Capacity,
    /// An otherwise unsupported/invalid query cannot be processed.
    Invalid,
}
/// Rejected original request, optionally retaining its already-burned charge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMemoryQueryRejected {
    request: AgentMemoryQueryRequest,
    at: Timestamp,
    code: AgentMemoryRejectionCode,
    charge: Option<(u16, u16)>,
    wall_elapsed: Option<Duration>,
}
impl AgentMemoryQueryRejected {
    /// Preserves query cause and original clock, even after original expiry.
    /// Charges are historical claims, never restored budget authority.
    /// # Errors
    /// Rejects foreign/backward time or impossible charged ordinals.
    pub fn new(
        request: AgentMemoryQueryRequest,
        at: Timestamp,
        code: AgentMemoryRejectionCode,
        charge: Option<(u16, u16)>,
    ) -> Result<Self, AgentMemoryWireError> {
        if at.checked_duration_since(request.requested_at).is_err()
            || charge.is_some_and(|(m, q)| {
                m == 0
                    || m > MAX_AGENT_MEMORY_READS
                    || q < m
                    || q > request.declaration.limits().queries()
            })
        {
            return Err(AgentMemoryWireError::Binding);
        }
        Ok(Self {
            request,
            at,
            code,
            charge,
            wall_elapsed: None,
        })
    }
    /// Adds an original locally measured wait to an already-admitted refusal.
    /// # Errors
    /// Rejects a wall-wait claim when no original query charge was recorded.
    pub fn with_wall_elapsed(mut self, elapsed: Duration) -> Result<Self, AgentMemoryWireError> {
        if self.charge.is_none() {
            return Err(AgentMemoryWireError::Invalid);
        }
        self.wall_elapsed = Some(elapsed);
        Ok(self)
    }
    /// Returns original measured wall wait, or explicit absence without translating clocks.
    #[must_use]
    pub const fn wall_elapsed(&self) -> Option<Duration> {
        self.wall_elapsed
    }
    /// Original causal request; nothing is retimestamped or resumed.
    #[must_use]
    pub const fn request(&self) -> &AgentMemoryQueryRequest {
        &self.request
    }
    /// Trusted rejection time in the original task clock; may be beyond expiry.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }
    /// Explicit reason, independent of physical success.
    #[must_use]
    pub const fn code(&self) -> AgentMemoryRejectionCode {
        self.code
    }
    /// Burned subset/shared ordinals if already admitted; no refund is implied.
    #[must_use]
    pub const fn charge(&self) -> Option<(u16, u16)> {
        self.charge
    }
}
/// Closed versioned codec/domain failure; never empty-store or physical success.
#[derive(Debug)]
pub enum AgentMemoryWireError {
    /// Encoded/data capacity exceeded.
    Capacity,
    /// Causal identity, scope, clocks, budget or historical eligibility differs.
    Binding,
    /// Unsupported independent query version.
    Version,
    /// Unknown enum/shape or inconsistent read metadata.
    Invalid,
    /// Unknown/duplicate fields or noncanonical encoding.
    Noncanonical,
    /// Finite memory contract rejected data.
    Contract(MemoryContractError),
    /// Original declaration wire contract rejected data.
    Task(super::AgentTaskError),
    /// Timestamp/identifier conversion failed.
    Protocol(super::AgentProtocolError),
    /// Nested historical snapshot codec rejected data.
    Archive(crate::MemoryArchiveError),
    /// Protobuf body decode failed.
    Decode(prost::DecodeError),
}
impl From<MemoryContractError> for AgentMemoryWireError {
    fn from(e: MemoryContractError) -> Self {
        Self::Contract(e)
    }
}
impl fmt::Display for AgentMemoryWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory read wire rejected: {self:?}")
    }
}
impl Error for AgentMemoryWireError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Task(e) => Some(e),
            Self::Protocol(e) => Some(e),
            Self::Archive(e) => Some(e),
            Self::Decode(e) => Some(e),
            _ => None,
        }
    }
}
