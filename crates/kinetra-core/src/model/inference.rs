use std::{error::Error, fmt};

use crate::{
    ActionId, ExecutionId, InferenceId, IntentId, ModelArtifactDigest, ModelBackendFailure,
    ModelBackendFailureCode, ModelBackendId, ModelExecutionTargetId, ModelId, ModelRevision,
    MotionAction, MotionIntent, PlanarPose, PolicyId, StateSnapshot, StateSourceId, StateVersion,
    StateViewBinding, StateViewLineage, TimeError, Timestamp,
};

/// Backend-independent state envelope for models that consume a bounded
/// heterogeneous view.
///
/// The envelope carries only causal identities, timing, and a validated state
/// binding. A concrete adapter owns the typed values or bulk handles that its
/// backend needs; it never receives a device or actuator handle from this
/// contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelStateInput<const FIELDS: usize> {
    deadline: Timestamp,
    execution_id: ExecutionId,
    inference_id: InferenceId,
    model_id: ModelId,
    model_revision: ModelRevision,
    requested_at: Timestamp,
    state: StateViewBinding<FIELDS>,
}

/// Adapter-owned typed payload that accompanies a validated model state
/// envelope.
///
/// Implementations may contain ordinary typed values or opaque bulk-data
/// handles, but must expose the exact state binding used to obtain them. The
/// trait deliberately does not expose a device, actuator, allocator, or
/// transport handle to the model contract.
pub trait ModelStatePayload<const FIELDS: usize> {
    /// Returns the state binding captured with this payload.
    fn state_binding(&self) -> StateViewBinding<FIELDS>;

    /// Returns an additional exclusive validity deadline for adapter-owned data.
    ///
    /// The default is for ordinary values whose validity is fully described by
    /// the state binding. Bulk-backed payloads must expose any earlier deadline.
    /// This metadata query must be bounded and nonblocking; it must not read or
    /// map payload bytes. It can only restrict, never extend, state validity.
    fn payload_valid_until(&self) -> Option<Timestamp> {
        None
    }
}

/// A model request with an adapter-owned typed payload bound to its lineage.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundModelStateInput<P, const FIELDS: usize> {
    input: ModelStateInput<FIELDS>,
    payload: P,
    payload_valid_until: Option<Timestamp>,
}

impl<P, const FIELDS: usize> BoundModelStateInput<P, FIELDS>
where
    P: ModelStatePayload<FIELDS>,
{
    /// Binds a typed payload from the exact input view and captures its data deadline.
    ///
    /// # Errors
    ///
    /// Returns [`ModelStateInputError::StateBindingMismatch`] when the
    /// payload's provenance differs from the request envelope.
    pub fn new(input: ModelStateInput<FIELDS>, payload: P) -> Result<Self, ModelStateInputError> {
        if payload.state_binding() != input.state() {
            return Err(ModelStateInputError::StateBindingMismatch);
        }
        let payload_valid_until = payload.payload_valid_until();
        Ok(Self {
            input,
            payload,
            payload_valid_until,
        })
    }

    /// Returns the validated request envelope.
    #[must_use]
    pub const fn input(&self) -> ModelStateInput<FIELDS> {
        self.input
    }

    /// Borrows the adapter-owned typed payload.
    #[must_use]
    pub const fn payload(&self) -> &P {
        &self.payload
    }

    /// Returns the adapter-data deadline captured when this request was bound.
    ///
    /// Later changes inside an adapter-owned payload cannot extend this bound.
    #[must_use]
    pub const fn payload_valid_until(&self) -> Option<Timestamp> {
        self.payload_valid_until
    }

    /// Splits the request into its immutable envelope and payload.
    ///
    /// The captured additional deadline is discarded. To retain that evidence,
    /// keep the bound request or retrieve its deadline before decomposition.
    #[must_use]
    pub fn into_parts(self) -> (ModelStateInput<FIELDS>, P) {
        (self.input, self.payload)
    }
}

/// Typed output produced for a bound heterogeneous model request.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundModelStateOutput<P, O, const FIELDS: usize> {
    completed_at: Timestamp,
    input: BoundModelStateInput<P, FIELDS>,
    output: O,
}

