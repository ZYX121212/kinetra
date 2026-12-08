//! Original Context reservation plus independent current Memory capture on the existing IO worker.
use super::super::{AutonomousSim, OwnerError, evidence, setup};
use super::{Input, context_capture, emit_checkpoint, memory_query};
use evidence::{EvidenceCapture, MemoryLookupId, MemoryLookupPoll, MemoryLookupValue};
use kinetra_agent::{
    AgentContextMemoryRecord, AgentContextReadAdmission, AgentContextWireRead, AgentTaskBinding,
};
use kinetra_core::{
    ContextId, MemoryQuery, MemoryRecord, MemorySource, MemorySourceReference, MemorySourceStatus,
    Timestamp,
};
use kinetra_platform::process::MemoryIoBudget;
use kinetra_protocol::{AgentMemoryReadHealth, ContextQueryArchive, ContextQueryOutcome};

pub(super) struct Pending {
    input: Input,
    read: AgentContextWireRead,
    record: AgentContextMemoryRecord,
    lookup: MemoryLookupId,
}
pub(super) enum Started {
    Pending(Box<Pending>),
    Ready(Input, ContextQueryArchive, Option<std::time::Instant>),
}
#[derive(Clone, Copy)]
enum Current<'a> {
    Captured(&'a kinetra_core::MemorySnapshot, &'a dyn MemorySource),
    Unavailable(kinetra_core::ContextMemoryUnavailable),
}
struct Missing;
impl MemorySource for Missing {
    fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
        MemorySourceStatus::Unchecked
    }
}
/// Admission precedes IO and its original task/wall deadline bounds every recapture step.
pub(super) fn begin(
    queries: &context_capture::Queries,
    memory: &mut memory_query::Queries,
    owner: &mut AutonomousSim,
    input: Input,
    now: &impl Fn() -> Timestamp,
    recording: Option<&EvidenceCapture>,
) -> Result<Started, OwnerError> {
    let conditions = memory_query::current_conditions(owner)?;
    let profile = context_capture::profile(owner, Some(conditions));
    let id = ContextId::new(u128::from(input.index) + 1).map_err(|_| OwnerError::Scope)?;
    let read = match context_capture::admit(queries, owner, id, profile, now)? {
        AgentContextReadAdmission::Admitted(read) => *read,
        AgentContextReadAdmission::Rejected(reason) => {
            return Ok(Started::Ready(
                input,
                ContextQueryArchive::new(ContextQueryOutcome::Rejected(reason)),
                None,
            ));
        }
    };
    let original = memory.original().ok_or(OwnerError::Scope)?;
    let binding = setup::build(
        "original context Memory binding",
        AgentTaskBinding::new(
            owner.task.declaration().identity(),
            &kinetra_protocol::encode_agent_task_declaration(owner.task.declaration()),
            now(),
        ),
    )?;
    let record = setup::build(
        "delivered original Memory record",
        AgentContextMemoryRecord::from_archive(
            &setup::build("original Memory bytes", original.encode())?,
            &binding,
            queries.scope(),
        ),
    )?;
    let deadline = read.wall_deadline();
    let budget = MemoryIoBudget::within_query(
        owner.task.declaration().identity(),
        now(),
        read.deadline(),
        deadline,
    );
    let query = setup::build(
        "current context Memory capture",
        MemoryQuery::new(
            queries.scope(),
            owner.task.declaration().identity(),
            record.response().request().terms(),
            Some(conditions),
            Some(evidence::retention_now()?.anchor()),
        ),
    )?;
    let lookup = budget
        .map_err(|_| evidence::MemoryLookupError::Expired)
        .and_then(|budget| memory.recapture(query, budget));
    if let Ok(lookup) = lookup {
        return Ok(Started::Pending(Box::new(Pending {
            input,
            read,
            record,
            lookup,
        })));
    }
    let reason = if matches!(lookup, Err(evidence::MemoryLookupError::Capacity)) {
        kinetra_core::ContextMemoryUnavailable::Capacity
    } else {
        kinetra_core::ContextMemoryUnavailable::Storage
    };
    let archive = finish(
        queries,
        owner,
        read,
        &record,
        Current::Unavailable(reason),
        now,
        recording,
    )?;
    Ok(Started::Ready(input, archive, Some(deadline)))
}
fn finish(
    queries: &context_capture::Queries,
    owner: &mut AutonomousSim,
    read: AgentContextWireRead,
    record: &AgentContextMemoryRecord,
    captured: Current<'_>,
    now: &impl Fn() -> Timestamp,
    recording: Option<&EvidenceCapture>,
) -> Result<ContextQueryArchive, OwnerError> {
    let (snapshot, sources) = match captured {
        Current::Captured(snapshot, sources) => (Some(snapshot), sources),
        Current::Unavailable(_) => (None, &Missing as &dyn MemorySource),
    };
    let current = snapshot.map(kinetra_runtime::MemoryIndex::from_snapshot);
    let mut memory = setup::build(
        "independent current context Memory view",
        record.input(current.as_ref(), sources),
    )?;
    if matches!(
        record.response().health(),
        AgentMemoryReadHealth::Available | AgentMemoryReadHealth::Degraded
    ) {
        if let (
            Current::Unavailable(current_reason),
            kinetra_agent::AgentContextMemoryInput::UnavailableQuery { reason, .. },
        ) = (captured, &mut memory)
        {
            *reason = current_reason;
        }
    }
    let profile = context_capture::profile(owner, Some(memory_query::current_conditions(owner)?));
    context_capture::finish(
        queries,
        owner,
        context_capture::Completion {
            read,
            profile,
            retention_now: Some(evidence::retention_now()?.anchor()),
            memory,
        },
        now,
        recording,
    )
}
pub(super) fn poll(
    pending: &mut Option<Box<Pending>>,
    queries: &context_capture::Queries,
    memory: &mut memory_query::Queries,
    owner: &mut AutonomousSim,
    now: &impl Fn() -> Timestamp,
    recording: Option<&EvidenceCapture>,
) -> Result<Option<(Input, ContextQueryArchive, Option<std::time::Instant>)>, OwnerError> {
    let Some(original) = pending.as_ref() else {
        return Ok(None);
    };
    let result = match memory.poll_context(&original.lookup) {
        Ok(MemoryLookupPoll::Pending) => return Ok(None),
        Ok(MemoryLookupPoll::Complete(result)) => *result,
        _ => Err(evidence::MemoryLookupError::Expired),
    };
    let original = pending.take().ok_or(OwnerError::Scope)?;
    let deadline = original.read.wall_deadline();
    let captured = match result {
        Ok(MemoryLookupValue::Query(captured)) => Some(captured),
        _ => None,
    };
    let archive = finish(
        queries,
        owner,
        original.read,
        &original.record,
        captured.as_deref().map_or(
            Current::Unavailable(kinetra_core::ContextMemoryUnavailable::Storage),
            |captured| Current::Captured(&captured.snapshot, captured as &dyn MemorySource),
        ),
        now,
        recording,
    )?;
    Ok(Some((original.input, archive, Some(deadline))))
}
/// Closure records the original charged refusal without waiting for outstanding file/replay work.
pub(super) fn close(
    pending: &mut Option<Box<Pending>>,
    queries: &context_capture::Queries,
    owner: &mut AutonomousSim,
    now: &impl Fn() -> Timestamp,
    recording: Option<&EvidenceCapture>,
) -> Result<Option<(Input, ContextQueryArchive)>, OwnerError> {
    let Some(original) = pending.take() else {
        return Ok(None);
    };
    let archive = finish(
        queries,
        owner,
        original.read,
        &original.record,
        Current::Unavailable(kinetra_core::ContextMemoryUnavailable::Storage),
        now,
        recording,
    )?;
    Ok(Some((original.input, archive)))
}
pub(super) fn deliver(
    evidence: &mut Option<EvidenceCapture>,
    owner: &AutonomousSim,
    input: &Input,
    archive: &ContextQueryArchive,
    deadline: Option<std::time::Instant>,
    now: &impl Fn() -> Timestamp,
) -> Result<(), OwnerError> {
    let delivered = prepare_delivery(evidence, owner, input.index, archive, deadline, now)?;
    let response = context_capture::response(&delivered)?;
    emit_checkpoint(&response, owner, evidence, input, now)
}

