use std::{error::Error, fmt};

use crate::{
    CorrelationId, ExecutionId, HealthStatus, ModelBackendFailureCode, ModelDescriptor, ModelId,
    ModelResourceEligibilityError, ModelResourceLeaseSet, ModelResourceRequirement,
    ModelResourceRole, ModelRevision, ModelValidationEvidence, MotionModelInput, ResourceLease,
    StateSourceId, StateVersion, TimeError, Timestamp,
};

/// Authoritative lifecycle state of one loaded model generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelLifecycleState {
    /// Immutable metadata is registered but no artifact is loaded.
    Registered,
    /// A backend is loading the artifact outside the control path.
    Loading,
    /// Backend resources are loaded but not yet validated.
    Loaded,
    /// Schema and known-answer validation is running.
    Validating,
    /// The model is healthy and eligible to begin inference.
    Ready,
    /// The model is loaded but temporarily ineligible.
    Degraded,
    /// Loading, validation, or runtime health failed.
    Failed,
    /// Backend resources are being released.
    Unloading,
    /// Backend resources have been released permanently for this generation.
    Unloaded,
}

impl ModelLifecycleState {
    /// Returns whether an explicit lifecycle transition is legal.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Registered, Self::Loading)
                | (Self::Loading, Self::Loaded | Self::Failed)
                | (
                    Self::Loaded,
                    Self::Validating | Self::Failed | Self::Unloading
                )
                | (Self::Validating, Self::Ready | Self::Failed)
                | (Self::Ready, Self::Degraded | Self::Failed | Self::Unloading)
                | (Self::Degraded, Self::Ready | Self::Failed | Self::Unloading)
                | (Self::Failed, Self::Unloading)
                | (Self::Unloading, Self::Unloaded | Self::Failed)
        )
    }
}

/// Timestamped authoritative lifecycle transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelLifecycleTransition {
    from: ModelLifecycleState,
    generation: u64,
    occurred_at: Timestamp,
    to: ModelLifecycleState,
}

impl ModelLifecycleTransition {
    /// Validates one transition for a non-zero load generation.
    ///
    /// # Errors
    ///
    /// Returns [`ModelLifecycleError`] for generation zero or an illegal edge.
    pub const fn new(
        generation: u64,
        from: ModelLifecycleState,
        to: ModelLifecycleState,
        occurred_at: Timestamp,
    ) -> Result<Self, ModelLifecycleError> {
        if generation == 0 {
            return Err(ModelLifecycleError::ZeroGeneration);
        }
        if !from.can_transition_to(to) {
            return Err(ModelLifecycleError::IllegalTransition { from, to });
        }
        Ok(Self {
            from,
            generation,
            occurred_at,
            to,
        })
    }
    /// Returns the prior state.
    #[must_use]
    pub const fn from(self) -> ModelLifecycleState {
        self.from
    }
    /// Returns the new state.
    #[must_use]
    pub const fn to(self) -> ModelLifecycleState {
        self.to
    }
    /// Returns the load generation.
    #[must_use]
    pub const fn generation(self) -> u64 {
        self.generation
    }
    /// Returns the authoritative transition time.
    #[must_use]
    pub const fn occurred_at(self) -> Timestamp {
        self.occurred_at
    }
}

/// Invalid model lifecycle mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelLifecycleError {
    /// Load generation zero is reserved.
    ZeroGeneration,
    /// The requested state-machine edge is not legal.
    IllegalTransition {
        /// Authoritative state before the rejected mutation.
        from: ModelLifecycleState,
        /// Requested but illegal next state.
        to: ModelLifecycleState,
    },
}

impl fmt::Display for ModelLifecycleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroGeneration => formatter.write_str("model load generation must be non-zero"),
            Self::IllegalTransition { from, to } => write!(
                formatter,
                "illegal model lifecycle transition {from:?} -> {to:?}"
            ),
        }
    }
}

impl Error for ModelLifecycleError {}

/// Active and retained rollback revisions at one deployment instant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ModelDeploymentSnapshot {
    active: Option<ModelRevision>,
    rollback: Option<ModelRevision>,
}

