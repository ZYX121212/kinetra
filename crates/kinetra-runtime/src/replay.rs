use std::{collections::HashSet, error::Error, fmt};

use kinetra_core::{
    ActionId, AuthorityId, CancellationReason, CapabilityAvailability, CapabilityId,
    CapabilityStatus, DeviceId, EpisodeId, EventId, EventSequence, ExecutionEvent,
    ExecutionEventKind, ExecutionEventPayload, ExecutionFailureReason, ExecutionId, ExecutionStage,
    ExecutionTermination, IntentId, IntentProposal, InvocationId, ModelInferenceOutcome,
    ModelInferenceRejectionReason, ModelLineageField, ModelStateTransportInput,
    ModelStateTransportReceipt, MotionIntent, MotionModelInput, MotionModelReceipt, OrphanBehavior,
    PermitScope, PermitStateEvidence, PermitSubject, PermitValidity, PrincipalId, ResourceLease,
    SafetyEvaluation, SafetyFinding, SessionId, SkillId, SkillRevision, StateSourceId,
    StateVersion, TimeError, Timestamp, VerificationConclusion,
};

use crate::EventLoss;

mod deployment;
mod trigger;
mod world_motion;
mod world_projection;

pub use deployment::{DeploymentReplayError, DeploymentReplaySummary};
pub use world_motion::{
    CalibrationHistoryReplayError, CalibrationSourceHistory, MAX_WORLD_CATALOG_REPLAY_EVENTS,
    WorldCatalogReplay, WorldCatalogReplayError, WorldHistoryReplayError, WorldReplayConfig,
    WorldReplayViolation, WorldSourceHistory,
};
pub use world_projection::VisualWorldReplayError;

/// Reconstructed causal phase of one execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplayPhase {
    /// No event for the execution has been observed.
    Start,
    /// A skill invocation reserved its causal identities.
    SkillInvoked,
    /// Fresh capability evidence permits the skill transformation.
    CapabilityEvaluated,
    /// One typed proposal was bound to the invocation.
    IntentProposed,
    /// A typed intent request was recorded.
    Requested,
    /// Authority allowed the request.
    AuthorityAllowed,
    /// Intent safety permitted an original or clamped intent.
    IntentPermitted,
    /// A finite-use permit was issued.
    PermitIssued,
    /// A policy candidate was produced.
    CandidateProduced,
    /// Command safety allowed an original or clamped action.
    CommandApproved,
    /// A finite permit use was consumed.
    PermitUsed,
    /// The action was dispatched.
    Dispatched,
    /// The device acknowledged the action.
    Acknowledged,
    /// Physical state was observed.
    Observed,
    /// A joint command failed, was superseded or timed out; recovery evidence is incomplete.
    JointCompletionEnded,
    /// Holding supervision interrupted execution; no Stop has yet been bound.
    JointHoldingExpired,
    /// Authorized joint cancellation awaits exact Stop binding.
    JointCancellationRequested,
    /// Joint session expiry awaits exact independent Stop binding.
    JointSessionExpired,
    /// An exact accepted owner failure awaits independent Stop binding.
    JointOwnerFailureDetected,
    /// An exact joint completion timeout awaits independent Stop binding.
    JointCompletionExpired,
    /// Capture degradation awaits exact independent or adopted Stop binding.
    JointRecordingDegraded,
    /// A rejection or interruption awaits matching terminal evidence.
    TerminationPending,
    /// A runtime-generated bounded fallback awaits command-safety approval.
    FallbackStarted,
    /// Outcome verification completed.
    Completed,
    /// A failed, interrupted, or cancelled terminal receipt was recorded.
    Terminal,
}

/// Identifier field whose replay evidence did not match earlier causality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplayEvidenceField {
    /// Episode stream identifier.
    Episode,
    /// Skill invocation identifier.
    Invocation,
    /// Selected skill identifier.
    Skill,
    /// Selected skill revision.
    SkillRevision,
    /// Intent identifier.
    Intent,
    /// Principal identifier.
    Principal,
    /// Authority decision identifier.
    Authority,
    /// Capability identifier.
    Capability,
    /// Device identifier.
    Device,
    /// Candidate and dispatched action identifier.
    Action,
    /// Owning execution session identifier.
    Session,
    /// Policy and command-safety state owner.
    StateSource,
    /// Policy and command-safety state version.
    StateVersion,
}

/// Permit contract component contradicted by a recorded finite use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplayPermitField {
    /// Capability, device, or orphan-behavior scope.
    Scope,
    /// Issuance, expiry, or finite-use limit.
    Validity,
    /// Intent-safety state lineage retained at issuance.
    IntentSafetyEvidence,
    /// Command-safety evidence immediately preceding permit use.
    CommandSafetyEvidence,
    /// Finite resource lease carried by permit-use evidence.
    ResourceLease,
}

/// Model-specific causal contradiction detected inside an execution stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelReplayViolation {
    /// A second request appeared before the prior request joined policy output.
    DuplicateRequest,
    /// A second heterogeneous model-state request appeared in the stream.
    DuplicateStateRequest,
    /// Inference evidence appeared without a retained request.
    MissingRequest,
    /// Receipt input differed without a matching lineage rejection.
    ReceiptInputMismatch,
    /// A heterogeneous model-state result appeared without its exact request.
    MissingStateRequest,
    /// A heterogeneous model-state result appeared more than once.
    DuplicateStateReceipt,
    /// A heterogeneous model-state result did not join its exact request.
    StateReceiptInputMismatch,
    /// A completion event did not carry an eligible completed outcome.
    CompletionOutcomeMismatch,
    /// The recorded rejection cause did not follow from retained evidence.
    RejectionReasonMismatch,
    /// Selection appeared without the required completed or rejected receipt.
    MissingReceipt,
    /// Selection identity, policy, action, or state lineage was substituted.
    SelectionMismatch,
    /// `PolicyProduced` did not exactly join the preceding model selection.
    PolicyJoinMismatch,
}

/// Validated causal reconstruction summary for one execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaySummary {
    recording_handoff_failure: Option<kinetra_core::RecordingHandoffFailure>,
    conclusion: Option<VerificationConclusion>,
    events_replayed: usize,
    execution_id: ExecutionId,
    phase: ReplayPhase,
    termination: Option<ExecutionTermination>,
}

impl ReplaySummary {
    /// Returns preserved offline handoff diagnostics independently of physical outcome.
    #[must_use]
    pub const fn recording_handoff_failure(self) -> Option<kinetra_core::RecordingHandoffFailure> {
        self.recording_handoff_failure
    }
    /// Returns the reconstructed execution identifier.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns how many events for this execution were applied.
    #[must_use]
    pub const fn events_replayed(self) -> usize {
        self.events_replayed
    }

    /// Returns the latest reconstructed causal phase.
    #[must_use]
    pub const fn phase(self) -> ReplayPhase {
        self.phase
    }

    /// Returns verified or mismatched completion when present.
    #[must_use]
    pub const fn conclusion(self) -> Option<VerificationConclusion> {
        self.conclusion
    }

    /// Returns failed, interrupted, or cancelled terminal evidence when present.
    #[must_use]
    pub const fn termination(self) -> Option<ExecutionTermination> {
        self.termination
    }
}

/// Independently supplied commissioned joint verification and supervision budgets.
/// The event stream cannot choose these values to validate its own deadlines.
#[derive(Debug, Clone, Copy)]
pub struct JointReplayConfig {
    verifier: crate::JointVerifier,
    maximum_hold: std::time::Duration,
    stop_budget: std::time::Duration,
}
impl JointReplayConfig {
    /// Binds measured-outcome configuration to nonzero holding and Stop budgets.
    /// # Errors
    /// Rejects zero budgets. Timestamp overflow is checked against actual evidence during replay.
    pub fn new(
        verifier: crate::JointVerifier,
        maximum_hold: std::time::Duration,
        stop_budget: std::time::Duration,
    ) -> Result<Self, ReplayError> {
        if maximum_hold.is_zero() || stop_budget.is_zero() {
            return Err(ReplayError::JointTimingContract);
        }
        Ok(Self {
            verifier,
            maximum_hold,
            stop_budget,
        })
    }
}

/// Validator and state-machine replay for typed episode events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalReplay;

impl CausalReplay {
    /// Validates one complete episode stream and reconstructs one execution.
    ///
    /// Events from other executions may be interleaved; global episode sequence,
    /// time, and unique event IDs are still validated before filtering.
    ///
    /// # Errors
    ///
    /// Returns [`ReplayError`] for retained-data loss, stream corruption,
    /// evidence mismatch, illegal execution transitions, or a missing target
    /// execution.
    pub fn replay<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        Self::replay_with_stream_end(
            execution_id,
            events,
            loss,
            ReplayStreamEnd::Complete,
            None,
            None,
            None,
        )
    }

    /// Validates a retained event prefix whose worker disappeared before terminal proof.
    ///
    /// A valid prefix still returns [`ReplayError::EvidenceInterruptedByWorkerLoss`].
    /// Corrupt, contradictory, or locally lossy evidence returns its more specific
    /// validation error first. This entry point can therefore validate what is known
    /// without manufacturing a terminal execution result from an incomplete stream.
    ///
    /// # Errors
    ///
    /// Returns [`ReplayError`] for retained-data loss, stream corruption, evidence
    /// mismatch, or the expected worker-loss interruption after a valid prefix.
    pub fn replay_interrupted_by_worker_loss<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        Self::replay_with_stream_end(
            execution_id,
            events,
            loss,
            ReplayStreamEnd::InterruptedByWorkerLoss,
            None,
            None,
            None,
        )
    }

    /// Replays joint outcomes using independently supplied commissioned limits.
    ///
    /// Recomputes the recorded verification from the retained ACK, state and
    /// original target. The log cannot choose its own tolerances. Successful
    /// arrival requires an explicit Stop, fresh feedback and matching lineage.
    /// This offline operation does not access a device or establish a dwell interval.
    /// Arrival Stop submission additionally requires [`Self::replay_joint_with_timing`].
    ///
    /// # Errors
    /// Rejects non-joint streams, missing or contradictory outcome evidence and
    /// all stream/causal violations checked by [`Self::replay`].
    pub fn replay_joint<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
        verifier: crate::JointVerifier,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        Self::replay_with_stream_end(
            execution_id,
            events,
            loss,
            ReplayStreamEnd::Complete,
            Some(verifier),
            None,
            None,
        )
    }

    /// Reconstructs joint arrival outcomes and exact Stop completion budgets.
    /// Qualified outcomes require explicit `JointCompletionReceived` reception
    /// and `JointObservationChecked` comparison times. Observation-stage joint
    /// timeout also requires actual ACK reception strictly before its deadline.
    /// Legacy observations and
    /// ACK-only evidence remain readable prefixes, not qualified outcomes.
    /// Holding starts at the primary command-safety evaluation; lease renewal
    /// cannot reset it. Arrival Stop deadline must equal the earliest of its
    /// budget, original holding/proposal deadline and current recorded lease.
    /// # Errors
    /// Rejects missing lease/command evidence, invalid arithmetic and timing,
    /// as well as stream or measured-outcome violations.
    pub fn replay_joint_with_timing<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
        config: JointReplayConfig,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        Self::replay_with_stream_end(
            execution_id,
            events,
            loss,
            ReplayStreamEnd::Complete,
            Some(config.verifier),
            Some(config),
            None,
        )
    }

    fn replay_with_stream_end<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
        stream_end: ReplayStreamEnd,
        joint_verifier: Option<crate::JointVerifier>,
        joint_timing: Option<JointReplayConfig>,
        world_config: Option<&WorldReplayConfig>,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        if let Some(loss) = loss {
            return Err(ReplayError::IncompleteHistory(loss));
        }

        let mut episode_id = None;
        let mut event_ids = HashSet::new();
        let mut expected_sequence = EventSequence::FIRST;
        let mut last_recorded_at = None;
        let mut stream_events = 0_usize;
        let mut machine = ReplayMachine::new(execution_id);
        machine.joint_verifier = joint_verifier;
        machine.joint_timing = joint_timing;
        machine.world_config = world_config.copied();

        for event in events {
            stream_events += 1;
            validate_episode(event, &mut episode_id)?;
            if event.sequence() != expected_sequence {
                return Err(ReplayError::SequenceGap {
                    expected: expected_sequence,
                    actual: event.sequence(),
                });
            }
            expected_sequence = expected_sequence
                .checked_next()
                .map_err(|_| ReplayError::SequenceOverflow)?;
            if !event_ids.insert(event.event_id()) {
                return Err(ReplayError::DuplicateEventId(event.event_id()));
            }
            if let Some(previous) = last_recorded_at {
                event
                    .recorded_at()
                    .checked_duration_since(previous)
                    .map_err(ReplayError::InvalidStreamTime)?;
            }
            last_recorded_at = Some(event.recorded_at());

            if event.execution_id() == execution_id {
                machine.apply(event)?;
            }
        }

        if stream_events == 0 {
            return Err(ReplayError::EmptyStream);
        }
        if joint_verifier.is_some()
            && machine
                .semantic
                .as_ref()
                .is_none_or(|semantic| semantic.joint_proposal.is_none())
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        if world_config.is_some() && machine.world.is_none() {
            return Err(ReplayError::WorldEvidence(
                WorldReplayViolation::MissingProposal,
            ));
        }
        let summary = machine.finish()?;
        if stream_end == ReplayStreamEnd::InterruptedByWorkerLoss {
            return Err(ReplayError::EvidenceInterruptedByWorkerLoss);
        }
        Ok(summary)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReplayStreamEnd {
    Complete,
    InterruptedByWorkerLoss,
}

