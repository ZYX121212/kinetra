//! Current bounded source recapture for trusted ordinary composition; never a control API.
use super::super::{OwnerError, setup};
use kinetra_agent::{
    AgentMemoryWorldEpisodeReader, MemoryEpisodeBinding, MemoryEpisodeProjection,
    MemoryWorldEpisodeBinding,
};
use kinetra_core::{
    MemoryEvidence, MemoryRevision, MemoryScope, MemorySourceKind, MemorySourceReference,
};
use kinetra_protocol::{MemoryArchive, TaskOriginArchive};
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::Instant,
};

#[derive(Debug)]
pub(in crate::autonomous_sim) enum LookupError {
    Missing,
    Unsafe,
    Association,
    TooLarge,
    Expired,
    Io(std::io::Error),
    Decode(OwnerError),
}
impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "World source lookup rejected: {self:?}")
    }
}
impl std::error::Error for LookupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) => Some(error),
            _ => None,
        }
    }
}

/// Recaptures all current files and independently replays; no cached availability or authority.
/// A query caller must pass its original wall deadline and retain Agent completion checks.
/// None is only for independent cold publication/replay/preparation, never a query lease.
pub(super) fn inspect(
    directory: &Path,
    scope: MemoryScope,
    reference: &MemorySourceReference,
    deadline: Option<Instant>,
) -> Result<MemoryEpisodeProjection, LookupError> {
    Ok(capture(directory, scope, reference, deadline)?.facts)
}