impl ModelDeploymentSnapshot {
    /// Creates a deployment snapshot with distinct active and rollback slots.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDeploymentReceiptError::DuplicateRevision`] when both
    /// slots name the same immutable revision.
    pub fn new(
        active: Option<ModelRevision>,
        rollback: Option<ModelRevision>,
    ) -> Result<Self, ModelDeploymentReceiptError> {
        if matches!((active, rollback), (Some(active), Some(rollback)) if active == rollback) {
            return Err(ModelDeploymentReceiptError::DuplicateRevision);
        }
        Ok(Self { active, rollback })
    }

    /// Returns the currently selected revision, when one is loaded.
    #[must_use]
    pub const fn active(self) -> Option<ModelRevision> {
        self.active
    }

    /// Returns the warm rollback revision, when retained.
    #[must_use]
    pub const fn rollback(self) -> Option<ModelRevision> {
        self.rollback
    }
}

/// One explicit mutation of a model deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelDeploymentAction {
    /// Loads the first active revision.
    InitialLoad {
        /// Candidate revision.
        target: ModelRevision,
    },
    /// Validates a newer candidate before atomic cutover.
    Upgrade {
        /// Revision kept warm for rollback after cutover.
        from: ModelRevision,
        /// Candidate revision.
        target: ModelRevision,
    },
    /// Restores the retained warm revision after active failure.
    Rollback {
        /// Failed or explicitly rejected active revision.
        failed: ModelRevision,
        /// Previously active revision being restored.
        restored: ModelRevision,
    },
    /// Releases the active revision.
    UnloadActive {
        /// Revision being unloaded.
        target: ModelRevision,
    },
    /// Releases the retained rollback revision.
    UnloadRollback {
        /// Revision being unloaded.
        target: ModelRevision,
    },
    /// Retries cleanup of an unselected candidate retained after failed cleanup.
    CleanupCandidate {
        /// Rejected revision whose resources are being released.
        target: ModelRevision,
    },
}

/// Stable reason why a deployment mutation did not commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelDeploymentFailureReason {
    /// The exclusive deployment resource could not be admitted immediately.
    ResourceUnavailable,
    /// Candidate loading or validation failed inside the adapter.
    CandidateBackend(ModelBackendFailureCode),
    /// Candidate validation evidence contradicted immutable metadata.
    CandidateValidationMismatch,
    /// Candidate health did not permit readiness.
    CandidateUnhealthy,
    /// Candidate lifecycle transitions were invalid.
    CandidateLifecycle,
    /// Candidate lifecycle timestamps were incoherent.
    CandidateTime,
    /// Cleanup of a rejected candidate failed.
    CandidateCleanupFailed(ModelBackendFailureCode),
    /// An initial load was requested while a revision was already selected.
    ActiveRevisionPresent,
    /// The requested model identity differs from the managed deployment.
    ModelMismatch,
    /// An upgrade did not target a strictly newer immutable revision.
    RevisionNotNewer,
    /// A warm rollback slot must be released before another upgrade.
    RollbackSlotOccupied,
    /// No healthy retained revision was available for rollback.
    RollbackUnavailable,
    /// Backend resource release failed.
    UnloadBackend(ModelBackendFailureCode),
    /// The exact deployment-resource lease could not be released.
    ResourceReleaseFailed,
    /// An admitted operation returned at or after its exclusive lease deadline.
    OperationDeadlineExceeded,
    /// Candidate cleanup could not establish coherent lifecycle/time completion.
    CandidateCleanupIncomplete,
}

/// Whether a deployment mutation changed the selected revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelDeploymentOutcome {
    /// The declared before/after transition committed.
    Committed,
    /// No deployment selection changed.
    Rejected(ModelDeploymentFailureReason),
}

/// Exact exclusive resource evidence for one deployment operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelDeploymentLeaseEvidence {
    completed_at: Timestamp,
    execution_id: ExecutionId,
    lease: ResourceLease,
    requirement: ModelResourceRequirement,
    started_at: Timestamp,
}