impl<P, O, const FIELDS: usize> BoundModelStateOutput<P, O, FIELDS>
where
    P: ModelStatePayload<FIELDS>,
{
    /// Creates an output only when completion is inside the request window.
    ///
    /// # Errors
    ///
    /// Returns [`BoundModelStateOutputError`] when completion is before the
    /// request, uses another clock, or reaches the exclusive deadline.
    pub fn new(
        input: BoundModelStateInput<P, FIELDS>,
        output: O,
        completed_at: Timestamp,
    ) -> Result<Self, BoundModelStateOutputError> {
        completed_at
            .checked_duration_since(input.input().requested_at())
            .map_err(BoundModelStateOutputError::InvalidCompletionTime)?;
        if completed_at.domain() != input.input().deadline().domain()
            || completed_at.as_nanos() >= input.input().deadline().as_nanos()
        {
            return Err(BoundModelStateOutputError::CompletionAtOrAfterDeadline);
        }
        Ok(Self {
            completed_at,
            input,
            output,
        })
    }

    /// Returns the exact bound input consumed by the adapter.
    #[must_use]
    pub fn input(&self) -> &BoundModelStateInput<P, FIELDS> {
        &self.input
    }

    /// Returns the typed adapter output.
    #[must_use]
    pub fn output(&self) -> &O {
        &self.output
    }

    /// Returns when the adapter completed.
    #[must_use]
    pub const fn completed_at(&self) -> Timestamp {
        self.completed_at
    }

    /// Splits the output into its input, typed result, and completion time.
    #[must_use]
    pub fn into_parts(self) -> (BoundModelStateInput<P, FIELDS>, O, Timestamp) {
        (self.input, self.output, self.completed_at)
    }
}

/// Failure to construct an in-window heterogeneous model output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundModelStateOutputError {
    /// Completion time is before the request or uses an incomparable clock.
    InvalidCompletionTime(TimeError),
    /// Completion reached or crossed the exclusive model deadline.
    CompletionAtOrAfterDeadline,
}

impl fmt::Display for BoundModelStateOutputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCompletionTime(error) => {
                write!(
                    formatter,
                    "invalid heterogeneous model completion time: {error}"
                )
            }
            Self::CompletionAtOrAfterDeadline => {
                formatter.write_str("heterogeneous model completion reached its deadline")
            }
        }
    }
}

impl Error for BoundModelStateOutputError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidCompletionTime(error) => Some(error),
            Self::CompletionAtOrAfterDeadline => None,
        }
    }
}

impl<const FIELDS: usize> ModelStateInput<FIELDS> {
    /// Creates a model state envelope with a non-empty execution window.
    ///
    /// # Errors
    ///
    /// Returns [`ModelStateInputError`] when the deadline is empty or
    /// incomparable with the request/binding time.
    pub fn new(
        model_id: ModelId,
        model_revision: ModelRevision,
        inference_id: InferenceId,
        execution_id: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
        state: StateViewBinding<FIELDS>,
    ) -> Result<Self, ModelStateInputError> {
        let duration = deadline
            .checked_duration_since(requested_at)
            .map_err(ModelStateInputError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(ModelStateInputError::EmptyDeadline);
        }
        if state.at() != requested_at {
            return Err(ModelStateInputError::StateTimeMismatch);
        }
        Ok(Self {
            deadline,
            execution_id,
            inference_id,
            model_id,
            model_revision,
            requested_at,
            state,
        })
    }

    /// Returns the model identity.
    #[must_use]
    pub const fn model_id(self) -> ModelId {
        self.model_id
    }

    /// Returns the immutable model revision.
    #[must_use]
    pub const fn model_revision(self) -> ModelRevision {
        self.model_revision
    }

    /// Returns the inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }

    /// Returns the owning execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the request time.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }

    /// Returns the exclusive model deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }

    /// Returns the validated heterogeneous state binding.
    #[must_use]
    pub const fn state(self) -> StateViewBinding<FIELDS> {
        self.state
    }
}

