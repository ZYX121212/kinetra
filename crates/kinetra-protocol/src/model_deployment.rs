//! Strict conversion of immutable model deployment evidence.

use kinetra_core::{
    CorrelationId, ExecutionId, ModelDeploymentAction, ModelDeploymentFailureReason,
    ModelDeploymentLeaseEvidence, ModelDeploymentOutcome, ModelDeploymentReceipt,
    ModelDeploymentSnapshot, ModelId, ModelResourceRequirement, ModelRevision, ResourceCapacity,
    ResourceGeneration, ResourceId,
};

use crate::evidence::{
    decode_resource_lease, decode_timestamp, encode_resource_lease, id, parse_id, required,
    timestamp,
};
use crate::model_state_transport::{decode_backend_failure_code, encode_backend_failure_code};
use crate::{EvidenceError, deployment_wire as dto};

/// Encodes the complete causal receipt, including rejected attempts and leases.
#[must_use]
pub fn encode_model_deployment_receipt(value: &ModelDeploymentReceipt) -> dto::Receipt {
    use ModelDeploymentAction as A;
    let (action, target, from) = match value.action() {
        A::InitialLoad { target } => (dto::Action::InitialLoad, target, None),
        A::Upgrade { from, target } => (dto::Action::Upgrade, target, Some(from)),
        A::Rollback { failed, restored } => (dto::Action::Rollback, restored, Some(failed)),
        A::UnloadActive { target } => (dto::Action::UnloadActive, target, None),
        A::UnloadRollback { target } => (dto::Action::UnloadRollback, target, None),
        A::CleanupCandidate { target } => (dto::Action::CleanupCandidate, target, None),
    };
    dto::Receipt {
        correlation_id: id(value.correlation_id().as_u128()),
        execution_id: id(value.execution_id().as_u128()),
        model_id: id(value.model_id().as_u128()),
        action: action as i32,
        target_revision: target.get(),
        from_revision: from.map(ModelRevision::get),
        before: Some(encode_snapshot(value.before())),
        after: Some(encode_snapshot(value.after())),
        started_at: Some(timestamp(value.started_at())),
        completed_at: Some(timestamp(value.completed_at())),
        evidence: value.lease().map(|evidence| dto::LeaseEvidence {
            requirement: Some(encode_requirement(evidence.requirement())),
            lease: Some(encode_resource_lease(evidence.lease())),
        }),
        outcome: Some(match value.outcome() {
            ModelDeploymentOutcome::Committed => {
                dto::receipt::Outcome::Committed(crate::wire::Empty {})
            }
            ModelDeploymentOutcome::Rejected(reason) => {
                dto::receipt::Outcome::Rejected(encode_rejection(reason))
            }
        }),
    }
}

/// Reconstructs a receipt through the domain's state, time, and lease checks.
///
/// # Errors
///
/// Rejects missing fields, unknown enum values, extraneous action or failure
/// fields, invalid identity/clock data, and inconsistent receipt evidence.
pub fn decode_model_deployment_receipt(
    value: dto::Receipt,
) -> Result<ModelDeploymentReceipt, EvidenceError> {
    use ModelDeploymentAction as A;
    let target = revision(value.target_revision)?;
    let action = match (
        dto::Action::try_from(value.action).ok(),
        value.from_revision,
    ) {
        (Some(dto::Action::InitialLoad), None) => A::InitialLoad { target },
        (Some(dto::Action::Upgrade), Some(from)) => A::Upgrade {
            from: revision(from)?,
            target,
        },
        (Some(dto::Action::Rollback), Some(from)) => A::Rollback {
            failed: revision(from)?,
            restored: target,
        },
        (Some(dto::Action::UnloadActive), None) => A::UnloadActive { target },
        (Some(dto::Action::UnloadRollback), None) => A::UnloadRollback { target },
        (Some(dto::Action::CleanupCandidate), None) => A::CleanupCandidate { target },
        _ => return Err(EvidenceError::Invalid("deployment action")),
    };
    let execution_id = ExecutionId::from_u128(parse_id(&value.execution_id)?);
    let start = decode_timestamp(required(value.started_at, "deployment start")?)?;
    let end = decode_timestamp(required(value.completed_at, "deployment completion")?)?;
    let evidence = value
        .evidence
        .map(|evidence| {
            ModelDeploymentLeaseEvidence::new_observed_attempt(
                decode_requirement(&required(evidence.requirement, "deployment requirement")?)?,
                execution_id,
                start,
                end,
                decode_resource_lease(required(evidence.lease, "deployment lease")?)?,
            )
            .map_err(|_| EvidenceError::Invalid("deployment lease coverage"))
        })
        .transpose()?;
    let outcome = match required(value.outcome, "deployment outcome")? {
        dto::receipt::Outcome::Committed(_) => ModelDeploymentOutcome::Committed,
        dto::receipt::Outcome::Rejected(reason) => {
            ModelDeploymentOutcome::Rejected(decode_rejection(reason)?)
        }
    };
    ModelDeploymentReceipt::new_observed(
        CorrelationId::new(parse_id(&value.correlation_id)?)
            .ok_or(EvidenceError::Invalid("correlation"))?,
        execution_id,
        ModelId::from_u128(parse_id(&value.model_id)?),
        action,
        decode_snapshot(required(value.before, "deployment before")?)?,
        decode_snapshot(required(value.after, "deployment after")?)?,
        start,
        end,
        evidence,
        outcome,
    )
    .map_err(|_| EvidenceError::Invalid("deployment receipt"))
}