impl ModelDeploymentLeaseEvidence {
    /// Binds one deployment slot to an exact execution and operation window.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResourceEligibilityError`] for an empty or incoherent
    /// window, substituted registration, wrong execution, insufficient units,
    /// or lease coverage shorter than the operation.
    pub fn new(
        requirement: ModelResourceRequirement,
        execution_id: ExecutionId,
        started_at: Timestamp,
        completed_at: Timestamp,
        lease: ResourceLease,
    ) -> Result<Self, ModelResourceEligibilityError> {
        let evidence =
            Self::new_attempt(requirement, execution_id, started_at, completed_at, lease)?;
        evidence.require_completion_coverage()?;
        Ok(evidence)
    }

    /// Records actual completion of an operation admitted by an exact lease.
    ///
    /// Unlike [`Self::new`], completion may outlive the lease. This proves only
    /// admission, not successful completion authority. A deployment receipt
    /// independently requires full lease coverage before accepting a commit.
    ///
    /// # Errors
    ///
    /// Rejects incoherent or empty operation windows, wrong resource identity,
    /// generation, owner or units, and a lease not live when work began.
    pub fn new_attempt(
        requirement: ModelResourceRequirement,
        execution_id: ExecutionId,
        started_at: Timestamp,
        completed_at: Timestamp,
        lease: ResourceLease,
    ) -> Result<Self, ModelResourceEligibilityError> {
        let duration = completed_at
            .checked_duration_since(started_at)
            .map_err(ModelResourceEligibilityError::InvalidRequestWindow)?;
        if duration.is_zero() {
            return Err(ModelResourceEligibilityError::EmptyRequestWindow);
        }
        Self::new_observed_attempt(requirement, execution_id, started_at, completed_at, lease)
    }

    /// Binds actual observations to admission, allowing equal clock samples.
    ///
    /// Equal samples mean the clock did not resolve elapsed work; they do not
    /// create a zero-length lease or weaken commit coverage checks.
    ///
    /// # Errors
    /// Rejects reversed/foreign-clock observations or incoherent admission evidence.
    pub fn new_observed_attempt(
        requirement: ModelResourceRequirement,
        execution_id: ExecutionId,
        started_at: Timestamp,
        completed_at: Timestamp,
        lease: ResourceLease,
    ) -> Result<Self, ModelResourceEligibilityError> {
        completed_at
            .checked_duration_since(started_at)
            .map_err(ModelResourceEligibilityError::InvalidRequestWindow)?;
        let role = ModelResourceRole::DeploymentSlot;
        if lease.resource_id() != requirement.resource_id() {
            return Err(ModelResourceEligibilityError::ResourceMismatch {
                role,
                expected: requirement.resource_id(),
                actual: lease.resource_id(),
            });
        }
        if lease.generation() != requirement.generation() {
            return Err(ModelResourceEligibilityError::GenerationMismatch {
                role,
                expected: requirement.generation(),
                actual: lease.generation(),
            });
        }
        if lease.units().get() < requirement.units().get() {
            return Err(ModelResourceEligibilityError::InsufficientUnits {
                role,
                required: requirement.units(),
                actual: lease.units(),
            });
        }
        if lease.execution_id() != execution_id {
            return Err(ModelResourceEligibilityError::ExecutionMismatch {
                role,
                expected: execution_id,
                actual: lease.execution_id(),
            });
        }
        if !lease
            .is_live_at(started_at)
            .map_err(|error| ModelResourceEligibilityError::InvalidLeaseTime { role, error })?
        {
            return Err(ModelResourceEligibilityError::ExpiredAtRequest(role));
        }
        Ok(Self {
            completed_at,
            execution_id,
            lease,
            requirement,
            started_at,
        })
    }

    fn require_completion_coverage(self) -> Result<(), ModelResourceEligibilityError> {
        let role = ModelResourceRole::DeploymentSlot;
        match self
            .lease
            .valid_until()
            .checked_duration_since(self.completed_at)
        {
            Ok(_) => Ok(()),
            Err(TimeError::BeforeStart { .. }) => {
                Err(ModelResourceEligibilityError::ExpiresBeforeDeadline(role))
            }
            Err(error) => Err(ModelResourceEligibilityError::InvalidLeaseCoverage { role, error }),
        }
    }

    /// Returns the declared deployment resource.
    #[must_use]
    pub const fn requirement(self) -> ModelResourceRequirement {
        self.requirement
    }