/// Failure to construct a heterogeneous model state envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStateInputError {
    /// Request and deadline use incomparable clocks or are reversed.
    InvalidDeadline(TimeError),
    /// The exclusive deadline equals the request time.
    EmptyDeadline,
    /// The bound state view was captured at another instant.
    StateTimeMismatch,
    /// The typed payload was produced from another state view.
    StateBindingMismatch,
}

impl fmt::Display for ModelStateInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDeadline(error) => {
                write!(formatter, "invalid model state deadline: {error}")
            }
            Self::EmptyDeadline => {
                formatter.write_str("model state deadline must be after request")
            }
            Self::StateTimeMismatch => {
                formatter.write_str("model state binding time differs from request")
            }
            Self::StateBindingMismatch => {
                formatter.write_str("model state payload binding differs from request")
            }
        }
    }
}

impl Error for ModelStateInputError {}

/// Fully bound input for one motion-model inference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionModelInput {
    artifact_digest: ModelArtifactDigest,
    backend_id: ModelBackendId,
    current_pose: PlanarPose,
    deadline: Timestamp,
    execution_target_id: ModelExecutionTargetId,
    execution_id: ExecutionId,
    inference_id: InferenceId,
    intent: MotionIntent,
    intent_id: IntentId,
    model_id: ModelId,
    model_revision: ModelRevision,
    observed_at: Timestamp,
    policy_id: PolicyId,
    requested_at: Timestamp,
    state_source: StateSourceId,
    state_valid_until: Timestamp,
    state_version: StateVersion,
    state_lineage: Option<StateViewLineage<1>>,
}

impl MotionModelInput {
    /// Binds a model descriptor, exact intent, and authoritative pose snapshot.
    ///
    /// # Errors
    ///
    /// Rejects a non-forward deadline, incomparable timestamps, or state that
    /// is already stale when the request is made.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        inference_id: InferenceId,
        descriptor: crate::ModelDescriptor,
        execution_id: ExecutionId,
        intent_id: IntentId,
        intent: MotionIntent,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<Self, MotionModelInputError> {
        let duration = deadline
            .checked_duration_since(requested_at)
            .map_err(MotionModelInputError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(MotionModelInputError::EmptyDeadline);
        }
        snapshot
            .require_fresh_at(requested_at)
            .map_err(MotionModelInputError::StateUnavailable)?;
        Ok(Self {
            artifact_digest: descriptor.artifact_digest(),
            backend_id: descriptor.backend_id(),
            current_pose: *snapshot.state(),
            deadline,
            execution_target_id: descriptor.requirements().execution_target_id(),
            execution_id,
            inference_id,
            intent,
            intent_id,
            model_id: descriptor.model_id(),
            model_revision: descriptor.revision(),
            observed_at: snapshot.observed_at(),
            policy_id: descriptor.policy_id(),
            requested_at,
            state_source: snapshot.source(),
            state_valid_until: snapshot.valid_until(),
            state_version: snapshot.version(),
            state_lineage: None,
        })
    }