#[derive(Debug, Clone, Copy)]
struct ReplayContext {
    requested_at: Timestamp,
    capability: CapabilityId,
    device: DeviceId,
    intent: IntentId,
    principal: PrincipalId,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SemanticReplayContext {
    availability: Option<CapabilityAvailability>,
    capability: CapabilityId,
    deadline: Timestamp,
    intent: IntentId,
    invocation: InvocationId,
    principal: PrincipalId,
    proposal: Option<IntentProposal<MotionIntent>>,
    joint_proposal: Option<IntentProposal<kinetra_core::JointIntent>>,
    revision: SkillRevision,
    session: SessionId,
    skill: SkillId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReplaySafetyEvidence {
    evaluation: SafetyEvaluation,
    finding: Option<SafetyFinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReplayPermit {
    evidence: PermitStateEvidence,
    remaining_uses: u32,
    resource_lease: Option<ResourceLease>,
    scope: PermitScope,
    validity: PermitValidity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingTermination {
    SkillFailed,
    CapabilityUnavailable,
    AuthorityRejected,
    IntentRejected,
    CommandRejected,
    CommandInterrupted,
    PolicyFailure,
    WorldPrecondition(ExecutionStage),
    JointOwnerFailure,
    WatchdogExpired,
    ResourceLeaseExpired,
    DeadlineExceeded(ExecutionStage),
    EmergencyStop,
    Cancellation(CancellationReason),
    RecordingDegraded,
    PermitReserve,
    FallbackFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingTerminalMatch {
    Cause,
    LaterFallbackFailure,
    Mismatch,
}

#[derive(Debug, Clone, Copy)]
struct JointDeferredPrimary {
    command: kinetra_core::JointCommandEvidence,
    completion_seen: bool,
    dispatched_at: Option<Timestamp>,
}

#[derive(Debug)]
struct ReplayMachine {
    world_config: Option<WorldReplayConfig>,
    world_publication: Option<kinetra_core::WorldModelPublication>,
    world_visual_publication: Option<kinetra_core::WorldVisualPublication>,
    pending_visual_pair: Option<kinetra_core::WorldMotionCheck>,
    world: Option<world_motion::WorldReplayState>,
    joint_preparation_last_sequence: Option<kinetra_core::EventSequence>,
    recording_handoff_failure: Option<kinetra_core::RecordingHandoffFailure>,
    authority_id: Option<AuthorityId>,
    authority_evaluation: Option<kinetra_core::AuthorityEvaluation>,
    acknowledged_at: Option<Timestamp>,
    candidate_action: Option<ActionId>,
    candidate_state: Option<(StateSourceId, StateVersion)>,
    command_evidence: Option<ReplaySafetyEvidence>,
    conclusion: Option<VerificationConclusion>,
    context: Option<ReplayContext>,
    dispatched_at: Option<Timestamp>,
    events_replayed: usize,
    execution_id: ExecutionId,
    fallback_active: bool,
    intent_evidence: Option<ReplaySafetyEvidence>,
    last_evidence_at: Option<Timestamp>,
    model: ModelReplayContext,
    pending: Option<PendingTermination>,
    pending_occurred_at: Option<Timestamp>,
    permit_used_at: Option<Timestamp>,
    permitted_action: Option<kinetra_core::PermittedActionEvidence>,
    joint_command: Option<kinetra_core::JointCommandEvidence>,
    joint_stop: Option<(
        kinetra_core::PermittedActionEvidence,
        kinetra_core::JointCommandEvidence,
    )>,
    joint_verifier: Option<crate::JointVerifier>,
    joint_state: Option<kinetra_core::JointState>,
    joint_timing: Option<JointReplayConfig>,
    joint_stop_admission: Option<(Timestamp, Timestamp)>,
    joint_stop_goal: Option<crate::JointVerificationGoal>,
    joint_ack: Option<kinetra_core::DeviceDispatchAck>,
    joint_ack_received_at: Option<Timestamp>,
    joint_checked_at: Option<Timestamp>,
    joint_owner_failure: Option<(kinetra_core::JointDeviceCompletion, Timestamp)>,
    joint_fault_at: Option<Timestamp>,
    joint_fault_phase: Option<ReplayPhase>,
    joint_stop_timeout: Option<ExecutionStage>,
    joint_stop_failure: Option<(ExecutionStage, Timestamp)>,
    joint_late_completion_seen: bool,
    joint_timeout_required: bool,
    joint_deferred_primary: Option<JointDeferredPrimary>,
    permit: Option<ReplayPermit>,
    phase: ReplayPhase,
    semantic: Option<SemanticReplayContext>,
    termination: Option<ExecutionTermination>,
    watchdog_heartbeat_at: Option<Timestamp>,
    watchdog_session: Option<SessionId>,
    watchdog_valid_until: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy)]
struct ModelReplayContext {
    input: Option<MotionModelInput>,
    receipt: Option<MotionModelReceipt>,
    state_input: Option<ModelStateTransportInput>,
    state_receipt: Option<ModelStateTransportReceipt>,
    rejection: Option<ModelInferenceRejectionReason>,
    selection: Option<(
        ActionId,
        kinetra_core::PolicyId,
        StateSourceId,
        StateVersion,
    )>,
}

impl ModelReplayContext {
    const fn new() -> Self {
        Self {
            input: None,
            receipt: None,
            state_input: None,
            state_receipt: None,
            rejection: None,
            selection: None,
        }
    }

    fn clear(&mut self) {
        *self = Self::new();
    }
}

impl ReplayMachine {
    const fn new(execution_id: ExecutionId) -> Self {
        Self {
            world_config: None,
            world_publication: None,
            world_visual_publication: None,
            pending_visual_pair: None,
            world: None,
            authority_id: None,
            joint_preparation_last_sequence: None,
            recording_handoff_failure: None,
            authority_evaluation: None,
            acknowledged_at: None,
            candidate_action: None,
            candidate_state: None,
            command_evidence: None,
            conclusion: None,
            context: None,
            dispatched_at: None,
            events_replayed: 0,
            execution_id,
            fallback_active: false,
            intent_evidence: None,
            last_evidence_at: None,
            model: ModelReplayContext::new(),
            pending: None,
            pending_occurred_at: None,
            permit_used_at: None,
            permitted_action: None,
            joint_command: None,
            joint_stop: None,
            joint_verifier: None,
            joint_state: None,
            joint_timing: None,
            joint_stop_admission: None,
            joint_stop_goal: None,
            joint_ack: None,
            joint_ack_received_at: None,
            joint_checked_at: None,
            joint_owner_failure: None,
            joint_fault_at: None,
            joint_fault_phase: None,
            joint_stop_timeout: None,
            joint_stop_failure: None,
            joint_late_completion_seen: false,
            joint_timeout_required: false,
            joint_deferred_primary: None,
            permit: None,
            phase: ReplayPhase::Start,
            semantic: None,
            termination: None,
            watchdog_heartbeat_at: None,
            watchdog_session: None,
            watchdog_valid_until: None,
        }
    }

    fn apply_handoff_report(&mut self, event: &ExecutionEvent) -> Result<bool, ReplayError> {
        let kind = event.kind();
        let payload = event.payload_ref();
        if matches!(payload, ExecutionEventPayload::JointStopReserved { .. }) {
            self.joint_preparation_last_sequence = Some(event.sequence());
        }
        if self.recording_handoff_failure.is_some() {
            return Err(self.invalid_transition(kind));
        }
        if let ExecutionEventPayload::JointRecordingHandoffFailed { failure } = payload {
            if self
                .joint_preparation_last_sequence
                .is_none_or(|s| failure.first_local_sequence().get() <= s.get())
                || self.phase != ReplayPhase::Terminal
                || self.recording_handoff_failure.is_some()
                || self.termination.is_none()
                || self.semantic.is_none_or(|s| s.joint_proposal.is_none())
            {
                return Err(self.invalid_transition(kind));
            }
            self.recording_handoff_failure = Some(*failure);
            return Ok(true);
        }
        Ok(false)
    }

    fn apply(&mut self, event: &ExecutionEvent) -> Result<(), ReplayError> {
        let evidence_at = event.evidence_at();
        let previous_evidence_at = self.last_evidence_at;
        if let Some(previous) = previous_evidence_at {
            match evidence_at.checked_duration_since(previous) {
                Ok(_) => self.last_evidence_at = Some(evidence_at),
                Err(TimeError::BeforeStart { .. })
                    if matches!(
                        event.payload_ref(),
                        ExecutionEventPayload::Observed { .. }
                            | ExecutionEventPayload::GripperObserved { .. }
                            | ExecutionEventPayload::JointObserved { .. }
                            | ExecutionEventPayload::JointCommandPrepared { .. }
                            | ExecutionEventPayload::JointStopReserved { .. }
                            | ExecutionEventPayload::AuthorityAllowed { .. }
                            | ExecutionEventPayload::ModelInferenceCompleted { .. }
                    ) || (self
                        .semantic
                        .is_some_and(|semantic| semantic.joint_proposal.is_some())
                        && matches!(
                            event.payload_ref(),
                            ExecutionEventPayload::Dispatched { .. }
                                | ExecutionEventPayload::Acknowledged { .. }
                                | ExecutionEventPayload::VerificationCompleted { .. }
                                | ExecutionEventPayload::FallbackVerified { .. }
                        ))
                        || (self.joint_fault_at.is_some()
                            && matches!(
                                event.payload_ref(),
                                ExecutionEventPayload::DeadlineExceeded { .. }
                            )) =>
                {
                    // Deferred evidence may predate an unrelated heartbeat or
                    // cancellation. Its phase handler still validates the exact
                    // causal predecessor (device ACK, permit use or inference request).
                    // Preissued authority is checked against request validity.
                    // Keep the high-water mark for later control events.
                }
                Err(error) => return Err(ReplayError::InvalidEvidenceTime(error)),
            }
        } else {
            self.last_evidence_at = Some(evidence_at);
        }
        self.events_replayed += 1;
        let kind = event.kind();
        let payload = event.payload_ref();
        if self.apply_world_evidence(payload)? {
            return Ok(());
        }
        if self.apply_handoff_report(event)? {
            return Ok(());
        }
        if self.apply_joint_fault_evidence(kind, payload)? {
            return Ok(());
        }
        if self.apply_joint_interruption(payload)? {
            return Ok(());
        }
        if let ExecutionEventPayload::Terminal { receipt } = payload {
            return self.apply_terminal(kind, *receipt, previous_evidence_at);
        }
        if self.apply_runtime_trigger(kind, payload)? {
            return Ok(());
        }
        if matches!(payload, ExecutionEventPayload::FallbackStarted { .. }) {
            return self.apply_fallback_started(kind, payload);
        }
        if matches!(
            payload,
            ExecutionEventPayload::ModelInferenceRequested { .. }
                | ExecutionEventPayload::ModelInferenceCompleted { .. }
                | ExecutionEventPayload::ModelInferenceRejected { .. }
                | ExecutionEventPayload::ModelStateInferenceRequested { .. }
                | ExecutionEventPayload::ModelStateInferenceCompleted { .. }
                | ExecutionEventPayload::ModelPolicySelected { .. }
                | ExecutionEventPayload::ModelFallbackSelected { .. }
        ) {
            return self.apply_model_evidence(payload);
        }

        match self.phase {
            ReplayPhase::Start => self.apply_start(kind, payload),
            ReplayPhase::SkillInvoked => self.apply_skill_invoked(kind, payload),
            ReplayPhase::CapabilityEvaluated => self.apply_capability_evaluated(kind, payload),
            ReplayPhase::IntentProposed => self.apply_intent_proposed(kind, payload),
            ReplayPhase::Requested => self.apply_requested(kind, payload),
            ReplayPhase::AuthorityAllowed => self.apply_authority_allowed(kind, payload),
            ReplayPhase::IntentPermitted => self.apply_intent_permitted(kind, payload),
            ReplayPhase::PermitIssued => self.apply_policy(kind, payload),
            ReplayPhase::CandidateProduced => self.apply_candidate(kind, payload),
            ReplayPhase::CommandApproved => self.apply_command_approved(kind, payload),
            ReplayPhase::PermitUsed => self.apply_permit_used(kind, payload),
            ReplayPhase::Dispatched => self.apply_dispatched(kind, payload),
            ReplayPhase::Acknowledged => self.apply_acknowledged(kind, payload),
            ReplayPhase::Observed => self.apply_observed(kind, payload),
            ReplayPhase::FallbackStarted => self.apply_fallback_command(kind, payload),
            ReplayPhase::JointHoldingExpired
            | ReplayPhase::JointCancellationRequested
            | ReplayPhase::JointSessionExpired
            | ReplayPhase::JointOwnerFailureDetected
            | ReplayPhase::JointCompletionExpired
            | ReplayPhase::JointRecordingDegraded
            | ReplayPhase::JointCompletionEnded
            | ReplayPhase::TerminationPending
            | ReplayPhase::Completed
            | ReplayPhase::Terminal => Err(self.invalid_transition(kind)),
        }
    }

    fn apply_joint_fault_evidence(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<bool, ReplayError> {
        if let ExecutionEventPayload::JointArrivalStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            selected_at,
            attempted_at,
            complete_before,
            observed_at,
        } = payload
        {
            return self
                .reject_joint_arrival_stop(
                    *primary_action_id,
                    *stop_action_id,
                    *selected_at,
                    *attempted_at,
                    *complete_before,
                    *observed_at,
                )
                .map(|()| true);
        }
        if matches!(
            self.phase,
            ReplayPhase::JointHoldingExpired
                | ReplayPhase::JointCancellationRequested
                | ReplayPhase::JointSessionExpired
                | ReplayPhase::JointOwnerFailureDetected
                | ReplayPhase::JointCompletionExpired
                | ReplayPhase::JointRecordingDegraded
        ) {
            return self.apply_joint_fault_stop(kind, payload);
        }
        if self.joint_fault_at.is_some() {
            if let ExecutionEventPayload::DeadlineExceeded {
                stage,
                deadline_at,
                detected_at,
            } = payload
            {
                return self
                    .accept_joint_stop_timeout(*stage, *deadline_at, *detected_at)
                    .map(|()| true);
            }
            if self.joint_timeout_required {
                return Err(self.invalid_transition(kind));
            }
            if let ExecutionEventPayload::JointCompletionReceived {
                completion,
                received_at,
            } = payload
            {
                let action = match completion {
                    kinetra_core::JointDeviceCompletion::Acknowledged(ack) => ack.action_id(),
                    kinetra_core::JointDeviceCompletion::Failed { action_id, .. }
                    | kinetra_core::JointDeviceCompletion::Superseded { action_id, .. } => {
                        *action_id
                    }
                };
                if self
                    .joint_stop
                    .is_some_and(|(primary, _)| primary.action_id() == action)
                {
                    return self.accept_deferred_primary(*completion).map(|()| true);
                }
                if self.joint_stop_timeout.is_some() {
                    return self
                        .accept_late_stop_completion(*completion, *received_at)
                        .map(|()| true);
                }
            }
            if let ExecutionEventPayload::Terminal { receipt } = payload {
                if self.joint_stop_failure.is_some() {
                    return self.accept_joint_failed_terminal(*receipt).map(|()| true);
                }
            }
            if self.phase == ReplayPhase::JointCompletionEnded {
                return Err(self.invalid_transition(kind));
            }
            let primary_complete = self
                .joint_deferred_primary
                .is_none_or(|primary| primary.completion_seen);
            match payload {
                ExecutionEventPayload::JointCompletionReceived { .. }
                | ExecutionEventPayload::JointObserved { .. }
                | ExecutionEventPayload::JointObservationChecked { .. } => {}
                ExecutionEventPayload::FallbackVerified { .. } if primary_complete => {}
                ExecutionEventPayload::Terminal { .. }
                    if primary_complete
                        && self.phase == ReplayPhase::TerminationPending
                        && self.conclusion == Some(VerificationConclusion::Verified) => {}
                _ => return Err(self.invalid_transition(kind)),
            }
        }
        Ok(false)
    }

    fn apply_joint_fault_stop(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<bool, ReplayError> {
        if let ExecutionEventPayload::JointFaultStopBound {
            primary_action_id,
            stop_action_id,
            submitted_at,
            complete_before,
            bound_at,
        } = payload
        {
            return self
                .bind_joint_fault_stop(
                    *primary_action_id,
                    *stop_action_id,
                    *submitted_at,
                    *complete_before,
                    *bound_at,
                )
                .map(|()| true);
        }
        if let ExecutionEventPayload::JointStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            attempted_at,
            complete_before,
            observed_at,
        } = payload
        {
            return self
                .reject_joint_fault_stop(
                    *primary_action_id,
                    *stop_action_id,
                    *attempted_at,
                    *complete_before,
                    *observed_at,
                )
                .map(|()| true);
        }
        Err(self.invalid_transition(kind))
    }

    fn apply_start(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::SkillInvoked {
                invocation_id,
                intent_id,
                skill_id,
                revision,
                principal_id,
                session_id,
                capability_id,
                deadline,
                ..
            } => {
                self.semantic = Some(SemanticReplayContext {
                    availability: None,
                    capability: *capability_id,
                    deadline: *deadline,
                    intent: *intent_id,
                    invocation: *invocation_id,
                    principal: *principal_id,
                    proposal: None,
                    joint_proposal: None,
                    revision: *revision,
                    session: *session_id,
                    skill: *skill_id,
                });
                self.phase = ReplayPhase::SkillInvoked;
                Ok(())
            }
            ExecutionEventPayload::Requested {
                intent_id,
                principal_id,
                capability_id,
                device_id,
                requested_at,
            } => {
                self.context = Some(ReplayContext {
                    requested_at: *requested_at,
                    capability: *capability_id,
                    device: *device_id,
                    intent: *intent_id,
                    principal: *principal_id,
                });
                self.phase = ReplayPhase::Requested;
                Ok(())
            }
            _ => Err(self.invalid_transition(kind)),
        }
    }

    fn apply_skill_invoked(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::CapabilityEvaluated {
            invocation_id,
            availability,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        let semantic = self.semantic()?;
        require_id(
            ReplayEvidenceField::Invocation,
            semantic.invocation.as_u128(),
            invocation_id.as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Capability,
            semantic.capability.as_u128(),
            availability.capability_id().as_u128(),
        )?;
        let unavailable = matches!(availability.status(), CapabilityStatus::Unavailable(_));
        self.semantic
            .as_mut()
            .ok_or(ReplayError::MissingSemanticContext)?
            .availability = Some(*availability);
        if unavailable {
            self.pending = Some(PendingTermination::CapabilityUnavailable);
            self.pending_occurred_at = Some(availability.evaluated_at());
            self.phase = ReplayPhase::TerminationPending;
        } else {
            self.phase = ReplayPhase::CapabilityEvaluated;
        }
        Ok(())
    }

    fn apply_capability_evaluated(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::IntentProposed { proposal } => {
                self.validate_proposal(proposal)?;
                self.semantic
                    .as_mut()
                    .ok_or(ReplayError::MissingSemanticContext)?
                    .proposal = Some(*proposal);
                self.phase = ReplayPhase::IntentProposed;
                Ok(())
            }
            ExecutionEventPayload::JointIntentProposed { proposal } => {
                self.validate_proposal(proposal)?;
                self.semantic
                    .as_mut()
                    .ok_or(ReplayError::MissingSemanticContext)?
                    .joint_proposal = Some(*proposal);
                self.phase = ReplayPhase::IntentProposed;
                Ok(())
            }
            ExecutionEventPayload::SkillFailed {
                invocation_id,
                occurred_at,
            } => {
                let semantic = self.semantic()?;
                require_id(
                    ReplayEvidenceField::Invocation,
                    semantic.invocation.as_u128(),
                    invocation_id.as_u128(),
                )?;
                self.pending = Some(PendingTermination::SkillFailed);
                self.pending_occurred_at = Some(*occurred_at);
                self.phase = ReplayPhase::TerminationPending;
                Ok(())
            }
            _ => Err(self.invalid_transition(kind)),
        }
    }

    fn apply_intent_proposed(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::Requested {
            intent_id,
            principal_id,
            capability_id,
            device_id,
            requested_at,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        let semantic = self.semantic()?;
        require_id(
            ReplayEvidenceField::Intent,
            semantic.intent.as_u128(),
            intent_id.as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Principal,
            semantic.principal.as_u128(),
            principal_id.as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Capability,
            semantic.capability.as_u128(),
            capability_id.as_u128(),
        )?;
        self.context = Some(ReplayContext {
            requested_at: *requested_at,
            capability: *capability_id,
            device: *device_id,
            intent: *intent_id,
            principal: *principal_id,
        });
        self.phase = ReplayPhase::Requested;
        Ok(())
    }

    fn apply_requested(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let (evaluation, pending) = match payload {
            ExecutionEventPayload::AuthorityAllowed { evaluation } => (evaluation, None),
            ExecutionEventPayload::AuthorityRejected { evaluation, .. } => {
                (evaluation, Some(PendingTermination::AuthorityRejected))
            }
            _ => return Err(self.invalid_transition(kind)),
        };
        self.validate_authority(
            evaluation.principal_id(),
            evaluation.capability_id(),
            evaluation.device_id(),
        )?;
        if pending.is_none() {
            for at in [self.context()?.requested_at, evaluation.evaluated_at()] {
                let remaining = evaluation
                    .valid_until()
                    .checked_duration_since(at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if remaining.is_zero() {
                    return Err(ReplayError::AuthorityValidity);
                }
            }
        }
        self.authority_id = Some(evaluation.authority_id());
        self.authority_evaluation = pending.is_none().then_some(*evaluation);
        self.pending = pending;
        self.pending_occurred_at = pending.map(|_| evaluation.evaluated_at());
        self.phase = if pending.is_some() {
            ReplayPhase::TerminationPending
        } else {
            ReplayPhase::AuthorityAllowed
        };
        Ok(())
    }

    fn apply_authority_allowed(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::IntentAllowed { evaluation } => {
                self.intent_evidence = Some(ReplaySafetyEvidence {
                    evaluation: *evaluation,
                    finding: None,
                });
                self.phase = ReplayPhase::IntentPermitted;
                Ok(())
            }
            ExecutionEventPayload::IntentClamped { finding } => {
                self.intent_evidence = Some(ReplaySafetyEvidence {
                    evaluation: finding.evaluation(),
                    finding: Some(*finding),
                });
                self.phase = ReplayPhase::IntentPermitted;
                Ok(())
            }
            ExecutionEventPayload::IntentRejected { finding } => {
                self.pending = Some(PendingTermination::IntentRejected);
                self.pending_occurred_at = Some(finding.evaluation().evaluated_at());
                self.phase = ReplayPhase::TerminationPending;
                Ok(())
            }
            _ => Err(self.invalid_transition(kind)),
        }
    }

    fn apply_intent_permitted(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::PermitIssued {
            subject,
            scope,
            validity,
            evidence,
            resource_lease,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_context(
            subject.intent_id(),
            subject.principal_id(),
            scope.capability_id(),
            scope.device_id(),
        )?;
        self.validate_subject_authority(*subject)?;
        let intent = self
            .intent_evidence
            .ok_or(ReplayError::MissingIntentSafetyEvidence)?;
        if evidence.evaluation() != intent.evaluation || evidence.finding() != intent.finding {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::IntentSafetyEvidence,
            });
        }
        if let Some(lease) = resource_lease {
            if lease.execution_id() != self.execution_id
                || lease.granted_at().domain() != validity.issued_at().domain()
                || lease.granted_at().as_nanos() > validity.issued_at().as_nanos()
                || lease.valid_until().domain() != validity.expires_at().domain()
                || lease.valid_until().as_nanos() < validity.expires_at().as_nanos()
            {
                return Err(ReplayError::PermitContractMismatch {
                    field: ReplayPermitField::ResourceLease,
                });
            }
        }
        self.permit = Some(ReplayPermit {
            evidence: *evidence,
            remaining_uses: validity.use_limit().get(),
            resource_lease: *resource_lease,
            scope: *scope,
            validity: *validity,
        });
        self.phase = ReplayPhase::PermitIssued;
        Ok(())
    }

    fn apply_policy(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::PolicyProduced {
            action_id,
            policy_id,
            state_source,
            state_version,
            ..
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_model_policy_join(*action_id, *policy_id, *state_source, *state_version)?;
        self.candidate_action = Some(*action_id);
        self.candidate_state = Some((*state_source, *state_version));
        self.phase = ReplayPhase::CandidateProduced;
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn apply_model_evidence(&mut self, payload: &ExecutionEventPayload) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::ModelStateInferenceRequested { input } => {
                if self.model.state_input.is_some() {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::DuplicateStateRequest,
                    ));
                }
                if input.execution_id() != self.execution_id {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::SelectionMismatch,
                    ));
                }
                self.model.state_input = Some(*input);
            }
            ExecutionEventPayload::ModelStateInferenceCompleted { receipt } => {
                let input = self.model.state_input.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingStateRequest,
                ))?;
                if self.model.state_receipt.is_some() {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::DuplicateStateReceipt,
                    ));
                }
                if !receipt.matches_input(input) {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::StateReceiptInputMismatch,
                    ));
                }
                self.model.state_receipt = Some(*receipt);
            }
            ExecutionEventPayload::ModelInferenceRequested { input } => {
                if self.model.input.is_some() {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::DuplicateRequest,
                    ));
                }
                let context = self.context.ok_or(ReplayError::MissingRequestContext)?;
                if input.execution_id() != self.execution_id || input.intent_id() != context.intent
                {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::SelectionMismatch,
                    ));
                }
                self.model.input = Some(*input);
            }
            ExecutionEventPayload::ModelInferenceCompleted { receipt } => {
                let input = self.model.input.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingRequest,
                ))?;
                if receipt.input() != input {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::ReceiptInputMismatch,
                    ));
                }
                let ModelInferenceOutcome::Completed(output) = receipt.outcome() else {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::CompletionOutcomeMismatch,
                    ));
                };
                output
                    .completed_at()
                    .checked_duration_since(input.requested_at())
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if !receipt
                    .eligibility()
                    .is_some_and(|evidence| evidence.is_eligible_for(&input).unwrap_or(false))
                    || output.inference_id() != input.inference_id()
                    || output.completed_at().domain() != input.deadline().domain()
                    || output.completed_at().as_nanos() >= input.deadline().as_nanos()
                {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::CompletionOutcomeMismatch,
                    ));
                }
                self.model.receipt = Some(*receipt);
            }
            ExecutionEventPayload::ModelInferenceRejected {
                receipt,
                reason,
                rejected_at,
            } => {
                let input = self.model.input.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingRequest,
                ))?;
                if !replay_rejection_matches(&input, receipt, *reason, *rejected_at) {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::RejectionReasonMismatch,
                    ));
                }
                self.model.receipt = Some(*receipt);
                self.model.rejection = Some(*reason);
            }
            ExecutionEventPayload::ModelPolicySelected { selection } => {
                let input = self.model.input.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingRequest,
                ))?;
                let receipt = self.model.receipt.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingReceipt,
                ))?;
                if !matches!(receipt.outcome(), ModelInferenceOutcome::Completed(_))
                    || self.model.rejection.is_some()
                    || selection.inference_id() != input.inference_id()
                    || selection.policy_id() != input.policy_id()
                    || selection.state_source() != input.state_source()
                    || selection.state_version() != input.state_version()
                {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::SelectionMismatch,
                    ));
                }
                self.model.selection = Some((
                    selection.action_id(),
                    selection.policy_id(),
                    selection.state_source(),
                    selection.state_version(),
                ));
            }
            ExecutionEventPayload::ModelFallbackSelected { selection } => {
                let input = self.model.input.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingRequest,
                ))?;
                let rejection = self.model.rejection.ok_or(ReplayError::ModelEvidence(
                    ModelReplayViolation::MissingReceipt,
                ))?;
                if selection.inference_id() != input.inference_id()
                    || selection.reason() != rejection
                    || selection.fallback_policy_id() == input.policy_id()
                {
                    return Err(ReplayError::ModelEvidence(
                        ModelReplayViolation::SelectionMismatch,
                    ));
                }
                self.model.selection = Some((
                    selection.action_id(),
                    selection.fallback_policy_id(),
                    input.state_source(),
                    input.state_version(),
                ));
            }
            _ => {
                return Err(ReplayError::ModelEvidence(
                    ModelReplayViolation::SelectionMismatch,
                ));
            }
        }
        Ok(())
    }

    fn validate_model_policy_join(
        &mut self,
        action_id: ActionId,
        policy_id: kinetra_core::PolicyId,
        state_source: StateSourceId,
        state_version: StateVersion,
    ) -> Result<(), ReplayError> {
        if let Some(expected) = self.model.selection {
            // A rejected model result may select a rule evaluated on newer
            // state from the same owner. Learned output remains bound exactly
            // to the request version; neither path can substitute its owner.
            let version_matches = if self.model.rejection.is_some() {
                state_version >= expected.3
            } else {
                state_version == expected.3
            };
            if (action_id, policy_id, state_source) != (expected.0, expected.1, expected.2)
                || !version_matches
            {
                return Err(ReplayError::ModelEvidence(
                    ModelReplayViolation::PolicyJoinMismatch,
                ));
            }
            self.model.clear();
        } else if self.model.input.is_some() {
            return Err(ReplayError::ModelEvidence(
                ModelReplayViolation::PolicyJoinMismatch,
            ));
        }
        Ok(())
    }

    fn apply_candidate(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::CommandAllowed {
                action_id,
                evaluation,
            } => {
                self.validate_action(*action_id)?;
                self.validate_candidate_state(*evaluation)?;
                self.command_evidence = Some(ReplaySafetyEvidence {
                    evaluation: *evaluation,
                    finding: None,
                });
                self.phase = ReplayPhase::CommandApproved;
            }
            ExecutionEventPayload::CommandClamped { action_id, finding } => {
                self.validate_action(*action_id)?;
                self.validate_candidate_state(finding.evaluation())?;
                self.command_evidence = Some(ReplaySafetyEvidence {
                    evaluation: finding.evaluation(),
                    finding: Some(*finding),
                });
                self.phase = ReplayPhase::CommandApproved;
            }
            ExecutionEventPayload::CommandRejected { action_id, finding } => {
                self.validate_action(*action_id)?;
                self.validate_candidate_state(finding.evaluation())?;
                self.pending = Some(PendingTermination::CommandRejected);
                self.pending_occurred_at = Some(finding.evaluation().evaluated_at());
                self.phase = ReplayPhase::TerminationPending;
            }
            ExecutionEventPayload::CommandInterrupted {
                action_id, finding, ..
            } => {
                self.validate_action(*action_id)?;
                self.validate_candidate_state(finding.evaluation())?;
                self.pending = Some(PendingTermination::CommandInterrupted);
                self.pending_occurred_at = Some(finding.evaluation().evaluated_at());
                self.phase = ReplayPhase::TerminationPending;
            }
            _ => return Err(self.invalid_transition(kind)),
        }
        Ok(())
    }

    fn apply_command_approved(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_action(evidence.action_id())?;
        let subject = evidence.subject();
        let scope = evidence.scope();
        self.validate_context(
            subject.intent_id(),
            subject.principal_id(),
            scope.capability_id(),
            scope.device_id(),
        )?;
        self.validate_subject_authority(subject)?;
        self.validate_permit_use(evidence, *remaining_uses)?;
        self.permit_used_at = Some(evidence.used_at());
        self.permitted_action = Some(*evidence);
        self.joint_command = None;
        self.joint_state = None;
        self.joint_ack = None;
        self.joint_ack_received_at = None;
        self.joint_checked_at = None;
        self.command_evidence = None;
        self.phase = ReplayPhase::PermitUsed;
        Ok(())
    }

    fn apply_permit_used(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let joint = self
            .semantic
            .as_ref()
            .is_some_and(|semantic| semantic.joint_proposal.is_some());
        if let ExecutionEventPayload::JointCommandPrepared { command } = payload {
            if !joint
                || self.joint_command.is_some()
                || self.permitted_action != Some(command.permit())
            {
                return Err(ReplayError::JointCommandContract);
            }
            self.joint_command = Some(*command);
            return Ok(());
        }
        if let ExecutionEventPayload::JointStopReserved {
            primary_action_id,
            stop,
        } = payload
        {
            return self.retain_joint_stop(*primary_action_id, stop);
        }
        if joint
            && self.joint_command.is_some_and(|command| {
                matches!(command.action(), kinetra_core::JointAction::Velocity(_))
                    && self
                        .joint_stop
                        .is_none_or(|(primary, _)| primary != command.permit())
            })
        {
            return Err(ReplayError::JointCommandContract);
        }
        if joint && self.joint_command.is_none() {
            return Err(ReplayError::JointCommandContract);
        }
        if let ExecutionEventPayload::JointCompletionReceived {
            completion,
            received_at,
        } = payload
        {
            if !joint {
                return Err(ReplayError::JointCommandContract);
            }
            if self.joint_fault_at.is_some()
                && self
                    .joint_stop_admission
                    .is_some_and(|(_, deadline)| received_at.as_nanos() >= deadline.as_nanos())
            {
                return Err(ReplayError::JointTimingContract);
            }
            self.apply_joint_completion(*completion, *received_at)?;
            if self.joint_fault_at.is_none() && self.phase == ReplayPhase::JointCompletionEnded {
                self.joint_owner_failure = Some((*completion, *received_at));
            }
            if self.joint_fault_at.is_some() && self.phase == ReplayPhase::JointCompletionEnded {
                self.joint_stop_failure = Some((ExecutionStage::Acknowledgement, *received_at));
            }
            return Ok(());
        }
        let ExecutionEventPayload::Dispatched {
            action_id,
            device_id,
            dispatched_at,
        } = payload
        else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_action(*action_id)?;
        self.validate_device(*device_id)?;
        let permit_used_at = self
            .permit_used_at
            .ok_or(ReplayError::MissingPermitUseTime)?;
        if let Some((submitted_at, _)) = self.joint_stop_admission {
            dispatched_at
                .checked_duration_since(submitted_at)
                .map_err(ReplayError::InvalidEvidenceTime)?;
        }
        dispatched_at
            .checked_duration_since(permit_used_at)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        let validity = self.permit()?.validity;
        if dispatched_at.as_nanos() >= validity.expires_at().as_nanos() {
            return Err(ReplayError::DispatchOutsidePermit {
                dispatched_at: *dispatched_at,
                expires_at: validity.expires_at(),
            });
        }
        if self
            .joint_command
            .is_some_and(|command| dispatched_at.as_nanos() >= command.dispatch_before().as_nanos())
        {
            return Err(ReplayError::JointCommandContract);
        }
        self.validate_joint_primary_dispatch(*dispatched_at)?;
        self.dispatched_at = Some(*dispatched_at);
        self.phase = ReplayPhase::Dispatched;
        Ok(())
    }

    fn apply_joint_interruption(
        &mut self,
        payload: &ExecutionEventPayload,
    ) -> Result<bool, ReplayError> {
        match payload {
            ExecutionEventPayload::RecordingDegraded { detected_at }
                if self
                    .semantic
                    .is_some_and(|semantic| semantic.joint_proposal.is_some()) =>
            {
                self.apply_joint_recording_degradation(*detected_at)
                    .map(|()| true)
            }
            ExecutionEventPayload::CancellationRequested {
                reason,
                disposition,
                requested_at,
            } if self
                .semantic
                .is_some_and(|semantic| semantic.joint_proposal.is_some()) =>
            {
                self.apply_joint_cancellation(*reason, *disposition, *requested_at)
                    .map(|()| true)
            }
            ExecutionEventPayload::WatchdogExpired {
                session_id,
                valid_until,
                detected_at,
                handled_at,
            } if self
                .semantic
                .is_some_and(|semantic| semantic.joint_proposal.is_some()) =>
            {
                self.apply_joint_session_expiry(
                    *session_id,
                    *valid_until,
                    *detected_at,
                    *handled_at,
                )
                .map(|()| true)
            }
            ExecutionEventPayload::JointCompletionDeadlineReached {
                action_id,
                stage,
                deadline,
                detected_at,
                supervised_at,
            } => self
                .apply_joint_completion_timeout(
                    *action_id,
                    *stage,
                    *deadline,
                    *detected_at,
                    *supervised_at,
                )
                .map(|()| true),
            ExecutionEventPayload::JointOwnerFailureDetected {
                completion,
                received_at,
                detected_at,
            } => self
                .apply_joint_owner_failure(*completion, *received_at, *detected_at)
                .map(|()| true),
            ExecutionEventPayload::JointHoldingDeadlineReached {
                action_id,
                deadline,
                detected_at,
            } => self
                .apply_joint_holding_expiry(*action_id, *deadline, *detected_at)
                .map(|()| true),
            _ => Ok(false),
        }
    }

    fn apply_joint_completion_timeout(
        &mut self,
        action: ActionId,
        stage: ExecutionStage,
        deadline: Timestamp,
        detected: Timestamp,
        supervised: Timestamp,
    ) -> Result<(), ReplayError> {
        self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|s| s.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        let (primary, _) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        if action != primary.action_id() {
            return self.apply_joint_arrival_timeout(action, stage, deadline, detected, supervised);
        }
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
                | ReplayPhase::JointCompletionEnded
        ) || action != primary.action_id()
            || deadline != proposal.deadline()
            || self.pending.is_some()
            || self.fallback_active
        {
            return Err(ReplayError::JointTimingContract);
        }
        detected
            .checked_duration_since(deadline)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        supervised
            .checked_duration_since(detected)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if !self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?
            .checked_duration_since(supervised)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(ReplayError::JointTimingContract);
        }
        let awaiting_ack = if self.joint_stop_admission.is_some() {
            false
        } else {
            match self.phase {
                ReplayPhase::PermitUsed => true,
                ReplayPhase::Acknowledged | ReplayPhase::Observed => {
                    let received = self
                        .joint_ack_received_at
                        .ok_or(ReplayError::JointTimingContract)?;
                    let late = received.checked_duration_since(deadline).is_ok();
                    if late
                        && detected
                            .checked_duration_since(received)
                            .is_ok_and(|d| !d.is_zero())
                    {
                        return Err(ReplayError::JointTimingContract);
                    }
                    late
                }
                ReplayPhase::JointCompletionEnded => {
                    let (_, received) = self
                        .joint_owner_failure
                        .ok_or(ReplayError::JointTimingContract)?;
                    if received.checked_duration_since(deadline).is_err()
                        || detected
                            .checked_duration_since(received)
                            .is_ok_and(|d| !d.is_zero())
                    {
                        return Err(ReplayError::JointTimingContract);
                    }
                    true
                }
                _ => return Err(ReplayError::JointTimingContract),
            }
        };
        let expected = if awaiting_ack {
            ExecutionStage::Acknowledgement
        } else {
            ExecutionStage::Observation
        };
        if stage != expected
            || ((self.joint_stop_admission.is_some()
                || self
                    .joint_command
                    .is_some_and(|c| c.action() == kinetra_core::JointAction::Stop))
                && self.joint_stop_was_verified(false))
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_at = Some(supervised);
        self.joint_fault_phase = Some(self.phase);
        self.pending = Some(PendingTermination::DeadlineExceeded(stage));
        self.pending_occurred_at = Some(detected);
        self.phase = ReplayPhase::JointCompletionExpired;
        Ok(())
    }

    fn apply_joint_arrival_timeout(
        &mut self,
        action: ActionId,
        stage: ExecutionStage,
        deadline: Timestamp,
        detected: Timestamp,
        supervised: Timestamp,
    ) -> Result<(), ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|s| s.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        let (primary, stop) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        let (_, expected_deadline) = self
            .joint_stop_admission
            .ok_or(ReplayError::JointTimingContract)?;
        if action != stop.permit().action_id()
            || deadline != expected_deadline
            || self.pending.is_some()
            || self.fallback_active
            || self.joint_stop_was_verified(false)
        {
            return Err(ReplayError::JointTimingContract);
        }
        detected
            .checked_duration_since(deadline)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        supervised
            .checked_duration_since(detected)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        let holding = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        for bound in [
            holding,
            proposal.deadline(),
            self.watchdog_valid_until
                .ok_or(ReplayError::MissingSession)?,
        ] {
            if !bound
                .checked_duration_since(supervised)
                .is_ok_and(|r| !r.is_zero())
            {
                return Err(ReplayError::JointTimingContract);
            }
        }
        let (expected_stage, received) = match self.phase {
            ReplayPhase::PermitUsed => (ExecutionStage::Acknowledgement, None),
            ReplayPhase::Acknowledged | ReplayPhase::Observed => {
                let received = self
                    .joint_ack_received_at
                    .ok_or(ReplayError::JointTimingContract)?;
                if received.checked_duration_since(deadline).is_ok() {
                    (ExecutionStage::Acknowledgement, Some(received))
                } else {
                    (ExecutionStage::Observation, None)
                }
            }
            ReplayPhase::JointCompletionEnded => {
                let (_, received) = self
                    .joint_owner_failure
                    .ok_or(ReplayError::JointTimingContract)?;
                if received.checked_duration_since(deadline).is_err() {
                    return Err(ReplayError::JointTimingContract);
                }
                (ExecutionStage::Acknowledgement, Some(received))
            }
            _ => return Err(ReplayError::JointTimingContract),
        };
        if stage != expected_stage
            || received.is_some_and(|at| {
                detected
                    .checked_duration_since(at)
                    .is_ok_and(|d| !d.is_zero())
            })
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_phase = Some(if stage == ExecutionStage::Acknowledgement {
            ReplayPhase::PermitUsed
        } else {
            self.phase
        });
        self.joint_late_completion_seen = received.is_some();
        self.joint_fault_at = Some(supervised);
        self.pending = Some(PendingTermination::DeadlineExceeded(stage));
        self.pending_occurred_at = Some(detected);
        self.phase = ReplayPhase::JointCompletionExpired;
        Ok(())
    }

    fn apply_joint_owner_failure(
        &mut self,
        completion: kinetra_core::JointDeviceCompletion,
        received: Timestamp,
        detected: Timestamp,
    ) -> Result<(), ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        let (primary, _) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        if self.phase != ReplayPhase::JointCompletionEnded
            || self.fallback_active
            || self.pending.is_some()
            || self.joint_owner_failure != Some((completion, received))
        {
            return Err(ReplayError::JointCommandContract);
        }
        let completion_deadline = self
            .joint_stop_admission
            .map_or(proposal.deadline(), |(_, deadline)| deadline);
        if !completion_deadline
            .checked_duration_since(received)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(ReplayError::JointTimingContract);
        }
        let holding = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        for deadline in [
            Some(lease),
            Some(holding),
            self.joint_stop_admission.map(|_| proposal.deadline()),
        ]
        .into_iter()
        .flatten()
        {
            if !deadline
                .checked_duration_since(detected)
                .is_ok_and(|remaining| !remaining.is_zero())
            {
                return Err(ReplayError::JointTimingContract);
            }
        }
        self.joint_fault_at = Some(detected);
        self.joint_fault_phase = Some(self.phase);
        self.pending = Some(PendingTermination::JointOwnerFailure);
        self.phase = ReplayPhase::JointOwnerFailureDetected;
        Ok(())
    }

    fn apply_joint_session_expiry(
        &mut self,
        session: SessionId,
        deadline: Timestamp,
        detected: Timestamp,
        handled: Timestamp,
    ) -> Result<(), ReplayError> {
        self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        self.validate_session(session)?;
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Dispatched
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
                | ReplayPhase::JointCompletionEnded
        ) || (self.phase == ReplayPhase::JointCompletionEnded
            && self.joint_owner_failure.is_none())
            || self.fallback_active
            || self.pending.is_some()
        {
            return Err(ReplayError::JointTimingContract);
        }
        if self.watchdog_valid_until != Some(deadline)
            || handled != detected
            || detected.checked_duration_since(deadline).is_err()
        {
            return Err(ReplayError::JointTimingContract);
        }
        let command = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?;
        self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        // An explicit Stop verified while its lease/holding window was live is
        // already settled, even when the next supervision call occurs later.
        if command.action() == kinetra_core::JointAction::Stop
            && self.joint_stop_was_verified(false)
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_at = Some(detected);
        self.joint_fault_phase = Some(self.phase);
        self.pending = Some(PendingTermination::WatchdogExpired);
        self.phase = ReplayPhase::JointSessionExpired;
        Ok(())
    }

    fn apply_joint_recording_degradation(
        &mut self,
        detected: Timestamp,
    ) -> Result<(), ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|s| s.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Dispatched
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
        ) || self.pending.is_some()
            || self.fallback_active
        {
            return Err(ReplayError::JointTimingContract);
        }
        let (primary, _) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        let holding = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        // Session, primary, holding and arrival-stop faults precede recording loss.
        for bound in [
            Some(lease),
            Some(proposal.deadline()),
            Some(holding),
            self.joint_stop_admission.map(|(_, deadline)| deadline),
        ]
        .into_iter()
        .flatten()
        {
            if !bound
                .checked_duration_since(detected)
                .is_ok_and(|d| !d.is_zero())
            {
                return Err(ReplayError::JointTimingContract);
            }
        }
        self.joint_fault_at = Some(detected);
        self.joint_fault_phase = Some(self.phase);
        self.pending = Some(PendingTermination::RecordingDegraded);
        self.pending_occurred_at = Some(detected);
        self.phase = ReplayPhase::JointRecordingDegraded;
        Ok(())
    }

    fn apply_joint_cancellation(
        &mut self,
        reason: CancellationReason,
        disposition: kinetra_core::CancellationDisposition,
        requested: Timestamp,
    ) -> Result<(), ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Dispatched
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
        ) || self.fallback_active
            || self.pending.is_some()
        {
            return Err(ReplayError::JointTimingContract);
        }
        let (primary, _) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        let command = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?;
        let holding = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        let observed_complete = self.joint_stop_was_verified(false);
        // A fully verified Stop settles before a new cancellation.
        // Otherwise expiry and Stop completion failure precede cancellation.
        for deadline in [
            Some(lease),
            Some(proposal.deadline()),
            Some(holding),
            self.joint_stop_admission.map(|(_, deadline)| deadline),
        ]
        .into_iter()
        .flatten()
        {
            if !deadline
                .checked_duration_since(requested)
                .is_ok_and(|remaining| !remaining.is_zero())
            {
                return Err(ReplayError::JointTimingContract);
            }
        }
        let expected = if self.joint_stop_admission.is_some() {
            kinetra_core::CancellationDisposition::AdoptedStop {
                action_id: command.permit().action_id(),
            }
        } else {
            kinetra_core::CancellationDisposition::ControlledStop
        };
        if disposition != expected
            || (command.action() == kinetra_core::JointAction::Stop && observed_complete)
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_at = Some(requested);
        self.joint_fault_phase = Some(self.phase);
        self.pending = Some(PendingTermination::Cancellation(reason));
        self.phase = ReplayPhase::JointCancellationRequested;
        Ok(())
    }

    fn apply_joint_holding_expiry(
        &mut self,
        action: ActionId,
        deadline: Timestamp,
        detected: Timestamp,
    ) -> Result<(), ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let proposal = self
            .semantic
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointCommandContract)?;
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Dispatched
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
                | ReplayPhase::JointCompletionEnded
        ) || (self.phase == ReplayPhase::JointCompletionEnded
            && self.joint_owner_failure.is_none())
            || self.fallback_active
            || self.pending.is_some()
        {
            return Err(ReplayError::JointTimingContract);
        }
        let command = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?;
        let (primary, _) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        require_id(
            ReplayEvidenceField::Action,
            primary.action_id().as_u128(),
            action.as_u128(),
        )?;
        let expected = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        if deadline != expected {
            return Err(ReplayError::JointTimingContract);
        }
        detected
            .checked_duration_since(deadline)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        // Session expiry and primary completion timeout take precedence over holding expiry.
        if [
            Some(lease),
            (self
                .joint_owner_failure
                .is_none_or(|(_, received)| received.as_nanos() >= proposal.deadline().as_nanos())
                || self.joint_stop_admission.is_some())
            .then_some(proposal.deadline()),
        ]
        .into_iter()
        .flatten()
        .any(|bound| bound.domain() != detected.domain() || detected.as_nanos() >= bound.as_nanos())
        {
            return Err(ReplayError::JointTimingContract);
        }
        if command.action() == kinetra_core::JointAction::Stop
            && self.joint_stop_was_verified(false)
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_at = Some(detected);
        self.joint_fault_phase = Some(self.phase);
        self.phase = ReplayPhase::JointHoldingExpired;
        self.pending = Some(PendingTermination::DeadlineExceeded(
            ExecutionStage::Supervisor,
        ));
        Ok(())
    }

    fn bind_joint_fault_stop(
        &mut self,
        primary_id: ActionId,
        stop_id: ActionId,
        submitted: Timestamp,
        deadline: Timestamp,
        bound: Timestamp,
    ) -> Result<(), ReplayError> {
        let occurred = if self.phase == ReplayPhase::JointCompletionExpired {
            self.pending_occurred_at
                .ok_or(ReplayError::JointTimingContract)?
        } else {
            self.joint_fault_at
                .ok_or(ReplayError::JointTimingContract)?
        };
        let detected = self
            .joint_fault_at
            .ok_or(ReplayError::JointTimingContract)?;
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let (primary, stop) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        if primary_id != primary.action_id()
            || stop_id != stop.permit().action_id()
            || stop.action() != kinetra_core::JointAction::Stop
        {
            return Err(ReplayError::JointCommandContract);
        }
        bound
            .checked_duration_since(detected)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if let Some(existing) = self.joint_stop_admission {
            if existing != (submitted, deadline)
                || bound != detected
                || self.joint_command != Some(stop)
            {
                return Err(ReplayError::JointTimingContract);
            }
            self.restore_adopted_joint_phase(deadline)?;
        } else {
            submitted
                .checked_duration_since(detected)
                .map_err(ReplayError::InvalidEvidenceTime)?;
            let expected = detected
                .checked_add(config.stop_budget)
                .map_err(|_| ReplayError::JointTimingContract)?;
            if deadline != expected
                || bound != submitted
                || submitted.as_nanos() >= stop.dispatch_before().as_nanos()
                || !deadline
                    .checked_duration_since(submitted)
                    .is_ok_and(|remaining| !remaining.is_zero())
                || stop
                    .dispatch_before()
                    .checked_duration_since(deadline)
                    .is_err()
            {
                return Err(ReplayError::JointTimingContract);
            }
            self.joint_deferred_primary = Some(JointDeferredPrimary {
                command: self
                    .joint_command
                    .ok_or(ReplayError::JointCommandContract)?,
                completion_seen: self.joint_ack.is_some() || self.joint_owner_failure.is_some(),
                dispatched_at: self.dispatched_at,
            });
            self.install_joint_stop(
                &stop,
                submitted,
                deadline,
                crate::JointVerificationGoal::Stopped,
            );
        }
        if self.joint_stop_admission.is_some() && self.phase == ReplayPhase::JointCompletionEnded {
            let (_, received) = self
                .joint_owner_failure
                .ok_or(ReplayError::JointCommandContract)?;
            self.joint_stop_failure = Some((ExecutionStage::Acknowledgement, received));
        }
        self.joint_timeout_required =
            self.joint_stop_failure.is_none() && bound.as_nanos() >= deadline.as_nanos();
        self.fallback_active = true;
        self.pending_occurred_at = Some(occurred);
        Ok(())
    }

    fn reject_joint_fault_stop(
        &mut self,
        primary_id: ActionId,
        stop_id: ActionId,
        attempted: Timestamp,
        deadline: Timestamp,
        observed: Timestamp,
    ) -> Result<(), ReplayError> {
        let detected = self
            .joint_fault_at
            .ok_or(ReplayError::JointTimingContract)?;
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let (primary, stop) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        if primary_id != primary.action_id()
            || stop_id != stop.permit().action_id()
            || stop.action() != kinetra_core::JointAction::Stop
            || self.joint_stop_admission.is_some()
            || self.fallback_active
        {
            return Err(ReplayError::JointCommandContract);
        }
        if attempted.checked_duration_since(detected).is_err()
            || observed.checked_duration_since(attempted).is_err()
            || deadline
                != detected
                    .checked_add(config.stop_budget)
                    .map_err(|_| ReplayError::JointTimingContract)?
            || !deadline
                .checked_duration_since(attempted)
                .is_ok_and(|d| !d.is_zero())
            || attempted.domain() != stop.dispatch_before().domain()
            || attempted.as_nanos() >= stop.dispatch_before().as_nanos()
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_deferred_primary = Some(JointDeferredPrimary {
            command: self
                .joint_command
                .ok_or(ReplayError::JointCommandContract)?,
            completion_seen: self.joint_ack.is_some() || self.joint_owner_failure.is_some(),
            dispatched_at: self.dispatched_at,
        });
        self.joint_stop_failure = Some((ExecutionStage::Supervisor, observed));
        self.fallback_active = true;
        self.phase = ReplayPhase::JointCompletionEnded;
        Ok(())
    }

    fn restore_adopted_joint_phase(&mut self, deadline: Timestamp) -> Result<(), ReplayError> {
        self.phase = self
            .joint_fault_phase
            .ok_or(ReplayError::JointTimingContract)?;
        let received = match self.phase {
            ReplayPhase::Acknowledged | ReplayPhase::Observed => Some(
                self.joint_ack_received_at
                    .ok_or(ReplayError::JointTimingContract)?,
            ),
            ReplayPhase::JointCompletionEnded => {
                self.joint_owner_failure.map(|(_, received)| received)
            }
            _ => None,
        };
        // A reply received at/after the exclusive deadline cannot advance a
        // timed-out Stop. Retain it, but qualify the timeout in its original phase.
        if let Some(received) = received {
            if received.domain() != deadline.domain() {
                return Err(ReplayError::JointTimingContract);
            }
            if received.as_nanos() >= deadline.as_nanos() {
                self.phase = ReplayPhase::PermitUsed;
                self.joint_late_completion_seen = true;
            }
        }
        Ok(())
    }

    fn accept_joint_failed_terminal(
        &mut self,
        receipt: kinetra_core::ExecutionTerminalReceipt,
    ) -> Result<(), ReplayError> {
        let (stage, occurred_at) = self
            .joint_stop_failure
            .ok_or(ReplayError::TerminalMismatch)?;
        let expected = ExecutionTermination::Failed {
            stage,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at,
        };
        if self.phase != ReplayPhase::JointCompletionEnded
            || self.termination.is_some()
            || receipt.execution_id() != self.execution_id
            || receipt.intent_id() != self.semantic()?.intent
            || receipt.termination() != expected
            || self.conclusion.is_some()
        {
            return Err(ReplayError::TerminalMismatch);
        }
        self.termination = Some(expected);
        self.phase = ReplayPhase::Terminal;
        Ok(())
    }

    fn accept_joint_stop_timeout(
        &mut self,
        stage: ExecutionStage,
        deadline: Timestamp,
        detected: Timestamp,
    ) -> Result<(), ReplayError> {
        let (_, expected) = self
            .joint_stop_admission
            .ok_or(ReplayError::JointTimingContract)?;
        let expected_stage = match self.phase {
            ReplayPhase::PermitUsed => ExecutionStage::Acknowledgement,
            ReplayPhase::Acknowledged | ReplayPhase::Observed => ExecutionStage::Observation,
            _ => return Err(ReplayError::JointTimingContract),
        };
        if self.joint_stop_timeout.is_some() || deadline != expected || stage != expected_stage {
            return Err(ReplayError::JointTimingContract);
        }
        if stage == ExecutionStage::Observation {
            let received = self
                .joint_ack_received_at
                .ok_or(ReplayError::JointTimingContract)?;
            if !deadline
                .checked_duration_since(received)
                .is_ok_and(|remaining| !remaining.is_zero())
            {
                return Err(ReplayError::JointTimingContract);
            }
        }
        detected
            .checked_duration_since(deadline)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if self.joint_stop_was_verified(true) {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_stop_timeout = Some(stage);
        self.joint_stop_failure = Some((stage, detected));
        self.joint_timeout_required = false;
        self.phase = ReplayPhase::JointCompletionEnded;
        Ok(())
    }

    fn accept_late_stop_completion(
        &mut self,
        completion: kinetra_core::JointDeviceCompletion,
        received_at: Timestamp,
    ) -> Result<(), ReplayError> {
        if self.joint_stop_timeout != Some(ExecutionStage::Acknowledgement)
            || self.joint_late_completion_seen
            || !matches!(
                self.phase,
                ReplayPhase::JointCompletionEnded | ReplayPhase::Terminal
            )
        {
            return Err(ReplayError::JointCommandContract);
        }
        // Reuse physical-write and identity checks without reviving the flight.
        let retained_phase = self.phase;
        self.phase = ReplayPhase::PermitUsed;
        let result = self.apply_joint_completion(completion, received_at);
        self.phase = retained_phase;
        result?;
        self.joint_late_completion_seen = true;
        Ok(())
    }

    fn accept_deferred_primary(
        &mut self,
        completion: kinetra_core::JointDeviceCompletion,
    ) -> Result<(), ReplayError> {
        use kinetra_core::JointDeviceCompletion;
        if !matches!(
            self.phase,
            ReplayPhase::PermitUsed
                | ReplayPhase::Acknowledged
                | ReplayPhase::Observed
                | ReplayPhase::JointCompletionEnded
                | ReplayPhase::Terminal
        ) {
            return Err(ReplayError::JointCommandContract);
        }
        let primary = self
            .joint_deferred_primary
            .ok_or(ReplayError::JointCommandContract)?;
        if primary.completion_seen {
            return Err(ReplayError::JointCommandContract);
        }
        let occurred = match completion {
            JointDeviceCompletion::Acknowledged(ack) => {
                let permit = primary.command.permit();
                if ack.device_id() != permit.scope().device_id()
                    || ack.intent_id() != permit.subject().intent_id()
                    || ack.execution_id() != self.execution_id
                    || ack
                        .dispatched_at()
                        .checked_duration_since(permit.used_at())
                        .is_err()
                    || ack.dispatched_at().as_nanos()
                        >= primary.command.dispatch_before().as_nanos()
                    || primary
                        .dispatched_at
                        .is_some_and(|at| at != ack.dispatched_at())
                {
                    return Err(ReplayError::JointCommandContract);
                }
                let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
                let holding = permit
                    .command_evaluation()
                    .evaluated_at()
                    .checked_add(config.maximum_hold)
                    .map_err(|_| ReplayError::JointTimingContract)?;
                let proposal = self
                    .semantic
                    .and_then(|semantic| semantic.joint_proposal)
                    .ok_or(ReplayError::JointCommandContract)?;
                let lease = self
                    .watchdog_valid_until
                    .ok_or(ReplayError::MissingSession)?;
                if [holding, proposal.deadline(), lease]
                    .into_iter()
                    .any(|bound| {
                        bound.domain() != ack.dispatched_at().domain()
                            || ack.dispatched_at().as_nanos() >= bound.as_nanos()
                    })
                {
                    return Err(ReplayError::JointTimingContract);
                }
                ack.acknowledged_at()
            }
            JointDeviceCompletion::Failed { detected_at, .. } => detected_at,
            JointDeviceCompletion::Superseded { superseded_at, .. } => {
                if primary.dispatched_at.is_some() {
                    return Err(ReplayError::JointCommandContract);
                }
                superseded_at
            }
        };
        occurred
            .checked_duration_since(primary.command.permit().used_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        self.joint_deferred_primary = Some(JointDeferredPrimary {
            completion_seen: true,
            ..primary
        });
        Ok(())
    }

    fn apply_joint_completion(
        &mut self,
        completion: kinetra_core::JointDeviceCompletion,
        received_at: Timestamp,
    ) -> Result<(), ReplayError> {
        use kinetra_core::JointDeviceCompletion;
        let (action_id, occurred_at) = match completion {
            JointDeviceCompletion::Acknowledged(ack) => {
                self.apply_permit_used(
                    ExecutionEventKind::Dispatched,
                    &ExecutionEventPayload::Dispatched {
                        action_id: ack.action_id(),
                        device_id: ack.device_id(),
                        dispatched_at: ack.dispatched_at(),
                    },
                )?;
                self.apply_dispatched(
                    ExecutionEventKind::Acknowledged,
                    &ExecutionEventPayload::Acknowledged {
                        acknowledgement: ack,
                    },
                )?;
                self.joint_ack_received_at = Some(received_at);
                return Ok(());
            }
            JointDeviceCompletion::Failed {
                action_id,
                detected_at,
                ..
            } => (action_id, detected_at),
            JointDeviceCompletion::Superseded {
                action_id,
                superseded_at,
            } => (action_id, superseded_at),
        };
        self.validate_action(action_id)?;
        occurred_at
            .checked_duration_since(
                self.permit_used_at
                    .ok_or(ReplayError::MissingPermitUseTime)?,
            )
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if let Some((submitted_at, _)) = self.joint_stop_admission {
            occurred_at
                .checked_duration_since(submitted_at)
                .map_err(ReplayError::InvalidEvidenceTime)?;
        }
        // Expiry and timeout can be reported after the dispatch window closes.
        // Neither a failure nor a supersession proves a physical Stop.
        self.phase = ReplayPhase::JointCompletionEnded;
        Ok(())
    }

    fn validate_joint_primary_dispatch(&self, at: Timestamp) -> Result<(), ReplayError> {
        let Some(config) = self.joint_timing else {
            return Ok(());
        };
        if self.joint_stop_admission.is_some() {
            return Ok(());
        }
        let primary = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?
            .permit();
        let proposal = self
            .semantic
            .as_ref()
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointOutcomeContract)?;
        let holding = primary
            .command_evaluation()
            .evaluated_at()
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        if [holding, lease, proposal.deadline()]
            .into_iter()
            .any(|bound| bound.domain() != at.domain() || at.as_nanos() >= bound.as_nanos())
        {
            return Err(ReplayError::JointTimingContract);
        }
        Ok(())
    }

    fn retain_joint_stop(
        &mut self,
        primary_id: ActionId,
        stop: &kinetra_core::JointCommandEvidence,
    ) -> Result<(), ReplayError> {
        let primary = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?
            .permit();
        let authority = self
            .authority_evaluation
            .ok_or(ReplayError::MissingAuthorityEvidence)?;
        let reserved = stop.permit();
        if self.joint_stop.is_some()
            || stop.action() != kinetra_core::JointAction::Stop
            || primary_id != primary.action_id()
            || primary_id == reserved.action_id()
            || reserved.subject() != primary.subject()
            || reserved.scope() != primary.scope()
            || reserved.permit_evidence() != primary.permit_evidence()
            || reserved.command_evaluation() != primary.command_evaluation()
            || reserved.used_at() != primary.used_at()
            || reserved.validity().issued_at() != primary.validity().issued_at()
            || reserved.validity().use_limit().get() != 1
            || stop.dispatch_before() != reserved.validity().expires_at()
            || reserved.resource_lease() != primary.resource_lease()
            || reserved
                .validity()
                .expires_at()
                .checked_duration_since(primary.validity().expires_at())
                .is_err()
            || authority
                .valid_until()
                .checked_duration_since(reserved.validity().expires_at())
                .is_err()
            || reserved
                .used_at()
                .checked_duration_since(authority.evaluated_at())
                .is_err()
            || self.watchdog_valid_until.is_some_and(|until| {
                reserved
                    .validity()
                    .expires_at()
                    .checked_duration_since(until)
                    .is_err()
            })
        {
            return Err(ReplayError::JointCommandContract);
        }
        if let Some(config) = self.joint_timing {
            let reserve_until = self
                .watchdog_valid_until
                .ok_or(ReplayError::MissingSession)?
                .checked_add(config.stop_budget)
                .map_err(|_| ReplayError::JointTimingContract)?;
            reserved
                .validity()
                .expires_at()
                .checked_duration_since(reserve_until)
                .map_err(|_| ReplayError::JointTimingContract)?;
        }
        self.joint_stop = Some((primary, *stop));
        Ok(())
    }

    fn apply_dispatched(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        let ExecutionEventPayload::Acknowledged { acknowledgement } = payload else {
            return Err(self.invalid_transition(kind));
        };
        self.validate_action(acknowledgement.action_id())?;
        self.validate_device(acknowledgement.device_id())?;
        let expected_dispatched_at = self.dispatched_at.ok_or(ReplayError::MissingDispatchTime)?;
        if acknowledgement.dispatched_at() != expected_dispatched_at {
            return Err(ReplayError::AcknowledgementDispatchMismatch {
                expected: expected_dispatched_at,
                actual: acknowledgement.dispatched_at(),
            });
        }
        let context = self.context()?;
        require_id(
            ReplayEvidenceField::Intent,
            context.intent.as_u128(),
            acknowledgement.intent_id().as_u128(),
        )?;
        self.phase = ReplayPhase::Acknowledged;
        self.acknowledged_at = Some(acknowledgement.acknowledged_at());
        self.joint_ack = Some(*acknowledgement);
        self.joint_ack_received_at = None;
        Ok(())
    }

    fn apply_acknowledged(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        if let Some(semantic) = self.semantic {
            let joint_observation = matches!(
                payload,
                ExecutionEventPayload::JointObserved { .. }
                    | ExecutionEventPayload::JointObservationChecked { .. }
            );
            if (semantic.joint_proposal.is_some() && !joint_observation)
                || (semantic.proposal.is_some() && joint_observation)
            {
                return Err(self.invalid_transition(kind));
            }
        }
        match payload {
            ExecutionEventPayload::Observed { observation } => {
                self.validate_device(observation.device_id())?;
                observation
                    .observed_at()
                    .checked_duration_since(
                        self.acknowledged_at
                            .ok_or(ReplayError::MissingDispatchTime)?,
                    )
                    .map_err(ReplayError::InvalidEvidenceTime)?;
            }
            ExecutionEventPayload::GripperObserved { observation } => {
                self.validate_device(observation.device_id())?;
                observation
                    .observed_at()
                    .checked_duration_since(
                        self.acknowledged_at
                            .ok_or(ReplayError::MissingDispatchTime)?,
                    )
                    .map_err(ReplayError::InvalidEvidenceTime)?;
            }
            ExecutionEventPayload::JointObserved { state }
            | ExecutionEventPayload::JointObservationChecked { state, .. } => {
                self.validate_device(state.observation().device_id())?;
                state
                    .observation()
                    .observed_at()
                    .checked_duration_since(
                        self.acknowledged_at
                            .ok_or(ReplayError::MissingDispatchTime)?,
                    )
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                self.joint_checked_at = match payload {
                    ExecutionEventPayload::JointObservationChecked { checked_at, .. } => {
                        self.validate_joint_check(*state, *checked_at)?;
                        Some(*checked_at)
                    }
                    _ => None,
                };
                self.joint_state = Some(*state);
            }
            _ => return Err(self.invalid_transition(kind)),
        }
        self.phase = ReplayPhase::Observed;
        Ok(())
    }

    fn validate_joint_observation_successor(
        &self,
        state: &kinetra_core::JointState,
    ) -> Result<(), ReplayError> {
        let previous = self.joint_state.ok_or(ReplayError::JointOutcomeContract)?;
        // JointCommandFlight rejects further observations after a Stop
        // verifies. Replay must not let a later sample erase that proof.
        if self.joint_stop_was_verified(self.fallback_active) {
            return Err(ReplayError::JointOutcomeContract);
        }

        if self
            .semantic
            .is_none_or(|semantic| semantic.joint_proposal.is_none())
            || state.source() != previous.source()
            || state.version() < previous.version()
            || (state.version() == previous.version() && *state != previous)
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        state
            .observation()
            .observed_at()
            .checked_duration_since(previous.observation().observed_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        Ok(())
    }

    fn apply_observed(
        &mut self,
        kind: ExecutionEventKind,
        payload: &ExecutionEventPayload,
    ) -> Result<(), ReplayError> {
        match payload {
            ExecutionEventPayload::JointObserved { state }
            | ExecutionEventPayload::JointObservationChecked { state, .. } => {
                self.validate_joint_observation_successor(state)?;
                self.apply_acknowledged(kind, payload)?;
            }

            ExecutionEventPayload::JointArrivalStopSubmitted {
                primary_action_id,
                stop_action_id,
                submitted_at,
                complete_before,
            } => {
                self.activate_arrival_stop(
                    *primary_action_id,
                    *stop_action_id,
                    *submitted_at,
                    *complete_before,
                )?;
            }

            ExecutionEventPayload::JointArrivalStopAdmitted {
                primary_action_id,
                stop_action_id,
                selected_at,
                submitted_at,
                complete_before,
            } => self.activate_timed_arrival_stop(
                *primary_action_id,
                *stop_action_id,
                *selected_at,
                *submitted_at,
                *complete_before,
            )?,

            ExecutionEventPayload::PolicyProduced {
                action_id,
                policy_id,
                state_source,
                state_version,
                ..
            } => {
                if self.fallback_active {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_model_policy_join(
                    *action_id,
                    *policy_id,
                    *state_source,
                    *state_version,
                )?;
                self.candidate_action = Some(*action_id);
                self.candidate_state = Some((*state_source, *state_version));
                self.phase = ReplayPhase::CandidateProduced;
            }
            ExecutionEventPayload::CommandInterrupted {
                action_id, finding, ..
            } => {
                self.validate_action(*action_id)?;
                self.pending = Some(PendingTermination::CommandInterrupted);
                self.pending_occurred_at = Some(finding.evaluation().evaluated_at());
                self.phase = ReplayPhase::TerminationPending;
            }
            ExecutionEventPayload::VerificationCompleted {
                conclusion,
                verified_at,
            } => {
                if self.fallback_active {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_joint_outcome(*conclusion, *verified_at, false)?;
                self.conclusion = Some(*conclusion);
                self.phase = ReplayPhase::Completed;
            }
            ExecutionEventPayload::FallbackVerified {
                action_id,
                conclusion,
                verified_at,
            } => {
                if !self.fallback_active {
                    return Err(self.invalid_transition(kind));
                }
                self.validate_action(*action_id)?;
                self.validate_joint_outcome(*conclusion, *verified_at, true)?;
                self.conclusion = Some(*conclusion);
                if *conclusion == VerificationConclusion::OutcomeMismatch {
                    self.pending = Some(PendingTermination::FallbackFailed);
                    self.pending_occurred_at = Some(*verified_at);
                }
                self.phase = ReplayPhase::TerminationPending;
            }
            _ => return Err(self.invalid_transition(kind)),
        }
        Ok(())
    }

    fn arrival_deadline(
        &self,
        evaluated_at: Timestamp,
        at: Timestamp,
        proposal_deadline: Timestamp,
    ) -> Result<Timestamp, ReplayError> {
        let config = self.joint_timing.ok_or(ReplayError::JointTimingContract)?;
        let holding = evaluated_at
            .checked_add(config.maximum_hold)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let lease = self
            .watchdog_valid_until
            .ok_or(ReplayError::MissingSession)?;
        let mut deadline = at
            .checked_add(config.stop_budget)
            .map_err(|_| ReplayError::JointTimingContract)?;
        for bound in [holding, proposal_deadline, lease] {
            if bound.domain() != deadline.domain() {
                return Err(ReplayError::JointTimingContract);
            }
            if bound.as_nanos() < deadline.as_nanos() {
                deadline = bound;
            }
        }
        Ok(deadline)
    }

    fn activate_arrival_stop(
        &mut self,
        primary_id: ActionId,
        stop_id: ActionId,
        submitted: Timestamp,
        deadline: Timestamp,
    ) -> Result<(), ReplayError> {
        let checked = self
            .joint_checked_at
            .ok_or(ReplayError::JointOutcomeContract)?;
        let primary = self.joint_stop.ok_or(ReplayError::JointCommandContract)?.0;
        let proposal = self
            .semantic
            .and_then(|s| s.joint_proposal)
            .ok_or(ReplayError::JointOutcomeContract)?;
        // Legacy entry is usable only when every possible decision since the
        // explicit comparison produces the same independently bounded deadline.
        if self.arrival_deadline(
            primary.command_evaluation().evaluated_at(),
            checked,
            proposal.deadline(),
        )? != self.arrival_deadline(
            primary.command_evaluation().evaluated_at(),
            submitted,
            proposal.deadline(),
        )? {
            return Err(ReplayError::JointTimingContract);
        }
        self.activate_timed_arrival_stop(primary_id, stop_id, submitted, submitted, deadline)
    }

    fn activate_timed_arrival_stop(
        &mut self,
        primary_id: ActionId,
        stop_id: ActionId,
        selected: Timestamp,
        submitted: Timestamp,
        deadline: Timestamp,
    ) -> Result<(), ReplayError> {
        let (stop, target) = self.validate_arrival_stop(primary_id, stop_id, selected, deadline)?;
        if submitted.checked_duration_since(selected).is_err()
            || !deadline
                .checked_duration_since(submitted)
                .is_ok_and(|d| !d.is_zero())
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.install_joint_stop(
            &stop,
            submitted,
            deadline,
            crate::JointVerificationGoal::Arrive(target),
        );
        Ok(())
    }

    fn validate_arrival_stop(
        &self,
        primary_id: ActionId,
        stop_id: ActionId,
        at: Timestamp,
        deadline: Timestamp,
    ) -> Result<(kinetra_core::JointCommandEvidence, kinetra_core::JointAngle), ReplayError> {
        let checked = self
            .joint_checked_at
            .ok_or(ReplayError::JointOutcomeContract)?;
        at.checked_duration_since(checked)
            .map_err(|_| ReplayError::JointTimingContract)?;
        let (primary, stop) = self.joint_stop.ok_or(ReplayError::JointCommandContract)?;
        let command = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?;
        let state = self.joint_state.ok_or(ReplayError::JointOutcomeContract)?;
        let ack = self.joint_ack.ok_or(ReplayError::JointOutcomeContract)?;
        let proposal = self
            .semantic
            .as_ref()
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointOutcomeContract)?;
        let verifier = self
            .joint_verifier
            .ok_or(ReplayError::JointOutcomeContract)?;
        let kinetra_core::JointIntent::MoveTo(target) = *proposal.intent();
        let proof = verifier
            .verify(crate::JointVerificationGoal::Arrive(target), ack, state, at)
            .map_err(|_| ReplayError::JointOutcomeContract)?;
        let evaluation = primary.command_evaluation();
        if deadline != self.arrival_deadline(evaluation.evaluated_at(), at, proposal.deadline())? {
            return Err(ReplayError::JointTimingContract);
        }
        if self.fallback_active
            || self.pending.is_some()
            || self.joint_stop_admission.is_some()
            || primary != command.permit()
            || primary_id != primary.action_id()
            || stop_id != stop.permit().action_id()
            || !matches!(command.action(), kinetra_core::JointAction::Velocity(_))
            || state.source() != evaluation.state_source()
            || state.version() < evaluation.state_version()
            || !matches!(
                proof.mismatch(),
                None | Some(crate::JointVerificationMismatch::Moving)
            )
            || (state.observation().position().radians() - target.radians()).abs()
                > verifier.position_tolerance().radians()
            || !deadline
                .checked_duration_since(at)
                .is_ok_and(|duration| !duration.is_zero())
            || proposal
                .deadline()
                .checked_duration_since(deadline)
                .is_err()
            || stop
                .dispatch_before()
                .checked_duration_since(deadline)
                .is_err()
            || self
                .watchdog_valid_until
                .is_some_and(|until| until.checked_duration_since(deadline).is_err())
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        Ok((stop, target))
    }

    fn reject_joint_arrival_stop(
        &mut self,
        primary_id: ActionId,
        stop_id: ActionId,
        selected: Timestamp,
        attempted: Timestamp,
        deadline: Timestamp,
        observed: Timestamp,
    ) -> Result<(), ReplayError> {
        if self.phase != ReplayPhase::Observed || self.joint_fault_at.is_some() {
            return Err(ReplayError::JointCommandContract);
        }
        let (stop, _) = self.validate_arrival_stop(primary_id, stop_id, selected, deadline)?;
        if attempted.checked_duration_since(selected).is_err()
            || observed.checked_duration_since(attempted).is_err()
            || !deadline
                .checked_duration_since(attempted)
                .is_ok_and(|d| !d.is_zero())
            || attempted.domain() != stop.dispatch_before().domain()
            || attempted.as_nanos() >= stop.dispatch_before().as_nanos()
        {
            return Err(ReplayError::JointTimingContract);
        }
        self.joint_fault_at = Some(selected);
        self.joint_stop_failure = Some((ExecutionStage::Supervisor, observed));
        self.fallback_active = true;
        self.phase = ReplayPhase::JointCompletionEnded;
        Ok(())
    }

    fn install_joint_stop(
        &mut self,
        stop: &kinetra_core::JointCommandEvidence,
        at: Timestamp,
        deadline: Timestamp,
        goal: crate::JointVerificationGoal,
    ) {
        let reserved = stop.permit();
        self.permit = Some(ReplayPermit {
            evidence: reserved.permit_evidence(),
            remaining_uses: 0,
            resource_lease: reserved.resource_lease(),
            scope: reserved.scope(),
            validity: reserved.validity(),
        });
        self.permitted_action = Some(reserved);
        self.permit_used_at = Some(reserved.used_at());
        self.candidate_action = Some(reserved.action_id());
        self.candidate_state = Some((
            reserved.command_evaluation().state_source(),
            reserved.command_evaluation().state_version(),
        ));
        self.joint_command = Some(*stop);
        self.joint_stop_admission = Some((at, deadline));
        self.joint_stop_goal = Some(goal);
        self.joint_ack = None;
        self.joint_ack_received_at = None;
        self.joint_checked_at = None;
        self.joint_state = None;
        self.dispatched_at = None;
        self.acknowledged_at = None;
        self.phase = ReplayPhase::PermitUsed;
    }

    fn validate_joint_reception_before(&self, at: Timestamp) -> Result<(), ReplayError> {
        let received = self
            .joint_ack_received_at
            .ok_or(ReplayError::JointOutcomeContract)?;
        at.checked_duration_since(received)
            .map_err(|_| ReplayError::JointTimingContract)?;
        Ok(())
    }

    fn validate_joint_check(
        &self,
        state: kinetra_core::JointState,
        at: Timestamp,
    ) -> Result<(), ReplayError> {
        self.validate_joint_reception_before(at)?;
        let proposal = self
            .semantic
            .and_then(|semantic| semantic.joint_proposal)
            .ok_or(ReplayError::JointOutcomeContract)?;
        let deadline = self
            .joint_stop_admission
            .map_or(proposal.deadline(), |(_, deadline)| deadline);
        if !deadline
            .checked_duration_since(at)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(ReplayError::JointTimingContract);
        }
        let command = self
            .joint_command
            .ok_or(ReplayError::JointCommandContract)?;
        let evaluation = command.permit().command_evaluation();
        if state.source() != evaluation.state_source()
            || state.version() < evaluation.state_version()
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        let kinetra_core::JointIntent::MoveTo(target) = *proposal.intent();
        let goal = self
            .joint_stop_goal
            .unwrap_or(crate::JointVerificationGoal::Arrive(target));
        self.joint_verifier
            .ok_or(ReplayError::JointOutcomeContract)?
            .verify(
                goal,
                self.joint_ack.ok_or(ReplayError::JointOutcomeContract)?,
                state,
                at,
            )
            .map_err(|_| ReplayError::JointOutcomeContract)?;
        Ok(())
    }

    fn joint_stop_was_verified(&self, fallback: bool) -> bool {
        self.joint_checked_at.is_some_and(|at| {
            self.validate_joint_outcome(VerificationConclusion::Verified, at, fallback)
                .is_ok()
        })
    }

    fn validate_joint_outcome(
        &self,
        conclusion: VerificationConclusion,
        at: Timestamp,
        fallback: bool,
    ) -> Result<(), ReplayError> {
        use kinetra_core::VerificationEvidence;
        let Some(proposal) = self
            .semantic
            .as_ref()
            .and_then(|semantic| semantic.joint_proposal)
        else {
            return Ok(());
        };
        if self.joint_checked_at != Some(at) {
            return Err(ReplayError::JointOutcomeContract);
        }
        self.validate_joint_reception_before(at)?;
        if self
            .joint_stop_admission
            .is_some_and(|(_, deadline)| at.as_nanos() >= deadline.as_nanos())
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        let verifier = self
            .joint_verifier
            .ok_or(ReplayError::JointOutcomeContract)?;
        let command = self
            .joint_command
            .ok_or(ReplayError::JointOutcomeContract)?;
        let state = self.joint_state.ok_or(ReplayError::JointOutcomeContract)?;
        let ack = self.joint_ack.ok_or(ReplayError::JointOutcomeContract)?;
        if let Some(config) = self.joint_timing {
            let primary = self
                .joint_stop
                .map_or(command.permit(), |(primary, _)| primary);
            let holding = primary
                .command_evaluation()
                .evaluated_at()
                .checked_add(config.maximum_hold)
                .map_err(|_| ReplayError::JointTimingContract)?;
            if !fallback {
                let lease = self
                    .watchdog_valid_until
                    .ok_or(ReplayError::MissingSession)?;
                if at.as_nanos() >= holding.as_nanos() || at.as_nanos() >= lease.as_nanos() {
                    return Err(ReplayError::JointTimingContract);
                }
            }
        }
        let safety = command.permit().command_evaluation();
        if state.source() != safety.state_source() || state.version() < safety.state_version() {
            return Err(ReplayError::JointOutcomeContract);
        }
        let kinetra_core::JointIntent::MoveTo(target) = *proposal.intent();
        let goal = if fallback {
            self.joint_stop_goal
                .ok_or(ReplayError::JointOutcomeContract)?
        } else {
            crate::JointVerificationGoal::Arrive(target)
        };
        let proof = verifier
            .verify(goal, ack, state, at)
            .map_err(|_| ReplayError::JointOutcomeContract)?;
        if proof.conclusion() != conclusion
            || (conclusion == VerificationConclusion::Verified
                && (command.action() != kinetra_core::JointAction::Stop
                    || (!fallback && at.as_nanos() >= proposal.deadline().as_nanos())))
        {
            return Err(ReplayError::JointOutcomeContract);
        }
        Ok(())
    }

    fn apply_terminal(
        &mut self,
        kind: ExecutionEventKind,
        receipt: kinetra_core::ExecutionTerminalReceipt,
        previous_evidence_at: Option<Timestamp>,
    ) -> Result<(), ReplayError> {
        if matches!(
            self.phase,
            ReplayPhase::Start | ReplayPhase::Completed | ReplayPhase::Terminal
        ) {
            return Err(self.invalid_transition(kind));
        }
        self.validate_terminal(
            receipt.intent_id(),
            receipt.termination(),
            previous_evidence_at,
        )?;
        self.termination = Some(receipt.termination());
        self.pending = None;
        self.phase = ReplayPhase::Terminal;
        Ok(())
    }

    const fn invalid_transition(&self, event: ExecutionEventKind) -> ReplayError {
        ReplayError::InvalidTransition {
            phase: self.phase,
            event,
        }
    }

    fn validate_authority(
        &self,
        principal_id: PrincipalId,
        capability_id: CapabilityId,
        device_id: DeviceId,
    ) -> Result<(), ReplayError> {
        let context = self.context()?;
        require_id(
            ReplayEvidenceField::Principal,
            context.principal.as_u128(),
            principal_id.as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Capability,
            context.capability.as_u128(),
            capability_id.as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Device,
            context.device.as_u128(),
            device_id.as_u128(),
        )
    }

    fn validate_context(
        &self,
        intent_id: IntentId,
        principal_id: PrincipalId,
        capability_id: CapabilityId,
        device_id: DeviceId,
    ) -> Result<(), ReplayError> {
        let expected_intent = if let Some(context) = self.context {
            context.intent
        } else {
            self.semantic()?.intent
        };
        require_id(
            ReplayEvidenceField::Intent,
            expected_intent.as_u128(),
            intent_id.as_u128(),
        )?;
        self.validate_authority(principal_id, capability_id, device_id)
    }

    fn validate_action(&self, action_id: ActionId) -> Result<(), ReplayError> {
        let expected = self.candidate_action.ok_or(ReplayError::MissingCandidate)?;
        require_id(
            ReplayEvidenceField::Action,
            expected.as_u128(),
            action_id.as_u128(),
        )
    }

    fn validate_candidate_state(&self, evaluation: SafetyEvaluation) -> Result<(), ReplayError> {
        let (expected_source, expected_version) =
            self.candidate_state.ok_or(ReplayError::MissingCandidate)?;
        require_id(
            ReplayEvidenceField::StateSource,
            expected_source.as_u128(),
            evaluation.state_source().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::StateVersion,
            u128::from(expected_version.get()),
            u128::from(evaluation.state_version().get()),
        )
    }

    fn validate_device(&self, device_id: DeviceId) -> Result<(), ReplayError> {
        let context = self.context()?;
        require_id(
            ReplayEvidenceField::Device,
            context.device.as_u128(),
            device_id.as_u128(),
        )
    }

    fn validate_subject_authority(&self, subject: PermitSubject) -> Result<(), ReplayError> {
        let expected = self
            .authority_id
            .ok_or(ReplayError::MissingAuthorityEvidence)?;
        require_id(
            ReplayEvidenceField::Authority,
            expected.as_u128(),
            subject.authority_id().as_u128(),
        )
    }

    fn validate_permit_use(
        &mut self,
        evidence: &kinetra_core::PermittedActionEvidence,
        remaining_uses: u32,
    ) -> Result<(), ReplayError> {
        let command = self
            .command_evidence
            .ok_or(ReplayError::MissingCommandEvidence)?;
        let permit = self
            .permit
            .as_mut()
            .ok_or(ReplayError::MissingPermitValidity)?;
        if evidence.scope() != permit.scope {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::Scope,
            });
        }
        if evidence.validity() != permit.validity {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::Validity,
            });
        }
        if evidence.permit_evidence() != permit.evidence {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::IntentSafetyEvidence,
            });
        }
        if evidence.resource_lease() != permit.resource_lease {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::ResourceLease,
            });
        }
        if evidence.command_evaluation() != command.evaluation
            || evidence.command_finding() != command.finding
        {
            return Err(ReplayError::PermitContractMismatch {
                field: ReplayPermitField::CommandSafetyEvidence,
            });
        }
        evidence
            .used_at()
            .checked_duration_since(permit.validity.issued_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if evidence.used_at().as_nanos() >= permit.validity.expires_at().as_nanos() {
            return Err(ReplayError::PermitUseOutsideValidity {
                issued_at: permit.validity.issued_at(),
                expires_at: permit.validity.expires_at(),
                used_at: evidence.used_at(),
            });
        }
        let expected = permit
            .remaining_uses
            .checked_sub(1)
            .ok_or(ReplayError::PermitUseExhausted)?;
        if remaining_uses != expected {
            return Err(ReplayError::PermitUseCountMismatch {
                expected,
                actual: remaining_uses,
            });
        }
        permit.remaining_uses = remaining_uses;
        Ok(())
    }

    fn permit(&self) -> Result<&ReplayPermit, ReplayError> {
        self.permit
            .as_ref()
            .ok_or(ReplayError::MissingPermitValidity)
    }

    fn validate_session(&self, session_id: SessionId) -> Result<(), ReplayError> {
        let expected = self.watchdog_session.ok_or(ReplayError::MissingSession)?;
        require_id(
            ReplayEvidenceField::Session,
            expected.as_u128(),
            session_id.as_u128(),
        )
    }

    fn validate_terminal(
        &self,
        intent_id: IntentId,
        termination: ExecutionTermination,
        previous_evidence_at: Option<Timestamp>,
    ) -> Result<(), ReplayError> {
        let expected_intent = if let Some(context) = self.context {
            context.intent
        } else {
            self.semantic()?.intent
        };
        require_id(
            ReplayEvidenceField::Intent,
            expected_intent.as_u128(),
            intent_id.as_u128(),
        )?;
        if let Some(expected) = self.pending {
            match self.pending_terminal_match(expected, termination) {
                PendingTerminalMatch::Cause => {
                    let expected_at = self
                        .pending_occurred_at
                        .ok_or(ReplayError::MissingPendingOccurrenceTime)?;
                    if termination.occurred_at() != expected_at {
                        return Err(ReplayError::TerminalOccurrenceMismatch {
                            expected: expected_at,
                            actual: termination.occurred_at(),
                        });
                    }
                }
                PendingTerminalMatch::LaterFallbackFailure => {
                    validate_terminal_after(termination, previous_evidence_at)?;
                }
                PendingTerminalMatch::Mismatch => return Err(ReplayError::TerminalMismatch),
            }
        } else {
            if !self.terminal_is_legal(termination) {
                return Err(ReplayError::TerminalMismatch);
            }
            validate_terminal_after(termination, previous_evidence_at)?;
        }
        Ok(())
    }

    fn pending_terminal_match(
        &self,
        expected: PendingTermination,
        termination: ExecutionTermination,
    ) -> PendingTerminalMatch {
        let direct_match = direct_pending_terminal_matches(expected, termination);
        let deadline_matches = matches!(
            (expected, termination),
            (
                PendingTermination::DeadlineExceeded(expected_stage),
                ExecutionTermination::Failed {
                    stage,
                    reason: ExecutionFailureReason::DeadlineExceeded,
                    ..
                },
            ) if stage == expected_stage
        );
        let world_matches = matches!(
            (expected, termination),
            (PendingTermination::WorldPrecondition(expected_stage),
             ExecutionTermination::Failed { stage, reason: ExecutionFailureReason::WorldPreconditionFailed, .. })
            if stage == expected_stage
        );
        let cancellation_matches = matches!(
            (expected, termination),
            (
                PendingTermination::Cancellation(expected_reason),
                ExecutionTermination::Cancelled { reason, .. },
            ) if reason == expected_reason
        );
        let emergency_matches = matches!(
            (expected, termination),
            (
                PendingTermination::EmergencyStop,
                ExecutionTermination::Interrupted { finding, .. },
            ) if finding.reason() == kinetra_core::SafetyReason::EmergencyStop
        );
        let failed_fallback_observation = self.phase == ReplayPhase::Acknowledged
            && matches!(
                termination,
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Observation,
                    reason: ExecutionFailureReason::ObservationInvalid,
                    ..
                }
            );
        let fallback_failure = self.fallback_active
            && (failed_fallback_observation
                || matches!(
                    termination,
                    ExecutionTermination::Failed {
                        reason: ExecutionFailureReason::FallbackUnavailable,
                        ..
                    } | ExecutionTermination::Failed {
                        stage: ExecutionStage::Verification,
                        reason: ExecutionFailureReason::VerificationInvalid,
                        ..
                    }
                ));
        if semantic_terminal_matches(expected, termination)
            || direct_match
            || world_matches
            || deadline_matches
            || cancellation_matches
            || emergency_matches
        {
            PendingTerminalMatch::Cause
        } else if fallback_failure {
            PendingTerminalMatch::LaterFallbackFailure
        } else {
            PendingTerminalMatch::Mismatch
        }
    }

    fn terminal_is_legal(&self, termination: ExecutionTermination) -> bool {
        match termination {
            ExecutionTermination::Cancelled { .. } | ExecutionTermination::Interrupted { .. } => {
                false
            }
            ExecutionTermination::Failed { stage, .. } => {
                stage == ExecutionStage::Recording
                    || matches!(
                        (self.phase, stage),
                        (ReplayPhase::SkillInvoked, ExecutionStage::Capability)
                            | (ReplayPhase::CapabilityEvaluated, ExecutionStage::Skill)
                            | (ReplayPhase::IntentProposed, ExecutionStage::Requested)
                            | (ReplayPhase::Requested, ExecutionStage::Authority)
                            | (ReplayPhase::AuthorityAllowed, ExecutionStage::IntentSafety)
                            | (
                                ReplayPhase::IntentPermitted
                                    | ReplayPhase::CommandApproved
                                    | ReplayPhase::PermitUsed,
                                ExecutionStage::Permit
                            )
                            | (
                                ReplayPhase::PermitIssued | ReplayPhase::Observed,
                                ExecutionStage::Policy
                            )
                            | (
                                ReplayPhase::CandidateProduced,
                                ExecutionStage::CommandSafety
                            )
                            | (ReplayPhase::PermitUsed, ExecutionStage::Dispatch)
                            | (ReplayPhase::Dispatched, ExecutionStage::Acknowledgement)
                            | (ReplayPhase::Acknowledged, ExecutionStage::Observation)
                            | (ReplayPhase::Observed, ExecutionStage::Verification)
                    )
            }
        }
    }

    fn context(&self) -> Result<ReplayContext, ReplayError> {
        self.context.ok_or(ReplayError::MissingRequestContext)
    }

    fn semantic(&self) -> Result<SemanticReplayContext, ReplayError> {
        self.semantic.ok_or(ReplayError::MissingSemanticContext)
    }

    fn validate_proposal<I>(&self, proposal: &IntentProposal<I>) -> Result<(), ReplayError> {
        let semantic = self.semantic()?;
        require_id(
            ReplayEvidenceField::Invocation,
            semantic.invocation.as_u128(),
            proposal.invocation_id().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Skill,
            semantic.skill.as_u128(),
            proposal.skill_id().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::SkillRevision,
            u128::from(semantic.revision.get()),
            u128::from(proposal.revision().get()),
        )?;
        require_id(
            ReplayEvidenceField::Intent,
            semantic.intent.as_u128(),
            proposal.intent_id().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Principal,
            semantic.principal.as_u128(),
            proposal.principal_id().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Session,
            semantic.session.as_u128(),
            proposal.session_id().as_u128(),
        )?;
        require_id(
            ReplayEvidenceField::Capability,
            semantic.capability.as_u128(),
            proposal.capability_id().as_u128(),
        )?;
        if proposal.deadline() != semantic.deadline {
            return Err(ReplayError::ProposalDeadlineMismatch);
        }
        let availability = semantic
            .availability
            .ok_or(ReplayError::MissingCapabilityEvaluation)?;
        if proposal.availability() != availability {
            return Err(ReplayError::CapabilityEvaluationMismatch);
        }
        Ok(())
    }

    fn finish(self) -> Result<ReplaySummary, ReplayError> {
        if self.events_replayed == 0 {
            return Err(ReplayError::ExecutionNotFound(self.execution_id));
        }
        Ok(ReplaySummary {
            recording_handoff_failure: self.recording_handoff_failure,
            conclusion: self.conclusion,
            events_replayed: self.events_replayed,
            execution_id: self.execution_id,
            phase: self.phase,
            termination: self.termination,
        })
    }
}

