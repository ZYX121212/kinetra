//! Bounded historical data contracts. No device, authority, storage or backend.
#[path = "memory_knowledge.rs"]
mod knowledge;
#[path = "memory_snapshot.rs"]
mod snapshot;
use crate::{
    ClockKind, EpisodeId, ExecutionId, PrincipalId, SkillRevision, StateVersion, TaskIdentity,
    Timestamp,
};
pub use knowledge::{
    KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic, MAX_KNOWLEDGE_REVISIONS,
    MAX_KNOWLEDGE_TEXT_BYTES,
};
pub use snapshot::{MemorySnapshot, MemoryTombstone};
use std::{error::Error, fmt};

/// Maximum records in one user/robot repository.
pub const MAX_MEMORY_RECORDS: usize = 256;
/// Maximum UTF-8 bytes in a record body.
pub const MAX_MEMORY_BODY_BYTES: usize = 2_048;
/// Maximum source references per record.
pub const MAX_MEMORY_SOURCES: usize = 8;
/// Maximum tags per record.
pub const MAX_MEMORY_TAGS: usize = 8;
/// Maximum query UTF-8 bytes.
pub const MAX_MEMORY_QUERY_BYTES: usize = 256;
/// Maximum returned records; additional matches are explicitly counted.
pub const MAX_MEMORY_HITS: usize = 8;

macro_rules! identifier {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u128);
        impl $name {
            /// Creates a nonzero identity.
            /// # Errors
            /// Rejects the reserved zero identity.
            pub fn new(value: u128) -> Result<Self, MemoryContractError> {
                if value == 0 {
                    return Err(MemoryContractError::InvalidIdentity);
                }
                Ok(Self(value))
            }
            /// Returns the stable numeric identity, never a handle.
            #[must_use]
            pub const fn get(self) -> u128 {
                self.0
            }
        }
    };
}
identifier!(
    RobotId,
    "Stable logical robot scope selected by a trusted entry point, never a device handle."
);
identifier!(
    MemoryId,
    "Immutable record identity within its user/robot repository."
);

/// Optimistic concurrency version; corrections and deletions advance it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryRevision(u64);
impl MemoryRevision {
    /// Initial version of a newly inserted record.
    pub const FIRST: Self = Self(1);
    /// Validates a persisted nonzero version.
    /// # Errors
    /// Rejects zero.
    pub fn new(value: u64) -> Result<Self, MemoryContractError> {
        if value == 0 {
            return Err(MemoryContractError::InvalidIdentity);
        }
        Ok(Self(value))
    }
    /// Returns the original revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
    /// Advances without wraparound.
    /// # Errors
    /// Rejects exhausted revisions.
    pub fn next(self) -> Result<Self, MemoryContractError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(MemoryContractError::RevisionExhausted)
    }
}

/// User and logical robot isolation, bound outside the model tool interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryScope {
    principal: PrincipalId,
    robot: RobotId,
}
impl MemoryScope {
    /// Binds a nonzero user to a validated logical robot.
    /// # Errors
    /// Rejects the reserved principal.
    pub fn new(principal: PrincipalId, robot: RobotId) -> Result<Self, MemoryContractError> {
        if principal.as_u128() == 0 {
            return Err(MemoryContractError::InvalidIdentity);
        }
        Ok(Self { principal, robot })
    }
    /// Returns the trusted user binding.
    #[must_use]
    pub const fn principal(self) -> PrincipalId {
        self.principal
    }
    /// Returns the logical robot, never an actuator identity.
    #[must_use]
    pub const fn robot(self) -> RobotId {
        self.robot
    }
}

/// Three independent categories; task history never implicitly crosses tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryKind {
    /// Full original task/session/principal/window binding.
    Task(TaskIdentity),
    /// Explicitly shared historical preferences or scene knowledge.
    Knowledge,
    /// Explicitly shared source-linked historical physical outcomes.
    Experience,
}

/// Independently recorded source kind. A digest asserts integrity, not authenticity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemorySourceKind {
    /// Original task facts, preferences or an explicit user correction.
    Task,
    /// Physical outcome with original causal identities.
    Episode {
        /// Original episode.
        episode: EpisodeId,
        /// Original execution.
        execution: ExecutionId,
    },
}

