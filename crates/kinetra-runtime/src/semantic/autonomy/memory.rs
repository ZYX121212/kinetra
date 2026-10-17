//! Fixed-capacity historical index. No IO, device, provider or authorization.
#[path = "memory_knowledge.rs"]
mod knowledge;
#[path = "memory_task.rs"]
mod task;
pub use knowledge::{MemoryKnowledgeError, MemoryKnowledgeProjection};
pub use task::{MemoryTaskError, MemoryTaskProjection};
#[path = "memory_episode.rs"]
mod episode;
pub use episode::{
    MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection, MemoryWorldEpisodeBinding,
};
use kinetra_core::{
    MAX_MEMORY_HITS, MAX_MEMORY_RECORDS, MemoryContractError, MemoryId, MemoryKind, MemoryQuery,
    MemoryRecord, MemoryRetentionStatus, MemoryRevision, MemoryScope, MemorySnapshot, MemorySource,
    MemorySourceStatus, MemoryTombstone,
};
use std::{error::Error, fmt};

pub use kinetra_core::MemoryExclusions;

/// Borrowed, bounded historical results; no live-state freshness is asserted.
#[derive(Debug)]
pub struct MemoryResult<'a> {
    hits: Vec<&'a MemoryRecord>,
    omitted_count: usize,
    exclusions: MemoryExclusions,
}
impl<'a> MemoryResult<'a> {
    /// Borrows at most eight historical records in stable identity order.
    #[must_use]
    pub fn hits(&self) -> &[&'a MemoryRecord] {
        &self.hits
    }
    /// Returns matching records omitted solely by the result capacity.
    #[must_use]
    pub const fn omitted_count(&self) -> usize {
        self.omitted_count
    }
    /// Returns mutually exclusive first rejection counts.
    #[must_use]
    pub const fn exclusions(&self) -> MemoryExclusions {
        self.exclusions
    }
}

