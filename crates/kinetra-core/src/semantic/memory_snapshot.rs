//! Immutable bounded snapshot data; neither byte integrity nor durable publication.
use super::{
    MAX_MEMORY_RECORDS, MemoryContractError, MemoryId, MemoryRecord, MemoryRevision, MemoryScope,
};
use crate::Timestamp;

/// Deletion metadata without the deleted body, tags or source payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryTombstone {
    id: MemoryId,
    revision: MemoryRevision,
    removed_at: Timestamp,
}
impl MemoryTombstone {
    /// Records a deletion revision and its original clock/time.
    /// # Errors
    /// Rejects revision one: deleting a previously inserted record must advance it.
    /// Caller independently authenticates the write; this constructor grants no permission.
    pub fn new(
        id: MemoryId,
        revision: MemoryRevision,
        removed_at: Timestamp,
    ) -> Result<Self, MemoryContractError> {
        if revision == MemoryRevision::FIRST {
            return Err(MemoryContractError::InvalidIdentity);
        }
        Ok(Self {
            id,
            revision,
            removed_at,
        })
    }
    /// Returns the immutable deleted identity.
    #[must_use]
    pub const fn id(self) -> MemoryId {
        self.id
    }
    /// Returns the deletion revision, never reset on reopen.
    #[must_use]
    pub const fn revision(self) -> MemoryRevision {
        self.revision
    }
    /// Returns the original removal time, independent of source observation clocks.
    #[must_use]
    pub const fn removed_at(self) -> Timestamp {
        self.removed_at
    }
}

/// Versioned historical data for one repository, with fixed total identity capacity.
/// Tombstones consume slots; reaching capacity rejects writes instead of silently
/// forgetting deletion history. Explicit bounded retention compaction is separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySnapshot {
    scope: MemoryScope,
    generation: MemoryRevision,
    records: Box<[MemoryRecord]>,
    tombstones: Box<[MemoryTombstone]>,
}
impl MemorySnapshot {
    /// Validates complete data before cloning any record payloads.
    /// # Errors
    /// Rejects more than 256 live/deleted identities combined, foreign records,
    /// duplicate records/tombstones and live/deleted identity overlap. Does not
    /// prove source contents, newest generation, observation freshness or durability.
    pub fn new(
        scope: MemoryScope,
        generation: MemoryRevision,
        records: &[MemoryRecord],
        tombstones: &[MemoryTombstone],
    ) -> Result<Self, MemoryContractError> {
        if records.len() > MAX_MEMORY_RECORDS
            || tombstones.len() > MAX_MEMORY_RECORDS
            || records.len() + tombstones.len() > MAX_MEMORY_RECORDS
        {
            return Err(MemoryContractError::Capacity);
        }
        if records.iter().any(|r| r.scope() != scope) {
            return Err(MemoryContractError::ScopeMismatch);
        }
        if records
            .iter()
            .enumerate()
            .any(|(i, r)| records[..i].iter().any(|old| old.id() == r.id()))
            || tombstones.iter().enumerate().any(|(i, t)| {
                tombstones[..i].iter().any(|old| old.id() == t.id())
                    || records.iter().any(|r| r.id() == t.id())
            })
        {
            return Err(MemoryContractError::InvalidIdentity);
        }
        if records.iter().any(|r| r.revision() > generation)
            || tombstones.iter().any(|t| t.revision() > generation)
        {
            return Err(MemoryContractError::InvalidIdentity);
        }
        Ok(Self {
            scope,
            generation,
            records: records.into(),
            tombstones: tombstones.into(),
        })
    }
    /// Returns the original trusted scope assertion, not authentication.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns the original repository generation, not proof it is the latest.
    #[must_use]
    pub const fn generation(&self) -> MemoryRevision {
        self.generation
    }
    /// Borrows bounded live records, all historical after reopening.
    #[must_use]
    pub fn records(&self) -> &[MemoryRecord] {
        &self.records
    }
    /// Borrows deletion metadata; deleted content is absent.
    #[must_use]
    pub fn tombstones(&self) -> &[MemoryTombstone] {
        &self.tombstones
    }
}