/// Bounded source identity and original clock/version, without a filesystem path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemorySourceReference {
    scope: MemoryScope,
    task: TaskIdentity,
    kind: MemorySourceKind,
    digest: [u8; 32],
    version: StateVersion,
    recorded_at: Timestamp,
}
impl MemorySourceReference {
    /// Retains original source assertions; the trusted adapter must inspect bytes.
    /// # Errors
    /// Rejects zero identities/digest/version, foreign users/clocks and sources
    /// preceding task declaration. Terminal evidence may follow task expiry;
    /// its original timestamp/deadline are retained without renewing authority.
    pub fn new(
        scope: MemoryScope,
        task: TaskIdentity,
        kind: MemorySourceKind,
        digest: [u8; 32],
        version: StateVersion,
        recorded_at: Timestamp,
    ) -> Result<Self, MemoryContractError> {
        if scope.principal() != task.principal()
            || digest == [0; 32]
            || version.get() == 0
            || recorded_at
                .checked_duration_since(task.declared_at())
                .is_err()
        {
            return Err(MemoryContractError::InvalidSource);
        }
        if let MemorySourceKind::Episode { episode, execution } = kind {
            if episode.as_u128() == 0 || execution.as_u128() == 0 {
                return Err(MemoryContractError::InvalidSource);
            }
        }
        Ok(Self {
            scope,
            task,
            kind,
            digest,
            version,
            recorded_at,
        })
    }
    /// Returns original user/robot provenance; adapters must independently check it.
    #[must_use]
    pub const fn scope(self) -> MemoryScope {
        self.scope
    }
    /// Returns the unchanged original task binding.
    #[must_use]
    pub const fn task(self) -> TaskIdentity {
        self.task
    }
    /// Returns the source's original causal identities.
    #[must_use]
    pub const fn kind(self) -> MemorySourceKind {
        self.kind
    }
    /// Returns the asserted original byte digest.
    #[must_use]
    pub const fn digest(self) -> [u8; 32] {
        self.digest
    }
    /// Returns the original source version.
    #[must_use]
    pub const fn version(self) -> StateVersion {
        self.version
    }
    /// Returns the original timestamp; retrieval cannot renew it.
    #[must_use]
    pub const fn recorded_at(self) -> Timestamp {
        self.recorded_at
    }
}

/// Explicit evidence assertion; querying also checks independent source status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryEvidence {
    /// Model inference, never a confirmed physical fact.
    UnverifiedSummary,
    /// Historical nonphysical fact from a trusted task recording.
    RecordedFact,
    /// Historical verified physical success, not current applicability.
    VerifiedSuccess,
    /// Historical verified physical failure, never promoted to success.
    VerifiedFailure,
    /// Cancellation is distinct from task completion.
    Cancelled,
    /// Incomplete outcome evidence.
    UnknownRecording,
}

/// Body and skill applicability; matching does not replace current safety checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryConditions {
    body: StateVersion,
    skill: SkillRevision,
}
impl MemoryConditions {
    /// Retains validated body/skill versions.
    /// # Errors
    /// Rejects the reserved body version.
    pub fn new(body: StateVersion, skill: SkillRevision) -> Result<Self, MemoryContractError> {
        if body.get() == 0 {
            return Err(MemoryContractError::InvalidIdentity);
        }
        Ok(Self { body, skill })
    }
    /// Returns the applicable original body version.
    #[must_use]
    pub const fn body(self) -> StateVersion {
        self.body
    }
    /// Returns the applicable original skill revision.
    #[must_use]
    pub const fn skill(self) -> SkillRevision {
        self.skill
    }
}

/// Civil-clock retention anchor; original observation times are separate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRetention {
    anchor: Timestamp,
    expires: Timestamp,
}
impl MemoryRetention {
    /// Binds a positive finite retention window in one explicitly trusted clock.
    /// # Errors
    /// Rejects non-realtime, incomparable or nonpositive windows.
    pub fn new(anchor: Timestamp, expires: Timestamp) -> Result<Self, MemoryContractError> {
        if anchor.domain().kind() != ClockKind::Realtime
            || expires.checked_duration_since(anchor).is_err()
            || anchor == expires
        {
            return Err(MemoryContractError::InvalidRetention);
        }
        Ok(Self { anchor, expires })
    }
    /// Returns the original retention anchor.
    #[must_use]
    pub const fn anchor(self) -> Timestamp {
        self.anchor
    }
    /// Returns the exclusive expiration instant.
    #[must_use]
    pub const fn expires(self) -> Timestamp {
        self.expires
    }
    /// Checks retention only, never observation freshness.
    #[must_use]
    pub fn status(self, now: Option<Timestamp>) -> MemoryRetentionStatus {
        let Some(now) = now else {
            return MemoryRetentionStatus::ClockUncertain;
        };
        if now.checked_duration_since(self.anchor).is_err() {
            return MemoryRetentionStatus::ClockUncertain;
        }
        if now.as_nanos() >= self.expires.as_nanos() {
            MemoryRetentionStatus::Expired
        } else {
            MemoryRetentionStatus::Retained
        }
    }
}
/// Historical record retention result, explicitly distinct from live state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryRetentionStatus {
    /// Within the trusted retention window; still historical.
    Retained,
    /// At or beyond the exclusive deadline.
    Expired,
    /// Missing, foreign-epoch or backwards clock.
    ClockUncertain,
}

