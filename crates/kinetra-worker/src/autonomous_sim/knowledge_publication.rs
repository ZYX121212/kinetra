//! Explicit ordinary operator publication. No model tool, permission or device is created.
use super::{correction::read, sources};
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_agent::{AgentMemoryKnowledgeReader, MemoryKnowledgeProjection};
use kinetra_core::{
    MemoryRevision, MemoryScope, MemorySourceKind, MemorySourceReference, RobotId, StateVersion,
};
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_protocol::{
    KNOWLEDGE_ARCHIVE_VERSION, KnowledgeSourceArchive, MAX_KNOWLEDGE_ARCHIVE_BYTES,
    TaskOriginArchive,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
struct Input {
    repository: PathBuf,
    robot: RobotId,
    expected: Option<MemoryRevision>,
    current: PathBuf,
    first: PathBuf,
    root: PathBuf,
}
impl Input {
    fn parse(args: impl Iterator<Item = OsString>) -> Result<Self, OwnerError> {
        let args: Vec<_> = args.take(7).collect();
        if args.len() != 6 {
            return Err(OwnerError::Scope);
        }
        let robot = args[1].to_str().ok_or(OwnerError::Scope)?;
        if robot.len() != 32
            || !robot
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(OwnerError::Scope);
        }
        let robot = setup::build(
            "operator robot scope",
            RobotId::new(u128::from_str_radix(robot, 16).map_err(|_| OwnerError::Scope)?),
        )?;
        let raw = args[2].to_str().ok_or(OwnerError::Scope)?;
        let revision = raw.parse::<u64>().map_err(|_| OwnerError::Scope)?;
        if raw != revision.to_string() {
            return Err(OwnerError::Scope);
        }
        let expected = if revision == 0 {
            None
        } else {
            Some(setup::build(
                "exact old knowledge revision",
                MemoryRevision::new(revision),
            )?)
        };
        Ok(Self {
            repository: PathBuf::from(&args[0]),
            robot,
            expected,
            current: PathBuf::from(&args[3]),
            first: PathBuf::from(&args[4]),
            root: PathBuf::from(&args[5]),
        })
    }
}
struct Captured {
    bytes: Vec<u8>,
    archive: KnowledgeSourceArchive,
    reference: MemorySourceReference,
    facts: MemoryKnowledgeProjection,
}
impl Captured {
    fn open(path: &Path) -> Result<Self, OwnerError> {
        let bytes = read(path, MAX_KNOWLEDGE_ARCHIVE_BYTES)?;
        let (archive, digest) = setup::build(
            "complete knowledge source",
            KnowledgeSourceArchive::decode_with_digest(&bytes),
        )?;
        let (_, last) = archive.statements().last().ok_or(OwnerError::Scope)?;
        let reference = setup::build(
            "original knowledge metadata",
            MemorySourceReference::new(
                last.scope(),
                last.task(),
                MemorySourceKind::Task,
                digest,
                StateVersion::new(u64::from(KNOWLEDGE_ARCHIVE_VERSION)),
                last.recorded_at(),
            ),
        )?;
        let facts = setup::build(
            "complete original knowledge projection",
            AgentMemoryKnowledgeReader::new(reference).decode(&bytes),
        )?;
        Ok(Self {
            bytes,
            archive,
            reference,
            facts,
        })
    }
    fn recheck(&self, path: &Path) -> Result<(), OwnerError> {
        if read(path, MAX_KNOWLEDGE_ARCHIVE_BYTES)? != self.bytes {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
}
fn registered(directory: &Path, reference: &MemorySourceReference) -> Result<PathBuf, OwnerError> {
    Ok(directory.join(format!(
        "source-{}.task.pb",
        sources::stem(reference.digest())?
    )))
}
/// Publishes an explicitly supplied assertion source into an existing private warehouse.
/// Arguments: repository, robot32, expected revision (0 insert), current source,
/// original first source, independently selected current Task root. Files must be private.
/// No missing warehouse or old source is created as a fallback.
pub(crate) fn publish(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Input::parse(args)?;
    let root_bytes = read(&input.root, kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES)?;
    let root = setup::build(
        "independent operator Task root",
        TaskOriginArchive::decode(&root_bytes),
    )?;
    let current = Captured::open(&input.current)?;
    let first = Captured::open(&input.first)?;
    if current
        .archive
        .statements()
        .last()
        .ok_or(OwnerError::Scope)?
        .0
        != root.declaration()
        || current.reference.scope()
            != setup::build(
                "independent operator scope",
                MemoryScope::new(root.declaration().identity().principal(), input.robot),
            )?
        || first.archive.revision() != MemoryRevision::FIRST
    {
        return Err(OwnerError::Scope);
    }
    let facts = setup::build(
        "independent first/current knowledge anchor",
        current.facts.with_anchor(&first.facts),
    )?;
    let mut store = setup::build(
        "sole existing knowledge writer",
        MemoryArchiveStore::open(&input.repository, current.reference.scope()),
    )?;
    let snapshot = setup::build("current knowledge warehouse", store.load())?;
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    let mut prior = None;
    let record = if let Some(expected) = input.expected {
        let original = index
            .record(current.archive.id())
            .ok_or(OwnerError::Scope)?;
        if original.revision() != expected {
            return Err(OwnerError::Scope);
        }
        let reference = original.sources().last().ok_or(OwnerError::Scope)?;
        let captured = Captured::open(&registered(&input.repository, reference)?)?;
        if captured.reference != *reference {
            return Err(OwnerError::Scope);
        }
        let previous = setup::build(
            "original current-source anchor",
            captured.facts.with_anchor(&first.facts),
        )?;
        let next = setup::build(
            "exact complete knowledge correction",
            facts.correct(&previous, original),
        )?;
        setup::build(
            "old first-source still present",
            Captured::open(&registered(&input.repository, &first.reference)?),
        )?;
        prior = Some(captured);
        setup::build(
            "expected knowledge revision",
            index.correct(expected, next.clone()),
        )?;
        next
    } else {
        if current.archive.revision() != MemoryRevision::FIRST || current.bytes != first.bytes {
            return Err(OwnerError::Scope);
        }
        let record = setup::build("first attributed knowledge", facts.record())?;
        setup::build(
            "new immutable knowledge identity",
            index.insert(record.clone()),
        )?;
        record
    };
    let next = setup::build("bounded complete warehouse", index.snapshot())?;
    current.recheck(&input.current)?;
    first.recheck(&input.first)?;
    if read(&input.root, kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES)? != root_bytes {
        return Err(OwnerError::Scope);
    }
    if let Some(previous) = &prior {
        previous.recheck(&registered(&input.repository, &previous.reference)?)?;
        first.recheck(&registered(&input.repository, &first.reference)?)?;
    }
    sources::publish_knowledge(&input.repository, &first.bytes, &first.reference)?;
    sources::publish_knowledge(&input.repository, &current.bytes, &current.reference)?;
    let commit = setup::build(
        "atomic knowledge publication",
        store.publish(snapshot.generation(), &next),
    )?;
    Ok(format!(
        "knowledge publication committed=true id={:032x} revision={} generation={} evidence={:?} historical_only=true physical_truth=false execution_authority=false",
        record.id().get(),
        record.revision().get(),
        commit.generation().get(),
        record.evidence()
    ))
}
