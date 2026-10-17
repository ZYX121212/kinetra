use std::{error::Error, fmt};

use crate::{
    ActionId, AuthorityEvaluation, AuthorityReason, BoundMotionPlanStepEvidence,
    CancellationDisposition, CancellationReason, CancellationSupport, CapabilityAvailability,
    CapabilityId, ChildRole, DeviceDispatchAck, DeviceId, EmergencyStopLatch, EpisodeId, EventId,
    ExecutionId, ExecutionStage, ExecutionTerminalReceipt, FallbackTrigger, GripperObservation,
    IntentId, IntentProposal, InvocationId, ModelFallbackSelection, ModelInferenceRejectionReason,
    ModelPolicySelection, ModelStateTransportInput, ModelStateTransportReceipt, MotionIntent,
    MotionModelInput, MotionModelReceipt, MotionObservation, OrphanBehavior, PermitScope,
    PermitStateEvidence, PermitSubject, PermitValidity, PermittedActionEvidence, PlanStepCount,
    PlanStepIndex, PolicyId, PrincipalId, ResourceGeneration, ResourceId, ResourceLease,
    SafetyEvaluation, SafetyFinding, SessionId, SkillChildSettlementKind, SkillId, SkillRevision,
    SkillRunOutcome, SkillRunProgress, StateSourceId, StateVersion, TimeError, Timestamp,
    VerificationConclusion, WorldEntityClass, WorldEntityConfidence, WorldEntityId,
};

/// Monotonic position of an event within one episode stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventSequence(u64);

impl EventSequence {
    /// First sequence assigned by a new recorder.
    pub const FIRST: Self = Self(0);

    /// Creates a sequence from its stable numeric representation.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the stable numeric representation.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next sequence without wrapping.
    ///
    /// # Errors
    ///
    /// Returns [`EventSequenceError::Overflow`] at `u64::MAX`.
    pub const fn checked_next(self) -> Result<Self, EventSequenceError> {
        match self.0.checked_add(1) {
            Some(next) => Ok(Self(next)),
            None => Err(EventSequenceError::Overflow),
        }
    }
}

/// Failure to advance an episode event sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSequenceError {
    /// The sequence reached its numeric representation limit.
    Overflow,
}

impl fmt::Display for EventSequenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("event sequence overflowed")
    }
}

impl Error for EventSequenceError {}

/// Stable stage category of an execution event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionEventKind {
    /// A causally identified skill invocation entered the semantic runtime.
    SkillInvoked,
    /// Capability availability was evaluated for the invocation.
    CapabilityEvaluated,
    /// The selected skill failed before producing an intent.
    SkillFailed,
    /// A skill produced one typed intent proposal.
    IntentProposed,
    /// A World Skill proposed a complete selected entity and scene.
    WorldIntentProposed,
    /// A World precondition was checked before admission, movement or success.
    WorldMotionChecked,
    /// Exact prepared World target and motion action before device dispatch.
    WorldCommandPrepared,
    /// A Skill proposed a typed joint angle target.
    JointIntentProposed,
    /// Exact prepared joint command and finite handoff window.
    JointCommandPrepared,
    /// Independently authorized Stop reserved for one primary joint action.
    JointStopReserved,
    /// Normal arrival submitted the already reserved joint Stop.
    JointArrivalStopSubmitted,
    /// Arrival Stop accepted with separate decision and owner-entry samples.
    JointArrivalStopAdmitted,
    /// Offline report of preserved external event-handoff failure.
    JointRecordingHandoffFailed,
    /// A typed joint owner completion was received and accepted by its flight.
    JointCompletionReceived,
    /// A joint command exhausted its independently configured holding interval.
    JointHoldingDeadlineReached,
    /// Supervision selected an exact accepted owner failure as its first cause.
    JointOwnerFailureDetected,
    /// Exact command timeout and the later execution-owner supervision decision.
    JointCompletionDeadlineReached,
    /// A submitted independent Stop was bound to an existing joint fault.
    JointFaultStopBound,
    /// Reserved Stop owner admission returned refusal; no accepted flight exists.
    JointStopAdmissionRejected,
    /// Normal arrival selected the reserved Stop but owner admission refused it.
    JointArrivalStopAdmissionRejected,
    /// A bounded parent plan declared its counts and deadline.
    SkillPlanProposed,
    /// One exact typed motion plan step was bound to child identities.
    SkillPlanStepBound,
    /// A bounded parent plan was sealed before activation.
    SkillPlanSealed,
    /// A parent ownership lease was issued.
    SkillRunLeaseIssued,
    /// A parent ownership lease was renewed.
    SkillRunLeaseRenewed,
    /// A parent ownership lease expired.
    SkillRunLeaseExpired,
    /// The immutable parent deadline was reached.
    SkillRunDeadlineReached,
    /// One bound child was activated.
    SkillChildActivated,
    /// One active child produced trusted settlement.
    SkillChildSettled,
    /// Parent cancellation was authenticated.
    SkillRunCancellationRequested,
    /// Exact versioned parent progress advanced.
    SkillProgressed,
    /// A bounded parent run reached its terminal outcome.
    SkillRunTerminal,
    /// A typed intent was requested.
    Requested,
    /// Authority allowed the request.
    AuthorityAllowed,
    /// Authority rejected the request.
    AuthorityRejected,
    /// Intent safety allowed the original intent.
    IntentAllowed,
    /// Intent safety allowed a clamped intent.
    IntentClamped,
    /// Intent safety rejected the intent.
    IntentRejected,
    /// A bounded execution permit was issued.
    PermitIssued,
    /// An already-expired session lease prevented execution admission.
    AdmissionLeaseExpired,
    /// A session watchdog was armed for the execution.
    WatchdogArmed,
    /// The owning session renewed its watchdog lease.
    WatchdogHeartbeat,
    /// The session watchdog detected lease expiry.
    WatchdogExpired,
    /// A finite execution resource lease expired before settlement.
    ResourceLeaseExpired,
    /// A stage crossed its declared soft deadline and required fallback.
    DeadlineExceeded,
    /// A local emergency-stop input became latched.
    EmergencyStopLatched,
    /// Local execution evidence crossed its bounded normal-progress watermark.
    RecordingDegraded,
    /// An authorized lifecycle cancellation selected a physical disposition.
    CancellationRequested,
    /// One fully bound model inference was requested outside control execution.
    ModelInferenceRequested,
    /// One typed model inference completed before selection.
    ModelInferenceCompleted,
    /// One model inference was rejected from policy selection.
    ModelInferenceRejected,
    /// One heterogeneous model-state inference request crossed an adapter boundary.
    ModelStateInferenceRequested,
    /// One heterogeneous model-state inference result was recorded.
    ModelStateInferenceCompleted,
    /// One learned model action was selected for command safety.
    ModelPolicySelected,
    /// The declared deterministic rule fallback was selected.
    ModelFallbackSelected,
    /// A policy produced a candidate action.
    PolicyProduced,
    /// Command safety allowed the candidate.
    CommandAllowed,
    /// Command safety allowed a clamped candidate.
    CommandClamped,
    /// Command safety rejected the candidate.
    CommandRejected,
    /// Command safety interrupted active execution.
    CommandInterrupted,
    /// The runtime began a bounded orphan fallback action.
    FallbackStarted,
    /// One finite permit use was consumed.
    PermitUsed,
    /// An action was dispatched to a device.
    Dispatched,
    /// A device acknowledged an action.
    Acknowledged,
    /// A physical motion observation was acquired.
    Observed,
    /// A device-owned gripper observation was acquired.
    GripperObserved,
    /// A coherent joint state with source/version/validity was acquired.
    JointObserved,
    /// Joint feedback compared at an explicit execution-owner time.
    JointObservationChecked,
    /// A bounded robot or world state field was accepted by its owning store.
    StatePublished,
    /// A bounded semantic world entity was accepted by its catalog.
    WorldEntityPublished,
    /// Complete model publication provenance bound to a selected World entity.
    WorldModelPublicationBound,
    /// Full image/preparation/calibration/model witness for a visual publication.
    WorldVisualPublicationBound,
    /// Owner-local calibration checked at a visual motion boundary.
    VisualMotionChecked,
    /// Complete entry in a bounded World publication frame.
    WorldFrameEntity,
    /// A fully recorded World frame became visible atomically.
    WorldFrameCommitted,
    /// Explicit atomic removal of accepted entity visibility with retained provenance.
    WorldEntityInvalidated,
    /// Independent owner acceptance or invalidation of a visual calibration.
    CalibrationAcceptanceRecorded,
    /// Outcome verification completed.
    VerificationCompleted,
    /// A fallback reached or missed its bounded safe outcome.
    FallbackVerified,
    /// Execution reached a failed, interrupted, or cancelled terminal state.
    Terminal,
}