fn direct_pending_terminal_matches(
    expected: PendingTermination,
    termination: ExecutionTermination,
) -> bool {
    matches!(
        (expected, termination),
        (
            PendingTermination::AuthorityRejected,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Authority,
                reason: ExecutionFailureReason::AuthorityDenied,
                ..
            },
        ) | (
            PendingTermination::IntentRejected,
            ExecutionTermination::Failed {
                stage: ExecutionStage::IntentSafety,
                reason: ExecutionFailureReason::IntentRejected,
                ..
            },
        ) | (
            PendingTermination::CommandRejected,
            ExecutionTermination::Failed {
                stage: ExecutionStage::CommandSafety,
                reason: ExecutionFailureReason::CommandRejected,
                ..
            },
        ) | (
            PendingTermination::CommandInterrupted,
            ExecutionTermination::Interrupted { .. },
        ) | (
            PendingTermination::PolicyFailure,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Policy,
                reason: ExecutionFailureReason::PolicyFailed
                    | ExecutionFailureReason::StateUnavailable,
                ..
            },
        ) | (
            PendingTermination::JointOwnerFailure,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Acknowledgement,
                reason: ExecutionFailureReason::DeviceFailed,
                ..
            },
        ) | (
            PendingTermination::WatchdogExpired,
            ExecutionTermination::Cancelled {
                reason: kinetra_core::CancellationReason::SessionEnded,
                ..
            },
        ) | (
            PendingTermination::RecordingDegraded,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Recording,
                reason: ExecutionFailureReason::RecordingDegraded,
                ..
            },
        ) | (
            PendingTermination::PermitReserve,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::PermitInvalid,
                ..
            },
        ) | (
            PendingTermination::FallbackFailed,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Verification,
                reason: ExecutionFailureReason::FallbackFailed,
                ..
            },
        )
    )
}