/// Closed immutable historical data. Fields contain neither permissions nor handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRecord {
    id: MemoryId,
    revision: MemoryRevision,
    scope: MemoryScope,
    kind: MemoryKind,
    created_at: Timestamp,
    retention: MemoryRetention,
    evidence: MemoryEvidence,
    conditions: Option<MemoryConditions>,
    body: Box<str>,
    tags: Box<[Box<str>]>,
    sources: Box<[MemorySourceReference]>,
}
impl MemoryRecord {
    /// Constructs a bounded historical record without granting trust or authority.
    /// # Errors
    /// Rejects excessive payloads, foreign sources/task scope or physical claims
    /// without an Episode source. Source bytes require independent verification.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: MemoryId,
        revision: MemoryRevision,
        scope: MemoryScope,
        kind: MemoryKind,
        created_at: Timestamp,
        retention: MemoryRetention,
        evidence: MemoryEvidence,
        conditions: Option<MemoryConditions>,
        body: &str,
        tags: &[&str],
        sources: &[MemorySourceReference],
    ) -> Result<Self, MemoryContractError> {
        if body.is_empty()
            || body.len() > MAX_MEMORY_BODY_BYTES
            || body.chars().any(|c| c.is_control() && c != '\n')
            || tags.len() > MAX_MEMORY_TAGS
            || tags
                .iter()
                .any(|s| s.is_empty() || s.len() > 64 || s.chars().any(char::is_control))
            || sources.is_empty()
            || sources.len() > MAX_MEMORY_SOURCES
        {
            return Err(MemoryContractError::Capacity);
        }
        if sources.iter().any(|s| s.scope() != scope) {
            return Err(MemoryContractError::ScopeMismatch);
        }
        if let MemoryKind::Task(task) = kind {
            if task.principal() != scope.principal()
                || task.require_live_at(created_at).is_err()
                || sources.iter().any(|s| s.task() != task)
            {
                return Err(MemoryContractError::ScopeMismatch);
            }
        }
        let physical = matches!(
            evidence,
            MemoryEvidence::VerifiedSuccess
                | MemoryEvidence::VerifiedFailure
                | MemoryEvidence::Cancelled
        );
        if physical
            && (kind != MemoryKind::Experience
                || conditions.is_none()
                || !sources
                    .iter()
                    .any(|s| matches!(s.kind(), MemorySourceKind::Episode { .. })))
        {
            return Err(MemoryContractError::InvalidEvidence);
        }
        Ok(Self {
            id,
            revision,
            scope,
            kind,
            created_at,
            retention,
            evidence,
            conditions,
            body: body.into(),
            tags: tags.iter().map(|s| Box::<str>::from(*s)).collect(),
            sources: sources.into(),
        })
    }
    /// Returns immutable record identity.
    #[must_use]
    pub const fn id(&self) -> MemoryId {
        self.id
    }
    /// Returns optimistic concurrency revision.
    #[must_use]
    pub const fn revision(&self) -> MemoryRevision {
        self.revision
    }
    /// Returns trusted repository scope.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns category and any original task binding.
    #[must_use]
    pub const fn kind(&self) -> MemoryKind {
        self.kind
    }
    /// Returns unchanged original creation time.
    #[must_use]
    pub const fn created_at(&self) -> Timestamp {
        self.created_at
    }
    /// Returns original finite retention.
    #[must_use]
    pub const fn retention(&self) -> MemoryRetention {
        self.retention
    }
    /// Returns the evidence assertion, not verification of bytes.
    #[must_use]
    pub const fn evidence(&self) -> MemoryEvidence {
        self.evidence
    }
    /// Returns version applicability, not current authority.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.conditions
    }
    /// Borrows bounded historical text.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
    /// Borrows bounded tags.
    #[must_use]
    pub fn tags(&self) -> &[Box<str>] {
        &self.tags
    }
    /// Borrows independent original source assertions.
    #[must_use]
    pub fn sources(&self) -> &[MemorySourceReference] {
        &self.sources
    }
}