    /// Binds a model request to an exact fixed-size state-view lineage.
    ///
    /// The lineage must describe the same snapshot and requested read instant.
    /// It carries provenance without copying bulk state or exposing a store
    /// handle to the model worker.
    ///
    /// # Errors
    ///
    /// Returns [`MotionModelInputError::StateLineageMismatch`] when the
    /// lineage differs from the supplied snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_lineage(
        inference_id: InferenceId,
        descriptor: crate::ModelDescriptor,
        execution_id: ExecutionId,
        intent_id: IntentId,
        intent: MotionIntent,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
        state_lineage: StateViewLineage<1>,
    ) -> Result<Self, MotionModelInputError> {
        let mut input = Self::new(
            inference_id,
            descriptor,
            execution_id,
            intent_id,
            intent,
            snapshot,
            requested_at,
            deadline,
        )?;
        let [field] = state_lineage.fields();
        if state_lineage.at() != requested_at
            || field.source() != snapshot.source()
            || field.version() != snapshot.version()
            || field.observed_at() != snapshot.observed_at()
            || field.valid_until() != snapshot.valid_until()
        {
            return Err(MotionModelInputError::StateLineageMismatch);
        }
        input.state_lineage = Some(state_lineage);
        Ok(input)
    }

    /// Returns the inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }
    /// Returns the physical execution identity that owns this request.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the model identity.
    #[must_use]
    pub const fn model_id(self) -> ModelId {
        self.model_id
    }
    /// Returns the model revision.
    #[must_use]
    pub const fn model_revision(self) -> ModelRevision {
        self.model_revision
    }
    /// Returns the artifact digest.
    #[must_use]
    pub const fn artifact_digest(self) -> ModelArtifactDigest {
        self.artifact_digest
    }
    /// Returns the backend identity.
    #[must_use]
    pub const fn backend_id(self) -> ModelBackendId {
        self.backend_id
    }
    /// Returns the execution-target identity.
    #[must_use]
    pub const fn execution_target_id(self) -> ModelExecutionTargetId {
        self.execution_target_id
    }
    /// Returns the learned-policy identity.
    #[must_use]
    pub const fn policy_id(self) -> PolicyId {
        self.policy_id
    }
    /// Returns the intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
    /// Returns the exact typed intent.
    #[must_use]
    pub const fn intent(self) -> MotionIntent {
        self.intent
    }
    /// Returns the state source.
    #[must_use]
    pub const fn state_source(self) -> StateSourceId {
        self.state_source
    }
    /// Returns the state version.
    #[must_use]
    pub const fn state_version(self) -> StateVersion {
        self.state_version
    }
    /// Returns the state observation time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns the state validity deadline.
    #[must_use]
    pub const fn state_valid_until(self) -> Timestamp {
        self.state_valid_until
    }
    /// Returns exact state-view lineage when this input came from a bound view.
    #[must_use]
    pub const fn state_lineage(self) -> Option<StateViewLineage<1>> {
        self.state_lineage
    }

    /// Returns the exact current pose.
    #[must_use]
    pub const fn current_pose(self) -> PlanarPose {
        self.current_pose
    }
    /// Returns the inference request time.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns the exclusive inference deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
}

/// Invalid input lineage or timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionModelInputError {
    /// Request and deadline timestamps were incomparable or reversed.
    InvalidDeadline(TimeError),
    /// The exclusive deadline equaled the request time.
    EmptyDeadline,
    /// The supplied state was not fresh at request time.
    StateUnavailable(crate::StateFreshnessError),
    /// The supplied state-view lineage did not exactly describe the snapshot.
    StateLineageMismatch,
}

impl fmt::Display for MotionModelInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDeadline(error) => {
                write!(formatter, "invalid inference deadline: {error}")
            }
            Self::EmptyDeadline => formatter.write_str("inference deadline must be after request"),
            Self::StateUnavailable(error) => {
                write!(formatter, "model input state unavailable: {error}")
            }
            Self::StateLineageMismatch => {
                formatter.write_str("model input state-view lineage does not match snapshot")
            }
        }
    }
}

impl Error for MotionModelInputError {}

/// Typed candidate returned by a motion model backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionModelOutput {
    action: MotionAction,
    completed_at: Timestamp,
    inference_id: InferenceId,
}

impl MotionModelOutput {
    /// Creates an output tied to one inference and completion timestamp.
    ///
    /// # Errors
    ///
    /// Rejects a completion timestamp in another clock or before the request.
    pub fn new(
        input: MotionModelInput,
        action: MotionAction,
        completed_at: Timestamp,
    ) -> Result<Self, MotionModelOutputError> {
        completed_at
            .checked_duration_since(input.requested_at())
            .map_err(MotionModelOutputError::InvalidCompletionTime)?;
        Ok(Self {
            action,
            completed_at,
            inference_id: input.inference_id(),
        })
    }

    /// Returns the inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }
    /// Returns the typed candidate action.
    #[must_use]
    pub const fn action(self) -> MotionAction {
        self.action
    }
    /// Returns backend completion time.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
}

