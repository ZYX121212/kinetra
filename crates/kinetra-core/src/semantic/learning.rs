//! Bounded reference-driven action proposals, never executable code or authority.
use crate::{
    DeviceId, PlanarPose, SkillRevision, StateVersion, TaskContractError, TaskIdentity, TimeError,
    Timestamp,
};
use std::{error::Error, fmt, time::Duration};

/// Maximum timed targets in one candidate; storage is allocated before control.
pub const MAX_DANCE_CUES: usize = 32;
/// Maximum duration of one proposed simulation dance.
pub const MAX_DANCE_DURATION: Duration = Duration::from_secs(60);

/// Original task identity and finite counters required by a shared work ledger.
pub trait TaskBudgetContract {
    /// Returns immutable original scope and exclusive deadline.
    fn identity(&self) -> TaskIdentity;
    /// Returns immutable cumulative limits.
    fn limits(&self) -> crate::TaskLimits;
}
impl TaskBudgetContract for crate::TaskDeclaration {
    fn identity(&self) -> TaskIdentity {
        self.identity()
    }
    fn limits(&self) -> crate::TaskLimits {
        self.limits()
    }
}

/// A dance goal distinct from navigation, without execution authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanceTaskDeclaration {
    identity: TaskIdentity,
    limits: crate::TaskLimits,
    duration: Duration,
    minimum_cues: usize,
}
impl DanceTaskDeclaration {
    /// Declares a bounded duration, movement coverage and original work budget.
    ///
    /// # Errors
    /// Rejects durations outside 2..=60 seconds, cue counts outside 2..=32,
    /// disabled learning or insufficient motion budget for a trial and execution.
    pub fn new(
        identity: TaskIdentity,
        limits: crate::TaskLimits,
        duration: Duration,
        minimum_cues: usize,
    ) -> Result<Self, LearningContractError> {
        if !(Duration::from_secs(2)..=MAX_DANCE_DURATION).contains(&duration)
            || !(2..=MAX_DANCE_CUES).contains(&minimum_cues)
            || limits.candidates() == 0
            || limits.trials() == 0
            || limits.searches() == 0
            || usize::from(limits.motion_attempts()) < minimum_cues * 2
        {
            return Err(LearningContractError::InvalidTiming);
        }
        identity
            .require_live_at(
                identity
                    .declared_at()
                    .checked_add(duration)
                    .map_err(LearningContractError::Time)?,
            )
            .map_err(LearningContractError::Task)?;
        Ok(Self {
            identity,
            limits,
            duration,
            minimum_cues,
        })
    }
    /// Returns the independently requested complete dance duration.
    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.duration
    }
    /// Returns the independently required movement coverage.
    #[must_use]
    pub const fn minimum_cues(&self) -> usize {
        self.minimum_cues
    }
}
impl TaskBudgetContract for DanceTaskDeclaration {
    fn identity(&self) -> TaskIdentity {
        self.identity
    }
    fn limits(&self) -> crate::TaskLimits {
        self.limits
    }
}