fn replay_rejection_matches(
    expected: &MotionModelInput,
    receipt: &MotionModelReceipt,
    reason: ModelInferenceRejectionReason,
    rejected_at: Timestamp,
) -> bool {
    if receipt.input() != *expected {
        return matches!(
            reason,
            ModelInferenceRejectionReason::LineageMismatch(
                ModelLineageField::Inference | ModelLineageField::StateView
            )
        );
    }
    match (receipt.outcome(), reason) {
        (ModelInferenceOutcome::Completed(_), ModelInferenceRejectionReason::ModelUnavailable) => {
            !receipt
                .eligibility()
                .is_some_and(|evidence| evidence.is_eligible_for(expected).unwrap_or(false))
        }
        (
            ModelInferenceOutcome::Completed(output),
            ModelInferenceRejectionReason::LineageMismatch(ModelLineageField::Inference),
        ) => output.inference_id() != expected.inference_id(),
        (
            ModelInferenceOutcome::Completed(output),
            ModelInferenceRejectionReason::DeadlineMissed,
        ) => {
            output.completed_at().domain() != expected.deadline().domain()
                || output.completed_at().as_nanos() >= expected.deadline().as_nanos()
        }
        (
            ModelInferenceOutcome::DeadlineMissed { .. },
            ModelInferenceRejectionReason::DeadlineMissed,
        )
        | (
            ModelInferenceOutcome::InvalidOutput { .. },
            ModelInferenceRejectionReason::InvalidOutput,
        )
        | (
            ModelInferenceOutcome::ModelUnavailable { .. },
            ModelInferenceRejectionReason::ModelUnavailable,
        )
        | (ModelInferenceOutcome::Cancelled { .. }, ModelInferenceRejectionReason::Cancelled) => {
            true
        }
        (
            ModelInferenceOutcome::BackendFailed { failure, .. },
            ModelInferenceRejectionReason::BackendFailed(code),
        ) => failure.code() == code,
        // Runtime state/context rejection precedes inspecting the backend's
        // outcome, including failed or locally abandoned inference attempts.
        (_, ModelInferenceRejectionReason::StateExpired) => {
            rejected_at.domain() == expected.state_valid_until().domain()
                && rejected_at.as_nanos() >= expected.state_valid_until().as_nanos()
        }
        (_, ModelInferenceRejectionReason::LineageMismatch(field)) => !matches!(
            field,
            ModelLineageField::Inference | ModelLineageField::StateView
        ),
        _ => false,
    }
}