/// Invalid typed model output evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionModelOutputError {
    /// Completion was incomparable with or preceded its request.
    InvalidCompletionTime(TimeError),
}

impl fmt::Display for MotionModelOutputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCompletionTime(error) => {
                write!(formatter, "invalid model completion time: {error}")
            }
        }
    }
}

impl Error for MotionModelOutputError {}

/// Terminal result of one accepted inference request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModelInferenceOutcome {
    /// A typed finite output completed before the exclusive deadline.
    Completed(MotionModelOutput),
    /// No eligible output completed before the exclusive deadline.
    DeadlineMissed {
        /// Time at which the exclusive deadline miss became authoritative.
        detected_at: Timestamp,
    },
    /// The backend returned a named adapter failure.
    BackendFailed {
        /// Stable backend-owned failure category.
        failure: ModelBackendFailure,
        /// Time at which backend failure became authoritative.
        failed_at: Timestamp,
    },
    /// Backend data failed typed output validation.
    InvalidOutput {
        /// Time at which output rejection became authoritative.
        failed_at: Timestamp,
    },
    /// Lifecycle or health prohibited inference.
    ModelUnavailable {
        /// Time at which ineligibility became authoritative.
        detected_at: Timestamp,
    },
    /// Work was cancelled and no later output may be selected.
    Cancelled {
        /// Time at which cancellation prohibited later selection.
        cancelled_at: Timestamp,
    },
}

/// Immutable request and terminal outcome evidence for one inference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionModelReceipt {
    eligibility: Option<crate::ModelEligibilityEvidence>,
    input: MotionModelInput,
    outcome: ModelInferenceOutcome,
}

impl MotionModelReceipt {
    /// Creates a receipt from one exact input and its terminal outcome.
    #[must_use]
    pub const fn new(input: MotionModelInput, outcome: ModelInferenceOutcome) -> Self {
        Self {
            eligibility: None,
            input,
            outcome,
        }
    }
    /// Creates a receipt carrying replayable model-readiness evidence.
    ///
    /// # Errors
    ///
    /// Rejects eligibility evidence that does not authorize this exact input.
    pub fn new_eligible(
        input: MotionModelInput,
        outcome: ModelInferenceOutcome,
        eligibility: crate::ModelEligibilityEvidence,
    ) -> Result<Self, crate::ModelEligibilityError> {
        if !eligibility.is_eligible_for(&input)? {
            return Err(crate::ModelEligibilityError::ValidationMismatch);
        }
        Ok(Self {
            eligibility: Some(eligibility),
            input,
            outcome,
        })
    }
    /// Returns readiness evidence when inference began from an eligible model.
    #[must_use]
    pub const fn eligibility(self) -> Option<crate::ModelEligibilityEvidence> {
        self.eligibility
    }
    /// Returns exact inference input evidence.
    #[must_use]
    pub const fn input(self) -> MotionModelInput {
        self.input
    }
    /// Returns the terminal inference outcome.
    #[must_use]
    pub const fn outcome(self) -> ModelInferenceOutcome {
        self.outcome
    }
    /// Returns when the terminal inference outcome became authoritative.
    #[must_use]
    pub const fn occurred_at(self) -> Timestamp {
        match self.outcome {
            ModelInferenceOutcome::Completed(output) => output.completed_at(),
            ModelInferenceOutcome::DeadlineMissed { detected_at }
            | ModelInferenceOutcome::ModelUnavailable { detected_at } => detected_at,
            ModelInferenceOutcome::BackendFailed { failed_at, .. }
            | ModelInferenceOutcome::InvalidOutput { failed_at } => failed_at,
            ModelInferenceOutcome::Cancelled { cancelled_at } => cancelled_at,
        }
    }
}