/// Independent source check; none of these statuses authenticate provenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemorySourceStatus {
    /// Matching original bytes, causal IDs, time/version and applicable replay.
    Verified,
    /// Missing source bytes.
    Missing,
    /// Digest, identity, version or replay mismatch.
    Corrupt,
    /// Source has not been independently checked.
    Unchecked,
}
/// Non-control source adapter. Implementations must use already bounded snapshots;
/// this interface is never called from a device control loop.
pub trait MemorySource {
    /// Checks the original user/robot, causal IDs, version, time and bytes,
    /// and validates the record's projected facts, conditions and expected outcome
    /// against the source, without renewing it.
    /// A matching digest alone must not verify fabricated text, conditions or an
    /// incorrect success/failure projection. Unverified summaries stay labelled.
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus;

    /// Returns an unchanged historical World selection from independently replayed source facts.
    /// Default absence means no structured comparison is available; never parse record prose.
    /// Implementations must verify this exact source/record association, preserve original
    /// metadata and perform bounded non-IO work when used during Context assembly. This is
    /// historical evidence, not a current observation, source authentication or authority.
    fn world_selection(
        &self,
        _source: &MemorySourceReference,
        _record: &MemoryRecord,
    ) -> Option<crate::WorldEntitySelection> {
        None
    }
}

/// Finite literal search data, independent of caller scope, paths or execution authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySearchTerms(Box<str>);
impl MemorySearchTerms {
    /// Validates at most 256 UTF-8 bytes; an empty query selects eligible history.
    /// # Errors
    /// Rejects excessive bytes and control characters, without truncating input.
    pub fn new(text: &str) -> Result<Self, MemoryContractError> {
        if text.len() > MAX_MEMORY_QUERY_BYTES || text.chars().any(char::is_control) {
            return Err(MemoryContractError::Capacity);
        }
        Ok(Self(text.into()))
    }
    /// Borrows the original literal keywords; never evaluates paths or instructions.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Bounded read request; trusted entry points supply the scope and current task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryQuery {
    scope: MemoryScope,
    task: TaskIdentity,
    text: MemorySearchTerms,
    conditions: Option<MemoryConditions>,
    retention_now: Option<Timestamp>,
}
impl MemoryQuery {
    /// Creates a finite query, keeping wall-clock retention distinct from task time.
    /// # Errors
    /// Rejects foreign principals, excessive text or control characters.
    /// Task liveness and authority are separately checked by the session facade.
    pub fn new(
        scope: MemoryScope,
        task: TaskIdentity,
        text: &str,
        conditions: Option<MemoryConditions>,
        retention_now: Option<Timestamp>,
    ) -> Result<Self, MemoryContractError> {
        if task.principal() != scope.principal() {
            return Err(MemoryContractError::ScopeMismatch);
        }
        let text = MemorySearchTerms::new(text)?;
        Ok(Self {
            scope,
            task,
            text,
            conditions,
            retention_now,
        })
    }
    /// Returns trusted user/robot scope.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns the independently bound current task.
    #[must_use]
    pub const fn task(&self) -> TaskIdentity {
        self.task
    }
    /// Borrows finite literal keywords; never a path or instruction.
    #[must_use]
    pub fn text(&self) -> &str {
        self.text.as_str()
    }
    /// Returns requested body/skill applicability.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.conditions
    }
    /// Returns explicitly trusted retention time, never a refreshed observation.
    #[must_use]
    pub const fn retention_now(&self) -> Option<Timestamp> {
        self.retention_now
    }
}

/// Contract rejection before allocating excessive payloads or admitting data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryContractError {
    /// Reserved identity/version.
    InvalidIdentity,
    /// Payload or result capacity exceeded.
    Capacity,
    /// User/robot/task mismatch.
    ScopeMismatch,
    /// Invalid original source assertion.
    InvalidSource,
    /// Physical evidence lacks physical source or body conditions.
    InvalidEvidence,
    /// Retention clock/window invalid.
    InvalidRetention,
    /// Revision cannot advance.
    RevisionExhausted,
}
impl fmt::Display for MemoryContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory contract rejected: {self:?}")
    }
}
impl Error for MemoryContractError {}

/// Explicit reasons historical records were excluded; no silent empty fallback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemoryExclusions {
    /// Original task/session differs; never shared as current task memory.
    pub task_scope: usize,
    /// Body/skill conditions do not match, or are unknown to the query.
    pub conditions: usize,
    /// Explicit retention expired.
    pub expired: usize,
    /// Retention clock was absent, incomparable or rolled backwards.
    pub clock_uncertain: usize,
    /// At least one source was absent.
    pub source_missing: usize,
    /// At least one source was corrupt or outcome projection mismatched.
    pub source_corrupt: usize,
    /// At least one source was not independently checked.
    pub source_unchecked: usize,
    /// Literal keywords did not match text or any tag.
    pub keywords: usize,
}

/// Memory reads consume at most this subset of each original live task's total queries.
pub const MAX_MEMORY_QUERIES_PER_TASK: u16 = 48;
