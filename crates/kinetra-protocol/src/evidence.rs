use std::{
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationDisposition,
    CancellationSupport, CapabilityAvailability, CapabilityDescriptor, CapabilityEvidence,
    CapabilityId, CapabilityStatus, ClockDomain, ClockId, ClockKind, CommandSafetyDecision,
    ConfigurationRevision, DeviceDispatchAck, DeviceId, EmergencyStopLatch, EpisodeId, EventId,
    EventSequence, ExecutionEvent, ExecutionEventKind, ExecutionEventPayload, ExecutionId,
    ExecutionPermit, ExecutionReceipt, ExecutionTerminalReceipt, ExecutionTermination, FrameId,
    Health, IntentId, IntentSafetyDecision, InvocationId, MotionIntent, MotionObservation,
    PermitScope, PermitStateEvidence, PermitSubject, PermitUseLimit, PermitValidity,
    PermittedActionEvidence, PlanarPose, PlanarVelocity, PolicyId, PrincipalId, ResourceCapacity,
    ResourceGeneration, ResourceId, ResourceLease, ResourceRequest, SafetyEvaluation,
    SafetyFinding, SafetyRuleId, SessionId, SkillContext, SkillDescriptor, SkillId,
    SkillRequirementLimit, SkillRevision, StateSourceId, StateVersion, Timestamp,
    VerificationConclusion, VerificationEvidence,
};

use crate::evidence_enum::{
    decode_authority_reason, decode_cancellation_reason, decode_conclusion, decode_failure_reason,
    decode_fallback_trigger, decode_health, decode_lifecycle, decode_mode, decode_orphan,
    decode_safety_reason, decode_stage, encode_authority_reason, encode_cancellation_reason,
    encode_conclusion, encode_failure_reason, encode_fallback_trigger, encode_health,
    encode_lifecycle, encode_mode, encode_orphan, encode_safety_reason, encode_stage,
};
use crate::gripper_evidence::{decode_gripper_observation, encode_gripper_observation};
use crate::model_state_transport::{
    decode_model_state_inference_result, decode_model_state_transport_input,
    encode_model_state_inference_result, encode_model_state_transport_input,
};
use crate::wire;

fn ordered_event_time(earlier: Timestamp, later: Timestamp) -> Result<(), EvidenceError> {
    later
        .checked_duration_since(earlier)
        .map(|_| ())
        .map_err(|_| EvidenceError::Invalid("failure event time ordering"))
}

/// Verified planar comparison retained independently of a runtime implementation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerifiedMotionEvidence {
    target: PlanarPose,
    observed: PlanarPose,
    position_error_meters: f64,
    heading_error_radians: f64,
    linear_speed_meters_per_second: f64,
    yaw_speed_radians_per_second: f64,
    verified_at: Timestamp,
}

impl VerifiedMotionEvidence {
    /// Constructs and checks all derived metrics for a verified motion outcome.
    ///
    /// # Errors
    ///
    /// Rejects frame, observation, time, non-finite, negative, or derived-metric mismatches.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        target: PlanarPose,
        observed: PlanarPose,
        observation: MotionObservation,
        position_error_meters: f64,
        heading_error_radians: f64,
        linear_speed_meters_per_second: f64,
        yaw_speed_radians_per_second: f64,
        verified_at: Timestamp,
    ) -> Result<Self, EvidenceError> {
        if target.frame() != observed.frame() || observed != observation.pose() {
            return Err(EvidenceError::Invalid("verification pose mismatch"));
        }
        verified_at
            .checked_duration_since(observation.observed_at())
            .map_err(|_| EvidenceError::Invalid("verification time"))?;
        let expected_position = (target.x_meters() - observed.x_meters())
            .hypot(target.y_meters() - observed.y_meters());
        let expected_heading =
            shortest_angular_distance(observed.heading_radians(), target.heading_radians()).abs();
        let velocity = observation.velocity();
        let expected_linear = velocity
            .x_meters_per_second()
            .hypot(velocity.y_meters_per_second());
        let expected_yaw = velocity.yaw_radians_per_second().abs();
        let supplied = [
            position_error_meters,
            heading_error_radians,
            linear_speed_meters_per_second,
            yaw_speed_radians_per_second,
        ];
        if supplied
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
            || supplied
                .into_iter()
                .zip([
                    expected_position,
                    expected_heading,
                    expected_linear,
                    expected_yaw,
                ])
                .any(|(actual, expected)| actual.to_bits() != expected.to_bits())
        {
            return Err(EvidenceError::Invalid("verification metric"));
        }
        Ok(Self {
            target,
            observed,
            position_error_meters,
            heading_error_radians,
            linear_speed_meters_per_second,
            yaw_speed_radians_per_second,
            verified_at,
        })
    }

    /// Returns the target pose.
    #[must_use]
    pub const fn target(self) -> PlanarPose {
        self.target
    }

    /// Returns the verified observation pose.
    #[must_use]
    pub const fn observed(self) -> PlanarPose {
        self.observed
    }

    /// Returns the Euclidean position error.
    #[must_use]
    pub const fn position_error_meters(self) -> f64 {
        self.position_error_meters
    }

    /// Returns the absolute shortest-path heading error.
    #[must_use]
    pub const fn heading_error_radians(self) -> f64 {
        self.heading_error_radians
    }

    /// Returns the terminal planar speed.
    #[must_use]
    pub const fn linear_speed_meters_per_second(self) -> f64 {
        self.linear_speed_meters_per_second
    }

    /// Returns the terminal absolute yaw speed.
    #[must_use]
    pub const fn yaw_speed_radians_per_second(self) -> f64 {
        self.yaw_speed_radians_per_second
    }
}

impl VerificationEvidence for VerifiedMotionEvidence {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }

    fn conclusion(&self) -> VerificationConclusion {
        VerificationConclusion::Verified
    }
}

/// Fully validated successful motion receipt retained by the supervisor.
pub type VerifiedMotionReceipt = ExecutionReceipt<MotionObservation, VerifiedMotionEvidence>;

