//! Immutable original source registration under the existing repository's sole writer.
use super::super::{OwnerError, setup};
use kinetra_core::{MemoryRecord, MemoryRevision, MemorySnapshot};
use kinetra_protocol::{MemoryArchive, TaskOriginArchive};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};

pub(super) const BINDING_BODY: &str =
    "Original World source association; no physical outcome asserted.";

pub(super) fn stem(digest: [u8; 32]) -> Result<String, OwnerError> {
    use std::fmt::Write as _;
    let mut stem = String::with_capacity(64);
    for byte in digest {
        setup::build(
            "finite original source filename",
            write!(&mut stem, "{byte:02x}"),
        )?;
    }
    Ok(stem)
}

/// Three files per finite registered source, plus bounded store bookkeeping.
pub(super) const MAX_SOURCE_DIRECTORY_ENTRIES: usize =
    kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS * 3 + 2;

pub(super) fn publish(
    directory: &Path,
    origin: &TaskOriginArchive,
    record: &MemoryRecord,
    world: &[u8],
) -> Result<(), OwnerError> {
    let uid = validate_directory(directory, 3)?;
    publish_world(directory, origin, record, world, uid)
}
pub(super) fn validate_directory(directory: &Path, files: usize) -> Result<u32, OwnerError> {
    if directory
        .canonicalize()
        .map_err(|error| OwnerError::Setup {
            stage: "source directory",
            source: Box::new(error),
        })?
        != directory
    {
        return Err(OwnerError::Scope);
    }
    let metadata = setup::build("private source directory", fs::symlink_metadata(directory))?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o777 != 0o700 {
        return Err(OwnerError::Scope);
    }
    let entries = setup::build("bounded source catalog", fs::read_dir(directory))?;
    let mut count = 0;
    for entry in entries.take(MAX_SOURCE_DIRECTORY_ENTRIES + 1) {
        setup::build("source catalog entry", entry)?;
        count += 1;
    }
    if count > MAX_SOURCE_DIRECTORY_ENTRIES - files {
        return Err(OwnerError::Scope);
    }
    Ok(metadata.uid())
}
fn publish_world(
    directory: &Path,
    origin: &TaskOriginArchive,
    record: &MemoryRecord,
    world: &[u8],
    uid: u32,
) -> Result<(), OwnerError> {
    if record.sources().len() != 1 || record.sources()[0].task() != origin.declaration().identity()
    {
        return Err(OwnerError::Scope);
    }
    let source = record.sources()[0];
    let kinetra_core::MemorySourceKind::Episode { execution, .. } = source.kind() else {
        return Err(OwnerError::Scope);
    };
    let digest = source.digest();
    let stem = stem(digest)?;
    // Retain only association metadata, never a second copy of deletable Memory prose.
    // Source registration does not assert a physical outcome; replay must establish it.
    let binding = setup::build(
        "original source binding metadata",
        MemoryRecord::new(
            setup::build(
                "original source execution identity",
                kinetra_core::MemoryId::new(execution.as_u128()),
            )?,
            MemoryRevision::FIRST,
            record.scope(),
            kinetra_core::MemoryKind::Experience,
            source.recorded_at(),
            record.retention(),
            kinetra_core::MemoryEvidence::UnknownRecording,
            record.conditions(),
            BINDING_BODY,
            &["source-binding-v1"],
            record.sources(),
        ),
    )?;
    let memory = MemoryArchive::new(setup::build(
        "independent source association",
        MemorySnapshot::new(
            record.scope(),
            MemoryRevision::FIRST,
            std::slice::from_ref(&binding),
            &[],
        ),
    )?);
    let association = setup::build("complete source association", memory.encode())?;
    let root = setup::build("independent source task origin", origin.encode())?;
    immutable_file(directory, &format!("source-{stem}.world.pb"), world, uid)?;
    immutable_file(directory, &format!("source-{stem}.origin.pb"), &root, uid)?;
    immutable_file(
        directory,
        &format!("source-{stem}.binding.pb"),
        &association,
        uid,
    )?;
    setup::build(
        "source registration directory sync",
        File::open(directory).and_then(|file| file.sync_all()),
    )?;
    Ok(())
}
/// The original declaration is its own source; no second copy of Memory prose is retained.
pub(super) fn publish_task(
    directory: &Path,
    origin: &TaskOriginArchive,
    reference: &kinetra_core::MemorySourceReference,
) -> Result<(), OwnerError> {
    let uid = validate_directory(directory, 1)?;
    let bytes = setup::build("complete original Task bytes", origin.encode())?;
    setup::build(
        "independent original Task projection",
        kinetra_agent::AgentMemoryTaskReader::new(*reference).decode(&bytes),
    )?;
    let stem = stem(reference.digest())?;
    immutable_file(directory, &format!("source-{stem}.task.pb"), &bytes, uid)?;
    setup::build(
        "Task source directory sync",
        File::open(directory).and_then(|f| f.sync_all()),
    )?;
    Ok(())
}
pub(super) fn immutable_file(
    directory: &Path,
    name: &str,
    bytes: &[u8],
    uid: u32,
) -> Result<(), OwnerError> {
    let path = directory.join(name);
    match fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut file = setup::build(
                "exclusive original source publication",
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path),
            )?;
            setup::build("complete original source write", file.write_all(bytes))?;
            setup::build("original source sync", file.sync_all())?;
            drop(file);
        }
        Err(error) => {
            return Err(OwnerError::Setup {
                stage: "source association metadata",
                source: Box::new(error),
            });
        }
    }
    let before = setup::build("cold original source metadata", fs::symlink_metadata(&path))?;
    if !before.is_file()
        || before.nlink() != 1
        || before.uid() != uid
        || before.permissions().mode() & 0o777 != 0o600
        || before.len() != bytes.len() as u64
    {
        return Err(OwnerError::Scope);
    }
    let file = setup::build("cold original source reopen", File::open(&path))?;
    let opened = setup::build("opened original source identity", file.metadata())?;
    if before.dev() != opened.dev() || before.ino() != opened.ino() {
        return Err(OwnerError::Scope);
    }
    let mut cold = Vec::with_capacity(bytes.len());
    setup::build(
        "complete original source cold read",
        file.take(bytes.len() as u64 + 1).read_to_end(&mut cold),
    )?;
    let after = setup::build(
        "current original source identity",
        fs::symlink_metadata(&path),
    )?;
    if before.dev() != after.dev()
        || before.ino() != after.ino()
        || before.uid() != after.uid()
        || after.nlink() != 1
        || after.permissions().mode() & 0o777 != 0o600
        || cold != bytes
    {
        return Err(OwnerError::Scope);
    }
    Ok(())
}

/// A complete progress source, independently replayed before and after registration.
pub(super) fn publish_progress(
    directory: &Path,
    reference: &kinetra_core::MemorySourceReference,
    bytes: &[u8],
) -> Result<(), OwnerError> {
    let uid = validate_directory(directory, 1)?;
    let stem = stem(reference.digest())?;
    immutable_file(directory, &format!("source-{stem}.task.pb"), bytes, uid)?;
    setup::build(
        "progress source directory sync",
        File::open(directory).and_then(|f| f.sync_all()),
    )
}

/// Publishes an immutable complete attributed assertion source, never a physical fact.
pub(super) fn publish_knowledge(
    directory: &Path,
    bytes: &[u8],
    reference: &kinetra_core::MemorySourceReference,
) -> Result<(), OwnerError> {
    let uid = validate_directory(directory, 1)?;
    setup::build(
        "original complete knowledge source",
        kinetra_agent::AgentMemoryKnowledgeReader::new(*reference).decode(bytes),
    )?;
    let stem = stem(reference.digest())?;
    immutable_file(directory, &format!("source-{stem}.task.pb"), bytes, uid)?;
    setup::build(
        "knowledge source directory sync",
        File::open(directory).and_then(|f| f.sync_all()),
    )?;
    Ok(())
}
