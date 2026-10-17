use std::{error::Error, fmt};

use kinetra_core::{
    BoundModelStateInput, BoundModelStateOutput, BoundModelStateOutputError, InferenceId,
    ModelBackendFailure, ModelDescriptor, ModelEligibilityEvidence, ModelHealthError,
    ModelInferenceBackend, ModelInferenceOutcome, ModelLifecycleError, ModelLifecycleState,
    ModelLifecycleTransition, ModelResourceEligibilityError, ModelResourceLeaseSet,
    ModelStateInferenceBackend, ModelStatePayload, ModelValidationEvidence, MotionAction,
    MotionModelInput, MotionModelOutput, MotionModelReceipt, ResourceLease, TimeError, Timestamp,
};

/// Ordered times used by external model loading and validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelLoadTiming {
    health_valid_until: Timestamp,
    loading_at: Timestamp,
    loaded_at: Timestamp,
    validating_at: Timestamp,
    ready_at: Timestamp,
}

/// Ordered times used by explicit backend unloading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelUnloadTiming {
    unloading_at: Timestamp,
    unloaded_at: Timestamp,
}

impl ModelUnloadTiming {
    /// Creates an ordered unload interval.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRunnerError::InvalidTime`] when completion precedes the
    /// unloading transition or uses another clock.
    pub fn new(unloading_at: Timestamp, unloaded_at: Timestamp) -> Result<Self, ModelRunnerError> {
        unloaded_at
            .checked_duration_since(unloading_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        Ok(Self {
            unloading_at,
            unloaded_at,
        })
    }

    /// Returns when unloading became authoritative.
    #[must_use]
    pub const fn unloading_at(self) -> Timestamp {
        self.unloading_at
    }

    /// Returns when backend resources were released.
    #[must_use]
    pub const fn unloaded_at(self) -> Timestamp {
        self.unloaded_at
    }
}

impl ModelLoadTiming {
    /// Creates an ordered model initialization timeline.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRunnerError::InvalidTime`] if any stage is earlier than
    /// the preceding stage or uses another clock.
    pub fn new(
        loading_at: Timestamp,
        loaded_at: Timestamp,
        validating_at: Timestamp,
        ready_at: Timestamp,
        health_valid_until: Timestamp,
    ) -> Result<Self, ModelRunnerError> {
        loaded_at
            .checked_duration_since(loading_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        validating_at
            .checked_duration_since(loaded_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        ready_at
            .checked_duration_since(validating_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        health_valid_until
            .checked_duration_since(ready_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        Ok(Self {
            health_valid_until,
            loading_at,
            loaded_at,
            validating_at,
            ready_at,
        })
    }
    /// Returns when loading began.
    #[must_use]
    pub const fn loading_at(self) -> Timestamp {
        self.loading_at
    }
    /// Returns when backend loading completed.
    #[must_use]
    pub const fn loaded_at(self) -> Timestamp {
        self.loaded_at
    }
    /// Returns when validation began.
    #[must_use]
    pub const fn validating_at(self) -> Timestamp {
        self.validating_at
    }
    /// Returns when readiness became authoritative.
    #[must_use]
    pub const fn ready_at(self) -> Timestamp {
        self.ready_at
    }
    /// Returns the exclusive validity deadline for readiness health evidence.
    #[must_use]
    pub const fn health_valid_until(self) -> Timestamp {
        self.health_valid_until
    }
}

/// Synchronous inference-side owner of one backend session and bounded receipts.
///
/// This type owns no actuator and performs no async or network wait. Deployment
/// code must call it from a platform-owned inference worker, never from the
/// actuator-owning control loop.
#[derive(Debug)]
pub struct MotionInferenceRunner<B, const RECEIPT_CAPACITY: usize> {
    backend: B,
    descriptor: ModelDescriptor,
    generation: u64,
    last_transition_at: Option<Timestamp>,
    lifecycle: ModelLifecycleState,
    next_receipt: usize,
    pending_unload_result: Option<Result<(), ModelBackendFailure>>,
    receipt_count: usize,
    receipts: [Option<MotionModelReceipt>; RECEIPT_CAPACITY],
    ready_transition: Option<ModelLifecycleTransition>,
    validation: Option<ModelValidationEvidence>,
}

impl<B, const RECEIPT_CAPACITY: usize> MotionInferenceRunner<B, RECEIPT_CAPACITY>
where
    B: ModelInferenceBackend,
{
    /// Creates a registered, not-yet-loaded model generation.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRunnerError::ZeroReceiptCapacity`] when the compile-time
    /// receipt capacity is zero.
    pub fn new(descriptor: ModelDescriptor, backend: B) -> Result<Self, ModelRunnerError> {
        if RECEIPT_CAPACITY == 0 {
            return Err(ModelRunnerError::ZeroReceiptCapacity);
        }
        Ok(Self {
            backend,
            descriptor,
            generation: 1,
            last_transition_at: None,
            lifecycle: ModelLifecycleState::Registered,
            next_receipt: 0,
            pending_unload_result: None,
            receipt_count: 0,
            receipts: [None; RECEIPT_CAPACITY],
            ready_transition: None,
            validation: None,
        })
    }

    /// Loads and validates the backend before making it inference-eligible.
    ///
    /// Supplied times are intended for deterministic execution. Live adapters
    /// should use [`Self::load_and_validate_observed`] to sample completion.
    ///
    /// Failure moves this generation to `Failed`; it does not retain a partial
    /// `Ready` state.
    ///
    /// # Errors
    ///
    /// Returns a lifecycle, backend, validation, or health error.
    pub fn load_and_validate(&mut self, timing: ModelLoadTiming) -> Result<(), ModelRunnerError> {
        self.transition(ModelLifecycleState::Loading, timing.loading_at())?;
        if let Err(failure) = self.backend.load(self.descriptor) {
            self.transition(ModelLifecycleState::Failed, timing.loaded_at())?;
            return Err(ModelRunnerError::Backend(failure));
        }
        self.transition(ModelLifecycleState::Loaded, timing.loaded_at())?;
        self.transition(ModelLifecycleState::Validating, timing.validating_at())?;
        let evidence = self.backend.validate(
            self.descriptor,
            timing.ready_at(),
            timing.health_valid_until(),
        );
        self.finish_validation(evidence, timing.ready_at())
    }

    /// Loads and validates with a trusted host clock sampled around backend calls.
    ///
    /// Validation health starts at validation entry, not a predicted completion.
    /// Readiness is checked again at actual completion against the exclusive
    /// `health_valid_until`. The returned timeline contains observed times.
    /// The clock must be nonblocking, monotonic, and use one clock domain.
    /// This method belongs on the inference worker, never the control thread.
    ///
    /// # Errors
    ///
    /// Returns lifecycle, backend, validation, health, or clock errors. A bad
    /// clock leaves the generation non-ready at its last trustworthy transition;
    /// recover the clock and mark it failed before explicit cleanup. No backend
    /// ownership is discarded on error.
    pub fn load_and_validate_observed(
        &mut self,
        health_valid_until: Timestamp,
        now: impl FnMut() -> Timestamp,
    ) -> Result<ModelLoadTiming, ModelRunnerError> {
        self.load_and_validate_before(health_valid_until, None, now)
    }

    pub(crate) fn load_and_validate_before(
        &mut self,
        health_valid_until: Timestamp,
        deadline: Option<Timestamp>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelLoadTiming, ModelRunnerError> {
        let loading_at = now();
        health_valid_until
            .checked_duration_since(loading_at)
            .map_err(ModelRunnerError::InvalidTime)?;
        if health_valid_until == loading_at {
            return Err(ModelRunnerError::Unhealthy);
        }
        if let Some(deadline) = deadline {
            deadline
                .checked_duration_since(loading_at)
                .map_err(ModelRunnerError::InvalidTime)?;
            if deadline == loading_at {
                return Err(ModelRunnerError::DeploymentDeadlineExceeded);
            }
        }
        self.transition(ModelLifecycleState::Loading, loading_at)?;
        let loaded = self.backend.load(self.descriptor);
        let loaded_at = now();
        if let Err(failure) = loaded {
            self.transition(ModelLifecycleState::Failed, loaded_at)?;
            return Err(ModelRunnerError::Backend(failure));
        }
        self.transition(ModelLifecycleState::Loaded, loaded_at)?;
        self.check_load_deadline(deadline, loaded_at)?;
        let validating_at = now();
        self.transition(ModelLifecycleState::Validating, validating_at)?;
        self.check_load_deadline(deadline, validating_at)?;
        if validating_at.as_nanos() >= health_valid_until.as_nanos() {
            self.transition(ModelLifecycleState::Failed, validating_at)?;
            return Err(ModelRunnerError::Unhealthy);
        }
        let evidence = self
            .backend
            .validate(self.descriptor, validating_at, health_valid_until);
        let ready_at = now();
        self.validate_transition_time(ready_at)?;
        self.check_load_deadline(deadline, ready_at)?;
        if ready_at.as_nanos() >= health_valid_until.as_nanos() {
            self.transition(ModelLifecycleState::Failed, ready_at)?;
            return Err(ModelRunnerError::Unhealthy);
        }
        self.finish_validation(evidence, ready_at)?;
        ModelLoadTiming::new(
            loading_at,
            loaded_at,
            validating_at,
            ready_at,
            health_valid_until,
        )
    }

    fn check_load_deadline(
        &mut self,
        deadline: Option<Timestamp>,
        at: Timestamp,
    ) -> Result<(), ModelRunnerError> {
        if deadline.is_some_and(|deadline| at.as_nanos() >= deadline.as_nanos()) {
            self.transition(ModelLifecycleState::Failed, at)?;
            return Err(ModelRunnerError::DeploymentDeadlineExceeded);
        }
        Ok(())
    }

    fn finish_validation(
        &mut self,
        result: Result<ModelValidationEvidence, ModelBackendFailure>,
        ready_at: Timestamp,
    ) -> Result<(), ModelRunnerError> {
        self.validate_transition_time(ready_at)?;
        let evidence = match result {
            Ok(evidence) => evidence,
            Err(failure) => {
                self.transition(ModelLifecycleState::Failed, ready_at)?;
                return Err(ModelRunnerError::Backend(failure));
            }
        };
        if !evidence.matches_descriptor(self.descriptor) {
            self.transition(ModelLifecycleState::Failed, ready_at)?;
            return Err(ModelRunnerError::ValidationMismatch);
        }
        let health = self.backend.health();
        let eligible = match health.is_eligible_at(ready_at) {
            Ok(eligible) => eligible,
            Err(error) => {
                self.transition(ModelLifecycleState::Failed, ready_at)?;
                return Err(ModelRunnerError::Health(error));
            }
        };
        if health.generation() != self.generation || !eligible {
            self.transition(ModelLifecycleState::Failed, ready_at)?;
            return Err(ModelRunnerError::Unhealthy);
        }
        let ready_transition = self.transition(ModelLifecycleState::Ready, ready_at)?;
        self.validation = Some(evidence);
        self.ready_transition = Some(ready_transition);
        Ok(())
    }

    /// Marks a ready model temporarily ineligible without unloading it.
    ///
    /// # Errors
    ///
    /// Returns a lifecycle or non-monotonic time error. A non-ready generation
    /// cannot be degraded through this API.
    pub fn mark_degraded(
        &mut self,
        occurred_at: Timestamp,
    ) -> Result<ModelLifecycleTransition, ModelRunnerError> {
        self.transition(ModelLifecycleState::Degraded, occurred_at)
    }

    /// Marks a loaded generation failed so a deployment manager can roll back.
    ///
    /// # Errors
    ///
    /// Returns a lifecycle or non-monotonic time error.
    pub fn mark_failed(
        &mut self,
        occurred_at: Timestamp,
    ) -> Result<ModelLifecycleTransition, ModelRunnerError> {
        self.transition(ModelLifecycleState::Failed, occurred_at)
    }

    /// Explicitly releases backend resources and closes this generation.
    ///
    /// The transition enters `Unloading` before the adapter is called. A
    /// cleanup failure moves the generation to `Failed`, allowing a later
    /// bounded retry; success clears readiness and validation evidence.
    ///
    /// # Errors
    ///
    /// Returns a lifecycle, time, or backend cleanup failure.
    pub fn unload(
        &mut self,
        timing: ModelUnloadTiming,
    ) -> Result<ModelLifecycleTransition, ModelRunnerError> {
        self.begin_unload(timing.unloading_at())?;
        self.finish_unload(timing.unloaded_at())
    }

    /// Releases backend resources, sampling the host clock before and after cleanup.
    ///
    /// # Errors
    ///
    /// Returns lifecycle, backend, or time errors. Clock failure retains the
    /// backend result and leaves the generation non-ready in `Unloading`.
    /// Calling unload again with a recovered clock finalizes that same result,
    /// without invoking the backend twice. Only a coherently recorded backend
    /// failure allows a subsequent call to make a new backend attempt.
    pub fn unload_observed(
        &mut self,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<ModelUnloadTiming, ModelRunnerError> {
        let unloading_at = now();
        self.begin_unload(unloading_at)?;
        let unloaded_at = now();
        self.finish_unload(unloaded_at)?;
        ModelUnloadTiming::new(unloading_at, unloaded_at)
    }

    fn begin_unload(&mut self, unloading_at: Timestamp) -> Result<(), ModelRunnerError> {
        if self.lifecycle == ModelLifecycleState::Unloading && self.pending_unload_result.is_some()
        {
            self.validate_transition_time(unloading_at)?;
            // A recovery attempt establishes a new trustworthy lower bound.
            self.last_transition_at = Some(unloading_at);
        } else {
            self.transition(ModelLifecycleState::Unloading, unloading_at)?;
        }
        if self.pending_unload_result.is_none() {
            self.pending_unload_result = Some(self.backend.unload());
        }
        Ok(())
    }

    fn finish_unload(
        &mut self,
        unloaded_at: Timestamp,
    ) -> Result<ModelLifecycleTransition, ModelRunnerError> {
        self.validate_transition_time(unloaded_at)?;
        let result = self
            .pending_unload_result
            .expect("begin_unload retains one backend result");
        if let Err(failure) = result {
            self.transition(ModelLifecycleState::Failed, unloaded_at)?;
            self.pending_unload_result = None;
            return Err(ModelRunnerError::Backend(failure));
        }
        let transition = self.transition(ModelLifecycleState::Unloaded, unloaded_at)?;
        self.pending_unload_result = None;
        self.ready_transition = None;
        self.validation = None;
        Ok(transition)
    }

    /// Executes one typed request on the inference side and retains its receipt.
    ///
    /// Lifecycle and lineage rejections never call the backend. Completion at
    /// the exact exclusive deadline is recorded as a deadline miss.
    /// Supplied completion is for deterministic execution; live adapters should
    /// use [`Self::run_observed`] instead.
    #[must_use]
    pub fn run(&mut self, input: &MotionModelInput, completed_at: Timestamp) -> MotionModelReceipt {
        self.run_resource_set(input, completed_at, &ModelResourceLeaseSet::default())
    }

    /// Executes one typed request with finite execution-resource admission.
    ///
    /// The lease is evidence only: it grants the backend no resource or device
    /// handle. Invalid, expired, substituted, or insufficient evidence closes
    /// inference before the backend is called and produces `ModelUnavailable`.
    #[must_use]
    pub fn run_with_resource(
        &mut self,
        input: &MotionModelInput,
        completed_at: Timestamp,
        resource_lease: ResourceLease,
    ) -> MotionModelReceipt {
        self.run_resource_set(
            input,
            completed_at,
            &ModelResourceLeaseSet::execution_only(resource_lease),
        )
    }

    /// Executes one typed request with an exact role-indexed resource set.
    ///
    /// All CPU-thread, RAM or VRAM byte, and execution-slot evidence is checked
    /// before the backend is called and retained in an eligible receipt.
    #[must_use]
    pub fn run_with_resources(
        &mut self,
        input: &MotionModelInput,
        completed_at: Timestamp,
        resource_leases: &ModelResourceLeaseSet,
    ) -> MotionModelReceipt {
        self.run_resource_set(input, completed_at, resource_leases)
    }

    /// Executes with actual entry/completion observations and exact resource evidence.
    ///
    /// Queue-expired requests and health or state stale at entry never call the backend.
    /// Completion is sampled after success or failure, never predicted. The host
    /// clock must be nonblocking and monotonic. An empty resource set is valid
    /// only when the descriptor has no explicit resource reservations.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRunnerError::InvalidTime`] for a foreign or regressed clock.
    /// Such failures yield no action or fabricated timestamped receipt; the host
    /// must treat the error as unavailable inference, not retry it in control.
    pub fn run_observed(
        &mut self,
        input: &MotionModelInput,
        resource_leases: &ModelResourceLeaseSet,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionModelReceipt, ModelRunnerError> {
        let started_at = now();
        started_at
            .checked_duration_since(input.requested_at())
            .map_err(ModelRunnerError::InvalidTime)?;
        self.validate_transition_time(started_at)?;
        let eligibility = self.eligibility_for(input, resource_leases);
        let outcome = if started_at.as_nanos() >= input.deadline().as_nanos() {
            ModelInferenceOutcome::DeadlineMissed {
                detected_at: started_at,
            }
        } else if eligibility.is_none()
            || !self.is_ready_at(started_at)
            || started_at.as_nanos() >= input.state_valid_until().as_nanos()
        {
            ModelInferenceOutcome::ModelUnavailable {
                detected_at: started_at,
            }
        } else {
            let result = self.backend.infer(input);
            let completed_at = now();
            completed_at
                .checked_duration_since(started_at)
                .map_err(ModelRunnerError::InvalidTime)?;
            Self::inference_outcome(input, result, completed_at)
        };
        Ok(self.retain_outcome(input, outcome, eligibility.as_ref()))
    }

    fn run_resource_set(
        &mut self,
        input: &MotionModelInput,
        completed_at: Timestamp,
        resource_leases: &ModelResourceLeaseSet,
    ) -> MotionModelReceipt {
        let eligibility = self.eligibility_for(input, resource_leases);
        let outcome = if eligibility.is_none() {
            ModelInferenceOutcome::ModelUnavailable {
                detected_at: input.requested_at(),
            }
        } else {
            Self::inference_outcome(input, self.backend.infer(input), completed_at)
        };
        self.retain_outcome(input, outcome, eligibility.as_ref())
    }

    fn inference_outcome(
        input: &MotionModelInput,
        result: Result<MotionAction, ModelBackendFailure>,
        completed_at: Timestamp,
    ) -> ModelInferenceOutcome {
        match result {
            Ok(_action)
                if completed_at.domain() != input.deadline().domain()
                    || completed_at.as_nanos() >= input.deadline().as_nanos() =>
            {
                ModelInferenceOutcome::DeadlineMissed {
                    detected_at: completed_at,
                }
            }
            Ok(action) => match MotionModelOutput::new(*input, action, completed_at) {
                Ok(output) => ModelInferenceOutcome::Completed(output),
                Err(_error) => ModelInferenceOutcome::InvalidOutput {
                    failed_at: completed_at,
                },
            },
            Err(failure)
                if failure.code() == kinetra_core::ModelBackendFailureCode::InvalidOutput =>
            {
                ModelInferenceOutcome::InvalidOutput {
                    failed_at: completed_at,
                }
            }
            Err(failure) => ModelInferenceOutcome::BackendFailed {
                failure,
                failed_at: completed_at,
            },
        }
    }

    fn retain_outcome(
        &mut self,
        input: &MotionModelInput,
        outcome: ModelInferenceOutcome,
        eligibility: Option<&ModelEligibilityEvidence>,
    ) -> MotionModelReceipt {
        let receipt = match eligibility {
            Some(evidence) => MotionModelReceipt::new_eligible(*input, outcome, *evidence)
                .unwrap_or_else(|_error| {
                    MotionModelReceipt::new(
                        *input,
                        ModelInferenceOutcome::ModelUnavailable {
                            detected_at: input.requested_at(),
                        },
                    )
                }),
            None => MotionModelReceipt::new(*input, outcome),
        };
        self.retain(&receipt);
        receipt
    }

    /// Executes one heterogeneous, lineage-bound request on the inference
    /// worker using the same ready lifecycle and health gate as motion models.
    ///
    /// This method is intentionally separate from [`Self::run`]: the existing
    /// motion wire remains fixed-size while adapters can choose a typed
    /// payload for a heterogeneous model. No call is made when the generation
    /// is not ready, the model identity differs, or health is stale.
    /// Live adapters should use [`Self::run_state_observed`] to observe completion.
    ///
    /// # Errors
    ///
    /// Returns [`HeterogeneousModelRunError`] for lifecycle, identity, health,
    /// backend, or completion-window failures.
    pub fn run_state<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        completed_at: Timestamp,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        self.run_state_resource_set(input, completed_at, &ModelResourceLeaseSet::default())
    }

    /// Executes a heterogeneous request with finite resource admission.
    ///
    /// # Errors
    ///
    /// Returns [`HeterogeneousModelRunError`] before backend inference when
    /// lease evidence does not authorize the exact execution and deadline.
    pub fn run_state_with_resource<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        completed_at: Timestamp,
        resource_lease: ResourceLease,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        self.run_state_resource_set(
            input,
            completed_at,
            &ModelResourceLeaseSet::execution_only(resource_lease),
        )
    }

    /// Executes a heterogeneous request with an exact model-resource set.
    ///
    /// # Errors
    ///
    /// Returns [`HeterogeneousModelRunError`] before backend inference when
    /// any configured role is absent, substituted, expired, or insufficient.
    pub fn run_state_with_resources<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        completed_at: Timestamp,
        resource_leases: &ModelResourceLeaseSet,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        self.run_state_resource_set(input, completed_at, resource_leases)
    }

    fn run_state_resource_set<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        completed_at: Timestamp,
        resource_leases: &ModelResourceLeaseSet,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        self.validate_state_request(&input, resource_leases, input.input().requested_at())?;
        Self::validate_state_time(
            completed_at,
            input.input().requested_at(),
            input.input().deadline(),
        )?;
        let output = self
            .backend
            .infer_state(&input)
            .map_err(HeterogeneousModelRunError::Backend)?;
        BoundModelStateOutput::new(input, output, completed_at)
            .map_err(HeterogeneousModelRunError::Completion)
    }

    /// Executes a lineage-bound state model with observed entry and completion times.
    ///
    /// Uses the same exact resource gate as [`Self::run_state_with_resources`],
    /// but rechecks health, state/payload validity and the deadline at actual entry, then samples after
    /// inference. It cannot interrupt a blocked backend; the control worker must
    /// independently enforce its deadline. The host clock must be nonblocking,
    /// monotonic, and in the request's clock domain.
    ///
    /// # Errors
    ///
    /// Returns lifecycle, identity, resource, health, backend, or time failures.
    /// No output is returned on clock regression or completion at the deadline.
    pub fn run_state_observed<P, O, const FIELDS: usize>(
        &mut self,
        input: BoundModelStateInput<P, FIELDS>,
        resource_leases: &ModelResourceLeaseSet,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<BoundModelStateOutput<P, O, FIELDS>, HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
        B: ModelStateInferenceBackend<P, FIELDS, Output = O>,
    {
        let started_at = now();
        Self::validate_state_time(
            started_at,
            input.input().requested_at(),
            input.input().deadline(),
        )?;
        self.validate_state_request(&input, resource_leases, started_at)?;
        let result = self.backend.infer_state(&input);
        let completed_at = now();
        Self::validate_state_time(completed_at, started_at, input.input().deadline())?;
        let output = result.map_err(HeterogeneousModelRunError::Backend)?;
        BoundModelStateOutput::new(input, output, completed_at)
            .map_err(HeterogeneousModelRunError::Completion)
    }

    fn validate_state_request<P, const FIELDS: usize>(
        &self,
        input: &BoundModelStateInput<P, FIELDS>,
        resource_leases: &ModelResourceLeaseSet,
        checked_at: Timestamp,
    ) -> Result<(), HeterogeneousModelRunError>
    where
        P: ModelStatePayload<FIELDS>,
    {
        if self.lifecycle != ModelLifecycleState::Ready {
            return Err(HeterogeneousModelRunError::ModelUnavailable);
        }
        if input.input().model_id() != self.descriptor.model_id()
            || input.input().model_revision() != self.descriptor.revision()
        {
            return Err(HeterogeneousModelRunError::ModelIdentityMismatch);
        }
        for field in input.input().state().lineage().fields() {
            if checked_at.as_nanos() >= field.valid_until().as_nanos() {
                return Err(HeterogeneousModelRunError::StateExpired(field.field_id()));
            }
        }
        if let Some(valid_until) = input.payload_valid_until() {
            valid_until
                .checked_duration_since(input.input().requested_at())
                .map_err(HeterogeneousModelRunError::InvalidPayloadValidity)?;
            if checked_at.as_nanos() >= valid_until.as_nanos() {
                return Err(HeterogeneousModelRunError::PayloadExpired(valid_until));
            }
        }
        self.descriptor
            .requirements()
            .validate_resource_leases(
                input.input().execution_id(),
                input.input().requested_at(),
                input.input().deadline(),
                resource_leases,
            )
            .map_err(HeterogeneousModelRunError::Resource)?;
        let health = self.backend.health();
        if health.generation() != self.generation
            || self.last_transition_at.is_some_and(|last| {
                input
                    .input()
                    .requested_at()
                    .checked_duration_since(last)
                    .is_err()
            })
            || !health
                .is_eligible_at(input.input().requested_at())
                .map_err(HeterogeneousModelRunError::Health)?
            || !health
                .is_eligible_at(checked_at)
                .map_err(HeterogeneousModelRunError::Health)?
        {
            return Err(HeterogeneousModelRunError::ModelUnavailable);
        }
        Ok(())
    }

    fn validate_state_time(
        completed_at: Timestamp,
        started_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<(), HeterogeneousModelRunError> {
        completed_at
            .checked_duration_since(started_at)
            .map_err(|error| {
                HeterogeneousModelRunError::Completion(
                    BoundModelStateOutputError::InvalidCompletionTime(error),
                )
            })?;
        if completed_at.domain() != deadline.domain()
            || completed_at.as_nanos() >= deadline.as_nanos()
        {
            return Err(HeterogeneousModelRunError::DeadlineMissed);
        }
        Ok(())
    }

    /// Requests best-effort backend cancellation and records cancellation.
    ///
    /// # Errors
    ///
    /// Returns a backend failure when cleanup could not be requested.
    pub fn cancel(
        &mut self,
        input: &MotionModelInput,
        cancelled_at: Timestamp,
    ) -> Result<MotionModelReceipt, ModelRunnerError> {
        cancelled_at
            .checked_duration_since(input.requested_at())
            .map_err(ModelRunnerError::InvalidTime)?;
        self.backend
            .cancel(input.inference_id())
            .map_err(ModelRunnerError::Backend)?;
        let receipt =
            MotionModelReceipt::new(*input, ModelInferenceOutcome::Cancelled { cancelled_at });
        self.retain(&receipt);
        Ok(receipt)
    }

    /// Returns immutable model metadata.
    #[must_use]
    pub const fn descriptor(&self) -> ModelDescriptor {
        self.descriptor
    }
    /// Returns the authoritative lifecycle state.
    #[must_use]
    pub const fn lifecycle(&self) -> ModelLifecycleState {
        self.lifecycle
    }

    /// Checks current lifecycle, validation, generation, and health freshness.
    ///
    /// Readiness is evaluated at the supplied instant, including the exclusive
    /// health expiry. Incoherent clock or transition time fails closed.
    #[must_use]
    pub fn is_ready_at(&self, checked_at: Timestamp) -> bool {
        let health = self.backend.health();
        self.lifecycle == ModelLifecycleState::Ready
            && self
                .validation
                .is_some_and(|value| value.matches_descriptor(self.descriptor))
            && self
                .last_transition_at
                .is_some_and(|last| checked_at.checked_duration_since(last).is_ok())
            && health.generation() == self.generation
            && health.is_eligible_at(checked_at).unwrap_or(false)
    }
    /// Returns successful validation evidence when ready.
    #[must_use]
    pub const fn validation(&self) -> Option<ModelValidationEvidence> {
        self.validation
    }
    /// Returns retained receipt count, bounded by `RECEIPT_CAPACITY`.
    #[must_use]
    pub const fn receipt_count(&self) -> usize {
        self.receipt_count
    }
    /// Returns the newest retained receipt for `inference_id`, when present.
    #[must_use]
    pub fn receipt(&self, inference_id: InferenceId) -> Option<MotionModelReceipt> {
        self.receipts
            .iter()
            .flatten()
            .copied()
            .find(|receipt| receipt.input().inference_id() == inference_id)
    }

    fn transition(
        &mut self,
        to: ModelLifecycleState,
        occurred_at: Timestamp,
    ) -> Result<ModelLifecycleTransition, ModelRunnerError> {
        self.validate_transition_time(occurred_at)?;
        let transition =
            ModelLifecycleTransition::new(self.generation, self.lifecycle, to, occurred_at)
                .map_err(ModelRunnerError::Lifecycle)?;
        self.lifecycle = transition.to();
        self.last_transition_at = Some(occurred_at);
        Ok(transition)
    }

    fn validate_transition_time(&self, occurred_at: Timestamp) -> Result<(), ModelRunnerError> {
        if let Some(previous) = self.last_transition_at {
            occurred_at
                .checked_duration_since(previous)
                .map_err(ModelRunnerError::InvalidTime)?;
        }
        Ok(())
    }

    fn eligibility_for(
        &self,
        input: &MotionModelInput,
        resource_leases: &ModelResourceLeaseSet,
    ) -> Option<ModelEligibilityEvidence> {
        if self.lifecycle != ModelLifecycleState::Ready || !self.input_matches_descriptor(input) {
            return None;
        }
        let evidence = if resource_leases.is_empty() {
            ModelEligibilityEvidence::new(
                self.descriptor,
                self.ready_transition?,
                self.validation?,
                self.backend.health(),
            )
        } else {
            ModelEligibilityEvidence::new_with_resource_leases(
                self.descriptor,
                self.ready_transition?,
                self.validation?,
                self.backend.health(),
                resource_leases,
            )
        };
        evidence
            .ok()
            .filter(|evidence| evidence.is_eligible_for(input).unwrap_or(false))
    }

    fn input_matches_descriptor(&self, input: &MotionModelInput) -> bool {
        input.model_id() == self.descriptor.model_id()
            && input.model_revision() == self.descriptor.revision()
            && input.artifact_digest() == self.descriptor.artifact_digest()
            && input.backend_id() == self.descriptor.backend_id()
            && input.execution_target_id() == self.descriptor.requirements().execution_target_id()
            && input.policy_id() == self.descriptor.policy_id()
    }

    fn retain(&mut self, receipt: &MotionModelReceipt) {
        self.receipts[self.next_receipt] = Some(*receipt);
        self.next_receipt = (self.next_receipt + 1) % RECEIPT_CAPACITY;
        self.receipt_count = self.receipt_count.saturating_add(1).min(RECEIPT_CAPACITY);
    }
}

/// Failure of managed model lifecycle orchestration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRunnerError {
    /// Receipt storage must have a positive compile-time bound.
    ZeroReceiptCapacity,
    /// Initialization timestamps were incoherent.
    InvalidTime(TimeError),
    /// The requested lifecycle transition was illegal.
    Lifecycle(ModelLifecycleError),
    /// A backend operation failed.
    Backend(ModelBackendFailure),
    /// Validation evidence contradicted immutable metadata.
    ValidationMismatch,
    /// Backend health did not permit readiness.
    Unhealthy,
    /// Health evidence could not be compared at readiness time.
    Health(ModelHealthError),
    /// Observed model loading or validation exhausted its deployment admission.
    DeploymentDeadlineExceeded,
}

/// Failure while executing a heterogeneous model request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeterogeneousModelRunError {
    /// The model generation has not reached a healthy ready state.
    ModelUnavailable,
    /// The request targets another registered model or revision.
    ModelIdentityMismatch,
    /// A bound state field expired before actual backend entry.
    StateExpired(kinetra_core::StateFieldId),
    /// Adapter-owned data expired before actual backend entry.
    PayloadExpired(Timestamp),
    /// Adapter payload validity uses another clock or predates the request.
    InvalidPayloadValidity(TimeError),
    /// Backend health evidence is incoherent at the request instant.
    Health(ModelHealthError),
    /// Finite execution-resource evidence did not authorize this request.
    Resource(ModelResourceEligibilityError),
    /// The adapter rejected the typed request.
    Backend(ModelBackendFailure),
    /// The adapter completed at or beyond the exclusive deadline.
    DeadlineMissed,
    /// Completion time was before the request or used another clock.
    Completion(BoundModelStateOutputError),
}

impl fmt::Display for HeterogeneousModelRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModelUnavailable => formatter.write_str("heterogeneous model is unavailable"),
            Self::ModelIdentityMismatch => {
                formatter.write_str("heterogeneous model identity does not match runner")
            }
            Self::StateExpired(field) => write!(
                formatter,
                "heterogeneous model state field expired: {field:?}"
            ),
            Self::PayloadExpired(deadline) => write!(
                formatter,
                "heterogeneous model payload expired at {deadline:?}"
            ),
            Self::InvalidPayloadValidity(error) => {
                write!(formatter, "invalid heterogeneous payload validity: {error}")
            }
            Self::Health(error) => write!(formatter, "invalid heterogeneous model health: {error}"),
            Self::Resource(error) => {
                write!(formatter, "heterogeneous model resource rejected: {error}")
            }
            Self::Backend(error) => {
                write!(formatter, "heterogeneous model backend failed: {error}")
            }
            Self::DeadlineMissed => {
                formatter.write_str("heterogeneous model completion missed its deadline")
            }
            Self::Completion(error) => {
                write!(formatter, "heterogeneous model output rejected: {error}")
            }
        }
    }
}

impl Error for HeterogeneousModelRunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidPayloadValidity(error) => Some(error),
            Self::Health(error) => Some(error),
            Self::Resource(error) => Some(error),
            Self::Backend(error) => Some(error),
            Self::Completion(error) => Some(error),
            Self::ModelUnavailable
            | Self::ModelIdentityMismatch
            | Self::PayloadExpired(_)
            | Self::StateExpired(_)
            | Self::DeadlineMissed => None,
        }
    }
}

impl fmt::Display for ModelRunnerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroReceiptCapacity => {
                formatter.write_str("model receipt capacity must be non-zero")
            }
            Self::InvalidTime(error) => write!(formatter, "invalid model runner time: {error}"),
            Self::Lifecycle(error) => write!(formatter, "model lifecycle failed: {error}"),
            Self::Backend(error) => write!(formatter, "model backend failed: {error}"),
            Self::ValidationMismatch => {
                formatter.write_str("model validation evidence does not match descriptor")
            }
            Self::Unhealthy => formatter.write_str("model backend health prohibits readiness"),
            Self::DeploymentDeadlineExceeded => {
                formatter.write_str("model deployment deadline exceeded")
            }
            Self::Health(error) => write!(formatter, "invalid model health evidence: {error}"),
        }
    }
}

impl Error for ModelRunnerError {}
