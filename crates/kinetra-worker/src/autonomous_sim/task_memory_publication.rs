//! Trusted idle-boundary progress production; never a model mutation or control callback.
use super::{AutonomousSim, EvidenceCapture, OwnerError, lookup, retention_now, setup, sources};
use kinetra_core::{
    MemoryId, MemorySourceKind, MemorySourceReference, MemorySourceStatus, StateVersion,
};
use kinetra_core::{MemoryScope, MemorySource};
use kinetra_protocol::{TaskProgressArchive, TaskTransitionArchive};
use kinetra_runtime::MemoryIndex;
use std::path::Path;
use std::{fs::File, os::unix::fs::MetadataExt};
type ProgressArchive = TaskProgressArchive<4096, 256, 1>;
fn meaningful_progress(owner: &AutonomousSim) -> usize {
    owner
        .task
        .journal()
        .records()
        .filter(|r| {
            !matches!(
                r.transition(),
                kinetra_runtime::TaskTransition::WorkReserved { .. }
            )
        })
        .count()
}
impl EvidenceCapture {
    pub(in crate::autonomous_sim) fn enable_task_progress(
        &mut self,
        repository: &Path,
    ) -> Result<(), OwnerError> {
        if self.closed || self.checkpoints != 0 || self.progress_repository.is_some() {
            return Err(OwnerError::Scope);
        }
        setup::build(
            "private progress destination",
            lookup::private_directory(repository),
        )?;
        self.progress_repository = Some(repository.to_path_buf());
        Ok(())
    }
    pub(in crate::autonomous_sim) fn publish_task_progress(
        &mut self,
        owner: &AutonomousSim,
        checkpoint: usize,
    ) -> Result<(), OwnerError> {
        let Some(directory) = self.progress_repository.clone() else {
            return Ok(());
        };
        if self.closed || owner.active.is_some() || owner.retained_steps != self.written {
            return Err(OwnerError::Scope);
        }
        // Query/model reservations are retained in the full source, but cannot alone
        // withdraw a just-delivered Memory revision by publishing a replacement.
        let meaningful = meaningful_progress(owner);
        if meaningful == self.progress_events {
            return Ok(());
        }
        let scope = self.receipt_scope.ok_or(OwnerError::Scope)?;
        let (reference, bytes) = self.progress_bytes(owner, checkpoint, scope)?;
        let digest = reference.digest();
        let facts = super::super::super::transition_replay::progress_source(
            &reference,
            &self.origin,
            &bytes,
        )?;
        // Startup already published the declaration. Missing storage is a fault,
        // never permission to create an empty replacement warehouse.
        let mut store = setup::build(
            "open existing progress warehouse",
            kinetra_platform::process::MemoryArchiveStore::open(&directory, scope),
        )?;
        let initial = setup::build("current progress warehouse", store.load())?;
        let mut index = MemoryIndex::from_snapshot(&initial);
        let record = if let Some(previous) = &self.progress_record {
            if index.record(previous.id()) != Some(previous) {
                // Includes durable deletion: never recreate a removed progress identity.
                return Err(OwnerError::Scope);
            }
            let old = self.cold_progress(&directory, scope, &previous.sources()[0])?;
            let old = if previous.sources().len() == 2 {
                let current = self.cold_progress(&directory, scope, &previous.sources()[1])?;
                setup::build(
                    "cold previous first/current progress",
                    current.extend_world_history(&old),
                )?
            } else {
                old
            };
            let joined = setup::build(
                "complete progress extension",
                facts.extend_world_history(&old),
            )?;
            let record = setup::build(
                "exact progress revision",
                joined.corrected_progress_record(&old, previous, previous.revision()),
            )?;
            setup::build(
                "bounded current progress correction",
                index.correct(previous.revision(), record.clone()),
            )?;
            record
        } else {
            let record = self.initial_progress_record(&facts, digest)?;
            setup::build(
                "bounded initial progress insertion",
                index.insert(record.clone()),
            )?;
            record
        };
        let snapshot = setup::build("complete progress snapshot", index.snapshot())?;
        sources::publish_progress(&directory, &reference, &bytes)?;
        let registered = self.cold_progress(&directory, scope, &reference)?;
        let registered = if record.sources().len() == 2 {
            let first = self.cold_progress(&directory, scope, &record.sources()[0])?;
            setup::build(
                "current registered first/current progress",
                registered.extend_world_history(&first),
            )?
        } else {
            registered
        };
        if registered.inspect(&reference, &record) != MemorySourceStatus::Verified {
            return Err(OwnerError::Scope);
        }
        let prepared =
            lookup::PreparedTaskProgress::new(&self.origin, &reference, registered, &record)?;
        setup::build(
            "atomic source-linked progress publication",
            store.publish(initial.generation(), &snapshot),
        )?;
        if setup::build("cold published progress snapshot", store.load())? != snapshot {
            return Err(OwnerError::Scope);
        }
        self.progress_record = Some(record);
        self.progress_prepared = Some(prepared);
        self.progress_events = meaningful;
        Ok(())
    }
    fn initial_progress_record(
        &self,
        facts: &kinetra_agent::MemoryTaskProjection,
        digest: [u8; 32],
    ) -> Result<kinetra_core::MemoryRecord, OwnerError> {
        let mut id_bytes = [0_u8; 16];
        id_bytes.copy_from_slice(&digest[..16]);
        id_bytes[0] ^= 0x50;
        let id = setup::build(
            "source-derived progress identity",
            MemoryId::new(u128::from_be_bytes(id_bytes)),
        )?;
        if u128::from_be_bytes(id_bytes) == self.origin.declaration().identity().id().as_u128() {
            return Err(OwnerError::Scope);
        }
        setup::build(
            "initial recorded progress",
            facts.record(id, retention_now()?),
        )
    }
    fn progress_bytes(
        &self,
        owner: &AutonomousSim,
        checkpoint: usize,
        scope: MemoryScope,
    ) -> Result<(MemorySourceReference, Vec<u8>), OwnerError> {
        let prefix = setup::build(
            "cold progress task prefix",
            TaskTransitionArchive::read_from(&mut setup::build(
                "progress prefix open",
                File::open(
                    self.directory
                        .join(format!("session-prefix-{checkpoint}.pb")),
                ),
            )?),
        )?;
        let records = owner
            .task
            .journal()
            .records()
            .map(super::super::super::transition_codec::encode)
            .collect::<Result<Vec<_>, _>>();
        let expected = setup::build("original progress records", records)?;
        if prefix.origin() != &self.origin
            || prefix.records().ne(expected.iter().map(Vec::as_slice))
        {
            return Err(OwnerError::Scope);
        }
        let capture_directory =
            setup::build("canonical original capture", self.directory.canonicalize())?;
        let mut children = Vec::with_capacity(self.written);
        for slot in 0..self.written {
            if self.inspect_world_child(slot, owner, &self.outcomes[slot])
                != MemorySourceStatus::Verified
            {
                return Err(OwnerError::Scope);
            }
            let meta = setup::build(
                "private original capture",
                lookup::private_directory(&capture_directory),
            )?;
            children.push(setup::build(
                "cold original progress child",
                lookup::current_file(
                    &capture_directory,
                    &format!("step-{slot}.pb"),
                    kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
                    meta.uid(),
                    None,
                ),
            )?);
        }
        let archive = setup::build(
            "complete original progress components",
            match self.origin.goal_evidence_policy() {
                kinetra_protocol::TaskGoalEvidencePolicy::OriginalOutcome => {
                    ProgressArchive::new(prefix, children)
                }
                kinetra_protocol::TaskGoalEvidencePolicy::IndependentObservation => {
                    let sources = super::super::super::goal_sources::read(
                        &self.origin,
                        &prefix,
                        &self.directory,
                    )?;
                    ProgressArchive::new_with_goal_observations(prefix, children, sources)
                }
            },
        )?;
        let bytes = setup::build("complete original progress bytes", archive.encode())?;
        let digest = setup::build(
            "whole original progress digest",
            ProgressArchive::original_bytes_digest(&mut bytes.as_slice()),
        )?;
        let at = owner
            .task
            .journal()
            .records()
            .last()
            .ok_or(OwnerError::Scope)?
            .recorded_at();
        let reference = setup::build(
            "original progress source reference",
            MemorySourceReference::new(
                scope,
                self.origin.declaration().identity(),
                MemorySourceKind::Task,
                digest,
                StateVersion::new(archive.version().into()),
                at,
            ),
        )?;
        Ok((reference, bytes))
    }
    fn cold_progress(
        &self,
        directory: &Path,
        scope: MemoryScope,
        reference: &MemorySourceReference,
    ) -> Result<kinetra_agent::MemoryTaskProjection, OwnerError> {
        if reference.scope() != scope || reference.kind() != MemorySourceKind::Task {
            return Err(OwnerError::Scope);
        }
        let meta = setup::build(
            "private registered progress",
            lookup::private_directory(directory),
        )?;
        let stem = sources::stem(reference.digest())?;
        let bytes = setup::build(
            "current registered progress bytes",
            lookup::current_file(
                directory,
                &format!("source-{stem}.task.pb"),
                kinetra_protocol::MAX_TASK_PROGRESS_ARCHIVE_BYTES,
                meta.uid(),
                None,
            ),
        )?;
        super::super::super::transition_replay::progress_source(reference, &self.origin, &bytes)
    }
}
