//! Bounded reconstruction of one model's recorded deployment history.

use std::{error::Error, fmt};

use crate::{
    ModelDeploymentAction, ModelDeploymentFailureReason, ModelDeploymentOutcome,
    ModelDeploymentReceipt, ModelDeploymentSnapshot, ModelId, ModelResourceRequirement,
    ModelRevision, Timestamp,
};

/// A complete, bounded deployment history beginning with empty model slots.
///
/// This validates recorded selection and resource provenance. It neither loads
/// models nor proves that a backend was healthy or that storage is authentic.
#[derive(Debug, Clone)]
pub struct ModelDeploymentHistory<const CAPACITY: usize> {
    model_id: ModelId,
    resource: ModelResourceRequirement,
    receipts: Vec<ModelDeploymentReceipt>,
    pending_candidate: Option<ModelRevision>,
}

impl<const CAPACITY: usize> ModelDeploymentHistory<CAPACITY> {
    /// Preallocates a history with a fixed receipt limit.
    ///
    /// # Errors
    ///
    /// Rejects zero capacity.
    pub fn new(
        model_id: ModelId,
        resource: ModelResourceRequirement,
    ) -> Result<Self, ModelDeploymentHistoryError> {
        if CAPACITY == 0 {
            return Err(ModelDeploymentHistoryError::Capacity);
        }
        Ok(Self {
            model_id,
            resource,
            receipts: Vec::with_capacity(CAPACITY),
            pending_candidate: None,
        })
    }

    /// Validates and appends one receipt without partial mutation on failure.
    ///
    /// # Errors
    ///
    /// Rejects capacity exhaustion, model or coordinator substitution, duplicate
    /// execution/correlation, noncontiguous selection, regressed time, and cleanup
    /// without a matching retained candidate. Pending cleanup prevents new loads.
    pub fn push(
        &mut self,
        receipt: ModelDeploymentReceipt,
    ) -> Result<(), ModelDeploymentHistoryError> {
        if self.receipts.len() == CAPACITY {
            return Err(ModelDeploymentHistoryError::Capacity);
        }
        if receipt.model_id() != self.model_id {
            return Err(ModelDeploymentHistoryError::Model);
        }
        if receipt
            .lease()
            .is_some_and(|evidence| evidence.requirement() != self.resource)
        {
            return Err(ModelDeploymentHistoryError::Resource);
        }
        if receipt.before() != self.snapshot() {
            return Err(ModelDeploymentHistoryError::Discontinuity);
        }
        if self.receipts.iter().any(|prior| {
            prior.execution_id() == receipt.execution_id()
                || prior.correlation_id() == receipt.correlation_id()
        }) {
            return Err(ModelDeploymentHistoryError::Duplicate);
        }
        if self.receipts.last().is_some_and(|previous| {
            receipt
                .started_at()
                .checked_duration_since(previous.completed_at())
                .is_err()
        }) {
            return Err(ModelDeploymentHistoryError::Time);
        }
        let pending = self.next_pending_candidate(&receipt)?;
        self.receipts.push(receipt);
        self.pending_candidate = pending;
        Ok(())
    }

