//! Explicit operator-only cold correction; no Agent/model/control/device ownership.
use super::{lookup, sources};
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_agent::{
    AgentMemoryWorldEpisodeReader, MemoryEpisodeBinding, MemoryEpisodeProjection,
    MemoryWorldEpisodeBinding,
};
use kinetra_core::{
    MemoryConditions, MemoryId, MemoryRevision, MemoryScope, MemorySourceKind,
    MemorySourceReference, StateVersion,
};
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_protocol::{TaskOriginArchive, WorldEpisodeArchive};
use std::{ffi::OsString, fs, os::unix::fs::MetadataExt, path::PathBuf};
fn identity(raw: &std::ffi::OsStr) -> Result<u128, OwnerError> {
    let raw = raw.to_str().ok_or(OwnerError::Scope)?;
    if raw.len() != 32
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    u128::from_str_radix(raw, 16).map_err(|_| OwnerError::Scope)
}
fn revision(raw: &std::ffi::OsStr) -> Result<MemoryRevision, OwnerError> {
    let raw = raw.to_str().ok_or(OwnerError::Scope)?;
    let value = raw.parse::<u64>().map_err(|_| OwnerError::Scope)?;
    if raw != value.to_string() {
        return Err(OwnerError::Scope);
    }
    setup::build("operator expected revision", MemoryRevision::new(value))
}
struct Input {
    repository: PathBuf,
    robot: kinetra_core::RobotId,
    memory: MemoryId,
    expected: MemoryRevision,
    origin: PathBuf,
    world: PathBuf,
}
impl Input {
    fn parse(args: impl Iterator<Item = OsString>) -> Result<Self, OwnerError> {
        let args: Vec<_> = args.take(7).collect();
        if args.len() != 6 {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            repository: PathBuf::from(&args[0]),
            robot: setup::build(
                "operator correction robot",
                kinetra_core::RobotId::new(identity(&args[1])?),
            )?,
            memory: setup::build(
                "operator correction memory",
                MemoryId::new(identity(&args[2])?),
            )?,
            expected: revision(&args[3])?,
            origin: PathBuf::from(&args[4]),
            world: PathBuf::from(&args[5]),
        })
    }
}
struct Removal {
    repository: PathBuf,
    scope: MemoryScope,
    memory: MemoryId,
    expected: MemoryRevision,
    origin_path: PathBuf,
    origin_bytes: Vec<u8>,
}
impl Removal {
    fn parse(args: impl Iterator<Item = OsString>) -> Result<Self, OwnerError> {
        let args: Vec<_> = args.take(6).collect();
        if args.len() != 5 {
            return Err(OwnerError::Scope);
        }
        let origin_path = PathBuf::from(&args[4]);
        let origin_bytes = read(
            &origin_path,
            kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
        )?;
        let origin = setup::build(
            "independent removal scope root",
            TaskOriginArchive::decode(&origin_bytes),
        )?;
        let robot = setup::build(
            "operator removal robot",
            kinetra_core::RobotId::new(identity(&args[1])?),
        )?;
        Ok(Self {
            repository: PathBuf::from(&args[0]),
            scope: setup::build(
                "operator removal scope",
                MemoryScope::new(origin.declaration().identity().principal(), robot),
            )?,
            memory: setup::build(
                "operator removal memory",
                MemoryId::new(identity(&args[2])?),
            )?,
            expected: revision(&args[3])?,
            origin_path,
            origin_bytes,
        })
    }
}
/// Explicit ordinary administrative deletion. Removes only the current Memory body;
/// original physical sources and already delivered historical queries remain unchanged.
/// The original expected revision, sole writer, bounded tombstone and atomic publication apply.
pub(crate) fn remove(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Removal::parse(args)?;
    let mut store = setup::build(
        "sole removal writer",
        MemoryArchiveStore::open(&input.repository, input.scope),
    )?;
    let current = setup::build("original removal warehouse", store.load())?;
    let before = store.committed().ok_or(OwnerError::Scope)?;
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&current);
    let removed_at = super::retention_now()?.anchor();
    let removed = setup::build(
        "exact revision removal",
        index.remove(input.memory, input.expected, removed_at),
    )?;
    let next = setup::build("complete bounded removal snapshot", index.snapshot())?;
    if read(
        &input.origin_path,
        kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
    )? != input.origin_bytes
    {
        return Err(OwnerError::Scope);
    }
    let commit = setup::build(
        "atomic tombstone publication",
        store.publish(current.generation(), &next),
    )?;
    if setup::build("cold committed tombstone", store.load())? != next {
        return Err(OwnerError::Scope);
    }
    let published = super::retention_now()?.anchor();
    let deletion = next
        .tombstones()
        .iter()
        .find(|t| t.id() == input.memory)
        .ok_or(OwnerError::Scope)?;
    Ok(serde_json::json!({"committed":true,"operation":"remove","causal_id":format!("{:032x}",published.as_nanos()),
        "published_at":{"clock":"realtime","epoch":1,"nanos":published.as_nanos()},
        "removed_at":{"clock":"realtime","epoch":1,"nanos":deletion.removed_at().as_nanos()},
        "memory_id":format!("{:032x}",removed.id().get()),"expected_revision":input.expected.get(),"revision":deletion.revision().get(),
        "previous_generation":before.generation().get(),"generation":commit.generation().get(),
        "previous_archive_sha256":before.sha256(),"archive_sha256":commit.sha256(),
        "execution_authority":false,"new_execution":false}).to_string())
}
pub(super) fn read(path: &std::path::Path, maximum: usize) -> Result<Vec<u8>, OwnerError> {
    if !path.is_absolute() {
        return Err(OwnerError::Scope);
    }
    let parent = path.parent().ok_or(OwnerError::Scope)?;
    let metadata = setup::build("operator source directory", fs::symlink_metadata(parent))?;
    if !metadata.is_dir() || metadata.mode() & 0o777 != 0o700 {
        return Err(OwnerError::Scope);
    }
    let uid = metadata.uid();
    if setup::build("canonical operator source directory", parent.canonicalize())? != parent {
        return Err(OwnerError::Scope);
    }
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or(OwnerError::Scope)?;
    setup::build(
        "complete current operator source",
        lookup::current_file(parent, name, maximum, uid, None),
    )
}
struct NewSource {
    origin: TaskOriginArchive,
    world: Vec<u8>,
    origin_bytes: Vec<u8>,
    facts: MemoryEpisodeProjection,
}
impl NewSource {
    fn capture(input: &Input) -> Result<Self, OwnerError> {
        let origin_bytes = read(
            &input.origin,
            kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
        )?;
        let origin = setup::build(
            "new source original root",
            TaskOriginArchive::decode(&origin_bytes),
        )?;
        let scope = setup::build(
            "operator correction scope",
            MemoryScope::new(origin.declaration().identity().principal(), input.robot),
        )?;
        let world = read(
            &input.world,
            kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
        )?;
        let (archive, digest) = setup::build(
            "complete new World source",
            WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&world),
        )?;
        let execution = archive.execution();
        let reference = setup::build(
            "new original source reference",
            MemorySourceReference::new(
                scope,
                origin.declaration().identity(),
                MemorySourceKind::Episode {
                    episode: execution.episode_id(),
                    execution: execution.execution_id(),
                },
                digest,
                StateVersion::new(kinetra_protocol::WORLD_EPISODE_ARCHIVE_VERSION.into()),
                execution
                    .events()
                    .last()
                    .ok_or(OwnerError::Scope)?
                    .recorded_at(),
            ),
        )?;
        let (_, profile, _) = setup::replay_context(origin.declaration())?;
        if profile.control_frame() != origin.home().state().pose().frame() {
            return Err(OwnerError::Scope);
        }
        let conditions = setup::build(
            "commissioned Sim correction profile",
            MemoryConditions::new(
                StateVersion::new(1),
                kinetra_core::SkillRevision::new(1).map_err(|_| OwnerError::Scope)?,
            ),
        )?;
        let binding = setup::build(
            "independent new correction binding",
            MemoryEpisodeBinding::new(
                reference,
                origin.runtime_id(),
                origin.generation(),
                conditions,
                origin.home().state().device_id(),
                setup::verifier()?,
            ),
        )?;
        let facts = setup::build(
            "independent new World and physical replay",
            AgentMemoryWorldEpisodeReader::new(setup::build(
                "new World profile",
                MemoryWorldEpisodeBinding::new(binding, profile),
            )?)
            .decode::<4096, 256, 1>(&world),
        )?;
        Ok(Self {
            origin,
            world,
            origin_bytes,
            facts,
        })
    }
    fn recheck(&self, input: &Input) -> Result<(), OwnerError> {
        if read(
            &input.origin,
            kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
        )? != self.origin_bytes
            || read(
                &input.world,
                kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
            )? != self.world
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
}
/// Explicit cold administrative entry. Returns a recordable timestamped causal commit receipt.
/// No model tool routes here. Snapshot/source validation precedes atomic warehouse publication;
/// new source registration can remain after failure, but is not a Memory commit.
pub(crate) fn run(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Input::parse(args)?;
    let new = NewSource::capture(&input)?;
    let scope = new.facts.source().scope();
    let mut store = setup::build(
        "sole correction writer",
        MemoryArchiveStore::open(&input.repository, scope),
    )?;
    let current = setup::build("original current correction warehouse", store.load())?;
    let before = store.committed().ok_or(OwnerError::Scope)?;
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&current);
    let original = index.record(input.memory).ok_or(OwnerError::Scope)?.clone();
    if original.revision() != input.expected || original.sources().len() != 1 {
        return Err(OwnerError::Scope);
    }
    let old = setup::build(
        "current original correction source",
        lookup::capture(&input.repository, scope, &original.sources()[0], None),
    )?;
    let replacement = setup::build(
        "source verified World correction candidate",
        new.facts
            .corrected_world_record(&old.facts, &original, input.expected),
    )?;
    setup::build(
        "exact expected correction revision",
        index.correct(input.expected, replacement.clone()),
    )?;
    let next = setup::build("complete next correction warehouse", index.snapshot())?;
    new.recheck(&input)?;
    sources::publish(&input.repository, &new.origin, &replacement, &new.world)?;
    let registered = setup::build(
        "new registered correction source",
        lookup::capture(&input.repository, scope, &replacement.sources()[0], None),
    )?;
    if kinetra_core::MemorySource::inspect(
        &registered.facts,
        &replacement.sources()[0],
        &replacement,
    ) != kinetra_core::MemorySourceStatus::Verified
    {
        return Err(OwnerError::Scope);
    }
    new.recheck(&input)?;
    recheck_source(&old, &input.repository, &original.sources()[0])?;
    recheck_source(&registered, &input.repository, &replacement.sources()[0])?;
    let commit = setup::build(
        "atomic source verified correction",
        store.publish(current.generation(), &next),
    )?;
    if setup::build("cold committed correction", store.load())? != next {
        return Err(OwnerError::Scope);
    }
    let at = setup::build(
        "committed correction receipt timestamp",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH),
    )?
    .as_nanos();
    Ok(serde_json::json!({"committed":true,"causal_id":format!("{at:032x}"),
        "published_at":{"clock":"realtime","epoch":1,"nanos":at},
        "memory_id":format!("{:032x}",original.id().get()),"expected_revision":input.expected.get(),
        "revision":replacement.revision().get(),"previous_generation":before.generation().get(),
        "generation":commit.generation().get(),"previous_archive_sha256":before.sha256(),
        "archive_sha256":commit.sha256(),"original_source":original.sources()[0].digest(),
        "new_source":replacement.sources()[0].digest(),"execution_authority":false,"new_execution":false}).to_string())
}

fn recheck_source(
    capture: &lookup::SourceCapture,
    repository: &std::path::Path,
    reference: &MemorySourceReference,
) -> Result<(), OwnerError> {
    capture
        .recheck(
            repository,
            reference,
            std::time::Instant::now() + std::time::Duration::from_millis(100),
        )
        .map_err(|error| OwnerError::Setup {
            stage: "current correction source before publication",
            source: Box::new(error),
        })
}
