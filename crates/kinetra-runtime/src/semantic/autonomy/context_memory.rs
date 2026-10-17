//! Recheck old read data against the currently supplied bounded repository/source view.
use super::{ContextMemoryConflict, TaskContextAssemblyError};
use crate::MemoryIndex;
use kinetra_core::{
    ContextMemory, ContextMemoryCharge, ContextMemoryData, ContextMemoryEntry,
    ContextMemoryExclusion as Reason, ContextMemoryUnavailable, ContextMemoryUse,
    ContextRecordReference, ContextWorldEntity, MemoryConditions, MemoryExclusions, MemoryKind,
    MemoryQuery, MemoryRecord, MemoryRetentionStatus, MemoryRevision, MemoryScope, MemorySource,
    MemorySourceStatus, TaskIdentity, Timestamp,
};

/// Original read assertions plus newly captured current repository/source view.
/// This is not an API for loading files, verifying query-record bytes or claiming authentication.
pub struct ContextMemoryReadView<'a> {
    /// Original charged query ordinals.
    pub charge: ContextMemoryCharge,
    /// Original bounded keywords, scope, task and retention check.
    pub query: &'a MemoryQuery,
    /// Separately checked original query-record reference.
    pub reference: ContextRecordReference,
    /// Original read completion, without renewal at context assembly.
    pub queried_at: Timestamp,
    /// Original loaded generation.
    pub loaded_generation: MemoryRevision,
    /// Original at-most-eight sorted hits.
    pub hits: &'a [MemoryRecord],
    /// Original result-capacity omissions.
    pub omitted: usize,
    /// Original filtering counters.
    pub exclusions: MemoryExclusions,
    /// Currently supplied independently loaded original scope; never old archive restore.
    pub current: &'a MemoryIndex,
    /// Current commissioned bounded non-IO source fact view.
    pub sources: &'a dyn MemorySource,
}
/// Explicit memory availability supplied by trusted non-control composition.
pub enum ContextMemoryInput<'a> {
    /// No query requested for this decision.
    NotRequested,
    /// Current memory loading failed; not a healthy empty store.
    Unavailable(ContextMemoryUnavailable),
    /// A real unavailable read with its separately verified original record/charge.
    UnavailableQuery {
        /// Original reason.
        reason: ContextMemoryUnavailable,
        /// Original query.
        query: &'a MemoryQuery,
        /// Original charged query.
        charge: ContextMemoryCharge,
        /// Original query record.
        reference: ContextRecordReference,
        /// Original read completion.
        queried_at: Timestamp,
    },
    /// An actual read to recheck against current trusted loaded data.
    Read(ContextMemoryReadView<'a>),
}
impl ContextMemoryInput<'_> {
    pub(super) fn build(
        self,
        scope: MemoryScope,
        task: TaskIdentity,
        conditions: Option<MemoryConditions>,
        retention_now: Option<Timestamp>,
        conflicts: &[ContextMemoryConflict],
        world: &[ContextWorldEntity],
    ) -> Result<ContextMemory, TaskContextAssemblyError> {
        match self {
            Self::NotRequested if conflicts.is_empty() => Ok(ContextMemory::not_requested()),
            Self::Unavailable(r) if conflicts.is_empty() => Ok(ContextMemory::unavailable(r)),
            Self::UnavailableQuery {
                reason,
                query,
                charge,
                reference,
                queried_at,
            } if conflicts.is_empty() => Ok(ContextMemory::unavailable_from_query(
                reason, query, reference, queried_at, charge,
            )),
            Self::Read(view) => {
                view.build(scope, task, conditions, retention_now, conflicts, world)
            }
            _ => Err(TaskContextAssemblyError::Binding),
        }
    }
}
impl ContextMemoryReadView<'_> {
    fn build(
        self,
        scope: MemoryScope,
        task: TaskIdentity,
        conditions: Option<MemoryConditions>,
        retention_now: Option<Timestamp>,
        conflicts: &[ContextMemoryConflict],
        world: &[ContextWorldEntity],
    ) -> Result<ContextMemory, TaskContextAssemblyError> {
        if self.query.scope() != scope
            || self.query.task() != task
            || self.current.scope() != scope
            || self.hits.len() > kinetra_core::MAX_MEMORY_HITS
            || conflicts.iter().any(|c| {
                !self
                    .hits
                    .iter()
                    .any(|r| r.id() == c.memory && r.revision() == c.revision)
            })
        {
            return Err(TaskContextAssemblyError::Binding);
        }
        if self.loaded_generation > self.current.generation()
            || self.hits.iter().enumerate().any(|(n, r)| {
                r.scope() != scope
                    || matches!(r.kind(),MemoryKind::Task(t) if t!=task)
                    || self.hits[..n].iter().any(|v| v.id() >= r.id())
                    || (r.conditions().is_some() && r.conditions() != self.query.conditions())
                    || r.retention().status(self.query.retention_now())
                        != MemoryRetentionStatus::Retained
                    || (!self.query.text().is_empty()
                        && !r.body().contains(self.query.text())
                        && !r.tags().iter().any(|t| t.contains(self.query.text())))
            })
        {
            return Err(TaskContextAssemblyError::Binding);
        }
        let mut entries = Vec::with_capacity(self.hits.len());
        let rollback = match (self.query.retention_now(), retention_now) {
            (Some(original), Some(current)) => current.checked_duration_since(original).is_err(),
            _ => true,
        };
        for r in self.hits {
            if r.scope() != scope || matches!(r.kind(),MemoryKind::Task(t) if t!=task) {
                return Err(TaskContextAssemblyError::Binding);
            }
            let reason = if self.current.record(r.id()) != Some(r) {
                Some(Reason::WithdrawnOrChanged)
            } else if r.conditions().is_some() && r.conditions() != conditions {
                Some(Reason::ConditionsChanged)
            } else if rollback {
                Some(Reason::ClockUncertain)
            } else {
                match r.retention().status(retention_now) {
                    MemoryRetentionStatus::Expired => Some(Reason::Expired),
                    MemoryRetentionStatus::ClockUncertain => Some(Reason::ClockUncertain),
                    MemoryRetentionStatus::Retained => source_reason(self.sources, r),
                }
            };
            entries.push(if let Some(reason) = reason {
                ContextMemoryEntry::Excluded {
                    id: r.id(),
                    revision: r.revision(),
                    reason,
                }
            } else {
                let usage = conflicts
                    .iter()
                    .find(|c| c.memory == r.id())
                    .map(|c| c.entity)
                    .or_else(|| contradicted(r, self.sources, world, self.queried_at))
                    .map_or(ContextMemoryUse::Historical, ContextMemoryUse::Contradicted);
                ContextMemoryEntry::Historical {
                    record: Box::new(r.clone()),
                    usage,
                }
            });
        }
        Ok(ContextMemory::new(ContextMemoryData {
            charge: self.charge,
            query: self.query,
            reference: self.reference,
            queried_at: self.queried_at,
            loaded_generation: self.loaded_generation,
            checked_generation: self.current.generation(),
            entries: &entries,
            omitted: self.omitted,
            exclusions: self.exclusions,
        })?)
    }
}
fn source_reason(sources: &dyn MemorySource, r: &MemoryRecord) -> Option<Reason> {
    let mut status = MemorySourceStatus::Verified;
    for s in r.sources() {
        let next = sources.inspect(s, r);
        if next == MemorySourceStatus::Corrupt
            || (status != MemorySourceStatus::Corrupt && next == MemorySourceStatus::Missing)
            || (status == MemorySourceStatus::Verified && next == MemorySourceStatus::Unchecked)
        {
            status = next;
        }
    }
    match status {
        MemorySourceStatus::Verified => None,
        MemorySourceStatus::Missing => Some(Reason::SourceMissing),
        MemorySourceStatus::Corrupt => Some(Reason::SourceCorrupt),
        MemorySourceStatus::Unchecked => Some(Reason::SourceUnchecked),
    }
}