    /// Returns the exact admitted lease.
    #[must_use]
    pub const fn lease(self) -> ResourceLease {
        self.lease
    }

    /// Returns the operation execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns when the deployment operation began.
    #[must_use]
    pub const fn started_at(self) -> Timestamp {
        self.started_at
    }

    /// Returns when the deployment operation completed.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
}

/// Immutable, causal receipt for one model deployment attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelDeploymentReceipt {
    action: ModelDeploymentAction,
    after: ModelDeploymentSnapshot,
    before: ModelDeploymentSnapshot,
    completed_at: Timestamp,
    correlation_id: CorrelationId,
    execution_id: ExecutionId,
    lease: Option<ModelDeploymentLeaseEvidence>,
    model_id: ModelId,
    outcome: ModelDeploymentOutcome,
    started_at: Timestamp,
}

impl ModelDeploymentReceipt {
    /// Creates a self-contained deployment receipt.
    ///
    /// Committed operations require exact resource evidence and must match the
    /// action's legal before/after revision transition. Rejected operations
    /// must leave the deployment snapshot unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDeploymentReceiptError`] for invalid time, substituted
    /// lease evidence, missing committed authority, or an impossible state
    /// transition.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        model_id: ModelId,
        action: ModelDeploymentAction,
        before: ModelDeploymentSnapshot,
        after: ModelDeploymentSnapshot,
        started_at: Timestamp,
        completed_at: Timestamp,
        lease: Option<ModelDeploymentLeaseEvidence>,
        outcome: ModelDeploymentOutcome,
    ) -> Result<Self, ModelDeploymentReceiptError> {
        let duration = completed_at
            .checked_duration_since(started_at)
            .map_err(ModelDeploymentReceiptError::InvalidWindow)?;
        if duration.is_zero() {
            return Err(ModelDeploymentReceiptError::EmptyWindow);
        }
        Self::new_observed(
            correlation_id,
            execution_id,
            model_id,
            action,
            before,
            after,
            started_at,
            completed_at,
            lease,
            outcome,
        )
    }

    /// Creates a receipt from actual observations, including equal clock samples.
    ///
    /// Admission leases still have positive windows. Selection, identity and
    /// completion coverage rules are identical to [`Self::new`]. Equal samples
    /// record unresolved elapsed time, never a fabricated minimum duration.
    ///
    /// # Errors
    /// Rejects invalid time, authority, or revision transitions.
    #[allow(clippy::too_many_arguments)]
    pub fn new_observed(
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        model_id: ModelId,
        action: ModelDeploymentAction,
        before: ModelDeploymentSnapshot,
        after: ModelDeploymentSnapshot,
        started_at: Timestamp,
        completed_at: Timestamp,
        lease: Option<ModelDeploymentLeaseEvidence>,
        outcome: ModelDeploymentOutcome,
    ) -> Result<Self, ModelDeploymentReceiptError> {
        completed_at
            .checked_duration_since(started_at)
            .map_err(ModelDeploymentReceiptError::InvalidWindow)?;
        if let ModelDeploymentAction::CleanupCandidate { target } = action {
            if before.active() == Some(target)
                || before.rollback() == Some(target)
                || before != after
            {
                return Err(ModelDeploymentReceiptError::InvalidStateTransition);
            }
        }
        if let Some(evidence) = lease {
            if evidence.execution_id() != execution_id
                || evidence.started_at() != started_at
                || evidence.completed_at() != completed_at
            {
                return Err(ModelDeploymentReceiptError::LeaseEvidenceMismatch);
            }
            if matches!(outcome, ModelDeploymentOutcome::Committed)
                && evidence.require_completion_coverage().is_err()
            {
                return Err(ModelDeploymentReceiptError::LeaseEvidenceMismatch);
            }
            if matches!(
                outcome,
                ModelDeploymentOutcome::Rejected(
                    ModelDeploymentFailureReason::OperationDeadlineExceeded
                )
            ) && completed_at.as_nanos() < evidence.lease().valid_until().as_nanos()
            {
                return Err(ModelDeploymentReceiptError::LeaseEvidenceMismatch);
            }
        }
        match outcome {
            ModelDeploymentOutcome::Committed if lease.is_none() => {
                return Err(ModelDeploymentReceiptError::MissingLease);
            }
            ModelDeploymentOutcome::Committed => {
                if !deployment_transition_matches(action, before, after) {
                    return Err(ModelDeploymentReceiptError::InvalidStateTransition);
                }
            }
            ModelDeploymentOutcome::Rejected(_) if before != after => {
                return Err(ModelDeploymentReceiptError::RejectedStateChanged);
            }
            ModelDeploymentOutcome::Rejected(reason)
                if rejection_requires_lease(reason) && lease.is_none() =>
            {
                return Err(ModelDeploymentReceiptError::MissingLease);
            }
            ModelDeploymentOutcome::Rejected(reason)
                if !rejection_requires_lease(reason) && lease.is_some() =>
            {
                return Err(ModelDeploymentReceiptError::UnexpectedLease);
            }
            ModelDeploymentOutcome::Rejected(_) => {}
        }
        Ok(Self {
            action,
            after,
            before,
            completed_at,
            correlation_id,
            execution_id,
            lease,
            model_id,
            outcome,
            started_at,
        })
    }

    /// Returns the causal correlation identity.
    #[must_use]
    pub const fn correlation_id(self) -> CorrelationId {
        self.correlation_id
    }

    /// Returns the resource-owning operation execution.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the managed model identity.
    #[must_use]
    pub const fn model_id(self) -> ModelId {
        self.model_id
    }

    /// Returns the requested deployment mutation.
    #[must_use]
    pub const fn action(self) -> ModelDeploymentAction {
        self.action
    }

    /// Returns the authoritative state before the attempt.
    #[must_use]
    pub const fn before(self) -> ModelDeploymentSnapshot {
        self.before
    }

    /// Returns the authoritative state after the attempt.
    #[must_use]
    pub const fn after(self) -> ModelDeploymentSnapshot {
        self.after
    }

    /// Returns exact deployment-resource evidence, when admission succeeded.
    #[must_use]
    pub const fn lease(self) -> Option<ModelDeploymentLeaseEvidence> {
        self.lease
    }

    /// Returns whether the mutation committed or failed closed.
    #[must_use]
    pub const fn outcome(self) -> ModelDeploymentOutcome {
        self.outcome
    }

    /// Returns when the attempt began.
    #[must_use]
    pub const fn started_at(self) -> Timestamp {
        self.started_at
    }

    /// Returns when the attempt completed.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
}

