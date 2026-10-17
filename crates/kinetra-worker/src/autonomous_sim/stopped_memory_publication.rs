//! Explicit ordinary operator publication; existing warehouse only, no model write tool.
use super::{lookup, retention_now};
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_agent::AgentMemoryEpisodeReader;
use kinetra_core::{
    DeviceId, MemoryId, MemoryRevision, MemoryScope, MemorySource, MemorySourceKind,
    MemorySourceStatus, PrincipalId, RobotId, RuntimeGenerationId, RuntimeId,
};
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_protocol::MemoryArchive;
use kinetra_runtime::MemoryIndex;
use std::{
    ffi::OsString,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
struct Input {
    repository: PathBuf,
    scope: MemoryScope,
    expected: MemoryRevision,
    association: PathBuf,
    episode: PathBuf,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    device: DeviceId,
}
fn identity(raw: &OsString) -> Result<u128, OwnerError> {
    let text = raw.to_str().ok_or(OwnerError::Scope)?;
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    let value = u128::from_str_radix(text, 16).map_err(|_| OwnerError::Scope)?;
    if value == 0 {
        return Err(OwnerError::Scope);
    }
    Ok(value)
}
impl Input {
    fn parse(args: impl Iterator<Item = OsString>) -> Result<Self, OwnerError> {
        let args: Vec<_> = args.take(10).collect();
        let [
            repo,
            principal,
            robot,
            expected,
            association,
            episode,
            runtime,
            generation,
            device,
        ] = args.as_slice()
        else {
            return Err(OwnerError::Scope);
        };
        let text = expected.to_str().ok_or(OwnerError::Scope)?;
        let value = text.parse::<u64>().map_err(|_| OwnerError::Scope)?;
        if text != value.to_string() {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            repository: repo.into(),
            scope: setup::build(
                "operator stopped scope",
                MemoryScope::new(
                    PrincipalId::from_u128(identity(principal)?),
                    setup::build("logical robot", RobotId::new(identity(robot)?))?,
                ),
            )?,
            expected: setup::build("exact generation", MemoryRevision::new(value))?,
            association: association.into(),
            episode: episode.into(),
            runtime: RuntimeId::new(identity(runtime)?).ok_or(OwnerError::Scope)?,
            generation: RuntimeGenerationId::new(identity(generation)?).ok_or(OwnerError::Scope)?,
            device: DeviceId::from_u128(identity(device)?),
        })
    }
}
fn read(path: &Path, maximum: usize, uid: u32) -> Result<Vec<u8>, OwnerError> {
    if !path.is_absolute() || setup::build("canonical original path", path.canonicalize())? != path
    {
        return Err(OwnerError::Scope);
    }
    let parent = path.parent().ok_or(OwnerError::Scope)?;
    let meta = lookup::private_directory(parent).map_err(|e| OwnerError::Setup {
        stage: "private original input",
        source: Box::new(e),
    })?;
    if meta.uid() != uid {
        return Err(OwnerError::Scope);
    }
    lookup::current_file(
        parent,
        path.file_name()
            .and_then(|s| s.to_str())
            .ok_or(OwnerError::Scope)?,
        maximum,
        uid,
        None,
    )
    .map_err(|e| OwnerError::Setup {
        stage: "original stopped bytes",
        source: Box::new(e),
    })
}
/// Explicit existing-repository compare-and-set; origin metadata is selected by the operator.
pub(crate) fn run(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Input::parse(args)?;
    let mut store = setup::build(
        "existing stopped warehouse",
        MemoryArchiveStore::open(&input.repository, input.scope),
    )?;
    let initial = setup::build("current stopped snapshot", store.load())?;
    if initial.generation() != input.expected {
        return Err(OwnerError::Scope);
    }
    require_no_pending(&input.repository)?;
    let meta = lookup::private_directory(&input.repository).map_err(|e| OwnerError::Setup {
        stage: "original stopped repository",
        source: Box::new(e),
    })?;
    let binding = read(
        &input.association,
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        meta.uid(),
    )?;
    let association = setup::build(
        "independent stopped association",
        MemoryArchive::decode(&binding),
    )?;
    let [associated] = association.snapshot().records() else {
        return Err(OwnerError::Scope);
    };
    let [source] = associated.sources() else {
        return Err(OwnerError::Scope);
    };
    let conditions = lookup::stopped::association(association.snapshot(), input.scope, source)?;
    let root = lookup::stopped::Root::new(input.runtime, input.generation, input.device, [0; 32]);
    let bytes = read(
        &input.episode,
        kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES,
        meta.uid(),
    )?;
    let facts = setup::build(
        "original stopped verification",
        AgentMemoryEpisodeReader::new(root.binding(source, conditions)?)
            .decode_stopped_motion::<4096, 1>(&bytes),
    )?;
    let MemorySourceKind::Episode { execution, .. } = source.kind() else {
        return Err(OwnerError::Scope);
    };
    let retention = retention_now()?;
    let record = setup::build(
        "stopped experience record",
        facts.record(
            setup::build(
                "original execution memory id",
                MemoryId::new(execution.as_u128()),
            )?,
            MemoryRevision::FIRST,
            source.recorded_at(),
            retention,
        ),
    )?;
    let mut index = MemoryIndex::from_snapshot(&initial);
    setup::build("finite stopped insertion", index.insert(record.clone()))?;
    let snapshot = setup::build("complete stopped snapshot", index.snapshot())?;
    if read(
        &input.association,
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        meta.uid(),
    )? != binding
        || read(
            &input.episode,
            kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES,
            meta.uid(),
        )? != bytes
    {
        return Err(OwnerError::Scope);
    }
    lookup::stopped::publish(
        &input.repository,
        &record,
        &bytes,
        input.runtime,
        input.generation,
        input.device,
    )?;
    let captured = lookup::capture(&input.repository, input.scope, source, None).map_err(|e| {
        OwnerError::Setup {
            stage: "cold registered stopped source",
            source: Box::new(e),
        }
    })?;
    if captured.facts.inspect(source, &record) != MemorySourceStatus::Verified {
        return Err(OwnerError::Scope);
    }
    let commit = setup::build(
        "atomic stopped publication",
        store.publish(input.expected, &snapshot),
    )?;
    if setup::build("cold stopped snapshot", store.load())? != snapshot {
        return Err(OwnerError::Scope);
    }
    Ok(serde_json::json!({"operation":"publish-stopped","committed":true,"previous_generation":input.expected.get(),"generation":commit.generation().get(),"archive_sha256":commit.sha256(),"memory_id":format!("{:032x}",record.id().get()),"original_task":format!("{:032x}",source.task().id().as_u128()),"original_recorded_at_nanos":source.recorded_at().as_nanos(),"committed_at_nanos":retention.anchor().as_nanos(),"causal_id":format!("{:032x}",retention.anchor().as_nanos()),"historical_only":true,"execution_authority":false,"new_execution":false}).to_string())
}

fn require_no_pending(repository: &Path) -> Result<(), OwnerError> {
    for name in [".memory.pending", ".memory.knowledge-gc.pending"] {
        match std::fs::symlink_metadata(repository.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(OwnerError::Scope),
        }
    }
    Ok(())
}
