//! Original-owner pins and bounded cold source verification, outside control.
use super::{LearningArchive, OwnerError, build};
use kinetra_core::{
    ContextRecordReference, CorrelationId, LearningContextSource, LearningContextSourceKind,
    MAX_LEARNING_CONTEXT_SOURCE_BYTES, MAX_LEARNING_CONTEXT_SOURCES, RuntimeGenerationId,
    RuntimeId, SkillRevision, TaskIdentity, Timestamp,
};
use kinetra_protocol::EpisodeArchive;
use kinetra_runtime::{CausalReplay, ReplayPhase};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Instant,
};
#[derive(Clone)]
pub(in crate::autonomous_sim::learning_session) struct Pin {
    name: String,
    digest: [u8; 32],
    size: u64,
    episode: Option<EpisodePin>,
}
#[derive(Clone)]
struct EpisodePin {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    execution: kinetra_core::ExecutionId,
    episode: kinetra_core::EpisodeId,
    phase: ReplayPhase,
}
impl Pin {
    pub(super) fn bytes(name: &str, bytes: &[u8]) -> Result<Self, OwnerError> {
        if name.is_empty()
            || name.len() > 128
            || matches!(name, "." | "..")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            || !(1..=16_777_216).contains(&bytes.len())
        {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            name: name.into(),
            digest: digest(bytes)?,
            size: u64::try_from(bytes.len()).map_err(|_| OwnerError::Scope)?,
            episode: None,
        })
    }
    pub(super) fn episode(
        name: &str,
        archive: &EpisodeArchive<4096, 1>,
        phase: ReplayPhase,
    ) -> Result<Self, OwnerError> {
        let mut pin = Self::bytes(name, &build("original episode encoding", archive.encode())?)?;
        pin.episode = Some(EpisodePin {
            runtime: archive.runtime_id(),
            generation: archive.generation(),
            execution: archive.execution_id(),
            episode: archive.episode_id(),
            phase,
        });
        Ok(pin)
    }
    fn json(&self) -> Value {
        let episode = self.episode.as_ref().map(|e| {
            json!({
            "runtime":format!("{:032x}",e.runtime.as_u128()),
            "generation":format!("{:032x}",e.generation.as_u128()),
            "execution":format!("{:032x}",e.execution.as_u128()),
            "episode":format!("{:032x}",e.episode.as_u128()),"phase":format!("{:?}",e.phase)})
        });
        json!({"file":self.name,"sha256":self.digest,"bytes":self.size,"episode":episode})
    }
}
#[derive(Clone)]
struct Item {
    source: LearningContextSource,
    pin: Pin,
    children: Vec<Pin>,
}
#[derive(Clone)]
pub(in crate::autonomous_sim::learning_session) struct Catalog {
    directory: PathBuf,
    inode: (u64, u64),
    task: TaskIdentity,
    serial: u16,
    items: Vec<Item>,
}
impl Catalog {
    pub(super) fn new(directory: PathBuf, task: TaskIdentity) -> Result<Self, OwnerError> {
        let meta = build(
            "original source directory",
            fs::symlink_metadata(&directory),
        )?;
        if !meta.is_dir() || meta.permissions().mode() & 0o777 != 0o700 {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            directory,
            inode: (meta.dev(), meta.ino()),
            task,
            serial: 0,
            items: Vec::with_capacity(MAX_LEARNING_CONTEXT_SOURCES),
        })
    }
    fn check_root(&self) -> Result<(), OwnerError> {
        let meta = build(
            "cold source directory",
            fs::symlink_metadata(&self.directory),
        )?;
        if !meta.is_dir()
            || (meta.dev(), meta.ino()) != self.inode
            || meta.permissions().mode() & 0o777 != 0o700
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    fn insert(
        &mut self,
        source: LearningContextSource,
        pin: Pin,
        children: Vec<Pin>,
    ) -> Result<(), OwnerError> {
        let slot = self.items.iter().position(|i| {
            i.source.kind() == source.kind() && i.source.revision() == source.revision()
        });
        if let Some(slot) = slot {
            if source.kind() != LearningContextSourceKind::MemoryReply {
                return Err(OwnerError::Scope);
            }
            self.items[slot] = Item {
                source,
                pin,
                children,
            };
        } else {
            if self.items.len() == MAX_LEARNING_CONTEXT_SOURCES {
                return Err(OwnerError::Scope);
            }
            self.items.push(Item {
                source,
                pin,
                children,
            });
        }
        Ok(())
    }
    pub(super) fn selected(
        &self,
        kind: LearningContextSourceKind,
        revision: Option<SkillRevision>,
    ) -> Result<Pin, OwnerError> {
        self.items
            .iter()
            .find(|i| i.source.kind() == kind && i.source.revision() == revision)
            .map(|i| i.pin.clone())
            .ok_or(OwnerError::Scope)
    }
    pub(in crate::autonomous_sim::learning_session) fn scan(
        &self,
        until: Instant,
    ) -> Result<Verified, OwnerError> {
        self.check_root()?;
        let mut sources = Vec::with_capacity(self.items.len());
        let mut physical_children = 0;
        let mut materials = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let bytes = cold(&self.directory, &item.pin, until)?;
            // Validate JSON without reserializing its numbers or changing original bytes.
            let _: Value = build(
                "cold bounded source material",
                serde_json::from_slice(&bytes),
            )?;
            let original = build("original UTF-8 source material", String::from_utf8(bytes))?;
            materials.push(
                json!({"cause":format!("{:032x}",item.source.record().cause().as_u128()),
                "kind":format!("{:?}",item.source.kind()),"sha256":item.pin.digest,
                "encoding":"original-json-utf8-v1","document_json":original}),
            );
            for child in &item.children {
                cold(&self.directory, child, until)?;
                physical_children += usize::from(child.episode.is_some());
            }
            sources.push(item.source);
        }
        self.check_root()?;
        if Instant::now() >= until {
            return Err(OwnerError::Scope);
        }
        let materials = json!(materials);
        if build("bounded context materials", serde_json::to_vec(&materials))?.len() > 96 * 1024 {
            return Err(OwnerError::Scope);
        }
        Ok(Verified {
            sources,
            physical_children,
            manifest: self.manifest(),
            materials,
        })
    }
    /// Recheck a selected historical record against the current owner catalog and pins.
    /// Without an operator binding, Memory is refused.
    #[cfg(test)]
    pub(in crate::autonomous_sim::learning_session) fn evidence(
        &self,
        current: &Self,
        request: &kinetra_protocol::LearningEvidenceRequest,
        until: Instant,
    ) -> Result<Value, OwnerError> {
        self.evidence_with_access(current, request, until, None)
    }
    pub(in crate::autonomous_sim::learning_session) fn evidence_with_access(
        &self,
        current: &Self,
        request: &kinetra_protocol::LearningEvidenceRequest,
        until: Instant,
        access: Option<&mut crate::autonomous_sim::evidence::MemoryEvidenceReader>,
    ) -> Result<Value, OwnerError> {
        self.check_root()?;
        current.check_root()?;
        if self.task != current.task
            || self.inode != current.inode
            || self.directory != current.directory
        {
            return Err(OwnerError::Scope);
        }
        let item = self
            .items
            .get(usize::from(request.source_index()))
            .ok_or(OwnerError::Scope)?;
        if item.pin.digest != request.source_sha256()
            || !current
                .items
                .iter()
                .any(|now| now.source == item.source && now.pin.digest == item.pin.digest)
        {
            return Err(OwnerError::Scope);
        }
        let bytes = cold(&self.directory, &item.pin, until)?;
        let document = build("original evidence UTF-8", std::str::from_utf8(&bytes))?;
        let _: Value = build("original evidence JSON", serde_json::from_str(document))?;
        for child in &item.children {
            cold(&self.directory, child, until)?;
        }
        let memory_access = if item.source.kind() == LearningContextSourceKind::MemoryReply {
            Some(build(
                "current selected Memory access",
                access
                    .ok_or(OwnerError::Scope)?
                    .verify(document, self.task, until),
            )?)
        } else {
            None
        };
        let start = usize::try_from(request.offset()).map_err(|_| OwnerError::Scope)?;
        if start >= document.len() || !document.is_char_boundary(start) {
            return Err(OwnerError::Scope);
        }
        let mut end = start
            .checked_add(usize::from(request.maximum_bytes()))
            .ok_or(OwnerError::Scope)?
            .min(document.len());
        while !document.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            return Err(OwnerError::Scope);
        }
        self.check_root()?;
        current.check_root()?;
        if Instant::now() >= until {
            return Err(OwnerError::Scope);
        }
        let source = item.source;
        let mut value = json!({"source_index":request.source_index(),"source_sha256":item.pin.digest,
            "source_bytes":bytes.len(),"kind":format!("{:?}",source.kind()),
            "original_record":{"task_id":format!("{:032x}",source.task().id().as_u128()),
                "session_id":format!("{:032x}",source.task().session().as_u128()),
                "cause":format!("{:032x}",source.record().cause().as_u128()),"version":source.record().version(),
                "recorded_at_nanos":source.recorded_at().as_nanos(),
                "clock_kind":"simulation","clock_id":format!("{:032x}",source.recorded_at().domain().id().get()),
                "declared_at_nanos":source.task().declared_at().as_nanos(),"task_deadline_nanos":source.task().deadline().as_nanos(),
                "principal_id":format!("{:032x}",source.task().principal().as_u128()),
                "revision":source.revision().map(SkillRevision::get)},
            "original_manifest_record":self.manifest()["sources"][usize::from(request.source_index())],
            "offset":start,"next_offset":end,"returned_bytes":end-start,"reaches_end":end==document.len(),
            "complete_document_included":start==0 && end==document.len(),"content_utf8":&document[start..end]});
        if let Some(proof) = memory_access {
            value["selected_memory_access"] = proof;
        }
        Ok(value)
    }
    fn manifest(&self) -> Value {
        json!({"version":1,"task_id":format!("{:032x}",self.task.id().as_u128()),
            "session_id":format!("{:032x}",self.task.session().as_u128()),
            "sources":self.items.iter().map(|i|json!({"kind":format!("{:?}",i.source.kind()),
                "cause":format!("{:032x}",i.source.record().cause().as_u128()),
                "recorded_at_nanos":i.source.recorded_at().as_nanos(),
                "revision":i.source.revision().map(SkillRevision::get),"artifact":i.pin.json(),
                "children":i.children.iter().map(Pin::json).collect::<Vec<_>>()})).collect::<Vec<_>>(),
            "producer_authenticated":false,"current_repository_verified":false})
    }
}
pub(in crate::autonomous_sim::learning_session) struct Verified {
    pub(in crate::autonomous_sim::learning_session) sources: Vec<LearningContextSource>,
    pub(in crate::autonomous_sim::learning_session) physical_children: usize,
    pub(in crate::autonomous_sim::learning_session) manifest: Value,
    pub(in crate::autonomous_sim::learning_session) materials: Value,
}
fn digest(mut bytes: &[u8]) -> Result<[u8; 32], OwnerError> {
    build(
        "whole source digest",
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(&mut bytes),
    )
}
fn cold(directory: &Path, pin: &Pin, until: Instant) -> Result<Vec<u8>, OwnerError> {
    if Instant::now() >= until {
        return Err(OwnerError::Scope);
    }
    let path = directory.join(&pin.name);
    let before = build("original source metadata", fs::symlink_metadata(&path))?;
    if !before.is_file()
        || before.nlink() != 1
        || before.len() != pin.size
        || before.permissions().mode() & 0o777 != 0o600
    {
        return Err(OwnerError::Scope);
    }
    let file = build("independently selected original source", File::open(&path))?;
    let opened = build("opened original source metadata", file.metadata())?;
    if (opened.dev(), opened.ino()) != (before.dev(), before.ino()) {
        return Err(OwnerError::Scope);
    }
    let mut bytes =
        Vec::with_capacity(usize::try_from(pin.size + 1).map_err(|_| OwnerError::Scope)?);
    build(
        "bounded whole source read",
        file.take(pin.size + 1).read_to_end(&mut bytes),
    )?;
    let after = build("source metadata after read", fs::symlink_metadata(path))?;
    if !after.is_file()
        || after.nlink() != 1
        || after.permissions().mode() & 0o777 != 0o600
        || (after.dev(), after.ino()) != (before.dev(), before.ino())
        || after.len() != pin.size
        || u64::try_from(bytes.len()).map_err(|_| OwnerError::Scope)? != pin.size
        || digest(&bytes)? != pin.digest
        || Instant::now() >= until
    {
        return Err(OwnerError::Scope);
    }
    if let Some(expected) = &pin.episode {
        let archive = build(
            "cold physical child",
            EpisodeArchive::<4096, 1>::read_from(&mut bytes.as_slice()),
        )?;
        let replay = build(
            "cold causal physical replay",
            CausalReplay::replay(expected.execution, archive.events().iter(), None),
        )?;
        if archive.runtime_id() != expected.runtime
            || archive.generation() != expected.generation
            || archive.execution_id() != expected.execution
            || archive.episode_id() != expected.episode
            || replay.phase() != expected.phase
        {
            return Err(OwnerError::Scope);
        }
    }
    Ok(bytes)
}
impl LearningArchive {
    pub(in crate::autonomous_sim::learning_session) fn context_catalog(&self) -> Catalog {
        self.catalog.clone()
    }
    pub(super) fn publish_source(
        &mut self,
        kind: LearningContextSourceKind,
        name: &str,
        at: Timestamp,
        revision: Option<SkillRevision>,
        value: &Value,
        children: Vec<Pin>,
    ) -> Result<[u8; 32], OwnerError> {
        if children.len() > 10
            || children
                .iter()
                .try_fold(0_u64, |sum, p| sum.checked_add(p.size))
                .is_none_or(|n| n > MAX_LEARNING_CONTEXT_SOURCE_BYTES)
            || (self.catalog.items.len() == MAX_LEARNING_CONTEXT_SOURCES
                && kind != LearningContextSourceKind::MemoryReply)
        {
            return Err(OwnerError::Scope);
        }
        let mut bytes = build("canonical source bytes", serde_json::to_vec(value))?;
        bytes.push(b'\n');
        if children
            .iter()
            .try_fold(
                u64::try_from(bytes.len()).map_err(|_| OwnerError::Scope)?,
                |sum, p| sum.checked_add(p.size),
            )
            .is_none_or(|n| n > MAX_LEARNING_CONTEXT_SOURCE_BYTES)
        {
            return Err(OwnerError::Scope);
        }
        let pin = Pin::bytes(name, &bytes)?;
        let serial = self
            .catalog
            .serial
            .checked_add(1)
            .ok_or(OwnerError::Scope)?;
        let cause = CorrelationId::new(
            self.task
                .session()
                .as_u128()
                .checked_add(1_000_000 + u128::from(serial))
                .ok_or(OwnerError::Scope)?,
        )
        .ok_or(OwnerError::Scope)?;
        let source = build(
            "original source role",
            LearningContextSource::new(
                kind,
                self.task,
                build(
                    "original source reference",
                    ContextRecordReference::new(cause, 1, pin.digest),
                )?,
                at,
                pin.size,
                revision,
            ),
        )?;
        self.write(name, value)?;
        let digest = pin.digest;
        self.catalog.insert(source, pin, children)?;
        self.catalog.serial = serial;
        Ok(digest)
    }
    pub(super) fn composite(
        &mut self,
        kind: LearningContextSourceKind,
        revision: u64,
        at: Timestamp,
        result: &Value,
        mut children: Vec<Pin>,
    ) -> Result<(), OwnerError> {
        let revision = build("original accepted revision", SkillRevision::new(revision))?;
        children.push(
            self.catalog
                .selected(LearningContextSourceKind::Candidate, Some(revision))?,
        );
        children.push(
            self.catalog
                .selected(LearningContextSourceKind::Reference, None)?,
        );
        let value = json!({"version":1,"kind":format!("{kind:?}"),"revision":revision.get(),
            "task_id":format!("{:032x}",self.task.id().as_u128()),"session_id":format!("{:032x}",self.task.session().as_u128()),
            "recorded_at_nanos":at.as_nanos(),"reported_result":result,"children":children.iter().map(Pin::json).collect::<Vec<_>>()});
        self.publish_source(
            kind,
            &format!("context-source-{kind:?}-{}.json", revision.get()),
            at,
            Some(revision),
            &value,
            children,
        )?;
        Ok(())
    }
    pub(super) fn data_pin(name: &str, value: &Value) -> Result<Pin, OwnerError> {
        let mut bytes = build("original data pin", serde_json::to_vec(value))?;
        bytes.push(b'\n');
        Pin::bytes(name, &bytes)
    }
}

