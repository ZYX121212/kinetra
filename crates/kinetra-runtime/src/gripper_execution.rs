//! Bounded end-to-end execution path for semantic gripper intents.

use std::{error::Error, fmt};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, CancellationDisposition, CancellationReason,
    CapabilityId, CommandBlocked, CommandSafetyDecision, DeviceDispatchAck, DeviceDispatchAckError,
    DeviceId, EpisodeId, EventId, ExecutionEventPayload, ExecutionFailureReason, ExecutionId,
    ExecutionPermit, ExecutionReceipt, ExecutionReceiptError, ExecutionStage,
    ExecutionTerminalReceipt, ExecutionTerminalReceiptError, ExecutionTermination, FallbackTrigger,
    GripperAction, GripperDevice, GripperIntent, GripperObservation, IntentId, OrphanBehavior,
    PermitCreationError, PermitDispatchError, PermitEvidenceError, PermitStateEvidence,
    PermitSubject, PermitUseError, PermitValidity, PermittedActionEvidence, PolicyId, PrincipalId,
    ResourceLease, ResourceLeaseError, StateSnapshot, TimeError, Timestamp,
};

use crate::{
    BoundedEventRecorder, EventBufferCapacity, EventLoss, GripperSafetyRuntime,
    GripperSkillRequest, GripperVerifier, RecordedEvents, RecorderError, SessionLease,
    SessionLeaseError,
};

/// Complete successful gripper execution receipt.
pub type GripperExecutionReceipt = ExecutionReceipt<GripperObservation, crate::GripperVerification>;

/// Runtime-owned stage of a gripper execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperExecutionPhase {
    /// No request has been admitted.
    Ready,
    /// Authority, intent safety, and permit issuance succeeded.
    Active,
    /// One action was dispatched and awaits physical observation.
    AwaitingObservation,
    /// A physical observation awaits outcome verification.
    AwaitingVerification,
    /// Verification completed and a success or mismatch receipt was retained.
    Completed,
    /// A non-success terminal receipt was retained.
    Terminal,
}

/// Semantic request submitted to the gripper execution path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperExecutionRequest {
    capability_id: CapabilityId,
    device_id: DeviceId,
    execution_id: ExecutionId,
    intent: GripperIntent,
    intent_id: IntentId,
    principal_id: PrincipalId,
    requested_at: Timestamp,
}

impl GripperExecutionRequest {
    /// Creates one causally identified gripper request.
    #[must_use]
    pub const fn new(
        execution_id: ExecutionId,
        intent_id: IntentId,
        principal_id: PrincipalId,
        capability_id: CapabilityId,
        device_id: DeviceId,
        requested_at: Timestamp,
        intent: GripperIntent,
    ) -> Self {
        Self {
            capability_id,
            device_id,
            execution_id,
            intent,
            intent_id,
            principal_id,
            requested_at,
        }
    }

    /// Returns the execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
    /// Returns the requesting principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal_id
    }
    /// Returns the requested capability.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }
    /// Returns the target device.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }
    /// Returns when the request entered the runtime.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns the semantic gripper intent.
    #[must_use]
    pub const fn intent(self) -> GripperIntent {
        self.intent
    }
}

/// Admission inputs for a gripper execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperAdmissionConfig {
    intent_evaluated_at: Timestamp,
    orphan_behavior: OrphanBehavior,
    permit_validity: PermitValidity,
    resource_lease: Option<ResourceLease>,
    session_lease: Option<SessionLease>,
}

/// Complete caller input for one gripper lifecycle cancellation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperCancellationRequest {
    fallback_action_id: ActionId,
    fallback_timing: GripperFallbackTiming,
    occurred_at: Timestamp,
    reason: CancellationReason,
}

impl GripperCancellationRequest {
    /// Creates a cancellation request with a preallocated fallback identity.
    #[must_use]
    pub const fn new(
        reason: CancellationReason,
        occurred_at: Timestamp,
        fallback_action_id: ActionId,
        fallback_timing: GripperFallbackTiming,
    ) -> Self {
        Self {
            fallback_action_id,
            fallback_timing,
            occurred_at,
            reason,
        }
    }

    /// Returns the lifecycle cancellation reason.
    #[must_use]
    pub const fn reason(self) -> CancellationReason {
        self.reason
    }
    /// Returns when cancellation became authoritative.
    #[must_use]
    pub const fn occurred_at(self) -> Timestamp {
        self.occurred_at
    }
    /// Returns the reserved fallback action identity.
    #[must_use]
    pub const fn fallback_action_id(self) -> ActionId {
        self.fallback_action_id
    }
    /// Returns timing for a newly dispatched fallback.
    #[must_use]
    pub const fn fallback_timing(self) -> GripperFallbackTiming {
        self.fallback_timing
    }
}

/// Non-terminal progress after a gripper cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperCancellationStatus {
    /// Cancellation dispatched a new controlled stop.
    FallbackDispatched(DeviceDispatchAck),
}

/// Result of one local gripper watchdog check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperWatchdogStatus {
    /// The owning session remains inside its half-open lease.
    Healthy {
        /// Exclusive heartbeat deadline.
        valid_until: Timestamp,
    },
    /// Lease expiry dispatched a bounded controlled stop.
    FallbackDispatched(DeviceDispatchAck),
}

/// Result of one local resource-lease liveness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperResourceStatus {
    /// The permit-bound resource lease remains inside its half-open interval.
    Healthy {
        /// Exclusive resource lease deadline.
        valid_until: Timestamp,
    },
    /// Resource expiry dispatched a bounded controlled-stop fallback.
    FallbackDispatched(DeviceDispatchAck),
}

impl GripperAdmissionConfig {
    /// Creates bounded admission timing and permit policy.
    #[must_use]
    pub const fn new(
        intent_evaluated_at: Timestamp,
        permit_validity: PermitValidity,
        orphan_behavior: OrphanBehavior,
    ) -> Self {
        Self {
            intent_evaluated_at,
            orphan_behavior,
            permit_validity,
            resource_lease: None,
            session_lease: None,
        }
    }

    /// Adds an optional resource lease bound to the issued permit.
    #[must_use]
    pub const fn with_resource_lease(mut self, lease: ResourceLease) -> Self {
        self.resource_lease = Some(lease);
        self
    }

    /// Returns the intent-safety evaluation time.
    #[must_use]
    pub const fn intent_evaluated_at(self) -> Timestamp {
        self.intent_evaluated_at
    }
    /// Returns the finite permit contract.
    #[must_use]
    pub const fn permit_validity(self) -> PermitValidity {
        self.permit_validity
    }
    /// Returns the declared orphan behavior.
    #[must_use]
    pub const fn orphan_behavior(self) -> OrphanBehavior {
        self.orphan_behavior
    }
    /// Returns the optional resource lease.
    #[must_use]
    pub const fn resource_lease(self) -> Option<ResourceLease> {
        self.resource_lease
    }

    /// Adds a finite session lease monitored by the local watchdog.
    #[must_use]
    pub const fn with_session_lease(mut self, lease: SessionLease) -> Self {
        self.session_lease = Some(lease);
        self
    }

    /// Returns the optional session lease.
    #[must_use]
    pub const fn session_lease(self) -> Option<SessionLease> {
        self.session_lease
    }
}

/// Instants used by one policy-to-device gripper dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(clippy::struct_field_names)]
pub struct GripperDispatchTiming {
    command_evaluated_at: Timestamp,
    dispatched_at: Timestamp,
    permit_used_at: Timestamp,
    policy_produced_at: Timestamp,
}

impl GripperDispatchTiming {
    /// Creates dispatch timing after checking its causal order.
    ///
    /// # Errors
    ///
    /// Returns [`GripperTimingError`] when clocks differ or the instants move
    /// backwards.
    pub fn new(
        policy_produced_at: Timestamp,
        command_evaluated_at: Timestamp,
        permit_used_at: Timestamp,
        dispatched_at: Timestamp,
    ) -> Result<Self, GripperTimingError> {
        check_time(
            command_evaluated_at,
            policy_produced_at,
            GripperTimeRelation::CommandAfterPolicy,
        )?;
        check_time(
            permit_used_at,
            command_evaluated_at,
            GripperTimeRelation::PermitAfterCommand,
        )?;
        check_time(
            dispatched_at,
            permit_used_at,
            GripperTimeRelation::DispatchAfterPermit,
        )?;
        Ok(Self {
            command_evaluated_at,
            dispatched_at,
            permit_used_at,
            policy_produced_at,
        })
    }
    /// Returns policy production time.
    #[must_use]
    pub const fn policy_produced_at(self) -> Timestamp {
        self.policy_produced_at
    }
    /// Returns command-safety evaluation time.
    #[must_use]
    pub const fn command_evaluated_at(self) -> Timestamp {
        self.command_evaluated_at
    }
    /// Returns permit-consumption time.
    #[must_use]
    pub const fn permit_used_at(self) -> Timestamp {
        self.permit_used_at
    }
    /// Returns the earliest acceptable dispatch-boundary sample.
    ///
    /// The adapter supplies the actual instant after permit-use recording.
    #[must_use]
    pub const fn dispatched_at(self) -> Timestamp {
        self.dispatched_at
    }
}

