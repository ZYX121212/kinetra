//! Deterministic historical Task facts, never current state or authority.
#[path = "memory_task_progress.rs"]
mod progress;
use kinetra_core::{
    MemoryContractError, MemoryEvidence, MemoryId, MemoryKind, MemoryRecord, MemoryRetention,
    MemoryRevision, MemorySource, MemorySourceKind, MemorySourceReference, MemorySourceStatus,
    TaskDeclaration,
};
use std::{error::Error, fmt};

/// Historical Task facts; the trusted byte adapter separately verifies original bytes.
/// No current state, execution permit, live plan or budget can be restored from this value.
#[derive(Debug, Clone)]
pub struct MemoryTaskProjection {
    source: MemorySourceReference,
    body: String,
    tag: &'static str,
    anchor: Option<Box<MemorySourceReference>>,
    progress: Option<Box<progress::ProgressProof>>,
}
impl MemoryTaskProjection {
    /// Projects every original goal and cumulative ceiling without changing its clock/window.
    /// The caller must independently verify source bytes and supply the original declaration.
    /// # Errors
    /// Rejects a foreign source, task identity or timestamp; never truncates goals or budgets.
    pub fn from_declaration(
        source: MemorySourceReference,
        declaration: &TaskDeclaration,
    ) -> Result<Self, MemoryTaskError> {
        if source.kind() != MemorySourceKind::Task
            || source.task() != declaration.identity()
            || source.recorded_at() != declaration.identity().declared_at()
        {
            return Err(MemoryTaskError::Binding);
        }
        let task = declaration.identity();
        let limits = declaration.limits();
        let targets = declaration
            .goal()
            .targets()
            .iter()
            .map(|target| format!("{:032x}", target.as_u128()))
            .collect::<Vec<_>>()
            .join(",");
        let body = format!(
            "Original task declaration {:032x}; session {:032x}; principal {:032x}; clock {:?}/{:032x}; declared_at_ns={}; deadline_ns={}; visit targets=[{}] in any order then return to home={:032x}. Original cumulative ceilings: motion_attempts={}, recoveries={}, model_calls={}, queries={}, searches={}, candidates={}, trials={}. Declaration only; no plan, progress, physical outcome, current state or execution authority asserted.",
            task.id().as_u128(),
            task.session().as_u128(),
            task.principal().as_u128(),
            task.declared_at().domain().kind(),
            task.declared_at().domain().id().get(),
            task.declared_at().as_nanos(),
            task.deadline().as_nanos(),
            targets,
            declaration.goal().home().as_u128(),
            limits.motion_attempts(),
            limits.recoveries(),
            limits.model_calls(),
            limits.queries(),
            limits.searches(),
            limits.candidates(),
            limits.trials()
        );
        if body.len() > kinetra_core::MAX_MEMORY_BODY_BYTES {
            return Err(MemoryTaskError::Contract(MemoryContractError::Capacity));
        }
        Ok(Self {
            source,
            body,
            tag: "task-declaration-v1",
            anchor: None,
            progress: None,
        })
    }
    /// Returns immutable historical Task text, never an executable instruction.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
    /// Creates task-isolated recorded facts at the unchanged first-source creation instant.
    /// # Errors
    /// Returns the original bounded record contract rejection.
    pub fn record(
        &self,
        id: MemoryId,
        retention: MemoryRetention,
    ) -> Result<MemoryRecord, MemoryContractError> {
        self.record_revision(id, MemoryRevision::FIRST, retention)
    }
    fn record_revision(
        &self,
        id: MemoryId,
        revision: MemoryRevision,
        retention: MemoryRetention,
    ) -> Result<MemoryRecord, MemoryContractError> {
        MemoryRecord::new(
            id,
            revision,
            self.source.scope(),
            MemoryKind::Task(self.source.task()),
            self.creation_time(),
            retention,
            MemoryEvidence::RecordedFact,
            None,
            &self.body,
            &[self.tag],
            &self.references(),
        )
    }
    fn creation_time(&self) -> kinetra_core::Timestamp {
        self.anchor.as_deref().unwrap_or(&self.source).recorded_at()
    }
    fn references(&self) -> Vec<MemorySourceReference> {
        match self.anchor.as_deref() {
            Some(first) => vec![*first, self.source],
            None => vec![self.source],
        }
    }
    fn references_match(&self, references: &[MemorySourceReference]) -> bool {
        match self.anchor.as_deref() {
            Some(first) => references == [*first, self.source],
            None => references == [self.source],
        }
    }
}
impl MemorySource for MemoryTaskProjection {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if source.kind() != MemorySourceKind::Task {
            return MemorySourceStatus::Unchecked;
        }
        if (*source != self.source && self.anchor.as_deref() != Some(source))
            || record.scope() != self.source.scope()
            || record.kind() != MemoryKind::Task(self.source.task())
            || record.created_at() != self.creation_time()
            || record.evidence() != MemoryEvidence::RecordedFact
            || record.conditions().is_some()
            || record.body() != self.body
            || record.tags().len() != 1
            || record.tags()[0].as_ref() != self.tag
            || !self.references_match(record.sources())
        {
            return MemorySourceStatus::Corrupt;
        }
        MemorySourceStatus::Verified
    }
}
/// Historical Task projection or version update failed; never a physical execution result.
#[derive(Debug)]
pub enum MemoryTaskError {
    /// Source kind, complete task identity or original declaration instant differs.
    Binding,
    /// Declaration-only data cannot participate in a progress prefix update.
    ProgressRequired,
    /// Full original contract, accepted prefix or previously consumed physical evidence changed.
    PrefixChanged,
    /// A strict prefix extension and a new whole-source digest are required.
    NewEvidenceRequired,
    /// Original record revision differs from the explicitly expected revision.
    RevisionConflict,
    /// Original bounded memory contract rejection.
    Contract(MemoryContractError),
    /// Original transitions, full plan fields or physical/goal reconstruction failed.
    Replay(Box<super::super::TaskReplayError>),
}
impl fmt::Display for MemoryTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task memory rejected: {self:?}")
    }
}
impl Error for MemoryTaskError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(error) => Some(error),
            Self::Replay(error) => Some(error.as_ref()),
            Self::Binding
            | Self::ProgressRequired
            | Self::PrefixChanged
            | Self::NewEvidenceRequired
            | Self::RevisionConflict => None,
        }
    }
}
