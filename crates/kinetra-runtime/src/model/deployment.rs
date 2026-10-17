use std::{error::Error, fmt};

use kinetra_core::{
    BoundModelStateInput, BoundModelStateOutput, CorrelationId, ExecutionId, ModelDeploymentAction,
    ModelDeploymentFailureReason, ModelDeploymentLeaseEvidence, ModelDeploymentOutcome,
    ModelDeploymentReceipt, ModelDeploymentReceiptError, ModelDeploymentSnapshot, ModelDescriptor,
    ModelId, ModelInferenceBackend, ModelLifecycleState, ModelResourceEligibilityError,
    ModelResourceLeaseSet, ModelResourceRequirement, ModelStateInferenceBackend, ModelStatePayload,
    MotionModelInput, MotionModelReceipt, Timestamp,
};

use super::recording::DeploymentRecording;
use crate::ResourceRegistry;
use kinetra_core::{
    ModelDeploymentReceiptSink, ModelDeploymentRecordingError, ModelDeploymentRecordingStatus,
};

#[derive(Clone, Copy)]
enum DeploymentSlot {
    Active,
    Rollback,
}

#[derive(Debug, Clone, Copy)]
struct ObservedDeploymentAttempt {
    correlation_id: CorrelationId,
    execution_id: ExecutionId,
    action: ModelDeploymentAction,
    before: ModelDeploymentSnapshot,
    admission: ModelDeploymentLeaseEvidence,
}

#[derive(Debug, Clone, Copy)]
enum CoordinatorLeaseState {
    Held,
    Released,
    ReleaseFailed,
}

#[derive(Debug, Clone, Copy)]
struct ObservedLoadAttempt {
    operation: ObservedDeploymentAttempt,
    failure: ModelDeploymentFailureReason,
    lease_state: CoordinatorLeaseState,
}

#[derive(Debug, Clone, Copy)]
struct ObservedSelectedAttempt {
    operation: ObservedDeploymentAttempt,
    lease_state: CoordinatorLeaseState,
    backend_outcome: Option<Result<(), ModelDeploymentFailureReason>>,
}

struct SelectedOperationRequest {
    correlation_id: CorrelationId,
    execution_id: ExecutionId,
    priority: u8,
    lease_until: Timestamp,
    action: ModelDeploymentAction,
}

#[derive(Clone, Copy)]
enum LoadSelection {
    Initial,
    Upgrade,
}

struct ObservedLoadRequest {
    correlation_id: CorrelationId,
    execution_id: ExecutionId,
    priority: u8,
    descriptor: ModelDescriptor,
    lease_until: Timestamp,
    health_until: Timestamp,
    selection: LoadSelection,
}

use super::runner::{
    HeterogeneousModelRunError, ModelLoadTiming, ModelRunnerError, ModelUnloadTiming,
    MotionInferenceRunner,
};

/// Bounded model deployment owner with atomic candidate cutover and rollback.
///
/// The manager keeps at most one active and one warm rollback revision. Load,
/// selection, and unload attempts require one exclusive arbiter-owned deployment
/// resource and retain an accepted or rejected result in a bounded receipt ring.
/// Failed candidate cleanup retains its owner outside selection and blocks new
/// loads until explicit cleanup succeeds. At most two backend owners coexist:
/// active plus rollback, or active plus a candidate (including failed cleanup).
/// Health failure notification closes inference locally. Candidate loading and
/// unloading occur only on the caller's
/// deployment worker; this type must never run on an actuator control path.
#[derive(Debug)]
pub struct ModelDeploymentManager<
    B,
    const INFERENCE_RECEIPT_CAPACITY: usize,
    const DEPLOYMENT_RECEIPT_CAPACITY: usize,
> where
    B: ModelInferenceBackend,
{
    active: Option<MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>>,
    pending_candidate: Option<MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>>,
    pending_cleanup_observation: Option<ObservedDeploymentAttempt>,
    pending_load_observation: Option<ObservedLoadAttempt>,
    pending_selected_observation: Option<ObservedSelectedAttempt>,
    last_operation_at: Option<Timestamp>,
    model_id: ModelId,
    next_receipt: usize,
    operation_resource: ModelResourceRequirement,
    receipt_count: usize,
    emitted_receipts: u64,
    recording: DeploymentRecording,
    receipts: [Option<ModelDeploymentReceipt>; DEPLOYMENT_RECEIPT_CAPACITY],
    rollback: Option<MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>>,
}

impl<B, const INFERENCE_RECEIPT_CAPACITY: usize, const DEPLOYMENT_RECEIPT_CAPACITY: usize>
    ModelDeploymentManager<B, INFERENCE_RECEIPT_CAPACITY, DEPLOYMENT_RECEIPT_CAPACITY>