/// Instants used to finish gripper verification and receipt recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperVerificationTiming {
    receipt_recorded_at: Timestamp,
    verified_at: Timestamp,
}

/// Instants used by a bounded gripper fallback dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(clippy::struct_field_names)]
pub struct GripperFallbackTiming {
    command_evaluated_at: Timestamp,
    dispatched_at: Timestamp,
    permit_used_at: Timestamp,
    started_at: Timestamp,
}

impl GripperFallbackTiming {
    /// Creates fallback timing after checking its causal order.
    ///
    /// # Errors
    ///
    /// Returns [`GripperTimingError`] when the fallback instants move
    /// backwards or use different clock domains.
    pub fn new(
        started_at: Timestamp,
        command_evaluated_at: Timestamp,
        permit_used_at: Timestamp,
        dispatched_at: Timestamp,
    ) -> Result<Self, GripperTimingError> {
        check_time(
            command_evaluated_at,
            started_at,
            GripperTimeRelation::FallbackCommandAfterStart,
        )?;
        check_time(
            permit_used_at,
            command_evaluated_at,
            GripperTimeRelation::PermitAfterCommand,
        )?;
        check_time(
            dispatched_at,
            permit_used_at,
            GripperTimeRelation::DispatchAfterPermit,
        )?;
        Ok(Self {
            command_evaluated_at,
            dispatched_at,
            permit_used_at,
            started_at,
        })
    }

    /// Returns when fallback execution began.
    #[must_use]
    pub const fn started_at(self) -> Timestamp {
        self.started_at
    }
    /// Returns command-safety evaluation time.
    #[must_use]
    pub const fn command_evaluated_at(self) -> Timestamp {
        self.command_evaluated_at
    }
    /// Returns permit-consumption time.
    #[must_use]
    pub const fn permit_used_at(self) -> Timestamp {
        self.permit_used_at
    }
    /// Returns the earliest acceptable dispatch-boundary sample.
    ///
    /// The adapter supplies the actual instant after permit-use recording.
    #[must_use]
    pub const fn dispatched_at(self) -> Timestamp {
        self.dispatched_at
    }
}

impl GripperVerificationTiming {
    /// Creates verification timing after checking receipt order.
    ///
    /// # Errors
    ///
    /// Returns [`GripperTimingError`] when receipt recording predates
    /// verification or uses another clock.
    pub fn new(
        verified_at: Timestamp,
        receipt_recorded_at: Timestamp,
    ) -> Result<Self, GripperTimingError> {
        check_time(
            receipt_recorded_at,
            verified_at,
            GripperTimeRelation::ReceiptAfterVerification,
        )?;
        Ok(Self {
            receipt_recorded_at,
            verified_at,
        })
    }
    /// Returns verification time.
    #[must_use]
    pub const fn verified_at(self) -> Timestamp {
        self.verified_at
    }
    /// Returns receipt-recording time.
    #[must_use]
    pub const fn receipt_recorded_at(self) -> Timestamp {
        self.receipt_recorded_at
    }
}

/// Successful stage advancement or a recorded terminal outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum GripperStepOutcome<T> {
    /// The stage advanced.
    Advanced(T),
    /// The execution ended without more physical authority.
    Terminated(ExecutionTerminalReceipt),
}

#[derive(Debug)]
struct ActiveGripperExecution {
    approved_intent: GripperIntent,
    permit: ExecutionPermit,
    session_lease: Option<SessionLease>,
}

#[derive(Debug, Clone, Copy)]
struct PendingGripperExecution {
    acknowledgement: DeviceDispatchAck,
    action: GripperAction,
    action_evidence: PermittedActionEvidence,
    observation: Option<GripperObservation>,
    observation_attempt: Option<GripperObservationAttempt>,
    termination: Option<ExecutionTermination>,
}

#[derive(Debug, Clone, Copy)]
struct GripperObservationAttempt {
    started_at: Timestamp,
    result: Result<GripperObservation, ()>,
}

/// Errors at the typed gripper orchestration boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperExecutionError {
    /// API call does not match the runtime phase.
    InvalidPhase {
        /// Required phase.
        expected: GripperExecutionPhase,
        /// Current phase.
        actual: GripperExecutionPhase,
    },
    /// Authority evidence did not match the request context.
    AuthorityContextMismatch {
        /// Context field that differed.
        field: GripperExecutionField,
        /// Request value.
        expected: u128,
        /// Authority value.
        actual: u128,
    },
    /// An allowed authority decision could not be converted into a grant.
    AuthorityGrantInvariant,
    /// Intent-safety evidence could not be bound to a permit.
    PermitEvidenceInvariant(PermitEvidenceError),
    /// A causal time relation could not be proven.
    Timing(GripperTimingError),
    /// Permit evidence could not be constructed or consumed.
    PermitCreation(PermitCreationError),
    /// Permit use failed before dispatch.
    PermitUse(PermitUseError),
    /// Dispatch time could not be bound to the permit.
    PermitDispatch(PermitDispatchError),
    /// Device acknowledgement could not be constructed or matched.
    Acknowledgement(DeviceDispatchAckError),
    /// Physical observation or verification time was incoherent.
    ObservationTime(TimeError),
    /// An acquired observation must be finalized before another read.
    ObservationCompletionPending,
    /// No acquired observation is available for completion.
    NoObservationCompletionPending,
    /// Execution deadline leaves no valid permit interval for recovery.
    ExecutionDeadlineOutsidePermit,
    /// A deadline cannot supersede an already selected fallback.
    ExecutionDeadlineDuringFallback,
    /// Receipt construction failed.
    Receipt(ExecutionReceiptError),
    /// Terminal receipt construction failed.
    TerminalReceipt(ExecutionTerminalReceiptError),
    /// Event retention failed.
    Recording(RecorderError),
    /// Event identifiers reached their finite limit.
    EventIdExhausted,
    /// The watchdog was requested without a session lease.
    WatchdogNotConfigured,
    /// The watchdog check used incoherent lease time.
    Watchdog(SessionLeaseError),
    /// A resource liveness check was requested without a permit-bound lease.
    ResourceLeaseNotConfigured,
    /// The resource liveness check used incoherent lease time.
    ResourceLease(ResourceLeaseError),
}

impl fmt::Display for GripperExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPhase { expected, actual } => {
                write!(f, "gripper phase must be {expected:?}, got {actual:?}")
            }
            Self::AuthorityContextMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "gripper authority {field:?} mismatch: expected {expected}, got {actual}"
            ),
            Self::AuthorityGrantInvariant => {
                f.write_str("allowed gripper authority did not produce a grant")
            }
            Self::PermitEvidenceInvariant(error) => {
                write!(f, "gripper permit evidence invariant failed: {error}")
            }
            Self::Timing(error) => write!(f, "gripper timing error: {error}"),
            Self::PermitCreation(error) => write!(f, "gripper permit creation failed: {error}"),
            Self::PermitUse(error) => write!(f, "gripper permit use failed: {error}"),
            Self::PermitDispatch(error) => write!(f, "gripper permit dispatch failed: {error}"),
            Self::Acknowledgement(error) => write!(f, "gripper acknowledgement failed: {error}"),
            Self::ObservationTime(error) => write!(f, "gripper observation time failed: {error}"),
            Self::ObservationCompletionPending => {
                f.write_str("gripper observation completion pending")
            }
            Self::NoObservationCompletionPending => {
                f.write_str("no gripper observation completion pending")
            }
            Self::ExecutionDeadlineDuringFallback => {
                f.write_str("gripper deadline cannot supersede fallback")
            }
            Self::ExecutionDeadlineOutsidePermit => {
                f.write_str("gripper deadline outside permit recovery interval")
            }
            Self::Receipt(error) => write!(f, "gripper receipt failed: {error}"),
            Self::TerminalReceipt(error) => write!(f, "gripper terminal receipt failed: {error}"),
            Self::Recording(error) => write!(f, "gripper event recording failed: {error}"),
            Self::EventIdExhausted => f.write_str("gripper event identity exhausted"),
            Self::WatchdogNotConfigured => f.write_str("gripper watchdog is not configured"),
            Self::Watchdog(error) => write!(f, "gripper watchdog check failed: {error}"),
            Self::ResourceLeaseNotConfigured => {
                f.write_str("gripper resource lease is not configured")
            }
            Self::ResourceLease(error) => {
                write!(f, "gripper resource lease check failed: {error}")
            }
        }
    }
}

impl Error for GripperExecutionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Timing(error) => Some(error),
            Self::PermitCreation(error) => Some(error),
            Self::PermitEvidenceInvariant(error) => Some(error),
            Self::PermitUse(error) => Some(error),
            Self::PermitDispatch(error) => Some(error),
            Self::Acknowledgement(error) => Some(error),
            Self::ObservationTime(error) => Some(error),
            Self::Receipt(error) => Some(error),
            Self::TerminalReceipt(error) => Some(error),
            Self::Recording(error) => Some(error),
            Self::InvalidPhase { .. }
            | Self::AuthorityContextMismatch { .. }
            | Self::AuthorityGrantInvariant
            | Self::ObservationCompletionPending
            | Self::NoObservationCompletionPending
            | Self::ExecutionDeadlineOutsidePermit
            | Self::ExecutionDeadlineDuringFallback
            | Self::EventIdExhausted
            | Self::WatchdogNotConfigured
            | Self::ResourceLeaseNotConfigured => None,
            Self::Watchdog(error) => Some(error),
            Self::ResourceLease(error) => Some(error),
        }
    }
}