const fn rejection_requires_lease(reason: ModelDeploymentFailureReason) -> bool {
    matches!(
        reason,
        ModelDeploymentFailureReason::CandidateBackend(_)
            | ModelDeploymentFailureReason::CandidateValidationMismatch
            | ModelDeploymentFailureReason::CandidateUnhealthy
            | ModelDeploymentFailureReason::CandidateLifecycle
            | ModelDeploymentFailureReason::CandidateTime
            | ModelDeploymentFailureReason::CandidateCleanupFailed(_)
            | ModelDeploymentFailureReason::UnloadBackend(_)
            | ModelDeploymentFailureReason::ResourceReleaseFailed
            | ModelDeploymentFailureReason::OperationDeadlineExceeded
            | ModelDeploymentFailureReason::CandidateCleanupIncomplete
    )
}

fn deployment_transition_matches(
    action: ModelDeploymentAction,
    before: ModelDeploymentSnapshot,
    after: ModelDeploymentSnapshot,
) -> bool {
    match action {
        ModelDeploymentAction::InitialLoad { target } => {
            before == ModelDeploymentSnapshot::default()
                && after.active() == Some(target)
                && after.rollback().is_none()
        }
        ModelDeploymentAction::Upgrade { from, target } => {
            target.get() > from.get()
                && before.active() == Some(from)
                && before.rollback().is_none()
                && after.active() == Some(target)
                && after.rollback() == Some(from)
        }
        ModelDeploymentAction::Rollback { failed, restored } => {
            before.active() == Some(failed)
                && before.rollback() == Some(restored)
                && after.active() == Some(restored)
                && after.rollback() == Some(failed)
        }
        ModelDeploymentAction::UnloadActive { target } => {
            before.active() == Some(target)
                && after.active().is_none()
                && after.rollback() == before.rollback()
        }
        ModelDeploymentAction::UnloadRollback { target } => {
            before.rollback() == Some(target)
                && after.rollback().is_none()
                && after.active() == before.active()
        }
        ModelDeploymentAction::CleanupCandidate { target } => {
            before == after && before.active() != Some(target) && before.rollback() != Some(target)
        }
    }
}