/// Original physical outcomes stay true; a changed usable observation contradicts reuse
/// of historical geometry for this decision, never the original execution receipt.
/// New observation order is proven in the reader task's clock after its original query.
/// Different historical epochs are never translated; same-epoch backward observations
/// cannot supersede the original fact. Foreign map frames require a separate source-backed
/// transform and are not compared here.
fn contradicted(
    record: &MemoryRecord,
    sources: &dyn MemorySource,
    world: &[ContextWorldEntity],
    queried_at: Timestamp,
) -> Option<kinetra_core::WorldEntityId> {
    record.sources().iter().find_map(|source| {
        let historical = sources.world_selection(source, record)?.record();
        world.iter().find_map(|current| {
            let observed = current.selection().record();
            (current.is_current()
                && observed.entity_id() == historical.entity_id()
                && observed.geometry().frame() == historical.geometry().frame()
                && observed
                    .observed_at()
                    .checked_duration_since(queried_at)
                    .is_ok()
                && (observed.observed_at().domain() != historical.observed_at().domain()
                    || observed
                        .observed_at()
                        .checked_duration_since(historical.observed_at())
                        .is_ok())
                && (observed.geometry() != historical.geometry()
                    || observed.class() != historical.class()))
            .then_some(observed.entity_id())
        })
    })
}
