//! Learning decision data; constructors never authenticate sources or grant authority.
use super::{ContextId, ContextRecordReference, ContextTaskUsage, ContextTemporalStatus};
use crate::{
    DanceTaskDeclaration, DeviceId, FrameId, MotionObservation, SkillRevision, StateSnapshot,
    TaskBudgetContract, TaskIdentity, Timestamp,
};
use std::{error::Error, fmt};

/// Maximum complete source references in one learning decision, never silent truncation.
pub const MAX_LEARNING_CONTEXT_SOURCES: usize = 16;
/// Maximum declared byte extent of one independently retained source artifact.
pub const MAX_LEARNING_CONTEXT_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

/// Original owner's phase assertion; this enum is not a physical completion proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningContextPhase {
    /// Reference has not yet been retained.
    Reference,
    /// A reference is retained and a new candidate is required.
    Candidate,
    /// A current candidate requires an isolated trial.
    Trial,
    /// Owner reports a current passed trial; execution still requires fresh checks.
    Execute,
    /// Coordinator ended the task; this does not assert physical stationarity or completion.
    Stopped,
    /// Owner reports formal completion; independently verify original physical sources.
    Completed,
}
/// Meaning of a whole source artifact, not an instruction or a vendor handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningContextSourceKind {
    /// Immutable original task and commissioned execution configuration.
    TaskOrigin,
    /// Actually retained reference bytes and retrieval metadata.
    Reference,
    /// Original accepted candidate, not model text substituted at replay time.
    Candidate,
    /// Composite original passed-trial source, including its physical children.
    TrialPassed,
    /// Composite original failed-trial source; stopping cannot promote it to success.
    TrialFailed,
    /// Composite original successful formal execution source.
    FormalPassed,
    /// Composite original failed formal execution source.
    FormalFailed,
    /// Original trial cancellation, kept distinct from failure and success.
    TrialCancelled,
    /// Original formal cancellation, kept distinct from failure and success.
    FormalCancelled,
    /// Trial outcome could not be established; never silently a failed/successful stop.
    TrialUnknown,
    /// Formal outcome could not be established; independent intervention may be required.
    FormalUnknown,
    /// Complete original prepared Memory query reply, never delivery acknowledgement.
    MemoryReply,
}
/// Whole-byte source assertion. A composition layer must open, hash and semantically
/// validate the independently selected original source and all composite children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningContextSource {
    kind: LearningContextSourceKind,
    task: TaskIdentity,
    record: ContextRecordReference,
    recorded_at: Timestamp,
    bytes: u64,
    revision: Option<SkillRevision>,
}
impl LearningContextSource {
    /// Retains a bounded source assertion without opening files or trusting a producer.
    /// # Errors
    /// Rejects zero/excess extents, wrong clock/window and absent or unexpected revisions.
    pub fn new(
        kind: LearningContextSourceKind,
        task: TaskIdentity,
        record: ContextRecordReference,
        recorded_at: Timestamp,
        bytes: u64,
        revision: Option<SkillRevision>,
    ) -> Result<Self, LearningContextError> {
        let needs_revision = matches!(
            kind,
            LearningContextSourceKind::Candidate
                | LearningContextSourceKind::TrialPassed
                | LearningContextSourceKind::TrialFailed
                | LearningContextSourceKind::FormalPassed
                | LearningContextSourceKind::FormalFailed
                | LearningContextSourceKind::TrialCancelled
                | LearningContextSourceKind::FormalCancelled
                | LearningContextSourceKind::TrialUnknown
                | LearningContextSourceKind::FormalUnknown
        );
        if bytes == 0 || bytes > MAX_LEARNING_CONTEXT_SOURCE_BYTES {
            return Err(LearningContextError::Capacity);
        }
        if needs_revision != revision.is_some()
            || task.require_live_at(recorded_at).is_err()
            || (kind == LearningContextSourceKind::TaskOrigin && recorded_at != task.declared_at())
        {
            return Err(LearningContextError::Binding);
        }
        Ok(Self {
            kind,
            task,
            record,
            recorded_at,
            bytes,
            revision,
        })
    }
    /// Original semantic source kind.
    #[must_use]
    pub const fn kind(self) -> LearningContextSourceKind {
        self.kind
    }
    /// Full original task identity and exclusive window.
    #[must_use]
    pub const fn task(self) -> TaskIdentity {
        self.task
    }
    /// Whole original byte integrity assertion; not authentication.
    #[must_use]
    pub const fn record(self) -> ContextRecordReference {
        self.record
    }
    /// Original recording time, never renewed by assembly.
    #[must_use]
    pub const fn recorded_at(self) -> Timestamp {
        self.recorded_at
    }
    /// Complete original byte extent.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.bytes
    }
    /// Original candidate revision for candidate/physical sources only.
    #[must_use]
    pub const fn revision(self) -> Option<SkillRevision> {
        self.revision
    }
}
/// Explicit Memory availability, without making a healthy empty result from absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningContextMemory {
    /// No Memory repository was configured.
    NotConfigured,
    /// Configured, but no query has completed.
    NotQueried,
    /// A source-linked prepared historical query exists. Availability, current
    /// repository validity and model consumption must be established separately.
    PreparedHistory,
}
/// Caller construction data. Metadata is not independently validated physical evidence.
#[derive(Debug)]
pub struct LearningContextInput<'a> {
    /// Nonzero independently allocated decision identity.
    pub id: ContextId,
    /// Full immutable original learning declaration; never a fake navigation task.
    pub original: DanceTaskDeclaration,
    /// Original owner's phase assertion.
    pub phase: LearningContextPhase,
    /// Cumulative original usage including the currently charged context query.
    pub usage: ContextTaskUsage,
    /// Independently selected formal device metadata; never a device handle.
    pub device: DeviceId,
    /// Independently selected world/map frame.
    pub map_frame: FrameId,
    /// Independently selected body command frame.
    pub body_frame: FrameId,
    /// Original robot observation and its original time/version/source/validity.
    pub observation: StateSnapshot<MotionObservation>,
    /// Original snapshot assembly time under the task's clock.
    pub assembled_at: Timestamp,
    /// Current accepted candidate revision, absent when no candidate is accepted.
    pub current_candidate: Option<SkillRevision>,
    /// Explicit Memory state; prepared history is not a refreshed repository.
    pub memory: LearningContextMemory,
    /// Complete decision-relevant source set; no permission or bulk sensor payloads.
    pub sources: &'a [LearningContextSource],
}
/// Immutable learning context data. No actuator, permit, source IO, model backend,
/// task-budget reservation or physics-success constructor is present.
#[derive(Debug, Clone, PartialEq)]
pub struct LearningContextPacket {
    id: ContextId,
    original: DanceTaskDeclaration,
    phase: LearningContextPhase,
    usage: ContextTaskUsage,
    observation: StateSnapshot<MotionObservation>,
    assembled_at: Timestamp,
    temporal: ContextTemporalStatus,
    current_candidate: Option<SkillRevision>,
    memory: LearningContextMemory,
    sources: Box<[LearningContextSource]>,
}
impl LearningContextPacket {
    /// Binds original learning scope, observation lineage, usage and source roles.
    /// Expired/future/unknown-clock observations remain explicitly classified;
    /// assembly never renews their TTL. Accepted metadata is not physical truth.
    /// # Errors
    /// Rejects exceeded original quotas, scope/frame/lineage mismatches, late assembly,
    /// missing/duplicate/foreign sources and phase/revision inconsistencies.
    pub fn new(input: LearningContextInput<'_>) -> Result<Self, LearningContextError> {
        check_usage(&input)?;
        let task = input.original.identity();
        let state = input.observation.state();
        if task.require_live_at(input.assembled_at).is_err()
            || input.device.as_u128() == 0
            || state.device_id() != input.device
            || input.map_frame.as_u128() == 0
            || state.pose().frame() != input.map_frame
            || input.body_frame.as_u128() == 0
            || state.velocity().frame() != input.body_frame
            || input.observation.version().get() == 0
            || input.observation.source().as_u128() == 0
            || input.observation.observed_at() != state.observed_at()
        {
            return Err(LearningContextError::Binding);
        }
        check_sources(&input)?;
        let temporal = ContextTemporalStatus::assess(
            input.observation.observed_at(),
            input.observation.valid_until(),
            input.assembled_at,
        );
        Ok(Self {
            id: input.id,
            original: input.original,
            phase: input.phase,
            usage: input.usage,
            observation: input.observation,
            assembled_at: input.assembled_at,
            temporal,
            current_candidate: input.current_candidate,
            memory: input.memory,
            sources: input.sources.into(),
        })
    }
    /// Original decision identity.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.id
    }
    /// Original immutable goal, scope and all quotas.
    #[must_use]
    pub const fn original(&self) -> &DanceTaskDeclaration {
        &self.original
    }
    /// Owner's original phase assertion, not independent completion evidence.
    #[must_use]
    pub const fn phase(&self) -> LearningContextPhase {
        self.phase
    }
    /// Original cumulative usage; reading this cannot refund it.
    #[must_use]
    pub const fn usage(&self) -> ContextTaskUsage {
        self.usage
    }
    /// Original observation, with its unmodified lineage and TTL.
    #[must_use]
    pub const fn observation(&self) -> &StateSnapshot<MotionObservation> {
        &self.observation
    }
    /// Original assembly time, not model receipt/delivery time.
    #[must_use]
    pub const fn assembled_at(&self) -> Timestamp {
        self.assembled_at
    }
    /// Original temporal assessment; never a freshness guarantee at later consumption.
    #[must_use]
    pub const fn temporal(&self) -> ContextTemporalStatus {
        self.temporal
    }
    /// Current accepted revision; source assertions never restore its execution permit.
    #[must_use]
    pub const fn current_candidate(&self) -> Option<SkillRevision> {
        self.current_candidate
    }
    /// Prepared Memory is explicitly historical, not silently current or delivered.
    #[must_use]
    pub const fn memory(&self) -> LearningContextMemory {
        self.memory
    }
    /// Complete bounded decision-relevant source assertions.
    #[must_use]
    pub fn sources(&self) -> &[LearningContextSource] {
        &self.sources
    }
}
fn check_usage(input: &LearningContextInput<'_>) -> Result<(), LearningContextError> {
    let u = input.usage;
    let l = input.original.limits();
    if u.queries == 0
        || u.motions > l.motion_attempts()
        || u.recoveries > l.recoveries()
        || u.model_calls > l.model_calls()
        || u.queries > l.queries()
        || u.searches > l.searches()
        || u.candidates > l.candidates()
        || u.trials > l.trials()
        || u.memory_queries > u.queries
        || u.memory_queries > crate::MAX_MEMORY_QUERIES_PER_TASK
    {
        return Err(LearningContextError::Budget);
    }
    Ok(())
}
fn check_sources(input: &LearningContextInput<'_>) -> Result<(), LearningContextError> {
    use LearningContextSourceKind as K;
    if input.sources.is_empty() || input.sources.len() > MAX_LEARNING_CONTEXT_SOURCES {
        return Err(LearningContextError::Capacity);
    }
    for (index, source) in input.sources.iter().enumerate() {
        if source.task != input.original.identity()
            || input
                .assembled_at
                .checked_duration_since(source.recorded_at)
                .is_err()
            || source
                .revision
                .is_some_and(|r| r.get() > u64::from(input.usage.candidates))
            || input.sources[..index].iter().any(|s| {
                s.record.cause() == source.record.cause()
                    || (s.kind == source.kind && s.revision == source.revision)
                    || contradictory(*s, *source)
            })
        {
            return Err(LearningContextError::Binding);
        }
    }
    let has = |kind, revision| {
        input
            .sources
            .iter()
            .any(|s| s.kind == kind && s.revision == revision)
    };
    for source in input.sources {
        if matches!(
            source.kind,
            K::TrialPassed
                | K::TrialFailed
                | K::FormalPassed
                | K::FormalFailed
                | K::TrialCancelled
                | K::FormalCancelled
                | K::TrialUnknown
                | K::FormalUnknown
        ) && (input.usage.trials == 0
            || !has(K::Reference, None)
            || !has(K::Candidate, source.revision))
        {
            return Err(LearningContextError::Binding);
        }
        if matches!(
            source.kind,
            K::FormalPassed | K::FormalFailed | K::FormalCancelled | K::FormalUnknown
        ) && !has(K::TrialPassed, source.revision)
        {
            return Err(LearningContextError::Binding);
        }
    }
    let current = input.current_candidate;
    if !has(K::TaskOrigin, None)
        || (matches!(
            input.phase,
            LearningContextPhase::Candidate
                | LearningContextPhase::Trial
                | LearningContextPhase::Execute
                | LearningContextPhase::Completed
        ) && !has(K::Reference, None))
        || (input.phase == LearningContextPhase::Reference
            && (has(K::Reference, None) || current.is_some()))
        || current.is_some_and(|r| !has(K::Candidate, Some(r)))
        || (matches!(
            input.phase,
            LearningContextPhase::Trial
                | LearningContextPhase::Execute
                | LearningContextPhase::Completed
        ) && current.is_none())
        || (matches!(
            input.phase,
            LearningContextPhase::Execute | LearningContextPhase::Completed
        ) && !has(K::TrialPassed, current))
        || (input.phase == LearningContextPhase::Completed && !has(K::FormalPassed, current))
        || (input.memory == LearningContextMemory::PreparedHistory
            && (input.usage.memory_queries == 0 || !has(K::MemoryReply, None)))
        || (input.memory != LearningContextMemory::PreparedHistory
            && (has(K::MemoryReply, None) || input.usage.memory_queries != 0))
    {
        return Err(LearningContextError::Binding);
    }
    Ok(())
}
fn contradictory(a: LearningContextSource, b: LearningContextSource) -> bool {
    use LearningContextSourceKind as K;
    let family = |kind| match kind {
        K::TrialPassed | K::TrialFailed | K::TrialCancelled | K::TrialUnknown => Some(false),
        K::FormalPassed | K::FormalFailed | K::FormalCancelled | K::FormalUnknown => Some(true),
        _ => None,
    };
    a.revision == b.revision
        && a.kind != b.kind
        && family(a.kind).is_some()
        && family(a.kind) == family(b.kind)
}
/// A rejected learning-context binding, never a healthy empty context or outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningContextError {
    /// Source count or complete extent exceeded a fixed bound.
    Capacity,
    /// Original task, lineage, phase, revision or source claims disagree.
    Binding,
    /// Original cumulative usage exceeded its immutable declaration.
    Budget,
}
impl fmt::Display for LearningContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "learning context rejected: {self:?}")
    }
}
impl Error for LearningContextError {}

#[cfg(test)]
#[path = "context_learning_tests.rs"]
mod tests;