/// Typed evidence carried by one execution event.
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "full fixed visual provenance stays inline in preallocated journals; boxing would require allocation during recording"
)]
pub enum ExecutionEventPayload {
    /// Handoff failure reported outside control after non-success termination.
    JointRecordingHandoffFailed {
        /// Typed reason, first local-only event and actual report time.
        failure: RecordingHandoffFailure,
    },
    /// One skill invocation reserved execution and intent identities.
    SkillInvoked {
        /// Stable invocation identity.
        invocation_id: InvocationId,
        /// Intent identity reserved before semantic evaluation.
        intent_id: IntentId,
        /// Selected skill identity.
        skill_id: SkillId,
        /// Selected executable skill revision.
        revision: SkillRevision,
        /// Requesting principal.
        principal_id: PrincipalId,
        /// Session that owns the invocation.
        session_id: SessionId,
        /// Requested semantic capability.
        capability_id: CapabilityId,
        /// Time at which invocation evidence became authoritative.
        invoked_at: Timestamp,
        /// Exclusive deadline for producing and admitting the proposal.
        deadline: Timestamp,
    },
    /// Timestamped capability evidence evaluated for an invocation.
    CapabilityEvaluated {
        /// Invocation whose capability was evaluated.
        invocation_id: InvocationId,
        /// Exact availability evidence and outcome.
        availability: CapabilityAvailability,
    },
    /// The selected skill failed without producing an intent request.
    SkillFailed {
        /// Invocation that failed.
        invocation_id: InvocationId,
        /// Time at which the transformation failure became authoritative.
        occurred_at: Timestamp,
    },
    /// One typed proposal produced by the selected skill.
    IntentProposed {
        /// Proposal with immutable semantic identities and evidence.
        proposal: IntentProposal<MotionIntent>,
    },
    /// A World Skill proposed motion while retaining complete selection evidence.
    WorldIntentProposed {
        /// Exact semantic identities, deadline and complete World selection.
        proposal: IntentProposal<crate::WorldMotionIntent>,
    },
    /// The owner rechecked current evidence for a World execution boundary.
    WorldMotionChecked {
        /// Intent whose selection is rechecked by this event.
        intent_id: IntentId,
        /// Complete selected/current records, profile, stage, time and derived decision.
        check: crate::WorldMotionCheck,
    },
    /// Exact target and action prepared on the trusted World execution path.
    ///
    /// This witness grants no authority. Replay must join it to the retained
    /// selection, permitted action and subsequent dispatch before accepting it.
    WorldCommandPrepared {
        /// Intent retaining the complete World selection.
        intent_id: IntentId,
        /// Action bound to the consumed execution permit.
        action_id: ActionId,
        /// Point-derived navigation target in its World frame.
        target: crate::PlanarPose,
        /// Actual action, including Stop independently of World freshness.
        action: crate::MotionAction,
        /// Time the trusted executor prepared the command.
        prepared_at: Timestamp,
    },
    /// A joint Skill proposed an angle without actuator access.
    JointIntentProposed {
        /// Exact invocation, scope, timing and typed target evidence.
        proposal: IntentProposal<crate::JointIntent>,
    },
    /// A locally accepted Stop flight was bound to a previously recorded fault.
    /// It may have been submitted before the fault; its deadline is never reset.
    JointFaultStopBound {
        /// Original primary command.
        primary_action_id: ActionId,
        /// Independently reserved Stop command.
        stop_action_id: ActionId,
        /// Original actual submission-entry time, not a physical dispatch claim.
        submitted_at: Timestamp,
        /// Original exclusive completion deadline.
        complete_before: Timestamp,
        /// Actual watchdog time binding this flight to fault recovery.
        bound_at: Timestamp,
    },
    /// Actual reserved Stop admission refusal, distinct from device completion.
    JointStopAdmissionRejected {
        /// Primary command whose selected fault required the reserved Stop.
        primary_action_id: ActionId,
        /// Exact independently reserved Stop that was refused.
        stop_action_id: ActionId,
        /// Validated owner-entry sample taken before the admission call.
        attempted_at: Timestamp,
        /// Original intended exclusive completion deadline; never extended.
        complete_before: Timestamp,
        /// First valid owner sample after refusal returned, not a dispatch time.
        observed_at: Timestamp,
    },
    /// Refusal after a normal arrival decision; no Stop flight was accepted.
    JointArrivalStopAdmissionRejected {
        /// Primary motion whose fresh feedback established arrival.
        primary_action_id: ActionId,
        /// Exact independently reserved Stop that was refused.
        stop_action_id: ActionId,
        /// Actual normal-arrival supervision time; original Stop-budget origin.
        selected_at: Timestamp,
        /// Validated owner entry before the admission call.
        attempted_at: Timestamp,
        /// Original deadline clipped by primary, holding and session bounds.
        complete_before: Timestamp,
        /// First valid owner sample after actual refusal returned.
        observed_at: Timestamp,
    },
    /// Supervision detected the primary command's nonrenewable holding deadline.
    JointHoldingDeadlineReached {
        /// Primary action whose command-safety evaluation starts the interval.
        action_id: ActionId,
        /// Exclusive command-safety evaluation plus commissioned holding interval.
        deadline: Timestamp,
        /// Actual owner-clock detection time, never before the deadline.
        detected_at: Timestamp,
    },
    /// Timeout identity and first detection, retained across later supervision.
    JointCompletionDeadlineReached {
        /// Exact primary or arrival-Stop action that missed its deadline.
        action_id: ActionId,
        /// Acknowledgement or observation phase that failed to complete.
        stage: ExecutionStage,
        /// Original exclusive flight completion deadline.
        deadline: Timestamp,
        /// First operation that detected this timeout; immutable thereafter.
        detected_at: Timestamp,
        /// Actual owner time selecting timeout recovery, before Stop binding.
        supervised_at: Timestamp,
    },
    /// Supervision selected an accepted owner failure or unexpected supersession.
    /// This preserves reception separately from the later Stop-budget origin.
    JointOwnerFailureDetected {
        /// Exact non-ACK completion already accepted by the execution owner.
        completion: crate::JointDeviceCompletion,
        /// Original completion routing time, never before the reported failure.
        received_at: Timestamp,
        /// Actual supervision time selecting this first fault cause.
        detected_at: Timestamp,
    },
    /// An accepted asynchronous owner completion, not task-success evidence.
    JointCompletionReceived {
        /// Exact ACK, failure or pre-write supersession reported by the owner.
        completion: crate::JointDeviceCompletion,
        /// Actual successful routing time on the execution clock.
        received_at: Timestamp,
    },
    /// Bounded owner admission of the reserved Stop after measured arrival.
    JointArrivalStopSubmitted {
        /// Original moving command.
        primary_action_id: ActionId,
        /// Independently reserved Stop command.
        stop_action_id: ActionId,
        /// Actual owner submission time, not a physical ACK.
        submitted_at: Timestamp,
        /// Exclusive completion deadline fixed at submission.
        complete_before: Timestamp,
    },
    /// Accepted arrival Stop with its original decision-budget origin.
    JointArrivalStopAdmitted {
        /// Original moving command.
        primary_action_id: ActionId,
        /// Independently reserved Stop command.
        stop_action_id: ActionId,
        /// Actual arrival supervision sample, never inferred from owner entry.
        selected_at: Timestamp,
        /// Validated owner-entry sample, not a physical dispatch or ACK time.
        submitted_at: Timestamp,
        /// Original exclusive deadline clipped by primary, holding and lease bounds.
        complete_before: Timestamp,
    },
    /// Independently authorized joint Stop, distinct from submission or physical ACK.
    JointStopReserved {
        /// Primary command whose independent Stop is reserved.
        primary_action_id: ActionId,
        /// Copyable reserved Stop evidence; no submission or write is implied.
        stop: crate::JointCommandEvidence,
    },
    /// A checked joint command and its physical dispatch cutoff.
    JointCommandPrepared {
        /// Typed action, finite permit evidence and effective dispatch deadline.
        command: crate::JointCommandEvidence,
    },
    /// One bounded parent plan declared its immutable size and deadline.
    SkillPlanProposed {
        /// External invocation that owns the plan.
        invocation_id: InvocationId,
        /// Selected skill identity.
        skill_id: SkillId,
        /// Selected executable skill revision.
        revision: SkillRevision,
        /// Owning principal.
        principal_id: PrincipalId,
        /// Owning session.
        session_id: SessionId,
        /// Time at which invocation became authoritative.
        invoked_at: Timestamp,
        /// Client-cancellation contract for this skill revision.
        cancellation_support: CancellationSupport,
        /// Number of ordered primary steps.
        primary_count: PlanStepCount,
        /// Primary-plus-recovery executable child count.
        executable_child_count: usize,
        /// Immutable exclusive parent deadline.
        deadline: Timestamp,
        /// Time at which the proposed plan became authoritative.
        proposed_at: Timestamp,
    },
    /// Exact typed primary and recovery evidence for one motion plan step.
    SkillPlanStepBound {
        /// Copy evidence sealed by trusted binding.
        evidence: BoundMotionPlanStepEvidence,
        /// Time at which this mapping became authoritative.
        bound_at: Timestamp,
    },
    /// The complete bounded plan was sealed before any activation.
    SkillPlanSealed {
        /// External invocation that owns the plan.
        invocation_id: InvocationId,
        /// Time at which no further plan mutation was permitted.
        sealed_at: Timestamp,
    },
    /// Initial parent ownership lease evidence.
    SkillRunLeaseIssued {
        /// External invocation that owns the lease.
        invocation_id: InvocationId,
        /// Owning principal.
        principal_id: PrincipalId,
        /// Owning session.
        session_id: SessionId,
        /// Exclusive lease expiry.
        valid_until: Timestamp,
        /// Authoritative issue time.
        issued_at: Timestamp,
    },
    /// Renewed parent ownership lease evidence.
    SkillRunLeaseRenewed {
        /// External invocation that owns the lease.
        invocation_id: InvocationId,
        /// Owning principal.
        principal_id: PrincipalId,
        /// Owning session.
        session_id: SessionId,
        /// New exclusive lease expiry.
        valid_until: Timestamp,
        /// Time at which renewal was accepted.
        received_at: Timestamp,
    },
    /// Runtime detection of parent lease expiry.
    SkillRunLeaseExpired {
        /// External invocation whose lease expired.
        invocation_id: InvocationId,
        /// Exclusive expiry that was crossed.
        valid_until: Timestamp,
        /// Time at which expiry became authoritative.
        detected_at: Timestamp,
    },
    /// Runtime detection of the immutable parent deadline.
    SkillRunDeadlineReached {
        /// External invocation whose deadline was reached.
        invocation_id: InvocationId,
        /// Immutable exclusive deadline.
        deadline: Timestamp,
        /// Time at which deadline arrival became authoritative.
        detected_at: Timestamp,
    },
    /// One exact bound child entered fresh admission.
    SkillChildActivated {
        /// External invocation that owns the child.
        invocation_id: InvocationId,
        /// Owning primary index.
        step: PlanStepIndex,
        /// Primary or recovery role.
        role: ChildRole,
        /// Independently admitted child execution identity.
        child_execution_id: ExecutionId,
        /// Independently admitted child intent identity.
        child_intent_id: IntentId,
        /// Authoritative activation time.
        activated_at: Timestamp,
    },
    /// Trusted physical settlement of one active child.
    SkillChildSettled {
        /// External invocation that owns the child.
        invocation_id: InvocationId,
        /// Owning primary index.
        step: PlanStepIndex,
        /// Primary or recovery role.
        role: ChildRole,
        /// Settled child execution identity.
        child_execution_id: ExecutionId,
        /// Settled child intent identity.
        child_intent_id: IntentId,
        /// Fail-closed physical settlement category.
        settlement: SkillChildSettlementKind,
        /// Authoritative settlement time.
        settled_at: Timestamp,
    },
    /// Authenticated ordinary parent cancellation.
    SkillRunCancellationRequested {
        /// External invocation being cancelled.
        invocation_id: InvocationId,
        /// Requesting owner principal.
        principal_id: PrincipalId,
        /// Requesting live owner session.
        session_id: SessionId,
        /// Typed lifecycle reason.
        reason: CancellationReason,
        /// Authoritative request time.
        requested_at: Timestamp,
    },
    /// Exact replay-derived parent progress snapshot.
    SkillProgressed {
        /// Copy progress evidence.
        progress: SkillRunProgress,
    },
    /// Exact terminal parent summary; detailed ledger is reconstructed.
    SkillRunTerminal {
        /// External invocation that owns the run.
        invocation_id: InvocationId,
        /// Exact terminal outcome.
        outcome: SkillRunOutcome,
        /// Verified successful primary count.
        completed_primary_steps: PlanStepCount,
        /// Authoritative terminal time.
        terminal_at: Timestamp,
    },
    /// A principal requested a capability on a device.
    Requested {
        /// Proposed intent identifier.
        intent_id: IntentId,
        /// Requesting principal.
        principal_id: PrincipalId,
        /// Requested capability.
        capability_id: CapabilityId,
        /// Requested target device.
        device_id: DeviceId,
        /// Time at which the proposal entered the runtime.
        requested_at: Timestamp,
    },
    /// Authority allowed the evaluated scope.
    AuthorityAllowed {
        /// Accepted identity, scope, and validity evidence.
        evaluation: AuthorityEvaluation,
    },
    /// Authority rejected the evaluated scope.
    AuthorityRejected {
        /// Rejected identity, scope, and validity evidence.
        evaluation: AuthorityEvaluation,
        /// Stable rejection category.
        reason: AuthorityReason,
    },
    /// Intent safety allowed the original intent.
    IntentAllowed {
        /// State and time evidence used by intent safety.
        evaluation: SafetyEvaluation,
    },
    /// Intent safety allowed a bounded replacement intent.
    IntentClamped {
        /// Rule and state evidence that clamped the intent.
        finding: SafetyFinding,
    },
    /// Intent safety rejected the proposal.
    IntentRejected {
        /// Rule and state evidence that rejected the intent.
        finding: SafetyFinding,
    },
    /// A finite-use execution permit was issued.
    PermitIssued {
        /// Identity and intent bound to the permit.
        subject: PermitSubject,
        /// Capability, device, and orphan behavior scope.
        scope: PermitScope,
        /// Half-open deadline and use limit.
        validity: PermitValidity,
        /// Intent-safety evidence used at issuance.
        evidence: PermitStateEvidence,
        /// Finite resource lease bound to this permit, when admission reserved one.
        resource_lease: Option<ResourceLease>,
    },
    /// A session lease armed the local watchdog.
    WatchdogArmed {
        /// Session that owns the execution lease.
        session_id: SessionId,
        /// Source-clock instant of the heartbeat that created the lease.
        heartbeat_at: Timestamp,
        /// Exclusive heartbeat deadline.
        valid_until: Timestamp,
        /// Execution-clock instant at which the watchdog became authoritative.
        armed_at: Timestamp,
    },
    /// The owning session renewed its local watchdog lease.
    WatchdogHeartbeat {
        /// Session that supplied the heartbeat.
        session_id: SessionId,
        /// New exclusive heartbeat deadline.
        valid_until: Timestamp,
        /// Time at which the heartbeat was accepted.
        received_at: Timestamp,
        /// Execution-clock instant at which the received heartbeat entered the runtime.
        applied_at: Timestamp,
    },
    /// The local watchdog detected session lease expiry.
    WatchdogExpired {
        /// Session whose lease expired.
        session_id: SessionId,
        /// Exclusive deadline that was missed.
        valid_until: Timestamp,
        /// Time at which the runtime detected expiry.
        detected_at: Timestamp,
        /// Execution-clock instant at which expiry entered the trusted stop path.
        handled_at: Timestamp,
    },
    /// Session expiry rejected admission before any permit was published or used.
    AdmissionLeaseExpired {
        /// Session that owns the proposed execution.
        session_id: SessionId,
        /// Last trusted receipt or heartbeat on the session's control clock.
        heartbeat_at: Timestamp,
        /// Exclusive lease deadline on that control clock.
        valid_until: Timestamp,
        /// Control-clock instant at which admission checked the expired lease.
        checked_at: Timestamp,
        /// Execution-clock instant at which admission recorded the rejection.
        rejected_at: Timestamp,
    },
    /// The resource lease bound to an execution expired.
    ResourceLeaseExpired {
        /// Resource whose lease expired.
        resource_id: ResourceId,
        /// Generation that was reserved for the execution.
        generation: ResourceGeneration,
        /// Exclusive lease deadline that was missed.
        valid_until: Timestamp,
        /// Time at which expiry was detected.
        detected_at: Timestamp,
        /// Time at which the trusted fallback path handled the loss.
        handled_at: Timestamp,
    },
    /// A runtime stage crossed its declared soft fallback deadline.
    DeadlineExceeded {
        /// Stage whose deadline was crossed.
        stage: ExecutionStage,
        /// Declared stage boundary; its exact inclusion rule is stage-specific.
        deadline_at: Timestamp,
        /// Time at which the runtime detected the miss.
        detected_at: Timestamp,
    },
    /// A local emergency-stop input became latched.
    EmergencyStopLatched {
        /// Immutable latch evidence supplied by the trusted input path.
        latch: EmergencyStopLatch,
        /// Time at which the runtime observed the latched input.
        detected_at: Timestamp,
    },
    /// Trusted runtime observed degraded local evidence retention or event transport.
    RecordingDegraded {
        /// Actual local time detecting degradation, not an inferred failure time.
        detected_at: Timestamp,
    },
    /// An authorized cancellation request and its physical handling decision.
    CancellationRequested {
        /// Stable lifecycle cause supplied by the authorized caller.
        reason: CancellationReason,
        /// Whether cancellation terminates, dispatches, adopts, or joins a stop.
        disposition: CancellationDisposition,
        /// Time at which cancellation became authoritative.
        requested_at: Timestamp,
    },
    /// One fully bound request was handed to the inference side.
    ModelInferenceRequested {
        /// Exact model, intent, state, and deadline evidence.
        input: MotionModelInput,
    },
    /// One typed inference receipt was eligible for selection checks.
    ModelInferenceCompleted {
        /// Exact request and completed output evidence.
        receipt: MotionModelReceipt,
    },
    /// One inference receipt could not become a candidate.
    ModelInferenceRejected {
        /// Exact request and terminal inference evidence.
        receipt: MotionModelReceipt,
        /// Stable rejection cause selected by trusted runtime validation.
        reason: ModelInferenceRejectionReason,
        /// Time at which rejection became authoritative.
        rejected_at: Timestamp,
    },
    /// Metadata-only request evidence for a heterogeneous model adapter.
    ModelStateInferenceRequested {
        /// Exact model, state-lineage, identity, and deadline evidence.
        input: ModelStateTransportInput,
    },
    /// Metadata-only result evidence for a heterogeneous model adapter.
    ModelStateInferenceCompleted {
        /// Exact request and terminal result evidence.
        receipt: ModelStateTransportReceipt,
    },
    /// A learned candidate was selected from completed model evidence.
    ModelPolicySelected {
        /// Exact selection and state lineage.
        selection: ModelPolicySelection,
    },
    /// A model rejection selected the descriptor-declared rule policy.
    ModelFallbackSelected {
        /// Exact fallback identity and rejection cause.
        selection: ModelFallbackSelection,
    },
    /// A policy produced one candidate action.
    PolicyProduced {
        /// Candidate action identifier.
        action_id: ActionId,
        /// Policy implementation or version.
        policy_id: PolicyId,
        /// Time at which the candidate was produced.
        produced_at: Timestamp,
        /// State owner used by the policy.
        state_source: StateSourceId,
        /// State version used by the policy.
        state_version: StateVersion,
    },
    /// Command safety allowed the original candidate.
    CommandAllowed {
        /// Candidate action identifier.
        action_id: ActionId,
        /// State and time evidence used by command safety.
        evaluation: SafetyEvaluation,
    },
    /// Command safety allowed a bounded replacement action.
    CommandClamped {
        /// Candidate action identifier.
        action_id: ActionId,
        /// Rule and state evidence that clamped the command.
        finding: SafetyFinding,
    },
    /// Command safety rejected the candidate action.
    CommandRejected {
        /// Candidate action identifier.
        action_id: ActionId,
        /// Rule and state evidence that rejected the command.
        finding: SafetyFinding,
    },
    /// Command safety interrupted active execution.
    CommandInterrupted {
        /// Candidate action identifier when available.
        action_id: ActionId,
        /// Rule and state evidence that caused interruption.
        finding: SafetyFinding,
        /// Bounded fallback required by the permit.
        orphan_behavior: OrphanBehavior,
    },
    /// The runtime produced a bounded fallback action without invoking policy.
    FallbackStarted {
        /// Stable identifier of the runtime-generated fallback action.
        action_id: ActionId,
        /// Runtime condition that required fallback.
        trigger: FallbackTrigger,
        /// Permit-declared bounded behavior being attempted.
        orphan_behavior: OrphanBehavior,
        /// Time at which fallback execution began.
        started_at: Timestamp,
    },
    /// A command-safety approval consumed one permit use.
    PermitUsed {
        /// Immutable permit and command-safety evidence.
        evidence: PermittedActionEvidence,
        /// Uses remaining after this authorization.
        remaining_uses: u32,
    },
    /// A permit-bound action was sent to its device.
    Dispatched {
        /// Dispatched action identifier.
        action_id: ActionId,
        /// Target device identifier.
        device_id: DeviceId,
        /// Dispatch time supplied to the HAL.
        dispatched_at: Timestamp,
    },
    /// Device acknowledgement evidence arrived.
    Acknowledged {
        /// Causally attributed acknowledgement.
        acknowledgement: DeviceDispatchAck,
    },
    /// Device-owned physical state was observed.
    Observed {
        /// Coherent motion observation.
        observation: MotionObservation,
    },
    /// Coherent gripper observation.
    GripperObserved {
        /// Device-owned gripper state with provenance and time.
        observation: GripperObservation,
    },
    /// Coherent joint feedback retained with its decision-state lineage.
    /// This legacy observation does not attest the execution-owner comparison time.
    JointObserved {
        /// Exact observed joint quantities, source, version and validity.
        state: crate::JointState,
    },
    /// Joint feedback actually compared by its execution owner.
    /// Acquisition, comparison and later event recording remain distinct.
    JointObservationChecked {
        /// Exact feedback and state lineage supplied to verification.
        state: crate::JointState,
        /// Actual execution-owner comparison time, after acquisition.
        checked_at: Timestamp,
    },
    /// Compact provenance for one accepted state publication.
    ///
    /// The state value itself, including any bulk payload, is intentionally
    /// absent. Consumers can use this evidence to bind a decision to the
    /// exact source/version/time interval accepted by the store.
    StatePublished {
        /// Logical field identity.
        field_id: crate::StateFieldId,
        /// Sole source that owns and produced the field.
        source: StateSourceId,
        /// Monotonic source-local version.
        version: StateVersion,
        /// Time at which the value was observed.
        observed_at: Timestamp,
        /// Exclusive time until which the value is valid.
        valid_until: Timestamp,
    },
    /// Complete incremental frame entry; not visible until its matching commit.
    WorldFrameEntity {
        /// Validated bounded ordinal, boundary and complete record.
        entry: crate::WorldFrameEntity,
    },
    /// Complete frame commit after all ordered entries were recorded.
    WorldFrameCommitted {
        /// Boundary shared exactly by all entries.
        frame: crate::WorldFrameMetadata,
    },
    /// Explicit accepted absence; prior record/version/source remains evidence.
    WorldEntityInvalidated {
        /// Validated old selection, next scene, reason and acceptance time.
        invalidation: crate::WorldEntityInvalidation,
    },
    /// Independent owner-stamped calibration acceptance or explicit invalidation.
    CalibrationAcceptanceRecorded {
        /// Original owner identity, revision, time and immutable change.
        acceptance: crate::CalibrationAcceptance,
    },
    /// Complete accepted publication witness copied into its consuming execution.
    /// The nested inference identity remains original; no bulk bytes are included.
    WorldModelPublicationBound {
        /// Validated full entity, scene, input lineage and inference timing.
        publication: crate::WorldModelPublication,
    },
    /// Full visual provenance, without copying image or tensor bytes.
    WorldVisualPublicationBound {
        /// Validated double-field model, pixel projection and scene witness.
        publication: crate::WorldVisualPublication,
    },
    /// Recordable calibration eligibility independent of World/command safety.
    VisualMotionChecked {
        /// Causal World intent being checked.
        intent_id: IntentId,
        /// Complete selected/current calibration, stage, time and derived decision.
        check: crate::VisualMotionCheck,
    },
    /// Compact provenance for one accepted semantic world-entity publication.
    ///
    /// Geometry and bulk perception payloads remain in their bounded catalogs
    /// and are intentionally not copied into the Episode event.
    WorldEntityPublished {
        /// Stable semantic entity identity.
        entity_id: WorldEntityId,
        /// Accepted semantic class.
        class: WorldEntityClass,
        /// Confidence assigned by the producing source.
        confidence: WorldEntityConfidence,
        /// Sole source that owns and produced the entity.
        source: StateSourceId,
        /// Monotonic source-local version.
        version: StateVersion,
        /// Time at which the entity was observed.
        observed_at: Timestamp,
        /// Exclusive time until which the entity is valid.
        valid_until: Timestamp,
    },
    /// Outcome verification completed.
    VerificationCompleted {
        /// Verified or coherently mismatched outcome.
        conclusion: VerificationConclusion,
        /// Time at which verification completed.
        verified_at: Timestamp,
    },
    /// Verification of the bounded fallback observation completed.
    FallbackVerified {
        /// Fallback action whose physical outcome was checked.
        action_id: ActionId,
        /// Whether the fallback reached its bounded safe outcome.
        conclusion: VerificationConclusion,
        /// Time at which fallback verification completed.
        verified_at: Timestamp,
    },
    /// Execution reached a non-success terminal outcome.
    Terminal {
        /// Failure, interruption, or cancellation receipt.
        receipt: ExecutionTerminalReceipt,
    },
}