/// Encodes one real recorder event from the deterministic supervised worker.
///
/// # Errors
///
/// Returns [`EvidenceError::UnsupportedEvent`] for a payload outside the
/// reviewed deterministic-worker evidence contract.
#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive closed payload mapping keeps the reviewed wire contract visible"
)]
pub fn encode_execution_event(
    event: &ExecutionEvent,
) -> Result<wire::ExecutionEvent, EvidenceError> {
    use wire::execution_event::Payload;

    let payload = match event.payload() {
        ExecutionEventPayload::SkillInvoked {
            invocation_id,
            intent_id,
            skill_id,
            revision,
            principal_id,
            session_id,
            capability_id,
            invoked_at,
            deadline,
        } => Payload::SkillInvoked(wire::SkillInvoked {
            invocation_id: id(invocation_id.as_u128()),
            intent_id: id(intent_id.as_u128()),
            skill_id: id(skill_id.as_u128()),
            revision: revision.get(),
            principal_id: id(principal_id.as_u128()),
            session_id: id(session_id.as_u128()),
            capability_id: id(capability_id.as_u128()),
            invoked_at: Some(timestamp(invoked_at)),
            deadline: Some(timestamp(deadline)),
        }),
        ExecutionEventPayload::SkillFailed {
            invocation_id,
            occurred_at,
        } => {
            if invocation_id.as_u128() == 0 {
                return Err(EvidenceError::Invalid("skill failure invocation"));
            }
            Payload::SkillFailed(wire::SkillFailed {
                invocation_id: id(invocation_id.as_u128()),
                occurred_at: Some(timestamp(occurred_at)),
            })
        }
        ExecutionEventPayload::CapabilityEvaluated {
            invocation_id,
            availability,
        } => Payload::CapabilityEvaluated(wire::CapabilityEvaluated {
            invocation_id: id(invocation_id.as_u128()),
            availability: Some(encode_availability(availability)?),
        }),
        ExecutionEventPayload::IntentProposed { proposal } => {
            Payload::IntentProposed(wire::IntentProposed {
                invocation_id: id(proposal.invocation_id().as_u128()),
                invoked_at: Some(timestamp(proposal.invoked_at())),
                execution_id: id(proposal.execution_id().as_u128()),
                intent_id: id(proposal.intent_id().as_u128()),
                skill_id: id(proposal.skill_id().as_u128()),
                revision: proposal.revision().get(),
                principal_id: id(proposal.principal_id().as_u128()),
                session_id: id(proposal.session_id().as_u128()),
                availability: Some(encode_availability(proposal.availability())?),
                proposed_at: Some(timestamp(proposal.proposed_at())),
                deadline: Some(timestamp(proposal.deadline())),
                intent: Some(encode_intent(*proposal.intent())),
            })
        }
        ExecutionEventPayload::VisualMotionChecked { intent_id, check } => {
            Payload::VisualMotionChecked(crate::vision_evidence::encode_motion_check(
                intent_id, &check,
            ))
        }
        ExecutionEventPayload::WorldVisualPublicationBound { publication } => {
            Payload::WorldVisualPublicationBound(crate::vision_evidence::encode_publication(
                &publication,
            ))
        }
        ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance } => {
            Payload::CalibrationAcceptanceRecorded(
                crate::vision_evidence::encode_calibration_acceptance(&acceptance),
            )
        }
        ExecutionEventPayload::WorldEntityInvalidated { invalidation } => {
            Payload::WorldEntityInvalidated(crate::vision_evidence::encode_invalidation(
                &invalidation,
            ))
        }
        ExecutionEventPayload::WorldFrameEntity { entry } => {
            Payload::WorldFrameEntity(wire::WorldFrameEntity {
                frame: Some(encode_world_frame(entry.frame())),
                index: entry.index(),
                record: Some(encode_world_record(entry.record())),
            })
        }
        ExecutionEventPayload::WorldFrameCommitted { frame } => {
            Payload::WorldFrameCommitted(wire::WorldFrameCommitted {
                frame: Some(encode_world_frame(frame)),
            })
        }
        ExecutionEventPayload::WorldModelPublicationBound { publication } => {
            Payload::WorldModelPublicationBound(wire::WorldModelPublicationBound {
                selection: Some(encode_world_selection(publication.selection())),
                input: Some(encode_model_state_transport_input(publication.input())),
                completed_at: Some(timestamp(publication.completed_at())),
                published_at: Some(timestamp(publication.published_at())),
                payload_valid_until: publication.payload_valid_until().map(timestamp),
            })
        }
        ExecutionEventPayload::WorldIntentProposed { proposal } => {
            Payload::WorldIntentProposed(encode_world_proposal(&proposal)?)
        }
        ExecutionEventPayload::WorldMotionChecked { intent_id, check } => {
            Payload::WorldMotionChecked(wire::WorldMotionChecked {
                intent_id: id(intent_id.as_u128()),
                selection: Some(encode_world_selection(check.intent().selection())),
                stage: Some(match check.stage() {
                    kinetra_core::WorldMotionCheckStage::Admission => {
                        wire::world_motion_checked::Stage::Admission(wire::Empty {})
                    }
                    kinetra_core::WorldMotionCheckStage::Command { action_id } => {
                        wire::world_motion_checked::Stage::CommandActionId(id(action_id.as_u128()))
                    }
                    kinetra_core::WorldMotionCheckStage::Verification => {
                        wire::world_motion_checked::Stage::Verification(wire::Empty {})
                    }
                }),
                control_frame_id: id(check.control_frame().as_u128()),
                minimum_confidence: Some(check.minimum_confidence().get()),
                current_revision: check.current_revision().get(),
                current_entity: check.current_entity().map(encode_world_record),
                checked_at: Some(timestamp(check.checked_at())),
                decision: encode_world_decision(check.decision()).into(),
            })
        }
        ExecutionEventPayload::WorldCommandPrepared {
            intent_id,
            action_id,
            target,
            action,
            prepared_at,
        } => Payload::WorldCommandPrepared(wire::WorldCommandPrepared {
            intent_id: id(intent_id.as_u128()),
            action_id: id(action_id.as_u128()),
            target: Some(encode_pose(target)),
            prepared_at: Some(timestamp(prepared_at)),
            action: Some(match action {
                kinetra_core::MotionAction::Stop => {
                    wire::world_command_prepared::Action::Stop(wire::Empty {})
                }
                kinetra_core::MotionAction::ApplyVelocity { velocity } => {
                    wire::world_command_prepared::Action::ApplyVelocity(encode_velocity(velocity))
                }
            }),
        }),
        ExecutionEventPayload::JointIntentProposed { proposal } => {
            Payload::JointIntentProposed(wire::JointIntentProposed {
                invocation_id: id(proposal.invocation_id().as_u128()),
                invoked_at: Some(timestamp(proposal.invoked_at())),
                execution_id: id(proposal.execution_id().as_u128()),
                intent_id: id(proposal.intent_id().as_u128()),
                skill_id: id(proposal.skill_id().as_u128()),
                revision: proposal.revision().get(),
                principal_id: id(proposal.principal_id().as_u128()),
                session_id: id(proposal.session_id().as_u128()),
                availability: Some(encode_availability(proposal.availability())?),
                proposed_at: Some(timestamp(proposal.proposed_at())),
                deadline: Some(timestamp(proposal.deadline())),
                target_radians: Some(match *proposal.intent() {
                    kinetra_core::JointIntent::MoveTo(target) => target.radians(),
                }),
            })
        }
        ExecutionEventPayload::Requested {
            intent_id,
            principal_id,
            capability_id,
            device_id,
            requested_at,
        } => Payload::Requested(wire::Requested {
            intent_id: id(intent_id.as_u128()),
            principal_id: id(principal_id.as_u128()),
            capability_id: id(capability_id.as_u128()),
            device_id: id(device_id.as_u128()),
            requested_at: Some(timestamp(requested_at)),
        }),
        ExecutionEventPayload::AuthorityAllowed { evaluation } => {
            Payload::AuthorityAllowed(wire::AuthorityAllowed {
                evaluation: Some(encode_authority(evaluation)),
            })
        }
        ExecutionEventPayload::IntentAllowed { evaluation } => {
            Payload::IntentAllowed(wire::IntentAllowed {
                evaluation: Some(encode_safety(evaluation)),
            })
        }
        ExecutionEventPayload::PermitIssued {
            subject,
            scope,
            validity,
            evidence,
            resource_lease,
        } => Payload::PermitIssued(wire::PermitIssued {
            subject: Some(encode_subject(subject)),
            scope: Some(encode_scope(scope)),
            validity: Some(encode_validity(validity)),
            evidence: Some(encode_permit_state(evidence)),
            resource_lease: resource_lease.map(encode_resource_lease),
        }),
        ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            valid_until,
            armed_at,
        } => Payload::WatchdogArmed(wire::WatchdogArmed {
            session_id: id(session_id.as_u128()),
            valid_until: Some(timestamp(valid_until)),
            armed_at: Some(timestamp(armed_at)),
            heartbeat_at: Some(timestamp(heartbeat_at)),
        }),
        ExecutionEventPayload::WatchdogHeartbeat {
            session_id,
            valid_until,
            received_at,
            applied_at,
        } => Payload::WatchdogHeartbeat(wire::WatchdogHeartbeat {
            session_id: id(session_id.as_u128()),
            valid_until: Some(timestamp(valid_until)),
            received_at: Some(timestamp(received_at)),
            applied_at: Some(timestamp(applied_at)),
        }),
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until,
            detected_at,
            handled_at,
        } => Payload::WatchdogExpired(wire::WatchdogExpired {
            session_id: id(session_id.as_u128()),
            valid_until: Some(timestamp(valid_until)),
            detected_at: Some(timestamp(detected_at)),
            handled_at: Some(timestamp(handled_at)),
        }),
        ExecutionEventPayload::PolicyProduced {
            action_id,
            policy_id,
            produced_at,
            state_source,
            state_version,
        } => Payload::PolicyProduced(wire::PolicyProduced {
            action_id: id(action_id.as_u128()),
            policy_id: id(policy_id.as_u128()),
            produced_at: Some(timestamp(produced_at)),
            state_source_id: id(state_source.as_u128()),
            state_version: state_version.get(),
        }),
        ExecutionEventPayload::CommandAllowed {
            action_id,
            evaluation,
        } => Payload::CommandAllowed(wire::CommandAllowed {
            action_id: id(action_id.as_u128()),
            evaluation: Some(encode_safety(evaluation)),
        }),
        ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses,
        } => Payload::PermitUsed(wire::PermitUsed {
            evidence: Some(encode_permitted(&evidence)),
            remaining_uses,
        }),
        ExecutionEventPayload::Dispatched {
            action_id,
            device_id,
            dispatched_at,
        } => Payload::Dispatched(wire::Dispatched {
            action_id: id(action_id.as_u128()),
            device_id: id(device_id.as_u128()),
            dispatched_at: Some(timestamp(dispatched_at)),
        }),
        ExecutionEventPayload::Acknowledged { acknowledgement } => {
            Payload::Acknowledged(wire::Acknowledged {
                acknowledgement: Some(encode_ack(acknowledgement)),
            })
        }
        ExecutionEventPayload::Observed { observation } => Payload::Observed(wire::Observed {
            observation: Some(encode_observation(observation)),
        }),
        ExecutionEventPayload::JointFaultStopBound {
            primary_action_id,
            stop_action_id,
            submitted_at,
            complete_before,
            bound_at,
        } => Payload::JointFaultStopBound(wire::JointFaultStopBound {
            primary_action_id: id(primary_action_id.as_u128()),
            stop_action_id: id(stop_action_id.as_u128()),
            submitted_at: Some(timestamp(submitted_at)),
            complete_before: Some(timestamp(complete_before)),
            bound_at: Some(timestamp(bound_at)),
        }),
        ExecutionEventPayload::JointStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            attempted_at,
            complete_before,
            observed_at,
        } => Payload::JointStopAdmissionRejected(wire::JointStopAdmissionRejected {
            primary_action_id: id(primary_action_id.as_u128()),
            stop_action_id: id(stop_action_id.as_u128()),
            attempted_at: Some(timestamp(attempted_at)),
            complete_before: Some(timestamp(complete_before)),
            observed_at: Some(timestamp(observed_at)),
        }),
        ExecutionEventPayload::JointArrivalStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            selected_at,
            attempted_at,
            complete_before,
            observed_at,
        } => Payload::JointArrivalStopAdmissionRejected(wire::JointArrivalStopAdmissionRejected {
            primary_action_id: id(primary_action_id.as_u128()),
            stop_action_id: id(stop_action_id.as_u128()),
            selected_at: Some(timestamp(selected_at)),
            attempted_at: Some(timestamp(attempted_at)),
            complete_before: Some(timestamp(complete_before)),
            observed_at: Some(timestamp(observed_at)),
        }),
        ExecutionEventPayload::JointHoldingDeadlineReached {
            action_id,
            deadline,
            detected_at,
        } => Payload::JointHoldingDeadlineReached(wire::JointHoldingDeadlineReached {
            action_id: id(action_id.as_u128()),
            deadline: Some(timestamp(deadline)),
            detected_at: Some(timestamp(detected_at)),
        }),
        ExecutionEventPayload::JointCompletionDeadlineReached {
            action_id,
            stage,
            deadline,
            detected_at,
            supervised_at,
        } => Payload::JointCompletionDeadlineReached(wire::JointCompletionDeadlineReached {
            action_id: id(action_id.as_u128()),
            stage: encode_stage(stage).into(),
            deadline: Some(timestamp(deadline)),
            detected_at: Some(timestamp(detected_at)),
            supervised_at: Some(timestamp(supervised_at)),
        }),
        ExecutionEventPayload::JointOwnerFailureDetected {
            completion,
            received_at,
            detected_at,
        } => Payload::JointOwnerFailureDetected(wire::JointOwnerFailureDetected {
            completion: Some(encode_joint_completion(completion, received_at)),
            detected_at: Some(timestamp(detected_at)),
        }),
        ExecutionEventPayload::JointCompletionReceived {
            completion,
            received_at,
        } => Payload::JointCompletionReceived(encode_joint_completion(completion, received_at)),
        ExecutionEventPayload::JointRecordingHandoffFailed { failure } => {
            Payload::JointRecordingHandoffFailed(wire::JointRecordingHandoffFailed {
                reason: match failure.reason() {
                    kinetra_core::ExecutionEventRecordingError::Full => 1,
                    kinetra_core::ExecutionEventRecordingError::Closed => 2,
                    _ => return Err(EvidenceError::Invalid("handoff reason")),
                },
                first_local_sequence: failure.first_local_sequence().get(),
                reported_at: Some(timestamp(failure.reported_at())),
            })
        }
        ExecutionEventPayload::JointArrivalStopAdmitted {
            primary_action_id,
            stop_action_id,
            selected_at,
            submitted_at,
            complete_before,
        } => Payload::JointArrivalStopAdmitted(wire::JointArrivalStopAdmitted {
            primary_action_id: id(primary_action_id.as_u128()),
            stop_action_id: id(stop_action_id.as_u128()),
            selected_at: Some(timestamp(selected_at)),
            submitted_at: Some(timestamp(submitted_at)),
            complete_before: Some(timestamp(complete_before)),
        }),
        ExecutionEventPayload::JointArrivalStopSubmitted {
            primary_action_id,
            stop_action_id,
            submitted_at,
            complete_before,
        } => Payload::JointArrivalStopSubmitted(wire::JointArrivalStopSubmitted {
            primary_action_id: id(primary_action_id.as_u128()),
            stop_action_id: id(stop_action_id.as_u128()),
            submitted_at: Some(timestamp(submitted_at)),
            complete_before: Some(timestamp(complete_before)),
        }),
        ExecutionEventPayload::JointCommandPrepared { command } => {
            Payload::JointCommandPrepared(encode_joint_command(&command))
        }
        ExecutionEventPayload::JointStopReserved {
            primary_action_id,
            stop,
        } => Payload::JointStopReserved(wire::JointStopReserved {
            primary_action_id: id(primary_action_id.as_u128()),
            stop: Some(encode_joint_command(&stop)),
        }),
        ExecutionEventPayload::JointObservationChecked { state, checked_at } => {
            Payload::JointObservationChecked(wire::JointObservationChecked {
                state: Some(encode_joint_state(state)),
                checked_at: Some(timestamp(checked_at)),
            })
        }
        ExecutionEventPayload::JointObserved { state } => {
            Payload::JointObserved(encode_joint_state(state))
        }
        ExecutionEventPayload::GripperObserved { observation } => {
            Payload::GripperObserved(wire::GripperObserved {
                observation: Some(encode_gripper_observation(observation)),
            })
        }
        ExecutionEventPayload::VerificationCompleted {
            conclusion,
            verified_at,
        } => Payload::VerificationCompleted(wire::VerificationCompleted {
            conclusion: encode_conclusion(conclusion) as i32,
            verified_at: Some(timestamp(verified_at)),
        }),
        ExecutionEventPayload::CancellationRequested {
            reason,
            disposition,
            requested_at,
        } => Payload::CancellationRequested(wire::CancellationRequested {
            reason: encode_cancellation_reason(reason) as i32,
            disposition: Some(encode_cancellation_disposition(disposition)),
            requested_at: Some(timestamp(requested_at)),
        }),
        ExecutionEventPayload::RecordingDegraded { detected_at } => {
            Payload::RecordingDegraded(wire::RecordingDegraded {
                detected_at: Some(timestamp(detected_at)),
            })
        }
        ExecutionEventPayload::FallbackStarted {
            action_id,
            trigger,
            orphan_behavior,
            started_at,
        } => Payload::FallbackStarted(wire::FallbackStarted {
            action_id: id(action_id.as_u128()),
            trigger: encode_fallback_trigger(trigger) as i32,
            orphan_behavior: encode_orphan(orphan_behavior) as i32,
            started_at: Some(timestamp(started_at)),
        }),
        ExecutionEventPayload::FallbackVerified {
            action_id,
            conclusion,
            verified_at,
        } => Payload::FallbackVerified(wire::FallbackVerified {
            action_id: id(action_id.as_u128()),
            conclusion: encode_conclusion(conclusion) as i32,
            verified_at: Some(timestamp(verified_at)),
        }),
        ExecutionEventPayload::Terminal { receipt } => Payload::Terminal(wire::Terminal {
            receipt: Some(encode_terminal_receipt(receipt)),
        }),
        ExecutionEventPayload::ModelStateInferenceRequested { input } => {
            Payload::ModelStateInferenceRequested(wire::ModelStateInferenceRequested {
                input: Some(encode_model_state_transport_input(input)),
            })
        }
        ExecutionEventPayload::ModelStateInferenceCompleted { receipt } => {
            Payload::ModelStateInferenceCompleted(wire::ModelStateInferenceCompleted {
                result: Some(encode_model_state_inference_result(receipt)),
            })
        }
        ExecutionEventPayload::DeadlineExceeded {
            stage,
            deadline_at,
            detected_at,
        } => Payload::DeadlineExceeded(wire::DeadlineExceeded {
            stage: encode_stage(stage).into(),
            deadline_at: Some(timestamp(deadline_at)),
            detected_at: Some(timestamp(detected_at)),
        }),
        ExecutionEventPayload::IntentClamped { finding } => {
            Payload::IntentClamped(wire::IntentIntervention {
                finding: Some(encode_finding(finding)),
            })
        }
        ExecutionEventPayload::IntentRejected { finding } => {
            Payload::IntentRejected(wire::IntentIntervention {
                finding: Some(encode_finding(finding)),
            })
        }
        ExecutionEventPayload::CommandClamped { action_id, finding } => {
            Payload::CommandClamped(wire::CommandIntervention {
                action_id: id(action_id.as_u128()),
                finding: Some(encode_finding(finding)),
            })
        }
        ExecutionEventPayload::CommandRejected { action_id, finding } => {
            Payload::CommandRejected(wire::CommandIntervention {
                action_id: id(action_id.as_u128()),
                finding: Some(encode_finding(finding)),
            })
        }
        ExecutionEventPayload::CommandInterrupted {
            action_id,
            finding,
            orphan_behavior,
        } => Payload::CommandInterrupted(wire::CommandInterrupted {
            action_id: id(action_id.as_u128()),
            finding: Some(encode_finding(finding)),
            orphan_behavior: encode_orphan(orphan_behavior).into(),
        }),
        ExecutionEventPayload::AdmissionLeaseExpired {
            session_id,
            heartbeat_at,
            valid_until,
            checked_at,
            rejected_at,
        } => Payload::AdmissionLeaseExpired(wire::AdmissionLeaseExpired {
            session_id: id(session_id.as_u128()),
            heartbeat_at: Some(timestamp(heartbeat_at)),
            valid_until: Some(timestamp(valid_until)),
            checked_at: Some(timestamp(checked_at)),
            rejected_at: Some(timestamp(rejected_at)),
        }),
        ExecutionEventPayload::ResourceLeaseExpired {
            resource_id,
            generation,
            valid_until,
            detected_at,
            handled_at,
        } => Payload::ResourceLeaseExpired(wire::ResourceLeaseExpired {
            resource_id: id(resource_id.as_u128()),
            generation: generation.get(),
            valid_until: Some(timestamp(valid_until)),
            detected_at: Some(timestamp(detected_at)),
            handled_at: Some(timestamp(handled_at)),
        }),
        ExecutionEventPayload::EmergencyStopLatched { latch, detected_at } => {
            Payload::EmergencyStopLatched(wire::EmergencyStopLatched {
                rule_id: id(latch.rule_id().as_u128()),
                latched_at: Some(timestamp(latch.latched_at())),
                detected_at: Some(timestamp(detected_at)),
            })
        }
        ExecutionEventPayload::AuthorityRejected { evaluation, reason } => {
            Payload::AuthorityRejected(wire::AuthorityRejected {
                evaluation: Some(encode_authority(evaluation)),
                reason: encode_authority_reason(reason).into(),
            })
        }
        payload => return Err(EvidenceError::UnsupportedEvent(payload.kind())),
    };
    Ok(wire::ExecutionEvent {
        sequence: event.sequence().get(),
        event_id: id(event.event_id().as_u128()),
        episode_id: id(event.episode_id().as_u128()),
        execution_id: id(event.execution_id().as_u128()),
        recorded_at: Some(timestamp(event.recorded_at())),
        payload: Some(payload),
    })
}