/// Exact model evidence field that failed control-side lineage validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelLineageField {
    /// Execution identity differed from active authority.
    Execution,
    /// Intent identity differed from active authority.
    Intent,
    /// Exact typed intent differed from the admitted intent.
    IntentValue,
    /// Model identity differed from the descriptor.
    Model,
    /// Immutable model revision differed.
    ModelRevision,
    /// Artifact digest differed.
    ArtifactDigest,
    /// Backend identity differed.
    Backend,
    /// Execution-target identity differed.
    ExecutionTarget,
    /// Learned-policy identity differed.
    Policy,
    /// Inference identity differed between request and receipt.
    Inference,
    /// State source differed from authoritative control state.
    StateSource,
    /// State version differed from authoritative control state.
    StateVersion,
    /// Exact pose differed from authoritative control state.
    StateValue,
    /// Exact state-view field lineage differed.
    StateView,
}

/// Stable reason a completed inference could not become a policy candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelInferenceRejectionReason {
    /// Request, receipt, descriptor, or active execution lineage differed.
    LineageMismatch(ModelLineageField),
    /// The inference result reached or passed its exclusive deadline.
    DeadlineMissed,
    /// The inference result was no longer valid at policy-selection time.
    StateExpired,
    /// The backend returned a named failure.
    BackendFailed(ModelBackendFailureCode),
    /// Backend output failed typed validation.
    InvalidOutput,
    /// Lifecycle or health prohibited model use.
    ModelUnavailable,
    /// Cancellation prohibited this inference identity from selection.
    Cancelled,
}

/// Evidence that one learned model action was selected for command safety.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPolicySelection {
    action_id: ActionId,
    inference_id: InferenceId,
    policy_id: PolicyId,
    selected_at: Timestamp,
    state_source: StateSourceId,
    state_version: StateVersion,
}

impl ModelPolicySelection {
    /// Creates exact learned-policy selection evidence.
    #[must_use]
    pub const fn new(
        action_id: ActionId,
        inference_id: InferenceId,
        policy_id: PolicyId,
        state_source: StateSourceId,
        state_version: StateVersion,
        selected_at: Timestamp,
    ) -> Self {
        Self {
            action_id,
            inference_id,
            policy_id,
            selected_at,
            state_source,
            state_version,
        }
    }
    /// Returns the selected action identity.
    #[must_use]
    pub const fn action_id(self) -> ActionId {
        self.action_id
    }
    /// Returns the inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }
    /// Returns the learned-policy identity.
    #[must_use]
    pub const fn policy_id(self) -> PolicyId {
        self.policy_id
    }
    /// Returns the state source.
    #[must_use]
    pub const fn state_source(self) -> StateSourceId {
        self.state_source
    }
    /// Returns the state version.
    #[must_use]
    pub const fn state_version(self) -> StateVersion {
        self.state_version
    }
    /// Returns when selection became authoritative.
    #[must_use]
    pub const fn selected_at(self) -> Timestamp {
        self.selected_at
    }
}

/// Evidence that a rejected model result selected its declared rule fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFallbackSelection {
    action_id: ActionId,
    fallback_policy_id: PolicyId,
    inference_id: InferenceId,
    reason: ModelInferenceRejectionReason,
    selected_at: Timestamp,
}

impl ModelFallbackSelection {
    /// Creates exact deterministic fallback-selection evidence.
    #[must_use]
    pub const fn new(
        action_id: ActionId,
        inference_id: InferenceId,
        fallback_policy_id: PolicyId,
        reason: ModelInferenceRejectionReason,
        selected_at: Timestamp,
    ) -> Self {
        Self {
            action_id,
            fallback_policy_id,
            inference_id,
            reason,
            selected_at,
        }
    }
    /// Returns the fallback action identity.
    #[must_use]
    pub const fn action_id(self) -> ActionId {
        self.action_id
    }
    /// Returns the rejected inference identity.
    #[must_use]
    pub const fn inference_id(self) -> InferenceId {
        self.inference_id
    }
    /// Returns the declared fallback-policy identity.
    #[must_use]
    pub const fn fallback_policy_id(self) -> PolicyId {
        self.fallback_policy_id
    }
    /// Returns the exact model rejection cause.
    #[must_use]
    pub const fn reason(self) -> ModelInferenceRejectionReason {
        self.reason
    }
    /// Returns when fallback selection became authoritative.
    #[must_use]
    pub const fn selected_at(self) -> Timestamp {
        self.selected_at
    }
}