/// Request context field used by authority mismatch diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperExecutionField {
    /// Requesting principal identity.
    Principal,
    /// Requested capability identity.
    Capability,
    /// Target device identity.
    Device,
}

/// Causal relation checked by gripper timing constructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperTimeRelation {
    /// Authority evaluation follows the request.
    AuthorityAfterRequest,
    /// Intent safety follows accepted authority.
    IntentAfterAuthority,
    /// Permit issuance follows intent safety.
    PermitAfterIntent,
    /// Command safety follows policy output.
    CommandAfterPolicy,
    /// Permit use follows command safety.
    PermitAfterCommand,
    /// Dispatch follows permit use.
    DispatchAfterPermit,
    /// Receipt follows verification.
    ReceiptAfterVerification,
    /// Observation follows acknowledgement.
    ObservationAfterAcknowledgement,
    /// Acquisition or event recording follows the latest local boundary.
    EventAfterLocalBoundary,
    /// Observation completion follows its retained acquisition start.
    ObservationAfterStart,
    /// Timeout detection follows the execution deadline.
    DetectionAfterExecutionDeadline,
    /// Recovery starts after timeout detection.
    FallbackAfterExecutionDeadline,
    /// Verification follows observation.
    VerificationAfterObservation,
    /// Fallback command safety follows the fallback start marker.
    FallbackCommandAfterStart,
    /// Fallback start follows the authoritative cancellation request.
    FallbackStartAfterCancellation,
    /// Fallback start follows watchdog expiry detection.
    FallbackStartAfterWatchdog,
    /// Fallback start follows resource lease expiry detection.
    FallbackStartAfterResourceLoss,
}

/// Failure to establish a gripper timing relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GripperTimingError {
    relation: GripperTimeRelation,
    error: TimeError,
}

impl GripperTimingError {
    /// Returns the failed causal relation.
    #[must_use]
    pub const fn relation(self) -> GripperTimeRelation {
        self.relation
    }
}

impl fmt::Display for GripperTimingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot prove {:?}: {}", self.relation, self.error)
    }
}
impl Error for GripperTimingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}

/// Runtime-owned, allocation-bounded gripper execution state machine.
#[derive(Debug)]
pub struct GripperExecutionOrchestrator {
    active: Option<ActiveGripperExecution>,
    completed_receipt: Option<GripperExecutionReceipt>,
    next_event_id: u128,
    latest_recorded_at: Option<Timestamp>,
    pending: Option<PendingGripperExecution>,
    phase: GripperExecutionPhase,
    policy_id: PolicyId,
    recorder: BoundedEventRecorder,
    safety: GripperSafetyRuntime,
    terminal_receipt: Option<ExecutionTerminalReceipt>,
    verifier: GripperVerifier,
}

impl GripperExecutionOrchestrator {
    /// Creates a fixed-capacity gripper execution recorder and state machine.
    #[must_use]
    pub fn new(
        episode_id: EpisodeId,
        event_capacity: EventBufferCapacity,
        first_event_id: EventId,
        policy_id: PolicyId,
        safety: GripperSafetyRuntime,
        verifier: GripperVerifier,
    ) -> Self {
        Self {
            active: None,
            completed_receipt: None,
            next_event_id: first_event_id.as_u128(),
            latest_recorded_at: None,
            pending: None,
            phase: GripperExecutionPhase::Ready,
            policy_id,
            recorder: BoundedEventRecorder::new(episode_id, event_capacity),
            safety,
            terminal_receipt: None,
            verifier,
        }
    }

