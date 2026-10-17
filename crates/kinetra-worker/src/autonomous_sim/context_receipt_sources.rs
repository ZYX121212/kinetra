//! Current cold-source inspections for original task receipts; never actuator or model work.
use super::super::{AutonomousSim, OwnerError, setup};
use super::{ChildArchive, EvidenceCapture};
use kinetra_core::{
    ContextReceiptOutcome, ContextReceiptReference, ContextReceiptSource, EpisodeId, ExecutionId,
    MAX_CONTEXT_RECEIPTS, MemoryScope, MemorySourceKind, MemorySourceReference, MemorySourceStatus,
    SkillChildSettlementKind, SkillRunOutcome, StateVersion, Timestamp,
};
use kinetra_protocol::{MAX_WORLD_EPISODE_ARCHIVE_BYTES, WORLD_EPISODE_ARCHIVE_VERSION};
use kinetra_runtime::{TaskTransition, WorldChildOutcome, WorldMotionProfile};
use std::{fs::File, os::unix::fs::PermissionsExt};

/// Independently retained publication association, never recovered from a queried record.
#[derive(Debug)]
pub(super) struct RecordedWorldChild {
    pub(super) digest: [u8; 32],
    pub(super) episode: EpisodeId,
    pub(super) execution: ExecutionId,
    pub(super) recorded_at: Timestamp,
    profile: WorldMotionProfile,
    bytes: u64,
}
impl RecordedWorldChild {
    pub(super) fn new(
        archive: &ChildArchive,
        digest: [u8; 32],
        profile: WorldMotionProfile,
        bytes: usize,
    ) -> Result<Self, OwnerError> {
        Ok(Self {
            digest,
            profile,
            bytes: bytes as u64,
            episode: archive.execution().episode_id(),
            execution: archive.execution().execution_id(),
            recorded_at: archive
                .execution()
                .events()
                .last()
                .ok_or(OwnerError::Scope)?
                .recorded_at(),
        })
    }
}
/// Finite point-in-time captured fact view. Inspect does no IO and cannot monitor later deletion.
#[derive(Default)]
pub(crate) struct ContextReceipts {
    references: Vec<ContextReceiptReference>,
    checks: Vec<(ContextReceiptReference, MemorySourceStatus)>,
}
impl ContextReceipts {
    pub(crate) fn references(&self) -> &[ContextReceiptReference] {
        &self.references
    }
}
impl ContextReceiptSource for ContextReceipts {
    fn inspect(&self, reference: &ContextReceiptReference) -> MemorySourceStatus {
        self.checks
            .iter()
            .find(|(original, _)| original == reference)
            .map_or(MemorySourceStatus::Unchecked, |(_, status)| *status)
    }
}
impl EvidenceCapture {
    /// Pins the independently commissioned logical robot before any physical child publication.
    /// This cannot be retrofitted or replaced by later query arguments.
    pub(crate) fn bind_context_scope(&mut self, scope: MemoryScope) -> Result<(), OwnerError> {
        if self.receipt_scope.is_some()
            || self.written != 0
            || !self.outcomes.is_empty()
            || scope.principal() != self.origin.declaration().identity().principal()
        {
            return Err(OwnerError::Scope);
        }
        self.receipt_scope = Some(scope);
        Ok(())
    }

    /// Recaptures at most four original World/physical sources after query admission.
    /// Ordinary idle IO only. Caller retains original wall/task deadline through final assembly.
    pub(crate) fn context_receipts(
        &self,
        owner: &AutonomousSim,
        scope: MemoryScope,
    ) -> Result<ContextReceipts, OwnerError> {
        if self.receipt_scope != Some(scope)
            || owner.active.is_some()
            || owner.task.declaration() != self.origin.declaration()
            || self.original_sources.len() != self.written
            || self.outcomes.len() != self.written
            || scope.principal() != self.origin.declaration().identity().principal()
        {
            return Err(OwnerError::Scope);
        }
        let mut result = ContextReceipts {
            references: Vec::with_capacity(MAX_CONTEXT_RECEIPTS),
            checks: Vec::with_capacity(MAX_CONTEXT_RECEIPTS),
        };
        for slot in self.written.saturating_sub(MAX_CONTEXT_RECEIPTS)..self.written {
            let stamp = &self.original_sources[slot];
            let (outcome, settled_at, adopted_at) = owner
                .task
                .journal()
                .records()
                .find_map(|record| match record.transition() {
                    TaskTransition::ChildSettled {
                        settlement,
                        receipt,
                        ..
                    } if settlement.execution_id() == stamp.execution => {
                        let outcome = match settlement.kind() {
                            SkillChildSettlementKind::VerifiedSuccess => {
                                ContextReceiptOutcome::Success
                            }
                            SkillChildSettlementKind::PhysicalStateUncertain => {
                                ContextReceiptOutcome::Unknown
                            }
                            _ if receipt
                                .as_ref()
                                .is_some_and(|r| r.outcome() == SkillRunOutcome::Cancelled) =>
                            {
                                ContextReceiptOutcome::Cancelled
                            }
                            _ => ContextReceiptOutcome::Failure,
                        };
                        Some((outcome, settlement.settled_at(), record.recorded_at()))
                    }
                    _ => None,
                })
                .ok_or(OwnerError::Scope)?;
            let source = setup::build(
                "original receipt source",
                MemorySourceReference::new(
                    scope,
                    self.origin.declaration().identity(),
                    MemorySourceKind::Episode {
                        episode: stamp.episode,
                        execution: stamp.execution,
                    },
                    stamp.digest,
                    StateVersion::new(u64::from(WORLD_EPISODE_ARCHIVE_VERSION)),
                    stamp.recorded_at,
                ),
            )?;
            let reference = setup::build(
                "original receipt reference",
                ContextReceiptReference::new(source, outcome, settled_at, adopted_at),
            )?;
            result.references.push(reference);
            let status = self.inspect_world_child(slot, owner, &self.outcomes[slot]);
            result.checks.push((reference, status));
        }
        Ok(result)
    }
    pub(super) fn inspect_world_child(
        &self,
        slot: usize,
        owner: &AutonomousSim,
        expected: &WorldChildOutcome,
    ) -> MemorySourceStatus {
        let path = self.directory.join(format!("step-{slot}.pb"));
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return MemorySourceStatus::Missing;
            }
            Err(_) => return MemorySourceStatus::Corrupt,
        };
        if !metadata.is_file()
            || metadata.permissions().mode() & 0o777 != 0o600
            || metadata.len() > MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64
        {
            return MemorySourceStatus::Corrupt;
        }
        let Ok(mut file) = File::open(path) else {
            return MemorySourceStatus::Corrupt;
        };
        let original = &self.original_sources[slot];
        // The original cold decode and independent World/physical replay were completed
        // before the stamp was retained. Exact current bytes preserve ALL those facts;
        // an old projection alone, newly resealed file or a changed profile cannot do so.
        if metadata.len() != original.bytes
            || owner.profile != original.profile
            || expected.settlement().execution_id() != original.execution
        {
            return MemorySourceStatus::Corrupt;
        }
        match ChildArchive::original_bytes_digest(&mut file) {
            Ok(digest) if digest == original.digest => MemorySourceStatus::Verified,
            _ => MemorySourceStatus::Corrupt,
        }
    }
}