/// A bounded reference to retrieved material, supplied by a non-control adapter.
///
/// This value preserves provenance assertions; it does not authenticate a website
/// or prove the digest matches retrieved bytes. The recording adapter must do so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearningReference {
    task: TaskIdentity,
    source_url: Box<str>,
    content_digest: [u8; 32],
    content_bytes: u32,
    retrieved_at: Timestamp,
}
impl LearningReference {
    /// Retains a bounded HTTPS URL and nonempty content identity under the task.
    ///
    /// # Errors
    /// Rejects invalid URL shape, empty/excessive content, empty digest or a time
    /// outside the original task. URL access policy belongs to the HTTP adapter.
    pub fn new(
        task: TaskIdentity,
        source_url: &str,
        content_digest: [u8; 32],
        content_bytes: u32,
        retrieved_at: Timestamp,
    ) -> Result<Self, LearningContractError> {
        task.require_live_at(retrieved_at)
            .map_err(LearningContractError::Task)?;
        if source_url.len() > 2_048
            || !source_url.starts_with("https://")
            || source_url.len() <= 8
            || source_url.chars().any(char::is_whitespace)
            || source_url.chars().any(char::is_control)
            || content_digest == [0; 32]
            || !(1..=262_144).contains(&content_bytes)
        {
            return Err(LearningContractError::InvalidReference);
        }
        Ok(Self {
            task,
            source_url: source_url.into(),
            content_digest,
            content_bytes,
            retrieved_at,
        })
    }
    /// Returns the complete original owner/task scope, not just its numeric ID.
    #[must_use]
    pub const fn task(&self) -> TaskIdentity {
        self.task
    }
    /// Returns the adapter-supplied original source URL.
    #[must_use]
    pub fn source_url(&self) -> &str {
        &self.source_url
    }
    /// Returns the adapter-supplied content SHA-256 identity.
    #[must_use]
    pub const fn content_digest(&self) -> [u8; 32] {
        self.content_digest
    }
    /// Returns the retained content's byte count.
    #[must_use]
    pub const fn content_bytes(&self) -> u32 {
        self.content_bytes
    }
    /// Returns the original retrieval time, not a refreshed observation time.
    #[must_use]
    pub const fn retrieved_at(&self) -> Timestamp {
        self.retrieved_at
    }
}

/// A body-relative target with an arrival offset and subsequent stationary hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DanceCue {
    offset: PlanarPose,
    arrive_by: Duration,
    hold_for: Duration,
}
impl DanceCue {
    /// Creates one finite timed proposal. No device command is produced.
    ///
    /// # Errors
    /// Rejects zero arrival, a hold over ten seconds or an end beyond sixty seconds.
    pub fn new(
        offset: PlanarPose,
        arrive_by: Duration,
        hold_for: Duration,
    ) -> Result<Self, LearningContractError> {
        if arrive_by.is_zero()
            || hold_for > Duration::from_secs(10)
            || arrive_by
                .checked_add(hold_for)
                .is_none_or(|end| end > MAX_DANCE_DURATION)
        {
            return Err(LearningContractError::InvalidTiming);
        }
        Ok(Self {
            offset,
            arrive_by,
            hold_for,
        })
    }
    /// Returns a pose relative to the body at the independently bound origin.
    #[must_use]
    pub const fn offset(self) -> PlanarPose {
        self.offset
    }
    /// Returns the proposed arrival offset from execution start.
    #[must_use]
    pub const fn arrive_by(self) -> Duration {
        self.arrive_by
    }
    /// Returns the stationary hold after arrival.
    #[must_use]
    pub const fn hold_for(self) -> Duration {
        self.hold_for
    }
    /// Returns the end offset. Construction proved addition cannot overflow.
    #[must_use]
    pub fn end_at(self) -> Duration {
        self.arrive_by + self.hold_for
    }
}

/// Immutable identity and body version attached to one candidate revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DanceCandidateScope {
    task: TaskIdentity,
    device: DeviceId,
    body_version: StateVersion,
    revision: SkillRevision,
    created_at: Timestamp,
}
impl DanceCandidateScope {
    /// Binds candidate identity before storing any proposed targets.
    ///
    /// # Errors
    /// Rejects a zero body/device version or a nonlive original task instant.
    pub fn new(
        task: TaskIdentity,
        device: DeviceId,
        body_version: StateVersion,
        revision: SkillRevision,
        created_at: Timestamp,
    ) -> Result<Self, LearningContractError> {
        task.require_live_at(created_at)
            .map_err(LearningContractError::Task)?;
        if device.as_u128() == 0 || body_version.get() == 0 {
            return Err(LearningContractError::InvalidBody);
        }
        Ok(Self {
            task,
            device,
            body_version,
            revision,
            created_at,
        })
    }
    /// Returns original task, principal, session and exclusive deadline.
    #[must_use]
    pub const fn task(self) -> TaskIdentity {
        self.task
    }
    /// Returns the requested device identity without exposing its handle.
    #[must_use]
    pub const fn device(self) -> DeviceId {
        self.device
    }
    /// Returns the body capability version used to propose the candidate.
    #[must_use]
    pub const fn body_version(self) -> StateVersion {
        self.body_version
    }
    /// Returns the immutable candidate revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.revision
    }
    /// Returns the original candidate creation instant.
    #[must_use]
    pub const fn created_at(self) -> Timestamp {
        self.created_at
    }
}