    /// Returns the current execution phase.
    #[must_use]
    pub const fn phase(&self) -> GripperExecutionPhase {
        self.phase
    }
    /// Returns retained events in episode order.
    #[must_use]
    pub fn events(&self) -> RecordedEvents<'_> {
        self.recorder.events()
    }
    /// Returns explicit bounded-history loss evidence.
    #[must_use]
    pub fn event_loss(&self) -> Option<EventLoss> {
        self.recorder.loss()
    }
    /// Returns the completed receipt, when verification finished.
    #[must_use]
    pub const fn completed_receipt(&self) -> Option<&GripperExecutionReceipt> {
        self.completed_receipt.as_ref()
    }
    /// Returns the terminal failure/interruption receipt, when present.
    #[must_use]
    pub const fn terminal_receipt(&self) -> Option<ExecutionTerminalReceipt> {
        self.terminal_receipt
    }

    /// Admits authority, intent safety, and an optional resource-bound permit.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when phase, authority, timing,
    /// permit, or bounded event-recording contracts fail.
    #[allow(clippy::too_many_lines)]
    pub fn begin(
        &mut self,
        request: GripperExecutionRequest,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<GripperObservation>,
        config: GripperAdmissionConfig,
    ) -> Result<GripperStepOutcome<()>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::Ready)?;
        let evaluation = authority_evaluation(authority);
        validate_authority_context(request, evaluation)?;
        self.record(
            request.execution_id(),
            request.requested_at(),
            ExecutionEventPayload::Requested {
                intent_id: request.intent_id(),
                principal_id: request.principal_id(),
                capability_id: request.capability_id(),
                device_id: request.device_id(),
                requested_at: request.requested_at(),
            },
        )?;
        check_time(
            evaluation.evaluated_at(),
            request.requested_at(),
            GripperTimeRelation::AuthorityAfterRequest,
        )
        .map_err(GripperExecutionError::Timing)?;
        match authority {
            AuthorityDecision::Reject { evaluation, reason } => {
                self.record(
                    request.execution_id(),
                    evaluation.evaluated_at(),
                    ExecutionEventPayload::AuthorityRejected { evaluation, reason },
                )?;
                return self
                    .fail(
                        request.execution_id(),
                        request.intent_id(),
                        ExecutionStage::Authority,
                        ExecutionFailureReason::AuthorityDenied,
                        evaluation.evaluated_at(),
                    )
                    .map(GripperStepOutcome::Terminated);
            }
            AuthorityDecision::Allow { evaluation } => {
                self.record(
                    request.execution_id(),
                    evaluation.evaluated_at(),
                    ExecutionEventPayload::AuthorityAllowed { evaluation },
                )?;
            }
        }
        check_time(
            config.intent_evaluated_at(),
            evaluation.evaluated_at(),
            GripperTimeRelation::IntentAfterAuthority,
        )
        .map_err(GripperExecutionError::Timing)?;
        check_time(
            config.permit_validity().issued_at(),
            config.intent_evaluated_at(),
            GripperTimeRelation::PermitAfterIntent,
        )
        .map_err(GripperExecutionError::Timing)?;
        let grant = authority
            .into_grant()
            .map_err(|_| GripperExecutionError::AuthorityGrantInvariant)?;
        let decision =
            self.safety
                .evaluate_intent(snapshot, config.intent_evaluated_at(), request.intent());
        self.record_intent_decision(request.execution_id(), &decision)?;
        let Some(intent) = decision.permitted_intent().copied() else {
            return self
                .fail(
                    request.execution_id(),
                    request.intent_id(),
                    ExecutionStage::IntentSafety,
                    ExecutionFailureReason::IntentRejected,
                    config.intent_evaluated_at(),
                )
                .map(GripperStepOutcome::Terminated);
        };
        let evidence = PermitStateEvidence::from_intent_decision(&decision)
            .map_err(GripperExecutionError::PermitEvidenceInvariant)?;
        let permit = match config.resource_lease() {
            Some(lease) => ExecutionPermit::issue_with_resource(
                request.execution_id(),
                request.intent_id(),
                grant,
                config.orphan_behavior(),
                config.permit_validity(),
                evidence,
                lease,
            ),
            None => ExecutionPermit::issue(
                request.execution_id(),
                request.intent_id(),
                grant,
                config.orphan_behavior(),
                config.permit_validity(),
                evidence,
            ),
        }
        .map_err(GripperExecutionError::PermitCreation)?;
        self.record(
            request.execution_id(),
            config.permit_validity().issued_at(),
            ExecutionEventPayload::PermitIssued {
                subject: permit.subject(),
                scope: permit.scope(),
                validity: permit.validity(),
                evidence: permit.evidence(),
                resource_lease: permit.resource_lease(),
            },
        )?;
        if let Some(lease) = config.session_lease() {
            self.record(
                request.execution_id(),
                config.permit_validity().issued_at(),
                ExecutionEventPayload::WatchdogArmed {
                    session_id: lease.session_id(),
                    heartbeat_at: lease.heartbeat_at(),
                    valid_until: lease.valid_until(),
                    armed_at: config.permit_validity().issued_at(),
                },
            )?;
        }
        self.active = Some(ActiveGripperExecution {
            approved_intent: intent,
            permit,
            session_lease: config.session_lease(),
        });
        self.phase = GripperExecutionPhase::Active;
        Ok(GripperStepOutcome::Advanced(()))
    }

    /// Admits a semantically bridged gripper Skill request.
    ///
    /// The bridge has already derived device scope and immutable execution
    /// identities. This method consumes that wrapper so callers cannot replace
    /// the proposal's intent or device before trusted admission.
    ///
    /// # Errors
    ///
    /// Returns the same typed errors as [`Self::begin`].
    pub fn begin_skill(
        &mut self,
        semantic_request: GripperSkillRequest,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<GripperObservation>,
        config: GripperAdmissionConfig,
    ) -> Result<GripperStepOutcome<()>, GripperExecutionError> {
        self.begin(
            semantic_request.into_execution_request(),
            authority,
            snapshot,
            config,
        )
    }

    /// Extends the owning session lease from the actuator-owning thread.
    ///
    /// The caller must already have received the heartbeat.  This method only
    /// validates and records the bounded lease transition; it performs no
    /// network, model, telemetry, or scheduler wait.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError::WatchdogNotConfigured`] when no
    /// session lease was admitted, or a typed phase, lease, or recording
    /// error when the heartbeat cannot be accepted.
    pub fn heartbeat(
        &mut self,
        session_id: kinetra_core::SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), GripperExecutionError> {
        self.heartbeat_observed(session_id, received_at, valid_until, received_at)
    }

    /// Applies a source-clock heartbeat at an execution-clock instant.
    ///
    /// Source lease timestamps remain in their original clock domain.  Only
    /// `applied_at` is used for ordering the retained execution event.
    ///
    /// # Errors
    ///
    /// Returns a typed phase, lease, or recording error when the heartbeat is
    /// stale, belongs to another session, or cannot be retained.
    pub fn heartbeat_observed(
        &mut self,
        session_id: kinetra_core::SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
        applied_at: Timestamp,
    ) -> Result<(), GripperExecutionError> {
        if !matches!(
            self.phase,
            GripperExecutionPhase::Active
                | GripperExecutionPhase::AwaitingObservation
                | GripperExecutionPhase::AwaitingVerification
        ) {
            return Err(GripperExecutionError::InvalidPhase {
                expected: GripperExecutionPhase::Active,
                actual: self.phase,
            });
        }
        let active = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        let lease = active
            .session_lease
            .ok_or(GripperExecutionError::WatchdogNotConfigured)?;
        let renewed = lease
            .renewed(session_id, received_at, valid_until)
            .map_err(GripperExecutionError::Watchdog)?;
        let execution_id = active.permit.subject().execution_id();
        self.record(
            execution_id,
            applied_at,
            ExecutionEventPayload::WatchdogHeartbeat {
                session_id,
                valid_until,
                received_at,
                applied_at,
            },
        )?;
        self.active
            .as_mut()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .session_lease = Some(renewed);
        Ok(())
    }

    /// Produces policy output, runs command safety, consumes a permit, and dispatches.
    ///
    /// After recording permit use, samples the adapter clock and rechecks
    /// exclusive expiry before calling the device. Invalid samples terminate
    /// without physical dispatch; supplied dispatch timing is only a lower bound.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when phase, timing, permit, device
    /// acknowledgement, or event-recording contracts fail.
    pub fn dispatch<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        timing: GripperDispatchTiming,
        device: &mut D,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        self.dispatch_timed(action_id, snapshot, timing, device, &mut None)
    }

    /// Dispatches using actual entry times for policy, safety and permit use.
    ///
    /// The bounded nonblocking clock is sampled after preceding evidence is
    /// recorded. Every stage rechecks an optional session lease; expiry enters
    /// the same controlled-stop path with separately sampled safety and permit
    /// times. The device still supplies its final dispatch-boundary timestamp.
    /// Samples describe stage entry, not computation completion. Mixed session
    /// and execution clock domains are rejected before policy evaluation.
    ///
    /// # Errors
    /// Returns phase, timing, session or recording errors. Incoherent stage
    /// samples produce terminal failure at the last retained event time.
    pub fn dispatch_observed<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        not_before: Timestamp,
        device: &mut D,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::Active)?;
        self.validate_local_boundary(not_before)?;
        if let Some(lease) = self.active.as_ref().and_then(|active| active.session_lease) {
            lease
                .is_expired_at(not_before)
                .map_err(GripperExecutionError::Watchdog)?;
        }
        let timing = GripperDispatchTiming::new(not_before, not_before, not_before, not_before)
            .map_err(GripperExecutionError::Timing)?;
        self.dispatch_timed(action_id, snapshot, timing, device, &mut Some(&mut now))
    }

    #[allow(clippy::too_many_lines)]
    fn dispatch_timed<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        mut timing: GripperDispatchTiming,
        device: &mut D,
        clock: &mut Option<&mut dyn FnMut() -> Timestamp>,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::Active)?;
        let (intent, subject) = {
            let active = self
                .active
                .as_ref()
                .ok_or(GripperExecutionError::EventIdExhausted)?;
            (active.approved_intent, active.permit.subject())
        };
        if clock.is_some() {
            let at = match self.sample_gripper_stage(
                timing.policy_produced_at(),
                ExecutionStage::Policy,
                false,
                clock,
            )? {
                GripperStepOutcome::Advanced(at) => at,
                GripperStepOutcome::Terminated(receipt) => {
                    return Ok(GripperStepOutcome::Terminated(receipt));
                }
            };
            timing.policy_produced_at = at;
            timing.command_evaluated_at = at;
            timing.permit_used_at = at;
            timing.dispatched_at = at;
            if let Some(outcome) =
                self.guard_observed_session(action_id, snapshot, at, device, clock)?
            {
                return Ok(outcome);
            }
        }
        let action = self.safety.policy_action(intent, *snapshot.state());
        self.record(
            subject.execution_id(),
            timing.policy_produced_at(),
            ExecutionEventPayload::PolicyProduced {
                action_id,
                policy_id: self.policy_id,
                produced_at: timing.policy_produced_at(),
                state_source: snapshot.source(),
                state_version: snapshot.version(),
            },
        )?;
        if clock.is_some() {
            let at = match self.sample_gripper_stage(
                timing.command_evaluated_at(),
                ExecutionStage::CommandSafety,
                false,
                clock,
            )? {
                GripperStepOutcome::Advanced(at) => at,
                GripperStepOutcome::Terminated(receipt) => {
                    return Ok(GripperStepOutcome::Terminated(receipt));
                }
            };
            timing.command_evaluated_at = at;
            timing.permit_used_at = at;
            timing.dispatched_at = at;
            if let Some(outcome) =
                self.guard_observed_session(action_id, snapshot, at, device, clock)?
            {
                return Ok(outcome);
            }
        }
        let decision =
            self.safety
                .evaluate_command(snapshot, timing.command_evaluated_at(), action);
        self.record_command_decision(subject.execution_id(), action_id, &decision)?;
        let approved = match decision.into_approved(action_id) {
            Ok(approved) => approved,
            Err(CommandBlocked::Rejected(_)) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::CommandSafety,
                        ExecutionFailureReason::CommandRejected,
                        timing.command_evaluated_at(),
                    )
                    .map(GripperStepOutcome::Terminated);
            }
            Err(CommandBlocked::Interrupted(finding)) => {
                let fallback_timing = GripperFallbackTiming::new(
                    timing.command_evaluated_at(),
                    timing.command_evaluated_at(),
                    timing.permit_used_at(),
                    timing.dispatched_at(),
                )
                .map_err(GripperExecutionError::Timing)?;
                return self.execute_fallback_timed(
                    action_id,
                    FallbackTrigger::CommandSafety,
                    ExecutionTermination::Interrupted {
                        finding,
                        orphan_behavior: self
                            .active
                            .as_ref()
                            .map_or(OrphanBehavior::ControlledStop, |active| {
                                active.permit.scope().orphan_behavior()
                            }),
                        occurred_at: timing.command_evaluated_at(),
                    },
                    snapshot,
                    fallback_timing,
                    device,
                    clock,
                );
            }
        };
        if clock.is_some() {
            let at = match self.sample_gripper_stage(
                timing.permit_used_at(),
                ExecutionStage::Permit,
                false,
                clock,
            )? {
                GripperStepOutcome::Advanced(at) => at,
                GripperStepOutcome::Terminated(receipt) => {
                    return Ok(GripperStepOutcome::Terminated(receipt));
                }
            };
            timing.permit_used_at = at;
            timing.dispatched_at = at;
            if let Some(outcome) =
                self.guard_observed_session(action_id, snapshot, at, device, clock)?
            {
                return Ok(outcome);
            }
        }
        if !matches!(approved.action(), GripperAction::Stop)
            && self
                .active
                .as_ref()
                .is_some_and(|active| active.permit.remaining_uses() <= 1)
        {
            let fallback_timing = GripperFallbackTiming::new(
                timing.permit_used_at(),
                timing.permit_used_at(),
                timing.permit_used_at(),
                timing.dispatched_at(),
            )
            .map_err(GripperExecutionError::Timing)?;
            return self.execute_fallback_timed(
                action_id,
                FallbackTrigger::PermitReserve,
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Permit,
                    reason: ExecutionFailureReason::PermitInvalid,
                    occurred_at: timing.permit_used_at(),
                },
                snapshot,
                fallback_timing,
                device,
                clock,
            );
        }
        let approved_action = *approved.action();
        let Ok(permitted) = self
            .active
            .as_mut()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .authorize(approved, timing.permit_used_at())
        else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::PermitInvalid,
                    timing.permit_used_at(),
                )
                .map(GripperStepOutcome::Terminated);
        };
        let evidence = permitted.evidence();
        let remaining_uses = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .remaining_uses();
        self.record(
            subject.execution_id(),
            timing.permit_used_at(),
            ExecutionEventPayload::PermitUsed {
                evidence,
                remaining_uses,
            },
        )?;
        let dispatched_at = match self.sample_dispatch_timestamp(
            device,
            timing.dispatched_at(),
            timing.permit_used_at(),
            subject,
            ExecutionFailureReason::DeviceFailed,
        )? {
            GripperStepOutcome::Advanced(at) => at,
            GripperStepOutcome::Terminated(receipt) => {
                return Ok(GripperStepOutcome::Terminated(receipt));
            }
        };
        let Ok(dispatchable) = permitted.authorize_dispatch(dispatched_at) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::PermitInvalid,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        };
        let Ok(acknowledgement) = device.dispatch(dispatchable) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Dispatch,
                    ExecutionFailureReason::DeviceFailed,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        };
        self.record(
            subject.execution_id(),
            dispatched_at,
            ExecutionEventPayload::Dispatched {
                action_id,
                device_id: evidence.scope().device_id(),
                dispatched_at,
            },
        )?;
        if !acknowledgement_matches(&evidence, acknowledgement, dispatched_at) {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Acknowledgement,
                    ExecutionFailureReason::AcknowledgementMissing,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        }
        self.record(
            subject.execution_id(),
            acknowledgement.acknowledged_at(),
            ExecutionEventPayload::Acknowledged { acknowledgement },
        )?;
        self.pending = Some(PendingGripperExecution {
            acknowledgement,
            action: approved_action,
            action_evidence: evidence,
            observation: None,
            observation_attempt: None,
            termination: None,
        });
        self.phase = GripperExecutionPhase::AwaitingObservation;
        Ok(GripperStepOutcome::Advanced(acknowledgement))
    }

    /// Dispatches the permit-bound controlled-stop fallback.
    ///
    /// The fallback is synchronous only with the local device owner. It never
    /// waits for AI, network, telemetry, or another service, and it retains a
    /// physical observation before producing the terminal receipt.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when the active permit, timing,
    /// command-safety, acknowledgement, or bounded evidence contract fails.
    pub fn execute_fallback<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        trigger: FallbackTrigger,
        termination: ExecutionTermination,
        snapshot: &StateSnapshot<GripperObservation>,
        timing: GripperFallbackTiming,
        device: &mut D,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        self.execute_fallback_timed(
            action_id,
            trigger,
            termination,
            snapshot,
            timing,
            device,
            &mut None,
        )
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn execute_fallback_timed<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        trigger: FallbackTrigger,
        termination: ExecutionTermination,
        snapshot: &StateSnapshot<GripperObservation>,
        mut timing: GripperFallbackTiming,
        device: &mut D,
        clock: &mut Option<&mut dyn FnMut() -> Timestamp>,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        if !matches!(
            self.phase,
            GripperExecutionPhase::Active
                | GripperExecutionPhase::AwaitingObservation
                | GripperExecutionPhase::AwaitingVerification
        ) {
            return Err(GripperExecutionError::InvalidPhase {
                expected: GripperExecutionPhase::Active,
                actual: self.phase,
            });
        }
        // Any in-flight primary action is no longer authoritative once a
        // stronger fallback is selected. The actuator owner receives the new
        // stop command and the old evidence remains in the episode stream.
        self.validate_local_boundary(timing.started_at())?;
        self.pending = None;
        let (subject, orphan_behavior) = {
            let active = self
                .active
                .as_ref()
                .ok_or(GripperExecutionError::EventIdExhausted)?;
            (
                active.permit.subject(),
                active.permit.scope().orphan_behavior(),
            )
        };
        self.record(
            subject.execution_id(),
            timing.started_at(),
            ExecutionEventPayload::FallbackStarted {
                action_id,
                trigger,
                orphan_behavior,
                started_at: timing.started_at(),
            },
        )?;
        if orphan_behavior != OrphanBehavior::ControlledStop {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Dispatch,
                    ExecutionFailureReason::FallbackUnavailable,
                    timing.started_at(),
                )
                .map(GripperStepOutcome::Terminated);
        }
        if clock.is_some() {
            let at = match self.sample_gripper_stage(
                timing.command_evaluated_at(),
                ExecutionStage::CommandSafety,
                true,
                clock,
            )? {
                GripperStepOutcome::Advanced(at) => at,
                GripperStepOutcome::Terminated(receipt) => {
                    return Ok(GripperStepOutcome::Terminated(receipt));
                }
            };
            timing.command_evaluated_at = at;
            timing.permit_used_at = at;
            timing.dispatched_at = at;
        }
        let decision = self.safety.evaluate_command(
            snapshot,
            timing.command_evaluated_at(),
            GripperAction::Stop,
        );
        self.record_command_decision(subject.execution_id(), action_id, &decision)?;
        let approved = match decision.into_approved(action_id) {
            Ok(approved) => approved,
            Err(CommandBlocked::Rejected(_) | CommandBlocked::Interrupted(_)) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::CommandSafety,
                        ExecutionFailureReason::FallbackUnavailable,
                        timing.command_evaluated_at(),
                    )
                    .map(GripperStepOutcome::Terminated);
            }
        };
        if clock.is_some() {
            let at = match self.sample_gripper_stage(
                timing.permit_used_at(),
                ExecutionStage::Permit,
                true,
                clock,
            )? {
                GripperStepOutcome::Advanced(at) => at,
                GripperStepOutcome::Terminated(receipt) => {
                    return Ok(GripperStepOutcome::Terminated(receipt));
                }
            };
            timing.permit_used_at = at;
            timing.dispatched_at = at;
        }
        let Ok(permitted) = self
            .active
            .as_mut()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .authorize(approved, timing.permit_used_at())
        else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::FallbackUnavailable,
                    timing.permit_used_at(),
                )
                .map(GripperStepOutcome::Terminated);
        };
        let evidence = permitted.evidence();
        let remaining_uses = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .remaining_uses();
        self.record(
            subject.execution_id(),
            timing.permit_used_at(),
            ExecutionEventPayload::PermitUsed {
                evidence,
                remaining_uses,
            },
        )?;
        let dispatched_at = match self.sample_dispatch_timestamp(
            device,
            timing.dispatched_at(),
            timing.permit_used_at(),
            subject,
            ExecutionFailureReason::FallbackUnavailable,
        )? {
            GripperStepOutcome::Advanced(at) => at,
            GripperStepOutcome::Terminated(receipt) => {
                return Ok(GripperStepOutcome::Terminated(receipt));
            }
        };
        let Ok(dispatchable) = permitted.authorize_dispatch(dispatched_at) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        };
        let Ok(acknowledgement) = device.dispatch(dispatchable) else {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Dispatch,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        };
        self.record(
            subject.execution_id(),
            dispatched_at,
            ExecutionEventPayload::Dispatched {
                action_id,
                device_id: evidence.scope().device_id(),
                dispatched_at,
            },
        )?;
        if !acknowledgement_matches(&evidence, acknowledgement, dispatched_at) {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Acknowledgement,
                    ExecutionFailureReason::FallbackUnavailable,
                    dispatched_at,
                )
                .map(GripperStepOutcome::Terminated);
        }
        self.record(
            subject.execution_id(),
            acknowledgement.acknowledged_at(),
            ExecutionEventPayload::Acknowledged { acknowledgement },
        )?;
        self.pending = Some(PendingGripperExecution {
            acknowledgement,
            action: GripperAction::Stop,
            action_evidence: evidence,
            observation: None,
            observation_attempt: None,
            termination: Some(termination),
        });
        self.phase = GripperExecutionPhase::AwaitingObservation;
        Ok(GripperStepOutcome::Advanced(acknowledgement))
    }

    /// Cancels an active gripper execution through the verified stop path.
    ///
    /// Cancellation is not treated as proof that the device is stationary. A
    /// local controlled stop is therefore dispatched and must be observed and
    /// verified before the cancellation receipt is retained.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when the execution is not active,
    /// cancellation timing is incoherent, or fallback evidence cannot be
    /// retained.
    pub fn cancel<D: GripperDevice>(
        &mut self,
        request: GripperCancellationRequest,
        snapshot: &StateSnapshot<GripperObservation>,
        device: &mut D,
    ) -> Result<GripperStepOutcome<GripperCancellationStatus>, GripperExecutionError> {
        if !matches!(
            self.phase,
            GripperExecutionPhase::Active
                | GripperExecutionPhase::AwaitingObservation
                | GripperExecutionPhase::AwaitingVerification
        ) {
            return Err(GripperExecutionError::InvalidPhase {
                expected: GripperExecutionPhase::Active,
                actual: self.phase,
            });
        }
        check_time(
            request.fallback_timing().started_at(),
            request.occurred_at(),
            GripperTimeRelation::FallbackStartAfterCancellation,
        )
        .map_err(GripperExecutionError::Timing)?;
        let subject = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .subject();
        self.record(
            subject.execution_id(),
            request.occurred_at(),
            ExecutionEventPayload::CancellationRequested {
                reason: request.reason(),
                disposition: CancellationDisposition::ControlledStop,
                requested_at: request.occurred_at(),
            },
        )?;
        let termination = ExecutionTermination::Cancelled {
            reason: request.reason(),
            occurred_at: request.occurred_at(),
        };
        let outcome = self.execute_fallback(
            request.fallback_action_id(),
            FallbackTrigger::Cancellation,
            termination,
            snapshot,
            request.fallback_timing(),
            device,
        )?;
        Ok(match outcome {
            GripperStepOutcome::Advanced(acknowledgement) => GripperStepOutcome::Advanced(
                GripperCancellationStatus::FallbackDispatched(acknowledgement),
            ),
            GripperStepOutcome::Terminated(receipt) => GripperStepOutcome::Terminated(receipt),
        })
    }

    /// Checks the owning session lease and stops an expired execution.
    ///
    /// This method is intentionally synchronous and local to the actuator
    /// owner. A missing heartbeat never waits for a remote session; it records
    /// the expiry and enters the same verified fallback used by command safety.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError::WatchdogNotConfigured`] when admission
    /// did not bind a lease, or a typed timing/recording/fallback error.
    pub fn watchdog_tick<D: GripperDevice>(
        &mut self,
        detected_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        timing: GripperFallbackTiming,
        device: &mut D,
    ) -> Result<GripperStepOutcome<GripperWatchdogStatus>, GripperExecutionError> {
        if !matches!(
            self.phase,
            GripperExecutionPhase::Active
                | GripperExecutionPhase::AwaitingObservation
                | GripperExecutionPhase::AwaitingVerification
        ) {
            return Err(GripperExecutionError::InvalidPhase {
                expected: GripperExecutionPhase::Active,
                actual: self.phase,
            });
        }
        let lease = self
            .active
            .as_ref()
            .and_then(|active| active.session_lease)
            .ok_or(GripperExecutionError::WatchdogNotConfigured)?;
        let expired = lease
            .is_expired_at(detected_at)
            .map_err(GripperExecutionError::Watchdog)?;
        if !expired {
            return Ok(GripperStepOutcome::Advanced(
                GripperWatchdogStatus::Healthy {
                    valid_until: lease.valid_until(),
                },
            ));
        }
        check_time(
            timing.started_at(),
            detected_at,
            GripperTimeRelation::FallbackStartAfterWatchdog,
        )
        .map_err(GripperExecutionError::Timing)?;
        let subject = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .subject();
        self.record(
            subject.execution_id(),
            timing.started_at(),
            ExecutionEventPayload::WatchdogExpired {
                session_id: lease.session_id(),
                valid_until: lease.valid_until(),
                detected_at,
                handled_at: timing.started_at(),
            },
        )?;
        let outcome = self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::WatchdogExpired,
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                occurred_at: timing.started_at(),
            },
            snapshot,
            timing,
            device,
        )?;
        Ok(match outcome {
            GripperStepOutcome::Advanced(acknowledgement) => GripperStepOutcome::Advanced(
                GripperWatchdogStatus::FallbackDispatched(acknowledgement),
            ),
            GripperStepOutcome::Terminated(receipt) => GripperStepOutcome::Terminated(receipt),
        })
    }

    /// Checks the permit-bound resource lease and stops an expired execution.
    ///
    /// Resource expiry is handled entirely by the actuator owner.  The check
    /// never waits for a registry, scheduler, network, or model; it consumes
    /// only the immutable lease carried by the execution permit and enters the
    /// same bounded fallback path used by other safety triggers.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError::ResourceLeaseNotConfigured`] when
    /// admission did not bind a resource lease, or a typed timing, recording,
    /// or fallback error.
    pub fn resource_lease_tick<D: GripperDevice>(
        &mut self,
        detected_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        timing: GripperFallbackTiming,
        device: &mut D,
    ) -> Result<GripperStepOutcome<GripperResourceStatus>, GripperExecutionError> {
        if !matches!(
            self.phase,
            GripperExecutionPhase::Active
                | GripperExecutionPhase::AwaitingObservation
                | GripperExecutionPhase::AwaitingVerification
        ) {
            return Err(GripperExecutionError::InvalidPhase {
                expected: GripperExecutionPhase::Active,
                actual: self.phase,
            });
        }
        let lease = self
            .active
            .as_ref()
            .and_then(|active| active.permit.resource_lease())
            .ok_or(GripperExecutionError::ResourceLeaseNotConfigured)?;
        let live = lease
            .is_live_at(detected_at)
            .map_err(GripperExecutionError::ResourceLease)?;
        if live {
            return Ok(GripperStepOutcome::Advanced(
                GripperResourceStatus::Healthy {
                    valid_until: lease.valid_until(),
                },
            ));
        }
        check_time(
            timing.started_at(),
            detected_at,
            GripperTimeRelation::FallbackStartAfterResourceLoss,
        )
        .map_err(GripperExecutionError::Timing)?;
        let subject = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .subject();
        self.record(
            subject.execution_id(),
            timing.started_at(),
            ExecutionEventPayload::ResourceLeaseExpired {
                resource_id: lease.resource_id(),
                generation: lease.generation(),
                valid_until: lease.valid_until(),
                detected_at,
                handled_at: timing.started_at(),
            },
        )?;
        let outcome = self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::ResourceLeaseExpired,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::FallbackUnavailable,
                occurred_at: timing.started_at(),
            },
            snapshot,
            timing,
            device,
        )?;
        Ok(match outcome {
            GripperStepOutcome::Advanced(acknowledgement) => GripperStepOutcome::Advanced(
                GripperResourceStatus::FallbackDispatched(acknowledgement),
            ),
            GripperStepOutcome::Terminated(receipt) => GripperStepOutcome::Terminated(receipt),
        })
    }

    /// Acquires device-owned state after acknowledgement.
    ///
    /// The source observation must share the acknowledgement clock and fall
    /// between acknowledgement and `recorded_at`, inclusive. Invalid source
    /// evidence terminates at the observation stage without recording an
    /// observation or changing its timestamp. This fixed-time API requires
    /// the caller to supply a recording boundary covering acquisition.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when phase, timing, identity, device
    /// observation, or event-recording contracts fail.
    pub fn observe<D: GripperDevice>(
        &mut self,
        device: &D,
        recorded_at: Timestamp,
    ) -> Result<GripperStepOutcome<GripperObservation>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::AwaitingObservation)?;
        let pending = self
            .pending
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        check_time(
            recorded_at,
            pending.acknowledgement.acknowledged_at(),
            GripperTimeRelation::ObservationAfterAcknowledgement,
        )
        .map_err(GripperExecutionError::Timing)?;
        if pending.observation_attempt.is_some() {
            return Err(GripperExecutionError::ObservationCompletionPending);
        }
        self.validate_local_boundary(recorded_at)?;
        self.record_observation(device.observe().map_err(|_| ()), recorded_at)
    }

    /// Acquires once using a bounded nonblocking clock before and after the read.
    ///
    /// The HAL read must be bounded. Source time is preserved. An incoherent
    /// completion clock retains the exact success or failure without another read;
    /// call [`Self::finish_observation_observed`] to finalize it. A replacement
    /// fallback supersedes the attempt with its new dispatch.
    ///
    /// # Errors
    /// Rejects an illegal phase, pending attempt, incoherent time or recording
    /// failure. A device read failure produces an observation-stage terminal.
    pub fn observe_observed<D: GripperDevice>(
        &mut self,
        device: &D,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<GripperStepOutcome<GripperObservation>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::AwaitingObservation)?;
        let mut pending = self
            .pending
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        if pending.observation_attempt.is_some() {
            return Err(GripperExecutionError::ObservationCompletionPending);
        }
        let started_at = now();
        self.validate_local_boundary(started_at)?;
        check_time(
            started_at,
            pending.acknowledgement.acknowledged_at(),
            GripperTimeRelation::ObservationAfterAcknowledgement,
        )
        .map_err(GripperExecutionError::Timing)?;
        pending.observation_attempt = Some(GripperObservationAttempt {
            started_at,
            result: device.observe().map_err(|_| ()),
        });
        self.pending = Some(pending);
        self.finish_observation_observed(now)
    }

    /// Returns the retained acquisition start, which is not proof of device safety.
    #[must_use]
    pub fn pending_observation_started_at(&self) -> Option<Timestamp> {
        self.pending?
            .observation_attempt
            .map(|attempt| attempt.started_at)
    }

    /// Records the retained read at an actual completion time without calling a device.
    ///
    /// Clock rejection preserves both the source timestamp and the original read
    /// result. A later recovery never upgrades a failed read into a success.
    ///
    /// # Errors
    /// Rejects illegal phase, absent attempt, incoherent time or recording failure.
    pub fn finish_observation_observed(
        &mut self,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<GripperStepOutcome<GripperObservation>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::AwaitingObservation)?;
        let attempt = self
            .pending
            .and_then(|pending| pending.observation_attempt)
            .ok_or(GripperExecutionError::NoObservationCompletionPending)?;
        let recorded_at = now();
        check_time(
            recorded_at,
            attempt.started_at,
            GripperTimeRelation::ObservationAfterStart,
        )
        .map_err(GripperExecutionError::Timing)?;
        self.validate_local_boundary(recorded_at)?;
        self.record_observation(attempt.result, recorded_at)
    }

    fn validate_local_boundary(&self, at: Timestamp) -> Result<(), GripperExecutionError> {
        for boundary in [
            self.latest_recorded_at,
            self.pending_observation_started_at(),
        ]
        .into_iter()
        .flatten()
        {
            check_time(at, boundary, GripperTimeRelation::EventAfterLocalBoundary)
                .map_err(GripperExecutionError::Timing)?;
        }
        Ok(())
    }

    fn record_observation(
        &mut self,
        result: Result<GripperObservation, ()>,
        recorded_at: Timestamp,
    ) -> Result<GripperStepOutcome<GripperObservation>, GripperExecutionError> {
        let pending = self
            .pending
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        let Ok(observation) = result else {
            return self
                .fail(
                    pending.action_evidence.subject().execution_id(),
                    pending.action_evidence.subject().intent_id(),
                    ExecutionStage::Observation,
                    ExecutionFailureReason::ObservationInvalid,
                    recorded_at,
                )
                .map(GripperStepOutcome::Terminated);
        };
        if observation.device_id() != pending.acknowledgement.device_id()
            || observation
                .observed_at()
                .checked_duration_since(pending.acknowledgement.acknowledged_at())
                .is_err()
            || recorded_at
                .checked_duration_since(observation.observed_at())
                .is_err()
        {
            return self
                .fail(
                    pending.action_evidence.subject().execution_id(),
                    pending.action_evidence.subject().intent_id(),
                    ExecutionStage::Observation,
                    ExecutionFailureReason::ObservationInvalid,
                    recorded_at,
                )
                .map(GripperStepOutcome::Terminated);
        }
        self.record(
            pending.action_evidence.subject().execution_id(),
            recorded_at,
            ExecutionEventPayload::GripperObserved { observation },
        )?;
        self.pending = Some(PendingGripperExecution {
            observation: Some(observation),
            observation_attempt: None,
            ..pending
        });
        self.phase = GripperExecutionPhase::AwaitingVerification;
        Ok(GripperStepOutcome::Advanced(observation))
    }

    /// Stops an observed primary action after its execution deadline expires.
    ///
    /// The deadline must lie within the permit with a nonempty recovery window.
    /// This method accepts only an observed primary action, preserving the
    /// measured state before recording timeout and replacing it with a stop.
    /// The stop still requires observation and verification before a failed
    /// deadline receipt is retained. An existing fallback cannot be superseded.
    ///
    /// # Errors
    /// Rejects phase, deadline, clock, fallback or recording contract violations.
    #[allow(clippy::too_many_arguments)]
    pub fn expire_observed_execution<D: GripperDevice>(
        &mut self,
        deadline_at: Timestamp,
        detected_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        timing: GripperFallbackTiming,
        device: &mut D,
    ) -> Result<GripperStepOutcome<DeviceDispatchAck>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::AwaitingVerification)?;
        let pending = self
            .pending
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        if pending.termination.is_some() {
            return Err(GripperExecutionError::ExecutionDeadlineDuringFallback);
        }
        let active = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        let validity = active.permit.validity();
        if deadline_at
            .checked_duration_since(validity.issued_at())
            .is_err()
            || deadline_at.domain() != validity.expires_at().domain()
            || deadline_at.as_nanos() >= validity.expires_at().as_nanos()
        {
            return Err(GripperExecutionError::ExecutionDeadlineOutsidePermit);
        }
        check_time(
            detected_at,
            deadline_at,
            GripperTimeRelation::DetectionAfterExecutionDeadline,
        )
        .map_err(GripperExecutionError::Timing)?;
        check_time(
            timing.started_at(),
            detected_at,
            GripperTimeRelation::FallbackAfterExecutionDeadline,
        )
        .map_err(GripperExecutionError::Timing)?;
        self.validate_local_boundary(detected_at)?;
        let subject = active.permit.subject();
        self.record(
            subject.execution_id(),
            detected_at,
            ExecutionEventPayload::DeadlineExceeded {
                stage: ExecutionStage::Policy,
                deadline_at,
                detected_at,
            },
        )?;
        self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::DeadlineExceeded,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Policy,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: detected_at,
            },
            snapshot,
            timing,
            device,
        )
    }

    /// Verifies the observation and retains a complete receipt.
    ///
    /// # Errors
    ///
    /// Returns [`GripperExecutionError`] when phase, timing, verification,
    /// receipt, or event-recording contracts fail.
    pub fn verify(
        &mut self,
        timing: GripperVerificationTiming,
    ) -> Result<GripperStepOutcome<GripperExecutionReceipt>, GripperExecutionError> {
        self.require_phase(GripperExecutionPhase::AwaitingVerification)?;
        let pending = self
            .pending
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        let observation = pending
            .observation
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        check_time(
            timing.verified_at(),
            observation.observed_at(),
            GripperTimeRelation::VerificationAfterObservation,
        )
        .map_err(GripperExecutionError::Timing)?;
        let Ok(verification) = self.verifier.verify(
            pending.action,
            pending.acknowledgement,
            observation,
            timing.verified_at(),
        ) else {
            return self
                .fail(
                    pending.action_evidence.subject().execution_id(),
                    pending.action_evidence.subject().intent_id(),
                    ExecutionStage::Verification,
                    ExecutionFailureReason::VerificationInvalid,
                    timing.verified_at(),
                )
                .map(GripperStepOutcome::Terminated);
        };
        if let Some(termination) = pending.termination {
            self.record(
                pending.action_evidence.subject().execution_id(),
                timing.verified_at(),
                ExecutionEventPayload::FallbackVerified {
                    action_id: pending.action_evidence.action_id(),
                    conclusion: verification.conclusion(),
                    verified_at: timing.verified_at(),
                },
            )?;
            let receipt =
                if verification.conclusion() == kinetra_core::VerificationConclusion::Verified {
                    self.terminate_at(
                        pending.action_evidence.subject().execution_id(),
                        pending.action_evidence.subject().intent_id(),
                        termination,
                        timing.receipt_recorded_at(),
                    )?
                } else {
                    self.fail_at(
                        pending.action_evidence.subject().execution_id(),
                        pending.action_evidence.subject().intent_id(),
                        ExecutionStage::Verification,
                        ExecutionFailureReason::FallbackFailed,
                        timing.verified_at(),
                        timing.receipt_recorded_at(),
                    )?
                };
            return Ok(GripperStepOutcome::Terminated(receipt));
        }
        self.record(
            pending.action_evidence.subject().execution_id(),
            timing.verified_at(),
            ExecutionEventPayload::VerificationCompleted {
                conclusion: verification.conclusion(),
                verified_at: timing.verified_at(),
            },
        )?;
        let receipt = ExecutionReceipt::new(
            pending.action_evidence,
            pending.acknowledgement,
            observation,
            verification,
            timing.receipt_recorded_at(),
        )
        .map_err(GripperExecutionError::Receipt)?;
        self.pending = None;
        self.active = None;
        self.completed_receipt = Some(receipt.clone());
        self.phase = GripperExecutionPhase::Completed;
        Ok(GripperStepOutcome::Advanced(receipt))
    }

    fn require_phase(&self, expected: GripperExecutionPhase) -> Result<(), GripperExecutionError> {
        if self.phase == expected {
            Ok(())
        } else {
            Err(GripperExecutionError::InvalidPhase {
                expected,
                actual: self.phase,
            })
        }
    }

    fn sample_gripper_stage(
        &mut self,
        boundary: Timestamp,
        stage: ExecutionStage,
        fallback: bool,
        clock: &mut Option<&mut dyn FnMut() -> Timestamp>,
    ) -> Result<GripperStepOutcome<Timestamp>, GripperExecutionError> {
        let Some(now) = clock else {
            return Ok(GripperStepOutcome::Advanced(boundary));
        };
        let at = now();
        if at.checked_duration_since(boundary).is_ok() && self.validate_local_boundary(at).is_ok() {
            return Ok(GripperStepOutcome::Advanced(at));
        }
        let subject = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .subject();
        let reason = if fallback {
            ExecutionFailureReason::FallbackUnavailable
        } else {
            match stage {
                ExecutionStage::Policy => ExecutionFailureReason::PolicyFailed,
                ExecutionStage::CommandSafety => ExecutionFailureReason::CommandRejected,
                _ => ExecutionFailureReason::PermitInvalid,
            }
        };
        self.fail(
            subject.execution_id(),
            subject.intent_id(),
            stage,
            reason,
            self.latest_recorded_at.unwrap_or(boundary),
        )
        .map(GripperStepOutcome::Terminated)
    }

    fn guard_observed_session<D: GripperDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<GripperObservation>,
        at: Timestamp,
        device: &mut D,
        clock: &mut Option<&mut dyn FnMut() -> Timestamp>,
    ) -> Result<Option<GripperStepOutcome<DeviceDispatchAck>>, GripperExecutionError> {
        let Some(lease) = self.active.as_ref().and_then(|active| active.session_lease) else {
            return Ok(None);
        };
        if !lease
            .is_expired_at(at)
            .map_err(GripperExecutionError::Watchdog)?
        {
            return Ok(None);
        }
        let subject = self
            .active
            .as_ref()
            .ok_or(GripperExecutionError::EventIdExhausted)?
            .permit
            .subject();
        self.record(
            subject.execution_id(),
            at,
            ExecutionEventPayload::WatchdogExpired {
                session_id: lease.session_id(),
                valid_until: lease.valid_until(),
                detected_at: at,
                handled_at: at,
            },
        )?;
        let timing =
            GripperFallbackTiming::new(at, at, at, at).map_err(GripperExecutionError::Timing)?;
        self.execute_fallback_timed(
            action_id,
            FallbackTrigger::WatchdogExpired,
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                occurred_at: at,
            },
            snapshot,
            timing,
            device,
            clock,
        )
        .map(Some)
    }

    fn sample_dispatch_timestamp<D: GripperDevice>(
        &mut self,
        device: &D,
        not_before: Timestamp,
        permit_used_at: Timestamp,
        subject: PermitSubject,
        failure: ExecutionFailureReason,
    ) -> Result<GripperStepOutcome<Timestamp>, GripperExecutionError> {
        let sample = device.dispatch_timestamp(not_before).ok().filter(|at| {
            at.checked_duration_since(not_before).is_ok()
                && at.checked_duration_since(permit_used_at).is_ok()
        });
        if let Some(at) = sample {
            Ok(GripperStepOutcome::Advanced(at))
        } else {
            // Permit use is the last recorded boundary. A failed clock sample
            // provides no newer trustworthy time and must never reach the HAL.
            self.fail(
                subject.execution_id(),
                subject.intent_id(),
                ExecutionStage::Dispatch,
                failure,
                permit_used_at,
            )
            .map(GripperStepOutcome::Terminated)
        }
    }

    #[allow(clippy::large_types_passed_by_value)]
    fn record(
        &mut self,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
        payload: ExecutionEventPayload,
    ) -> Result<(), GripperExecutionError> {
        self.validate_local_boundary(recorded_at)?;
        let event_id = EventId::from_u128(self.next_event_id);
        self.recorder
            .record(event_id, execution_id, recorded_at, payload)
            .map_err(GripperExecutionError::Recording)?;
        self.latest_recorded_at = Some(recorded_at);
        self.next_event_id = self
            .next_event_id
            .checked_add(1)
            .ok_or(GripperExecutionError::EventIdExhausted)?;
        Ok(())
    }

    fn record_intent_decision(
        &mut self,
        execution_id: ExecutionId,
        decision: &kinetra_core::IntentSafetyDecision<GripperIntent>,
    ) -> Result<(), GripperExecutionError> {
        let (at, payload) = match decision {
            kinetra_core::IntentSafetyDecision::Allow { evaluation, .. } => (
                evaluation.evaluated_at(),
                ExecutionEventPayload::IntentAllowed {
                    evaluation: *evaluation,
                },
            ),
            kinetra_core::IntentSafetyDecision::Clamp { finding, .. } => (
                finding.evaluation().evaluated_at(),
                ExecutionEventPayload::IntentClamped { finding: *finding },
            ),
            kinetra_core::IntentSafetyDecision::Reject { finding } => (
                finding.evaluation().evaluated_at(),
                ExecutionEventPayload::IntentRejected { finding: *finding },
            ),
        };
        self.record(execution_id, at, payload)
    }

    fn record_command_decision(
        &mut self,
        execution_id: ExecutionId,
        action_id: ActionId,
        decision: &CommandSafetyDecision<GripperAction>,
    ) -> Result<(), GripperExecutionError> {
        let payload = match decision {
            CommandSafetyDecision::Allow { evaluation, .. } => {
                ExecutionEventPayload::CommandAllowed {
                    action_id,
                    evaluation: *evaluation,
                }
            }
            CommandSafetyDecision::Clamp { finding, .. } => ExecutionEventPayload::CommandClamped {
                action_id,
                finding: *finding,
            },
            CommandSafetyDecision::Reject { finding } => ExecutionEventPayload::CommandRejected {
                action_id,
                finding: *finding,
            },
            CommandSafetyDecision::Interrupt { finding } => {
                ExecutionEventPayload::CommandInterrupted {
                    action_id,
                    finding: *finding,
                    orphan_behavior: self
                        .active
                        .as_ref()
                        .map_or(OrphanBehavior::ControlledStop, |active| {
                            active.permit.scope().orphan_behavior()
                        }),
                }
            }
        };
        self.record(execution_id, decision.evaluation().evaluated_at(), payload)
    }

    fn fail(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        stage: ExecutionStage,
        reason: ExecutionFailureReason,
        occurred_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, GripperExecutionError> {
        let receipt = ExecutionTerminalReceipt::new(
            execution_id,
            intent_id,
            ExecutionTermination::Failed {
                stage,
                reason,
                occurred_at,
            },
            occurred_at,
        )
        .map_err(GripperExecutionError::TerminalReceipt)?;
        self.record(
            execution_id,
            occurred_at,
            ExecutionEventPayload::Terminal { receipt },
        )?;
        self.active = None;
        self.pending = None;
        self.terminal_receipt = Some(receipt);
        self.phase = GripperExecutionPhase::Terminal;
        Ok(receipt)
    }

    fn fail_at(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        stage: ExecutionStage,
        reason: ExecutionFailureReason,
        occurred_at: Timestamp,
        recorded_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, GripperExecutionError> {
        let receipt = ExecutionTerminalReceipt::new(
            execution_id,
            intent_id,
            ExecutionTermination::Failed {
                stage,
                reason,
                occurred_at,
            },
            recorded_at,
        )
        .map_err(GripperExecutionError::TerminalReceipt)?;
        self.record(
            execution_id,
            recorded_at,
            ExecutionEventPayload::Terminal { receipt },
        )?;
        self.active = None;
        self.pending = None;
        self.terminal_receipt = Some(receipt);
        self.phase = GripperExecutionPhase::Terminal;
        Ok(receipt)
    }

    fn terminate_at(
        &mut self,
        execution_id: ExecutionId,
        intent_id: IntentId,
        termination: ExecutionTermination,
        recorded_at: Timestamp,
    ) -> Result<ExecutionTerminalReceipt, GripperExecutionError> {
        let receipt =
            ExecutionTerminalReceipt::new(execution_id, intent_id, termination, recorded_at)
                .map_err(GripperExecutionError::TerminalReceipt)?;
        self.record(
            execution_id,
            recorded_at,
            ExecutionEventPayload::Terminal { receipt },
        )?;
        self.active = None;
        self.pending = None;
        self.terminal_receipt = Some(receipt);
        self.phase = GripperExecutionPhase::Terminal;
        Ok(receipt)
    }
}

fn authority_evaluation(decision: AuthorityDecision) -> AuthorityEvaluation {
    match decision {
        AuthorityDecision::Allow { evaluation } | AuthorityDecision::Reject { evaluation, .. } => {
            evaluation
        }
    }
}

fn validate_authority_context(
    request: GripperExecutionRequest,
    evaluation: AuthorityEvaluation,
) -> Result<(), GripperExecutionError> {
    check_context(
        GripperExecutionField::Principal,
        request.principal_id().as_u128(),
        evaluation.principal_id().as_u128(),
    )?;
    check_context(
        GripperExecutionField::Capability,
        request.capability_id().as_u128(),
        evaluation.capability_id().as_u128(),
    )?;
    check_context(
        GripperExecutionField::Device,
        request.device_id().as_u128(),
        evaluation.device_id().as_u128(),
    )
}

fn check_context(
    field: GripperExecutionField,
    expected: u128,
    actual: u128,
) -> Result<(), GripperExecutionError> {
    if expected == actual {
        Ok(())
    } else {
        Err(GripperExecutionError::AuthorityContextMismatch {
            field,
            expected,
            actual,
        })
    }
}

fn check_time(
    later: Timestamp,
    earlier: Timestamp,
    relation: GripperTimeRelation,
) -> Result<(), GripperTimingError> {
    later
        .checked_duration_since(earlier)
        .map(|_| ())
        .map_err(|error| GripperTimingError { relation, error })
}

fn acknowledgement_matches(
    evidence: &PermittedActionEvidence,
    acknowledgement: DeviceDispatchAck,
    dispatched_at: Timestamp,
) -> bool {
    evidence.subject().execution_id() == acknowledgement.execution_id()
        && evidence.subject().intent_id() == acknowledgement.intent_id()
        && evidence.action_id() == acknowledgement.action_id()
        && evidence.scope().device_id() == acknowledgement.device_id()
        && acknowledgement.dispatched_at() == dispatched_at
        && acknowledgement
            .acknowledged_at()
            .checked_duration_since(dispatched_at)
            .is_ok()
}

#[cfg(test)]
mod tests;
