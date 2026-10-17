//! Current complete Task-source recapture on the existing ordinary query worker.
use super::{LookupError, SourceCapture, check_deadline, current_file, digest, private_directory};
use kinetra_core::{
    MemoryRecord, MemoryScope, MemorySource, MemorySourceKind, MemorySourceReference,
    MemorySourceStatus,
};
use std::{os::unix::fs::MetadataExt, path::Path, time::Instant};

pub(super) enum CapturedSource {
    World(Box<SourceCapture>),
    Task(Box<kinetra_agent::MemoryTaskProjection>),
    Progress(Box<ProgressCapture>),
    Knowledge(Box<kinetra_agent::MemoryKnowledgeProjection>),
}
impl CapturedSource {
    pub(super) fn capture(
        directory: &Path,
        scope: MemoryScope,
        reference: &MemorySourceReference,
        deadline: Option<Instant>,
    ) -> Result<Self, LookupError> {
        match reference.kind() {
            MemorySourceKind::Episode { .. } => {
                super::capture(directory, scope, reference, deadline)
                    .map(|v| Self::World(Box::new(v)))
            }
            MemorySourceKind::Task => {
                let bytes = task_bytes(directory, scope, reference, deadline)?;
                if bytes.starts_with(kinetra_protocol::KNOWLEDGE_ARCHIVE_MAGIC) {
                    let facts = super::setup::build(
                        "complete attributed knowledge source",
                        kinetra_agent::AgentMemoryKnowledgeReader::new(*reference).decode(&bytes),
                    )
                    .map_err(LookupError::Decode)?;
                    check_deadline(deadline)?;
                    return Ok(Self::Knowledge(Box::new(facts)));
                }
                if bytes.starts_with(kinetra_protocol::TASK_PROGRESS_ARCHIVE_MAGIC) {
                    let archive = super::setup::build(
                        "complete current progress envelope",
                        kinetra_protocol::TaskProgressArchive::<4096, 256, 1>::decode(&bytes),
                    )
                    .map_err(LookupError::Decode)?;
                    let original = archive.task().origin().clone();
                    let root = super::setup::build(
                        "complete current progress root bytes",
                        original.encode(),
                    )
                    .map_err(LookupError::Decode)?;
                    let facts = crate::autonomous_sim::transition_replay::progress_source(
                        reference, &original, &bytes,
                    )
                    .map_err(LookupError::Decode)?;
                    check_deadline(deadline)?;
                    return Ok(Self::Progress(Box::new(ProgressCapture { root, facts })));
                }
                super::setup::build(
                    "complete original Task source",
                    kinetra_agent::AgentMemoryTaskReader::new(*reference).decode(&bytes),
                )
                .map(|v| Self::Task(Box::new(v)))
                .map_err(LookupError::Decode)
            }
        }
    }
    pub(super) fn recheck(
        &self,
        directory: &Path,
        source: &MemorySourceReference,
        deadline: Instant,
    ) -> Result<(), LookupError> {
        match self {
            Self::World(captured) => captured.recheck(directory, source, deadline),
            Self::Task(_) | Self::Progress(_) | Self::Knowledge(_) => {
                task_bytes(directory, source.scope(), source, Some(deadline)).map(|_| ())
            }
        }
    }
}
impl MemorySource for CapturedSource {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        match self {
            Self::World(c) => c.facts.inspect(source, record),
            Self::Task(c) => c.inspect(source, record),
            Self::Knowledge(c) => c.inspect(source, record),
            Self::Progress(c) => c.facts.inspect(source, record),
        }
    }
    fn world_selection(
        &self,
        source: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> Option<kinetra_core::WorldEntitySelection> {
        match self {
            Self::World(c) => c.facts.world_selection(source, record),
            Self::Task(_) | Self::Progress(_) | Self::Knowledge(_) => None,
        }
    }
}
fn task_bytes(
    directory: &Path,
    scope: MemoryScope,
    reference: &MemorySourceReference,
    deadline: Option<Instant>,
) -> Result<Vec<u8>, LookupError> {
    check_deadline(deadline)?;
    if reference.scope() != scope || reference.kind() != MemorySourceKind::Task {
        return Err(LookupError::Association);
    }
    let before = private_directory(directory)?;
    let stem = super::super::sources::stem(reference.digest()).map_err(LookupError::Decode)?;
    let bytes = current_file(
        directory,
        &format!("source-{stem}.task.pb"),
        kinetra_protocol::MAX_TASK_PROGRESS_ARCHIVE_BYTES,
        before.uid(),
        deadline,
    )?;
    let current_digest = if bytes.starts_with(kinetra_protocol::TASK_PROGRESS_ARCHIVE_MAGIC) {
        super::setup::build(
            "whole current progress source fingerprint",
            kinetra_protocol::TaskProgressArchive::<4096, 256, 1>::original_bytes_digest(
                &mut bytes.as_slice(),
            ),
        )
        .map_err(LookupError::Decode)?
    } else {
        digest(&bytes)?
    };
    if current_digest != reference.digest() {
        return Err(LookupError::Association);
    }
    let after = private_directory(directory)?;
    if before.dev() != after.dev() || before.ino() != after.ino() || before.uid() != after.uid() {
        return Err(LookupError::Unsafe);
    }
    check_deadline(deadline)?;
    Ok(bytes)
}