/// One user/robot bounded in-memory snapshot; publication and durability are external.
/// All query work is limited to 256 records with at most eight sources each.
#[derive(Debug)]
pub struct MemoryIndex {
    scope: MemoryScope,
    records: Vec<MemoryRecord>,
    tombstones: Vec<MemoryTombstone>,
    generation: MemoryRevision,
}
impl MemoryIndex {
    /// Preallocates slots outside control; creates no persistent repository.
    #[must_use]
    pub fn new(scope: MemoryScope) -> Self {
        Self {
            scope,
            records: Vec::with_capacity(MAX_MEMORY_RECORDS),
            tombstones: Vec::with_capacity(MAX_MEMORY_RECORDS),
            generation: MemoryRevision::FIRST,
        }
    }
    /// Reopens already validated historical data, preserving revisions and deletions.
    /// This does not prove source bytes, current observations or restored authority.
    #[must_use]
    pub fn from_snapshot(snapshot: &MemorySnapshot) -> Self {
        let mut index = Self::new(snapshot.scope());
        index.records.extend_from_slice(snapshot.records());
        index.tombstones.extend_from_slice(snapshot.tombstones());
        index.generation = snapshot.generation();
        index
    }
    /// Captures bounded data outside control for a separately validated publisher.
    /// # Errors
    /// Preserves snapshot validation errors; capture itself is not durability.
    pub fn snapshot(&self) -> Result<MemorySnapshot, MemoryIndexError> {
        MemorySnapshot::new(self.scope, self.generation, &self.records, &self.tombstones)
            .map_err(MemoryIndexError::Contract)
    }
    /// Returns trusted repository scope.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns the loaded snapshot generation, not proof of latest durable data.
    #[must_use]
    pub const fn generation(&self) -> MemoryRevision {
        self.generation
    }
    /// Borrows one current record, never a deleted revision or mutable warehouse access.
    #[must_use]
    pub fn record(&self, id: kinetra_core::MemoryId) -> Option<&MemoryRecord> {
        self.records.iter().find(|record| record.id() == id)
    }
    /// Returns currently indexed records, never exceeding 256.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }
    /// Returns whether this snapshot has no records.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    /// Adds original data with revision one; does not certify source assertions.
    /// # Errors
    /// Rejects foreign scope, duplicate identity, capacity or noninitial revision.
    pub fn insert(&mut self, record: MemoryRecord) -> Result<(), MemoryIndexError> {
        if record.scope() != self.scope {
            return Err(MemoryIndexError::ScopeMismatch);
        }
        if record.revision() != MemoryRevision::FIRST {
            return Err(MemoryIndexError::RevisionConflict);
        }
        if self.records.iter().any(|r| r.id() == record.id())
            || self.tombstones.iter().any(|t| t.id() == record.id())
        {
            return Err(MemoryIndexError::Duplicate);
        }
        if self.records.len() + self.tombstones.len() == MAX_MEMORY_RECORDS {
            return Err(MemoryIndexError::Capacity);
        }
        let next = self.generation.next().map_err(MemoryIndexError::Contract)?;
        self.records.push(record);
        self.generation = next;
        Ok(())
    }
    /// Queries only this exact scope, with deterministic literal matching.
    /// Every hit remains historical even with independently checked sources.
    /// # Errors
    /// Rejects a different user/robot without scanning or invoking source adapters.
    pub fn query<'a>(
        &'a self,
        query: &MemoryQuery,
        sources: &(impl MemorySource + ?Sized),
    ) -> Result<MemoryResult<'a>, MemoryIndexError> {
        if query.scope() != self.scope {
            return Err(MemoryIndexError::ScopeMismatch);
        }
        let mut result = MemoryResult {
            hits: Vec::with_capacity(MAX_MEMORY_HITS),
            omitted_count: 0,
            exclusions: MemoryExclusions::default(),
        };
        for record in &self.records {
            if let MemoryKind::Task(task) = record.kind() {
                if task != query.task() {
                    result.exclusions.task_scope += 1;
                    continue;
                }
            }
            if record.conditions().is_some() && record.conditions() != query.conditions() {
                result.exclusions.conditions += 1;
                continue;
            }
            match record.retention().status(query.retention_now()) {
                MemoryRetentionStatus::Expired => {
                    result.exclusions.expired += 1;
                    continue;
                }
                MemoryRetentionStatus::ClockUncertain => {
                    result.exclusions.clock_uncertain += 1;
                    continue;
                }
                MemoryRetentionStatus::Retained => {}
            }
            if !query.text().is_empty()
                && !record.body().contains(query.text())
                && !record.tags().iter().any(|t| t.contains(query.text()))
            {
                result.exclusions.keywords += 1;
                continue;
            }
            let mut status = MemorySourceStatus::Verified;
            for source in record.sources() {
                let next = sources.inspect(source, record);
                // Corruption dominates missing, which dominates unchecked.
                if matches!(next, MemorySourceStatus::Corrupt)
                    || (status != MemorySourceStatus::Corrupt
                        && next == MemorySourceStatus::Missing)
                    || (status == MemorySourceStatus::Verified
                        && next == MemorySourceStatus::Unchecked)
                {
                    status = next;
                }
            }
            match status {
                MemorySourceStatus::Missing => {
                    result.exclusions.source_missing += 1;
                    continue;
                }
                MemorySourceStatus::Corrupt => {
                    result.exclusions.source_corrupt += 1;
                    continue;
                }
                MemorySourceStatus::Unchecked => {
                    result.exclusions.source_unchecked += 1;
                    continue;
                }
                MemorySourceStatus::Verified => {}
            }
            if result.hits.len() < MAX_MEMORY_HITS {
                result.hits.push(record);
            } else {
                result.omitted_count += 1;
                if let Some((index, worst)) =
                    result.hits.iter().enumerate().max_by_key(|(_, r)| r.id())
                {
                    if record.id() < worst.id() {
                        result.hits[index] = record;
                    }
                }
            }
        }
        result.hits.sort_by_key(|r| r.id());
        Ok(result)
    }
    /// Corrects data at exactly the expected revision with new source evidence.
    /// Creation identity/time/category and retention anchor remain immutable;
    /// extending retention requires a separately authorized retention operation.
    /// # Errors
    /// Rejects stale revisions, changed original scope, absent records and lack of
    /// new source evidence. This updates memory only, not the original Episode.
    pub fn correct(
        &mut self,
        expected: MemoryRevision,
        replacement: MemoryRecord,
    ) -> Result<(), MemoryIndexError> {
        if replacement.scope() != self.scope {
            return Err(MemoryIndexError::ScopeMismatch);
        }
        let record = self
            .records
            .iter_mut()
            .find(|r| r.id() == replacement.id())
            .ok_or(MemoryIndexError::NotFound)?;
        if record.revision() != expected
            || replacement.revision() != expected.next().map_err(MemoryIndexError::Contract)?
        {
            return Err(MemoryIndexError::RevisionConflict);
        }
        if record.kind() != replacement.kind()
            || record.created_at() != replacement.created_at()
            || record.retention() != replacement.retention()
        {
            return Err(MemoryIndexError::ScopeMismatch);
        }
        if replacement
            .sources()
            .iter()
            .all(|s| record.sources().contains(s))
        {
            return Err(MemoryIndexError::NewEvidenceRequired);
        }
        let next = self.generation.next().map_err(MemoryIndexError::Contract)?;
        *record = replacement;
        self.generation = next;
        Ok(())
    }
    /// Removes every expired body in one bounded, all-or-nothing in-memory operation.
    /// Original source files and retained records are untouched. Deletion identities stay
    /// reserved as tombstones, so this does not reclaim identity capacity or prove durability.
    /// The caller supplies a trusted civil time; uncertain clocks reject the entire batch.
    /// # Errors
    /// Rejects absent/non-civil time, rollback or a foreign retention clock, and any
    /// record/generation revision overflow before changing any part of the index.
    pub fn expire(
        &mut self,
        now: Option<kinetra_core::Timestamp>,
    ) -> Result<usize, MemoryIndexError> {
        let now = now.ok_or(MemoryIndexError::ClockUncertain)?;
        if now.domain().kind() != kinetra_core::ClockKind::Realtime {
            return Err(MemoryIndexError::ClockUncertain);
        }
        let mut deletions = Vec::with_capacity(self.records.len());
        let mut generation = self.generation;
        for record in &self.records {
            match record.retention().status(Some(now)) {
                MemoryRetentionStatus::ClockUncertain => {
                    return Err(MemoryIndexError::ClockUncertain);
                }
                MemoryRetentionStatus::Retained => {}
                MemoryRetentionStatus::Expired => {
                    generation = generation.next().map_err(MemoryIndexError::Contract)?;
                    deletions.push(
                        MemoryTombstone::new(
                            record.id(),
                            record
                                .revision()
                                .next()
                                .map_err(MemoryIndexError::Contract)?,
                            now,
                        )
                        .map_err(MemoryIndexError::Contract)?,
                    );
                }
            }
        }
        let removed = deletions.len();
        self.records.retain(|record| {
            record.retention().status(Some(now)) != MemoryRetentionStatus::Expired
        });
        self.tombstones.extend(deletions);
        self.generation = generation;
        Ok(removed)
    }
    /// Removes a record at an exact revision and retains a bounded tombstone.
    /// This is not durable deletion: an archive tombstone must precede publication.
    /// # Errors
    /// Rejects absent records and stale revisions. Does not delete original sources.
    pub fn remove(
        &mut self,
        id: MemoryId,
        expected: MemoryRevision,
        removed_at: kinetra_core::Timestamp,
    ) -> Result<MemoryRecord, MemoryIndexError> {
        let position = self
            .records
            .iter()
            .position(|r| r.id() == id)
            .ok_or(MemoryIndexError::NotFound)?;
        if self.records[position].revision() != expected {
            return Err(MemoryIndexError::RevisionConflict);
        }
        let next = self.generation.next().map_err(MemoryIndexError::Contract)?;
        let deletion = MemoryTombstone::new(
            id,
            expected.next().map_err(MemoryIndexError::Contract)?,
            removed_at,
        )
        .map_err(MemoryIndexError::Contract)?;
        let removed = self.records.remove(position);
        self.tombstones.push(deletion);
        self.generation = next;
        Ok(removed)
    }
}

/// Explicit rejection; callers cannot reinterpret it as an empty healthy repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryIndexError {
    /// Foreign user/robot scope.
    ScopeMismatch,
    /// Fixed repository capacity reached.
    Capacity,
    /// Existing immutable identity.
    Duplicate,
    /// Stale, skipped or noninitial revision.
    RevisionConflict,
    /// No matching current record.
    NotFound,
    /// Correction has no new source evidence.
    NewEvidenceRequired,
    /// Missing, non-civil, incomparable or rolled-back retention time.
    ClockUncertain,
    /// Invalid contract operation, such as revision overflow.
    Contract(MemoryContractError),
}
impl fmt::Display for MemoryIndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory index rejected: {self:?}")
    }
}
impl Error for MemoryIndexError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            _ => None,
        }
    }
}