impl ExecutionEventPayload {
    /// Returns the stable stage category of this evidence.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "Exhaustive event-to-kind mapping is a static schema table."
    )]
    pub const fn kind(self) -> ExecutionEventKind {
        match self {
            Self::SkillInvoked { .. } => ExecutionEventKind::SkillInvoked,
            Self::CapabilityEvaluated { .. } => ExecutionEventKind::CapabilityEvaluated,
            Self::SkillFailed { .. } => ExecutionEventKind::SkillFailed,
            Self::IntentProposed { .. } => ExecutionEventKind::IntentProposed,
            Self::WorldIntentProposed { .. } => ExecutionEventKind::WorldIntentProposed,
            Self::WorldMotionChecked { .. } => ExecutionEventKind::WorldMotionChecked,
            Self::WorldCommandPrepared { .. } => ExecutionEventKind::WorldCommandPrepared,
            Self::JointIntentProposed { .. } => ExecutionEventKind::JointIntentProposed,
            Self::JointCompletionReceived { .. } => ExecutionEventKind::JointCompletionReceived,
            Self::JointFaultStopBound { .. } => ExecutionEventKind::JointFaultStopBound,
            Self::JointArrivalStopAdmissionRejected { .. } => {
                ExecutionEventKind::JointArrivalStopAdmissionRejected
            }
            Self::JointStopAdmissionRejected { .. } => {
                ExecutionEventKind::JointStopAdmissionRejected
            }
            Self::JointCompletionDeadlineReached { .. } => {
                ExecutionEventKind::JointCompletionDeadlineReached
            }
            Self::JointOwnerFailureDetected { .. } => ExecutionEventKind::JointOwnerFailureDetected,
            Self::JointHoldingDeadlineReached { .. } => {
                ExecutionEventKind::JointHoldingDeadlineReached
            }
            Self::JointArrivalStopSubmitted { .. } => ExecutionEventKind::JointArrivalStopSubmitted,
            Self::JointArrivalStopAdmitted { .. } => ExecutionEventKind::JointArrivalStopAdmitted,
            Self::JointRecordingHandoffFailed { .. } => {
                ExecutionEventKind::JointRecordingHandoffFailed
            }
            Self::JointStopReserved { .. } => ExecutionEventKind::JointStopReserved,
            Self::JointCommandPrepared { .. } => ExecutionEventKind::JointCommandPrepared,
            Self::SkillPlanProposed { .. } => ExecutionEventKind::SkillPlanProposed,
            Self::SkillPlanStepBound { .. } => ExecutionEventKind::SkillPlanStepBound,
            Self::SkillPlanSealed { .. } => ExecutionEventKind::SkillPlanSealed,
            Self::SkillRunLeaseIssued { .. } => ExecutionEventKind::SkillRunLeaseIssued,
            Self::SkillRunLeaseRenewed { .. } => ExecutionEventKind::SkillRunLeaseRenewed,
            Self::SkillRunLeaseExpired { .. } => ExecutionEventKind::SkillRunLeaseExpired,
            Self::SkillRunDeadlineReached { .. } => ExecutionEventKind::SkillRunDeadlineReached,
            Self::SkillChildActivated { .. } => ExecutionEventKind::SkillChildActivated,
            Self::SkillChildSettled { .. } => ExecutionEventKind::SkillChildSettled,
            Self::SkillRunCancellationRequested { .. } => {
                ExecutionEventKind::SkillRunCancellationRequested
            }
            Self::SkillProgressed { .. } => ExecutionEventKind::SkillProgressed,
            Self::SkillRunTerminal { .. } => ExecutionEventKind::SkillRunTerminal,
            Self::Requested { .. } => ExecutionEventKind::Requested,
            Self::AuthorityAllowed { .. } => ExecutionEventKind::AuthorityAllowed,
            Self::AuthorityRejected { .. } => ExecutionEventKind::AuthorityRejected,
            Self::IntentAllowed { .. } => ExecutionEventKind::IntentAllowed,
            Self::IntentClamped { .. } => ExecutionEventKind::IntentClamped,
            Self::IntentRejected { .. } => ExecutionEventKind::IntentRejected,
            Self::PermitIssued { .. } => ExecutionEventKind::PermitIssued,
            Self::AdmissionLeaseExpired { .. } => ExecutionEventKind::AdmissionLeaseExpired,
            Self::WatchdogArmed { .. } => ExecutionEventKind::WatchdogArmed,
            Self::WatchdogHeartbeat { .. } => ExecutionEventKind::WatchdogHeartbeat,
            Self::WatchdogExpired { .. } => ExecutionEventKind::WatchdogExpired,
            Self::ResourceLeaseExpired { .. } => ExecutionEventKind::ResourceLeaseExpired,
            Self::DeadlineExceeded { .. } => ExecutionEventKind::DeadlineExceeded,
            Self::EmergencyStopLatched { .. } => ExecutionEventKind::EmergencyStopLatched,
            Self::RecordingDegraded { .. } => ExecutionEventKind::RecordingDegraded,
            Self::CancellationRequested { .. } => ExecutionEventKind::CancellationRequested,
            Self::ModelInferenceRequested { .. } => ExecutionEventKind::ModelInferenceRequested,
            Self::ModelInferenceCompleted { .. } => ExecutionEventKind::ModelInferenceCompleted,
            Self::ModelInferenceRejected { .. } => ExecutionEventKind::ModelInferenceRejected,
            Self::ModelStateInferenceRequested { .. } => {
                ExecutionEventKind::ModelStateInferenceRequested
            }
            Self::ModelStateInferenceCompleted { .. } => {
                ExecutionEventKind::ModelStateInferenceCompleted
            }
            Self::ModelPolicySelected { .. } => ExecutionEventKind::ModelPolicySelected,
            Self::ModelFallbackSelected { .. } => ExecutionEventKind::ModelFallbackSelected,
            Self::PolicyProduced { .. } => ExecutionEventKind::PolicyProduced,
            Self::CommandAllowed { .. } => ExecutionEventKind::CommandAllowed,
            Self::CommandClamped { .. } => ExecutionEventKind::CommandClamped,
            Self::CommandRejected { .. } => ExecutionEventKind::CommandRejected,
            Self::CommandInterrupted { .. } => ExecutionEventKind::CommandInterrupted,
            Self::FallbackStarted { .. } => ExecutionEventKind::FallbackStarted,
            Self::PermitUsed { .. } => ExecutionEventKind::PermitUsed,
            Self::Dispatched { .. } => ExecutionEventKind::Dispatched,
            Self::Acknowledged { .. } => ExecutionEventKind::Acknowledged,
            Self::Observed { .. } => ExecutionEventKind::Observed,
            Self::GripperObserved { .. } => ExecutionEventKind::GripperObserved,
            Self::JointObserved { .. } => ExecutionEventKind::JointObserved,
            Self::JointObservationChecked { .. } => ExecutionEventKind::JointObservationChecked,
            Self::StatePublished { .. } => ExecutionEventKind::StatePublished,
            Self::WorldEntityPublished { .. } => ExecutionEventKind::WorldEntityPublished,
            Self::WorldFrameEntity { .. } => ExecutionEventKind::WorldFrameEntity,
            Self::WorldFrameCommitted { .. } => ExecutionEventKind::WorldFrameCommitted,
            Self::WorldEntityInvalidated { .. } => ExecutionEventKind::WorldEntityInvalidated,
            Self::CalibrationAcceptanceRecorded { .. } => {
                ExecutionEventKind::CalibrationAcceptanceRecorded
            }
            Self::VisualMotionChecked { .. } => ExecutionEventKind::VisualMotionChecked,
            Self::WorldVisualPublicationBound { .. } => {
                ExecutionEventKind::WorldVisualPublicationBound
            }
            Self::WorldModelPublicationBound { .. } => {
                ExecutionEventKind::WorldModelPublicationBound
            }
            Self::VerificationCompleted { .. } => ExecutionEventKind::VerificationCompleted,
            Self::FallbackVerified { .. } => ExecutionEventKind::FallbackVerified,
            Self::Terminal { .. } => ExecutionEventKind::Terminal,
        }
    }

    fn validate_joint_arrival_admission(self) -> Result<(), EventCreationError> {
        if let Self::JointArrivalStopAdmitted {
            primary_action_id,
            stop_action_id,
            selected_at,
            submitted_at,
            complete_before,
        } = self
        {
            if primary_action_id == stop_action_id
                || submitted_at.checked_duration_since(selected_at).is_err()
                || !complete_before
                    .checked_duration_since(submitted_at)
                    .is_ok_and(|d| !d.is_zero())
            {
                return Err(EventCreationError::InvalidJointArrivalAdmission);
            }
        }
        Ok(())
    }

    fn validate_joint_admission_rejection(self) -> Result<(), EventCreationError> {
        if let Self::JointArrivalStopAdmissionRejected {
            selected_at,
            attempted_at,
            ..
        } = self
        {
            attempted_at
                .checked_duration_since(selected_at)
                .map_err(|_| EventCreationError::InvalidJointAdmissionRejection)?;
        }
        if let Self::JointStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            attempted_at,
            complete_before,
            observed_at,
        }
        | Self::JointArrivalStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            attempted_at,
            complete_before,
            observed_at,
            ..
        } = self
        {
            if primary_action_id == stop_action_id
                || !complete_before
                    .checked_duration_since(attempted_at)
                    .is_ok_and(|remaining| !remaining.is_zero())
                || observed_at.checked_duration_since(attempted_at).is_err()
            {
                return Err(EventCreationError::InvalidJointAdmissionRejection);
            }
        }
        Ok(())
    }

    fn validate_joint_timeout(self) -> Result<(), EventCreationError> {
        if let Self::JointCompletionDeadlineReached {
            stage,
            deadline,
            detected_at,
            supervised_at,
            ..
        } = self
        {
            if !matches!(
                stage,
                ExecutionStage::Acknowledgement | ExecutionStage::Observation
            ) {
                return Err(EventCreationError::InvalidJointTimeoutStage);
            }
            detected_at
                .checked_duration_since(deadline)
                .map_err(EventCreationError::InvalidDeadlineTime)?;
            supervised_at
                .checked_duration_since(detected_at)
                .map_err(EventCreationError::InvalidDeadlineTime)?;
        }
        Ok(())
    }

    const fn authoritative_at(self) -> Timestamp {
        match self {
            Self::JointRecordingHandoffFailed { failure } => failure.reported_at(),
            Self::JointCompletionDeadlineReached { supervised_at, .. } => supervised_at,
            Self::SkillInvoked { invoked_at, .. } => invoked_at,
            Self::CapabilityEvaluated { availability, .. } => availability.evaluated_at(),
            Self::SkillFailed { occurred_at, .. } => occurred_at,
            Self::IntentProposed { proposal } => proposal.proposed_at(),
            Self::WorldIntentProposed { proposal } => proposal.proposed_at(),
            Self::VisualMotionChecked { check, .. } => check.checked_at(),
            Self::CalibrationAcceptanceRecorded { acceptance } => acceptance.accepted_at(),
            Self::WorldModelPublicationBound { publication } => publication.published_at(),
            Self::WorldVisualPublicationBound { publication } => publication.published_at(),
            Self::WorldFrameEntity { entry } => entry.frame().published_at(),
            Self::WorldFrameCommitted { frame } => frame.published_at(),
            Self::WorldEntityInvalidated { invalidation } => invalidation.invalidated_at(),
            Self::WorldMotionChecked { check, .. } => check.checked_at(),
            Self::WorldCommandPrepared { prepared_at, .. } => prepared_at,
            Self::JointIntentProposed { proposal } => proposal.proposed_at(),
            Self::JointArrivalStopSubmitted { submitted_at, .. }
            | Self::JointArrivalStopAdmitted { submitted_at, .. } => submitted_at,
            Self::JointStopReserved { stop, .. } => stop.permit().used_at(),
            Self::JointCommandPrepared { command } => command.permit().used_at(),
            Self::SkillPlanProposed { proposed_at, .. } => proposed_at,
            Self::JointFaultStopBound { bound_at, .. }
            | Self::SkillPlanStepBound { bound_at, .. } => bound_at,
            Self::SkillPlanSealed { sealed_at, .. } => sealed_at,
            Self::SkillRunLeaseIssued { issued_at, .. } => issued_at,
            Self::JointCompletionReceived { received_at, .. }
            | Self::SkillRunLeaseRenewed { received_at, .. } => received_at,
            Self::WatchdogHeartbeat { applied_at, .. } => applied_at,
            Self::SkillRunLeaseExpired { detected_at, .. }
            | Self::SkillRunDeadlineReached { detected_at, .. }
            | Self::JointHoldingDeadlineReached { detected_at, .. }
            | Self::JointOwnerFailureDetected { detected_at, .. }
            | Self::DeadlineExceeded { detected_at, .. }
            | Self::EmergencyStopLatched { detected_at, .. }
            | Self::RecordingDegraded { detected_at } => detected_at,
            Self::SkillChildActivated { activated_at, .. } => activated_at,
            Self::SkillChildSettled { settled_at, .. } => settled_at,
            Self::SkillRunCancellationRequested { requested_at, .. }
            | Self::Requested { requested_at, .. }
            | Self::CancellationRequested { requested_at, .. } => requested_at,
            Self::ModelInferenceRequested { input } => input.requested_at(),
            Self::ModelInferenceCompleted { receipt } => receipt.occurred_at(),
            Self::ModelInferenceRejected { rejected_at, .. }
            | Self::AdmissionLeaseExpired { rejected_at, .. } => rejected_at,
            Self::ModelStateInferenceRequested { input } => input.requested_at(),
            Self::ModelStateInferenceCompleted { receipt } => match receipt.outcome() {
                crate::ModelStateTransportOutcome::Completed { completed_at } => completed_at,
                crate::ModelStateTransportOutcome::BackendFailed { occurred_at, .. }
                | crate::ModelStateTransportOutcome::DeadlineMissed { occurred_at }
                | crate::ModelStateTransportOutcome::Unavailable { occurred_at } => occurred_at,
            },
            Self::ModelPolicySelected { selection } => selection.selected_at(),
            Self::ModelFallbackSelected { selection } => selection.selected_at(),
            Self::SkillProgressed { progress } => progress.observed_at(),
            Self::SkillRunTerminal { terminal_at, .. } => terminal_at,
            Self::AuthorityAllowed { evaluation } | Self::AuthorityRejected { evaluation, .. } => {
                evaluation.evaluated_at()
            }
            Self::IntentAllowed { evaluation } | Self::CommandAllowed { evaluation, .. } => {
                evaluation.evaluated_at()
            }
            Self::IntentClamped { finding }
            | Self::IntentRejected { finding }
            | Self::CommandClamped { finding, .. }
            | Self::CommandRejected { finding, .. }
            | Self::CommandInterrupted { finding, .. } => finding.evaluation().evaluated_at(),
            Self::PermitIssued { validity, .. } => validity.issued_at(),
            Self::WatchdogArmed { armed_at, .. } => armed_at,
            Self::WatchdogExpired { handled_at, .. }
            | Self::ResourceLeaseExpired { handled_at, .. } => handled_at,
            Self::PolicyProduced { produced_at, .. } => produced_at,
            Self::FallbackStarted { started_at, .. } => started_at,
            Self::PermitUsed { evidence, .. } => evidence.used_at(),
            Self::Dispatched { dispatched_at, .. } => dispatched_at,
            Self::Acknowledged { acknowledgement } => acknowledgement.acknowledged_at(),
            Self::Observed { observation } => observation.observed_at(),
            Self::GripperObserved { observation } => observation.observed_at(),
            Self::JointObserved { state } => state.observation().observed_at(),
            Self::JointObservationChecked { checked_at, .. } => checked_at,
            Self::JointStopAdmissionRejected { observed_at, .. }
            | Self::JointArrivalStopAdmissionRejected { observed_at, .. }
            | Self::StatePublished { observed_at, .. }
            | Self::WorldEntityPublished { observed_at, .. } => observed_at,
            Self::VerificationCompleted { verified_at, .. }
            | Self::FallbackVerified { verified_at, .. } => verified_at,
            Self::Terminal { receipt } => receipt.recorded_at(),
        }
    }

    const fn embedded_execution_id(self) -> Option<ExecutionId> {
        match self {
            Self::IntentProposed { proposal } => Some(proposal.execution_id()),
            Self::WorldIntentProposed { proposal } => Some(proposal.execution_id()),
            Self::JointIntentProposed { proposal } => Some(proposal.execution_id()),
            Self::JointStopReserved { stop: command, .. }
            | Self::JointCommandPrepared { command } => {
                Some(command.permit().subject().execution_id())
            }
            Self::ModelInferenceRequested { input } => Some(input.execution_id()),
            Self::ModelInferenceCompleted { receipt }
            | Self::ModelInferenceRejected { receipt, .. } => Some(receipt.input().execution_id()),
            Self::ModelStateInferenceRequested { input } => Some(input.execution_id()),
            Self::ModelStateInferenceCompleted { receipt } => Some(receipt.input().execution_id()),
            Self::SkillPlanStepBound { evidence, .. } => Some(evidence.root_execution_id()),
            Self::SkillProgressed { progress } => Some(progress.root_execution_id()),
            Self::PermitIssued { subject, .. } => Some(subject.execution_id()),
            Self::PermitUsed { evidence, .. } => Some(evidence.subject().execution_id()),
            Self::JointCompletionReceived {
                completion: crate::JointDeviceCompletion::Acknowledged(acknowledgement),
                ..
            }
            | Self::Acknowledged { acknowledgement } => Some(acknowledgement.execution_id()),
            Self::Terminal { receipt } => Some(receipt.execution_id()),
            _ => None,
        }
    }
}