/// Failure to validate or reconstruct causal episode history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    /// World selection, decision, command or measured outcome contradicts trusted causality.
    WorldEvidence(WorldReplayViolation),
    /// Joint holding/Stop budgets are absent, invalid or contradict the recorded deadline.
    JointTimingContract,
    /// Joint command evidence is missing, duplicated, mismatched, or its dispatch window expired.
    JointCommandContract,
    /// Joint verification lacks trusted configuration or contradicts measured feedback.
    JointOutcomeContract,
    /// Recorder history was overwritten and is not complete.
    IncompleteHistory(EventLoss),
    /// A process generation ended before trusted terminal evidence was retained.
    EvidenceInterruptedByWorkerLoss,
    /// No episode event was supplied.
    EmptyStream,
    /// Events in one stream claimed different episode identifiers.
    EpisodeMismatch {
        /// Episode established by the first event.
        expected: EpisodeId,
        /// Episode carried by a later event.
        actual: EpisodeId,
    },
    /// Episode sequence was missing, duplicated, or out of order.
    SequenceGap {
        /// Next required episode sequence.
        expected: EventSequence,
        /// Sequence actually observed.
        actual: EventSequence,
    },
    /// No sequence exists after `u64::MAX`.
    SequenceOverflow,
    /// Two retained events reused the same stable identifier.
    DuplicateEventId(EventId),
    /// Event recording time moved backwards or crossed clock domains.
    InvalidStreamTime(TimeError),
    /// Execution evidence moved backwards or crossed clock domains.
    InvalidEvidenceTime(TimeError),
    /// Model inference, selection, or policy-join evidence was contradictory.
    ModelEvidence(ModelReplayViolation),
    /// Dispatch evidence occurred at or after the permit's exclusive expiry.
    DispatchOutsidePermit {
        /// Dispatch instant carried by the event.
        dispatched_at: Timestamp,
        /// Exclusive permit deadline established at issuance.
        expires_at: Timestamp,
    },
    /// Acknowledgement evidence referred to a different dispatch instant.
    AcknowledgementDispatchMismatch {
        /// Dispatch instant established by the preceding event.
        expected: Timestamp,
        /// Dispatch instant claimed inside the acknowledgement.
        actual: Timestamp,
    },
    /// A policy soft deadline did not leave a valid permit fallback window.
    InvalidPolicyDeadline {
        /// Permit issuance time.
        issued_at: Timestamp,
        /// Exclusive permit expiry.
        expires_at: Timestamp,
        /// Deadline carried by the event.
        deadline_at: Timestamp,
    },
    /// Deadline evidence did not satisfy the selected stage's boundary rule.
    DeadlineBoundaryNotCrossed {
        /// Stage whose boundary semantics were checked.
        stage: ExecutionStage,
        /// Declared boundary carried by the event.
        deadline_at: Timestamp,
        /// Claimed detection time.
        detected_at: Timestamp,
    },
    /// No event for the requested execution was found.
    ExecutionNotFound(ExecutionId),
    /// Event stage is illegal from the reconstructed phase.
    InvalidTransition {
        /// Phase before applying the event.
        phase: ReplayPhase,
        /// Event that could not legally follow.
        event: ExecutionEventKind,
    },
    /// An identifier contradicted earlier execution evidence.
    EvidenceMismatch {
        /// Causal field that differed.
        field: ReplayEvidenceField,
        /// Stable numeric value established earlier.
        expected: u128,
        /// Stable numeric value carried by the new event.
        actual: u128,
    },
    /// A permit use contradicted the immutable contract recorded at issuance.
    PermitContractMismatch {
        /// Contract component that did not match.
        field: ReplayPermitField,
    },
    /// The event's post-use counter did not decrement by exactly one.
    PermitUseCountMismatch {
        /// Counter required by the previously reconstructed permit state.
        expected: u32,
        /// Counter claimed by the event.
        actual: u32,
    },
    /// A permit-use event appeared after all finite uses were consumed.
    PermitUseExhausted,
    /// Permit use occurred outside the issued half-open validity interval.
    PermitUseOutsideValidity {
        /// Inclusive permit issuance time.
        issued_at: Timestamp,
        /// Exclusive permit expiry time.
        expires_at: Timestamp,
        /// Claimed permit-use time.
        used_at: Timestamp,
    },
    /// An action-dependent event appeared without a policy candidate.
    MissingCandidate,
    /// A watchdog event appeared before the owning session was armed.
    MissingSession,
    /// A resource-loss event appeared without a permit-bound lease.
    MissingResourceLease,
    /// Trigger evidence appeared before permit validity was established.
    MissingPermitValidity,
    /// Permit subject appeared before an allowed authority was established.
    MissingAuthorityEvidence,
    /// Accepted authority is expired at admission or its own evaluation.
    AuthorityValidity,
    /// Permit issuance appeared without the preceding intent-safety evidence.
    MissingIntentSafetyEvidence,
    /// Permit use appeared without the immediately preceding command approval.
    MissingCommandEvidence,
    /// Dispatch evidence appeared without the preceding permit-use instant.
    MissingPermitUseTime,
    /// Acknowledgement appeared without a preceding dispatch instant.
    MissingDispatchTime,
    /// A pending terminal cause had no retained occurrence timestamp.
    MissingPendingOccurrenceTime,
    /// Fallback evidence contradicted the permit-declared orphan behavior.
    FallbackBehaviorMismatch {
        /// Behavior established by permit issuance.
        expected: OrphanBehavior,
        /// Behavior claimed by fallback evidence.
        actual: OrphanBehavior,
    },
    /// An event requiring request identity appeared without request evidence.
    MissingRequestContext,
    /// A semantic event appeared without preceding skill invocation evidence.
    MissingSemanticContext,
    /// A proposal appeared without retained capability evaluation evidence.
    MissingCapabilityEvaluation,
    /// A proposal replaced the exact capability evidence previously evaluated.
    CapabilityEvaluationMismatch,
    /// A proposal changed the invocation's exclusive deadline.
    ProposalDeadlineMismatch,
    /// A terminal receipt changed the occurrence time of its recorded cause.
    TerminalOccurrenceMismatch {
        /// Cause time established by rejection, trigger, or cancellation evidence.
        expected: Timestamp,
        /// Cause time claimed by the terminal receipt.
        actual: Timestamp,
    },
    /// A rejection/interruption was followed by the wrong terminal category.
    TerminalMismatch,
}