/// Decodes and causally validates one V1 deterministic-worker recorder event.
///
/// # Errors
///
/// Rejects absent fields, malformed identifiers, unknown enums, invalid numbers, and
/// incoherent domain construction.
#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive closed payload mapping keeps the reviewed wire contract visible"
)]
pub fn decode_execution_event(
    event: wire::ExecutionEvent,
) -> Result<ExecutionEvent, EvidenceError> {
    use wire::execution_event::Payload;

    let payload = match required(event.payload, "event payload")? {
        Payload::AdmissionLeaseExpired(value) => {
            let heartbeat_at = decode_timestamp(required(value.heartbeat_at, "heartbeat_at")?)?;
            let valid_until = decode_timestamp(required(value.valid_until, "valid_until")?)?;
            let checked_at = decode_timestamp(required(value.checked_at, "checked_at")?)?;
            ordered_event_time(heartbeat_at, valid_until)?;
            if heartbeat_at == valid_until {
                return Err(EvidenceError::Invalid("empty admission lease"));
            }
            ordered_event_time(valid_until, checked_at)?;
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id: SessionId::from_u128(parse_id(&value.session_id)?),
                heartbeat_at,
                valid_until,
                checked_at,
                rejected_at: decode_timestamp(required(value.rejected_at, "rejected_at")?)?,
            }
        }
        Payload::DeadlineExceeded(value) => {
            let deadline_at = decode_timestamp(required(value.deadline_at, "deadline_at")?)?;
            let detected_at = decode_timestamp(required(value.detected_at, "detected_at")?)?;
            ordered_event_time(deadline_at, detected_at)?;
            ExecutionEventPayload::DeadlineExceeded {
                stage: decode_stage(value.stage)?,
                deadline_at,
                detected_at,
            }
        }
        Payload::IntentClamped(value) => ExecutionEventPayload::IntentClamped {
            finding: decode_finding(required(value.finding, "safety finding")?)?,
        },
        Payload::IntentRejected(value) => ExecutionEventPayload::IntentRejected {
            finding: decode_finding(required(value.finding, "safety finding")?)?,
        },
        Payload::CommandClamped(value) => ExecutionEventPayload::CommandClamped {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            finding: decode_finding(required(value.finding, "safety finding")?)?,
        },
        Payload::CommandRejected(value) => ExecutionEventPayload::CommandRejected {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            finding: decode_finding(required(value.finding, "safety finding")?)?,
        },
        Payload::CommandInterrupted(value) => ExecutionEventPayload::CommandInterrupted {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            finding: decode_finding(required(value.finding, "safety finding")?)?,
            orphan_behavior: decode_orphan(value.orphan_behavior)?,
        },
        Payload::ResourceLeaseExpired(value) => {
            let valid_until = decode_timestamp(required(value.valid_until, "valid_until")?)?;
            let detected_at = decode_timestamp(required(value.detected_at, "detected_at")?)?;
            let handled_at = decode_timestamp(required(value.handled_at, "handled_at")?)?;
            ordered_event_time(valid_until, detected_at)?;
            ordered_event_time(detected_at, handled_at)?;
            ExecutionEventPayload::ResourceLeaseExpired {
                resource_id: ResourceId::from_u128(parse_id(&value.resource_id)?),
                generation: ResourceGeneration::new(value.generation)
                    .ok_or(EvidenceError::Invalid("resource generation"))?,
                valid_until,
                detected_at,
                handled_at,
            }
        }
        Payload::EmergencyStopLatched(value) => {
            let latched_at = decode_timestamp(required(value.latched_at, "latched_at")?)?;
            let detected_at = decode_timestamp(required(value.detected_at, "detected_at")?)?;
            ordered_event_time(latched_at, detected_at)?;
            ExecutionEventPayload::EmergencyStopLatched {
                latch: EmergencyStopLatch::new(
                    SafetyRuleId::from_u128(parse_id(&value.rule_id)?),
                    latched_at,
                ),
                detected_at,
            }
        }
        Payload::AuthorityRejected(value) => ExecutionEventPayload::AuthorityRejected {
            evaluation: decode_authority(required(value.evaluation, "authority evaluation")?)?,
            reason: decode_authority_reason(value.reason)?,
        },
        Payload::SkillInvoked(value) => ExecutionEventPayload::SkillInvoked {
            invocation_id: InvocationId::from_u128(parse_id(&value.invocation_id)?),
            intent_id: IntentId::from_u128(parse_id(&value.intent_id)?),
            skill_id: SkillId::from_u128(parse_id(&value.skill_id)?),
            revision: revision(value.revision)?,
            principal_id: PrincipalId::from_u128(parse_id(&value.principal_id)?),
            session_id: SessionId::from_u128(parse_id(&value.session_id)?),
            capability_id: CapabilityId::from_u128(parse_id(&value.capability_id)?),
            invoked_at: decode_timestamp(required(value.invoked_at, "invoked_at")?)?,
            deadline: decode_timestamp(required(value.deadline, "deadline")?)?,
        },
        Payload::SkillFailed(value) => {
            let invocation_id = InvocationId::from_u128(parse_id(&value.invocation_id)?);
            if invocation_id.as_u128() == 0 {
                return Err(EvidenceError::Invalid("skill failure invocation"));
            }
            ExecutionEventPayload::SkillFailed {
                invocation_id,
                occurred_at: decode_timestamp(required(
                    value.occurred_at,
                    "skill failure occurrence",
                )?)?,
            }
        }
        Payload::CapabilityEvaluated(value) => ExecutionEventPayload::CapabilityEvaluated {
            invocation_id: InvocationId::from_u128(parse_id(&value.invocation_id)?),
            availability: decode_availability(required(value.availability, "availability")?)?,
        },
        Payload::IntentProposed(value) => {
            let availability = decode_availability(required(value.availability, "availability")?)?;
            let capability_id = availability.capability_id();
            let skill_id = SkillId::from_u128(parse_id(&value.skill_id)?);
            let skill_revision = revision(value.revision)?;
            let descriptor = SkillDescriptor::new(
                skill_id,
                skill_revision,
                &[capability_id],
                SkillRequirementLimit::new(1).map_err(|_| EvidenceError::Invalid("skill limit"))?,
                CancellationSupport::Supported,
            )
            .map_err(|_| EvidenceError::Invalid("skill descriptor"))?;
            let context = SkillContext::new(
                InvocationId::from_u128(parse_id(&value.invocation_id)?),
                ExecutionId::from_u128(parse_id(&value.execution_id)?),
                IntentId::from_u128(parse_id(&value.intent_id)?),
                skill_id,
                skill_revision,
                PrincipalId::from_u128(parse_id(&value.principal_id)?),
                SessionId::from_u128(parse_id(&value.session_id)?),
                capability_id,
                decode_timestamp(required(value.invoked_at, "invoked_at")?)?,
                decode_timestamp(required(value.deadline, "deadline")?)?,
                availability,
            )
            .map_err(|_| EvidenceError::Invalid("skill context"))?;
            let proposal = context
                .propose(
                    &descriptor,
                    decode_intent(required(value.intent, "intent")?)?,
                    decode_timestamp(required(value.proposed_at, "proposed_at")?)?,
                )
                .map_err(|_| EvidenceError::Invalid("intent proposal"))?;
            ExecutionEventPayload::IntentProposed { proposal }
        }
        Payload::VisualMotionChecked(value) => {
            let (intent_id, check) = crate::vision_evidence::decode_motion_check(value)?;
            ExecutionEventPayload::VisualMotionChecked { intent_id, check }
        }
        Payload::WorldVisualPublicationBound(value) => {
            ExecutionEventPayload::WorldVisualPublicationBound {
                publication: crate::vision_evidence::decode_publication(value)?,
            }
        }
        Payload::CalibrationAcceptanceRecorded(value) => {
            ExecutionEventPayload::CalibrationAcceptanceRecorded {
                acceptance: crate::vision_evidence::decode_calibration_acceptance(value)?,
            }
        }
        Payload::WorldEntityInvalidated(value) => ExecutionEventPayload::WorldEntityInvalidated {
            invalidation: crate::vision_evidence::decode_invalidation(value)?,
        },
        Payload::WorldFrameEntity(value) => ExecutionEventPayload::WorldFrameEntity {
            entry: kinetra_core::WorldFrameEntity::new(
                decode_world_frame(required(value.frame, "frame")?)?,
                value.index,
                decode_world_record(required(value.record, "frame entity")?)?,
            )
            .map_err(|_| EvidenceError::Invalid("World frame entry"))?,
        },
        Payload::WorldFrameCommitted(value) => ExecutionEventPayload::WorldFrameCommitted {
            frame: decode_world_frame(required(value.frame, "frame")?)?,
        },
        Payload::WorldModelPublicationBound(value) => {
            let publication = kinetra_core::WorldModelPublication::new(
                decode_world_selection(required(value.selection, "publication selection")?)?,
                decode_model_state_transport_input(required(value.input, "publication input")?)
                    .map_err(|_| EvidenceError::Invalid("publication model input"))?,
                decode_timestamp(required(value.completed_at, "publication completed_at")?)?,
                decode_timestamp(required(value.published_at, "publication published_at")?)?,
                value
                    .payload_valid_until
                    .map(decode_timestamp)
                    .transpose()?,
            )
            .map_err(|_| EvidenceError::Invalid("World model publication"))?;
            ExecutionEventPayload::WorldModelPublicationBound { publication }
        }
        Payload::WorldIntentProposed(value) => ExecutionEventPayload::WorldIntentProposed {
            proposal: decode_world_proposal(value)?,
        },
        Payload::WorldMotionChecked(value) => {
            let stage = match required(value.stage, "World check stage")? {
                wire::world_motion_checked::Stage::Admission(_) => {
                    kinetra_core::WorldMotionCheckStage::Admission
                }
                wire::world_motion_checked::Stage::CommandActionId(action) => {
                    kinetra_core::WorldMotionCheckStage::Command {
                        action_id: ActionId::from_u128(parse_id(&action)?),
                    }
                }
                wire::world_motion_checked::Stage::Verification(_) => {
                    kinetra_core::WorldMotionCheckStage::Verification
                }
            };
            let intent = kinetra_core::WorldMotionIntent::new(decode_world_selection(required(
                value.selection,
                "World selection",
            )?)?)
            .map_err(|_| EvidenceError::Invalid("World intent profile"))?;
            let check = kinetra_core::WorldMotionCheck::evaluate(
                intent,
                stage,
                FrameId::from_u128(parse_id(&value.control_frame_id)?),
                kinetra_core::WorldEntityConfidence::new(required(
                    value.minimum_confidence,
                    "World minimum confidence",
                )?)
                .map_err(|_| EvidenceError::Invalid("World minimum confidence"))?,
                kinetra_core::WorldSceneRevision::new(value.current_revision),
                value.current_entity.map(decode_world_record).transpose()?,
                decode_timestamp(required(value.checked_at, "World checked_at")?)?,
            );
            if value.decision != i32::from(encode_world_decision(check.decision())) {
                return Err(EvidenceError::Invalid(
                    "World check decision differs from derived evidence",
                ));
            }
            ExecutionEventPayload::WorldMotionChecked {
                intent_id: IntentId::from_u128(parse_id(&value.intent_id)?),
                check,
            }
        }
        Payload::WorldCommandPrepared(value) => ExecutionEventPayload::WorldCommandPrepared {
            intent_id: IntentId::from_u128(parse_id(&value.intent_id)?),
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            target: decode_pose(required(value.target, "World command target")?)?,
            prepared_at: decode_timestamp(required(value.prepared_at, "World command time")?)?,
            action: match required(value.action, "World command action")? {
                wire::world_command_prepared::Action::Stop(_) => kinetra_core::MotionAction::Stop,
                wire::world_command_prepared::Action::ApplyVelocity(velocity) => {
                    kinetra_core::MotionAction::ApplyVelocity {
                        velocity: decode_velocity(velocity)?,
                    }
                }
            },
        },
        Payload::JointIntentProposed(value) => {
            let availability = decode_availability(required(value.availability, "availability")?)?;
            let capability_id = availability.capability_id();
            let skill_id = SkillId::from_u128(parse_id(&value.skill_id)?);
            let skill_revision = revision(value.revision)?;
            let descriptor = SkillDescriptor::new(
                skill_id,
                skill_revision,
                &[capability_id],
                SkillRequirementLimit::new(1).map_err(|_| EvidenceError::Invalid("skill limit"))?,
                CancellationSupport::Supported,
            )
            .map_err(|_| EvidenceError::Invalid("skill descriptor"))?;
            let context = SkillContext::new(
                InvocationId::from_u128(parse_id(&value.invocation_id)?),
                ExecutionId::from_u128(parse_id(&value.execution_id)?),
                IntentId::from_u128(parse_id(&value.intent_id)?),
                skill_id,
                skill_revision,
                PrincipalId::from_u128(parse_id(&value.principal_id)?),
                SessionId::from_u128(parse_id(&value.session_id)?),
                capability_id,
                decode_timestamp(required(value.invoked_at, "invoked_at")?)?,
                decode_timestamp(required(value.deadline, "deadline")?)?,
                availability,
            )
            .map_err(|_| EvidenceError::Invalid("skill context"))?;
            let proposal = context
                .propose(
                    &descriptor,
                    kinetra_core::JointIntent::MoveTo(
                        kinetra_core::JointAngle::new(required(
                            value.target_radians,
                            "joint target",
                        )?)
                        .map_err(|_| EvidenceError::Invalid("joint target"))?,
                    ),
                    decode_timestamp(required(value.proposed_at, "proposed_at")?)?,
                )
                .map_err(|_| EvidenceError::Invalid("intent proposal"))?;
            ExecutionEventPayload::JointIntentProposed { proposal }
        }
        Payload::Requested(value) => ExecutionEventPayload::Requested {
            intent_id: IntentId::from_u128(parse_id(&value.intent_id)?),
            principal_id: PrincipalId::from_u128(parse_id(&value.principal_id)?),
            capability_id: CapabilityId::from_u128(parse_id(&value.capability_id)?),
            device_id: DeviceId::from_u128(parse_id(&value.device_id)?),
            requested_at: decode_timestamp(required(value.requested_at, "requested_at")?)?,
        },
        Payload::AuthorityAllowed(value) => ExecutionEventPayload::AuthorityAllowed {
            evaluation: decode_authority(required(value.evaluation, "authority evaluation")?)?,
        },
        Payload::IntentAllowed(value) => ExecutionEventPayload::IntentAllowed {
            evaluation: decode_safety(required(value.evaluation, "safety evaluation")?)?,
        },
        Payload::PermitIssued(value) => {
            let subject = decode_subject(required(value.subject, "permit subject")?)?;
            let scope = decode_scope(required(value.scope, "permit scope")?)?;
            let validity = decode_validity(required(value.validity, "permit validity")?)?;
            let evidence = decode_permit_state(required(value.evidence, "permit evidence")?)?;
            let resource_lease = value
                .resource_lease
                .map(decode_resource_lease)
                .transpose()?;
            if let Some(lease) = resource_lease {
                if lease.execution_id() != subject.execution_id()
                    || lease.granted_at().domain() != validity.issued_at().domain()
                    || lease.granted_at().as_nanos() > validity.issued_at().as_nanos()
                    || lease.valid_until().domain() != validity.expires_at().domain()
                    || lease.valid_until().as_nanos() < validity.expires_at().as_nanos()
                {
                    return Err(EvidenceError::Invalid("permit resource lease"));
                }
            }
            ExecutionEventPayload::PermitIssued {
                subject,
                scope,
                validity,
                evidence,
                resource_lease,
            }
        }
        Payload::WatchdogArmed(value) => ExecutionEventPayload::WatchdogArmed {
            session_id: SessionId::from_u128(parse_id(&value.session_id)?),
            heartbeat_at: decode_timestamp(required(value.heartbeat_at, "heartbeat_at")?)?,
            valid_until: decode_timestamp(required(value.valid_until, "valid_until")?)?,
            armed_at: decode_timestamp(required(value.armed_at, "armed_at")?)?,
        },
        Payload::WatchdogHeartbeat(value) => ExecutionEventPayload::WatchdogHeartbeat {
            session_id: SessionId::from_u128(parse_id(&value.session_id)?),
            valid_until: decode_timestamp(required(value.valid_until, "valid_until")?)?,
            received_at: decode_timestamp(required(value.received_at, "received_at")?)?,
            applied_at: decode_timestamp(required(value.applied_at, "applied_at")?)?,
        },
        Payload::WatchdogExpired(value) => ExecutionEventPayload::WatchdogExpired {
            session_id: SessionId::from_u128(parse_id(&value.session_id)?),
            valid_until: decode_timestamp(required(value.valid_until, "valid_until")?)?,
            detected_at: decode_timestamp(required(value.detected_at, "detected_at")?)?,
            handled_at: decode_timestamp(required(value.handled_at, "handled_at")?)?,
        },
        Payload::PolicyProduced(value) => ExecutionEventPayload::PolicyProduced {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            policy_id: PolicyId::from_u128(parse_id(&value.policy_id)?),
            produced_at: decode_timestamp(required(value.produced_at, "produced_at")?)?,
            state_source: StateSourceId::from_u128(parse_id(&value.state_source_id)?),
            state_version: StateVersion::new(value.state_version),
        },
        Payload::CommandAllowed(value) => ExecutionEventPayload::CommandAllowed {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            evaluation: decode_safety(required(value.evaluation, "safety evaluation")?)?,
        },
        Payload::PermitUsed(value) => {
            let evidence = decode_permitted(required(value.evidence, "action evidence")?)?;
            if value.remaining_uses >= evidence.validity().use_limit().get() {
                return Err(EvidenceError::Invalid("remaining permit uses"));
            }
            ExecutionEventPayload::PermitUsed {
                evidence,
                remaining_uses: value.remaining_uses,
            }
        }
        Payload::Dispatched(value) => ExecutionEventPayload::Dispatched {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            device_id: DeviceId::from_u128(parse_id(&value.device_id)?),
            dispatched_at: decode_timestamp(required(value.dispatched_at, "dispatched_at")?)?,
        },
        Payload::Acknowledged(value) => ExecutionEventPayload::Acknowledged {
            acknowledgement: decode_ack(required(value.acknowledgement, "acknowledgement")?)?,
        },
        Payload::Observed(value) => ExecutionEventPayload::Observed {
            observation: decode_observation(required(value.observation, "observation")?)?,
        },
        Payload::JointFaultStopBound(value) => ExecutionEventPayload::JointFaultStopBound {
            primary_action_id: ActionId::from_u128(parse_id(&value.primary_action_id)?),
            stop_action_id: ActionId::from_u128(parse_id(&value.stop_action_id)?),
            submitted_at: decode_timestamp(required(value.submitted_at, "fault Stop submission")?)?,
            complete_before: decode_timestamp(required(
                value.complete_before,
                "fault Stop completion deadline",
            )?)?,
            bound_at: decode_timestamp(required(value.bound_at, "fault Stop binding time")?)?,
        },
        Payload::JointStopAdmissionRejected(value) => {
            ExecutionEventPayload::JointStopAdmissionRejected {
                primary_action_id: ActionId::from_u128(parse_id(&value.primary_action_id)?),
                stop_action_id: ActionId::from_u128(parse_id(&value.stop_action_id)?),
                attempted_at: decode_timestamp(required(value.attempted_at, "attempted_at")?)?,
                complete_before: decode_timestamp(required(
                    value.complete_before,
                    "complete_before",
                )?)?,
                observed_at: decode_timestamp(required(value.observed_at, "observed_at")?)?,
            }
        }
        Payload::JointArrivalStopAdmissionRejected(value) => {
            ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                primary_action_id: ActionId::from_u128(parse_id(&value.primary_action_id)?),
                stop_action_id: ActionId::from_u128(parse_id(&value.stop_action_id)?),
                selected_at: decode_timestamp(required(value.selected_at, "arrival selection")?)?,
                attempted_at: decode_timestamp(required(
                    value.attempted_at,
                    "arrival Stop entry",
                )?)?,
                complete_before: decode_timestamp(required(
                    value.complete_before,
                    "arrival Stop deadline",
                )?)?,
                observed_at: decode_timestamp(required(
                    value.observed_at,
                    "arrival refusal observation",
                )?)?,
            }
        }
        Payload::JointHoldingDeadlineReached(value) => {
            ExecutionEventPayload::JointHoldingDeadlineReached {
                action_id: ActionId::from_u128(parse_id(&value.action_id)?),
                deadline: decode_timestamp(required(value.deadline, "joint holding deadline")?)?,
                detected_at: decode_timestamp(required(
                    value.detected_at,
                    "joint holding detection",
                )?)?,
            }
        }
        Payload::JointCompletionDeadlineReached(value) => {
            ExecutionEventPayload::JointCompletionDeadlineReached {
                action_id: ActionId::from_u128(parse_id(&value.action_id)?),
                stage: decode_stage(value.stage)?,
                deadline: decode_timestamp(required(value.deadline, "joint completion deadline")?)?,
                detected_at: decode_timestamp(required(
                    value.detected_at,
                    "joint timeout detection",
                )?)?,
                supervised_at: decode_timestamp(required(
                    value.supervised_at,
                    "joint timeout supervision",
                )?)?,
            }
        }
        Payload::JointOwnerFailureDetected(value) => {
            let ExecutionEventPayload::JointCompletionReceived {
                completion,
                received_at,
            } = decode_joint_completion(required(value.completion, "owner failure completion")?)?
            else {
                return Err(EvidenceError::Invalid("owner failure completion"));
            };
            ExecutionEventPayload::JointOwnerFailureDetected {
                completion,
                received_at,
                detected_at: decode_timestamp(required(
                    value.detected_at,
                    "owner failure supervision",
                )?)?,
            }
        }
        Payload::JointCompletionReceived(value) => decode_joint_completion(value)?,
        Payload::JointRecordingHandoffFailed(value) => {
            ExecutionEventPayload::JointRecordingHandoffFailed {
                failure: kinetra_core::RecordingHandoffFailure::new(
                    match value.reason {
                        1 => kinetra_core::ExecutionEventRecordingError::Full,
                        2 => kinetra_core::ExecutionEventRecordingError::Closed,
                        _ => return Err(EvidenceError::Invalid("handoff reason")),
                    },
                    EventSequence::new(value.first_local_sequence),
                    decode_timestamp(required(value.reported_at, "handoff report time")?)?,
                )
                .map_err(|_| EvidenceError::Invalid("handoff report"))?,
            }
        }
        Payload::JointArrivalStopAdmitted(value) => {
            ExecutionEventPayload::JointArrivalStopAdmitted {
                primary_action_id: ActionId::from_u128(parse_id(&value.primary_action_id)?),
                stop_action_id: ActionId::from_u128(parse_id(&value.stop_action_id)?),
                selected_at: decode_timestamp(required(value.selected_at, "arrival decision")?)?,
                submitted_at: decode_timestamp(required(
                    value.submitted_at,
                    "arrival owner entry",
                )?)?,
                complete_before: decode_timestamp(required(
                    value.complete_before,
                    "arrival completion deadline",
                )?)?,
            }
        }
        Payload::JointArrivalStopSubmitted(value) => {
            let primary_action_id = ActionId::from_u128(parse_id(&value.primary_action_id)?);
            let stop_action_id = ActionId::from_u128(parse_id(&value.stop_action_id)?);
            let submitted_at =
                decode_timestamp(required(value.submitted_at, "Stop submission time")?)?;
            let complete_before =
                decode_timestamp(required(value.complete_before, "Stop completion deadline")?)?;
            if primary_action_id == stop_action_id
                || !complete_before
                    .checked_duration_since(submitted_at)
                    .is_ok_and(|duration| !duration.is_zero())
            {
                return Err(EvidenceError::Invalid("arrival Stop admission"));
            }
            ExecutionEventPayload::JointArrivalStopSubmitted {
                primary_action_id,
                stop_action_id,
                submitted_at,
                complete_before,
            }
        }
        Payload::JointCommandPrepared(value) => ExecutionEventPayload::JointCommandPrepared {
            command: decode_joint_command(value)?,
        },
        Payload::JointStopReserved(value) => {
            let primary_action_id = ActionId::from_u128(parse_id(&value.primary_action_id)?);
            let stop = decode_joint_command(required(value.stop, "reserved Stop")?)?;
            if stop.action() != kinetra_core::JointAction::Stop
                || stop.permit().action_id() == primary_action_id
            {
                return Err(EvidenceError::Invalid("joint Stop reservation"));
            }
            ExecutionEventPayload::JointStopReserved {
                primary_action_id,
                stop,
            }
        }
        Payload::JointObservationChecked(value) => ExecutionEventPayload::JointObservationChecked {
            state: decode_joint_state(required(value.state, "joint checked state")?)?,
            checked_at: decode_timestamp(required(value.checked_at, "joint comparison time")?)?,
        },
        Payload::JointObserved(value) => ExecutionEventPayload::JointObserved {
            state: decode_joint_state(value)?,
        },
        Payload::GripperObserved(value) => ExecutionEventPayload::GripperObserved {
            observation: decode_gripper_observation(required(
                value.observation,
                "gripper observation",
            )?)?,
        },
        Payload::VerificationCompleted(value) => ExecutionEventPayload::VerificationCompleted {
            conclusion: decode_conclusion(value.conclusion)?,
            verified_at: decode_timestamp(required(value.verified_at, "verified_at")?)?,
        },
        Payload::CancellationRequested(value) => ExecutionEventPayload::CancellationRequested {
            reason: decode_cancellation_reason(value.reason)?,
            disposition: decode_cancellation_disposition(required(
                value.disposition,
                "cancellation disposition",
            )?)?,
            requested_at: decode_timestamp(required(value.requested_at, "requested_at")?)?,
        },
        Payload::RecordingDegraded(value) => ExecutionEventPayload::RecordingDegraded {
            detected_at: decode_timestamp(required(value.detected_at, "detected_at")?)?,
        },
        Payload::FallbackStarted(value) => ExecutionEventPayload::FallbackStarted {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            trigger: decode_fallback_trigger(value.trigger)?,
            orphan_behavior: decode_orphan(value.orphan_behavior)?,
            started_at: decode_timestamp(required(value.started_at, "started_at")?)?,
        },
        Payload::FallbackVerified(value) => ExecutionEventPayload::FallbackVerified {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            conclusion: decode_conclusion(value.conclusion)?,
            verified_at: decode_timestamp(required(value.verified_at, "verified_at")?)?,
        },
        Payload::Terminal(value) => ExecutionEventPayload::Terminal {
            receipt: decode_terminal_receipt(required(value.receipt, "terminal receipt")?)?,
        },
        Payload::ModelStateInferenceRequested(value) => {
            ExecutionEventPayload::ModelStateInferenceRequested {
                input: decode_model_state_transport_input(required(value.input, "input")?)
                    .map_err(|_| EvidenceError::Invalid("model-state input"))?,
            }
        }
        Payload::ModelStateInferenceCompleted(value) => {
            ExecutionEventPayload::ModelStateInferenceCompleted {
                receipt: decode_model_state_inference_result(required(
                    value.result,
                    "model-state result",
                )?)
                .map_err(|_| EvidenceError::Invalid("model-state result"))?,
            }
        }
    };
    ExecutionEvent::new(
        EventId::from_u128(parse_id(&event.event_id)?),
        EpisodeId::from_u128(parse_id(&event.episode_id)?),
        ExecutionId::from_u128(parse_id(&event.execution_id)?),
        EventSequence::new(event.sequence),
        decode_timestamp(required(event.recorded_at, "recorded_at")?)?,
        payload,
    )
    .map_err(|_| EvidenceError::Invalid("execution event"))
}

