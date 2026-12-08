//! Idle learning queries share the original work ledger; polling never waits for IO.
use super::{LearningOwner, OwnerError, Phase, build};
use crate::autonomous_sim::evidence::{
    MemoryLookupError, MemoryLookupId, MemoryLookupPoll, MemoryLookupService, MemoryLookupValue,
    learning_repository, retention_now,
};
use kinetra_core::{
    CorrelationId, MemoryConditions, MemoryQuery, MemoryScope, MemorySnapshot, RobotId,
    SkillRevision, StateVersion, TaskBudgetContract, Timestamp,
};
use kinetra_platform::process::{MEMORY_IO_SLOTS, MemoryIoBudget};
use kinetra_protocol::MemoryArchive;
use kinetra_runtime::{MemoryIndex, TaskWorkKind, TaskWorkReservation};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};
pub(super) struct Config {
    directory: PathBuf,
    robot: RobotId,
}
impl Config {
    pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<Option<Self>, OwnerError> {
        let args: Vec<_> = args.take(5).collect();
        if args.is_empty() {
            return Ok(None);
        }
        let [flag, path, robot_flag, raw] = args.as_slice() else {
            return Err(OwnerError::Scope);
        };
        let text = raw.to_str().ok_or(OwnerError::Scope)?;
        if flag != "--memory-repository"
            || robot_flag != "--context-robot"
            || text.len() != 32
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(OwnerError::Scope);
        }
        let directory = PathBuf::from(path);
        if !directory.is_absolute() {
            return Err(OwnerError::Scope);
        }
        Ok(Some(Self {
            directory,
            robot: build(
                "learning logical robot",
                RobotId::new(u128::from_str_radix(text, 16).map_err(|_| OwnerError::Scope)?),
            )?,
        }))
    }
}
struct Pending {
    id: MemoryLookupId,
    query: MemoryQuery,
    work: TaskWorkReservation,
    ordinal: u16,
    until: Timestamp,
    wall: Instant,
    receipt: Value,
}
pub(super) struct Cancelled {
    pub(super) ordinal: u16,
    pub(super) receipt: Value,
}
pub(super) struct Reader {
    service: Option<MemoryLookupService>,
    scope: Option<MemoryScope>,
    pending: Option<Pending>,
    retired: Vec<MemoryLookupId>,
    reads: u16,
    access: Option<super::super::evidence::MemoryEvidenceAccess>,
}
impl Reader {
    pub(super) fn bind(config: Option<Config>, owner: &LearningOwner) -> Result<Self, OwnerError> {
        let (service, scope, access) = if let Some(config) = config {
            let scope = build(
                "learning scope",
                MemoryScope::new(
                    owner.budget.declaration().identity().principal(),
                    config.robot,
                ),
            )?;
            learning_repository(&config.directory, scope)?;
            let access =
                super::super::evidence::MemoryEvidenceAccess::new(config.directory.clone(), scope);
            (
                Some(build(
                    "learning ordinary reader",
                    MemoryLookupService::spawn(config.directory, scope),
                )?),
                Some(scope),
                Some(access),
            )
        } else {
            (None, None, None)
        };
        Ok(Self {
            service,
            scope,
            pending: None,
            retired: Vec::with_capacity(MEMORY_IO_SLOTS),
            reads: 0,
            access,
        })
    }
    pub(super) fn evidence_access(&self) -> Option<super::super::evidence::MemoryEvidenceAccess> {
        self.access.clone()
    }
    pub(super) const fn reads(&self) -> u16 {
        self.reads
    }
    pub(super) const fn enabled(&self) -> bool {
        self.scope.is_some()
    }
    pub(super) const fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn begin(
        &mut self,
        owner: &mut LearningOwner,
        text: &str,
    ) -> Result<Option<Value>, OwnerError> {
        use kinetra_core::MotionDevice;
        if self.pending.is_some()
            || self.reads >= kinetra_core::MAX_MEMORY_QUERIES_PER_TASK
            || matches!(owner.phase, Phase::Completed | Phase::Stopped)
            || !build("idle actual stop", owner.device.observe())?
                .velocity()
                .is_stationary()
        {
            return Err(OwnerError::Scope);
        }
        let work = build(
            "original learning query charge",
            owner.budget.reserve(TaskWorkKind::StateQuery, owner.at),
        )?;
        self.reads = self.reads.checked_add(1).ok_or(OwnerError::Scope)?;
        let task = owner.budget.declaration().identity();
        let cause = CorrelationId::new(
            task.session()
                .as_u128()
                .checked_add(u128::from(work.ordinal()))
                .ok_or(OwnerError::Scope)?,
        )
        .ok_or(OwnerError::Scope)?;
        let mut receipt = request(owner, text, &work, self.reads, cause);
        self.reap();
        let Some(scope) = self.scope else {
            owner
                .archive
                .memory_record(self.reads, "admitted", &receipt)?;
            receipt["health"] = json!("Disabled");
            return finish(owner, self.reads, receipt).map(Some);
        };
        let retention = retention_now()?.anchor();
        let query = build(
            "original learning historical query",
            MemoryQuery::new(
                scope,
                task,
                text,
                Some(build(
                    "commissioned compatibility",
                    MemoryConditions::new(
                        StateVersion::new(1),
                        build("original motion skill", SkillRevision::new(1))?,
                    ),
                )?),
                Some(retention),
            ),
        )?;
        receipt["principal_id"] = json!(format!("{:032x}", scope.principal().as_u128()));
        receipt["robot_id"] = json!(format!("{:032x}", scope.robot().get()));
        receipt["retention_now_nanos"] = json!(retention.as_nanos());
        receipt["retention_clock_kind"] = json!("realtime");
        receipt["retention_clock_id"] = json!(format!("{:032x}", retention.domain().id().get()));
        let wait = build(
            "original query remainder",
            task.deadline().checked_duration_since(owner.at),
        )?
        .min(Duration::from_millis(100));
        let until = build("original query deadline", owner.at.checked_add(wait))?;
        let wall = Instant::now().checked_add(wait).ok_or(OwnerError::Scope)?;
        let budget = build(
            "nonrenewable learning IO",
            MemoryIoBudget::within_query(task, owner.at, until, wall),
        )?;
        receipt["deadline_nanos"] = json!(until.as_nanos());
        owner
            .archive
            .memory_record(self.reads, "admitted", &receipt)?;
        let service = self.service.as_mut().ok_or(OwnerError::Scope)?;
        match service.submit_query(query.clone(), budget) {
            Ok(id) => {
                self.pending = Some(Pending {
                    id,
                    query,
                    work,
                    ordinal: self.reads,
                    until,
                    wall,
                    receipt,
                });
                Ok(None)
            }
            Err(error) => {
                receipt["health"] = failure_health(&error);
                receipt["reason"] = json!(error.to_string());
                finish(owner, self.reads, receipt).map(Some)
            }
        }
    }
    fn reap(&mut self) {
        let Some(service) = &mut self.service else {
            return;
        };
        let mut index = 0;
        while index < self.retired.len() {
            match service.poll(&self.retired[index]) {
                Ok(MemoryLookupPoll::Pending | MemoryLookupPoll::Expired) => index += 1,
                _ => {
                    self.retired.remove(index);
                }
            }
        }
    }
    pub(super) fn poll(&mut self, owner: &mut LearningOwner) -> Result<Option<Value>, OwnerError> {
        self.reap();
        let Some(pending) = &self.pending else {
            return Ok(None);
        };
        let result = self
            .service
            .as_mut()
            .ok_or(OwnerError::Scope)?
            .poll(&pending.id);
        let live = owner.budget.declaration().identity() == pending.query.task()
            && owner
                .at
                .checked_duration_since(pending.work.reserved_at())
                .is_ok()
            && pending.until.checked_duration_since(owner.at).is_ok()
            && owner.at != pending.until
            && Instant::now() < pending.wall;
        if live && matches!(result, Ok(MemoryLookupPoll::Pending)) {
            return Ok(None);
        }
        let mut pending = self.pending.take().ok_or(OwnerError::Scope)?;
        if !live {
            if matches!(
                result,
                Ok(MemoryLookupPoll::Pending | MemoryLookupPoll::Expired)
            ) {
                if self.retired.len() == MEMORY_IO_SLOTS {
                    return Err(OwnerError::Scope);
                }
                self.retired.push(pending.id);
            }
            pending.receipt["health"] = json!("Expired");
            return finish(owner, pending.ordinal, pending.receipt).map(Some);
        }
        match result {
            Ok(MemoryLookupPoll::Expired) => {
                if self.retired.len() == MEMORY_IO_SLOTS {
                    return Err(OwnerError::Scope);
                }
                self.retired.push(pending.id);
                pending.receipt["health"] = json!("Expired");
            }
            Ok(MemoryLookupPoll::Complete(result)) if live => match *result {
                Ok(MemoryLookupValue::Query(captured)) => {
                    let index = MemoryIndex::from_snapshot(&captured.snapshot);
                    let result = build(
                        "current learning sources",
                        index.query(&pending.query, &*captured),
                    )?;
                    let hits = result
                        .hits()
                        .iter()
                        .map(|r| (*r).clone())
                        .collect::<Vec<_>>();
                    let snapshot = build(
                        "bounded learning hits",
                        MemorySnapshot::new(
                            pending.query.scope(),
                            captured.snapshot.generation(),
                            &hits,
                            &[],
                        ),
                    )?;
                    let bytes = build(
                        "learning snapshot bytes",
                        MemoryArchive::new(snapshot).encode(),
                    )?;
                    if bytes.len() > 5000 {
                        pending.receipt["health"] = json!("Capacity");
                    } else {
                        pending.receipt["health"] = json!("Available");
                        pending.receipt["memory_archive_hex"] = json!(hex(&bytes));
                        pending.receipt["omitted_count"] = json!(result.omitted_count());
                        pending.receipt["exclusions"] = exclusions(result.exclusions());
                    }
                }
                Err(error) => {
                    pending.receipt["health"] = failure_health(&error);
                    pending.receipt["reason"] = json!(error.to_string());
                }
                _ => return Err(OwnerError::Scope),
            },
            _ => pending.receipt["health"] = json!("Unavailable"),
        }
        finish(owner, pending.ordinal, pending.receipt).map(Some)
    }
    pub(super) fn cancel(&mut self, owner: &LearningOwner) -> Option<Cancelled> {
        let mut pending = self.pending.take()?;
        pending.receipt["health"] = json!("Cancelled");
        pending.receipt["completed_at_nanos"] = json!(owner.at.as_nanos());
        Some(Cancelled {
            ordinal: pending.ordinal,
            receipt: pending.receipt,
        })
    }
}
fn request(
    owner: &LearningOwner,
    text: &str,
    work: &TaskWorkReservation,
    ordinal: u16,
    cause: CorrelationId,
) -> Value {
    let task = owner.budget.declaration().identity();
    let limits = owner.budget.declaration().limits();
    json!({"profile":"learning-memory-v1","historical_only":true,"caller_delivery_verified":false,"execution_authority":false,"new_execution":false,
    "principal_id":format!("{:032x}",task.principal().as_u128()),"query_id":format!("{:032x}",cause.as_u128()),"task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),
    "clock_id":format!("{:032x}",task.declared_at().domain().id().get()),"clock_kind":"simulation","declared_at_nanos":task.declared_at().as_nanos(),"task_deadline_nanos":task.deadline().as_nanos(),
    "duration_ms":owner.budget.declaration().duration().as_millis(),"minimum_cues":owner.budget.declaration().minimum_cues(),"original_limits": limits_json(limits),
    "query":text,"requested_at_nanos":work.reserved_at().as_nanos(),"memory_ordinal":ordinal,"query_ordinal":work.ordinal(),"body_version":1,"skill_revision":1,"health":"Pending"})
}
fn finish(
    owner: &mut LearningOwner,
    ordinal: u16,
    mut receipt: Value,
) -> Result<Value, OwnerError> {
    receipt["completed_at_nanos"] = json!(owner.at.as_nanos());
    let archive = owner
        .archive
        .memory_record(ordinal, "completed", &receipt)?;
    receipt
        .as_object_mut()
        .ok_or(OwnerError::Scope)?
        .remove("memory_archive_hex");
    receipt["memory_query_archive"] = archive;
    if build(
        "bounded learning wire receipt",
        serde_json::to_vec(&receipt),
    )?
    .len()
        > 15000
    {
        return Err(OwnerError::Scope);
    }
    Ok(receipt)
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| {
            let table = b"0123456789abcdef";
            [
                char::from(table[usize::from(b >> 4)]),
                char::from(table[usize::from(b & 15)]),
            ]
        })
        .collect()
}
fn exclusions(e: kinetra_core::MemoryExclusions) -> Value {
    json!({"task_scope":e.task_scope,"conditions":e.conditions,"expired":e.expired,"clock_uncertain":e.clock_uncertain,"source_missing":e.source_missing,"source_corrupt":e.source_corrupt,"source_unchecked":e.source_unchecked,"keywords":e.keywords})
}

#[cfg(test)]
#[path = "learning_memory_tests.rs"]
mod tests;

pub(super) fn limits_json(limits: kinetra_core::TaskLimits) -> Value {
    json!({"model_calls":limits.model_calls(),"motions":limits.motion_attempts(),"queries":limits.queries(),"recoveries":limits.recoveries(),"searches":limits.searches(),"candidates":limits.candidates(),"trials":limits.trials()})
}

fn failure_health(error: &MemoryLookupError) -> Value {
    json!(if matches!(error, MemoryLookupError::Expired) {
        "Expired"
    } else {
        "Unavailable"
    })
}