impl fmt::Display for ReplayError {
    #[allow(clippy::too_many_lines)]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorldEvidence(reason) => {
                write!(formatter, "World replay evidence is invalid: {reason:?}")
            }
            Self::IncompleteHistory(loss) => write!(
                formatter,
                "replay history is incomplete: {} event(s) overwritten before sequence {}",
                loss.dropped_events(),
                loss.first_retained_sequence().get()
            ),
            Self::EvidenceInterruptedByWorkerLoss => {
                formatter.write_str("replay evidence ended when its worker generation was lost")
            }
            Self::EmptyStream => formatter.write_str("replay stream is empty"),
            Self::EpisodeMismatch { expected, actual } => {
                write!(
                    formatter,
                    "episode mismatch: expected {expected}, got {actual}"
                )
            }
            Self::SequenceGap { expected, actual } => write!(
                formatter,
                "event sequence gap: expected {}, got {}",
                expected.get(),
                actual.get()
            ),
            Self::SequenceOverflow => {
                formatter.write_str("event sequence overflowed during replay")
            }
            Self::DuplicateEventId(event_id) => write!(formatter, "duplicate event id {event_id}"),
            Self::InvalidStreamTime(error) => write!(formatter, "invalid stream time: {error}"),
            Self::InvalidEvidenceTime(error) => write!(
                formatter,
                "execution evidence did not advance causally: {error}"
            ),
            Self::ModelEvidence(violation) => {
                write!(
                    formatter,
                    "model replay evidence is inconsistent: {violation:?}"
                )
            }
            Self::DispatchOutsidePermit {
                dispatched_at,
                expires_at,
            } => write!(
                formatter,
                "dispatch at {}ns is outside the permit ending at {}ns",
                dispatched_at.as_nanos(),
                expires_at.as_nanos()
            ),
            Self::InvalidPolicyDeadline {
                issued_at,
                expires_at,
                deadline_at,
            } => write!(
                formatter,
                "policy deadline {}ns is outside permit interval [{}ns, {}ns)",
                deadline_at.as_nanos(),
                issued_at.as_nanos(),
                expires_at.as_nanos()
            ),
            Self::DeadlineBoundaryNotCrossed {
                stage,
                deadline_at,
                detected_at,
            } => write!(
                formatter,
                "{stage:?} deadline boundary at {}ns was not crossed by detection at {}ns",
                deadline_at.as_nanos(),
                detected_at.as_nanos()
            ),
            Self::JointTimingContract => {
                formatter.write_str("joint supervision timing does not match commissioned budgets")
            }
            Self::JointOutcomeContract => {
                formatter.write_str("joint outcome lacks configured, coherent physical evidence")
            }
            Self::JointCommandContract => formatter.write_str(
                "joint command does not match the consumed permit or live dispatch window",
            ),
            Self::ExecutionNotFound(execution_id) => {
                write!(
                    formatter,
                    "execution {execution_id} is absent from replay stream"
                )
            }
            Self::InvalidTransition { phase, event } => {
                write!(
                    formatter,
                    "event {event:?} is invalid after replay phase {phase:?}"
                )
            }
            Self::EvidenceMismatch {
                field,
                expected,
                actual,
            } => write!(
                formatter,
                "replay evidence mismatch for {field:?}: expected {expected:032x}, got {actual:032x}"
            ),
            Self::AcknowledgementDispatchMismatch { .. }
            | Self::PermitContractMismatch { .. }
            | Self::PermitUseCountMismatch { .. }
            | Self::PermitUseExhausted
            | Self::PermitUseOutsideValidity { .. }
            | Self::MissingCandidate
            | Self::MissingSession
            | Self::MissingResourceLease
            | Self::MissingPermitValidity
            | Self::AuthorityValidity
            | Self::MissingAuthorityEvidence
            | Self::MissingIntentSafetyEvidence
            | Self::MissingCommandEvidence
            | Self::MissingPermitUseTime
            | Self::MissingDispatchTime
            | Self::MissingPendingOccurrenceTime
            | Self::FallbackBehaviorMismatch { .. }
            | Self::MissingRequestContext
            | Self::MissingSemanticContext
            | Self::MissingCapabilityEvaluation
            | Self::CapabilityEvaluationMismatch
            | Self::ProposalDeadlineMismatch
            | Self::TerminalOccurrenceMismatch { .. }
            | Self::TerminalMismatch => format_permit_replay_error(self, formatter),
        }
    }
}