/// Encodes a validated successful motion receipt.
#[must_use]
pub fn encode_verified_motion_receipt(
    receipt: &VerifiedMotionReceipt,
) -> wire::VerifiedMotionReceipt {
    let verification = *receipt.verification();
    wire::VerifiedMotionReceipt {
        action_evidence: Some(encode_permitted(&receipt.action_evidence())),
        acknowledgement: Some(encode_ack(receipt.acknowledgement())),
        observation: Some(encode_observation(*receipt.observation())),
        target: Some(encode_pose(verification.target())),
        verified_observation: Some(encode_pose(verification.observed())),
        position_error_meters: verification.position_error_meters(),
        heading_error_radians: verification.heading_error_radians(),
        linear_speed_meters_per_second: verification.linear_speed_meters_per_second(),
        yaw_speed_radians_per_second: verification.yaw_speed_radians_per_second(),
        verified_at: Some(timestamp(verification.verified_at())),
        recorded_at: Some(timestamp(receipt.recorded_at())),
    }
}

/// Decodes and causally validates a successful motion receipt.
///
/// # Errors
///
/// Rejects missing, malformed, inconsistent, or non-verified evidence.
pub fn decode_verified_motion_receipt(
    value: wire::VerifiedMotionReceipt,
) -> Result<VerifiedMotionReceipt, EvidenceError> {
    let action = decode_permitted(required(value.action_evidence, "action evidence")?)?;
    let acknowledgement = decode_ack(required(value.acknowledgement, "acknowledgement")?)?;
    let observation = decode_observation(required(value.observation, "observation")?)?;
    let verification = VerifiedMotionEvidence::new(
        decode_pose(required(value.target, "target")?)?,
        decode_pose(required(
            value.verified_observation,
            "verified observation",
        )?)?,
        observation,
        value.position_error_meters,
        value.heading_error_radians,
        value.linear_speed_meters_per_second,
        value.yaw_speed_radians_per_second,
        decode_timestamp(required(value.verified_at, "verified_at")?)?,
    )?;
    ExecutionReceipt::new(
        action,
        acknowledgement,
        observation,
        verification,
        decode_timestamp(required(value.recorded_at, "recorded_at")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("verified motion receipt"))
}

/// Encodes one validated non-success execution receipt.
#[must_use]
pub fn encode_terminal_receipt(
    receipt: ExecutionTerminalReceipt,
) -> wire::ExecutionTerminalReceipt {
    use wire::execution_terminal_receipt::Termination;
    let termination = match receipt.termination() {
        ExecutionTermination::Failed {
            stage,
            reason,
            occurred_at,
        } => Termination::Failed(wire::ExecutionFailed {
            stage: encode_stage(stage) as i32,
            reason: encode_failure_reason(reason) as i32,
            occurred_at: Some(timestamp(occurred_at)),
        }),
        ExecutionTermination::Interrupted {
            finding,
            orphan_behavior,
            occurred_at,
        } => Termination::Interrupted(wire::ExecutionInterrupted {
            finding: Some(encode_finding(finding)),
            orphan_behavior: encode_orphan(orphan_behavior) as i32,
            occurred_at: Some(timestamp(occurred_at)),
        }),
        ExecutionTermination::Cancelled {
            reason,
            occurred_at,
        } => Termination::Cancelled(wire::ExecutionCancelled {
            reason: encode_cancellation_reason(reason) as i32,
            occurred_at: Some(timestamp(occurred_at)),
        }),
    };
    wire::ExecutionTerminalReceipt {
        execution_id: id(receipt.execution_id().as_u128()),
        intent_id: id(receipt.intent_id().as_u128()),
        recorded_at: Some(timestamp(receipt.recorded_at())),
        termination: Some(termination),
    }
}

/// Decodes and causally validates one non-success execution receipt.
///
/// # Errors
///
/// Rejects missing fields, malformed identities, unknown enums, or incoherent time.
pub fn decode_terminal_receipt(
    value: wire::ExecutionTerminalReceipt,
) -> Result<ExecutionTerminalReceipt, EvidenceError> {
    use wire::execution_terminal_receipt::Termination;
    let termination = match required(value.termination, "execution termination")? {
        Termination::Failed(failed) => ExecutionTermination::Failed {
            stage: decode_stage(failed.stage)?,
            reason: decode_failure_reason(failed.reason)?,
            occurred_at: decode_timestamp(required(failed.occurred_at, "occurred_at")?)?,
        },
        Termination::Interrupted(interrupted) => ExecutionTermination::Interrupted {
            finding: decode_finding(required(interrupted.finding, "safety finding")?)?,
            orphan_behavior: decode_orphan(interrupted.orphan_behavior)?,
            occurred_at: decode_timestamp(required(interrupted.occurred_at, "occurred_at")?)?,
        },
        Termination::Cancelled(cancelled) => ExecutionTermination::Cancelled {
            reason: decode_cancellation_reason(cancelled.reason)?,
            occurred_at: decode_timestamp(required(cancelled.occurred_at, "occurred_at")?)?,
        },
    };
    ExecutionTerminalReceipt::new(
        ExecutionId::from_u128(parse_id(&value.execution_id)?),
        IntentId::from_u128(parse_id(&value.intent_id)?),
        termination,
        decode_timestamp(required(value.recorded_at, "recorded_at")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("terminal receipt"))
}

fn encode_cancellation_disposition(
    disposition: CancellationDisposition,
) -> wire::CancellationDisposition {
    use wire::cancellation_disposition::Value;
    let value = match disposition {
        CancellationDisposition::ControlledStop => Value::ControlledStop(wire::Empty {}),
        CancellationDisposition::AdoptedStop { action_id } => {
            Value::AdoptedStopActionId(id(action_id.as_u128()))
        }
        CancellationDisposition::AlreadyStopping => Value::AlreadyStopping(wire::Empty {}),
    };
    wire::CancellationDisposition { value: Some(value) }
}

fn decode_cancellation_disposition(
    disposition: wire::CancellationDisposition,
) -> Result<CancellationDisposition, EvidenceError> {
    use wire::cancellation_disposition::Value;
    match required(disposition.value, "cancellation disposition")? {
        Value::ControlledStop(_) => Ok(CancellationDisposition::ControlledStop),
        Value::AdoptedStopActionId(action_id) => Ok(CancellationDisposition::AdoptedStop {
            action_id: ActionId::from_u128(parse_id(&action_id)?),
        }),
        Value::AlreadyStopping(_) => Ok(CancellationDisposition::AlreadyStopping),
    }
}

/// Malformed, unsupported, or causally incoherent process-boundary evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceError {
    /// A required field or domain invariant was invalid.
    Invalid(&'static str),
    /// The event lies outside the V1 deterministic-worker emission contract.
    UnsupportedEvent(ExecutionEventKind),
}

impl fmt::Display for EvidenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(field) => write!(formatter, "invalid execution evidence: {field}"),
            Self::UnsupportedEvent(kind) => {
                write!(formatter, "unsupported V1 worker event: {kind:?}")
            }
        }
    }
}

