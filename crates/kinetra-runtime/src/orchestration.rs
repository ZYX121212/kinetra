use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityGrant, CommandBlocked,
    CommandSafetyDecision, DeviceDispatchAck, EpisodeId, EventId, ExecutionFailureReason,
    ExecutionId, ExecutionPermit, ExecutionReceipt, ExecutionStage, ExecutionTerminalReceipt,
    ExecutionTermination, FallbackTrigger, InferenceId, IntentSafetyDecision, ModelDescriptor,
    ModelFallbackSelection, ModelInferenceOutcome, ModelInferenceRejectionReason,
    ModelLineageField, ModelPolicySelection, MotionAction, MotionDevice, MotionIntent,
    MotionModelInput, MotionModelReceipt, MotionObservation, OrphanBehavior, PermitStateEvidence,
    PermitSubject, PermittedAction, PermittedActionEvidence, PlanarPose, PolicyOutput,
    SafetyApprovedAction, StateFieldLineage, StateSnapshot, StateViewLineage, Timestamp,
    VerificationConclusion,
};

use crate::{
    BoundedEventRecorder, EventBufferCapacity, EventLoss, MotionSafetyRuntime, MotionSkillRequest,
    MotionVerifier, MoveToPolicy, MoveToPolicyError, RecordedEvents,
};

mod contract;
mod control_loop;
mod fallback;
mod observation;
mod observed_dispatch;
mod state;
mod supervisor;
mod world_motion;

pub use world_motion::{
    VisualCalibrationAcceptanceError, VisualCalibrationSource, WorldMotionExecutionOrchestrator,
    WorldMotionPreconditionError, WorldMotionProfile, WorldMotionProjection,
    WorldMotionVerificationProgress,
};

use contract::MotionDeadlineTrigger;
use contract::check_time;
pub use contract::{
    MotionAdmissionConfig, MotionCancellationRequest, MotionCancellationStatus, MotionCycleTiming,
    MotionExecutionError, MotionExecutionField, MotionExecutionPhase, MotionExecutionReceipt,
    MotionExecutionRequest, MotionFallbackTiming, MotionObservationProgress, MotionPolicyDeadline,
    MotionPolicyDeadlineError, MotionStepOutcome, MotionTimingError, MotionTimingRelation,
    MotionVerificationTiming, SessionLease, SessionLeaseError, WatchdogStatus,
};
pub use control_loop::{
    MotionControlCycle, MotionControlCycleStatus, MotionControlLoop, MotionControlLoopError,
    MotionControlOperation, MotionControlOperationKind, MotionControlProgress,
    MotionControlTimingError, MotionControlTimingRelation,
};
use observed_dispatch::{CycleClock, CycleStage};
pub use supervisor::{
    MotionSupervisor, MotionSupervisorCadence, MotionSupervisorCadenceError, MotionSupervisorError,
    MotionSupervisorStatus, MotionSupervisorTick,
};

#[derive(Debug)]
struct ActiveMotionExecution {
    approved_intent: MotionIntent,
    external_watchdog_clearance: Option<Timestamp>,
    lease: SessionLease,
    permit: ExecutionPermit,
    target: PlanarPose,
}

#[derive(Debug, Clone, Copy)]
struct PendingDispatch {
    acknowledgement: DeviceDispatchAck,
    action_evidence: PermittedActionEvidence,
    completion: PendingCompletion,
    target: PlanarPose,
    observation_attempt: Option<PendingObservationAttempt>,
}

#[derive(Debug, Clone, Copy)]
struct PendingObservationAttempt {
    started_at: Timestamp,
    result: Result<MotionObservation, ()>,
}

#[derive(Debug, Clone, Copy)]
struct PendingVerification {
    acknowledgement: DeviceDispatchAck,
    action_evidence: PermittedActionEvidence,
    completion: PendingCompletion,
    observation: MotionObservation,
    observation_recorded_at: Timestamp,
    target: PlanarPose,
}

#[derive(Debug, Clone, Copy)]
enum PendingCompletion {
    Continue,
    Verify,
    Fallback(ExecutionTermination),
}

#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "the selected policy retains fixed state-view lineage evidence"
)]
enum ModelPolicyResolution {
    Selected(PolicyOutput<MotionAction>),
    FallbackFailed(MoveToPolicyError),
}

type ActionApproval =
    Result<(SafetyApprovedAction<MotionAction>, PendingCompletion), ExecutionTermination>;

/// Runtime-owned V0.1 motion execution state machine.
///
/// This orchestrator owns the non-cloneable permit and legal stage transitions,
/// automatically records typed evidence, and only hands a permit-bound action
/// to a trusted [`MotionDevice`] implementation. It is synchronous and performs
/// no network, AI, cloud, or telemetry waits.
#[derive(Debug)]
pub struct MotionExecutionOrchestrator {
    world: Option<world_motion::WorldExecutionContext>,
    calibration_source: Option<Box<world_motion::VisualCalibrationSource>>,
    last_visual_checked_at: Option<Timestamp>,
    active: Option<ActiveMotionExecution>,
    completed_receipt: Option<MotionExecutionReceipt>,
    event_ids_exhausted: bool,
    last_recorded_at: Option<Timestamp>,
    next_event_id: u128,
    pending_dispatch: Option<PendingDispatch>,
    pending_model_input: Option<MotionModelInput>,
    pending_verification: Option<PendingVerification>,
    phase: MotionExecutionPhase,
    policy: MoveToPolicy,
    recorder: BoundedEventRecorder,
    safety: MotionSafetyRuntime,
    terminal_receipt: Option<ExecutionTerminalReceipt>,
    verifier: MotionVerifier,
}

impl MotionExecutionOrchestrator {
    /// Creates a ready orchestrator with fixed-capacity episode storage.
    #[must_use]
    pub fn new(
        episode_id: EpisodeId,
        event_capacity: EventBufferCapacity,
        first_event_id: EventId,
        policy: MoveToPolicy,
        safety: MotionSafetyRuntime,
        verifier: MotionVerifier,
    ) -> Self {
        Self {
            world: None,
            calibration_source: None,
            last_visual_checked_at: None,
            active: None,
            completed_receipt: None,
            event_ids_exhausted: false,
            last_recorded_at: None,
            next_event_id: first_event_id.as_u128(),
            pending_dispatch: None,
            pending_model_input: None,
            pending_verification: None,
            phase: MotionExecutionPhase::Ready,
            policy,
            recorder: BoundedEventRecorder::new(episode_id, event_capacity),
            safety,
            terminal_receipt: None,
            verifier,
        }
    }