const fn semantic_terminal_matches(
    expected: PendingTermination,
    termination: ExecutionTermination,
) -> bool {
    matches!(
        (expected, termination),
        (
            PendingTermination::SkillFailed,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Skill,
                reason: ExecutionFailureReason::SkillFailed,
                ..
            },
        ) | (
            PendingTermination::CapabilityUnavailable,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Capability,
                reason: ExecutionFailureReason::CapabilityUnavailable,
                ..
            },
        )
    )
}

fn format_permit_replay_error(
    error: &ReplayError,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match error {
        ReplayError::AcknowledgementDispatchMismatch { expected, actual } => write!(
            formatter,
            "acknowledgement dispatch time {}ns differs from recorded dispatch {}ns",
            actual.as_nanos(),
            expected.as_nanos()
        ),
        ReplayError::PermitContractMismatch { field } => {
            write!(formatter, "permit use contradicts issued {field:?}")
        }
        ReplayError::PermitUseCountMismatch { expected, actual } => write!(
            formatter,
            "permit remaining-use count mismatch: expected {expected}, got {actual}"
        ),
        ReplayError::PermitUseExhausted => {
            formatter.write_str("permit-use evidence exceeds the finite use limit")
        }
        ReplayError::PermitUseOutsideValidity {
            issued_at,
            expires_at,
            used_at,
        } => write!(
            formatter,
            "permit use at {}ns is outside interval [{}ns, {}ns)",
            used_at.as_nanos(),
            issued_at.as_nanos(),
            expires_at.as_nanos()
        ),
        ReplayError::MissingCandidate => {
            formatter.write_str("replay event has no policy candidate")
        }
        ReplayError::MissingSession => formatter.write_str("replay event has no owning session"),
        ReplayError::MissingResourceLease => {
            formatter.write_str("replay event has no permit-bound resource lease")
        }
        ReplayError::MissingPermitValidity => {
            formatter.write_str("replay event has no issued permit contract")
        }
        ReplayError::AuthorityValidity => formatter.write_str("accepted authority is expired"),
        ReplayError::MissingAuthorityEvidence => {
            formatter.write_str("replay permit has no allowed authority evidence")
        }
        ReplayError::MissingIntentSafetyEvidence => {
            formatter.write_str("replay permit has no intent-safety evidence")
        }
        ReplayError::MissingCommandEvidence => {
            formatter.write_str("replay permit use has no command-safety evidence")
        }
        ReplayError::MissingPermitUseTime => {
            formatter.write_str("replay dispatch has no permit-use time evidence")
        }
        ReplayError::MissingDispatchTime => {
            formatter.write_str("replay acknowledgement has no dispatch time evidence")
        }
        ReplayError::MissingPendingOccurrenceTime => {
            formatter.write_str("replay terminal cause has no occurrence time evidence")
        }
        ReplayError::FallbackBehaviorMismatch { expected, actual } => write!(
            formatter,
            "fallback behavior {actual:?} differs from permit behavior {expected:?}"
        ),
        ReplayError::MissingRequestContext => {
            formatter.write_str("replay event has no request identity context")
        }
        ReplayError::MissingSemanticContext => {
            formatter.write_str("replay event has no skill invocation context")
        }
        ReplayError::MissingCapabilityEvaluation => {
            formatter.write_str("proposal has no preceding capability evaluation")
        }
        ReplayError::CapabilityEvaluationMismatch => {
            formatter.write_str("proposal replaced recorded capability evaluation evidence")
        }
        ReplayError::ProposalDeadlineMismatch => {
            formatter.write_str("proposal deadline differs from skill invocation deadline")
        }
        ReplayError::TerminalOccurrenceMismatch { expected, actual } => write!(
            formatter,
            "terminal occurrence at {}ns differs from causal evidence at {}ns",
            actual.as_nanos(),
            expected.as_nanos()
        ),
        ReplayError::TerminalMismatch => {
            formatter.write_str("terminal receipt does not match the pending outcome")
        }
        _ => formatter.write_str("replay error display classification mismatch"),
    }
}

impl Error for ReplayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidStreamTime(error) | Self::InvalidEvidenceTime(error) => Some(error),
            _ => None,
        }
    }
}

fn validate_episode(
    event: &ExecutionEvent,
    episode_id: &mut Option<EpisodeId>,
) -> Result<(), ReplayError> {
    match *episode_id {
        Some(expected) if expected != event.episode_id() => Err(ReplayError::EpisodeMismatch {
            expected,
            actual: event.episode_id(),
        }),
        Some(_) => Ok(()),
        None => {
            *episode_id = Some(event.episode_id());
            Ok(())
        }
    }
}

fn require_id(field: ReplayEvidenceField, expected: u128, actual: u128) -> Result<(), ReplayError> {
    if expected == actual {
        Ok(())
    } else {
        Err(ReplayError::EvidenceMismatch {
            field,
            expected,
            actual,
        })
    }
}

fn validate_terminal_after(
    termination: ExecutionTermination,
    previous_evidence_at: Option<Timestamp>,
) -> Result<(), ReplayError> {
    if let Some(previous) = previous_evidence_at {
        termination
            .occurred_at()
            .checked_duration_since(previous)
            .map_err(ReplayError::InvalidEvidenceTime)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