pub(super) fn prepare_delivery(
    evidence: &mut Option<EvidenceCapture>,
    owner: &AutonomousSim,
    input: u16,
    archive: &ContextQueryArchive,
    deadline: Option<std::time::Instant>,
    now: &impl Fn() -> Timestamp,
) -> Result<ContextQueryArchive, OwnerError> {
    let archive = context_capture::bounded(archive)?;
    if let Some(recording) = evidence.as_mut() {
        recording.context_record(input, &archive, owner)?;
    }
    let delivered = if let Some(deadline) = deadline.filter(|deadline| {
        matches!(archive.outcome(), ContextQueryOutcome::Response(_))
            && std::time::Instant::now() >= *deadline
    }) {
        let refused = expired_delivery(&archive, deadline, now())?;
        if let Some(recording) = evidence.as_mut() {
            recording.context_expired_record(input, &refused, owner)?;
        }
        refused
    } else {
        archive
    };
    Ok(delivered)
}

pub(super) fn expired_delivery(
    archive: &ContextQueryArchive,
    deadline: std::time::Instant,
    at: Timestamp,
) -> Result<ContextQueryArchive, OwnerError> {
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        return Err(OwnerError::Scope);
    };
    let wait = setup::build(
        "original Context delivery wait",
        response
            .request()
            .declaration()
            .identity()
            .deadline()
            .checked_duration_since(response.request().requested_at()),
    )?
    .min(std::time::Duration::from_millis(100));
    let elapsed = std::time::Instant::now()
        .checked_duration_since(deadline)
        .and_then(|late| wait.checked_add(late))
        .ok_or(OwnerError::Scope)?;
    let rejection = setup::build(
        "original Context delivery expiry",
        kinetra_protocol::AgentContextQueryRejected::new(
            response.request().clone(),
            at,
            kinetra_protocol::AgentContextRejectionCode::Expired,
            Some(response.ordinal()),
            Some(elapsed),
        ),
    )?;
    let delivered = ContextQueryArchive::new(ContextQueryOutcome::Rejected(Box::new(rejection)));
    setup::build(
        "original Context expiry binding",
        archive.verify_delivery_expiry(&delivered),
    )?;
    Ok(delivered)
}