impl Error for EvidenceError {}

pub(crate) fn id(value: u128) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

pub(crate) fn parse_id(bytes: &[u8]) -> Result<u128, EvidenceError> {
    let value = u128::from_be_bytes(
        bytes
            .try_into()
            .map_err(|_| EvidenceError::Invalid("identifier width"))?,
    );
    if value == 0 {
        Err(EvidenceError::Invalid("zero identifier"))
    } else {
        Ok(value)
    }
}

pub(crate) fn required<T>(value: Option<T>, field: &'static str) -> Result<T, EvidenceError> {
    value.ok_or(EvidenceError::Invalid(field))
}

pub(crate) fn timestamp(value: Timestamp) -> wire::Timestamp {
    wire::Timestamp {
        kind: match value.domain().kind() {
            ClockKind::Monotonic => wire::ClockKind::Monotonic,
            ClockKind::Realtime => wire::ClockKind::Realtime,
            ClockKind::Simulation => wire::ClockKind::Simulation,
            ClockKind::External => wire::ClockKind::External,
        } as i32,
        clock_id: id(value.domain().id().get()),
        nanos: value.as_nanos(),
    }
}

pub(crate) fn decode_timestamp(value: wire::Timestamp) -> Result<Timestamp, EvidenceError> {
    let wire::Timestamp {
        kind,
        clock_id,
        nanos,
    } = value;
    let kind =
        match wire::ClockKind::try_from(kind).map_err(|_| EvidenceError::Invalid("clock kind"))? {
            wire::ClockKind::Monotonic => ClockKind::Monotonic,
            wire::ClockKind::Realtime => ClockKind::Realtime,
            wire::ClockKind::Simulation => ClockKind::Simulation,
            wire::ClockKind::External => ClockKind::External,
            wire::ClockKind::Unspecified => return Err(EvidenceError::Invalid("clock kind")),
        };
    let clock_id = ClockId::new(parse_id(&clock_id)?).ok_or(EvidenceError::Invalid("clock id"))?;
    Ok(Timestamp::from_nanos(
        ClockDomain::new(kind, clock_id),
        nanos,
    ))
}