where
    B: ModelInferenceBackend,
{
    /// Creates an empty deployment with fixed inference and receipt bounds.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDeploymentManagerError`] when either compile-time receipt
    /// capacity is zero.
    pub fn new(
        model_id: ModelId,
        operation_resource: ModelResourceRequirement,
    ) -> Result<Self, ModelDeploymentManagerError> {
        if INFERENCE_RECEIPT_CAPACITY == 0 {
            return Err(ModelDeploymentManagerError::ZeroInferenceReceiptCapacity);
        }
        if DEPLOYMENT_RECEIPT_CAPACITY == 0 {
            return Err(ModelDeploymentManagerError::ZeroDeploymentReceiptCapacity);
        }
        Ok(Self {
            active: None,
            pending_candidate: None,
            pending_cleanup_observation: None,
            pending_load_observation: None,
            pending_selected_observation: None,
            last_operation_at: None,
            model_id,
            next_receipt: 0,
            operation_resource,
            receipt_count: 0,
            emitted_receipts: 0,
            recording: DeploymentRecording::default(),
            receipts: [None; DEPLOYMENT_RECEIPT_CAPACITY],
            rollback: None,
        })
    }

    /// Loads and validates the first revision before selecting it.
    ///
    /// Resource conflict, identity mismatch, or candidate failure returns a
    /// rejected receipt and leaves the deployment empty. A successful load is
    /// selected only after the candidate is ready and the operation lease has
    /// been released exactly.
    ///
    /// # Errors
    ///
    /// Returns [`ModelDeploymentManagerError`] only when receipt or resource
    /// evidence itself is incoherent, or a prior candidate still needs cleanup.
    #[allow(clippy::too_many_arguments)]
    pub fn load_initial<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        descriptor: ModelDescriptor,
        backend: B,
        timing: ModelLoadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        validate_operation_window(timing.loading_at(), timing.ready_at())?;
        self.validate_deployment_time(timing.loading_at())?;
        self.ensure_candidate_slot_free()?;
        let before = self.snapshot()?;
        let action = ModelDeploymentAction::InitialLoad {
            target: descriptor.revision(),
        };
        if before.active().is_some() || before.rollback().is_some() {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                None,
                ModelDeploymentFailureReason::ActiveRevisionPresent,
            );
        }
        if descriptor.model_id() != self.model_id {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                None,
                ModelDeploymentFailureReason::ModelMismatch,
            );
        }
        let Some(evidence) = self.admit_operation(
            registry,
            execution_id,
            priority,
            timing.loading_at(),
            timing.ready_at(),
        )?
        else {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                None,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        let candidate = self.prepare_candidate(&descriptor, backend, timing);
        if registry.release(evidence.lease(), execution_id).is_err() {
            let reason = self.handle_candidate_release_failure(candidate, timing.ready_at());
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                Some(evidence),
                reason,
            );
        }
        match candidate {
            Ok(candidate) => {
                self.active = Some(candidate);
                let after = self.snapshot()?;
                self.committed(
                    correlation_id,
                    execution_id,
                    action,
                    before,
                    after,
                    timing.loading_at(),
                    timing.ready_at(),
                    evidence,
                )
            }
            Err(reason) => self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                Some(evidence),
                reason,
            ),
        }
    }

    /// Loads a newer candidate and atomically retains the prior active revision.
    ///
    /// A candidate never replaces the active runner until load, validation,
    /// health, and operation-resource release all succeed. One warm rollback
    /// slot is preserved; callers must explicitly unload it before another
    /// upgrade.
    ///
    /// # Errors
    ///
    /// Returns a typed missing-active, pending-cleanup, or evidence-construction error.
    #[allow(clippy::too_many_arguments)]
    pub fn upgrade<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        descriptor: ModelDescriptor,
        backend: B,
        timing: ModelLoadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        validate_operation_window(timing.loading_at(), timing.ready_at())?;
        self.validate_deployment_time(timing.loading_at())?;
        self.ensure_candidate_slot_free()?;
        let from = self
            .active
            .as_ref()
            .map(|runner| runner.descriptor().revision())
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?;
        let before = self.snapshot()?;
        let action = ModelDeploymentAction::Upgrade {
            from,
            target: descriptor.revision(),
        };
        let precondition = if descriptor.model_id() != self.model_id {
            Some(ModelDeploymentFailureReason::ModelMismatch)
        } else if descriptor.revision().get() <= from.get() {
            Some(ModelDeploymentFailureReason::RevisionNotNewer)
        } else if self.rollback.is_some() {
            Some(ModelDeploymentFailureReason::RollbackSlotOccupied)
        } else {
            None
        };
        if let Some(reason) = precondition {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                None,
                reason,
            );
        }
        let Some(evidence) = self.admit_operation(
            registry,
            execution_id,
            priority,
            timing.loading_at(),
            timing.ready_at(),
        )?
        else {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                None,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        let candidate = self.prepare_candidate(&descriptor, backend, timing);
        if registry.release(evidence.lease(), execution_id).is_err() {
            let reason = self.handle_candidate_release_failure(candidate, timing.ready_at());
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                Some(evidence),
                reason,
            );
        }
        match candidate {
            Ok(candidate) => {
                let Some(previous) = self.active.take() else {
                    return Err(ModelDeploymentManagerError::StateInvariant);
                };
                self.rollback = Some(previous);
                self.active = Some(candidate);
                let after = self.snapshot()?;
                self.committed(
                    correlation_id,
                    execution_id,
                    action,
                    before,
                    after,
                    timing.loading_at(),
                    timing.ready_at(),
                    evidence,
                )
            }
            Err(reason) => self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.loading_at(),
                timing.ready_at(),
                Some(evidence),
                reason,
            ),
        }
    }

    /// Loads the initial candidate with observed backend times and an exclusive deadline.
    ///
    /// Readiness and lease validity are checked at cutover after exact coordinator
    /// release. Failure never selects the candidate. Compensating cleanup stays
    /// on the deployment worker; no native call runs on the actuator control path.
    /// The clock must be trusted, nonblocking, monotonic and use one domain.
    ///
    /// # Errors
    /// Returns admission/time/recording errors. A clock-interrupted load remains
    /// owned; call [`Self::complete_failed_load_observed`] to record its rejection
    /// and cleanup, never to resume promotion. A returned cleanup-incomplete
    /// receipt requires a separately admitted candidate cleanup attempt.
    #[allow(clippy::too_many_arguments)]
    pub fn load_initial_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        descriptor: ModelDescriptor,
        backend: B,
        lease_until: Timestamp,
        health_until: Timestamp,
        now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.load_candidate_observed(
            registry,
            &ObservedLoadRequest {
                correlation_id,
                execution_id,
                priority,
                descriptor,
                lease_until,
                health_until,
                selection: LoadSelection::Initial,
            },
            backend,
            now,
        )
    }

    /// Observes an upgrade and preserves the old active revision as warm rollback.
    ///
    /// Selection changes only after validation, fresh health, a live exclusive
    /// deadline and exact coordinator release. See [`Self::load_initial_observed`]
    /// for clock recovery and cleanup semantics. The rollback slot must be empty.
    ///
    /// # Errors
    /// Returns missing-active, pending-owner, clock, recording or evidence errors.
    #[allow(clippy::too_many_arguments)]
    pub fn upgrade_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        descriptor: ModelDescriptor,
        backend: B,
        lease_until: Timestamp,
        health_until: Timestamp,
        now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.load_candidate_observed(
            registry,
            &ObservedLoadRequest {
                correlation_id,
                execution_id,
                priority,
                descriptor,
                lease_until,
                health_until,
                selection: LoadSelection::Upgrade,
            },
            backend,
            now,
        )
    }

    fn load_candidate_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        request: &ObservedLoadRequest,
        backend: B,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let start = now();
        self.validate_deployment_time(start)?;
        self.ensure_candidate_slot_free()?;
        validate_operation_window(start, request.lease_until)?;
        validate_operation_window(start, request.health_until)?;
        let before = self.snapshot()?;
        let (action, rejection) = self.observed_load_precondition(request, before)?;
        if let Some(reason) = rejection {
            return self.observed_load_pre_rejection(request, action, before, start, reason);
        }
        let Some(admission) = self.admit_operation(
            registry,
            request.execution_id,
            request.priority,
            start,
            request.lease_until,
        )?
        else {
            return self.observed_load_pre_rejection(
                request,
                action,
                before,
                start,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        let operation = ObservedDeploymentAttempt {
            correlation_id: request.correlation_id,
            execution_id: request.execution_id,
            action,
            before,
            admission,
        };
        self.pending_load_observation = Some(ObservedLoadAttempt {
            operation,
            failure: ModelDeploymentFailureReason::CandidateTime,
            lease_state: CoordinatorLeaseState::Held,
        });
        self.pending_candidate = Some(
            MotionInferenceRunner::new(request.descriptor, backend)
                .map_err(ModelDeploymentManagerError::Runner)?,
        );
        let mut latest = start;
        let mut clock_error = None;
        let mut entry = Some(start);
        let result = self
            .pending_candidate
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?
            .load_and_validate_before(request.health_until, Some(request.lease_until), || {
                let observed = entry.take().unwrap_or_else(&mut now);
                match observed.checked_duration_since(latest) {
                    Ok(_) => latest = observed,
                    Err(error) => clock_error = Some(error),
                }
                observed
            });
        self.last_operation_at = Some(latest);
        if let Some(error) = clock_error {
            return Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(error),
            ));
        }
        if let Err(error) = result {
            self.set_load_failure(candidate_failure_reason(error))?;
            return self.complete_failed_load_observed(registry, now);
        }
        self.cutover_observed_load(registry, request.health_until, &mut now)
    }

    fn observed_load_precondition(
        &self,
        request: &ObservedLoadRequest,
        before: ModelDeploymentSnapshot,
    ) -> Result<
        (ModelDeploymentAction, Option<ModelDeploymentFailureReason>),
        ModelDeploymentManagerError,
    > {
        let target = request.descriptor.revision();
        let (action, reason) = match request.selection {
            LoadSelection::Initial => (
                ModelDeploymentAction::InitialLoad { target },
                (before.active().is_some() || before.rollback().is_some())
                    .then_some(ModelDeploymentFailureReason::ActiveRevisionPresent),
            ),
            LoadSelection::Upgrade => {
                let from = before
                    .active()
                    .ok_or(ModelDeploymentManagerError::NoActiveRevision)?;
                let reason = if target.get() <= from.get() {
                    Some(ModelDeploymentFailureReason::RevisionNotNewer)
                } else if before.rollback().is_some() {
                    Some(ModelDeploymentFailureReason::RollbackSlotOccupied)
                } else {
                    None
                };
                (ModelDeploymentAction::Upgrade { from, target }, reason)
            }
        };
        Ok((
            action,
            if request.descriptor.model_id() == self.model_id {
                reason
            } else {
                Some(ModelDeploymentFailureReason::ModelMismatch)
            },
        ))
    }

    fn observed_load_pre_rejection(
        &mut self,
        request: &ObservedLoadRequest,
        action: ModelDeploymentAction,
        before: ModelDeploymentSnapshot,
        at: Timestamp,
        reason: ModelDeploymentFailureReason,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let receipt = ModelDeploymentReceipt::new_observed(
            request.correlation_id,
            request.execution_id,
            self.model_id,
            action,
            before,
            before,
            at,
            at,
            None,
            ModelDeploymentOutcome::Rejected(reason),
        )
        .map_err(ModelDeploymentManagerError::Receipt)?;
        self.retain_receipt(&receipt);
        Ok(receipt)
    }

    fn sample_deployment_time(
        &mut self,
        now: &mut impl FnMut() -> Timestamp,
    ) -> Result<Timestamp, ModelDeploymentManagerError> {
        let at = now();
        self.validate_observation_time(at)?;
        self.last_operation_at = Some(at);
        Ok(at)
    }

    fn set_load_failure(
        &mut self,
        failure: ModelDeploymentFailureReason,
    ) -> Result<(), ModelDeploymentManagerError> {
        self.pending_load_observation
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?
            .failure = failure;
        Ok(())
    }

    fn cutover_observed_load<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        health_until: Timestamp,
        now: &mut impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let at = self.sample_deployment_time(now)?;
        let attempt = self
            .pending_load_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if let Some(reason) = self.load_cutover_rejection(&attempt, health_until, at)? {
            self.set_load_failure(reason)?;
            return self.complete_failed_load_observed(registry, now);
        }
        let released = registry
            .release(
                attempt.operation.admission.lease(),
                attempt.operation.execution_id,
            )
            .is_ok();
        self.pending_load_observation
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?
            .lease_state = if released {
            CoordinatorLeaseState::Released
        } else {
            CoordinatorLeaseState::ReleaseFailed
        };
        let at = self.sample_deployment_time(now)?;
        let attempt = self
            .pending_load_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if !released
            || self
                .load_cutover_rejection(&attempt, health_until, at)?
                .is_some()
        {
            return self.finish_observed_load(
                &attempt,
                at,
                ModelDeploymentFailureReason::CandidateCleanupIncomplete,
                false,
            );
        }
        let target = self
            .pending_candidate_descriptor()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?
            .revision();
        let after = match attempt.operation.action {
            ModelDeploymentAction::InitialLoad { .. } => {
                ModelDeploymentSnapshot::new(Some(target), None)
            }
            ModelDeploymentAction::Upgrade { .. } => {
                ModelDeploymentSnapshot::new(Some(target), attempt.operation.before.active())
            }
            _ => return Err(ModelDeploymentManagerError::StateInvariant),
        }
        .map_err(ModelDeploymentManagerError::Receipt)?;
        let receipt =
            self.observed_load_receipt(&attempt, at, after, ModelDeploymentOutcome::Committed)?;
        let candidate = self
            .pending_candidate
            .take()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if matches!(
            attempt.operation.action,
            ModelDeploymentAction::Upgrade { .. }
        ) {
            self.rollback = self.active.take();
        }
        self.active = Some(candidate);
        self.pending_load_observation = None;
        self.retain_receipt(&receipt);
        Ok(receipt)
    }

    fn load_cutover_rejection(
        &self,
        attempt: &ObservedLoadAttempt,
        health_until: Timestamp,
        at: Timestamp,
    ) -> Result<Option<ModelDeploymentFailureReason>, ModelDeploymentManagerError> {
        if at.as_nanos() >= attempt.operation.admission.lease().valid_until().as_nanos() {
            return Ok(Some(
                ModelDeploymentFailureReason::OperationDeadlineExceeded,
            ));
        }
        let candidate = self
            .pending_candidate
            .as_ref()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        Ok(
            (at.as_nanos() >= health_until.as_nanos() || !candidate.is_ready_at(at))
                .then_some(ModelDeploymentFailureReason::CandidateUnhealthy),
        )
    }

    /// Rejects and cleans a clock-interrupted load under its original causal identity.
    ///
    /// Recovery never resumes validation or promotes a candidate. If the original
    /// coordinator has already been released, cleanup is deferred to a new admitted
    /// attempt. Compensating cleanup while held may outlive the lease but cannot
    /// authorize selection. Actual recovery/finalization times are retained.
    ///
    /// # Errors
    /// Rejects absent interrupted loads, bad clocks, and incoherent evidence.
    /// Repeated clock faults retain both the candidate and original operation.
    pub fn complete_failed_load_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let attempt = self
            .pending_load_observation
            .ok_or(ModelDeploymentManagerError::NoPendingLoadObservation)?;
        let start = self.sample_deployment_time(&mut now)?;
        if !matches!(attempt.lease_state, CoordinatorLeaseState::Held) {
            return self.finish_observed_load(
                &attempt,
                start,
                ModelDeploymentFailureReason::CandidateCleanupIncomplete,
                false,
            );
        }
        if registry.active_lease(self.operation_resource.resource_id())
            != Some(attempt.operation.admission.lease())
            && self.pending_candidate_lifecycle() != Some(ModelLifecycleState::Unloading)
        {
            return self.finish_observed_load(
                &attempt,
                start,
                ModelDeploymentFailureReason::CandidateCleanupIncomplete,
                false,
            );
        }
        let candidate = self
            .pending_candidate
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if matches!(
            candidate.lifecycle(),
            ModelLifecycleState::Loading | ModelLifecycleState::Validating
        ) {
            candidate
                .mark_failed(start)
                .map_err(ModelDeploymentManagerError::Runner)?;
        }
        let mut latest = start;
        let mut clock_error = None;
        let mut entry = Some(start);
        let cleanup = candidate.unload_observed(|| {
            let observed = entry.take().unwrap_or_else(&mut now);
            match observed.checked_duration_since(latest) {
                Ok(_) => latest = observed,
                Err(error) => clock_error = Some(error),
            }
            observed
        });
        self.last_operation_at = Some(latest);
        if let Some(error) = clock_error {
            return Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(error),
            ));
        }
        let released = registry
            .release(
                attempt.operation.admission.lease(),
                attempt.operation.execution_id,
            )
            .is_ok();
        let reason = match &cleanup {
            Err(error) => cleanup_failure_reason(*error),
            Ok(_) if !released => ModelDeploymentFailureReason::ResourceReleaseFailed,
            Ok(_) => attempt.failure,
        };
        self.finish_observed_load(&attempt, latest, reason, cleanup.is_ok())
    }

    fn observed_load_receipt(
        &self,
        attempt: &ObservedLoadAttempt,
        at: Timestamp,
        after: ModelDeploymentSnapshot,
        outcome: ModelDeploymentOutcome,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.observed_operation_receipt(&attempt.operation, at, after, outcome)
    }

    fn observed_operation_receipt(
        &self,
        operation: &ObservedDeploymentAttempt,
        at: Timestamp,
        after: ModelDeploymentSnapshot,
        outcome: ModelDeploymentOutcome,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let evidence = ModelDeploymentLeaseEvidence::new_observed_attempt(
            self.operation_resource,
            operation.execution_id,
            operation.admission.started_at(),
            at,
            operation.admission.lease(),
        )
        .map_err(ModelDeploymentManagerError::ResourceEvidence)?;
        ModelDeploymentReceipt::new_observed(
            operation.correlation_id,
            operation.execution_id,
            self.model_id,
            operation.action,
            operation.before,
            after,
            evidence.started_at(),
            at,
            Some(evidence),
            outcome,
        )
        .map_err(ModelDeploymentManagerError::Receipt)
    }

    fn finish_observed_load(
        &mut self,
        attempt: &ObservedLoadAttempt,
        at: Timestamp,
        reason: ModelDeploymentFailureReason,
        cleaned: bool,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let receipt = self.observed_load_receipt(
            attempt,
            at,
            attempt.operation.before,
            ModelDeploymentOutcome::Rejected(reason),
        )?;
        if cleaned {
            self.pending_candidate = None;
        }
        self.pending_load_observation = None;
        self.retain_receipt(&receipt);
        Ok(receipt)
    }

    /// Atomically swaps a failed or rejected active revision with its warm fallback.
    ///
    /// # Errors
    ///
    /// Returns a typed missing-slot or evidence-construction error.
    #[allow(clippy::too_many_arguments)]
    pub fn rollback<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        started_at: Timestamp,
        completed_at: Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        validate_operation_window(started_at, completed_at)?;
        self.validate_deployment_time(started_at)?;
        let failed = self
            .active
            .as_ref()
            .map(|runner| runner.descriptor().revision())
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?;
        let restored = self
            .rollback
            .as_ref()
            .map(|runner| runner.descriptor().revision())
            .ok_or(ModelDeploymentManagerError::NoRollbackRevision)?;
        let before = self.snapshot()?;
        let action = ModelDeploymentAction::Rollback { failed, restored };
        if self.rollback.as_ref().is_none_or(|runner| {
            !runner.is_ready_at(started_at) || !runner.is_ready_at(completed_at)
        }) {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                started_at,
                completed_at,
                None,
                ModelDeploymentFailureReason::RollbackUnavailable,
            );
        }
        let Some(evidence) =
            self.admit_operation(registry, execution_id, priority, started_at, completed_at)?
        else {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                started_at,
                completed_at,
                None,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        if registry.release(evidence.lease(), execution_id).is_err() {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                started_at,
                completed_at,
                Some(evidence),
                ModelDeploymentFailureReason::ResourceReleaseFailed,
            );
        }
        std::mem::swap(&mut self.active, &mut self.rollback);
        let after = self.snapshot()?;
        self.committed(
            correlation_id,
            execution_id,
            action,
            before,
            after,
            started_at,
            completed_at,
            evidence,
        )
    }

    /// Explicitly unloads the active revision without promoting its fallback.
    ///
    /// # Errors
    ///
    /// Returns a typed missing-active, time, or evidence-construction error.
    pub fn unload_active<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        timing: ModelUnloadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.unload_slot(
            DeploymentSlot::Active,
            registry,
            correlation_id,
            execution_id,
            priority,
            timing,
        )
    }

    /// Explicitly unloads the retained rollback revision.
    ///
    /// # Errors
    ///
    /// Returns a typed missing-rollback, time, or evidence-construction error.
    pub fn unload_rollback<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        timing: ModelUnloadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.unload_slot(
            DeploymentSlot::Rollback,
            registry,
            correlation_id,
            execution_id,
            priority,
            timing,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn unload_slot<const RESOURCE_CAPACITY: usize>(
        &mut self,
        slot: DeploymentSlot,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        timing: ModelUnloadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        validate_operation_window(timing.unloading_at(), timing.unloaded_at())?;
        self.validate_deployment_time(timing.unloading_at())?;
        let before = self.snapshot()?;
        let action = match slot {
            DeploymentSlot::Active => ModelDeploymentAction::UnloadActive {
                target: before
                    .active()
                    .ok_or(ModelDeploymentManagerError::NoActiveRevision)?,
            },
            DeploymentSlot::Rollback => ModelDeploymentAction::UnloadRollback {
                target: before
                    .rollback()
                    .ok_or(ModelDeploymentManagerError::NoRollbackRevision)?,
            },
        };
        let Some(evidence) = self.admit_operation(
            registry,
            execution_id,
            priority,
            timing.unloading_at(),
            timing.unloaded_at(),
        )?
        else {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.unloading_at(),
                timing.unloaded_at(),
                None,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        let runner = match slot {
            DeploymentSlot::Active => &mut self.active,
            DeploymentSlot::Rollback => &mut self.rollback,
        };
        let selected = runner
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        let outcome = if selected.lifecycle() == ModelLifecycleState::Unloaded {
            Ok(())
        } else {
            selected.unload(timing).map(|_| ())
        };
        // Retain the coordinator lease throughout the synchronous backend cleanup.
        // Selection is only removed after both cleanup and exact release succeed.
        let released = registry.release(evidence.lease(), execution_id);
        let failure = match (outcome, released) {
            (_, Err(_)) => Some(ModelDeploymentFailureReason::ResourceReleaseFailed),
            (Err(error), Ok(())) => Some(unload_failure_reason(error)),
            (Ok(()), Ok(())) => None,
        };
        if let Some(reason) = failure {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.unloading_at(),
                timing.unloaded_at(),
                Some(evidence),
                reason,
            );
        }
        *runner = None;
        let after = self.snapshot()?;
        self.committed(
            correlation_id,
            execution_id,
            action,
            before,
            after,
            timing.unloading_at(),
            timing.unloaded_at(),
            evidence,
        )
    }

    /// Unloads the active revision with actual completion and finalization times.
    ///
    /// An expired lease cannot authorize removing selection, even if backend
    /// unload succeeded. The closed runner stays owned for a fresh admitted
    /// finalization that does not repeat backend unload. No fallback is promoted.
    /// This synchronous method belongs on the deployment worker, never control.
    /// The supplied clock must be trusted, nonblocking and monotonic in one domain.
    ///
    /// # Errors
    /// Rejects missing slots, invalid time, closed recording and incoherent
    /// evidence. Clock faults retain the original operation; finish it with
    /// [`Self::complete_selected_operation_observed`] before another operation.
    pub fn unload_active_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        lease_until: Timestamp,
        now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.unload_selected_observed(
            DeploymentSlot::Active,
            registry,
            correlation_id,
            execution_id,
            priority,
            lease_until,
            now,
        )
    }

    /// Unloads the warm rollback revision using actual host-clock observations.
    ///
    /// Active selection never changes. The clock and recovery rules are those
    /// of [`Self::unload_active_observed`].
    ///
    /// # Errors
    /// Rejects missing rollback, clock, admission, recording or evidence errors.
    pub fn unload_rollback_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        lease_until: Timestamp,
        now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.unload_selected_observed(
            DeploymentSlot::Rollback,
            registry,
            correlation_id,
            execution_id,
            priority,
            lease_until,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn unload_selected_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        slot: DeploymentSlot,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        lease_until: Timestamp,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let start = now();
        self.validate_deployment_time(start)?;
        let before = self.snapshot()?;
        let action = match slot {
            DeploymentSlot::Active => ModelDeploymentAction::UnloadActive {
                target: before
                    .active()
                    .ok_or(ModelDeploymentManagerError::NoActiveRevision)?,
            },
            DeploymentSlot::Rollback => ModelDeploymentAction::UnloadRollback {
                target: before
                    .rollback()
                    .ok_or(ModelDeploymentManagerError::NoRollbackRevision)?,
            },
        };
        let request = SelectedOperationRequest {
            correlation_id,
            execution_id,
            priority,
            lease_until,
            action,
        };
        if let Some(receipt) = self.begin_observed_selected(registry, &request, before, start)? {
            return Ok(receipt);
        }
        self.observe_selected_unload(registry, slot, start, &mut now)
    }

    /// Restores a warm revision only after observed health and post-release checks.
    ///
    /// Both the original active and rollback remain owned until a committed
    /// swap. Clock recovery always rejects an interrupted swap; it never resumes
    /// promotion. This method performs no backend load or inference.
    ///
    /// # Errors
    /// Rejects missing slots, clock, admission, recording or evidence errors.
    /// Use a trusted nonblocking monotonic clock on the deployment worker.
    pub fn rollback_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        lease_until: Timestamp,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let start = now();
        self.validate_deployment_time(start)?;
        let before = self.snapshot()?;
        let action = ModelDeploymentAction::Rollback {
            failed: before
                .active()
                .ok_or(ModelDeploymentManagerError::NoActiveRevision)?,
            restored: before
                .rollback()
                .ok_or(ModelDeploymentManagerError::NoRollbackRevision)?,
        };
        let request = SelectedOperationRequest {
            correlation_id,
            execution_id,
            priority,
            lease_until,
            action,
        };
        if let Some(receipt) = self.begin_observed_selected(registry, &request, before, start)? {
            return Ok(receipt);
        }
        let check_at = self.sample_deployment_time(&mut now)?;
        let reason = self.observed_rollback_rejection(check_at)?;
        self.pending_selected_observation
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?
            .backend_outcome = Some(reason.map_or(Ok(()), Err));
        self.release_selected_coordinator(registry)?;
        let at = self.sample_deployment_time(&mut now)?;
        let mut attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if attempt.backend_outcome == Some(Ok(())) {
            attempt.backend_outcome =
                Some(self.observed_rollback_rejection(at)?.map_or(Ok(()), Err));
            self.pending_selected_observation = Some(attempt);
        }
        let outcome = selected_operation_outcome(&attempt, at)?;
        self.finish_observed_selected(at, outcome)
    }

    fn begin_observed_selected<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        request: &SelectedOperationRequest,
        before: ModelDeploymentSnapshot,
        start: Timestamp,
    ) -> Result<Option<ModelDeploymentReceipt>, ModelDeploymentManagerError> {
        validate_operation_window(start, request.lease_until)?;
        let rollback = matches!(request.action, ModelDeploymentAction::Rollback { .. });
        let unavailable = rollback
            && self
                .rollback
                .as_ref()
                .is_none_or(|runner| !runner.is_ready_at(start));
        let admission = if unavailable {
            None
        } else {
            self.admit_operation(
                registry,
                request.execution_id,
                request.priority,
                start,
                request.lease_until,
            )?
        };
        let Some(admission) = admission else {
            let reason = if unavailable {
                ModelDeploymentFailureReason::RollbackUnavailable
            } else {
                ModelDeploymentFailureReason::ResourceUnavailable
            };
            let receipt = ModelDeploymentReceipt::new_observed(
                request.correlation_id,
                request.execution_id,
                self.model_id,
                request.action,
                before,
                before,
                start,
                start,
                None,
                ModelDeploymentOutcome::Rejected(reason),
            )
            .map_err(ModelDeploymentManagerError::Receipt)?;
            self.retain_receipt(&receipt);
            return Ok(Some(receipt));
        };
        self.pending_selected_observation = Some(ObservedSelectedAttempt {
            operation: ObservedDeploymentAttempt {
                correlation_id: request.correlation_id,
                execution_id: request.execution_id,
                action: request.action,
                before,
                admission,
            },
            lease_state: CoordinatorLeaseState::Held,
            backend_outcome: rollback.then_some(Ok(())),
        });
        Ok(None)
    }

    fn observe_selected_unload<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        slot: DeploymentSlot,
        start: Timestamp,
        now: &mut impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if attempt.backend_outcome.is_none() {
            let runner = match slot {
                DeploymentSlot::Active => self.active.as_mut(),
                DeploymentSlot::Rollback => self.rollback.as_mut(),
            }
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
            let mut latest = start;
            let mut clock_error = None;
            let mut entry = Some(start);
            let result = if runner.lifecycle() == ModelLifecycleState::Unloaded {
                Ok(())
            } else {
                runner
                    .unload_observed(|| {
                        let observed = entry.take().unwrap_or_else(&mut *now);
                        match observed.checked_duration_since(latest) {
                            Ok(_) => latest = observed,
                            Err(error) => clock_error = Some(error),
                        }
                        observed
                    })
                    .map(|_| ())
            };
            self.last_operation_at = Some(latest);
            if let Some(error) = clock_error {
                return Err(ModelDeploymentManagerError::Runner(
                    ModelRunnerError::InvalidTime(error),
                ));
            }
            self.pending_selected_observation
                .as_mut()
                .ok_or(ModelDeploymentManagerError::StateInvariant)?
                .backend_outcome = Some(result.map_err(unload_failure_reason));
        }
        self.release_selected_coordinator(registry)?;
        let at = self.sample_deployment_time(now)?;
        let attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        self.finish_observed_selected(at, selected_operation_outcome(&attempt, at)?)
    }

    fn release_selected_coordinator<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
    ) -> Result<(), ModelDeploymentManagerError> {
        let attempt = self
            .pending_selected_observation
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if matches!(attempt.lease_state, CoordinatorLeaseState::Held) {
            attempt.lease_state = if registry
                .release(
                    attempt.operation.admission.lease(),
                    attempt.operation.execution_id,
                )
                .is_ok()
            {
                CoordinatorLeaseState::Released
            } else {
                CoordinatorLeaseState::ReleaseFailed
            };
        }
        Ok(())
    }

    fn observed_rollback_rejection(
        &self,
        at: Timestamp,
    ) -> Result<Option<ModelDeploymentFailureReason>, ModelDeploymentManagerError> {
        let attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        if at.as_nanos() >= attempt.operation.admission.lease().valid_until().as_nanos() {
            return Ok(Some(
                ModelDeploymentFailureReason::OperationDeadlineExceeded,
            ));
        }
        Ok(self
            .rollback
            .as_ref()
            .is_none_or(|runner| !runner.is_ready_at(at))
            .then_some(ModelDeploymentFailureReason::CandidateUnhealthy))
    }

    /// Finalizes an interrupted selected-slot operation under its original identity.
    ///
    /// Saved unload results are never re-executed. An interrupted rollback is
    /// rejected, not resumed. Expired admission cannot authorize selection change;
    /// a closed model remains owned for a later fresh admitted finalization.
    ///
    /// # Errors
    /// Rejects absent pending operations, bad clocks and incoherent evidence.
    /// Repeated clock faults retain the same operation and backend result.
    pub fn complete_selected_operation_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::NoPendingSelectedObservation)?;
        let start = self.sample_deployment_time(&mut now)?;
        match attempt.operation.action {
            ModelDeploymentAction::UnloadActive { .. } => {
                self.observe_selected_unload(registry, DeploymentSlot::Active, start, &mut now)
            }
            ModelDeploymentAction::UnloadRollback { .. } => {
                self.observe_selected_unload(registry, DeploymentSlot::Rollback, start, &mut now)
            }
            ModelDeploymentAction::Rollback { .. } => {
                let pending = self
                    .pending_selected_observation
                    .as_mut()
                    .ok_or(ModelDeploymentManagerError::StateInvariant)?;
                if pending.backend_outcome == Some(Ok(())) {
                    pending.backend_outcome =
                        Some(Err(ModelDeploymentFailureReason::CandidateTime));
                }
                self.release_selected_coordinator(registry)?;
                let at = self.sample_deployment_time(&mut now)?;
                let attempt = self
                    .pending_selected_observation
                    .ok_or(ModelDeploymentManagerError::StateInvariant)?;
                self.finish_observed_selected(at, selected_operation_outcome(&attempt, at)?)
            }
            _ => Err(ModelDeploymentManagerError::StateInvariant),
        }
    }

    fn finish_observed_selected(
        &mut self,
        at: Timestamp,
        outcome: ModelDeploymentOutcome,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let attempt = self
            .pending_selected_observation
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        let before = attempt.operation.before;
        let after = if outcome == ModelDeploymentOutcome::Committed {
            match attempt.operation.action {
                ModelDeploymentAction::UnloadActive { .. } => {
                    ModelDeploymentSnapshot::new(None, before.rollback())
                }
                ModelDeploymentAction::UnloadRollback { .. } => {
                    ModelDeploymentSnapshot::new(before.active(), None)
                }
                ModelDeploymentAction::Rollback { .. } => {
                    ModelDeploymentSnapshot::new(before.rollback(), before.active())
                }
                _ => return Err(ModelDeploymentManagerError::StateInvariant),
            }
            .map_err(ModelDeploymentManagerError::Receipt)?
        } else {
            before
        };
        let receipt = self.observed_operation_receipt(&attempt.operation, at, after, outcome)?;
        if outcome == ModelDeploymentOutcome::Committed {
            match attempt.operation.action {
                ModelDeploymentAction::UnloadActive { .. } => self.active = None,
                ModelDeploymentAction::UnloadRollback { .. } => self.rollback = None,
                ModelDeploymentAction::Rollback { .. } => {
                    std::mem::swap(&mut self.active, &mut self.rollback);
                }
                _ => return Err(ModelDeploymentManagerError::StateInvariant),
            }
        }
        self.pending_selected_observation = None;
        self.retain_receipt(&receipt);
        Ok(receipt)
    }

    /// Returns the managed model identity.
    #[must_use]
    pub const fn model_id(&self) -> ModelId {
        self.model_id
    }

    /// Returns the deployment coordinator requirement.
    #[must_use]
    pub const fn operation_resource(&self) -> ModelResourceRequirement {
        self.operation_resource
    }

    /// Returns the current active and rollback revision selection.
    ///
    /// # Errors
    ///
    /// Returns a receipt-domain error only if internal slots contain the same
    /// immutable revision.
    pub fn snapshot(&self) -> Result<ModelDeploymentSnapshot, ModelDeploymentManagerError> {
        ModelDeploymentSnapshot::new(
            self.active
                .as_ref()
                .map(|runner| runner.descriptor().revision()),
            self.rollback
                .as_ref()
                .map(|runner| runner.descriptor().revision()),
        )
        .map_err(ModelDeploymentManagerError::Receipt)
    }

    /// Returns the selected descriptor, including failed lifecycle state.
    #[must_use]
    pub fn active_descriptor(&self) -> Option<ModelDescriptor> {
        self.active.as_ref().map(MotionInferenceRunner::descriptor)
    }

    /// Returns the retained rollback descriptor.
    #[must_use]
    pub fn rollback_descriptor(&self) -> Option<ModelDescriptor> {
        self.rollback
            .as_ref()
            .map(MotionInferenceRunner::descriptor)
    }

    /// Returns the active lifecycle state.
    #[must_use]
    pub fn active_lifecycle(&self) -> Option<ModelLifecycleState> {
        self.active.as_ref().map(MotionInferenceRunner::lifecycle)
    }

    /// Returns an unselected candidate retained because explicit cleanup failed.
    /// It cannot be used for inference or silently promoted into either slot.
    #[must_use]
    pub fn pending_candidate_descriptor(&self) -> Option<ModelDescriptor> {
        self.pending_candidate
            .as_ref()
            .map(MotionInferenceRunner::descriptor)
    }

    /// Returns the retained candidate's lifecycle without exposing its backend.
    #[must_use]
    pub fn pending_candidate_lifecycle(&self) -> Option<ModelLifecycleState> {
        self.pending_candidate
            .as_ref()
            .map(MotionInferenceRunner::lifecycle)
    }

    /// Makes one explicitly admitted cleanup attempt for the retained candidate.
    ///
    /// Failure retains ownership and leaves selected revisions unchanged. Success
    /// clears the retained candidate only after exact coordinator release and a
    /// committed receipt. An already unloaded candidate needs only ownership
    /// finalization, not a second backend unload. This deterministic-timeline API
    /// belongs on the deployment worker, never the actuator control path.
    ///
    /// # Errors
    ///
    /// Rejects absent candidates, invalid time, closed recording, or incoherent
    /// receipt/resource evidence. Ordinary cleanup failures return rejected receipts.
    pub fn retry_candidate_cleanup<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        timing: ModelUnloadTiming,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        validate_operation_window(timing.unloading_at(), timing.unloaded_at())?;
        self.validate_deployment_time(timing.unloading_at())?;
        let target = self
            .pending_candidate_descriptor()
            .ok_or(ModelDeploymentManagerError::NoPendingCandidateCleanup)?
            .revision();
        let before = self.snapshot()?;
        let action = ModelDeploymentAction::CleanupCandidate { target };
        let Some(evidence) = self.admit_operation(
            registry,
            execution_id,
            priority,
            timing.unloading_at(),
            timing.unloaded_at(),
        )?
        else {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.unloading_at(),
                timing.unloaded_at(),
                None,
                ModelDeploymentFailureReason::ResourceUnavailable,
            );
        };
        let candidate = self
            .pending_candidate
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        let cleanup = if candidate.lifecycle() == ModelLifecycleState::Unloaded {
            Ok(())
        } else {
            prepare_candidate_cleanup(candidate, timing.unloading_at())
                .and_then(|()| candidate.unload(timing))
                .map(|_| ())
                .map_err(cleanup_failure_reason)
        };
        let release = registry.release(evidence.lease(), execution_id);
        let failure = match (cleanup, release) {
            (_, Err(_)) => Some(ModelDeploymentFailureReason::ResourceReleaseFailed),
            (Err(reason), Ok(())) => Some(reason),
            (Ok(()), Ok(())) => None,
        };
        if let Some(reason) = failure {
            return self.rejected(
                correlation_id,
                execution_id,
                action,
                before,
                timing.unloading_at(),
                timing.unloaded_at(),
                Some(evidence),
                reason,
            );
        }
        let receipt = self.committed(
            correlation_id,
            execution_id,
            action,
            before,
            before,
            timing.unloading_at(),
            timing.unloaded_at(),
            evidence,
        )?;
        self.pending_candidate = None;
        Ok(receipt)
    }

    /// Retries candidate cleanup using actual host-clock observations.
    ///
    /// `lease_until` is an exclusive admission deadline, not predicted completion.
    /// Late completion is recorded as rejection and retains ownership, even if
    /// backend resources were released. A fresh attempt can finalize that owner
    /// without repeating backend unload. Equal clock samples remain equal.
    /// The clock must be trusted, nonblocking, and use one monotonic domain.
    /// This synchronous API belongs only on the deployment worker.
    ///
    /// # Errors
    /// Rejects absent candidates, closed recording, invalid admission/time, and
    /// incomplete clock observations. After a completion-clock error, use
    /// [`Self::complete_candidate_cleanup_observed`] to finish the same attempt;
    /// other operations are fenced until its causal receipt is recorded.
    #[allow(clippy::too_many_arguments)]
    pub fn retry_candidate_cleanup_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        priority: u8,
        lease_until: Timestamp,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let started_at = now();
        self.validate_deployment_time(started_at)?;
        validate_operation_window(started_at, lease_until)?;
        let target = self
            .pending_candidate_descriptor()
            .ok_or(ModelDeploymentManagerError::NoPendingCandidateCleanup)?
            .revision();
        let action = ModelDeploymentAction::CleanupCandidate { target };
        let before = self.snapshot()?;
        let Some(admission) =
            self.admit_operation(registry, execution_id, priority, started_at, lease_until)?
        else {
            let receipt = ModelDeploymentReceipt::new_observed(
                correlation_id,
                execution_id,
                self.model_id,
                action,
                before,
                before,
                started_at,
                started_at,
                None,
                ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
            )
            .map_err(ModelDeploymentManagerError::Receipt)?;
            self.retain_receipt(&receipt);
            return Ok(receipt);
        };
        let attempt = ObservedDeploymentAttempt {
            correlation_id,
            execution_id,
            action,
            before,
            admission,
        };
        self.pending_cleanup_observation = Some(attempt);
        self.observe_candidate_cleanup(registry, &attempt, started_at, &mut now)
    }

    /// Completes a clock-interrupted cleanup attempt without repeating backend work.
    ///
    /// The original causal identifiers and admission lease remain authoritative.
    /// Recovery time is the observed finalization time, not an invented timestamp
    /// for the earlier backend completion. Expired admission cannot authorize a
    /// commit; after its rejected receipt a fresh cleanup admission is required.
    ///
    /// # Errors
    /// Rejects absent interrupted attempts and clocks preceding the last trusted
    /// sample. Repeated clock failures keep the same attempt and backend result.
    pub fn complete_candidate_cleanup_observed<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let attempt = self
            .pending_cleanup_observation
            .ok_or(ModelDeploymentManagerError::NoPendingCleanupObservation)?;
        let started_at = now();
        started_at
            .checked_duration_since(
                self.last_operation_at
                    .unwrap_or(attempt.admission.started_at()),
            )
            .map_err(ModelRunnerError::InvalidTime)
            .map_err(ModelDeploymentManagerError::Runner)?;
        self.observe_candidate_cleanup(registry, &attempt, started_at, &mut now)
    }

    fn observe_candidate_cleanup<const RESOURCE_CAPACITY: usize>(
        &mut self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        attempt: &ObservedDeploymentAttempt,
        started_at: Timestamp,
        now: &mut impl FnMut() -> Timestamp,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let candidate = self
            .pending_candidate
            .as_mut()
            .ok_or(ModelDeploymentManagerError::StateInvariant)?;
        let mut latest = started_at;
        let mut clock_error = None;
        let mut entry = Some(started_at);
        let result = if candidate.lifecycle() == ModelLifecycleState::Unloaded {
            Ok(())
        } else {
            prepare_candidate_cleanup(candidate, started_at)
                .and_then(|()| {
                    candidate.unload_observed(|| {
                        let observed = entry.take().unwrap_or_else(&mut *now);
                        match observed.checked_duration_since(latest) {
                            Ok(_) => latest = observed,
                            Err(error) => clock_error = Some(error),
                        }
                        observed
                    })
                })
                .map(|_| ())
        };
        self.last_operation_at = Some(latest);
        if let Some(error) = clock_error {
            return Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(error),
            ));
        }
        let evidence = ModelDeploymentLeaseEvidence::new_observed_attempt(
            self.operation_resource,
            attempt.execution_id,
            attempt.admission.started_at(),
            latest,
            attempt.admission.lease(),
        )
        .map_err(ModelDeploymentManagerError::ResourceEvidence)?;
        let release = registry.release(evidence.lease(), attempt.execution_id);
        let outcome = match (result, release) {
            (_, Err(_)) => ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::ResourceReleaseFailed,
            ),
            (Err(error), Ok(())) => ModelDeploymentOutcome::Rejected(cleanup_failure_reason(error)),
            (Ok(()), Ok(())) if latest.as_nanos() >= evidence.lease().valid_until().as_nanos() => {
                ModelDeploymentOutcome::Rejected(
                    ModelDeploymentFailureReason::OperationDeadlineExceeded,
                )
            }
            (Ok(()), Ok(())) => ModelDeploymentOutcome::Committed,
        };
        let receipt = ModelDeploymentReceipt::new_observed(
            attempt.correlation_id,
            attempt.execution_id,
            self.model_id,
            attempt.action,
            attempt.before,
            attempt.before,
            evidence.started_at(),
            latest,
            Some(evidence),
            outcome,
        )
        .map_err(ModelDeploymentManagerError::Receipt)?;
        self.retain_receipt(&receipt);
        self.pending_cleanup_observation = None;
        if outcome == ModelDeploymentOutcome::Committed {
            self.pending_candidate = None;
        }
        Ok(receipt)
    }

    /// Returns a read-only runner view while its lifecycle is ready.
    ///
    /// Inference and lifecycle mutations remain owned by this manager. Current
    /// health freshness can be inspected with `MotionInferenceRunner::is_ready_at`.
    ///
    /// A reader cannot unload or replace the selected runner:
    ///
    /// ```compile_fail,E0596
    /// use kinetra_core::ModelInferenceBackend;
    /// use kinetra_runtime::{ModelDeploymentManager, ModelUnloadTiming};
    /// fn bypass<B: ModelInferenceBackend>(
    ///     deployment: &mut ModelDeploymentManager<B, 1, 1>, timing: ModelUnloadTiming,
    /// ) {
    ///     if let Some(runner) = deployment.active_runner() {
    ///         let _ = runner.unload(timing);
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn active_runner(&self) -> Option<&MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>> {
        self.active
            .as_ref()
            .filter(|runner| runner.lifecycle() == ModelLifecycleState::Ready)
    }

    /// Runs a motion request through the selected model and exact resource checks.
    ///
    /// # Errors
    ///
    /// Rejects missing selection or time preceding any deployment or inference
    /// already observed by this manager, before entering the backend.
    pub fn run_with_resources(
        &mut self,
        input: &MotionModelInput,
        completed_at: Timestamp,
        resources: &ModelResourceLeaseSet,
    ) -> Result<MotionModelReceipt, ModelDeploymentManagerError> {
        self.validate_time(input.requested_at())?;
        completed_at
            .checked_duration_since(input.requested_at())
            .map_err(ModelRunnerError::InvalidTime)
            .map_err(ModelDeploymentManagerError::Runner)?;
        let receipt = self
            .active
            .as_mut()
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?
            .run_with_resources(input, completed_at, resources);
        self.last_operation_at = Some(completed_at);
        Ok(receipt)
    }

    /// Runs selected motion inference using actual host-clock observations.
    ///
    /// The manager retains exclusive runner ownership and advances its operation
    /// time fence to the last coherent observation, including on rejection or
    /// clock failure. The callback must be nonblocking and monotonic; inference
    /// remains on the deployment/inference worker, never an actuator thread.
    ///
    /// # Errors
    ///
    /// Rejects a missing active revision, a request preceding prior operations,
    /// or incoherent entry/completion clocks. Clock errors return no action.
    pub fn run_observed(
        &mut self,
        input: &MotionModelInput,
        resources: &ModelResourceLeaseSet,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionModelReceipt, ModelDeploymentManagerError> {
        self.validate_time(input.requested_at())?;
        let mut observed = None;
        let result = self
            .active
            .as_mut()
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?
            .run_observed(input, resources, || {
                retain_observation(now(), input.requested_at(), &mut observed)
            });
        if let Some(observed) = observed {
            self.last_operation_at = Some(observed);
        }
        result.map_err(ModelDeploymentManagerError::Runner)
    }

    /// Runs a state-bound request without exposing mutable lifecycle ownership.
    ///
    /// # Errors
    ///
    /// Rejects missing selection, regressed time, or invalid model, state,
    /// health, deadline, or resource evidence. Backend errors remain typed.
    pub fn run_state_with_resources<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        completed_at: Timestamp,
        resources: &ModelResourceLeaseSet,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, ModelDeploymentManagerError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        self.validate_time(input.input().requested_at())?;
        completed_at
            .checked_duration_since(input.input().requested_at())
            .map_err(ModelRunnerError::InvalidTime)
            .map_err(ModelDeploymentManagerError::Runner)?;
        let result = self
            .active
            .as_mut()
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?
            .run_state_with_resources(input, completed_at, resources);
        self.last_operation_at = Some(completed_at);
        result.map_err(ModelDeploymentManagerError::Inference)
    }

    /// Runs selected state inference with observed entry/completion and exact resources.
    ///
    /// The last coherent clock observation fences subsequent deployment work,
    /// even when inference fails. Mutable model ownership is never exposed.
    /// The host callback and worker isolation requirements match [`Self::run_observed`].
    ///
    /// # Errors
    ///
    /// Rejects a missing revision, retroactive request, stale state or health,
    /// invalid resources, backend failure, deadline miss, or incoherent clock.
    pub fn run_state_observed<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        resources: &ModelResourceLeaseSet,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, ModelDeploymentManagerError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        let requested_at = input.input().requested_at();
        self.validate_time(requested_at)?;
        let mut observed = None;
        let result = self
            .active
            .as_mut()
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?
            .run_state_observed(input, resources, || {
                retain_observation(now(), requested_at, &mut observed)
            });
        if let Some(observed) = observed {
            self.last_operation_at = Some(observed);
        }
        result.map_err(ModelDeploymentManagerError::Inference)
    }

    /// Marks the selected revision failed without selecting its fallback.
    ///
    /// A later [`Self::rollback`] still requires independent deployment
    /// resource admission.
    ///
    /// # Errors
    ///
    /// Returns a missing-active, lifecycle, or time error.
    pub fn mark_active_failed(
        &mut self,
        occurred_at: Timestamp,
    ) -> Result<(), ModelDeploymentManagerError> {
        self.validate_observation_time(occurred_at)?;
        self.active
            .as_mut()
            .ok_or(ModelDeploymentManagerError::NoActiveRevision)?
            .mark_failed(occurred_at)
            .map(|_transition| ())
            .map_err(ModelDeploymentManagerError::Runner)?;
        self.last_operation_at = Some(occurred_at);
        Ok(())
    }

    /// Returns the number of retained deployment receipts.
    #[must_use]
    pub const fn receipt_count(&self) -> usize {
        self.receipt_count
    }

    /// Returns total emitted receipts, including overwritten ring entries.
    ///
    /// Saturates at `u64::MAX`. Complete bounded archives must match this count
    /// against their retained history and reject loss instead of hiding it.
    #[must_use]
    pub const fn emitted_receipt_count(&self) -> u64 {
        self.emitted_receipts
    }

    /// Creates an empty manager with automatic, bounded receipt handoff.
    ///
    /// Configure only on a deployment worker. Until the first handoff failure,
    /// every emitted receipt (committed or rejected) gets one submission attempt
    /// before return, independently of ring size. Failure stops further handoff
    /// to this segment; it never rewrites an operation's actual outcome and does not
    /// prevent cleanup, rollback, or further deployment. The application must
    /// observe [`Self::recording_status`] and apply its deployment admission policy.
    ///
    /// # Errors
    /// Rejects zero capacities or a sink bound to another model/coordinator.
    pub fn new_recorded(
        model_id: ModelId,
        operation_resource: ModelResourceRequirement,
        sink: Box<dyn ModelDeploymentReceiptSink>,
    ) -> Result<Self, ModelDeploymentManagerError> {
        let mut manager = Self::new(model_id, operation_resource)?;
        if sink.model_id() != model_id || sink.operation_resource() != operation_resource {
            return Err(ModelDeploymentManagerError::RecordingIdentity);
        }
        manager.recording = DeploymentRecording::new(sink);
        Ok(manager)
    }

    /// Observes admission failures, including asynchronous worker failures.
    ///
    /// Never proves durability. After finish, retain and inspect the adapter's
    /// separate task handle for final file synchronization and worker errors.
    #[must_use]
    pub fn recording_status(&self) -> ModelDeploymentRecordingStatus {
        self.recording.status()
    }

    /// Ends automatic recording after selected models and pending candidates are cleared.
    ///
    /// This never waits for persistence. Once attempted on an empty recorded
    /// manager, deployment admission is permanently closed, even on seal failure.
    /// Inspect the separate recorder task before claiming a complete archive.
    ///
    /// # Errors
    /// Rejects retained owners, absent/already-closed recording, or submission loss.
    pub fn finish_recording(&mut self) -> Result<(), ModelDeploymentManagerError> {
        if self.active.is_some() || self.rollback.is_some() || self.pending_candidate.is_some() {
            return Err(ModelDeploymentManagerError::RecordingModelsPresent);
        }
        if self.recording.status() == ModelDeploymentRecordingStatus::Disabled {
            return Err(ModelDeploymentManagerError::Recording(
                ModelDeploymentRecordingError::Closed,
            ));
        }
        self.recording
            .finish(self.emitted_receipts)
            .map_err(ModelDeploymentManagerError::Recording)
    }

    /// Iterates retained receipts from oldest to newest.
    pub fn receipts(&self) -> impl Iterator<Item = &ModelDeploymentReceipt> {
        let start = if self.receipt_count < DEPLOYMENT_RECEIPT_CAPACITY {
            0
        } else {
            self.next_receipt
        };
        (0..self.receipt_count).filter_map(move |offset| {
            self.receipts[(start + offset) % DEPLOYMENT_RECEIPT_CAPACITY].as_ref()
        })
    }

    fn prepare_candidate(
        &mut self,
        descriptor: &ModelDescriptor,
        backend: B,
        timing: ModelLoadTiming,
    ) -> Result<MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>, ModelDeploymentFailureReason>
    {
        let mut candidate =
            MotionInferenceRunner::new(*descriptor, backend).map_err(candidate_failure_reason)?;
        match candidate.load_and_validate(timing) {
            Ok(()) => Ok(candidate),
            Err(error) => {
                let primary = candidate_failure_reason(error);
                match self.cleanup_or_retain(candidate, timing.ready_at()) {
                    Ok(()) => Err(primary),
                    Err(reason) => Err(reason),
                }
            }
        }
    }

    fn handle_candidate_release_failure(
        &mut self,
        candidate: Result<
            MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>,
            ModelDeploymentFailureReason,
        >,
        occurred_at: Timestamp,
    ) -> ModelDeploymentFailureReason {
        match candidate {
            Ok(candidate) => self
                .cleanup_or_retain(candidate, occurred_at)
                .err()
                .unwrap_or(ModelDeploymentFailureReason::ResourceReleaseFailed),
            Err(reason) if self.pending_candidate.is_some() => reason,
            Err(_) => ModelDeploymentFailureReason::ResourceReleaseFailed,
        }
    }

    fn cleanup_or_retain(
        &mut self,
        mut candidate: MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>,
        occurred_at: Timestamp,
    ) -> Result<(), ModelDeploymentFailureReason> {
        match Self::cleanup_candidate(&mut candidate, occurred_at) {
            Ok(()) => Ok(()),
            Err(reason) => {
                // Admission prevents another pending candidate. Keep the sole
                // backend owner available for explicit retry; never promote it.
                self.pending_candidate = Some(candidate);
                Err(reason)
            }
        }
    }

    fn ensure_candidate_slot_free(&self) -> Result<(), ModelDeploymentManagerError> {
        if self.pending_candidate.is_some() {
            return Err(ModelDeploymentManagerError::PendingCandidateCleanup);
        }
        Ok(())
    }

    fn cleanup_candidate(
        candidate: &mut MotionInferenceRunner<B, INFERENCE_RECEIPT_CAPACITY>,
        occurred_at: Timestamp,
    ) -> Result<(), ModelDeploymentFailureReason> {
        let timing =
            ModelUnloadTiming::new(occurred_at, occurred_at).map_err(candidate_failure_reason)?;
        candidate
            .unload(timing)
            .map(|_transition| ())
            .map_err(cleanup_failure_reason)
    }

    fn admit_operation<const RESOURCE_CAPACITY: usize>(
        &self,
        registry: &mut ResourceRegistry<RESOURCE_CAPACITY>,
        execution_id: ExecutionId,
        priority: u8,
        started_at: Timestamp,
        completed_at: Timestamp,
    ) -> Result<Option<ModelDeploymentLeaseEvidence>, ModelDeploymentManagerError> {
        let lease = match registry.acquire_model_deployment_resource(
            self.operation_resource,
            execution_id,
            priority,
            started_at,
            completed_at,
            started_at,
        ) {
            Ok(lease) => lease,
            Err(_error) => return Ok(None),
        };
        ModelDeploymentLeaseEvidence::new(
            self.operation_resource,
            execution_id,
            started_at,
            completed_at,
            lease,
        )
        .map(Some)
        .map_err(ModelDeploymentManagerError::ResourceEvidence)
    }

    #[allow(clippy::too_many_arguments)]
    fn committed(
        &mut self,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        action: ModelDeploymentAction,
        before: ModelDeploymentSnapshot,
        after: ModelDeploymentSnapshot,
        started_at: Timestamp,
        completed_at: Timestamp,
        evidence: ModelDeploymentLeaseEvidence,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.build_receipt(
            correlation_id,
            execution_id,
            action,
            before,
            after,
            started_at,
            completed_at,
            Some(evidence),
            ModelDeploymentOutcome::Committed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn rejected(
        &mut self,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        action: ModelDeploymentAction,
        snapshot: ModelDeploymentSnapshot,
        started_at: Timestamp,
        completed_at: Timestamp,
        evidence: Option<ModelDeploymentLeaseEvidence>,
        reason: ModelDeploymentFailureReason,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        self.build_receipt(
            correlation_id,
            execution_id,
            action,
            snapshot,
            snapshot,
            started_at,
            completed_at,
            evidence,
            ModelDeploymentOutcome::Rejected(reason),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_receipt(
        &mut self,
        correlation_id: CorrelationId,
        execution_id: ExecutionId,
        action: ModelDeploymentAction,
        before: ModelDeploymentSnapshot,
        after: ModelDeploymentSnapshot,
        started_at: Timestamp,
        completed_at: Timestamp,
        evidence: Option<ModelDeploymentLeaseEvidence>,
        outcome: ModelDeploymentOutcome,
    ) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
        let receipt = ModelDeploymentReceipt::new(
            correlation_id,
            execution_id,
            self.model_id,
            action,
            before,
            after,
            started_at,
            completed_at,
            evidence,
            outcome,
        )
        .map_err(ModelDeploymentManagerError::Receipt)?;
        self.retain_receipt(&receipt);
        Ok(receipt)
    }

    fn retain_receipt(&mut self, receipt: &ModelDeploymentReceipt) {
        self.emitted_receipts = self.emitted_receipts.saturating_add(1);
        self.last_operation_at = Some(receipt.completed_at());
        self.receipts[self.next_receipt] = Some(*receipt);
        self.next_receipt = (self.next_receipt + 1) % DEPLOYMENT_RECEIPT_CAPACITY;
        self.receipt_count = self
            .receipt_count
            .saturating_add(1)
            .min(DEPLOYMENT_RECEIPT_CAPACITY);
        self.recording.record(receipt, self.emitted_receipts);
    }

    fn validate_deployment_time(
        &self,
        instant: Timestamp,
    ) -> Result<(), ModelDeploymentManagerError> {
        if self.recording.is_closed() {
            return Err(ModelDeploymentManagerError::Recording(
                ModelDeploymentRecordingError::Closed,
            ));
        }
        self.validate_time(instant)
    }

    fn validate_time(&self, instant: Timestamp) -> Result<(), ModelDeploymentManagerError> {
        if self.pending_selected_observation.is_some() {
            return Err(ModelDeploymentManagerError::PendingSelectedObservation);
        }
        if self.pending_load_observation.is_some() {
            return Err(ModelDeploymentManagerError::PendingLoadObservation);
        }
        if self.pending_cleanup_observation.is_some() {
            return Err(ModelDeploymentManagerError::PendingCleanupObservation);
        }
        self.validate_observation_time(instant)
    }

    fn validate_observation_time(
        &self,
        instant: Timestamp,
    ) -> Result<(), ModelDeploymentManagerError> {
        if let Some(previous) = self.last_operation_at {
            instant
                .checked_duration_since(previous)
                .map_err(ModelRunnerError::InvalidTime)
                .map_err(ModelDeploymentManagerError::Runner)?;
        }
        Ok(())
    }
}

fn retain_observation(
    instant: Timestamp,
    requested_at: Timestamp,
    latest: &mut Option<Timestamp>,
) -> Timestamp {
    if instant
        .checked_duration_since(latest.unwrap_or(requested_at))
        .is_ok()
    {
        *latest = Some(instant);
    }
    instant
}

fn selected_operation_outcome(
    attempt: &ObservedSelectedAttempt,
    at: Timestamp,
) -> Result<ModelDeploymentOutcome, ModelDeploymentManagerError> {
    let backend = attempt
        .backend_outcome
        .ok_or(ModelDeploymentManagerError::StateInvariant)?;
    let reason = match (attempt.lease_state, backend) {
        (CoordinatorLeaseState::Held, _) => {
            return Err(ModelDeploymentManagerError::StateInvariant);
        }
        (CoordinatorLeaseState::ReleaseFailed, _) => {
            Some(ModelDeploymentFailureReason::ResourceReleaseFailed)
        }
        (_, Err(reason)) => Some(reason),
        (_, Ok(()))
            if at.as_nanos() >= attempt.operation.admission.lease().valid_until().as_nanos() =>
        {
            Some(ModelDeploymentFailureReason::OperationDeadlineExceeded)
        }
        (_, Ok(())) => None,
    };
    Ok(reason.map_or(
        ModelDeploymentOutcome::Committed,
        ModelDeploymentOutcome::Rejected,
    ))
}

fn validate_operation_window(
    started_at: Timestamp,
    completed_at: Timestamp,
) -> Result<(), ModelDeploymentManagerError> {
    let duration = completed_at
        .checked_duration_since(started_at)
        .map_err(|error| {
            ModelDeploymentManagerError::Receipt(ModelDeploymentReceiptError::InvalidWindow(error))
        })?;
    if duration.is_zero() {
        return Err(ModelDeploymentManagerError::Receipt(
            ModelDeploymentReceiptError::EmptyWindow,
        ));
    }
    Ok(())
}

fn candidate_failure_reason(error: ModelRunnerError) -> ModelDeploymentFailureReason {
    match error {
        ModelRunnerError::Backend(failure) => {
            ModelDeploymentFailureReason::CandidateBackend(failure.code())
        }
        ModelRunnerError::ValidationMismatch => {
            ModelDeploymentFailureReason::CandidateValidationMismatch
        }
        ModelRunnerError::Unhealthy | ModelRunnerError::Health(_) => {
            ModelDeploymentFailureReason::CandidateUnhealthy
        }
        ModelRunnerError::Lifecycle(_) | ModelRunnerError::ZeroReceiptCapacity => {
            ModelDeploymentFailureReason::CandidateLifecycle
        }
        ModelRunnerError::InvalidTime(_) => ModelDeploymentFailureReason::CandidateTime,
        ModelRunnerError::DeploymentDeadlineExceeded => {
            ModelDeploymentFailureReason::OperationDeadlineExceeded
        }
    }
}

fn prepare_candidate_cleanup<B: ModelInferenceBackend, const CAPACITY: usize>(
    candidate: &mut MotionInferenceRunner<B, CAPACITY>,
    at: Timestamp,
) -> Result<(), ModelRunnerError> {
    if matches!(
        candidate.lifecycle(),
        ModelLifecycleState::Loading | ModelLifecycleState::Validating
    ) {
        candidate.mark_failed(at)?;
    }
    Ok(())
}

fn cleanup_failure_reason(error: ModelRunnerError) -> ModelDeploymentFailureReason {
    match error {
        ModelRunnerError::Backend(failure) => {
            ModelDeploymentFailureReason::CandidateCleanupFailed(failure.code())
        }
        _ => ModelDeploymentFailureReason::CandidateCleanupIncomplete,
    }
}

fn unload_failure_reason(error: ModelRunnerError) -> ModelDeploymentFailureReason {
    match error {
        ModelRunnerError::Backend(failure) => {
            ModelDeploymentFailureReason::UnloadBackend(failure.code())
        }
        ModelRunnerError::InvalidTime(_) => ModelDeploymentFailureReason::CandidateTime,
        ModelRunnerError::Lifecycle(_)
        | ModelRunnerError::ZeroReceiptCapacity
        | ModelRunnerError::ValidationMismatch
        | ModelRunnerError::Unhealthy
        | ModelRunnerError::DeploymentDeadlineExceeded
        | ModelRunnerError::Health(_) => ModelDeploymentFailureReason::CandidateLifecycle,
    }
}

/// Failure to construct or address a model deployment manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentManagerError {
    /// The sink targets a different model or deployment coordinator.
    RecordingIdentity,
    /// Selected models and pending candidates must be cleared before ending recording.
    RecordingModelsPresent,
    /// Recording admission or sealing failed; not a model operation outcome.
    Recording(ModelDeploymentRecordingError),
    /// Per-runner inference receipt capacity was zero.
    ZeroInferenceReceiptCapacity,
    /// Deployment receipt capacity was zero.
    ZeroDeploymentReceiptCapacity,
    /// No active revision exists for the requested operation.
    NoActiveRevision,
    /// No warm rollback revision exists for the requested operation.
    NoRollbackRevision,
    /// A failed candidate must be cleaned before another load or upgrade.
    PendingCandidateCleanup,
    /// No rejected candidate remains to be cleaned.
    NoPendingCandidateCleanup,
    /// A cleanup backend result awaits coherent time and its original receipt.
    PendingCleanupObservation,
    /// No clock-interrupted cleanup attempt exists to finalize.
    NoPendingCleanupObservation,
    /// A clock-interrupted load must finish rejection before another operation.
    PendingLoadObservation,
    /// No observed load awaits clock recovery.
    NoPendingLoadObservation,
    /// A selected-slot operation awaits coherent completion and its original receipt.
    PendingSelectedObservation,
    /// No selected-slot operation awaits clock recovery.
    NoPendingSelectedObservation,
    /// Deployment state contradicted a previously checked invariant.
    StateInvariant,
    /// Resource evidence contradicted the arbiter grant.
    ResourceEvidence(ModelResourceEligibilityError),
    /// A runner lifecycle mutation failed outside an expected deployment attempt.
    Runner(ModelRunnerError),
    /// A selected heterogeneous model request failed admission or inference.
    Inference(HeterogeneousModelRunError),
    /// A deployment receipt or snapshot was internally incoherent.
    Receipt(ModelDeploymentReceiptError),
}

impl fmt::Display for ModelDeploymentManagerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PendingSelectedObservation => formatter
                .write_str("finalize the selected operation observation before another operation"),
            Self::NoPendingSelectedObservation => {
                formatter.write_str("no selected operation observation is pending")
            }
            Self::PendingLoadObservation => {
                formatter.write_str("finalize the failed load observation before another operation")
            }
            Self::NoPendingLoadObservation => formatter.write_str("no load observation is pending"),
            Self::RecordingIdentity => formatter.write_str("deployment recorder identity mismatch"),
            Self::RecordingModelsPresent => formatter
                .write_str("clear selected models and pending candidates before sealing recording"),
            Self::Recording(error) => write!(formatter, "{error}"),
            Self::ZeroInferenceReceiptCapacity => {
                formatter.write_str("model inference receipt capacity must be non-zero")
            }
            Self::ZeroDeploymentReceiptCapacity => {
                formatter.write_str("model deployment receipt capacity must be non-zero")
            }
            Self::NoActiveRevision => {
                formatter.write_str("model deployment has no active revision")
            }
            Self::NoRollbackRevision => {
                formatter.write_str("model deployment has no rollback revision")
            }
            Self::PendingCandidateCleanup => {
                formatter.write_str("candidate cleanup must finish before another load")
            }
            Self::NoPendingCandidateCleanup => {
                formatter.write_str("no candidate is pending cleanup")
            }
            Self::PendingCleanupObservation => formatter
                .write_str("finalize the interrupted cleanup observation before another operation"),
            Self::NoPendingCleanupObservation => {
                formatter.write_str("no cleanup observation is pending")
            }
            Self::StateInvariant => formatter.write_str("model deployment state is incoherent"),
            Self::ResourceEvidence(error) => {
                write!(
                    formatter,
                    "model deployment resource evidence failed: {error}"
                )
            }
            Self::Runner(error) => write!(formatter, "model deployment runner failed: {error}"),
            Self::Inference(error) => write!(formatter, "deployed model inference failed: {error}"),
            Self::Receipt(error) => write!(formatter, "model deployment receipt failed: {error}"),
        }
    }
}

impl Error for ModelDeploymentManagerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Recording(error) => Some(error),
            Self::ResourceEvidence(error) => Some(error),
            Self::Runner(error) => Some(error),
            Self::Inference(error) => Some(error),
            Self::Receipt(error) => Some(error),
            Self::RecordingIdentity
            | Self::RecordingModelsPresent
            | Self::ZeroInferenceReceiptCapacity
            | Self::ZeroDeploymentReceiptCapacity
            | Self::NoActiveRevision
            | Self::NoRollbackRevision
            | Self::PendingCandidateCleanup
            | Self::NoPendingCandidateCleanup
            | Self::PendingCleanupObservation
            | Self::NoPendingCleanupObservation
            | Self::PendingLoadObservation
            | Self::NoPendingLoadObservation
            | Self::PendingSelectedObservation
            | Self::NoPendingSelectedObservation
            | Self::StateInvariant => None,
        }
    }
}