/// Invalid model deployment receipt or snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentReceiptError {
    /// Active and rollback slots named the same revision.
    DuplicateRevision,
    /// Operation completion preceded its start or used another clock.
    InvalidWindow(TimeError),
    /// A deployment mutation must have a non-empty operation interval.
    EmptyWindow,
    /// Lease evidence contradicted the owner, interval, or declared outcome.
    LeaseEvidenceMismatch,
    /// A post-admission mutation had no exclusive deployment-resource evidence.
    MissingLease,
    /// A pre-admission rejection claimed a deployment-resource lease.
    UnexpectedLease,
    /// A committed action did not match its before/after snapshots.
    InvalidStateTransition,
    /// A rejected action changed the authoritative deployment snapshot.
    RejectedStateChanged,
}

impl fmt::Display for ModelDeploymentReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRevision => {
                formatter.write_str("active and rollback model revisions must differ")
            }
            Self::InvalidWindow(error) => write!(formatter, "invalid deployment window: {error}"),
            Self::EmptyWindow => formatter.write_str("deployment window must be non-empty"),
            Self::LeaseEvidenceMismatch => {
                formatter.write_str("deployment lease evidence does not match the receipt")
            }
            Self::MissingLease => {
                formatter.write_str("admitted deployment attempt is missing resource evidence")
            }
            Self::UnexpectedLease => {
                formatter.write_str("pre-admission deployment rejection has resource evidence")
            }
            Self::InvalidStateTransition => {
                formatter.write_str("deployment action does not match its state transition")
            }
            Self::RejectedStateChanged => {
                formatter.write_str("rejected deployment changed authoritative state")
            }
        }
    }
}

impl Error for ModelDeploymentReceiptError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidWindow(error) => Some(error),
            Self::DuplicateRevision
            | Self::EmptyWindow
            | Self::LeaseEvidenceMismatch
            | Self::MissingLease
            | Self::UnexpectedLease
            | Self::InvalidStateTransition
            | Self::RejectedStateChanged => None,
        }
    }
}

/// Versioned, owned, time-bounded model health evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelHealth {
    generation: u64,
    observed_at: Timestamp,
    source: StateSourceId,
    status: HealthStatus,
    valid_until: Timestamp,
    version: StateVersion,
}

impl ModelHealth {
    /// Creates health evidence with a half-open validity interval.
    ///
    /// # Errors
    ///
    /// Rejects generation zero or invalid validity timestamps.
    pub fn new(
        generation: u64,
        status: HealthStatus,
        source: StateSourceId,
        version: StateVersion,
        observed_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, ModelHealthError> {
        if generation == 0 {
            return Err(ModelHealthError::ZeroGeneration);
        }
        valid_until
            .checked_duration_since(observed_at)
            .map_err(ModelHealthError::InvalidValidity)?;
        Ok(Self {
            generation,
            observed_at,
            source,
            status,
            valid_until,
            version,
        })
    }
    /// Returns the load generation.
    #[must_use]
    pub const fn generation(self) -> u64 {
        self.generation
    }
    /// Returns health status.
    #[must_use]
    pub const fn status(self) -> HealthStatus {
        self.status
    }
    /// Returns the authoritative source.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }
    /// Returns the source-owned version.
    #[must_use]
    pub const fn version(self) -> StateVersion {
        self.version
    }
    /// Returns observation time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns the exclusive validity deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
    /// Returns whether health is eligible at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelHealthError::InvalidCheckTime`] for incomparable time.
    pub fn is_eligible_at(self, checked_at: Timestamp) -> Result<bool, ModelHealthError> {
        checked_at
            .checked_duration_since(self.observed_at)
            .map_err(ModelHealthError::InvalidCheckTime)?;
        Ok(self.status == HealthStatus::Healthy
            && checked_at.as_nanos() < self.valid_until.as_nanos())
    }
}

/// Invalid model health evidence or comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelHealthError {
    /// Load generation zero is reserved.
    ZeroGeneration,
    /// Observation and validity timestamps were incoherent.
    InvalidValidity(TimeError),
    /// Eligibility was checked using incoherent time.
    InvalidCheckTime(TimeError),
}