#[derive(Clone)]
pub(super) struct SourceCapture {
    pub(super) facts: MemoryEpisodeProjection,
    binding_digest: [u8; 32],
    origin_digest: [u8; 32],
    format: stopped::Format,
}
pub(super) fn capture(
    directory: &Path,
    scope: MemoryScope,
    reference: &MemorySourceReference,
    deadline: Option<Instant>,
) -> Result<SourceCapture, LookupError> {
    check_deadline(deadline)?;
    if reference.scope() != scope {
        return Err(LookupError::Association);
    }
    let MemorySourceKind::Episode { execution, .. } = reference.kind() else {
        return Err(LookupError::Association);
    };
    let meta = fs::symlink_metadata(directory).map_err(io_error)?;
    if !meta.is_dir()
        || meta.permissions().mode() & 0o777 != 0o700
        || directory.canonicalize().map_err(io_error)? != directory
    {
        return Err(LookupError::Unsafe);
    }
    let mut stem = String::with_capacity(64);
    for byte in reference.digest() {
        use std::fmt::Write as _;
        setup::build("finite source lookup name", write!(&mut stem, "{byte:02x}"))
            .map_err(LookupError::Decode)?;
    }
    if stopped::select(directory, &stem)? == stopped::Format::Stopped {
        return stopped::capture(directory, scope, reference, &stem, &meta, deadline);
    }
    let binding = current_file(
        directory,
        &format!("source-{stem}.binding.pb"),
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        meta.uid(),
        deadline,
    )?;
    let binding_digest = digest(&binding)?;
    let binding = setup::build("source binding decode", MemoryArchive::decode(&binding))
        .map_err(LookupError::Decode)?;
    let conditions = original_conditions(binding.snapshot(), scope, reference, execution)?;
    let root = current_file(
        directory,
        &format!("source-{stem}.origin.pb"),
        kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
        meta.uid(),
        deadline,
    )?;
    let origin_digest = digest(&root)?;
    let root = setup::build(
        "original source root decode",
        TaskOriginArchive::decode(&root),
    )
    .map_err(LookupError::Decode)?;
    if root.declaration().identity() != reference.task() {
        return Err(LookupError::Association);
    }
    let (_, profile, _) = setup::replay_context(root.declaration()).map_err(LookupError::Decode)?;
    if profile.control_frame() != root.home().state().pose().frame() {
        return Err(LookupError::Association);
    }
    let binding = setup::build(
        "independent registered source binding",
        MemoryEpisodeBinding::new(
            *reference,
            root.runtime_id(),
            root.generation(),
            conditions,
            root.home().state().device_id(),
            setup::verifier().map_err(LookupError::Decode)?,
        ),
    )
    .map_err(LookupError::Decode)?;
    let binding = setup::build(
        "independent registered Sim World profile",
        MemoryWorldEpisodeBinding::new(binding, profile),
    )
    .map_err(LookupError::Decode)?;
    let bytes = current_file(
        directory,
        &format!("source-{stem}.world.pb"),
        kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
        meta.uid(),
        deadline,
    )?;
    let facts = setup::build(
        "current registered World and physical replay",
        AgentMemoryWorldEpisodeReader::new(binding).decode::<4096, 256, 1>(&bytes),
    )
    .map_err(LookupError::Decode)?;
    let after = fs::symlink_metadata(directory).map_err(io_error)?;
    if meta.dev() != after.dev()
        || meta.ino() != after.ino()
        || meta.uid() != after.uid()
        || after.permissions().mode() & 0o777 != 0o700
    {
        return Err(LookupError::Unsafe);
    }
    check_deadline(deadline)?;
    Ok(SourceCapture {
        facts,
        binding_digest,
        origin_digest,
        format: stopped::Format::World,
    })
}
fn check_deadline(deadline: Option<Instant>) -> Result<(), LookupError> {
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        Err(LookupError::Expired)
    } else {
        Ok(())
    }
}
fn io_error(error: std::io::Error) -> LookupError {
    if error.kind() == std::io::ErrorKind::NotFound {
        LookupError::Missing
    } else {
        LookupError::Io(error)
    }
}
pub(super) fn current_file(
    directory: &Path,
    name: &str,
    maximum: usize,
    uid: u32,
    deadline: Option<Instant>,
) -> Result<Vec<u8>, LookupError> {
    check_deadline(deadline)?;
    let path = directory.join(name);
    let before = fs::symlink_metadata(&path).map_err(io_error)?;
    if !before.is_file()
        || before.uid() != uid
        || before.nlink() != 1
        || before.permissions().mode() & 0o777 != 0o600
    {
        return Err(LookupError::Unsafe);
    }
    if before.len() > maximum as u64 {
        return Err(LookupError::TooLarge);
    }
    let file = File::open(&path).map_err(io_error)?;
    let opened = file.metadata().map_err(io_error)?;
    if before.dev() != opened.dev() || before.ino() != opened.ino() {
        return Err(LookupError::Unsafe);
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > maximum {
        return Err(LookupError::TooLarge);
    }
    let after = fs::symlink_metadata(&path).map_err(io_error)?;
    if before.dev() != after.dev()
        || before.ino() != after.ino()
        || before.len() != after.len()
        || before.uid() != after.uid()
        || after.nlink() != 1
        || after.permissions().mode() & 0o777 != 0o600
    {
        return Err(LookupError::Unsafe);
    }
    check_deadline(deadline)?;
    Ok(bytes)
}

fn original_conditions(
    snapshot: &kinetra_core::MemorySnapshot,
    scope: MemoryScope,
    reference: &MemorySourceReference,
    execution: kinetra_core::ExecutionId,
) -> Result<kinetra_core::MemoryConditions, LookupError> {
    if snapshot.scope() != scope
        || snapshot.generation() != MemoryRevision::FIRST
        || snapshot.records().len() != 1
        || !snapshot.tombstones().is_empty()
    {
        return Err(LookupError::Association);
    }
    let record = &snapshot.records()[0];
    let conditions = record.conditions().ok_or(LookupError::Association)?;
    if record.sources() != std::slice::from_ref(reference)
        || record.id().get() != execution.as_u128()
        || record.revision() != MemoryRevision::FIRST
        || record.created_at() != reference.recorded_at()
        || record.kind() != kinetra_core::MemoryKind::Experience
        || record.evidence() != MemoryEvidence::UnknownRecording
        || conditions.body().get() != 1
        || record.body() != super::sources::BINDING_BODY
        || record.tags().len() != 1
        || record.tags()[0].as_ref() != "source-binding-v1"
    {
        return Err(LookupError::Association);
    }
    Ok(conditions)
}

#[cfg(test)]
#[path = "world_memory_lookup_tests.rs"]
mod tests;

#[path = "world_memory_lookup_service.rs"]
pub(super) mod service;

fn digest(mut bytes: &[u8]) -> Result<[u8; 32], LookupError> {
    setup::build(
        "whole current source fingerprint",
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(&mut bytes),
    )
    .map_err(LookupError::Decode)
}
impl SourceCapture {
    pub(super) fn recheck(
        &self,
        directory: &Path,
        reference: &MemorySourceReference,
        deadline: Instant,
    ) -> Result<(), LookupError> {
        let before = private_directory(directory)?;
        let mut stem = String::with_capacity(64);
        for byte in reference.digest() {
            use std::fmt::Write as _;
            write!(&mut stem, "{byte:02x}").map_err(|_| LookupError::Association)?;
        }
        if stopped::select(directory, &stem)? != self.format {
            return Err(LookupError::Association);
        }
        let (root, root_max, payload, payload_max) = self.format.components();
        for (kind, maximum, expected) in [
            (
                "binding",
                kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
                self.binding_digest,
            ),
            (root, root_max, self.origin_digest),
            (payload, payload_max, reference.digest()),
        ] {
            let bytes = current_file(
                directory,
                &format!("source-{stem}.{kind}.pb"),
                maximum,
                before.uid(),
                Some(deadline),
            )?;
            if digest(&bytes)? != expected {
                return Err(LookupError::Association);
            }
        }
        let after = private_directory(directory)?;
        if before.dev() != after.dev() || before.ino() != after.ino() || before.uid() != after.uid()
        {
            return Err(LookupError::Unsafe);
        }
        check_deadline(Some(deadline))
    }
}
pub(super) fn private_directory(directory: &Path) -> Result<fs::Metadata, LookupError> {
    let meta = fs::symlink_metadata(directory).map_err(io_error)?;
    if !meta.is_dir()
        || meta.permissions().mode() & 0o777 != 0o700
        || directory.canonicalize().map_err(io_error)? != directory
    {
        return Err(LookupError::Unsafe);
    }
    Ok(meta)
}
#[path = "world_memory_query_capture.rs"]
mod query;
pub(in crate::autonomous_sim) use query::{
    CapturedMemory, MemoryEvidenceAccess, MemoryEvidenceReader,
};
#[path = "task_memory_source.rs"]
mod task_source;

pub(in crate::autonomous_sim) use task_source::PreparedTaskProgress;

#[path = "stopped_memory_source.rs"]
pub(super) mod stopped;