/// One typed, causally attributed event in an episode stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExecutionEvent {
    episode_id: EpisodeId,
    event_id: EventId,
    execution_id: ExecutionId,
    payload: ExecutionEventPayload,
    recorded_at: Timestamp,
    sequence: EventSequence,
}

impl ExecutionEvent {
    /// Creates an event after validating evidence time and execution identity.
    ///
    /// # Errors
    ///
    /// Returns [`EventCreationError`] when recording predates its evidence, a
    /// completion reception predates its outcome, deadline detection is early,
    /// those timestamps use different clocks, Stop binding/refusal evidence is incoherent, or an
    /// embedded execution identifier differs from event metadata, or a handoff
    /// report references a future event sequence.
    pub fn new(
        event_id: EventId,
        episode_id: EpisodeId,
        execution_id: ExecutionId,
        sequence: EventSequence,
        recorded_at: Timestamp,
        payload: ExecutionEventPayload,
    ) -> Result<Self, EventCreationError> {
        if let ExecutionEventPayload::WorldFrameCommitted { frame } = payload
            && frame.commit_id() != event_id
        {
            return Err(EventCreationError::InvalidWorldFrameCommit);
        }
        if let ExecutionEventPayload::JointRecordingHandoffFailed { failure } = payload
            && failure.first_local_sequence().get() > sequence.get()
        {
            return Err(EventCreationError::InvalidRecordingHandoff);
        }
        if let ExecutionEventPayload::JointObservationChecked { state, checked_at } = payload {
            checked_at
                .checked_duration_since(state.observation().observed_at())
                .map_err(EventCreationError::InvalidJointCheckTime)?;
        }
        if let ExecutionEventPayload::JointFaultStopBound {
            primary_action_id,
            stop_action_id,
            submitted_at,
            complete_before,
            bound_at,
        } = payload
        {
            if primary_action_id == stop_action_id
                || !complete_before
                    .checked_duration_since(submitted_at)
                    .is_ok_and(|remaining| !remaining.is_zero())
                || bound_at.checked_duration_since(submitted_at).is_err()
            {
                return Err(EventCreationError::InvalidJointStopBinding);
            }
        }
        payload.validate_joint_admission_rejection()?;
        payload.validate_joint_arrival_admission()?;
        if let ExecutionEventPayload::JointHoldingDeadlineReached {
            deadline,
            detected_at,
            ..
        } = payload
        {
            detected_at
                .checked_duration_since(deadline)
                .map_err(EventCreationError::InvalidDeadlineTime)?;
        }
        payload.validate_joint_timeout()?;
        if let ExecutionEventPayload::JointOwnerFailureDetected {
            completion,
            received_at,
            detected_at,
        } = payload
        {
            let occurred_at = match completion {
                crate::JointDeviceCompletion::Acknowledged(_) => {
                    return Err(EventCreationError::InvalidJointOwnerFailure);
                }
                crate::JointDeviceCompletion::Failed { detected_at, .. } => detected_at,
                crate::JointDeviceCompletion::Superseded { superseded_at, .. } => superseded_at,
            };
            received_at
                .checked_duration_since(occurred_at)
                .map_err(EventCreationError::InvalidCompletionTime)?;
            detected_at
                .checked_duration_since(received_at)
                .map_err(EventCreationError::InvalidCompletionTime)?;
        }
        if let ExecutionEventPayload::JointCompletionReceived {
            completion,
            received_at,
        } = payload
        {
            let occurred_at = match completion {
                crate::JointDeviceCompletion::Acknowledged(ack) => ack.acknowledged_at(),
                crate::JointDeviceCompletion::Failed { detected_at, .. } => detected_at,
                crate::JointDeviceCompletion::Superseded { superseded_at, .. } => superseded_at,
            };
            received_at
                .checked_duration_since(occurred_at)
                .map_err(EventCreationError::InvalidCompletionTime)?;
        }
        recorded_at
            .checked_duration_since(payload.authoritative_at())
            .map_err(EventCreationError::InvalidRecordedTime)?;
        if let Some(embedded) = payload.embedded_execution_id() {
            if embedded != execution_id {
                return Err(EventCreationError::ExecutionMismatch {
                    expected: execution_id,
                    actual: embedded,
                });
            }
        }

        Ok(Self {
            episode_id,
            event_id,
            execution_id,
            payload,
            recorded_at,
            sequence,
        })
    }

