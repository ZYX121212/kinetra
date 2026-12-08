//! Idle decision capture; one ordinary IO worker owns no device or execution permit.
use super::{LearningOwner, OwnerError, Phase, archive, build};
use archive::sources::{Catalog, Verified};
use kinetra_core::{
    ContextId, ContextTaskUsage, Device, LearningContextInput, LearningContextMemory,
    LearningContextPacket, LearningContextPhase, MotionDevice, TaskBudgetContract, Timestamp,
};
use kinetra_protocol::LearningContextArchive;
use kinetra_runtime::TaskWorkKind;
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
#[path = "learning_context_evidence.rs"]
mod evidence;
const MAX_REPLY_BYTES: usize = kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES;
struct Job {
    catalog: Catalog,
    until: Instant,
}
struct Service {
    requests: mpsc::SyncSender<Job>,
    results: mpsc::Receiver<Result<Verified, OwnerError>>,
    busy: bool,
}
impl Service {
    fn spawn() -> Result<Self, OwnerError> {
        Self::spawn_with_scan(|job| job.catalog.scan(job.until))
    }
    fn spawn_with_scan(
        mut scan: impl FnMut(Job) -> Result<Verified, OwnerError> + Send + 'static,
    ) -> Result<Self, OwnerError> {
        let (requests, rx) = mpsc::sync_channel::<Job>(1);
        let (tx, results) = mpsc::sync_channel(1);
        build(
            "ordinary context source worker",
            thread::Builder::new()
                .name("learning-context-source".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let result = scan(job);
                        if tx.send(result).is_err() {
                            break;
                        }
                    }
                }),
        )?;
        Ok(Self {
            requests,
            results,
            busy: false,
        })
    }
    fn submit(&mut self, job: Job) -> Result<(), OwnerError> {
        if self.busy {
            return Err(OwnerError::Scope);
        }
        self.requests.try_send(job).map_err(|_| OwnerError::Scope)?;
        self.busy = true;
        Ok(())
    }
    fn poll(&mut self) -> Result<Option<Result<Verified, OwnerError>>, OwnerError> {
        match self.results.try_recv() {
            Ok(value) => {
                self.busy = false;
                Ok(Some(value))
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(OwnerError::Scope),
        }
    }
}
struct Pending {
    id: ContextId,
    ordinal: u16,
    requested: Timestamp,
    until: Timestamp,
    wall: Instant,
    memory_reads: u16,
    memory_configured: bool,
    catalog: Catalog,
}
pub(super) struct Reader {
    service: Service,
    pending: Option<Pending>,
    capture: Option<evidence::Capture>,
    evidence: Option<evidence::Reader>,
}
impl Reader {
    pub(super) fn new() -> Result<Self, OwnerError> {
        Ok(Self {
            service: Service::spawn()?,
            pending: None,
            capture: None,
            evidence: None,
        })
    }
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
            || self
                .evidence
                .as_ref()
                .is_some_and(evidence::Reader::pending)
    }
    pub(super) fn begin_evidence(
        &mut self,
        owner: &mut LearningOwner,
        memory: &super::memory::Reader,
        request: kinetra_protocol::LearningEvidenceRequest,
    ) -> Result<Option<Value>, OwnerError> {
        if self.pending() || memory.pending() {
            return Err(OwnerError::Scope);
        }
        if self.evidence.is_none() {
            self.evidence = Some(evidence::Reader::new(memory.evidence_access())?);
        }
        self.evidence.as_mut().ok_or(OwnerError::Scope)?.begin(
            owner,
            self.capture.as_ref(),
            request,
        )
    }
    pub(super) fn begin(
        &mut self,
        owner: &mut LearningOwner,
        memory: &super::memory::Reader,
    ) -> Result<Option<Value>, OwnerError> {
        if self.pending()
            || memory.pending()
            || matches!(owner.phase, Phase::Completed | Phase::Stopped)
            || !build("idle context stationary device", owner.device.observe())?
                .velocity()
                .is_stationary()
        {
            return Err(OwnerError::Scope);
        }
        // Reap a late original job; its credit is not reusable before completion.
        let _ = self.service.poll()?;
        let work = build(
            "original context query charge",
            owner.budget.reserve(TaskWorkKind::StateQuery, owner.at),
        )?;
        let wait = build(
            "original context remainder",
            owner
                .budget
                .declaration()
                .identity()
                .deadline()
                .checked_duration_since(owner.at),
        )?
        .min(Duration::from_millis(100));
        let until = build("nonrenewable context deadline", owner.at.checked_add(wait))?;
        let wall = Instant::now().checked_add(wait).ok_or(OwnerError::Scope)?;
        let id = build(
            "original context causal identity",
            ContextId::new(
                owner
                    .budget
                    .declaration()
                    .identity()
                    .session()
                    .as_u128()
                    .checked_add(u128::from(work.ordinal()))
                    .ok_or(OwnerError::Scope)?,
            ),
        )?;
        let pending = Pending {
            id,
            ordinal: work.ordinal(),
            requested: work.reserved_at(),
            until,
            wall,
            memory_reads: memory.reads(),
            memory_configured: memory.enabled(),
            catalog: owner.archive.context_catalog(),
        };
        self.capture = None;
        owner.archive.context_record(
            pending.ordinal,
            "admitted",
            &receipt(owner, &pending, "Pending"),
        )?;
        if self
            .service
            .submit(Job {
                catalog: pending.catalog.clone(),
                until: wall,
            })
            .is_err()
        {
            return refusal(owner, &pending, "Capacity").map(Some);
        }
        self.pending = Some(pending);
        Ok(None)
    }
    pub(super) fn poll(&mut self, owner: &mut LearningOwner) -> Result<Option<Value>, OwnerError> {
        if let Some(reader) = &mut self.evidence {
            if let Some(result) = reader.poll(owner)? {
                return Ok(Some(result));
            }
        }
        let result = self.service.poll()?;
        let Some(pending) = &self.pending else {
            return Ok(None);
        };
        let live = Instant::now() < pending.wall
            && owner.at != pending.until
            && pending.until.checked_duration_since(owner.at).is_ok();
        if live && result.is_none() {
            return Ok(None);
        }
        let pending = self.pending.take().ok_or(OwnerError::Scope)?;
        if !live {
            return refusal(owner, &pending, "Expired").map(Some);
        }
        match result {
            Some(Ok(verified)) => match complete(owner, &pending, verified) {
                Ok(response) => {
                    self.capture = Some(evidence::Capture {
                        id: pending.id,
                        catalog: pending.catalog,
                    });
                    Ok(Some(response))
                }
                Err(error) => {
                    refusal_reason(owner, &pending, "SourceUnavailable", Some(&error)).map(Some)
                }
            },
            Some(Err(error)) => {
                refusal_reason(owner, &pending, "SourceUnavailable", Some(&error)).map(Some)
            }
            None => refusal(owner, &pending, "SourceUnavailable").map(Some),
        }
    }
    /// Cancel is metadata-only. Stop confirmation never joins a parked file read.
    pub(super) fn cancel(&mut self, owner: &LearningOwner) -> Option<(u16, Value)> {
        if let Some(cancelled) = self
            .evidence
            .as_mut()
            .and_then(|reader| reader.cancel(owner))
        {
            return Some(cancelled);
        }
        let pending = self.pending.take()?;
        Some((pending.ordinal, receipt(owner, &pending, "Cancelled")))
    }
}
fn receipt(owner: &LearningOwner, p: &Pending, health: &str) -> Value {
    let task = owner.budget.declaration().identity();
    json!({"context_profile":"learning-context-v1","task_id":format!("{:032x}",task.id().as_u128()),
        "session_id":format!("{:032x}",task.session().as_u128()),"context_id":format!("{:032x}",p.id.get()),"query_ordinal":p.ordinal,
        "requested_at_nanos":p.requested.as_nanos(),"deadline_nanos":p.until.as_nanos(),
        "completed_at_nanos":owner.at.as_nanos(),"clock_kind":"simulation","clock_id":format!("{:032x}",owner.at.domain().id().get()),
        "health":health,"memory_configured":p.memory_configured,"original_memory_queries":p.memory_reads,
        "execution_authority":false,"producer_authenticated":false,"result_delivered":false,
        "current_freshness_verified":false,"memory_current_repository_verified":false,"status":owner.status()})
}
fn refusal(owner: &LearningOwner, p: &Pending, health: &str) -> Result<Value, OwnerError> {
    refusal_reason(owner, p, health, None)
}
fn refusal_reason(
    owner: &LearningOwner,
    p: &Pending,
    health: &str,
    error: Option<&OwnerError>,
) -> Result<Value, OwnerError> {
    let mut result = receipt(owner, p, health);
    if let Some(error) = error {
        result["reason"] = json!(error.to_string().chars().take(256).collect::<String>());
    }
    result["context_archive_hex"] = Value::Null;
    result["source_manifest"] = Value::Null;
    result["source_contents_verified"] = json!(false);
    owner.archive.context_record(p.ordinal, "wire", &result)?;
    Ok(result)
}
fn complete(
    owner: &mut LearningOwner,
    p: &Pending,
    verified: Verified,
) -> Result<Value, OwnerError> {
    let usage = usage(owner, p.memory_reads);
    let observation = owner.observation()?;
    let memory = if p.memory_reads > 0 {
        LearningContextMemory::PreparedHistory
    } else if p.memory_configured {
        LearningContextMemory::NotQueried
    } else {
        LearningContextMemory::NotConfigured
    };
    let packet = build(
        "actual learning context",
        LearningContextPacket::new(LearningContextInput {
            id: p.id,
            original: owner.budget.declaration().clone(),
            phase: phase(owner.phase),
            usage,
            device: owner.device.id(),
            map_frame: observation.state().pose().frame(),
            body_frame: observation.state().velocity().frame(),
            observation,
            assembled_at: owner.at,
            current_candidate: owner.candidate.as_ref().map(|c| c.scope().revision()),
            memory,
            sources: &verified.sources,
        }),
    )?;
    let bytes = build(
        "bounded original context archive",
        LearningContextArchive::new(packet).encode(),
    )?;
    let mut result = receipt(owner, p, "Prepared");
    result["historical_record"] = json!(true);
    result["context_archive_hex"] = json!(hex(&bytes));
    result["context_archive_sha256"] = json!(archive::sources::whole_digest(&bytes)?);
    result["source_manifest"] = verified.manifest;
    result["source_materials"] = verified.materials;
    result["source_contents_verified"] = json!(true);
    result["physical_children_cold_replayed"] = json!(verified.physical_children);
    result["source_verification_is_original_owner_pin_check"] = json!(true);
    result["physical_truth_authenticated"] = json!(false);
    owner.archive.context_ready(p.ordinal, &bytes, &result)?;
    Ok(result)
}
fn usage(owner: &LearningOwner, memory_queries: u16) -> ContextTaskUsage {
    let b = &owner.budget;
    ContextTaskUsage {
        motions: b.used(TaskWorkKind::MotionAttempt),
        recoveries: b.used(TaskWorkKind::Recovery),
        model_calls: b.used(TaskWorkKind::ModelCall),
        queries: b.used(TaskWorkKind::StateQuery),
        memory_queries,
        searches: b.used(TaskWorkKind::ReferenceSearch),
        candidates: b.used(TaskWorkKind::CandidateSubmission),
        trials: b.used(TaskWorkKind::SimulationTrial),
    }
}
fn phase(p: Phase) -> LearningContextPhase {
    match p {
        Phase::Reference => LearningContextPhase::Reference,
        Phase::Candidate => LearningContextPhase::Candidate,
        Phase::Trial => LearningContextPhase::Trial,
        Phase::Execute => LearningContextPhase::Execute,
        Phase::Completed => LearningContextPhase::Completed,
        Phase::Stopped => LearningContextPhase::Stopped,
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| {
            let chars = b"0123456789abcdef";
            [
                char::from(chars[usize::from(b >> 4)]),
                char::from(chars[usize::from(b & 15)]),
            ]
        })
        .collect()
}
impl archive::LearningArchive {
    pub(in crate::autonomous_sim::learning_session) fn context_record(
        &self,
        ordinal: u16,
        stage: &str,
        value: &Value,
    ) -> Result<(), OwnerError> {
        if ordinal == 0
            || ordinal > 48
            || !matches!(stage, "admitted" | "wire" | "cancelled")
            || build("bounded original context wire", serde_json::to_vec(value))?.len()
                > MAX_REPLY_BYTES
        {
            return Err(OwnerError::Scope);
        }
        self.context_write(&format!("context-read-{ordinal}-{stage}.json"), value)
    }
    pub(in crate::autonomous_sim::learning_session) fn context_ready(
        &self,
        ordinal: u16,
        bytes: &[u8],
        wire: &Value,
    ) -> Result<(), OwnerError> {
        use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};
        if build("bounded ready context wire", serde_json::to_vec(wire))?.len() > MAX_REPLY_BYTES {
            return Err(OwnerError::Scope);
        }
        let path = PathBuf::from(self.directory()).join(format!("context-read-{ordinal}.pb"));
        let mut file = build(
            "exclusive original context",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path),
        )?;
        build("whole original context write", file.write_all(bytes))?;
        build("original context sync", file.sync_all())?;
        self.context_record(ordinal, "wire", wire)
    }
}

#[cfg(test)]
#[path = "learning_context_tests.rs"]
mod tests;