/// Reference-linked immutable proposal. Validation is not physical feasibility.
#[derive(Debug, Clone, PartialEq)]
pub struct DanceCandidate {
    scope: DanceCandidateScope,
    reference: LearningReference,
    cues: Box<[DanceCue]>,
}
impl DanceCandidate {
    /// Copies a nonempty bounded candidate after checking all timing and scope.
    ///
    /// # Errors
    /// Rejects foreign references, future retrieval, mismatched local frames,
    /// overlapping holds, excessive cues and a schedule beyond the task deadline.
    pub fn new(
        scope: DanceCandidateScope,
        reference: LearningReference,
        cues: &[DanceCue],
    ) -> Result<Self, LearningContractError> {
        if cues.is_empty() || cues.len() > MAX_DANCE_CUES {
            return Err(LearningContractError::CueCapacity);
        }
        if scope.task() != reference.task() {
            return Err(LearningContractError::ScopeMismatch);
        }
        scope
            .created_at()
            .checked_duration_since(reference.retrieved_at())
            .map_err(LearningContractError::Time)?;
        let frame = cues[0].offset().frame();
        if frame.as_u128() == 0 {
            return Err(LearningContractError::InvalidBody);
        }
        let mut previous_end = Duration::ZERO;
        for cue in cues {
            if cue.offset().frame() != frame {
                return Err(LearningContractError::ScopeMismatch);
            }
            if cue.arrive_by() <= previous_end {
                return Err(LearningContractError::InvalidTiming);
            }
            previous_end = cue.end_at();
        }
        let earliest_end = scope
            .created_at()
            .checked_add(previous_end)
            .map_err(LearningContractError::Time)?;
        scope
            .task()
            .require_live_at(earliest_end)
            .map_err(LearningContractError::Task)?;
        Ok(Self {
            scope,
            reference,
            cues: cues.into(),
        })
    }
    /// Returns immutable task/body/revision identity.
    #[must_use]
    pub const fn scope(&self) -> DanceCandidateScope {
        self.scope
    }
    /// Borrows original reference provenance.
    #[must_use]
    pub const fn reference(&self) -> &LearningReference {
        &self.reference
    }
    /// Borrows the fixed candidate schedule.
    #[must_use]
    pub fn cues(&self) -> &[DanceCue] {
        &self.cues
    }
    /// Returns the complete proposed duration, including the final hold.
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.cues[self.cues.len() - 1].end_at()
    }
}

/// Rejection of a reference or bounded candidate before any physical effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningContractError {
    /// Invalid reference metadata; this is not an HTTP error.
    InvalidReference,
    /// Reserved body identity or capability version.
    InvalidBody,
    /// No cues or more than the fixed maximum.
    CueCapacity,
    /// Empty, overlapping or excessive schedule.
    InvalidTiming,
    /// Reference owner or local frame differs from the candidate.
    ScopeMismatch,
    /// The original task window rejects the candidate.
    Task(TaskContractError),
    /// Original time is incomparable, backwards or overflowing.
    Time(TimeError),
}
impl fmt::Display for LearningContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "learning contract rejected: {self:?}")
    }
}
impl Error for LearningContractError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(e) => Some(e),
            Self::Time(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