    /// Returns the stable event identifier.
    #[must_use]
    pub const fn event_id(self) -> EventId {
        self.event_id
    }

    /// Borrows the stable identifier without copying this potentially large event.
    ///
    /// Use this for identity scans over retained evidence; the original by-value
    /// accessor remains available and both expose the same immutable identifier.
    #[must_use]
    pub const fn event_id_ref(&self) -> &EventId {
        &self.event_id
    }

    /// Returns the episode stream that owns this event.
    #[must_use]
    pub const fn episode_id(self) -> EpisodeId {
        self.episode_id
    }

    /// Returns the execution to which this event belongs.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the monotonic position within the episode stream.
    #[must_use]
    pub const fn sequence(self) -> EventSequence {
        self.sequence
    }

    /// Returns when local recording completed.
    #[must_use]
    pub const fn recorded_at(self) -> Timestamp {
        self.recorded_at
    }

    /// Returns the authoritative time carried by this event's typed evidence.
    ///
    /// This may precede [`Self::recorded_at`] because recording can follow the
    /// physical or logical occurrence. Causal replay checks evidence against its
    /// required predecessor as well as the record sequence. Deferred motion
    /// observations and model completions can predate unrelated control events;
    /// this does not permit backdating their causal request/dispatch or later
    /// control decisions.
    #[must_use]
    pub const fn evidence_at(self) -> Timestamp {
        self.payload.authoritative_at()
    }