fn encode_pose(value: PlanarPose) -> wire::PlanarPose {
    wire::PlanarPose {
        frame_id: id(value.frame().as_u128()),
        x_meters: value.x_meters(),
        y_meters: value.y_meters(),
        heading_radians: value.heading_radians(),
    }
}

fn decode_pose(value: wire::PlanarPose) -> Result<PlanarPose, EvidenceError> {
    let wire::PlanarPose {
        frame_id,
        x_meters,
        y_meters,
        heading_radians,
    } = value;
    PlanarPose::new(
        FrameId::from_u128(parse_id(&frame_id)?),
        x_meters,
        y_meters,
        heading_radians,
    )
    .map_err(|_| EvidenceError::Invalid("planar pose"))
}

fn encode_velocity(value: PlanarVelocity) -> wire::PlanarVelocity {
    wire::PlanarVelocity {
        frame_id: id(value.frame().as_u128()),
        x_meters_per_second: value.x_meters_per_second(),
        y_meters_per_second: value.y_meters_per_second(),
        yaw_radians_per_second: value.yaw_radians_per_second(),
    }
}

fn decode_velocity(value: wire::PlanarVelocity) -> Result<PlanarVelocity, EvidenceError> {
    let wire::PlanarVelocity {
        frame_id,
        x_meters_per_second,
        y_meters_per_second,
        yaw_radians_per_second,
    } = value;
    PlanarVelocity::new(
        FrameId::from_u128(parse_id(&frame_id)?),
        x_meters_per_second,
        y_meters_per_second,
        yaw_radians_per_second,
    )
    .map_err(|_| EvidenceError::Invalid("planar velocity"))
}

fn encode_availability(
    value: CapabilityAvailability,
) -> Result<wire::CapabilityAvailability, EvidenceError> {
    if value.status() != CapabilityStatus::Available {
        return Err(EvidenceError::Invalid("worker capability is unavailable"));
    }
    let evidence = value
        .evidence()
        .ok_or(EvidenceError::Invalid("capability evidence"))?;
    Ok(wire::CapabilityAvailability {
        capability_id: id(value.capability_id().as_u128()),
        evaluated_at: Some(timestamp(value.evaluated_at())),
        status: wire::CapabilityStatus::Available as i32,
        evidence: Some(wire::CapabilityEvidence {
            health: Some(wire::Health {
                status: encode_health(evidence.health().status()) as i32,
                observed_at: Some(timestamp(evidence.health().observed_at())),
            }),
            lifecycle: encode_lifecycle(evidence.lifecycle()) as i32,
            operating_mode: encode_mode(evidence.operating_mode()) as i32,
            configuration_revision: evidence
                .configuration_revision()
                .map(ConfigurationRevision::get),
            valid_until: Some(timestamp(evidence.valid_until())),
        }),
    })
}

