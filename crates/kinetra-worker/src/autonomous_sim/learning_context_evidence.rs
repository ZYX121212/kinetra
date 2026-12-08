//! Charged historical source access on ordinary bounded IO; no device or permit in jobs.
use super::{Catalog, LearningOwner, OwnerError, Phase, build};
use kinetra_core::{ContextId, MotionDevice, TaskBudgetContract, Timestamp};
use kinetra_protocol::LearningEvidenceRequest;
use kinetra_runtime::TaskWorkKind;
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Capture {
    pub(super) id: ContextId,
    pub(super) catalog: Catalog,
}
struct Job {
    original: Catalog,
    current: Catalog,
    request: LearningEvidenceRequest,
    until: Instant,
}
struct Pending {
    ordinal: u16,
    until: Timestamp,
    wall: Instant,
    receipt: Value,
}
pub(super) struct Reader {
    requests: mpsc::SyncSender<Job>,
    results: mpsc::Receiver<Result<Value, OwnerError>>,
    busy: bool,
    pending: Option<Pending>,
}
impl Reader {
    pub(super) fn new(
        binding: Option<crate::autonomous_sim::evidence::MemoryEvidenceAccess>,
    ) -> Result<Self, OwnerError> {
        let mut access = binding.map(crate::autonomous_sim::evidence::MemoryEvidenceAccess::reader);
        Self::spawn(move |job| {
            job.original.evidence_with_access(
                &job.current,
                &job.request,
                job.until,
                access.as_mut(),
            )
        })
    }
    fn spawn(
        mut read: impl FnMut(Job) -> Result<Value, OwnerError> + Send + 'static,
    ) -> Result<Self, OwnerError> {
        let (requests, rx) = mpsc::sync_channel::<Job>(1);
        let (tx, results) = mpsc::sync_channel(1);
        build(
            "ordinary evidence source worker",
            thread::Builder::new()
                .name("learning-evidence-source".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        if tx.send(read(job)).is_err() {
                            break;
                        }
                    }
                }),
        )?;
        Ok(Self {
            requests,
            results,
            busy: false,
            pending: None,
        })
    }
    pub(super) const fn pending(&self) -> bool {
        self.pending.is_some()
    }
    fn reap(&mut self) -> Result<Option<Result<Value, OwnerError>>, OwnerError> {
        match self.results.try_recv() {
            Ok(value) => {
                self.busy = false;
                Ok(Some(value))
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(OwnerError::Scope),
        }
    }
    pub(super) fn begin(
        &mut self,
        owner: &mut LearningOwner,
        capture: Option<&Capture>,
        request: LearningEvidenceRequest,
    ) -> Result<Option<Value>, OwnerError> {
        if self.pending()
            || matches!(owner.phase, Phase::Completed | Phase::Stopped)
            || !build("idle evidence device", owner.device.observe())?
                .velocity()
                .is_stationary()
        {
            return Err(OwnerError::Scope);
        }
        let _ = self.reap()?;
        let work = build(
            "original evidence query charge",
            owner.budget.reserve(TaskWorkKind::StateQuery, owner.at),
        )?;
        let task = owner.budget.declaration().identity();
        let wait = build(
            "original evidence task remainder",
            task.deadline().checked_duration_since(owner.at),
        )?
        .min(Duration::from_millis(100));
        let until = build("nonrenewable evidence deadline", owner.at.checked_add(wait))?;
        let wall = Instant::now().checked_add(wait).ok_or(OwnerError::Scope)?;
        let cause = task
            .session()
            .as_u128()
            .checked_add(u128::from(work.ordinal()))
            .ok_or(OwnerError::Scope)?;
        let receipt = json!({"context_profile":"learning-context-evidence-read-v1","historical_only":true,
            "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),
            "cause":format!("{cause:032x}"),"selection":request,"query_ordinal":work.ordinal(),
            "requested_at_nanos":work.reserved_at().as_nanos(),"deadline_nanos":until.as_nanos(),
            "clock_kind":"simulation","clock_id":format!("{:032x}",owner.at.domain().id().get()),
            "health":"Pending","execution_authority":false,"result_delivered":false,
            "current_freshness_verified":false,"memory_current_repository_verified":false,
            "producer_authenticated":false,"physical_truth_authenticated":false,"observation_refreshed":false,
            "source_pins_checked":false,"evidence":null,"status":owner.status()});
        let pending = Pending {
            ordinal: work.ordinal(),
            until,
            wall,
            receipt,
        };
        owner
            .archive
            .context_record(pending.ordinal, "admitted", &pending.receipt)?;
        let Some(capture) = capture.filter(|capture| capture.id == request.context()) else {
            return finish(owner, pending, "Binding", None).map(Some);
        };
        if self.busy {
            return finish(owner, pending, "Capacity", None).map(Some);
        }
        if self
            .requests
            .try_send(Job {
                original: capture.catalog.clone(),
                current: owner.archive.context_catalog(),
                request,
                until: wall,
            })
            .is_err()
        {
            return finish(owner, pending, "Capacity", None).map(Some);
        }
        self.busy = true;
        self.pending = Some(pending);
        Ok(None)
    }
    pub(super) fn poll(&mut self, owner: &mut LearningOwner) -> Result<Option<Value>, OwnerError> {
        let result = self.reap()?;
        let Some(pending) = self.pending.as_ref() else {
            return Ok(None);
        };
        let live = Instant::now() < pending.wall
            && owner.at != pending.until
            && pending.until.checked_duration_since(owner.at).is_ok();
        if live && result.is_none() {
            return Ok(None);
        }
        let pending = self.pending.take().ok_or(OwnerError::Scope)?;
        let (health, evidence) = if !live {
            ("Expired", None)
        } else if let Some(Ok(value)) = result {
            ("Prepared", Some(value))
        } else {
            ("SourceUnavailable", None)
        };
        finish(owner, pending, health, evidence).map(Some)
    }
    /// Metadata-only cancellation; never joins a parked IO worker.
    pub(super) fn cancel(&mut self, owner: &LearningOwner) -> Option<(u16, Value)> {
        let mut pending = self.pending.take()?;
        pending.receipt["health"] = json!("Cancelled");
        pending.receipt["completed_at_nanos"] = json!(owner.at.as_nanos());
        pending.receipt["status"] = owner.status();
        Some((pending.ordinal, pending.receipt))
    }
}
fn finish(
    owner: &LearningOwner,
    mut p: Pending,
    health: &str,
    evidence: Option<Value>,
) -> Result<Value, OwnerError> {
    p.receipt["health"] = json!(health);
    p.receipt["completed_at_nanos"] = json!(owner.at.as_nanos());
    p.receipt["status"] = owner.status();
    p.receipt["source_pins_checked"] = json!(evidence.is_some());
    p.receipt["evidence"] = evidence.unwrap_or(Value::Null);
    if build("bounded evidence reply", serde_json::to_vec(&p.receipt))?.len() > 16_384 {
        return Err(OwnerError::Scope);
    }
    owner
        .archive
        .context_record(p.ordinal, "wire", &p.receipt)?;
    Ok(p.receipt)
}

#[cfg(test)]
#[path = "learning_context_evidence_tests.rs"]
mod tests;