pub(in crate::autonomous_sim::learning_session) fn whole_digest(
    bytes: &[u8],
) -> Result<[u8; 32], OwnerError> {
    digest(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_material_preserves_original_decimal_text_and_unicode_bytes() {
        let mut owner = super::super::super::LearningOwner::new().expect("original owner");
        owner
            .archive
            .publish_source(
                LearningContextSourceKind::Reference,
                "precision-reference.json",
                owner.at,
                None,
                &json!({"x_meters":0.095_082_036_520_025_13_f64,
                "text":"原始来源：保留引号 \" 与换行\n"}),
                Vec::new(),
            )
            .expect("original controlled source publication");
        let directory = PathBuf::from(owner.archive.directory());
        let original = fs::read(directory.join("precision-reference.json")).expect("cold original");
        assert!(
            std::str::from_utf8(&original)
                .expect("UTF-8")
                .contains("0.09508203652002513")
        );
        let captured = owner
            .archive
            .context_catalog()
            .scan(Instant::now() + std::time::Duration::from_secs(2))
            .expect("whole original byte verification");
        let material = captured
            .materials
            .as_array()
            .expect("bounded materials")
            .iter()
            .find(|m| m["kind"] == "Reference")
            .expect("exact source material");
        assert_eq!(material["encoding"], "original-json-utf8-v1");
        assert_eq!(
            material["document_json"]
                .as_str()
                .expect("original JSON text")
                .as_bytes(),
            original
        );
        assert!(material.get("document").is_none());
        fs::remove_dir_all(directory).expect("owned test evidence cleanup");
    }
}
