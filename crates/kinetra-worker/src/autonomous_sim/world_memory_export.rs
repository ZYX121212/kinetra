//! Explicit simulation experience export after the original session closes; never control work.
use super::super::AutonomousSim;
use super::{EvidenceCapture, OwnerError, setup};
use kinetra_agent::{
    AgentMemoryWorldEpisodeReader, MemoryEpisodeBinding, MemoryWorldEpisodeBinding,
};
use kinetra_core::{
    MemoryConditions, MemoryId, MemoryRetention, MemoryRevision, MemorySourceKind,
    MemorySourceReference, MemorySourceStatus, StateVersion, Timestamp,
};
use kinetra_platform::process::{MemoryArchiveStore, MemoryStoreCommit};
use kinetra_runtime::MemoryIndex;
use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
impl EvidenceCapture {
    /// Explicit trusted startup composition, before any physical work; not a model mutation API.
    pub(in crate::autonomous_sim) fn publish_task_memory(
        &self,
        owner: &AutonomousSim,
        repository: &std::path::Path,
    ) -> Result<(), OwnerError> {
        let scope = self.receipt_scope.ok_or(OwnerError::Scope)?;
        if owner.active.is_some()
            || self.written != 0
            || self.closed
            || owner.task.declaration() != self.origin.declaration()
        {
            return Err(OwnerError::Scope);
        }
        let bytes = setup::build("original Task origin bytes", self.origin.encode())?;
        let (_, digest) = setup::build(
            "original whole Task digest",
            kinetra_protocol::TaskOriginArchive::decode_with_digest(&bytes),
        )?;
        let reference = setup::build(
            "original declaration reference",
            MemorySourceReference::new(
                scope,
                self.origin.declaration().identity(),
                MemorySourceKind::Task,
                digest,
                StateVersion::new(self.origin.version().into()),
                self.origin.declaration().identity().declared_at(),
            ),
        )?;
        let projection = setup::build(
            "original Task declaration projection",
            kinetra_agent::AgentMemoryTaskReader::new(reference).decode(&bytes),
        )?;
        let record = setup::build(
            "task-isolated original declaration",
            projection.record(
                setup::build(
                    "original Task memory id",
                    MemoryId::new(reference.task().id().as_u128()),
                )?,
                retention_now()?,
            ),
        )?;
        let mut store = open_repository(repository, scope, true)?;
        let initial = setup::build("current Task source repository", store.load())?;
        let mut index = MemoryIndex::from_snapshot(&initial);
        setup::build("bounded Task insertion", index.insert(record.clone()))?;
        let snapshot = setup::build("complete Task snapshot", index.snapshot())?;
        sources::publish_task(repository, &self.origin, &reference)?;
        let meta = setup::build(
            "registered Task source metadata",
            std::fs::symlink_metadata(repository),
        )?;
        let stem = sources::stem(digest)?;
        let cold = setup::build(
            "cold registered Task source",
            lookup::current_file(
                repository,
                &format!("source-{stem}.task.pb"),
                kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
                meta.uid(),
                None,
            ),
        )?;
        let verified = setup::build(
            "independent registered Task decode",
            kinetra_agent::AgentMemoryTaskReader::new(reference).decode(&cold),
        )?;
        if kinetra_core::MemorySource::inspect(&verified, &reference, &record)
            != MemorySourceStatus::Verified
        {
            return Err(OwnerError::Scope);
        }
        setup::build(
            "atomic Task declaration publication",
            store.publish(initial.generation(), &snapshot),
        )?;
        if setup::build("cold Task snapshot", store.load())? != snapshot {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    pub(crate) fn export_sim_experience(
        &self,
        owner: &AutonomousSim,
        retention: MemoryRetention,
    ) -> Result<MemoryStoreCommit, OwnerError> {
        self.export_sim_experience_to(owner, retention, None)
    }
    pub(crate) fn export_sim_experience_to(
        &self,
        owner: &AutonomousSim,
        retention: MemoryRetention,
        repository: Option<&std::path::Path>,
    ) -> Result<MemoryStoreCommit, OwnerError> {
        let scope = self.receipt_scope.ok_or(OwnerError::Scope)?;
        if !self.closed
            || owner.active.is_some()
            || owner.retained_steps != self.written
            || owner.task.declaration() != self.origin.declaration()
            || self.original_sources.len() != self.written
            || self.outcomes.len() != self.written
        {
            return Err(OwnerError::Scope);
        }
        let directory = setup::build(
            "canonical original repository",
            self.directory.canonicalize(),
        )?;
        let target = repository.unwrap_or(&directory);
        let mut store = open_repository(target, scope, repository.is_some())?;
        let initial = setup::build("current source repository snapshot", store.load())?;
        let mut index = MemoryIndex::from_snapshot(&initial);
        let mut originals = Vec::with_capacity(self.written);
        for slot in 0..self.written {
            if self.inspect_world_child(slot, owner, &self.outcomes[slot])
                != MemorySourceStatus::Verified
            {
                return Err(OwnerError::Scope);
            }
            let (record, bytes) = self.experience_record(slot, owner, scope, retention)?;
            setup::build(
                "finite original experience index",
                index.insert(record.clone()),
            )?;
            originals.push((record, bytes));
        }
        let snapshot = setup::build("complete experience snapshot", index.snapshot())?;
        let mut source_reader = if originals.is_empty() {
            None
        } else {
            Some(setup::build(
                "ordinary registered source worker",
                lookup::service::Service::spawn(target.to_path_buf(), scope),
            )?)
        };
        for (record, bytes) in &originals {
            sources::publish(target, &self.origin, record, bytes)?;
            let facts = setup::build(
                "independent registered source recapture",
                source_reader
                    .as_mut()
                    .ok_or(OwnerError::Scope)?
                    .cold_read(&record.sources()[0]),
            )?;
            if kinetra_core::MemorySource::inspect(&facts, &record.sources()[0], record)
                != MemorySourceStatus::Verified
            {
                return Err(OwnerError::Scope);
            }
        }
        if snapshot.generation() != initial.generation() {
            setup::build(
                "source-linked experience publication",
                store.publish(initial.generation(), &snapshot),
            )?;
        }
        let commit = store.committed().ok_or(OwnerError::Scope)?;
        let cold = setup::build("cold published experience", store.load())?;
        if cold != snapshot {
            return Err(OwnerError::Scope);
        }
        Ok(commit)
    }
    fn experience_record(
        &self,
        slot: usize,
        owner: &AutonomousSim,
        scope: kinetra_core::MemoryScope,
        retention: MemoryRetention,
    ) -> Result<(kinetra_core::MemoryRecord, Vec<u8>), OwnerError> {
        let original = &self.original_sources[slot];
        let reference = setup::build(
            "original World experience reference",
            MemorySourceReference::new(
                scope,
                self.origin.declaration().identity(),
                MemorySourceKind::Episode {
                    episode: original.episode,
                    execution: original.execution,
                },
                original.digest,
                StateVersion::new(kinetra_protocol::WORLD_EPISODE_ARCHIVE_VERSION.into()),
                original.recorded_at,
            ),
        )?;
        // This is the explicitly commissioned local Sim body revision, not a claim about hardware.
        let conditions = setup::build(
            "fixed Sim applicability",
            MemoryConditions::new(StateVersion::new(1), owner.descriptor.revision()),
        )?;
        let binding = setup::build(
            "independent experience binding",
            MemoryEpisodeBinding::new(
                reference,
                self.origin.runtime_id(),
                self.origin.generation(),
                conditions,
                owner.device.id(),
                setup::verifier()?,
            ),
        )?;
        let binding = setup::build(
            "independent World profile",
            MemoryWorldEpisodeBinding::new(binding, owner.profile),
        )?;
        let mut bytes = Vec::new();
        setup::build(
            "cold complete experience source",
            File::open(self.directory.join(format!("step-{slot}.pb"))).and_then(|file| {
                file.take(kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
            }),
        )?;
        let facts = setup::build(
            "World experience source replay",
            AgentMemoryWorldEpisodeReader::new(binding).decode::<4096, 256, 1>(&bytes),
        )?;
        let record = setup::build(
            "deterministic historical experience",
            facts.record(
                setup::build(
                    "original execution memory id",
                    MemoryId::new(original.execution.as_u128()),
                )?,
                MemoryRevision::FIRST,
                original.recorded_at,
                retention,
            ),
        )?;
        Ok((record, bytes))
    }
}
pub(crate) fn retention_now() -> Result<MemoryRetention, OwnerError> {
    let nanos = setup::build(
        "trusted local civil clock",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH),
    )?
    .as_nanos();
    let nanos = u64::try_from(nanos).map_err(|_| OwnerError::Scope)?;
    let clock = kinetra_core::ClockDomain::realtime(1).ok_or(OwnerError::Scope)?;
    let now = Timestamp::from_nanos(clock, nanos);
    let expires = setup::build(
        "finite one-day export retention",
        now.checked_add(std::time::Duration::from_secs(86400)),
    )?;
    setup::build(
        "explicit Sim export retention",
        MemoryRetention::new(now, expires),
    )
}
use kinetra_core::Device;

fn open_repository(
    directory: &std::path::Path,
    scope: kinetra_core::MemoryScope,
    shared: bool,
) -> Result<MemoryArchiveStore, OwnerError> {
    if shared {
        match std::fs::symlink_metadata(directory.join("memory.archive")) {
            Ok(_) => {
                return setup::build(
                    "open shared experience repository",
                    MemoryArchiveStore::open(directory, scope),
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(OwnerError::Setup {
                    stage: "inspect source repository",
                    source: Box::new(error),
                });
            }
        }
    }
    let empty = setup::build(
        "explicit new source repository",
        kinetra_core::MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[]),
    )?;
    setup::build(
        "exclusive experience publication",
        MemoryArchiveStore::create(directory, &empty),
    )
}

#[path = "world_memory_sources.rs"]
mod sources;

#[path = "task_memory_publication.rs"]
mod progress;

#[path = "world_memory_lookup.rs"]
mod lookup;

pub(in crate::autonomous_sim) use lookup::service::{
    Poll as MemoryLookupPoll, ReadId as MemoryLookupId, Service as MemoryLookupService,
    ServiceError as MemoryLookupError, Value as MemoryLookupValue,
};

#[path = "world_memory_correction.rs"]
mod correction;
pub(crate) use correction::remove as remove_memory;
pub(crate) use correction::run as correct_world_memory;

pub(in crate::autonomous_sim) use lookup::{
    MemoryEvidenceAccess, MemoryEvidenceReader, PreparedTaskProgress,
};

#[path = "knowledge_publication.rs"]
mod knowledge;
pub(crate) use knowledge::publish as publish_knowledge;

#[path = "memory_expiration.rs"]
mod expiration;
pub(crate) use expiration::run as expire_memory;

#[path = "knowledge_source_collection.rs"]
mod collection;
pub(crate) use collection::run as collect_knowledge_sources;

#[path = "stopped_memory_publication.rs"]
mod stopped;
pub(crate) use stopped::run as publish_stopped_memory;

/// Existing private read-only warehouse validation, before a learning session starts.
pub(in crate::autonomous_sim) fn learning_repository(
    directory: &std::path::Path,
    scope: kinetra_core::MemoryScope,
) -> Result<(), OwnerError> {
    use std::os::unix::fs::MetadataExt;
    let meta = lookup::private_directory(directory).map_err(|source| OwnerError::Setup {
        stage: "learning repository directory",
        source: Box::new(source),
    })?;
    let bytes = lookup::current_file(
        directory,
        "memory.archive",
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        meta.uid(),
        None,
    )
    .map_err(|source| OwnerError::Setup {
        stage: "learning original warehouse",
        source: Box::new(source),
    })?;
    let archive = setup::build(
        "learning original snapshot",
        kinetra_protocol::MemoryArchive::decode(&bytes),
    )?;
    if archive.snapshot().scope() != scope {
        return Err(OwnerError::Scope);
    }
    Ok(())
}