pub(crate) fn encode_requirement(value: ModelResourceRequirement) -> dto::ResourceRequirement {
    dto::ResourceRequirement {
        resource_id: id(value.resource_id().as_u128()),
        generation: value.generation().get(),
        units: value.units().get(),
    }
}

pub(crate) fn decode_requirement(
    value: &dto::ResourceRequirement,
) -> Result<ModelResourceRequirement, EvidenceError> {
    Ok(ModelResourceRequirement::new(
        ResourceId::from_u128(parse_id(&value.resource_id)?),
        ResourceGeneration::new(value.generation)
            .ok_or(EvidenceError::Invalid("resource generation"))?,
        ResourceCapacity::new(value.units).ok_or(EvidenceError::Invalid("resource capacity"))?,
    ))
}

fn encode_snapshot(value: ModelDeploymentSnapshot) -> dto::Snapshot {
    dto::Snapshot {
        active: value.active().map(ModelRevision::get),
        rollback: value.rollback().map(ModelRevision::get),
    }
}
fn decode_snapshot(value: dto::Snapshot) -> Result<ModelDeploymentSnapshot, EvidenceError> {
    ModelDeploymentSnapshot::new(
        value.active.map(revision).transpose()?,
        value.rollback.map(revision).transpose()?,
    )
    .map_err(|_| EvidenceError::Invalid("deployment snapshot"))
}
fn revision(value: u64) -> Result<ModelRevision, EvidenceError> {
    ModelRevision::new(value).map_err(|_| EvidenceError::Invalid("model revision"))
}

fn encode_rejection(value: ModelDeploymentFailureReason) -> dto::Rejection {
    use ModelDeploymentFailureReason as R;
    use dto::Failure as F;
    let (reason, code) = match value {
        R::ResourceUnavailable => (F::ResourceUnavailable, None),
        R::CandidateBackend(code) => (F::CandidateBackend, Some(code)),
        R::CandidateValidationMismatch => (F::ValidationMismatch, None),
        R::CandidateUnhealthy => (F::Unhealthy, None),
        R::CandidateLifecycle => (F::Lifecycle, None),
        R::CandidateTime => (F::Time, None),
        R::CandidateCleanupFailed(code) => (F::Cleanup, Some(code)),
        R::ActiveRevisionPresent => (F::ActivePresent, None),
        R::ModelMismatch => (F::ModelMismatch, None),
        R::RevisionNotNewer => (F::RevisionNotNewer, None),
        R::RollbackSlotOccupied => (F::RollbackOccupied, None),
        R::RollbackUnavailable => (F::RollbackUnavailable, None),
        R::UnloadBackend(code) => (F::UnloadBackend, Some(code)),
        R::ResourceReleaseFailed => (F::ResourceRelease, None),
        R::OperationDeadlineExceeded => (F::OperationDeadlineExceeded, None),
        R::CandidateCleanupIncomplete => (F::CandidateCleanupIncomplete, None),
    };
    dto::Rejection {
        reason: reason as i32,
        backend_code: code.map(encode_backend_failure_code),
    }
}
fn decode_rejection(value: dto::Rejection) -> Result<ModelDeploymentFailureReason, EvidenceError> {
    use ModelDeploymentFailureReason as R;
    use dto::Failure as F;
    let code = value
        .backend_code
        .map(decode_backend_failure_code)
        .transpose()
        .map_err(|_| EvidenceError::Invalid("deployment backend code"))?;
    match (F::try_from(value.reason).ok(), code) {
        (Some(F::ResourceUnavailable), None) => Ok(R::ResourceUnavailable),
        (Some(F::CandidateBackend), Some(code)) => Ok(R::CandidateBackend(code)),
        (Some(F::ValidationMismatch), None) => Ok(R::CandidateValidationMismatch),
        (Some(F::Unhealthy), None) => Ok(R::CandidateUnhealthy),
        (Some(F::Lifecycle), None) => Ok(R::CandidateLifecycle),
        (Some(F::Time), None) => Ok(R::CandidateTime),
        (Some(F::Cleanup), Some(code)) => Ok(R::CandidateCleanupFailed(code)),
        (Some(F::ActivePresent), None) => Ok(R::ActiveRevisionPresent),
        (Some(F::ModelMismatch), None) => Ok(R::ModelMismatch),
        (Some(F::RevisionNotNewer), None) => Ok(R::RevisionNotNewer),
        (Some(F::RollbackOccupied), None) => Ok(R::RollbackSlotOccupied),
        (Some(F::RollbackUnavailable), None) => Ok(R::RollbackUnavailable),
        (Some(F::UnloadBackend), Some(code)) => Ok(R::UnloadBackend(code)),
        (Some(F::ResourceRelease), None) => Ok(R::ResourceReleaseFailed),
        (Some(F::OperationDeadlineExceeded), None) => Ok(R::OperationDeadlineExceeded),
        (Some(F::CandidateCleanupIncomplete), None) => Ok(R::CandidateCleanupIncomplete),
        _ => Err(EvidenceError::Invalid("deployment rejection")),
    }
}