    /// Returns typed event evidence.
    #[must_use]
    pub const fn payload(self) -> ExecutionEventPayload {
        self.payload
    }

    /// Borrows typed event evidence without copying its potentially large value.
    #[must_use]
    pub const fn payload_ref(&self) -> &ExecutionEventPayload {
        &self.payload
    }

    /// Returns the stable event stage category.
    #[must_use]
    pub const fn kind(self) -> ExecutionEventKind {
        self.payload.kind()
    }
}

/// Failure to construct coherent execution event evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventCreationError {
    /// World frame commit identity differs from its event identity.
    InvalidWorldFrameCommit,
    /// A joint flight times out only while awaiting acknowledgement or observation.
    InvalidJointTimeoutStage,
    /// Joint comparison predates acquisition or changes clock domains.
    InvalidJointCheckTime(TimeError),
    /// An ACK cannot establish an owner-failure supervision cause.
    InvalidJointOwnerFailure,
    /// A joint fault Stop binding has duplicate actions or incoherent admission times.
    InvalidJointStopBinding,
    /// Stop refusal has duplicate action identities or incoherent operation times.
    InvalidJointAdmissionRejection,
    /// Accepted arrival Stop has incoherent decision, entry, deadline or identities.
    InvalidJointArrivalAdmission,
    /// Handoff reason is unsupported or its local-only boundary is in the future.
    InvalidRecordingHandoff,
    /// Deadline detection predates the deadline or changes clock domains.
    InvalidDeadlineTime(TimeError),
    /// Accepted joint completion reception predates its reported outcome or changes clocks.
    InvalidCompletionTime(TimeError),
    /// Event recording time is incomparable with or predates its evidence.
    InvalidRecordedTime(TimeError),
    /// Embedded evidence belongs to another execution.
    ExecutionMismatch {
        /// Execution identifier carried by event metadata.
        expected: ExecutionId,
        /// Execution identifier embedded in the payload.
        actual: ExecutionId,
    },
}