/// Each source is independently decoded/replayed after its pinned whole digest matches.
/// Comparing the first/current complete roots makes the first source the independent anchor.
pub(super) struct ProgressCapture {
    root: Vec<u8>,
    facts: kinetra_agent::MemoryTaskProjection,
}
impl CapturedSource {
    pub(super) fn inspect_progress_pair(
        &self,
        current: &Self,
        source: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> MemorySourceStatus {
        if let (Self::Knowledge(first), Self::Knowledge(latest)) = (self, current) {
            return latest
                .with_anchor(first)
                .map_or(MemorySourceStatus::Corrupt, |joined| {
                    joined.inspect(source, record)
                });
        }
        let (Self::Progress(first), Self::Progress(latest)) = (self, current) else {
            return MemorySourceStatus::Corrupt;
        };
        if first.root != latest.root {
            return MemorySourceStatus::Corrupt;
        }
        latest
            .facts
            .extend_world_history(&first.facts)
            .map_or(MemorySourceStatus::Corrupt, |joined| {
                joined.inspect(source, record)
            })
    }
}

/// Immutable proof from the trusted publisher's complete cold replay; no availability promise.
#[derive(Clone)]
pub(in crate::autonomous_sim) struct PreparedTaskProgress {
    reference: MemorySourceReference,
    capture: std::sync::Arc<CapturedSource>,
}
impl PreparedTaskProgress {
    pub(in crate::autonomous_sim::evidence::memory_export) fn new(
        origin: &kinetra_protocol::TaskOriginArchive,
        reference: &MemorySourceReference,
        facts: kinetra_agent::MemoryTaskProjection,
        record: &MemoryRecord,
    ) -> Result<Self, super::OwnerError> {
        if reference.task() != origin.declaration().identity()
            || reference.kind() != MemorySourceKind::Task
            || facts.inspect(reference, record) != MemorySourceStatus::Verified
        {
            return Err(super::OwnerError::Scope);
        }
        let root = super::setup::build("prepared complete original root", origin.encode())?;
        Ok(Self {
            reference: *reference,
            capture: std::sync::Arc::new(CapturedSource::Progress(Box::new(ProgressCapture {
                root,
                facts,
            }))),
        })
    }
    pub(super) fn reference(&self) -> MemorySourceReference {
        self.reference
    }
    pub(super) fn capture(&self) -> std::sync::Arc<CapturedSource> {
        std::sync::Arc::clone(&self.capture)
    }
}