    fn next_pending_candidate(
        &self,
        receipt: &ModelDeploymentReceipt,
    ) -> Result<Option<ModelRevision>, ModelDeploymentHistoryError> {
        use ModelDeploymentAction as A;
        use ModelDeploymentFailureReason as F;
        use ModelDeploymentOutcome as O;
        match receipt.action() {
            A::CleanupCandidate { target } => {
                if self.pending_candidate != Some(target) {
                    return Err(ModelDeploymentHistoryError::CandidateCleanup);
                }
                Ok(if receipt.outcome() == O::Committed {
                    None
                } else {
                    self.pending_candidate
                })
            }
            A::InitialLoad { target } | A::Upgrade { target, .. } => {
                if self.pending_candidate.is_some() {
                    return Err(ModelDeploymentHistoryError::CandidateCleanup);
                }
                if matches!(
                    receipt.outcome(),
                    O::Rejected(F::CandidateCleanupFailed(_) | F::CandidateCleanupIncomplete)
                ) {
                    if receipt.before().active() == Some(target)
                        || receipt.before().rollback() == Some(target)
                        || !candidate_attempt_matches(receipt)
                    {
                        return Err(ModelDeploymentHistoryError::CandidateCleanup);
                    }
                    Ok(Some(target))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(self.pending_candidate),
        }
    }

    /// Returns a rejected candidate whose cleanup has not yet committed.
    /// This is recorded ownership evidence, not permission to restart its backend.
    #[must_use]
    pub const fn pending_candidate_revision(&self) -> Option<ModelRevision> {
        self.pending_candidate
    }

    /// Returns the model whose selection is reconstructed.
    #[must_use]
    pub const fn model_id(&self) -> ModelId {
        self.model_id
    }

    /// Returns the expected lifecycle coordinator registration.
    #[must_use]
    pub const fn resource(&self) -> ModelResourceRequirement {
        self.resource
    }

    /// Returns the ordered, validated receipt history.
    #[must_use]
    pub fn receipts(&self) -> &[ModelDeploymentReceipt] {
        &self.receipts
    }

    /// Returns the selected revisions after the final receipt.
    #[must_use]
    pub fn snapshot(&self) -> ModelDeploymentSnapshot {
        self.receipts
            .last()
            .map_or_else(ModelDeploymentSnapshot::default, |receipt| receipt.after())
    }

    /// Finds the operation that activated a revision for an entire use interval.
    ///
    /// The inclusive interval covers inference request through policy selection,
    /// not delayed recorder time. Lifecycle operations must have completed by
    /// its start or start strictly after its end, including rejected operations.
    /// This conservative contract excludes use concurrent with lifecycle work.
    /// Work is capacity-bounded and does not allocate. The caller must supply a
    /// complete history captured after the use; this does not prove live health,
    /// artifact authenticity, or the absence of subsequently omitted operations.
    ///
    /// # Errors
    ///
    /// Rejects wrong model, invalid/cross-clock times, concurrent lifecycle work,
    /// or a revision that was not active throughout the interval.
    pub fn validate_active_interval(
        &self,
        model: ModelId,
        revision: ModelRevision,
        started_at: Timestamp,
        ended_at: Timestamp,
    ) -> Result<&ModelDeploymentReceipt, ModelDeploymentUseError> {
        if model != self.model_id {
            return Err(ModelDeploymentUseError::Model);
        }
        ended_at
            .checked_duration_since(started_at)
            .map_err(|_| ModelDeploymentUseError::Time)?;
        let mut activation = None;
        let mut active = None;
        for receipt in &self.receipts {
            if receipt.started_at().domain() != started_at.domain() {
                return Err(ModelDeploymentUseError::Time);
            }
            if receipt.completed_at().as_nanos() <= started_at.as_nanos() {
                if receipt.before().active() != receipt.after().active() {
                    activation = receipt.after().active().map(|_| receipt);
                }
                active = receipt.after().active();
            } else if receipt.started_at().as_nanos() <= ended_at.as_nanos() {
                return Err(ModelDeploymentUseError::LifecycleOverlap);
            } else {
                break;
            }
        }
        if active != Some(revision) {
            return Err(ModelDeploymentUseError::RevisionNotActive);
        }
        activation.ok_or(ModelDeploymentUseError::RevisionNotActive)
    }
}

fn candidate_attempt_matches(receipt: &ModelDeploymentReceipt) -> bool {
    let before = receipt.before();
    match receipt.action() {
        ModelDeploymentAction::InitialLoad { .. } => before == ModelDeploymentSnapshot::default(),
        ModelDeploymentAction::Upgrade { from, target } => {
            before.active() == Some(from)
                && before.rollback().is_none()
                && target.get() > from.get()
        }
        _ => false,
    }
}

/// A model use could not be attributed to a quiescent active deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentUseError {
    /// Inference names another model.
    Model,
    /// Use interval is reversed or incomparable with deployment time.
    Time,
    /// Lifecycle work overlaps inference or policy selection.
    LifecycleOverlap,
    /// The requested revision is not the recorded active revision.
    RevisionNotActive,
}

impl fmt::Display for ModelDeploymentUseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "model use contradicts deployment history: {self:?}")
    }
}
impl Error for ModelDeploymentUseError {}

/// A receipt could not extend the declared deployment history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentHistoryError {
    /// The declared receipt limit is zero or exhausted.
    Capacity,
    /// Receipt model identity differs from the history owner.
    Model,
    /// Receipt coordinator registration differs from the history contract.
    Resource,
    /// Before-state does not continue the previously recorded selection.
    Discontinuity,
    /// An execution or causal correlation has already appeared.
    Duplicate,
    /// Receipt starts before the prior completion or uses a different clock.
    Time,
    /// Cleanup lacked a retained candidate, or loading bypassed pending cleanup.
    CandidateCleanup,
}

impl fmt::Display for ModelDeploymentHistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid model deployment history: {self:?}")
    }
}
impl Error for ModelDeploymentHistoryError {}