impl fmt::Display for EventCreationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWorldFrameCommit => {
                formatter.write_str("World frame commit event identity mismatch")
            }
            Self::InvalidRecordingHandoff => write!(formatter, "invalid recording handoff report"),
            Self::InvalidJointCheckTime(error) => {
                write!(formatter, "invalid joint comparison time: {error}")
            }
            Self::InvalidJointTimeoutStage => write!(formatter, "invalid joint timeout stage"),
            Self::InvalidJointOwnerFailure => {
                write!(formatter, "ACK cannot establish joint owner failure")
            }
            Self::InvalidJointArrivalAdmission => {
                write!(formatter, "invalid joint arrival admission")
            }
            Self::InvalidJointAdmissionRejection => {
                write!(formatter, "invalid joint Stop admission refusal")
            }
            Self::InvalidJointStopBinding => write!(formatter, "invalid joint fault Stop binding"),
            Self::InvalidDeadlineTime(error) => write!(formatter, "invalid deadline time: {error}"),
            Self::InvalidCompletionTime(error) => {
                write!(formatter, "invalid joint completion time: {error}")
            }
            Self::InvalidRecordedTime(error) => write!(formatter, "invalid event time: {error}"),
            Self::ExecutionMismatch { expected, actual } => write!(
                formatter,
                "event execution mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl Error for EventCreationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidJointCheckTime(error)
            | Self::InvalidDeadlineTime(error)
            | Self::InvalidCompletionTime(error)
            | Self::InvalidRecordedTime(error) => Some(error),
            Self::InvalidWorldFrameCommit
            | Self::InvalidJointTimeoutStage
            | Self::InvalidJointOwnerFailure
            | Self::InvalidJointStopBinding
            | Self::InvalidJointAdmissionRejection
            | Self::InvalidJointArrivalAdmission
            | Self::InvalidRecordingHandoff
            | Self::ExecutionMismatch { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClockDomain, InferenceId, ModelId, ModelRevision, ModelStateInput, StateFieldId,
        StateFieldLineage, StateViewBinding, StateViewLineage,
    };

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    #[test]
    fn test_sequence_checked_next_rejects_overflow() {
        assert_eq!(
            EventSequence::new(u64::MAX).checked_next(),
            Err(EventSequenceError::Overflow)
        );
    }

    #[test]
    fn test_event_preserves_metadata_and_typed_kind() {
        let event = ExecutionEvent::new(
            EventId::from_u128(1),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::FIRST,
            time(11),
            ExecutionEventPayload::Requested {
                intent_id: IntentId::from_u128(4),
                principal_id: PrincipalId::from_u128(5),
                capability_id: CapabilityId::from_u128(6),
                device_id: DeviceId::from_u128(7),
                requested_at: time(10),
            },
        )
        .expect("recording follows request evidence");

        let borrow_id: fn(&ExecutionEvent) -> &EventId = ExecutionEvent::event_id_ref;
        assert_eq!(*borrow_id(&event), event.event_id());
        assert_eq!(*event.event_id_ref(), EventId::from_u128(1));
        assert_eq!(event.sequence(), EventSequence::FIRST);
        assert_eq!(event.kind(), ExecutionEventKind::Requested);
        assert_eq!(event.evidence_at(), time(10));
        assert_eq!(event.recorded_at(), time(11));
    }

    #[test]
    fn test_event_rejects_recording_before_evidence() {
        let result = ExecutionEvent::new(
            EventId::from_u128(1),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::FIRST,
            time(9),
            ExecutionEventPayload::Requested {
                intent_id: IntentId::from_u128(4),
                principal_id: PrincipalId::from_u128(5),
                capability_id: CapabilityId::from_u128(6),
                device_id: DeviceId::from_u128(7),
                requested_at: time(10),
            },
        );

        assert!(matches!(
            result,
            Err(EventCreationError::InvalidRecordedTime(
                TimeError::BeforeStart { .. }
            ))
        ));
    }

    #[test]
    fn test_event_rejects_recording_in_another_clock_domain() {
        let result = ExecutionEvent::new(
            EventId::from_u128(1),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::FIRST,
            Timestamp::from_nanos(
                ClockDomain::simulation(1).expect("clock identity is non-zero"),
                10,
            ),
            ExecutionEventPayload::Requested {
                intent_id: IntentId::from_u128(4),
                principal_id: PrincipalId::from_u128(5),
                capability_id: CapabilityId::from_u128(6),
                device_id: DeviceId::from_u128(7),
                requested_at: time(10),
            },
        );

        assert_eq!(
            result,
            Err(EventCreationError::InvalidRecordedTime(
                TimeError::ClockDomainMismatch {
                    start: ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                    end: ClockDomain::simulation(1).expect("clock identity is non-zero"),
                }
            ))
        );
    }

    #[test]
    fn test_model_state_events_preserve_causal_metadata() {
        let at = time(20);
        let binding = StateViewBinding::new(StateViewLineage::new(
            at,
            [StateFieldLineage::new(
                StateFieldId::from_u128(10),
                StateSourceId::from_u128(11),
                StateVersion::new(1),
                time(10),
                time(80),
            )],
        ))
        .expect("state binding is coherent");
        let input = ModelStateInput::new(
            ModelId::from_u128(12),
            ModelRevision::new(1).expect("model revision is non-zero"),
            InferenceId::from_u128(13),
            ExecutionId::from_u128(3),
            at,
            time(80),
            binding,
        )
        .expect("model input is coherent");
        let transport = ModelStateTransportInput::from_input(input)
            .expect("transport input fits bounded lineage");
        let receipt = ModelStateTransportReceipt::completed(transport, time(30))
            .expect("completion is inside deadline");
        let requested = ExecutionEvent::new(
            EventId::from_u128(14),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::FIRST,
            at,
            ExecutionEventPayload::ModelStateInferenceRequested { input: transport },
        )
        .expect("request event is coherent");
        let completed = ExecutionEvent::new(
            EventId::from_u128(15),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::new(1),
            time(30),
            ExecutionEventPayload::ModelStateInferenceCompleted { receipt },
        )
        .expect("result event is coherent");

        assert_eq!(
            requested.kind(),
            ExecutionEventKind::ModelStateInferenceRequested
        );
        assert_eq!(requested.evidence_at(), at);
        assert_eq!(requested.execution_id(), transport.execution_id());
        assert_eq!(
            completed.kind(),
            ExecutionEventKind::ModelStateInferenceCompleted
        );
        assert_eq!(completed.evidence_at(), time(30));
        assert_eq!(completed.execution_id(), transport.execution_id());
    }

    #[test]
    fn stop_refusal_requires_distinct_actions_future_deadline_and_post_return_sample() {
        let make = |primary, deadline, observed| {
            ExecutionEvent::new(
                EventId::from_u128(1),
                EpisodeId::from_u128(2),
                ExecutionId::from_u128(3),
                EventSequence::FIRST,
                time(40),
                ExecutionEventPayload::JointStopAdmissionRejected {
                    primary_action_id: ActionId::from_u128(primary),
                    stop_action_id: ActionId::from_u128(11),
                    attempted_at: time(10),
                    complete_before: deadline,
                    observed_at: observed,
                },
            )
        };
        let event = make(10, time(30), time(13)).expect("coherent refusal");
        assert_eq!(event.kind(), ExecutionEventKind::JointStopAdmissionRejected);
        assert_eq!(event.evidence_at(), time(13));
        let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 13);
        for result in [
            make(11, time(30), time(13)),
            make(10, time(10), time(13)),
            make(10, time(30), time(9)),
            make(10, time(30), foreign),
        ] {
            assert_eq!(
                result,
                Err(EventCreationError::InvalidJointAdmissionRejection)
            );
        }
        assert!(matches!(
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                time(12),
                event.payload()
            ),
            Err(EventCreationError::InvalidRecordedTime(_))
        ));
    }
    #[test]
    fn arrival_refusal_validates_selection_entry_and_observation_without_a_stop_claim() {
        let make = |selected, attempted, deadline, observed| {
            ExecutionEvent::new(
                EventId::from_u128(1),
                EpisodeId::from_u128(2),
                ExecutionId::from_u128(3),
                EventSequence::FIRST,
                time(40),
                ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                    primary_action_id: ActionId::from_u128(10),
                    stop_action_id: ActionId::from_u128(11),
                    selected_at: selected,
                    attempted_at: attempted,
                    complete_before: deadline,
                    observed_at: observed,
                },
            )
        };
        let event = make(time(9), time(10), time(30), time(13)).expect("coherent refusal");
        assert_eq!(
            event.kind(),
            ExecutionEventKind::JointArrivalStopAdmissionRejected
        );
        assert_eq!(event.evidence_at(), time(13));
        let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 9);
        for result in [
            make(time(11), time(10), time(30), time(13)),
            make(foreign, time(10), time(30), time(13)),
            make(time(9), time(10), time(10), time(13)),
            make(time(9), time(10), time(30), time(9)),
        ] {
            assert_eq!(
                result,
                Err(EventCreationError::InvalidJointAdmissionRejection)
            );
        }
        assert!(matches!(
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                time(12),
                event.payload()
            ),
            Err(EventCreationError::InvalidRecordedTime(_))
        ));
    }
    #[test]
    fn admitted_arrival_keeps_selection_separate_from_owner_entry() {
        let make = |selected, entry, deadline| {
            ExecutionEvent::new(
                EventId::from_u128(1),
                EpisodeId::from_u128(2),
                ExecutionId::from_u128(3),
                EventSequence::FIRST,
                time(40),
                ExecutionEventPayload::JointArrivalStopAdmitted {
                    primary_action_id: ActionId::from_u128(10),
                    stop_action_id: ActionId::from_u128(11),
                    selected_at: selected,
                    submitted_at: entry,
                    complete_before: deadline,
                },
            )
        };
        let event = make(time(10), time(15), time(30)).expect("valid delayed admission");
        assert_eq!(event.kind(), ExecutionEventKind::JointArrivalStopAdmitted);
        assert_eq!(event.evidence_at(), time(15));
        let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 10);
        for result in [
            make(time(16), time(15), time(30)),
            make(foreign, time(15), time(30)),
            make(time(10), time(15), time(15)),
        ] {
            assert_eq!(
                result,
                Err(EventCreationError::InvalidJointArrivalAdmission)
            );
        }
        assert!(matches!(
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                time(14),
                event.payload()
            ),
            Err(EventCreationError::InvalidRecordedTime(_))
        ));
    }
}