    /// Returns the runtime-owned execution phase.
    #[must_use]
    pub const fn phase(&self) -> MotionExecutionPhase {
        self.phase
    }

    /// Returns the episode stream identifier.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.recorder.episode_id()
    }

    /// Returns the number of retained typed execution events.
    #[must_use]
    pub const fn event_count(&self) -> usize {
        self.recorder.len()
    }

    /// Borrows retained events in episode-sequence order.
    #[must_use]
    pub fn events(&self) -> RecordedEvents<'_> {
        self.recorder.events()
    }

    /// Returns explicit overwrite evidence, when history became incomplete.
    #[must_use]
    pub fn event_loss(&self) -> Option<EventLoss> {
        self.recorder.loss()
    }

    /// Returns the non-success terminal receipt, when execution terminated.
    #[must_use]
    pub const fn terminal_receipt(&self) -> Option<ExecutionTerminalReceipt> {
        self.terminal_receipt
    }

    /// Borrows the verified success receipt after completed execution.
    #[must_use]
    pub const fn completed_receipt(&self) -> Option<&MotionExecutionReceipt> {
        self.completed_receipt.as_ref()
    }

    /// Returns whether a runtime-generated fallback awaits observation or verification.
    #[must_use]
    pub fn fallback_active(&self) -> bool {
        self.pending_dispatch
            .is_some_and(|pending| matches!(pending.completion, PendingCompletion::Fallback(_)))
            || self
                .pending_verification
                .is_some_and(|pending| matches!(pending.completion, PendingCompletion::Fallback(_)))
    }

    /// Admits a motion request through authority, intent safety, and permit issuance.
    ///
    /// Authority and expected safety rejections return a recorded terminal
    /// outcome. Contract, timing, or recorder failures return an error and grant
    /// no further physical authority.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] for an illegal phase, mismatched
    /// authority context, unsupported orphan behavior, incoherent timing,
    /// internal evidence failure, or event recording failure.
    pub fn begin(
        &mut self,
        request: MotionExecutionRequest,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<PlanarPose>,
        config: MotionAdmissionConfig,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Ready)?;
        if config.orphan_behavior() != OrphanBehavior::ControlledStop {
            return Err(MotionExecutionError::UnsupportedOrphanBehavior {
                requested: config.orphan_behavior(),
            });
        }
        let authority_evaluation = authority_evaluation(authority);
        validate_authority_context(request, authority_evaluation)?;
        check_time(
            authority_evaluation.evaluated_at(),
            request.requested_at(),
            MotionTimingRelation::AuthorityAfterRequest,
        )?;
        check_time(
            config.intent_evaluated_at(),
            authority_evaluation.evaluated_at(),
            MotionTimingRelation::IntentSafetyAfterAuthority,
        )?;

        let grant = match self.record_authority(request, authority)? {
            MotionStepOutcome::Advanced(grant) => grant,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };

        let mut intent_decision =
            self.safety
                .evaluate_intent(snapshot, config.intent_evaluated_at(), request.intent());
        if self.world.is_some()
            && let IntentSafetyDecision::Clamp { intent, finding } = intent_decision
            && intent != request.intent()
        {
            intent_decision = IntentSafetyDecision::Reject { finding };
        }
        self.record_intent_decision(request.execution_id(), &intent_decision)?;
        let Some(approved_intent) = intent_decision.permitted_intent().copied() else {
            return self
                .fail(
                    request.execution_id(),
                    request.intent_id(),
                    ExecutionStage::IntentSafety,
                    ExecutionFailureReason::IntentRejected,
                    config.intent_evaluated_at(),
                )
                .map(MotionStepOutcome::Terminated);
        };
        let permit_evidence = PermitStateEvidence::from_intent_decision(&intent_decision)
            .map_err(|_| MotionExecutionError::PermitEvidenceInvariant)?;
        let permit_result = match config.resource_lease() {
            Some(resource_lease) => ExecutionPermit::issue_with_resource(
                request.execution_id(),
                request.intent_id(),
                grant,
                config.orphan_behavior(),
                config.permit_validity(),
                permit_evidence,
                resource_lease,
            ),
            None => ExecutionPermit::issue(
                request.execution_id(),
                request.intent_id(),
                grant,
                config.orphan_behavior(),
                config.permit_validity(),
                permit_evidence,
            ),
        };
        let permit = match permit_result {
            Ok(permit) => permit,
            Err(_error) => {
                return self
                    .fail(
                        request.execution_id(),
                        request.intent_id(),
                        ExecutionStage::Permit,
                        ExecutionFailureReason::PermitInvalid,
                        config.intent_evaluated_at(),
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        self.activate_execution(request, approved_intent, *snapshot.state(), &config, permit)
    }

    /// Records the semantic prefix and admits its derived motion request.
    ///
    /// All request scope is taken from [`MotionSkillRequest`], which was
    /// produced by the non-substitutable semantic bridge.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] under the same contracts as
    /// [`Self::begin`], or when semantic evidence cannot be recorded. A lease
    /// from another session is rejected before recording or admitting anything.
    pub fn begin_skill(
        &mut self,
        semantic_request: MotionSkillRequest,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<PlanarPose>,
        config: MotionAdmissionConfig,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Ready)?;
        let proposal = semantic_request.proposal();
        if config.lease().session_id() != proposal.session_id() {
            return Err(SessionLeaseError::SessionMismatch {
                expected: proposal.session_id(),
                actual: config.lease().session_id(),
            }
            .into());
        }
        self.record(
            proposal.execution_id(),
            proposal.invoked_at(),
            &kinetra_core::ExecutionEventPayload::SkillInvoked {
                invocation_id: proposal.invocation_id(),
                intent_id: proposal.intent_id(),
                skill_id: proposal.skill_id(),
                revision: proposal.revision(),
                principal_id: proposal.principal_id(),
                session_id: proposal.session_id(),
                capability_id: proposal.capability_id(),
                invoked_at: proposal.invoked_at(),
                deadline: proposal.deadline(),
            },
        )?;
        self.record(
            proposal.execution_id(),
            proposal.availability().evaluated_at(),
            &kinetra_core::ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: proposal.invocation_id(),
                availability: proposal.availability(),
            },
        )?;
        self.record(
            proposal.execution_id(),
            proposal.proposed_at(),
            &kinetra_core::ExecutionEventPayload::IntentProposed { proposal },
        )?;
        self.begin(
            semantic_request.into_execution_request(),
            authority,
            snapshot,
            config,
        )
    }

    fn activate_execution(
        &mut self,
        request: MotionExecutionRequest,
        approved_intent: MotionIntent,
        current_pose: PlanarPose,
        config: &MotionAdmissionConfig,
        permit: ExecutionPermit,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        let issued_at = config.permit_validity().issued_at();
        if config.lease().is_expired_at(config.lease_checked_at())? {
            self.record(
                request.execution_id(),
                issued_at,
                &kinetra_core::ExecutionEventPayload::AdmissionLeaseExpired {
                    session_id: config.lease().session_id(),
                    heartbeat_at: config.lease().heartbeat_at(),
                    valid_until: config.lease().valid_until(),
                    checked_at: config.lease_checked_at(),
                    rejected_at: issued_at,
                },
            )?;
            return self
                .fail(
                    request.execution_id(),
                    request.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::DeadlineExceeded,
                    issued_at,
                )
                .map(MotionStepOutcome::Terminated);
        }
        if let Some(receipt) = self.guard_world_activation(request, issued_at)? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        self.record(
            request.execution_id(),
            issued_at,
            &kinetra_core::ExecutionEventPayload::PermitIssued {
                subject: permit.subject(),
                scope: permit.scope(),
                validity: permit.validity(),
                evidence: permit.evidence(),
                resource_lease: permit.resource_lease(),
            },
        )?;
        self.record(
            request.execution_id(),
            issued_at,
            &kinetra_core::ExecutionEventPayload::WatchdogArmed {
                session_id: config.lease().session_id(),
                heartbeat_at: config.lease().heartbeat_at(),
                valid_until: config.lease().valid_until(),
                armed_at: issued_at,
            },
        )?;
        let target = match approved_intent {
            MotionIntent::Stop => current_pose,
            MotionIntent::MoveTo { target } => target,
        };
        self.active = Some(ActiveMotionExecution {
            approved_intent,
            external_watchdog_clearance: None,
            lease: config.lease(),
            permit,
            target,
        });
        self.phase = MotionExecutionPhase::Active;
        Ok(MotionStepOutcome::Advanced(()))
    }

    /// Runs policy, command safety, finite permit use, and HAL dispatch.
    /// The requested dispatch time is a lower bound: the adapter samples its
    /// dispatch-boundary clock after permit-use recording and before expiry is
    /// checked. A live adapter must not return a precomputed timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] for an illegal phase, timing contract
    /// failure, or event recording failure. Expected policy, safety, permit, and
    /// device failures become terminal receipts.
    pub fn dispatch<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        timing: MotionCycleTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.dispatch_timed(
            action_id,
            fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            device,
            &mut CycleClock::Fixed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_timed<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        mut timing: MotionCycleTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Active)?;
        if self.pending_model_input.is_some() {
            return Err(MotionExecutionError::ModelInferencePending);
        }
        if let Some(receipt) = self.sample_cycle_stage(
            &mut timing,
            clock,
            CycleStage::Policy,
            ExecutionFailureReason::PolicyFailed,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        if let Some(outcome) = self.guard_cycle_triggers(
            fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            device,
            clock,
        )? {
            return Ok(outcome);
        }
        let (approved_intent, subject) = {
            let active = self.active()?;
            (active.approved_intent, active.permit.subject())
        };
        let output = match self.evaluate_rule_action(
            action_id,
            snapshot,
            timing,
            approved_intent,
            subject,
        )? {
            MotionStepOutcome::Advanced(output) => output,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };
        self.dispatch_selected_output(
            &output,
            fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            subject,
            device,
            clock,
        )
    }

    /// Binds and records one model request for execution on an external worker.
    ///
    /// This method does not call a backend, create a worker, or wait. At most
    /// one request may be pending for the active execution.
    ///
    /// # Errors
    ///
    /// Returns a phase, descriptor, input, timing, or recording error without
    /// exposing model or actuator handles to one another.
    pub fn request_model_inference(
        &mut self,
        inference_id: InferenceId,
        descriptor: ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<MotionModelInput, MotionExecutionError> {
        self.request_model_inference_inner(
            inference_id,
            &descriptor,
            snapshot,
            requested_at,
            deadline,
            None,
        )
    }

    /// Binds and records model input together with exact state-view lineage.
    ///
    /// The lineage is checked against the supplied planar snapshot before the
    /// request event is retained. This is the preferred API when the snapshot
    /// came from [`RobotStateStore`](crate::RobotStateStore).
    ///
    /// # Errors
    ///
    /// Returns the same admission and lineage errors as
    /// [`Self::request_model_inference`].
    pub fn request_model_inference_with_lineage(
        &mut self,
        inference_id: InferenceId,
        descriptor: ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
        state_lineage: StateViewLineage<1>,
    ) -> Result<MotionModelInput, MotionExecutionError> {
        self.request_model_inference_inner(
            inference_id,
            &descriptor,
            snapshot,
            requested_at,
            deadline,
            Some(state_lineage),
        )
    }

    fn request_model_inference_inner(
        &mut self,
        inference_id: InferenceId,
        descriptor: &ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
        state_lineage: Option<StateViewLineage<1>>,
    ) -> Result<MotionModelInput, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Active)?;
        if self.pending_model_input.is_some() {
            return Err(MotionExecutionError::ModelInferencePending);
        }
        if descriptor.fallback().policy_id() != self.policy.policy_id() {
            return Err(MotionExecutionError::ModelFallbackMismatch {
                declared: descriptor.fallback().policy_id(),
                configured: self.policy.policy_id(),
            });
        }
        let active = self.active()?;
        let subject = active.permit.subject();
        let input = match state_lineage {
            Some(lineage) => MotionModelInput::new_with_lineage(
                inference_id,
                *descriptor,
                subject.execution_id(),
                subject.intent_id(),
                active.approved_intent,
                snapshot,
                requested_at,
                deadline,
                lineage,
            ),
            None => MotionModelInput::new(
                inference_id,
                *descriptor,
                subject.execution_id(),
                subject.intent_id(),
                active.approved_intent,
                snapshot,
                requested_at,
                deadline,
            ),
        }
        .map_err(MotionExecutionError::ModelInput)?;
        self.record(
            subject.execution_id(),
            requested_at,
            &kinetra_core::ExecutionEventPayload::ModelInferenceRequested { input },
        )?;
        self.pending_model_input = Some(input);
        Ok(input)
    }

    /// Selects an already completed model receipt or its declared rule fallback,
    /// then runs the existing command-safety, permit, and HAL path.
    ///
    /// No backend method is reachable from this control-side API. Every unusable
    /// receipt deterministically selects the configured fallback policy once.
    /// The rule uses a selection-time view of the trusted snapshot. Its owner
    /// must match the request and its version cannot regress; an unchanged
    /// version cannot change value or observation metadata. A newer version
    /// does not make the old learned output eligible. Invalid/stale rule state
    /// continues through the existing controlled-stop failure path.
    ///
    /// # Errors
    ///
    /// Returns a phase, timing, recording, or execution-contract error. Model
    /// failures themselves are recorded and use the declared fallback.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_model<D: MotionDevice>(
        &mut self,
        descriptor: ModelDescriptor,
        receipt: &MotionModelReceipt,
        action_id: ActionId,
        physical_fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        timing: MotionCycleTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.dispatch_model_timed(
            &descriptor,
            receipt,
            action_id,
            physical_fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            device,
            &mut CycleClock::Fixed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_model_timed<D: MotionDevice>(
        &mut self,
        descriptor: &ModelDescriptor,
        receipt: &MotionModelReceipt,
        action_id: ActionId,
        physical_fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        mut timing: MotionCycleTiming,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::Active)?;
        let input = self
            .pending_model_input
            .ok_or(MotionExecutionError::NoModelInferencePending)?;
        if let Some(receipt) = self.sample_cycle_stage(
            &mut timing,
            clock,
            CycleStage::Policy,
            ExecutionFailureReason::PolicyFailed,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        if let Some(outcome) = self.guard_cycle_triggers(
            physical_fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            device,
            clock,
        )? {
            self.pending_model_input = None;
            return Ok(outcome);
        }
        // A substituted descriptor must not relabel the configured rule policy
        // in fallback evidence after the request was already bound.
        if descriptor.fallback().policy_id() != self.policy.policy_id() {
            return Err(MotionExecutionError::ModelFallbackMismatch {
                declared: descriptor.fallback().policy_id(),
                configured: self.policy.policy_id(),
            });
        }
        check_time(
            timing.policy_produced_at(),
            receipt.occurred_at(),
            MotionTimingRelation::PolicyAfterModelReceipt,
        )?;
        let (approved_intent, subject) = {
            let active = self.active()?;
            (active.approved_intent, active.permit.subject())
        };
        let rejection = model_rejection(
            descriptor,
            &input,
            receipt,
            snapshot,
            approved_intent,
            subject,
            timing.policy_produced_at(),
        );
        let output = match self.select_model_policy(
            descriptor,
            &input,
            receipt,
            rejection,
            action_id,
            snapshot,
            timing,
            approved_intent,
            subject,
        )? {
            ModelPolicyResolution::Selected(output) => output,
            ModelPolicyResolution::FallbackFailed(error) => {
                self.pending_model_input = None;
                let fallback_timing = MotionFallbackTiming::new(
                    timing.policy_produced_at(),
                    timing.command_evaluated_at(),
                    timing.permit_used_at(),
                    timing.dispatched_at(),
                )?;
                return self.execute_fallback_timed(
                    physical_fallback_action_id,
                    FallbackTrigger::PolicyFailure,
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Policy,
                        reason: policy_failure_reason(error),
                        occurred_at: timing.policy_produced_at(),
                    },
                    snapshot,
                    fallback_timing,
                    device,
                    clock,
                );
            }
        };
        self.pending_model_input = None;
        self.dispatch_selected_output(
            &output,
            physical_fallback_action_id,
            snapshot,
            policy_deadline,
            timing,
            subject,
            device,
            clock,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_selected_output<D: MotionDevice>(
        &mut self,
        output: &PolicyOutput<MotionAction>,
        physical_fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        policy_deadline: MotionPolicyDeadline,
        mut timing: MotionCycleTiming,
        subject: PermitSubject,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        if let Some(outcome) = self.guard_world_selection(
            output.action_id(),
            physical_fallback_action_id,
            snapshot,
            timing,
            device,
        )? {
            return Ok(outcome);
        }
        self.record_policy_output(output, subject)?;
        if let Some(receipt) = self.sample_cycle_stage(
            &mut timing,
            clock,
            CycleStage::CommandSafety,
            ExecutionFailureReason::CommandRejected,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        if let Some(outcome) = self.guard_observed_boundary(
            physical_fallback_action_id,
            snapshot,
            policy_deadline,
            timing.command_evaluated_at(),
            device,
            clock,
        )? {
            return Ok(outcome);
        }
        let approval = match self.approve_policy_output(output, snapshot, timing, subject)? {
            MotionStepOutcome::Advanced(approval) => approval,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };
        let (approved, completion) = match approval {
            Ok(approved) => approved,
            Err(termination) => {
                let fallback_timing = MotionFallbackTiming::new(
                    timing.command_evaluated_at(),
                    timing.command_evaluated_at(),
                    timing.permit_used_at(),
                    timing.dispatched_at(),
                )?;
                return self.execute_fallback_timed(
                    physical_fallback_action_id,
                    FallbackTrigger::CommandSafety,
                    termination,
                    snapshot,
                    fallback_timing,
                    device,
                    clock,
                );
            }
        };
        if let Some(receipt) = self.sample_cycle_stage(
            &mut timing,
            clock,
            CycleStage::Permit,
            ExecutionFailureReason::PermitInvalid,
        )? {
            return Ok(MotionStepOutcome::Terminated(receipt));
        }
        if let Some(outcome) = self.guard_observed_boundary(
            physical_fallback_action_id,
            snapshot,
            policy_deadline,
            timing.permit_used_at(),
            device,
            clock,
        )? {
            return Ok(outcome);
        }
        if let Some(outcome) = self.guard_permit_stop_reserve(
            &approved,
            physical_fallback_action_id,
            snapshot,
            timing,
            device,
            clock,
        )? {
            return Ok(outcome);
        }
        self.dispatch_approved(
            approved,
            completion,
            timing,
            subject,
            device,
            physical_fallback_action_id,
            snapshot,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn select_model_policy(
        &mut self,
        descriptor: &ModelDescriptor,
        input: &MotionModelInput,
        receipt: &MotionModelReceipt,
        rejection: Option<ModelInferenceRejectionReason>,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionCycleTiming,
        approved_intent: MotionIntent,
        subject: PermitSubject,
    ) -> Result<ModelPolicyResolution, MotionExecutionError> {
        let output = match rejection {
            None => {
                let ModelInferenceOutcome::Completed(model_output) = receipt.outcome() else {
                    return Err(MotionExecutionError::ModelSelectionInvariant);
                };
                self.record(
                    subject.execution_id(),
                    timing.policy_produced_at(),
                    &kinetra_core::ExecutionEventPayload::ModelInferenceCompleted {
                        receipt: *receipt,
                    },
                )?;
                let selection = ModelPolicySelection::new(
                    action_id,
                    input.inference_id(),
                    descriptor.policy_id(),
                    snapshot.source(),
                    snapshot.version(),
                    timing.policy_produced_at(),
                );
                self.record(
                    subject.execution_id(),
                    timing.policy_produced_at(),
                    &kinetra_core::ExecutionEventPayload::ModelPolicySelected { selection },
                )?;
                let output = PolicyOutput::new(
                    action_id,
                    descriptor.policy_id(),
                    timing.policy_produced_at(),
                    snapshot.source(),
                    snapshot.version(),
                    model_output.action(),
                );
                match input.state_lineage() {
                    Some(lineage) => output.with_state_lineage(lineage),
                    None => output,
                }
            }
            Some(reason) => {
                self.record(
                    subject.execution_id(),
                    timing.policy_produced_at(),
                    &kinetra_core::ExecutionEventPayload::ModelInferenceRejected {
                        receipt: *receipt,
                        reason,
                        rejected_at: timing.policy_produced_at(),
                    },
                )?;
                let selection = ModelFallbackSelection::new(
                    action_id,
                    input.inference_id(),
                    descriptor.fallback().policy_id(),
                    reason,
                    timing.policy_produced_at(),
                );
                self.record(
                    subject.execution_id(),
                    timing.policy_produced_at(),
                    &kinetra_core::ExecutionEventPayload::ModelFallbackSelected { selection },
                )?;
                let lineage =
                    match fallback_state_lineage(input, snapshot, timing.policy_produced_at()) {
                        Ok(lineage) => lineage,
                        Err(error) => return Ok(ModelPolicyResolution::FallbackFailed(error)),
                    };
                let fallback = match lineage {
                    Some(lineage) => self.policy.evaluate_with_lineage(
                        action_id,
                        snapshot,
                        timing.policy_produced_at(),
                        approved_intent,
                        lineage,
                    ),
                    None => self.policy.evaluate(
                        action_id,
                        snapshot,
                        timing.policy_produced_at(),
                        approved_intent,
                    ),
                };
                match fallback {
                    Ok(output) => output,
                    Err(error) => return Ok(ModelPolicyResolution::FallbackFailed(error)),
                }
            }
        };
        Ok(ModelPolicyResolution::Selected(output))
    }

    fn sample_dispatch_timestamp<D: MotionDevice>(
        &mut self,
        device: &D,
        not_before: Timestamp,
        subject: PermitSubject,
        failure: ExecutionFailureReason,
    ) -> Result<MotionStepOutcome<Timestamp>, MotionExecutionError> {
        let sample = device.dispatch_timestamp(not_before).ok().filter(|&at| {
            check_time(
                at,
                not_before,
                MotionTimingRelation::DispatchAfterRequestedBoundary,
            )
            .is_ok()
                && self.validate_local_recording_time(at).is_ok()
        });
        if let Some(at) = sample {
            Ok(MotionStepOutcome::Advanced(at))
        } else {
            // No physical call occurred and no trustworthy newer clock was
            // obtained. Retain the last recorded causal boundary, not a
            // fictional dispatch instant, for the terminal failure.
            let boundary = self.active()?.permit.validity().issued_at();
            self.fail(
                subject.execution_id(),
                subject.intent_id(),
                ExecutionStage::Dispatch,
                failure,
                self.latest_recorded_at().unwrap_or(boundary),
            )
            .map(MotionStepOutcome::Terminated)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_approved<D: MotionDevice>(
        &mut self,
        approved: SafetyApprovedAction<MotionAction>,
        completion: PendingCompletion,
        timing: MotionCycleTiming,
        subject: PermitSubject,
        device: &mut D,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        let permitted = match self.authorize_action(approved, timing, subject)? {
            MotionStepOutcome::Advanced(permitted) => permitted,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };
        let action_evidence = permitted.evidence();
        let action_id = action_evidence.action_id();
        let dispatched_at = match self.sample_dispatch_timestamp(
            device,
            timing.dispatched_at(),
            subject,
            ExecutionFailureReason::DeviceFailed,
        )? {
            MotionStepOutcome::Advanced(at) => at,
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };
        if let Some(outcome) = self.guard_world_handoff(
            action_id,
            fallback_action_id,
            snapshot,
            dispatched_at,
            device,
        )? {
            return Ok(outcome);
        }
        self.record_world_command(&permitted, dispatched_at)?;
        let dispatchable = match permitted.authorize_dispatch(dispatched_at) {
            Ok(dispatchable) => dispatchable,
            Err(_error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Permit,
                        ExecutionFailureReason::PermitInvalid,
                        dispatched_at,
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        let acknowledgement = match device.dispatch(dispatchable) {
            Ok(acknowledgement) => acknowledgement,
            Err(_error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Dispatch,
                        ExecutionFailureReason::DeviceFailed,
                        dispatched_at,
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        self.record(
            subject.execution_id(),
            dispatched_at,
            &kinetra_core::ExecutionEventPayload::Dispatched {
                action_id,
                device_id: action_evidence.scope().device_id(),
                dispatched_at,
            },
        )?;
        if !acknowledgement_matches(&action_evidence, acknowledgement, dispatched_at) {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Acknowledgement,
                    ExecutionFailureReason::AcknowledgementMissing,
                    dispatched_at,
                )
                .map(MotionStepOutcome::Terminated);
        }
        self.record(
            subject.execution_id(),
            acknowledgement.acknowledged_at(),
            &kinetra_core::ExecutionEventPayload::Acknowledged { acknowledgement },
        )?;
        self.pending_dispatch = Some(PendingDispatch {
            acknowledgement,
            action_evidence,
            completion,
            target: self.active()?.target,
            observation_attempt: None,
        });
        self.phase = MotionExecutionPhase::AwaitingObservation;
        Ok(MotionStepOutcome::Advanced(acknowledgement))
    }

    fn evaluate_rule_action(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionCycleTiming,
        approved_intent: MotionIntent,
        subject: PermitSubject,
    ) -> Result<MotionStepOutcome<PolicyOutput<MotionAction>>, MotionExecutionError> {
        let output = match self.policy.evaluate(
            action_id,
            snapshot,
            timing.policy_produced_at(),
            approved_intent,
        ) {
            Ok(output) => output,
            Err(error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Policy,
                        policy_failure_reason(error),
                        timing.policy_produced_at(),
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        Ok(MotionStepOutcome::Advanced(output))
    }

    fn record_policy_output(
        &mut self,
        output: &PolicyOutput<MotionAction>,
        subject: PermitSubject,
    ) -> Result<(), MotionExecutionError> {
        self.record(
            subject.execution_id(),
            output.produced_at(),
            &kinetra_core::ExecutionEventPayload::PolicyProduced {
                action_id: output.action_id(),
                policy_id: output.policy_id(),
                produced_at: output.produced_at(),
                state_source: output.state_source(),
                state_version: output.state_version(),
            },
        )
    }

    fn approve_policy_output(
        &mut self,
        output: &PolicyOutput<MotionAction>,
        snapshot: &StateSnapshot<PlanarPose>,
        timing: MotionCycleTiming,
        subject: PermitSubject,
    ) -> Result<MotionStepOutcome<ActionApproval>, MotionExecutionError> {
        let action_id = output.action_id();
        let decision =
            self.safety
                .evaluate_command(snapshot, timing.command_evaluated_at(), *output.action());
        self.record_command_decision(subject.execution_id(), action_id, &decision)?;
        let completion = if matches!(decision.permitted_action(), Some(MotionAction::Stop)) {
            PendingCompletion::Verify
        } else {
            PendingCompletion::Continue
        };
        match decision.into_approved(action_id) {
            Ok(action) => Ok(MotionStepOutcome::Advanced(Ok((action, completion)))),
            Err(CommandBlocked::Rejected(_finding)) => self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::CommandSafety,
                    ExecutionFailureReason::CommandRejected,
                    timing.command_evaluated_at(),
                )
                .map(MotionStepOutcome::Terminated),
            Err(CommandBlocked::Interrupted(finding)) => Ok(MotionStepOutcome::Advanced(Err(
                ExecutionTermination::Interrupted {
                    finding,
                    orphan_behavior: self.active()?.permit.scope().orphan_behavior(),
                    occurred_at: timing.command_evaluated_at(),
                },
            ))),
        }
    }

    fn authorize_action(
        &mut self,
        approved: SafetyApprovedAction<MotionAction>,
        timing: MotionCycleTiming,
        subject: PermitSubject,
    ) -> Result<MotionStepOutcome<PermittedAction<MotionAction>>, MotionExecutionError> {
        let permitted = match self
            .active_mut()?
            .permit
            .authorize(approved, timing.permit_used_at())
        {
            Ok(permitted) => permitted,
            Err(_error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Permit,
                        ExecutionFailureReason::PermitInvalid,
                        timing.permit_used_at(),
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        let evidence = permitted.evidence();
        let remaining_uses = self.active()?.permit.remaining_uses();
        self.record(
            subject.execution_id(),
            timing.permit_used_at(),
            &kinetra_core::ExecutionEventPayload::PermitUsed {
                evidence,
                remaining_uses,
            },
        )?;
        Ok(MotionStepOutcome::Advanced(permitted))
    }

    /// Acquires and records device-owned physical state after dispatch.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] for an illegal phase, invalid recording
    /// time, or recorder failure. Device observation failure becomes a terminal
    /// receipt.
    pub fn observe<D: MotionDevice>(
        &mut self,
        device: &D,
        recorded_at: Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::AwaitingObservation)?;
        let pending = self.pending_dispatch()?;
        if pending.observation_attempt.is_some() {
            return Err(MotionExecutionError::ObservationCompletionPending);
        }
        check_time(
            recorded_at,
            pending.acknowledgement.acknowledged_at(),
            MotionTimingRelation::ObservationRecordAfterAcknowledgement,
        )?;
        let observation = device.observe().map_err(|_| ());
        self.record_device_observation(observation, recorded_at)
    }

    fn record_device_observation(
        &mut self,
        observation: Result<MotionObservation, ()>,
        recorded_at: Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::AwaitingObservation)?;
        let pending = self.pending_dispatch()?;
        check_time(
            recorded_at,
            pending.acknowledgement.acknowledged_at(),
            MotionTimingRelation::ObservationRecordAfterAcknowledgement,
        )?;
        let subject = pending.action_evidence.subject();
        let observation = match observation {
            Ok(observation) => observation,
            Err(_error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Observation,
                        ExecutionFailureReason::ObservationInvalid,
                        recorded_at,
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        if !observation_matches_ack(observation, pending.acknowledgement, recorded_at) {
            return self
                .fail(
                    subject.execution_id(),
                    subject.intent_id(),
                    ExecutionStage::Observation,
                    ExecutionFailureReason::ObservationInvalid,
                    recorded_at,
                )
                .map(MotionStepOutcome::Terminated);
        }
        self.record(
            subject.execution_id(),
            recorded_at,
            &kinetra_core::ExecutionEventPayload::Observed { observation },
        )?;
        self.pending_dispatch = None;
        match pending.completion {
            PendingCompletion::Continue => {
                self.phase = MotionExecutionPhase::Active;
                Ok(MotionStepOutcome::Advanced(
                    MotionObservationProgress::Continue(observation),
                ))
            }
            PendingCompletion::Verify | PendingCompletion::Fallback(_) => {
                let target = if matches!(pending.completion, PendingCompletion::Fallback(_)) {
                    observation.pose()
                } else {
                    pending.target
                };
                self.pending_verification = Some(PendingVerification {
                    acknowledgement: pending.acknowledgement,
                    action_evidence: pending.action_evidence,
                    completion: pending.completion,
                    observation,
                    observation_recorded_at: recorded_at,
                    target,
                });
                self.phase = MotionExecutionPhase::AwaitingVerification;
                Ok(MotionStepOutcome::Advanced(
                    MotionObservationProgress::ReadyToVerify(observation),
                ))
            }
        }
    }

    /// Verifies a terminal stop observation and forms the execution receipt.
    ///
    /// # Errors
    ///
    /// Returns [`MotionExecutionError`] for an illegal phase, invalid timing,
    /// incoherent receipt evidence, or recorder failure. Verification failure
    /// becomes a terminal receipt.
    pub fn verify(
        &mut self,
        timing: MotionVerificationTiming,
    ) -> Result<MotionStepOutcome<MotionExecutionReceipt>, MotionExecutionError> {
        self.require_phase(MotionExecutionPhase::AwaitingVerification)?;
        let pending = self.pending_verification()?;
        check_time(
            timing.verified_at(),
            pending.observation_recorded_at,
            MotionTimingRelation::VerificationAfterObservationRecord,
        )?;
        if self.world.is_some()
            && matches!(pending.completion, PendingCompletion::Verify)
            && self
                .world
                .as_ref()
                .is_none_or(|world| world.final_checked_at != Some(timing.verified_at()))
        {
            return Err(MotionExecutionError::WorldProjectionRequired);
        }
        let subject = pending.action_evidence.subject();
        let verification = match self.verifier.verify(
            pending.target,
            pending.acknowledgement,
            pending.observation,
            timing.verified_at(),
        ) {
            Ok(verification) => verification,
            Err(_error) => {
                return self
                    .fail(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Verification,
                        ExecutionFailureReason::VerificationInvalid,
                        timing.verified_at(),
                    )
                    .map(MotionStepOutcome::Terminated);
            }
        };
        let conclusion = kinetra_core::VerificationEvidence::conclusion(&verification);
        match pending.completion {
            PendingCompletion::Continue => Err(MotionExecutionError::InvalidPhase {
                expected: MotionExecutionPhase::Active,
                actual: self.phase,
            }),
            PendingCompletion::Verify => {
                let receipt = ExecutionReceipt::new(
                    pending.action_evidence,
                    pending.acknowledgement,
                    pending.observation,
                    verification,
                    timing.receipt_recorded_at(),
                )
                .map_err(MotionExecutionError::Receipt)?;
                self.record(
                    subject.execution_id(),
                    timing.verified_at(),
                    &kinetra_core::ExecutionEventPayload::VerificationCompleted {
                        conclusion,
                        verified_at: timing.verified_at(),
                    },
                )?;
                self.pending_verification = None;
                self.active = None;
                self.phase = MotionExecutionPhase::Completed;
                self.completed_receipt = Some(receipt.clone());
                Ok(MotionStepOutcome::Advanced(receipt))
            }
            PendingCompletion::Fallback(termination) => {
                self.record(
                    subject.execution_id(),
                    timing.verified_at(),
                    &kinetra_core::ExecutionEventPayload::FallbackVerified {
                        action_id: pending.action_evidence.action_id(),
                        conclusion,
                        verified_at: timing.verified_at(),
                    },
                )?;
                let receipt = if conclusion == VerificationConclusion::Verified {
                    self.terminate_at(
                        subject.execution_id(),
                        subject.intent_id(),
                        termination,
                        timing.receipt_recorded_at(),
                    )?
                } else {
                    self.fail_at(
                        subject.execution_id(),
                        subject.intent_id(),
                        ExecutionStage::Verification,
                        ExecutionFailureReason::FallbackFailed,
                        timing.verified_at(),
                        timing.receipt_recorded_at(),
                    )?
                };
                Ok(MotionStepOutcome::Terminated(receipt))
            }
        }
    }

    fn record_intent_decision(
        &mut self,
        execution_id: ExecutionId,
        decision: &IntentSafetyDecision<MotionIntent>,
    ) -> Result<(), MotionExecutionError> {
        let payload = match decision {
            IntentSafetyDecision::Allow { evaluation, .. } => {
                kinetra_core::ExecutionEventPayload::IntentAllowed {
                    evaluation: *evaluation,
                }
            }
            IntentSafetyDecision::Clamp { finding, .. } => {
                kinetra_core::ExecutionEventPayload::IntentClamped { finding: *finding }
            }
            IntentSafetyDecision::Reject { finding } => {
                kinetra_core::ExecutionEventPayload::IntentRejected { finding: *finding }
            }
        };
        self.record(execution_id, decision.evaluation().evaluated_at(), &payload)
    }

    fn record_authority(
        &mut self,
        request: MotionExecutionRequest,
        authority: AuthorityDecision,
    ) -> Result<MotionStepOutcome<AuthorityGrant>, MotionExecutionError> {
        self.record(
            request.execution_id(),
            request.requested_at(),
            &kinetra_core::ExecutionEventPayload::Requested {
                intent_id: request.intent_id(),
                principal_id: request.principal_id(),
                capability_id: request.capability_id(),
                device_id: request.device_id(),
                requested_at: request.requested_at(),
            },
        )?;
        match authority {
            AuthorityDecision::Allow { evaluation } => {
                self.record(
                    request.execution_id(),
                    evaluation.evaluated_at(),
                    &kinetra_core::ExecutionEventPayload::AuthorityAllowed { evaluation },
                )?;
                authority
                    .into_grant()
                    .map(MotionStepOutcome::Advanced)
                    .map_err(|_| MotionExecutionError::AuthorityGrantInvariant)
            }
            AuthorityDecision::Reject { evaluation, reason } => {
                self.record(
                    request.execution_id(),
                    evaluation.evaluated_at(),
                    &kinetra_core::ExecutionEventPayload::AuthorityRejected { evaluation, reason },
                )?;
                self.fail(
                    request.execution_id(),
                    request.intent_id(),
                    ExecutionStage::Authority,
                    ExecutionFailureReason::AuthorityDenied,
                    evaluation.evaluated_at(),
                )
                .map(MotionStepOutcome::Terminated)
            }
        }
    }

    fn record_command_decision(
        &mut self,
        execution_id: ExecutionId,
        action_id: ActionId,
        decision: &CommandSafetyDecision<MotionAction>,
    ) -> Result<(), MotionExecutionError> {
        let payload = match decision {
            CommandSafetyDecision::Allow { evaluation, .. } => {
                kinetra_core::ExecutionEventPayload::CommandAllowed {
                    action_id,
                    evaluation: *evaluation,
                }
            }
            CommandSafetyDecision::Clamp { finding, .. } => {
                kinetra_core::ExecutionEventPayload::CommandClamped {
                    action_id,
                    finding: *finding,
                }
            }
            CommandSafetyDecision::Reject { finding } => {
                kinetra_core::ExecutionEventPayload::CommandRejected {
                    action_id,
                    finding: *finding,
                }
            }
            CommandSafetyDecision::Interrupt { finding } => {
                kinetra_core::ExecutionEventPayload::CommandInterrupted {
                    action_id,
                    finding: *finding,
                    orphan_behavior: self.active()?.permit.scope().orphan_behavior(),
                }
            }
        };
        self.record(execution_id, decision.evaluation().evaluated_at(), &payload)
    }
}

// Re-read the trusted pose field for the rule decision, never retime the model
// request or revive its old output. A source-local version identifies immutable
// values and observation metadata; newer versions may carry a fresh observation.
fn fallback_state_lineage(
    input: &MotionModelInput,
    snapshot: &StateSnapshot<PlanarPose>,
    selected_at: Timestamp,
) -> Result<Option<StateViewLineage<1>>, MoveToPolicyError> {
    let same_version = snapshot.version() == input.state_version();
    if snapshot.source() != input.state_source()
        || snapshot.version() < input.state_version()
        || snapshot
            .observed_at()
            .checked_duration_since(input.observed_at())
            .is_err()
        || selected_at
            .checked_duration_since(input.requested_at())
            .is_err()
        || (same_version
            && (*snapshot.state() != input.current_pose()
                || snapshot.observed_at() != input.observed_at()
                || snapshot.valid_until() != input.state_valid_until()))
    {
        return Err(MoveToPolicyError::StateLineageMismatch);
    }
    let Some(previous) = input.state_lineage() else {
        return Ok(None);
    };
    let [field] = previous.fields();
    let current = StateViewLineage::new(
        selected_at,
        [StateFieldLineage::new(
            field.field_id(),
            snapshot.source(),
            snapshot.version(),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );
    current
        .validate_at(selected_at)
        .map_err(|_| MoveToPolicyError::StateLineageMismatch)?;
    Ok(Some(current))
}

fn model_rejection(
    descriptor: &ModelDescriptor,
    expected_input: &MotionModelInput,
    receipt: &MotionModelReceipt,
    snapshot: &StateSnapshot<PlanarPose>,
    approved_intent: MotionIntent,
    subject: PermitSubject,
    selected_at: Timestamp,
) -> Option<ModelInferenceRejectionReason> {
    let input = receipt.input();
    let lineage = if input.state_lineage() != expected_input.state_lineage() {
        Some(ModelLineageField::StateView)
    } else if input != *expected_input {
        Some(ModelLineageField::Inference)
    } else if input.execution_id() != subject.execution_id() {
        Some(ModelLineageField::Execution)
    } else if input.intent_id() != subject.intent_id() {
        Some(ModelLineageField::Intent)
    } else if input.intent() != approved_intent {
        Some(ModelLineageField::IntentValue)
    } else if input.model_id() != descriptor.model_id() {
        Some(ModelLineageField::Model)
    } else if input.model_revision() != descriptor.revision() {
        Some(ModelLineageField::ModelRevision)
    } else if input.artifact_digest() != descriptor.artifact_digest() {
        Some(ModelLineageField::ArtifactDigest)
    } else if input.backend_id() != descriptor.backend_id() {
        Some(ModelLineageField::Backend)
    } else if input.execution_target_id() != descriptor.requirements().execution_target_id() {
        Some(ModelLineageField::ExecutionTarget)
    } else if input.policy_id() != descriptor.policy_id() {
        Some(ModelLineageField::Policy)
    } else if input.state_source() != snapshot.source() {
        Some(ModelLineageField::StateSource)
    } else if input.state_version() != snapshot.version() {
        Some(ModelLineageField::StateVersion)
    } else if input.current_pose() != *snapshot.state() {
        Some(ModelLineageField::StateValue)
    } else {
        None
    };
    if let Some(field) = lineage {
        return Some(ModelInferenceRejectionReason::LineageMismatch(field));
    }
    if selected_at.domain() != input.state_valid_until().domain()
        || selected_at.as_nanos() >= input.state_valid_until().as_nanos()
    {
        return Some(ModelInferenceRejectionReason::StateExpired);
    }
    match receipt.outcome() {
        ModelInferenceOutcome::Completed(output) => {
            if !receipt
                .eligibility()
                .is_some_and(|evidence| evidence.is_eligible_for(expected_input).unwrap_or(false))
            {
                Some(ModelInferenceRejectionReason::ModelUnavailable)
            } else if output.inference_id() != input.inference_id() {
                Some(ModelInferenceRejectionReason::LineageMismatch(
                    ModelLineageField::Inference,
                ))
            } else if output.completed_at().domain() != input.deadline().domain()
                || output.completed_at().as_nanos() >= input.deadline().as_nanos()
            {
                Some(ModelInferenceRejectionReason::DeadlineMissed)
            } else {
                None
            }
        }
        ModelInferenceOutcome::DeadlineMissed { .. } => {
            Some(ModelInferenceRejectionReason::DeadlineMissed)
        }
        ModelInferenceOutcome::BackendFailed { failure, .. } => {
            Some(ModelInferenceRejectionReason::BackendFailed(failure.code()))
        }
        ModelInferenceOutcome::InvalidOutput { .. } => {
            Some(ModelInferenceRejectionReason::InvalidOutput)
        }
        ModelInferenceOutcome::ModelUnavailable { .. } => {
            Some(ModelInferenceRejectionReason::ModelUnavailable)
        }
        ModelInferenceOutcome::Cancelled { .. } => Some(ModelInferenceRejectionReason::Cancelled),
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
    request: MotionExecutionRequest,
    evaluation: AuthorityEvaluation,
) -> Result<(), MotionExecutionError> {
    require_context(
        MotionExecutionField::Principal,
        request.principal_id().as_u128(),
        evaluation.principal_id().as_u128(),
    )?;
    require_context(
        MotionExecutionField::Capability,
        request.capability_id().as_u128(),
        evaluation.capability_id().as_u128(),
    )?;
    require_context(
        MotionExecutionField::Device,
        request.device_id().as_u128(),
        evaluation.device_id().as_u128(),
    )
}

fn require_context(
    field: MotionExecutionField,
    expected: u128,
    actual: u128,
) -> Result<(), MotionExecutionError> {
    if expected == actual {
        Ok(())
    } else {
        Err(MotionExecutionError::AuthorityContextMismatch {
            field,
            expected,
            actual,
        })
    }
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

fn observation_matches_ack(
    observation: MotionObservation,
    acknowledgement: DeviceDispatchAck,
    recorded_at: Timestamp,
) -> bool {
    observation.device_id() == acknowledgement.device_id()
        && observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .is_ok()
        && recorded_at
            .checked_duration_since(observation.observed_at())
            .is_ok()
}

fn policy_failure_reason(error: MoveToPolicyError) -> ExecutionFailureReason {
    match error {
        MoveToPolicyError::StateFreshness(_) => ExecutionFailureReason::StateUnavailable,
        MoveToPolicyError::FrameMismatch { .. }
        | MoveToPolicyError::StateLineageMismatch
        | MoveToPolicyError::InvalidOutput(_) => ExecutionFailureReason::PolicyFailed,
    }
}

#[cfg(test)]
mod tests;