impl fmt::Display for ModelHealthError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroGeneration => formatter.write_str("model health generation must be non-zero"),
            Self::InvalidValidity(error) => {
                write!(formatter, "invalid model health validity: {error}")
            }
            Self::InvalidCheckTime(error) => {
                write!(formatter, "invalid model health check time: {error}")
            }
        }
    }
}

impl Error for ModelHealthError {}

/// Immutable proof that one model generation was eligible for inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelEligibilityEvidence {
    descriptor: ModelDescriptor,
    health: ModelHealth,
    ready_transition: ModelLifecycleTransition,
    resource_leases: ModelResourceLeaseSet,
    validation: ModelValidationEvidence,
}

impl ModelEligibilityEvidence {
    /// Binds readiness, validation, and health for one immutable descriptor.
    ///
    /// Health may be observed before readiness (for example at validation
    /// entry), but must belong to this generation and remain eligible when the
    /// ready transition actually occurs. Future or expired health is rejected.
    ///
    /// # Errors
    ///
    /// Rejects contradictory generations, states, descriptors, or health.
    pub fn new(
        descriptor: ModelDescriptor,
        ready_transition: ModelLifecycleTransition,
        validation: ModelValidationEvidence,
        health: ModelHealth,
    ) -> Result<Self, ModelEligibilityError> {
        Self::new_resource_set(
            &descriptor,
            ready_transition,
            validation,
            health,
            &ModelResourceLeaseSet::default(),
        )
    }

    /// Binds readiness, validation, health, and finite resource admission.
    ///
    /// Exact execution ownership and deadline coverage are validated when the
    /// evidence is bound to a request through [`Self::is_eligible_for`].
    ///
    /// # Errors
    ///
    /// Rejects contradictory lifecycle evidence or a lease whose presence
    /// differs from the immutable descriptor requirement.
    pub fn new_with_resource_lease(
        descriptor: ModelDescriptor,
        ready_transition: ModelLifecycleTransition,
        validation: ModelValidationEvidence,
        health: ModelHealth,
        resource_lease: ResourceLease,
    ) -> Result<Self, ModelEligibilityError> {
        Self::new_resource_set(
            &descriptor,
            ready_transition,
            validation,
            health,
            &ModelResourceLeaseSet::execution_only(resource_lease),
        )
    }

    /// Binds readiness, validation, health, and an exact model-resource set.
    ///
    /// The set may contain CPU-thread, RAM or VRAM byte, and execution-slot
    /// leases. Exact ownership and deadline coverage are validated when this
    /// evidence is bound to a request through [`Self::is_eligible_for`].
    ///
    /// # Errors
    ///
    /// Rejects contradictory lifecycle evidence or a lease-set shape that
    /// differs from the immutable descriptor requirements.
    pub fn new_with_resource_leases(
        descriptor: ModelDescriptor,
        ready_transition: ModelLifecycleTransition,
        validation: ModelValidationEvidence,
        health: ModelHealth,
        resource_leases: &ModelResourceLeaseSet,
    ) -> Result<Self, ModelEligibilityError> {
        Self::new_resource_set(
            &descriptor,
            ready_transition,
            validation,
            health,
            resource_leases,
        )
    }

    fn new_resource_set(
        descriptor: &ModelDescriptor,
        ready_transition: ModelLifecycleTransition,
        validation: ModelValidationEvidence,
        health: ModelHealth,
        resource_leases: &ModelResourceLeaseSet,
    ) -> Result<Self, ModelEligibilityError> {
        if ready_transition.from() != ModelLifecycleState::Validating
            || ready_transition.to() != ModelLifecycleState::Ready
        {
            return Err(ModelEligibilityError::NotReady);
        }
        if !validation.matches_descriptor(*descriptor) {
            return Err(ModelEligibilityError::ValidationMismatch);
        }
        if health.generation() != ready_transition.generation()
            || !health
                .is_eligible_at(ready_transition.occurred_at())
                .map_err(ModelEligibilityError::Health)?
        {
            return Err(ModelEligibilityError::HealthMismatch);
        }
        descriptor
            .requirements()
            .validate_resource_lease_presence(resource_leases)
            .map_err(ModelEligibilityError::Resource)?;
        Ok(Self {
            descriptor: *descriptor,
            health,
            ready_transition,
            resource_leases: *resource_leases,
            validation,
        })
    }

