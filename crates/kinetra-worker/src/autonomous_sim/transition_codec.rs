//! Versioned original accepted records, decoded solely as untrusted operations.
//! Record claims become meaningful only after independent causal replay regenerates
//! the *entire* canonical byte string. There is no sealed-outcome decoder.
use super::{
    transition_claims as claims,
    transition_values::{CodecError, Reader, Writer, domain},
};
use kinetra_core::{EventId, ExecutionId, IntentId, WorldMotionIntent};
use kinetra_protocol::MAX_TASK_TRANSITION_RECORD_BYTES;
use kinetra_runtime::{
    CapabilityRegistry, TaskJournalRecord, TaskReplayOperation, TaskReplayOperationRecord,
    TaskReplayPlan, TaskTransition,
};
const MAGIC: &[u8] = b"KTR1";

pub(super) fn encode(record: &TaskJournalRecord<WorldMotionIntent>) -> Result<Vec<u8>, CodecError> {
    encode_parts(record.sequence(), record.recorded_at(), record.transition())
}
pub(super) fn encode_parts(
    sequence: usize,
    at: kinetra_core::Timestamp,
    transition: &TaskTransition<WorldMotionIntent>,
) -> Result<Vec<u8>, CodecError> {
    match transition {
        TaskTransition::PlanBound { descriptor, .. }
            if descriptor.required_capabilities().len() > 128 =>
        {
            return Err(CodecError::Bounds);
        }
        TaskTransition::ChildSettled {
            receipt: Some(receipt),
            ..
        } if receipt.ledger().len() > 128 => return Err(CodecError::Bounds),
        _ => {}
    }
    let operation = TaskReplayOperationRecord::from(&kinetra_runtime::TaskReplayRecord::new(
        sequence,
        at,
        transition.clone(),
    ));
    let mut w = Writer::new();
    w.0.extend(
        if matches!(transition, TaskTransition::GoalObserved { .. }) {
            b"KTR2"
        } else {
            MAGIC
        },
    );
    w.size(sequence)?;
    w.time(at);
    let mut op = Writer::new();
    write_operation(&mut op, operation.operation())?;
    w.bytes(&op.0)?;
    let mut claim = Writer::new();
    claims::claims(&mut claim, transition)?;
    w.bytes(&claim.0)?;
    if w.0.len() > MAX_TASK_TRANSITION_RECORD_BYTES {
        return Err(CodecError::Bounds);
    }
    Ok(w.0)
}
pub(super) fn decode(
    bytes: &[u8],
    registry: &CapabilityRegistry,
) -> Result<TaskReplayOperationRecord, CodecError> {
    if bytes.len() > MAX_TASK_TRANSITION_RECORD_BYTES {
        return Err(CodecError::Bounds);
    }
    let observed = bytes.starts_with(b"KTR2");
    let rest = bytes
        .strip_prefix(if observed { b"KTR2".as_slice() } else { MAGIC })
        .ok_or(CodecError::Invalid("record version"))?;
    let mut r = Reader::new(rest);
    let sequence = r.size()?;
    let at = r.time()?;
    let operation_bytes = r.bytes()?;
    let mut op_reader = Reader::new(operation_bytes);
    let operation = read_operation(&mut op_reader, registry)?;
    op_reader.finish()?;
    if observed != matches!(operation, TaskReplayOperation::AcceptObservedGoal { .. }) {
        return Err(CodecError::Invalid("operation version"));
    }
    // Result bytes remain claims. They cannot manufacture a receipt or accepted
    // classification. Re-emitting the original record compares every byte.
    r.bytes()?;
    r.finish()?;
    let mut canonical = Writer::new();
    write_operation(&mut canonical, &operation)?;
    if canonical.0 != operation_bytes {
        return Err(CodecError::Invalid("noncanonical operation"));
    }
    Ok(TaskReplayOperationRecord::new(sequence, at, operation))
}
fn write_operation(w: &mut Writer, op: &TaskReplayOperation) -> Result<(), CodecError> {
    match op {
        TaskReplayOperation::ReserveWork { kind } => {
            w.byte(0);
            w.byte(claims::work(*kind));
        }
        TaskReplayOperation::BindPlan { plan } => {
            w.byte(1);
            w.descriptor(&plan.descriptor)?;
            w.identity(plan.identity);
            w.id(plan.capability.as_u128());
            w.selection(plan.intent.selection());
            w.reservation(plan.reservation)?;
            w.lease(plan.lease);
        }
        TaskReplayOperation::Activate { availability } => {
            w.byte(2);
            w.availability(*availability)?;
        }
        TaskReplayOperation::RefuseActivation { availability } => {
            w.byte(3);
            w.availability(*availability)?;
        }
        TaskReplayOperation::SettleChild {
            execution,
            intent,
            settled_at,
        } => {
            w.byte(4);
            w.id(execution.as_u128());
            w.id(intent.as_u128());
            w.time(*settled_at);
        }
        TaskReplayOperation::ObserveDeadline => w.byte(5),
        TaskReplayOperation::Stop { reason } => {
            w.byte(6);
            w.byte(claims::reason(*reason));
        }
        TaskReplayOperation::AcceptObservedGoal {
            execution,
            intent,
            observation,
        } => {
            w.byte(8);
            w.id(execution.as_u128());
            w.id(intent.as_u128());
            w.id(observation.as_u128());
        }
        TaskReplayOperation::AcceptGoal { execution, intent } => {
            w.byte(7);
            w.id(execution.as_u128());
            w.id(intent.as_u128());
        }
    }
    Ok(())
}
fn read_operation(
    r: &mut Reader<'_>,
    registry: &CapabilityRegistry,
) -> Result<TaskReplayOperation, CodecError> {
    Ok(match r.byte()? {
        0 => TaskReplayOperation::ReserveWork {
            kind: claims::read_work(r.byte()?)?,
        },
        1 => TaskReplayOperation::BindPlan {
            plan: Box::new(TaskReplayPlan {
                descriptor: r.descriptor()?,
                identity: r.identity()?,
                capability: kinetra_core::CapabilityId::from_u128(r.id()?),
                intent: domain("World intent", WorldMotionIntent::new(r.selection()?))?,
                reservation: r.reservation()?,
                lease: r.lease()?,
            }),
        },
        2 => TaskReplayOperation::Activate {
            availability: r.availability(registry)?,
        },
        3 => TaskReplayOperation::RefuseActivation {
            availability: r.availability(registry)?,
        },
        4 => TaskReplayOperation::SettleChild {
            execution: ExecutionId::from_u128(r.id()?),
            intent: IntentId::from_u128(r.id()?),
            settled_at: r.time()?,
        },
        5 => TaskReplayOperation::ObserveDeadline,
        6 => TaskReplayOperation::Stop {
            reason: claims::read_reason(r.byte()?)?,
        },
        7 => TaskReplayOperation::AcceptGoal {
            execution: ExecutionId::from_u128(r.id()?),
            intent: IntentId::from_u128(r.id()?),
        },
        8 => TaskReplayOperation::AcceptObservedGoal {
            execution: ExecutionId::from_u128(r.id()?),
            intent: IntentId::from_u128(r.id()?),
            observation: EventId::from_u128(r.id()?),
        },
        _ => return Err(CodecError::Invalid("operation kind")),
    })
}