/// Nonblocking, single-owner handoff of one execution's ordered event history.
///
/// Implementations preallocate in setup. Submission, failure checks and drop must
/// not wait, perform I/O, allocate, retry, or invoke unbounded work. Failure is
/// latched and prohibits sealing; queued admission never proves persistence.
/// Implementations validate source count and identity. Finish consumes the
/// handle outside control; a separate worker result establishes durability.
pub trait ExecutionEventSink: fmt::Debug + Send {
    /// Dedicated episode accepted by this sink.
    fn episode_id(&self) -> EpisodeId;
    /// Dedicated execution accepted by this sink.
    fn execution_id(&self) -> ExecutionId;
    /// Reports any latched loss or worker failure with bounded work.
    fn is_failed(&self) -> bool;
    /// Attempts one handoff; source count is the event sequence plus one.
    /// # Errors
    /// Any rejection latches failure, including full queues and invalid counts.
    fn try_record(
        &mut self,
        event: &ExecutionEvent,
        source_count: u64,
    ) -> Result<(), ExecutionEventRecordingError>;
    /// Requests sealing after every accepted event; returns before persistence.
    /// # Errors
    /// Rejects prior loss or a final count differing from the source history.
    fn finish(self: Box<Self>, source_count: u64) -> Result<(), ExecutionEventRecordingError>;
}

/// Reason a bounded event handoff cannot claim a complete history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionEventRecordingError {
    /// Source count is not contiguous or does not match the final history.
    SourceCount,
    /// An event or owner does not match the dedicated sink identities.
    Identity,
    /// The fixed segment capacity is exhausted.
    Capacity,
    /// The bounded handoff queue is full.
    Full,
    /// The worker failed, was abandoned, or the stream was already closed.
    Closed,
}

/// Preserved external Full/Closed handoff failure reported for offline capture.
/// The boundary denotes local retention, never storage persistence. Report time
/// does not infer when the queue originally failed or returned its error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingHandoffFailure {
    reason: ExecutionEventRecordingError,
    first_local_sequence: EventSequence,
    reported_at: Timestamp,
}
impl RecordingHandoffFailure {
    /// Constructs a report from the trusted capture owner's preserved facts.
    /// # Errors
    /// Rejects reasons other than Full/Closed; event construction checks the boundary.
    pub fn new(
        reason: ExecutionEventRecordingError,
        first_local_sequence: EventSequence,
        reported_at: Timestamp,
    ) -> Result<Self, EventCreationError> {
        if !matches!(
            reason,
            ExecutionEventRecordingError::Full | ExecutionEventRecordingError::Closed
        ) {
            return Err(EventCreationError::InvalidRecordingHandoff);
        }
        Ok(Self {
            reason,
            first_local_sequence,
            reported_at,
        })
    }
    /// Returns the preserved original handoff reason.
    #[must_use]
    pub const fn reason(self) -> ExecutionEventRecordingError {
        self.reason
    }
    /// Returns the first event not accepted by the external handoff.
    #[must_use]
    pub const fn first_local_sequence(self) -> EventSequence {
        self.first_local_sequence
    }
    /// Returns the actual report time supplied by the trusted caller outside control.
    #[must_use]
    pub const fn reported_at(self) -> Timestamp {
        self.reported_at
    }
}
impl fmt::Display for ExecutionEventRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "event recording rejected: {self:?}")
    }
}
impl Error for ExecutionEventRecordingError {}