    /// Returns the immutable descriptor validated by this evidence.
    #[must_use]
    pub const fn descriptor(self) -> ModelDescriptor {
        self.descriptor
    }

    /// Returns the transition that made the generation ready.
    #[must_use]
    pub const fn ready_transition(self) -> ModelLifecycleTransition {
        self.ready_transition
    }

    /// Returns backend validation evidence.
    #[must_use]
    pub const fn validation(self) -> ModelValidationEvidence {
        self.validation
    }

    /// Returns versioned health evidence.
    #[must_use]
    pub const fn health(self) -> ModelHealth {
        self.health
    }

    /// Returns exact finite resource admission retained for this inference.
    #[must_use]
    pub const fn resource_lease(self) -> Option<ResourceLease> {
        self.resource_leases.execution()
    }

    /// Returns the exact role-indexed resource admission retained for inference.
    #[must_use]
    pub const fn resource_leases(&self) -> &ModelResourceLeaseSet {
        &self.resource_leases
    }

    /// Checks exact request lineage and health validity at inference start.
    ///
    /// # Errors
    ///
    /// Returns a typed health-time error for incomparable timestamps.
    pub fn is_eligible_for(self, input: &MotionModelInput) -> Result<bool, ModelEligibilityError> {
        let descriptor_matches = input.model_id() == self.descriptor.model_id()
            && input.model_revision() == self.descriptor.revision()
            && input.artifact_digest() == self.descriptor.artifact_digest()
            && input.backend_id() == self.descriptor.backend_id()
            && input.execution_target_id() == self.descriptor.requirements().execution_target_id()
            && input.policy_id() == self.descriptor.policy_id();
        input
            .requested_at()
            .checked_duration_since(self.ready_transition.occurred_at())
            .map_err(ModelEligibilityError::InvalidRequestTime)?;
        let health_is_eligible = self
            .health
            .is_eligible_at(input.requested_at())
            .map_err(ModelEligibilityError::Health)?;
        if !descriptor_matches || !health_is_eligible {
            return Ok(false);
        }
        self.descriptor
            .requirements()
            .validate_resource_leases(
                input.execution_id(),
                input.requested_at(),
                input.deadline(),
                &self.resource_leases,
            )
            .map_err(ModelEligibilityError::Resource)?;
        Ok(true)
    }
}

/// Contradictory or expired model eligibility evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelEligibilityError {
    /// The retained transition did not enter `Ready` from `Validating`.
    NotReady,
    /// Backend validation did not match immutable model metadata.
    ValidationMismatch,
    /// Health did not match the ready generation or cover its transition time.
    HealthMismatch,
    /// Health evidence could not be evaluated coherently.
    Health(ModelHealthError),
    /// Finite model execution-resource evidence was absent or invalid.
    Resource(ModelResourceEligibilityError),
    /// The inference request preceded readiness or used another clock.
    InvalidRequestTime(TimeError),
}

impl fmt::Display for ModelEligibilityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReady => formatter.write_str("model generation was not ready"),
            Self::ValidationMismatch => {
                formatter.write_str("model validation did not match its descriptor")
            }
            Self::HealthMismatch => formatter.write_str("model health did not match readiness"),
            Self::Health(error) => write!(formatter, "model eligibility health failed: {error}"),
            Self::Resource(error) => {
                write!(formatter, "model resource eligibility failed: {error}")
            }
            Self::InvalidRequestTime(error) => {
                write!(formatter, "model request time was not eligible: {error}")
            }
        }
    }
}

impl Error for ModelEligibilityError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Health(error) => Some(error),
            Self::Resource(error) => Some(error),
            Self::InvalidRequestTime(error) => Some(error),
            Self::NotReady | Self::ValidationMismatch | Self::HealthMismatch => None,
        }
    }
}
