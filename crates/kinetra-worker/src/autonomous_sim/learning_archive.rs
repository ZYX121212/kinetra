//! Durable evidence is written and reopened outside the control transitions.
use super::{OwnerError, build, dance_trial};
use kinetra_core::{
    LearningContextSourceKind as SourceKind, RuntimeGenerationId, RuntimeId, SkillRevision,
    TaskIdentity, Timestamp,
};
use kinetra_protocol::{DanceCandidateInput, EpisodeArchive, FetchedLearningReference};
use kinetra_runtime::{CausalReplay, DanceTrialReport, ReplayPhase};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

pub(super) struct LearningArchive {
    directory: PathBuf,
    task: TaskIdentity,
    origin_digest: Option<[u8; 32]>,
    catalog: sources::Catalog,
}
impl LearningArchive {
    pub(super) fn new(task: TaskIdentity) -> Result<Self, OwnerError> {
        let root = std::env::temp_dir();
        let directory = root.join(format!(
            "kinetra-learning-{:032x}",
            task.session().as_u128()
        ));
        build("new unique evidence directory", fs::create_dir(&directory))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            build(
                "private evidence directory",
                fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)),
            )?;
        }
        let catalog = sources::Catalog::new(directory.clone(), task)?;
        Ok(Self {
            catalog,
            directory,
            task,
            origin_digest: None,
        })
    }
    pub(super) fn directory(&self) -> String {
        self.directory.to_string_lossy().into_owned()
    }
    fn write(&self, name: &str, value: &Value) -> Result<(), OwnerError> {
        let mut file = build(
            "new evidence file",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(self.directory.join(name)),
        )?;
        build("evidence JSON", serde_json::to_writer(&mut file, value))?;
        build("evidence newline", writeln!(file))?;
        build("evidence sync", file.sync_all())
    }
    pub(super) fn origin(
        &mut self,
        observation: kinetra_core::MotionObservation,
        declaration: &kinetra_core::DanceTaskDeclaration,
    ) -> Result<(), OwnerError> {
        use kinetra_core::TaskBudgetContract;
        if declaration.identity() != self.task {
            return Err(OwnerError::Scope);
        }
        self.origin_digest = Some(self.publish_source(SourceKind::TaskOrigin,"original-task.json", self.task.declared_at(), None, &json!({"task_id":format!("{:032x}",self.task.id().as_u128()),
            "session_id":format!("{:032x}",self.task.session().as_u128()),"principal_id":format!("{:032x}",self.task.principal().as_u128()),
            "declared_at_nanos":self.task.declared_at().as_nanos(),"deadline_nanos":self.task.deadline().as_nanos(),
            "clock_kind":"simulation","clock_id":format!("{:032x}",self.task.declared_at().domain().id().get()),"device_id":format!("{:032x}",observation.device_id().as_u128()),
            "map_frame":format!("{:032x}",observation.pose().frame().as_u128()),"body_frame":format!("{:032x}",observation.velocity().frame().as_u128()),
            "observed_at_nanos":observation.observed_at().as_nanos(),"state_version":1,"source_id":format!("{:032x}",observation.device_id().as_u128()+3),
            "x_meters":observation.pose().x_meters(),"y_meters":observation.pose().y_meters(),"heading_radians":observation.pose().heading_radians(),
            "stationary":observation.velocity().is_stationary(),"requested_duration_ms":declaration.duration().as_millis(),"minimum_cues":declaration.minimum_cues(),"execution_profile":dance_trial::ExecutionProfile::description(),"original_limits":super::memory::limits_json(declaration.limits())}),Vec::new())?);
        Ok(())
    }
    fn read_origin_digest(&self) -> Result<[u8; 32], OwnerError> {
        let path = self.directory.join("original-task.json");
        if !build("original task source metadata", fs::symlink_metadata(&path))?.is_file() {
            return Err(OwnerError::Scope);
        }
        let mut bytes = Vec::with_capacity(16385);
        build(
            "bounded original task source",
            build("original task source open", File::open(path))?
                .take(16385)
                .read_to_end(&mut bytes),
        )?;
        if bytes.len() > 16384 {
            return Err(OwnerError::Scope);
        }
        build(
            "original task source digest",
            kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(
                &mut bytes.as_slice(),
            ),
        )
    }
    pub(super) fn profile_source(&self, at: kinetra_core::Timestamp) -> Result<Value, OwnerError> {
        build("live configuration query", self.task.require_live_at(at))?;
        let digest = self.origin_digest.ok_or(OwnerError::Scope)?;
        if self.read_origin_digest()? != digest {
            return Err(OwnerError::Scope);
        }
        Ok(
            json!({"file":"original-task.json","sha256":digest,"configuration_revision":1,
            "task_id":format!("{:032x}",self.task.id().as_u128()),"session_id":format!("{:032x}",self.task.session().as_u128()),
            "clock_id":format!("{:032x}",at.domain().id().get()),"prepared_at_nanos":at.as_nanos(),"valid_until_nanos":self.task.deadline().as_nanos(),
            "immutable_task_configuration":true,"delivery_freshness_verified":false}),
        )
    }
    /// Original charged external-document selection; no document bytes or delivery claim.
    pub(super) fn research_read_wire(
        &self,
        ordinal: u16,
        response: &Value,
    ) -> Result<(), OwnerError> {
        if ordinal == 0
            || ordinal > 48
            || response["query_ordinal"].as_u64() != Some(u64::from(ordinal))
            || response["status"]["queries"].as_u64() != Some(u64::from(ordinal))
            || build(
                "bounded research query receipt",
                serde_json::to_vec(response),
            )?
            .len()
                > 4096
        {
            return Err(OwnerError::Scope);
        }
        self.write(&format!("research-read-{ordinal}-wire.json"), response)
    }
    /// Complete charged static-body reply; stored before its stdout emission.
    pub(super) fn body_wire(&self, ordinal: u16, response: &Value) -> Result<(), OwnerError> {
        if ordinal == 0
            || ordinal > 48
            || build("bounded body wire", serde_json::to_vec(response))?.len() > 16384
        {
            return Err(OwnerError::Scope);
        }
        self.write(&format!("body-read-{ordinal}-wire.json"), response)
    }
    pub(super) fn body_admitted(&self, ordinal: u16, status: &Value) -> Result<(), OwnerError> {
        if ordinal == 0 || ordinal > 48 || status["queries"].as_u64() != Some(u64::from(ordinal)) {
            return Err(OwnerError::Scope);
        }
        self.write(
            &format!("body-read-{ordinal}-admitted.json"),
            &json!({
            "task_id":format!("{:032x}",self.task.id().as_u128()),
            "session_id":format!("{:032x}",self.task.session().as_u128()),
            "original_task_sha256":self.origin_digest.ok_or(OwnerError::Scope)?,
            "query_ordinal":ordinal,"status":status,"result_delivered":false}),
        )
    }
    /// Exact prepared stdout frame, persisted before emission; not a delivery acknowledgement.
    pub(super) fn memory_wire(&self, response: &Value) -> Result<(), OwnerError> {
        let ordinal = response["memory_ordinal"]
            .as_u64()
            .ok_or(OwnerError::Scope)?;
        if !(1..=u64::from(kinetra_core::MAX_MEMORY_QUERIES_PER_TASK)).contains(&ordinal)
            || build("bounded Memory wire", serde_json::to_vec(response))?.len() > 16_384
        {
            return Err(OwnerError::Scope);
        }
        self.write(&format!("memory-read-{ordinal}-wire.json"), response)
    }
    pub(super) fn memory_record(
        &mut self,
        ordinal: u16,
        stage: &str,
        value: &Value,
    ) -> Result<Value, OwnerError> {
        let payload = build("learning memory receipt", serde_json::to_string(value))?;
        if payload.len() > 24000 {
            return Err(OwnerError::Scope);
        }
        let digest = build(
            "whole learning receipt digest",
            kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(
                &mut payload.as_bytes(),
            ),
        )?;
        let envelope = json!({"version":1,"payload":payload,"sha256":digest});
        let name = format!("memory-read-{ordinal}-{stage}.json");
        if matches!(stage, "completed" | "cancelled") {
            let at = kinetra_core::Timestamp::from_nanos(
                self.task.declared_at().domain(),
                value["completed_at_nanos"]
                    .as_u64()
                    .ok_or(OwnerError::Scope)?,
            );
            self.publish_source(
                SourceKind::MemoryReply,
                &name,
                at,
                None,
                &envelope,
                Vec::new(),
            )?;
        } else {
            self.write(&name, &envelope)?;
        }
        Ok(envelope)
    }
    pub(super) fn selected_reference(
        &mut self,
        value: &Value,
        at: Timestamp,
    ) -> Result<(), OwnerError> {
        self.publish_source(
            kinetra_core::LearningContextSourceKind::Reference,
            "reference.json",
            at,
            None,
            value,
            Vec::new(),
        )?;
        Ok(())
    }
    pub(super) fn reference(
        &mut self,
        document: &FetchedLearningReference,
        at: Timestamp,
    ) -> Result<(), OwnerError> {
        self.publish_source(
            SourceKind::Reference,
            "reference.json",
            at,
            None,
            &build("reference encoding", serde_json::to_value(document))?,
            Vec::new(),
        )?;
        Ok(())
    }
    pub(super) fn candidate(
        &mut self,
        revision: u64,
        proposal: &DanceCandidateInput,
        at: Timestamp,
    ) -> Result<(), OwnerError> {
        self.publish_source(
            SourceKind::Candidate,
            &format!("candidate-{revision}.json"),
            at,
            Some(build(
                "accepted source revision",
                SkillRevision::new(revision),
            )?),
            &build("candidate encoding", serde_json::to_value(proposal))?,
            Vec::new(),
        )?;
        Ok(())
    }
    pub(super) fn evidence(
        &mut self,
        evidence: &dance_trial::IsolatedTrial,
        formal: bool,
    ) -> Result<Value, OwnerError> {
        let revision = evidence
            .report
            .compiled()
            .candidate()
            .scope()
            .revision()
            .get();
        let stage = if formal { "formal" } else { "trial" };
        let mut pins = Vec::with_capacity(10);
        for (index, execution) in evidence.episodes.iter().enumerate() {
            if execution.event_loss().is_some() {
                return Err(OwnerError::Scope);
            }
            let archive = build(
                "complete physical episode archive",
                EpisodeArchive::<4096, 1>::new(
                    RuntimeId::new(self.task.id().as_u128()).ok_or(OwnerError::Scope)?,
                    RuntimeGenerationId::new(self.task.session().as_u128())
                        .ok_or(OwnerError::Scope)?,
                    execution.events().copied().collect(),
                    execution.event_count() as u64,
                    None,
                ),
            )?;
            let name = format!("{stage}-{revision}-cue-{index}.pb");
            pins.push(sources::Pin::episode(
                &name,
                &archive,
                ReplayPhase::Completed,
            )?);
            let path = self.directory.join(name);
            let mut file = build(
                "new physical episode file",
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path),
            )?;
            build("physical archive write", archive.write_to(&mut file))?;
            build("physical archive sync", file.sync_all())?;
            drop(file);
            let reopened = build(
                "physical archive reopen",
                EpisodeArchive::<4096, 1>::read_from(&mut build(
                    "episode file open",
                    File::open(path),
                )?),
            )?;
            let replay = build(
                "durable causal replay",
                CausalReplay::replay(
                    evidence.report.identities()[index].execution(),
                    reopened.events().iter(),
                    None,
                ),
            )?;
            if replay.phase() != ReplayPhase::Completed
                || !reopened
                    .events()
                    .iter()
                    .copied()
                    .eq(execution.events().copied())
            {
                return Err(OwnerError::Scope);
            }
        }
        let holds=evidence.report.hold_samples().iter().map(|snapshot| {
            let feedback=snapshot.state();
            json!({"source":format!("{:032x}",snapshot.source().as_u128()),"version":snapshot.version().get(),
                "observed_at_nanos":snapshot.observed_at().as_nanos(),"valid_until_nanos":snapshot.valid_until().as_nanos(),
                "frame":format!("{:032x}",feedback.pose().frame().as_u128()),"x_meters":feedback.pose().x_meters(),
                "y_meters":feedback.pose().y_meters(),"heading_radians":feedback.pose().heading_radians(),"stationary":feedback.velocity().is_stationary()})
        }).collect::<Vec<_>>();
        let name = format!("{stage}-{revision}-holds.json");
        let holds = json!(holds);
        pins.push(Self::data_pin(&name, &holds)?);
        self.write(&name, &holds)?;
        let mut result = evidence_summary(&evidence.report, &evidence.episodes, formal);
        result["evidence_directory"] = json!(self.directory());
        result["durable_episodes_replayed"] = json!(evidence.episodes.len());
        let name = format!("{stage}-{revision}-result.json");
        pins.push(Self::data_pin(&name, &result)?);
        self.write(&name, &result)?;
        self.composite(
            if formal {
                SourceKind::FormalPassed
            } else {
                SourceKind::TrialPassed
            },
            revision,
            evidence.report.final_feedback().observed_at(),
            &result,
            pins,
        )?;
        Ok(result)
    }
}
fn evidence_summary(
    report: &DanceTrialReport,
    episodes: &[kinetra_runtime::MotionExecutionOrchestrator],
    formal: bool,
) -> Value {
    json!({"trial_passed":!formal,"formal_verified":formal,"task_completed":formal,"stationary":true,
        "candidate_revision":report.compiled().candidate().scope().revision().get(),"device_id":format!("{:032x}",report.device().as_u128()),
        "execution_ids":report.identities().iter().map(|id|format!("{:032x}",id.execution().as_u128())).collect::<Vec<_>>(),
        "episode_ids":report.identities().iter().map(|id|format!("{:032x}",id.episode().as_u128())).collect::<Vec<_>>(),
        "event_count":episodes.iter().map(kinetra_runtime::MotionExecutionOrchestrator::event_count).sum::<usize>(),
        "hold_samples":report.hold_samples().len(),"reference_id":report.compiled().candidate().reference().content_digest().iter().flat_map(|byte| {let hex=b"0123456789abcdef";[char::from(hex[usize::from(byte >> 4)]),char::from(hex[usize::from(byte & 15)])]}).collect::<String>(),
        "completed_at_nanos":report.final_feedback().observed_at().as_nanos(),"video_learning":false})
}

#[path = "learning_failure_archive.rs"]
mod failure;

#[path = "learning_context_sources.rs"]
pub(super) mod sources;

impl LearningArchive {
    pub(in crate::autonomous_sim::learning_session) fn context_write(
        &self,
        name: &str,
        value: &Value,
    ) -> Result<(), OwnerError> {
        self.write(name, value)
    }
}