fn decode_availability(
    value: wire::CapabilityAvailability,
) -> Result<CapabilityAvailability, EvidenceError> {
    if wire::CapabilityStatus::try_from(value.status).ok()
        != Some(wire::CapabilityStatus::Available)
    {
        return Err(EvidenceError::Invalid("capability status"));
    }
    let capability_id = CapabilityId::from_u128(parse_id(&value.capability_id)?);
    let evaluated_at = decode_timestamp(required(value.evaluated_at, "evaluated_at")?)?;
    let evidence = required(value.evidence, "capability evidence")?;
    let health = required(evidence.health, "health")?;
    let health = Health::new(
        decode_health(health.status)?,
        decode_timestamp(required(health.observed_at, "health observed_at")?)?,
    );
    let lifecycle = decode_lifecycle(evidence.lifecycle)?;
    let mode = decode_mode(evidence.operating_mode)?;
    let evidence = CapabilityEvidence::new(
        health,
        lifecycle,
        mode,
        evidence
            .configuration_revision
            .map(ConfigurationRevision::new),
        decode_timestamp(required(evidence.valid_until, "evidence valid_until")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("capability evidence"))?;
    CapabilityDescriptor::new(
        capability_id,
        DeviceId::from_u128(1),
        lifecycle,
        mode,
        false,
    )
    .evaluate(evidence, evaluated_at)
    .map_err(|_| EvidenceError::Invalid("capability availability"))
}

fn encode_intent(value: MotionIntent) -> wire::MotionIntent {
    use wire::motion_intent::Value;
    wire::MotionIntent {
        value: Some(match value {
            MotionIntent::Stop => Value::Stop(wire::StopIntent {}),
            MotionIntent::MoveTo { target } => Value::MoveTo(encode_pose(target)),
        }),
    }
}

fn decode_intent(value: wire::MotionIntent) -> Result<MotionIntent, EvidenceError> {
    match required(value.value, "motion intent")? {
        wire::motion_intent::Value::Stop(_) => Ok(MotionIntent::Stop),
        wire::motion_intent::Value::MoveTo(target) => Ok(MotionIntent::MoveTo {
            target: decode_pose(target)?,
        }),
    }
}

pub(crate) fn encode_authority(value: AuthorityEvaluation) -> wire::AuthorityEvaluation {
    wire::AuthorityEvaluation {
        authority_id: id(value.authority_id().as_u128()),
        principal_id: id(value.principal_id().as_u128()),
        capability_id: id(value.capability_id().as_u128()),
        device_id: id(value.device_id().as_u128()),
        evaluated_at: Some(timestamp(value.evaluated_at())),
        valid_until: Some(timestamp(value.valid_until())),
    }
}

pub(crate) fn decode_authority(
    value: wire::AuthorityEvaluation,
) -> Result<AuthorityEvaluation, EvidenceError> {
    AuthorityEvaluation::new(
        AuthorityId::from_u128(parse_id(&value.authority_id)?),
        PrincipalId::from_u128(parse_id(&value.principal_id)?),
        CapabilityId::from_u128(parse_id(&value.capability_id)?),
        DeviceId::from_u128(parse_id(&value.device_id)?),
        decode_timestamp(required(value.evaluated_at, "authority evaluated_at")?)?,
        decode_timestamp(required(value.valid_until, "authority valid_until")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("authority evaluation"))
}

fn encode_safety(value: SafetyEvaluation) -> wire::SafetyEvaluation {
    wire::SafetyEvaluation {
        evaluated_at: Some(timestamp(value.evaluated_at())),
        state_source_id: id(value.state_source().as_u128()),
        state_version: value.state_version().get(),
    }
}

fn decode_safety(value: wire::SafetyEvaluation) -> Result<SafetyEvaluation, EvidenceError> {
    Ok(SafetyEvaluation::new(
        decode_timestamp(required(value.evaluated_at, "safety evaluated_at")?)?,
        StateSourceId::from_u128(parse_id(&value.state_source_id)?),
        StateVersion::new(value.state_version),
    ))
}

fn encode_finding(value: SafetyFinding) -> wire::SafetyFinding {
    wire::SafetyFinding {
        rule_id: id(value.rule_id().as_u128()),
        reason: encode_safety_reason(value.reason()) as i32,
        evaluation: Some(encode_safety(value.evaluation())),
    }
}

fn decode_finding(value: wire::SafetyFinding) -> Result<SafetyFinding, EvidenceError> {
    Ok(SafetyFinding::new(
        SafetyRuleId::from_u128(parse_id(&value.rule_id)?),
        decode_safety_reason(value.reason)?,
        decode_safety(required(value.evaluation, "finding evaluation")?)?,
    ))
}

fn encode_subject(value: PermitSubject) -> wire::PermitSubject {
    wire::PermitSubject {
        execution_id: id(value.execution_id().as_u128()),
        intent_id: id(value.intent_id().as_u128()),
        principal_id: id(value.principal_id().as_u128()),
        authority_id: id(value.authority_id().as_u128()),
    }
}

fn decode_subject(value: wire::PermitSubject) -> Result<PermitSubject, EvidenceError> {
    let wire::PermitSubject {
        execution_id,
        intent_id,
        principal_id,
        authority_id,
    } = value;
    Ok(PermitSubject::new(
        ExecutionId::from_u128(parse_id(&execution_id)?),
        IntentId::from_u128(parse_id(&intent_id)?),
        PrincipalId::from_u128(parse_id(&principal_id)?),
        AuthorityId::from_u128(parse_id(&authority_id)?),
    ))
}

fn encode_scope(value: PermitScope) -> wire::PermitScope {
    wire::PermitScope {
        capability_id: id(value.capability_id().as_u128()),
        device_id: id(value.device_id().as_u128()),
        orphan_behavior: encode_orphan(value.orphan_behavior()) as i32,
    }
}

fn decode_scope(value: wire::PermitScope) -> Result<PermitScope, EvidenceError> {
    let wire::PermitScope {
        capability_id,
        device_id,
        orphan_behavior,
    } = value;
    Ok(PermitScope::new(
        CapabilityId::from_u128(parse_id(&capability_id)?),
        DeviceId::from_u128(parse_id(&device_id)?),
        decode_orphan(orphan_behavior)?,
    ))
}

fn encode_validity(value: PermitValidity) -> wire::PermitValidity {
    wire::PermitValidity {
        issued_at: Some(timestamp(value.issued_at())),
        expires_at: Some(timestamp(value.expires_at())),
        use_limit: value.use_limit().get(),
    }
}

fn decode_validity(value: wire::PermitValidity) -> Result<PermitValidity, EvidenceError> {
    PermitValidity::new(
        decode_timestamp(required(value.issued_at, "permit issued_at")?)?,
        decode_timestamp(required(value.expires_at, "permit expires_at")?)?,
        PermitUseLimit::new(value.use_limit)
            .map_err(|_| EvidenceError::Invalid("permit use limit"))?,
    )
    .map_err(|_| EvidenceError::Invalid("permit validity"))
}

pub(crate) fn encode_resource_lease(value: ResourceLease) -> wire::ResourceLease {
    wire::ResourceLease {
        resource_id: id(value.resource_id().as_u128()),
        generation: value.generation().get(),
        execution_id: id(value.execution_id().as_u128()),
        units: value.units().get(),
        priority: u32::from(value.priority()),
        granted_at: Some(timestamp(value.granted_at())),
        valid_until: Some(timestamp(value.valid_until())),
    }
}

pub(crate) fn decode_resource_lease(
    value: wire::ResourceLease,
) -> Result<ResourceLease, EvidenceError> {
    if value.units == 0 || value.priority > u32::from(u8::MAX) {
        return Err(EvidenceError::Invalid("resource lease bounds"));
    }
    let granted_at = decode_timestamp(required(value.granted_at, "resource granted_at")?)?;
    let valid_until = decode_timestamp(required(value.valid_until, "resource valid_until")?)?;
    let request = ResourceRequest::new(
        kinetra_core::ResourceId::from_u128(parse_id(&value.resource_id)?),
        ResourceGeneration::new(value.generation)
            .ok_or(EvidenceError::Invalid("resource generation"))?,
        ExecutionId::from_u128(parse_id(&value.execution_id)?),
        ResourceCapacity::new(value.units).ok_or(EvidenceError::Invalid("resource units"))?,
        u8::try_from(value.priority).map_err(|_| EvidenceError::Invalid("resource priority"))?,
        granted_at,
        valid_until,
    )
    .map_err(|_| EvidenceError::Invalid("resource request"))?;
    Ok(ResourceLease::from_request(request, granted_at))
}

fn encode_permit_state(value: PermitStateEvidence) -> wire::PermitStateEvidence {
    wire::PermitStateEvidence {
        evaluation: Some(encode_safety(value.evaluation())),
        finding: value.finding().map(encode_finding),
    }
}

fn decode_permit_state(
    value: wire::PermitStateEvidence,
) -> Result<PermitStateEvidence, EvidenceError> {
    let evaluation = decode_safety(required(value.evaluation, "permit evaluation")?)?;
    let finding = value.finding.map(decode_finding).transpose()?;
    if finding.is_some_and(|finding| finding.evaluation() != evaluation) {
        return Err(EvidenceError::Invalid("permit finding evaluation"));
    }
    let decision = match finding {
        Some(finding) => IntentSafetyDecision::Clamp {
            intent: (),
            finding,
        },
        None => IntentSafetyDecision::Allow {
            intent: (),
            evaluation,
        },
    };
    PermitStateEvidence::from_intent_decision(&decision)
        .map_err(|_| EvidenceError::Invalid("permit state evidence"))
}

pub(crate) fn encode_permitted(value: &PermittedActionEvidence) -> wire::PermittedActionEvidence {
    wire::PermittedActionEvidence {
        action_id: id(value.action_id().as_u128()),
        command_evaluation: Some(encode_safety(value.command_evaluation())),
        command_finding: value.command_finding().map(encode_finding),
        permit_evidence: Some(encode_permit_state(value.permit_evidence())),
        scope: Some(encode_scope(value.scope())),
        subject: Some(encode_subject(value.subject())),
        used_at: Some(timestamp(value.used_at())),
        validity: Some(encode_validity(value.validity())),
        resource_lease: value.resource_lease().map(encode_resource_lease),
    }
}

pub(crate) fn decode_permitted(
    value: wire::PermittedActionEvidence,
) -> Result<PermittedActionEvidence, EvidenceError> {
    let action_id = ActionId::from_u128(parse_id(&value.action_id)?);
    let command_evaluation =
        decode_safety(required(value.command_evaluation, "command evaluation")?)?;
    let command_finding = value.command_finding.map(decode_finding).transpose()?;
    if command_finding.is_some_and(|finding| finding.evaluation() != command_evaluation) {
        return Err(EvidenceError::Invalid("command finding evaluation"));
    }
    let permit_evidence = decode_permit_state(required(value.permit_evidence, "permit evidence")?)?;
    let scope = decode_scope(required(value.scope, "permit scope")?)?;
    let subject = decode_subject(required(value.subject, "permit subject")?)?;
    let validity = decode_validity(required(value.validity, "permit validity")?)?;
    let used_at = decode_timestamp(required(value.used_at, "permit used_at")?)?;
    let authority = AuthorityEvaluation::new(
        subject.authority_id(),
        subject.principal_id(),
        scope.capability_id(),
        scope.device_id(),
        permit_evidence.evaluation().evaluated_at(),
        validity.expires_at(),
    )
    .map_err(|_| EvidenceError::Invalid("reconstructed authority"))?;
    let grant = AuthorityDecision::Allow {
        evaluation: authority,
    }
    .into_grant()
    .map_err(|_| EvidenceError::Invalid("authority grant"))?;
    let resource_lease = value
        .resource_lease
        .map(decode_resource_lease)
        .transpose()?;
    let mut permit = match resource_lease {
        Some(resource_lease) => ExecutionPermit::issue_with_resource(
            subject.execution_id(),
            subject.intent_id(),
            grant,
            scope.orphan_behavior(),
            validity,
            permit_evidence,
            resource_lease,
        ),
        None => ExecutionPermit::issue(
            subject.execution_id(),
            subject.intent_id(),
            grant,
            scope.orphan_behavior(),
            validity,
            permit_evidence,
        ),
    }
    .map_err(|_| EvidenceError::Invalid("execution permit"))?;
    let decision = match command_finding {
        Some(finding) => CommandSafetyDecision::Clamp {
            action: (),
            finding,
        },
        None => CommandSafetyDecision::Allow {
            action: (),
            evaluation: command_evaluation,
        },
    };
    let approved = decision
        .into_approved(action_id)
        .map_err(|_| EvidenceError::Invalid("command approval"))?;
    permit
        .authorize(approved, used_at)
        .map(|permitted| permitted.evidence())
        .map_err(|_| EvidenceError::Invalid("permitted action"))
}

pub(crate) fn encode_ack(value: DeviceDispatchAck) -> wire::DeviceDispatchAck {
    wire::DeviceDispatchAck {
        device_id: id(value.device_id().as_u128()),
        execution_id: id(value.execution_id().as_u128()),
        intent_id: id(value.intent_id().as_u128()),
        action_id: id(value.action_id().as_u128()),
        dispatched_at: Some(timestamp(value.dispatched_at())),
        acknowledged_at: Some(timestamp(value.acknowledged_at())),
    }
}

pub(crate) fn decode_ack(
    value: wire::DeviceDispatchAck,
) -> Result<DeviceDispatchAck, EvidenceError> {
    DeviceDispatchAck::new(
        DeviceId::from_u128(parse_id(&value.device_id)?),
        ExecutionId::from_u128(parse_id(&value.execution_id)?),
        IntentId::from_u128(parse_id(&value.intent_id)?),
        ActionId::from_u128(parse_id(&value.action_id)?),
        decode_timestamp(required(value.dispatched_at, "ack dispatched_at")?)?,
        decode_timestamp(required(value.acknowledged_at, "ack acknowledged_at")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("device acknowledgement"))
}

pub(crate) fn encode_observation(value: MotionObservation) -> wire::MotionObservation {
    wire::MotionObservation {
        device_id: id(value.device_id().as_u128()),
        observed_at: Some(timestamp(value.observed_at())),
        pose: Some(encode_pose(value.pose())),
        velocity: Some(encode_velocity(value.velocity())),
    }
}

pub(crate) fn decode_observation(
    value: wire::MotionObservation,
) -> Result<MotionObservation, EvidenceError> {
    Ok(MotionObservation::new(
        DeviceId::from_u128(parse_id(&value.device_id)?),
        decode_timestamp(required(value.observed_at, "observation observed_at")?)?,
        decode_pose(required(value.pose, "observation pose")?)?,
        decode_velocity(required(value.velocity, "observation velocity")?)?,
    ))
}

fn revision(value: u64) -> Result<SkillRevision, EvidenceError> {
    SkillRevision::new(value).map_err(|_| EvidenceError::Invalid("skill revision"))
}

fn shortest_angular_distance(from_radians: f64, to_radians: f64) -> f64 {
    let difference = to_radians - from_radians;
    if difference > PI {
        difference - TAU
    } else if difference < -PI {
        difference + TAU
    } else {
        difference
    }
}

fn encode_joint_state(state: kinetra_core::JointState) -> wire::JointObserved {
    let observation = state.observation();
    wire::JointObserved {
        device_id: id(observation.device_id().as_u128()),
        observed_at: Some(timestamp(observation.observed_at())),
        position_radians: observation.position().radians(),
        velocity_radians_per_second: observation.velocity().radians_per_second(),
        current_amperes: observation.current().amperes(),
        state_source: id(state.source().as_u128()),
        state_version: state.version().get(),
        valid_until: Some(timestamp(state.valid_until())),
    }
}
fn decode_joint_state(
    value: wire::JointObserved,
) -> Result<kinetra_core::JointState, EvidenceError> {
    let observation = kinetra_core::JointObservation::new(
        DeviceId::from_u128(parse_id(&value.device_id)?),
        decode_timestamp(required(value.observed_at, "joint observed_at")?)?,
        kinetra_core::JointAngle::new(value.position_radians)
            .map_err(|_| EvidenceError::Invalid("joint position"))?,
        kinetra_core::JointVelocity::new(value.velocity_radians_per_second)
            .map_err(|_| EvidenceError::Invalid("joint velocity"))?,
        kinetra_core::JointCurrent::new(value.current_amperes)
            .map_err(|_| EvidenceError::Invalid("joint current"))?,
    );
    kinetra_core::JointState::new(
        observation,
        StateSourceId::from_u128(parse_id(&value.state_source)?),
        StateVersion::new(value.state_version),
        decode_timestamp(required(value.valid_until, "joint valid_until")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("joint state validity"))
}

fn encode_joint_command(
    command: &kinetra_core::JointCommandEvidence,
) -> wire::JointCommandPrepared {
    use wire::joint_command_prepared::Action;
    wire::JointCommandPrepared {
        evidence: Some(encode_permitted(&command.permit())),
        action: Some(match command.action() {
            kinetra_core::JointAction::Stop => Action::Stop(wire::StopIntent {}),
            kinetra_core::JointAction::Velocity(value) => {
                Action::VelocityRadiansPerSecond(value.radians_per_second())
            }
        }),
        dispatch_before: Some(timestamp(command.dispatch_before())),
    }
}
fn decode_joint_command(
    value: wire::JointCommandPrepared,
) -> Result<kinetra_core::JointCommandEvidence, EvidenceError> {
    use wire::joint_command_prepared::Action;
    let action = match required(value.action, "joint command action")? {
        Action::Stop(_) => kinetra_core::JointAction::Stop,
        Action::VelocityRadiansPerSecond(value) => kinetra_core::JointAction::Velocity(
            kinetra_core::JointVelocity::new(value)
                .map_err(|_| EvidenceError::Invalid("joint velocity"))?,
        ),
    };
    kinetra_core::JointCommandEvidence::new(
        action,
        decode_permitted(required(value.evidence, "joint command permit")?)?,
        decode_timestamp(required(value.dispatch_before, "joint dispatch deadline")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("joint command window"))
}

fn encode_joint_completion(
    completion: kinetra_core::JointDeviceCompletion,
    received_at: Timestamp,
) -> wire::JointCompletionReceived {
    use kinetra_core::{JointDeviceCompletion as Completion, JointDeviceFailure as Failure};
    use wire::joint_completion_received::Completion as Wire;
    let completion = match completion {
        Completion::Acknowledged(ack) => Wire::Acknowledged(encode_ack(ack)),
        Completion::Failed {
            action_id,
            detected_at,
            reason,
        } => Wire::Failed(wire::JointDeviceFailed {
            action_id: id(action_id.as_u128()),
            detected_at: Some(timestamp(detected_at)),
            reason: match reason {
                Failure::Transport => wire::JointDeviceFailure::Transport,
                Failure::Timeout => wire::JointDeviceFailure::Timeout,
                Failure::Clock => wire::JointDeviceFailure::Clock,
                Failure::Expired => wire::JointDeviceFailure::Expired,
                Failure::Rejected => wire::JointDeviceFailure::Rejected,
            } as i32,
        }),
        Completion::Superseded {
            action_id,
            superseded_at,
        } => Wire::Superseded(wire::JointDeviceSuperseded {
            action_id: id(action_id.as_u128()),
            superseded_at: Some(timestamp(superseded_at)),
        }),
    };
    wire::JointCompletionReceived {
        completion: Some(completion),
        received_at: Some(timestamp(received_at)),
    }
}

fn decode_joint_completion(
    value: wire::JointCompletionReceived,
) -> Result<ExecutionEventPayload, EvidenceError> {
    use kinetra_core::{JointDeviceCompletion as Completion, JointDeviceFailure as Failure};
    use wire::joint_completion_received::Completion as Wire;
    let received_at = decode_timestamp(required(value.received_at, "joint completion reception")?)?;
    let completion = match required(value.completion, "joint completion variant")? {
        Wire::Acknowledged(ack) => Completion::Acknowledged(decode_ack(ack)?),
        Wire::Failed(value) => Completion::Failed {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            detected_at: decode_timestamp(required(value.detected_at, "joint failure time")?)?,
            reason: match wire::JointDeviceFailure::try_from(value.reason) {
                Ok(wire::JointDeviceFailure::Transport) => Failure::Transport,
                Ok(wire::JointDeviceFailure::Timeout) => Failure::Timeout,
                Ok(wire::JointDeviceFailure::Clock) => Failure::Clock,
                Ok(wire::JointDeviceFailure::Expired) => Failure::Expired,
                Ok(wire::JointDeviceFailure::Rejected) => Failure::Rejected,
                _ => return Err(EvidenceError::Invalid("joint device failure reason")),
            },
        },
        Wire::Superseded(value) => Completion::Superseded {
            action_id: ActionId::from_u128(parse_id(&value.action_id)?),
            superseded_at: decode_timestamp(required(
                value.superseded_at,
                "joint supersession time",
            )?)?,
        },
    };
    Ok(ExecutionEventPayload::JointCompletionReceived {
        completion,
        received_at,
    })
}

pub(crate) fn validate_world_proposal(
    proposal: &kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>,
) -> Result<(), EvidenceError> {
    let record = proposal.intent().selection().record();
    if record
        .is_stale_at(proposal.proposed_at())
        .map_err(|_| EvidenceError::Invalid("World proposal clock"))?
    {
        return Err(EvidenceError::Invalid("World proposal expired"));
    }
    record
        .valid_until()
        .checked_duration_since(proposal.deadline())
        .map_err(|_| EvidenceError::Invalid("World proposal extends selection validity"))?;
    let evidence = proposal
        .availability()
        .evidence()
        .ok_or(EvidenceError::Invalid("World capability evidence"))?;
    evidence
        .valid_until()
        .checked_duration_since(proposal.deadline())
        .map_err(|_| EvidenceError::Invalid("World proposal extends capability validity"))?;
    Ok(())
}
pub(crate) fn encode_world_record(
    record: kinetra_core::WorldEntityRecord,
) -> wire::WorldEntityRecord {
    use kinetra_core::{WorldEntityClass as Class, WorldEntityGeometry as Geometry};
    wire::WorldEntityRecord {
        entity_id: id(record.entity_id().as_u128()),
        class: match record.class() {
            Class::Human => wire::WorldEntityClass::Human,
            Class::Object => wire::WorldEntityClass::Object,
            Class::Obstacle => wire::WorldEntityClass::Obstacle,
            Class::Landmark => wire::WorldEntityClass::Landmark,
            Class::Unknown => wire::WorldEntityClass::Unknown,
        }
        .into(),
        confidence: Some(record.confidence().get()),
        source_id: id(record.source().as_u128()),
        state_version: record.version().get(),
        observed_at: Some(timestamp(record.observed_at())),
        valid_until: Some(timestamp(record.valid_until())),
        geometry: Some(match record.geometry() {
            Geometry::Point { pose } => {
                wire::world_entity_record::Geometry::Point(encode_pose(pose))
            }
            Geometry::Box {
                pose,
                half_extent_x_meters,
                half_extent_y_meters,
            } => wire::world_entity_record::Geometry::Box(wire::WorldEntityBox {
                pose: Some(encode_pose(pose)),
                half_extent_x_meters: Some(half_extent_x_meters),
                half_extent_y_meters: Some(half_extent_y_meters),
            }),
        }),
    }
}
pub(crate) fn decode_world_record(
    record: wire::WorldEntityRecord,
) -> Result<kinetra_core::WorldEntityRecord, EvidenceError> {
    use kinetra_core::{WorldEntityClass as Class, WorldEntityGeometry as Geometry};
    let class = match wire::WorldEntityClass::try_from(record.class)
        .map_err(|_| EvidenceError::Invalid("World class"))?
    {
        wire::WorldEntityClass::Human => Class::Human,
        wire::WorldEntityClass::Object => Class::Object,
        wire::WorldEntityClass::Obstacle => Class::Obstacle,
        wire::WorldEntityClass::Landmark => Class::Landmark,
        wire::WorldEntityClass::Unknown => Class::Unknown,
        wire::WorldEntityClass::Unspecified => {
            return Err(EvidenceError::Invalid("World class omitted"));
        }
    };
    let geometry = match required(record.geometry, "World geometry")? {
        wire::world_entity_record::Geometry::Point(pose) => Geometry::point(decode_pose(pose)?),
        wire::world_entity_record::Geometry::Box(value) => Geometry::planar_box(
            decode_pose(required(value.pose, "World box pose")?)?,
            required(value.half_extent_x_meters, "World X extent")?,
            required(value.half_extent_y_meters, "World Y extent")?,
        )
        .map_err(|_| EvidenceError::Invalid("World extents"))?,
    };
    kinetra_core::WorldEntityRecord::new(
        kinetra_core::WorldEntityId::from_u128(parse_id(&record.entity_id)?),
        class,
        geometry,
        kinetra_core::WorldEntityConfidence::new(required(record.confidence, "World confidence")?)
            .map_err(|_| EvidenceError::Invalid("World confidence"))?,
        StateVersion::new(record.state_version),
        StateSourceId::from_u128(parse_id(&record.source_id)?),
        decode_timestamp(required(record.observed_at, "World observed_at")?)?,
        decode_timestamp(required(record.valid_until, "World valid_until")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("World validity"))
}
fn encode_world_frame(frame: kinetra_core::WorldFrameMetadata) -> wire::WorldFrameMetadata {
    wire::WorldFrameMetadata {
        commit_event_id: id(frame.commit_id().as_u128()),
        previous_revision: frame.previous_revision().get(),
        revision: frame.revision().get(),
        entity_count: frame.entity_count(),
        published_at: Some(timestamp(frame.published_at())),
    }
}
fn decode_world_frame(
    value: wire::WorldFrameMetadata,
) -> Result<kinetra_core::WorldFrameMetadata, EvidenceError> {
    kinetra_core::WorldFrameMetadata::new(
        EventId::from_u128(parse_id(&value.commit_event_id)?),
        kinetra_core::WorldSceneRevision::new(value.previous_revision),
        kinetra_core::WorldSceneRevision::new(value.revision),
        value.entity_count,
        decode_timestamp(required(value.published_at, "frame published_at")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("World frame metadata"))
}

pub(crate) fn encode_world_selection(
    selection: kinetra_core::WorldEntitySelection,
) -> wire::WorldEntitySelection {
    wire::WorldEntitySelection {
        record: Some(encode_world_record(selection.record())),
        scene_revision: selection.scene_revision().get(),
    }
}
pub(crate) fn decode_world_selection(
    value: wire::WorldEntitySelection,
) -> Result<kinetra_core::WorldEntitySelection, EvidenceError> {
    Ok(kinetra_core::WorldEntitySelection::new(
        decode_world_record(required(value.record, "World selected record")?)?,
        kinetra_core::WorldSceneRevision::new(value.scene_revision),
    ))
}
fn encode_world_decision(
    decision: kinetra_core::WorldMotionCheckDecision,
) -> wire::WorldMotionCheckDecision {
    use kinetra_core::{WorldMotionCheckDecision as Decision, WorldMotionCheckFailure as Failure};
    match decision {
        Decision::Allowed => wire::WorldMotionCheckDecision::Allowed,
        Decision::Denied(reason) => match reason {
            Failure::SceneChanged => wire::WorldMotionCheckDecision::SceneChanged,
            Failure::AbsentEntity => wire::WorldMotionCheckDecision::AbsentEntity,
            Failure::RecordChanged => wire::WorldMotionCheckDecision::RecordChanged,
            Failure::InvalidTime(_) => wire::WorldMotionCheckDecision::InvalidTime,
            Failure::Expired => wire::WorldMotionCheckDecision::Expired,
            Failure::FrameMismatch => wire::WorldMotionCheckDecision::FrameMismatch,
            Failure::InsufficientConfidence => {
                wire::WorldMotionCheckDecision::InsufficientConfidence
            }
        },
    }
}

pub(crate) fn encode_world_proposal(
    proposal: &kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>,
) -> Result<wire::WorldIntentProposed, EvidenceError> {
    validate_world_proposal(proposal)?;
    Ok(wire::WorldIntentProposed {
        invocation_id: id(proposal.invocation_id().as_u128()),
        invoked_at: Some(timestamp(proposal.invoked_at())),
        execution_id: id(proposal.execution_id().as_u128()),
        intent_id: id(proposal.intent_id().as_u128()),
        skill_id: id(proposal.skill_id().as_u128()),
        revision: proposal.revision().get(),
        principal_id: id(proposal.principal_id().as_u128()),
        session_id: id(proposal.session_id().as_u128()),
        availability: Some(encode_availability(proposal.availability())?),
        proposed_at: Some(timestamp(proposal.proposed_at())),
        deadline: Some(timestamp(proposal.deadline())),
        selection: Some(encode_world_selection(proposal.intent().selection())),
    })
}
pub(crate) fn decode_world_proposal(
    value: wire::WorldIntentProposed,
) -> Result<kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>, EvidenceError> {
    let availability = decode_availability(required(value.availability, "availability")?)?;
    let capability_id = availability.capability_id();
    let skill_id = SkillId::from_u128(parse_id(&value.skill_id)?);
    let skill_revision = revision(value.revision)?;
    let descriptor = SkillDescriptor::new(
        skill_id,
        skill_revision,
        &[capability_id],
        SkillRequirementLimit::new(1).map_err(|_| EvidenceError::Invalid("skill limit"))?,
        CancellationSupport::Supported,
    )
    .map_err(|_| EvidenceError::Invalid("skill descriptor"))?;
    let context = SkillContext::new(
        InvocationId::from_u128(parse_id(&value.invocation_id)?),
        ExecutionId::from_u128(parse_id(&value.execution_id)?),
        IntentId::from_u128(parse_id(&value.intent_id)?),
        skill_id,
        skill_revision,
        PrincipalId::from_u128(parse_id(&value.principal_id)?),
        SessionId::from_u128(parse_id(&value.session_id)?),
        capability_id,
        decode_timestamp(required(value.invoked_at, "invoked_at")?)?,
        decode_timestamp(required(value.deadline, "deadline")?)?,
        availability,
    )
    .map_err(|_| EvidenceError::Invalid("skill context"))?;
    let proposal = context
        .propose(
            &descriptor,
            kinetra_core::WorldMotionIntent::new(decode_world_selection(required(
                value.selection,
                "World selection",
            )?)?)
            .map_err(|_| EvidenceError::Invalid("World intent profile"))?,
            decode_timestamp(required(value.proposed_at, "proposed_at")?)?,
        )
        .map_err(|_| EvidenceError::Invalid("intent proposal"))?;
    validate_world_proposal(&proposal)?;
    Ok(proposal)
}
