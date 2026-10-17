//! Original stopped-motion registration under the existing sole writer; never control IO.
use super::{LookupError, SourceCapture, check_deadline, current_file, digest, private_directory};
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_agent::{AgentMemoryEpisodeReader, MemoryEpisodeBinding};
use kinetra_core::{
    DeviceId, MemoryConditions, MemoryEvidence, MemoryId, MemoryKind, MemoryRecord, MemoryRevision,
    MemoryScope, MemorySnapshot, MemorySourceKind, MemorySourceReference, RuntimeGenerationId,
    RuntimeId,
};
use kinetra_protocol::MemoryArchive;
use std::{fs, os::unix::fs::MetadataExt, path::Path, time::Instant};
pub(in crate::autonomous_sim::evidence::memory_export) const BODY: &str =
    "Independent stopped motion source association; no physical facts asserted.";
pub(in crate::autonomous_sim::evidence::memory_export) const TAG: &str =
    "stopped-source-binding-v1";
const ROOT_MAX: usize = 4096;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    World,
    Stopped,
}
impl Format {
    pub(super) fn components(self) -> (&'static str, usize, &'static str, usize) {
        match self {
            Self::World => (
                "origin",
                kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES,
                "world",
                kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
            ),
            Self::Stopped => (
                "stopped-root",
                ROOT_MAX,
                "stopped",
                kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES,
            ),
        }
    }
}
pub(in crate::autonomous_sim::evidence::memory_export) struct Root {
    version: u32,
    runtime: [u8; 16],
    generation: [u8; 16],
    device: [u8; 16],
    binding_digest: [u8; 32],
}
impl Root {
    pub(in crate::autonomous_sim::evidence::memory_export) fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        device: DeviceId,
        binding_digest: [u8; 32],
    ) -> Self {
        Self {
            version: 1,
            runtime: runtime.as_u128().to_be_bytes(),
            generation: generation.as_u128().to_be_bytes(),
            device: device.as_u128().to_be_bytes(),
            binding_digest,
        }
    }
    fn encode(&self) -> Result<Vec<u8>, OwnerError> {
        setup::build(
            "canonical stopped root",
            serde_json::to_vec(&serde_json::json!({
            "version":self.version,"runtime":self.runtime,"generation":self.generation,
            "device":self.device,"binding_digest":self.binding_digest})),
        )
    }
    fn decode(bytes: &[u8]) -> Result<Self, OwnerError> {
        let value: serde_json::Value =
            setup::build("stopped root JSON", serde_json::from_slice(bytes))?;
        if value.as_object().map(serde_json::Map::len) != Some(5)
            || value["version"].as_u64() != Some(1)
        {
            return Err(OwnerError::Scope);
        }
        let root = Self {
            version: 1,
            runtime: setup::build(
                "root runtime",
                serde_json::from_value(value["runtime"].clone()),
            )?,
            generation: setup::build(
                "root generation",
                serde_json::from_value(value["generation"].clone()),
            )?,
            device: setup::build(
                "root device",
                serde_json::from_value(value["device"].clone()),
            )?,
            binding_digest: setup::build(
                "root association digest",
                serde_json::from_value(value["binding_digest"].clone()),
            )?,
        };
        if root.encode()? != bytes {
            return Err(OwnerError::Scope);
        }
        Ok(root)
    }
    pub(in crate::autonomous_sim::evidence::memory_export) fn binding(
        &self,
        source: &MemorySourceReference,
        conditions: MemoryConditions,
    ) -> Result<MemoryEpisodeBinding, OwnerError> {
        if self.version != 1
            || conditions.body().get() != 1
            || u128::from_be_bytes(self.runtime) != source.task().id().as_u128()
            || u128::from_be_bytes(self.generation) != source.task().session().as_u128()
        {
            return Err(OwnerError::Scope);
        }
        setup::build(
            "independent local stopped Sim binding",
            MemoryEpisodeBinding::new(
                *source,
                RuntimeId::new(u128::from_be_bytes(self.runtime)).ok_or(OwnerError::Scope)?,
                RuntimeGenerationId::new(u128::from_be_bytes(self.generation))
                    .ok_or(OwnerError::Scope)?,
                conditions,
                DeviceId::from_u128(u128::from_be_bytes(self.device)),
                setup::verifier()?,
            ),
        )
    }
}
fn present(directory: &Path, name: &str) -> Result<bool, LookupError> {
    match fs::symlink_metadata(directory.join(name)) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(super::io_error(e)),
    }
}
pub(super) fn select(directory: &Path, stem: &str) -> Result<Format, LookupError> {
    let stopped = present(directory, &format!("source-{stem}.stopped-root.pb"))?;
    let payload = present(directory, &format!("source-{stem}.stopped.pb"))?;
    if stopped || payload {
        if present(directory, &format!("source-{stem}.origin.pb"))?
            || present(directory, &format!("source-{stem}.world.pb"))?
        {
            return Err(LookupError::Association);
        }
        if !stopped {
            return Err(LookupError::Missing);
        }
        return Ok(Format::Stopped);
    }
    Ok(Format::World)
}
pub(in crate::autonomous_sim::evidence::memory_export) fn association(
    snapshot: &MemorySnapshot,
    scope: MemoryScope,
    source: &MemorySourceReference,
) -> Result<MemoryConditions, OwnerError> {
    let [record] = snapshot.records() else {
        return Err(OwnerError::Scope);
    };
    let conditions = record.conditions().ok_or(OwnerError::Scope)?;
    if snapshot.scope() != scope
        || !snapshot.tombstones().is_empty()
        || snapshot.generation() != MemoryRevision::FIRST
        || record.scope() != scope
        || source.scope() != scope
        || record.sources() != [*source]
        || record.kind() != MemoryKind::Experience
        || record.evidence() != MemoryEvidence::UnknownRecording
        || record.revision() != MemoryRevision::FIRST
        || record.created_at() != source.recorded_at()
        || record.body() != BODY
        || record.tags().iter().map(AsRef::as_ref).collect::<Vec<_>>() != [TAG]
        || conditions.body().get() != 1
    {
        return Err(OwnerError::Scope);
    }
    Ok(conditions)
}
pub(super) fn capture(
    directory: &Path,
    scope: MemoryScope,
    source: &MemorySourceReference,
    stem: &str,
    before: &fs::Metadata,
    deadline: Option<Instant>,
) -> Result<SourceCapture, LookupError> {
    let binding = current_file(
        directory,
        &format!("source-{stem}.binding.pb"),
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        before.uid(),
        deadline,
    )?;
    let binding_digest = digest(&binding)?;
    let metadata = setup::build("stopped association", MemoryArchive::decode(&binding))
        .map_err(LookupError::Decode)?;
    let conditions =
        association(metadata.snapshot(), scope, source).map_err(LookupError::Decode)?;
    let MemorySourceKind::Episode { execution, .. } = source.kind() else {
        return Err(LookupError::Association);
    };
    if metadata.snapshot().records()[0].id().get() != execution.as_u128() {
        return Err(LookupError::Association);
    }
    let bytes = current_file(
        directory,
        &format!("source-{stem}.stopped-root.pb"),
        ROOT_MAX,
        before.uid(),
        deadline,
    )?;
    let origin_digest = digest(&bytes)?;
    let root = Root::decode(&bytes).map_err(LookupError::Decode)?;
    if root.binding_digest != binding_digest {
        return Err(LookupError::Association);
    }
    let reader = AgentMemoryEpisodeReader::new(
        root.binding(source, conditions)
            .map_err(LookupError::Decode)?,
    );
    let episode = current_file(
        directory,
        &format!("source-{stem}.stopped.pb"),
        kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES,
        before.uid(),
        deadline,
    )?;
    let facts = setup::build(
        "current stopped motion replay",
        reader.decode_stopped_motion::<4096, 1>(&episode),
    )
    .map_err(LookupError::Decode)?;
    let after = private_directory(directory)?;
    if before.dev() != after.dev() || before.ino() != after.ino() || before.uid() != after.uid() {
        return Err(LookupError::Unsafe);
    }
    check_deadline(deadline)?;
    Ok(SourceCapture {
        facts,
        binding_digest,
        origin_digest,
        format: Format::Stopped,
    })
}
pub(in crate::autonomous_sim::evidence::memory_export) fn publish(
    directory: &Path,
    record: &MemoryRecord,
    episode: &[u8],
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    device: DeviceId,
) -> Result<(), OwnerError> {
    let [source] = record.sources() else {
        return Err(OwnerError::Scope);
    };
    let MemorySourceKind::Episode { execution, .. } = source.kind() else {
        return Err(OwnerError::Scope);
    };
    let uid = super::super::sources::validate_directory(directory, 3)?;
    let stem = super::super::sources::stem(source.digest())?;
    for suffix in ["origin", "world"] {
        if present(directory, &format!("source-{stem}.{suffix}.pb")).map_err(|e| {
            OwnerError::Setup {
                stage: "source format conflict",
                source: Box::new(e),
            }
        })? {
            return Err(OwnerError::Scope);
        }
    }
    let metadata = setup::build(
        "independent stopped metadata",
        MemoryRecord::new(
            setup::build("stopped identity", MemoryId::new(execution.as_u128()))?,
            MemoryRevision::FIRST,
            record.scope(),
            MemoryKind::Experience,
            source.recorded_at(),
            record.retention(),
            MemoryEvidence::UnknownRecording,
            record.conditions(),
            BODY,
            &[TAG],
            &[*source],
        ),
    )?;
    let bytes = setup::build(
        "stopped binding encode",
        MemoryArchive::new(setup::build(
            "stopped binding snapshot",
            MemorySnapshot::new(record.scope(), MemoryRevision::FIRST, &[metadata], &[]),
        )?)
        .encode(),
    )?;
    let root = Root::new(
        runtime,
        generation,
        device,
        digest(&bytes).map_err(|e| OwnerError::Setup {
            stage: "stopped binding fingerprint",
            source: Box::new(e),
        })?,
    );
    root.binding(source, record.conditions().ok_or(OwnerError::Scope)?)?;
    let root = root.encode()?;
    super::super::sources::immutable_file(
        directory,
        &format!("source-{stem}.binding.pb"),
        &bytes,
        uid,
    )?;
    super::super::sources::immutable_file(
        directory,
        &format!("source-{stem}.stopped.pb"),
        episode,
        uid,
    )?;
    super::super::sources::immutable_file(
        directory,
        &format!("source-{stem}.stopped-root.pb"),
        &root,
        uid,
    )?;
    setup::build(
        "stopped source directory sync",
        fs::File::open(directory).and_then(|f| f.sync_all()),
    )?;
    Ok(())
}
