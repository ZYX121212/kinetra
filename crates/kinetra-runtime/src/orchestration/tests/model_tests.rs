use std::{num::NonZeroU16, time::Duration};

use kinetra_core::{
    InferenceId, ModelArtifactDigest, ModelBackendFailure, ModelBackendFailureCode, ModelBackendId,
    ModelDescriptor, ModelEligibilityEvidence, ModelExecutionTargetId, ModelFallback, ModelHealth,
    ModelInferenceOutcome, ModelInferenceRejectionReason, ModelLatencyContract,
    ModelLifecycleState, ModelLifecycleTransition, ModelLineageField, ModelPolicySelection,
    ModelRevision, ModelRuntimeRequirements, ModelValidationEvidence, MotionModelOutput,
    MotionModelReceipt, StateFieldId, StateFieldLineage, StateViewLineage,
};

use super::*;

#[path = "model_control_tests.rs"]
mod model_control_tests;
#[path = "model_deferred_tests.rs"]
mod model_deferred_tests;
#[path = "model_observed_stage_tests.rs"]
mod model_observed_stage_tests;
#[path = "model_selection_state_tests.rs"]
mod model_selection_state_tests;

const LEARNED_POLICY: PolicyId = PolicyId::from_u128(30);

fn deployment_history(end: u64) -> kinetra_core::ModelDeploymentHistory<2> {
    use kinetra_core::*;
    let resource = ModelResourceRequirement::new(
        ResourceId::from_u128(101),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    );
    let operation = ExecutionId::from_u128(102);
    let start = time(end - 2);
    let end = time(end);
    let lease = ResourceLease::from_request(
        ResourceRequest::new(
            resource.resource_id(),
            resource.generation(),
            operation,
            resource.units(),
            1,
            start,
            end,
        )
        .unwrap(),
        start,
    );
    let mut history = ModelDeploymentHistory::new(model_descriptor().model_id(), resource).unwrap();
    history
        .push(
            ModelDeploymentReceipt::new(
                CorrelationId::new(103).unwrap(),
                operation,
                model_descriptor().model_id(),
                ModelDeploymentAction::InitialLoad {
                    target: model_descriptor().revision(),
                },
                ModelDeploymentSnapshot::default(),
                ModelDeploymentSnapshot::new(Some(model_descriptor().revision()), None).unwrap(),
                start,
                end,
                Some(
                    ModelDeploymentLeaseEvidence::new(resource, operation, start, end, lease)
                        .unwrap(),
                ),
                ModelDeploymentOutcome::Committed,
            )
            .unwrap(),
        )
        .unwrap();
    history
}

fn model_descriptor() -> ModelDescriptor {
    ModelDescriptor::new(
        kinetra_core::ModelId::from_u128(31),
        ModelRevision::new(1).expect("test revision is non-zero"),
        ModelArtifactDigest::from_bytes([4; 32]),
        ModelBackendId::from_u128(32),
        LEARNED_POLICY,
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_nanos(4)).expect("test latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("test thread count is non-zero"),
            1024,
            ModelExecutionTargetId::from_u128(33),
        )
        .expect("test memory is non-zero"),
        ModelFallback::new(POLICY),
    )
    .expect("test descriptor is coherent")
}

fn admitted_model_execution() -> MotionExecutionOrchestrator {
    let mut execution = orchestrator(EventId::from_u128(1));
    execution
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(3),
        )
        .expect("test execution admits");
    execution
}

fn request_input(execution: &mut MotionExecutionOrchestrator) -> kinetra_core::MotionModelInput {
    let snapshot = snapshot(100);
    let lineage = StateViewLineage::new(
        time(35),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            snapshot.source(),
            snapshot.version(),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );
    execution
        .request_model_inference_with_lineage(
            InferenceId::from_u128(34),
            model_descriptor(),
            &snapshot,
            time(35),
            time(39),
            lineage,
        )
        .expect("fresh inference request binds")
}

fn eligibility() -> ModelEligibilityEvidence {
    ModelEligibilityEvidence::new(
        model_descriptor(),
        ModelLifecycleTransition::new(
            1,
            ModelLifecycleState::Validating,
            ModelLifecycleState::Ready,
            time(34),
        )
        .expect("ready transition is legal"),
        ModelValidationEvidence::new(model_descriptor().artifact_digest(), 64, 16, 1, true),
        ModelHealth::new(
            1,
            kinetra_core::HealthStatus::Healthy,
            StateSourceId::from_u128(35),
            StateVersion::new(1),
            time(34),
            time(100),
        )
        .expect("model health is coherent"),
    )
    .expect("model eligibility is coherent")
}

fn eligible_receipt(
    input: &kinetra_core::MotionModelInput,
    outcome: ModelInferenceOutcome,
) -> MotionModelReceipt {
    MotionModelReceipt::new_eligible(*input, outcome, eligibility())
        .expect("eligibility authorizes fixture input")
}

#[test]
fn test_model_and_rule_fallback_both_use_adapter_clock_and_recheck_expiry() {
    for (learned, lineage) in [(true, false), (false, false), (false, true)] {
        for at in [56, 900] {
            let mut execution = admitted_model_execution();
            let input = if lineage {
                // A request-time view must be re-read for the rule decision.
                request_input(&mut execution)
            } else {
                execution
                    .request_model_inference(
                        InferenceId::from_u128(34),
                        model_descriptor(),
                        &snapshot(100),
                        time(35),
                        time(39),
                    )
                    .expect("model request without an explicit view")
            };
            let receipt = if learned {
                eligible_receipt(
                    &input,
                    ModelInferenceOutcome::Completed(
                        MotionModelOutput::new(input, MotionAction::Stop, time(38))
                            .expect("completed output"),
                    ),
                )
            } else {
                MotionModelReceipt::new(
                    input,
                    ModelInferenceOutcome::Cancelled {
                        cancelled_at: time(38),
                    },
                )
            };
            let mut device = TestDevice::healthy(stationary_observation(MAP));
            device.dispatch_clock = Some(Ok(time(at)));
            let outcome = execution
                .dispatch_model(
                    model_descriptor(),
                    &receipt,
                    ACTION,
                    FALLBACK_ACTION,
                    &snapshot(100),
                    policy_deadline(),
                    cycle(),
                    &mut device,
                )
                .expect("typed dispatch outcome");
            if at == 56 {
                assert!(matches!(outcome, MotionStepOutcome::Advanced(ack)
                    if ack.dispatched_at() == time(56)));
                assert_eq!(device.dispatch_count, 1);
                assert_eq!(
                    matches!(device.last_action, Some(MotionAction::Stop)),
                    learned
                );
            } else {
                assert!(
                    matches!(outcome, MotionStepOutcome::Terminated(receipt)
                    if receipt.termination() == ExecutionTermination::Failed {
                        stage: ExecutionStage::Permit,
                        reason: ExecutionFailureReason::PermitInvalid,
                        occurred_at: time(900),
                    }),
                    "unexpected expiry outcome (learned={learned}): {outcome:?}"
                );
                assert_eq!(device.dispatch_count, 0);
            }
            assert_eq!(device.clock_samples.get(), 1);
            assert!(execution.events().any(|event| event.kind()
                == if learned {
                    ExecutionEventKind::ModelPolicySelected
                } else {
                    ExecutionEventKind::ModelFallbackSelected
                }));
            CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
                .expect("model clock evidence replays");
        }
    }
}

#[test]
fn test_on_time_model_action_still_passes_command_safety_before_hal() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let candidate = MotionAction::ApplyVelocity {
        velocity: PlanarVelocity::new(BODY, 5.0, 0.0, 0.0).expect("test candidate is finite"),
    };
    let output =
        MotionModelOutput::new(input, candidate, time(38)).expect("completion follows request");
    let receipt = eligible_receipt(&input, ModelInferenceOutcome::Completed(output));
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    let outcome = execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("completed receipt enters trusted dispatch");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert!(matches!(
        device.last_action,
        Some(MotionAction::ApplyVelocity { velocity })
            if (velocity.x_meters_per_second() - 1.0).abs() < f64::EPSILON
    ));
    let kinds: Vec<_> = execution.events().map(|event| event.kind()).collect();
    assert!(kinds.contains(&ExecutionEventKind::ModelPolicySelected));
    assert!(kinds.contains(&ExecutionEventKind::CommandClamped));
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("model-selected physical prefix replays causally");
    let events: Vec<_> = execution.events().copied().collect();
    let episode = events[0].episode_id();
    let history = deployment_history(34);
    let linked = CausalReplay::replay_with_deployment_history(
        EXECUTION, &events, None, episode, &history, 1,
    )
    .expect("active deployed revision joins physical command-safety evidence");
    assert_eq!(linked.selections_validated(), 1);
    assert_eq!(
        linked.execution(),
        CausalReplay::replay(EXECUTION, &events, None).unwrap()
    );
    assert_eq!(
        CausalReplay::replay_with_deployment_history(
            EXECUTION,
            &events,
            None,
            EpisodeId::from_u128(999),
            &history,
            1,
        ),
        Err(crate::DeploymentReplayError::Episode)
    );
    assert_eq!(
        CausalReplay::replay_with_deployment_history(
            EXECUTION, &events, None, episode, &history, 2,
        ),
        Err(crate::DeploymentReplayError::IncompleteHistory)
    );
    assert!(matches!(
        CausalReplay::replay_with_deployment_history(
            EXECUTION,
            &events,
            None,
            episode,
            &deployment_history(37),
            1,
        ),
        Err(crate::DeploymentReplayError::ModelUse {
            reason: kinetra_core::ModelDeploymentUseError::LifecycleOverlap,
            ..
        })
    ));
    assert!(matches!(
        CausalReplay::replay_with_deployment_history(
            EXECUTION,
            &events,
            None,
            episode,
            &deployment_history(50),
            1,
        ),
        Err(crate::DeploymentReplayError::ModelUse {
            reason: kinetra_core::ModelDeploymentUseError::RevisionNotActive,
            ..
        })
    ));
}

#[test]
fn test_backend_failure_selects_exact_declared_rule_fallback_once() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let receipt = MotionModelReceipt::new(
        input,
        ModelInferenceOutcome::BackendFailed {
            failure: ModelBackendFailure::new(ModelBackendFailureCode::Inference),
            failed_at: time(38),
        },
    );
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("backend failure uses rule fallback");

    let fallback = execution
        .events()
        .find_map(|event| match event.payload() {
            ExecutionEventPayload::ModelFallbackSelected { selection } => Some(selection),
            _ => None,
        })
        .expect("fallback selection is recorded");
    assert_eq!(fallback.fallback_policy_id(), POLICY);
    assert_eq!(
        fallback.reason(),
        ModelInferenceRejectionReason::BackendFailed(ModelBackendFailureCode::Inference)
    );
    assert_eq!(device.dispatch_count, 1);
    assert!(matches!(
        device.last_action,
        Some(MotionAction::ApplyVelocity { .. })
    ));
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::FallbackStarted)
    );
    let events: Vec<_> = execution.events().copied().collect();
    let linked = CausalReplay::replay_with_deployment_history(
        EXECUTION,
        &events,
        None,
        events[0].episode_id(),
        &deployment_history(34),
        1,
    )
    .expect("fallback remains ordinary physical evidence");
    assert_eq!(linked.selections_validated(), 0);
}

#[test]
fn test_receipt_substitution_is_rejected_and_cannot_select_model_action() {
    let mut execution = admitted_model_execution();
    let _expected = request_input(&mut execution);
    let substituted = kinetra_core::MotionModelInput::new(
        InferenceId::from_u128(99),
        model_descriptor(),
        EXECUTION,
        INTENT,
        MotionIntent::MoveTo {
            target: pose(MAP, 1.0),
        },
        &snapshot(100),
        time(35),
        time(39),
    )
    .expect("substituted fixture is internally coherent");
    let output = MotionModelOutput::new(substituted, MotionAction::Stop, time(38))
        .expect("substituted output is internally coherent");
    let receipt = eligible_receipt(&substituted, ModelInferenceOutcome::Completed(output));
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("substitution selects rule fallback");

    let reason = execution
        .events()
        .find_map(|event| match event.payload() {
            ExecutionEventPayload::ModelInferenceRejected { reason, .. } => Some(reason),
            _ => None,
        })
        .expect("rejection is recorded");
    assert_eq!(
        reason,
        ModelInferenceRejectionReason::LineageMismatch(ModelLineageField::StateView)
    );
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
}

#[test]
fn test_completion_at_model_deadline_selects_rule_fallback() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let output = MotionModelOutput::new(input, MotionAction::Stop, input.deadline())
        .expect("deadline completion is timestamp-coherent but late");
    let receipt = eligible_receipt(&input, ModelInferenceOutcome::Completed(output));
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("late output selects rule fallback");

    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::ModelInferenceRejected {
            reason: ModelInferenceRejectionReason::DeadlineMissed,
            ..
        }
    )));
}

#[test]
fn test_completed_output_without_ready_evidence_cannot_be_selected() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let output = MotionModelOutput::new(input, MotionAction::Stop, time(38))
        .expect("completion follows request");
    let receipt = MotionModelReceipt::new(input, ModelInferenceOutcome::Completed(output));
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("missing eligibility selects declared fallback");

    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::ModelInferenceRejected {
            reason: ModelInferenceRejectionReason::ModelUnavailable,
            ..
        }
    )));
}

#[test]
fn test_replay_rejects_model_selection_action_substitution() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let output = MotionModelOutput::new(input, MotionAction::Stop, time(38))
        .expect("completion follows request");
    let receipt = eligible_receipt(&input, ModelInferenceOutcome::Completed(output));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("model output dispatches");

    let mut events = execution.events().copied().collect::<Vec<_>>();
    let selection_event = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
        .expect("selection evidence exists");
    let ExecutionEventPayload::ModelPolicySelected { selection } = selection_event.payload() else {
        panic!("event kind and payload must agree");
    };
    let substituted = ModelPolicySelection::new(
        ActionId::from_u128(999),
        selection.inference_id(),
        selection.policy_id(),
        selection.state_source(),
        selection.state_version(),
        selection.selected_at(),
    );
    *selection_event = ExecutionEvent::new(
        selection_event.event_id(),
        selection_event.episode_id(),
        selection_event.execution_id(),
        selection_event.sequence(),
        selection_event.recorded_at(),
        ExecutionEventPayload::ModelPolicySelected {
            selection: substituted,
        },
    )
    .expect("substituted selection remains locally coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::ModelEvidence(
            crate::ModelReplayViolation::PolicyJoinMismatch,
        ))
    );
    assert!(matches!(
        CausalReplay::replay_with_deployment_history(
            EXECUTION,
            &events,
            None,
            events[0].episode_id(),
            &deployment_history(34),
            1,
        ),
        Err(crate::DeploymentReplayError::Physical(_))
    ));
}

#[test]
fn test_failed_rule_fallback_enters_controlled_stop_path() {
    let mut execution = admitted_model_execution();
    let mismatched_state = StateSnapshot::new(
        pose(BODY, 0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        time(100),
    )
    .expect("test state is coherent");
    let input = execution
        .request_model_inference(
            InferenceId::from_u128(34),
            model_descriptor(),
            &mismatched_state,
            time(35),
            time(39),
        )
        .expect("model request accepts typed state lineage");
    let receipt = MotionModelReceipt::new(
        input,
        ModelInferenceOutcome::BackendFailed {
            failure: ModelBackendFailure::new(ModelBackendFailureCode::Inference),
            failed_at: time(38),
        },
    );
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    let outcome = execution
        .dispatch_model(
            model_descriptor(),
            &receipt,
            ACTION,
            FALLBACK_ACTION,
            &mismatched_state,
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("rule-policy failure dispatches controlled stop");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::FallbackStarted {
            trigger: FallbackTrigger::PolicyFailure,
            ..
        }
    )));
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("policy-failure fallback prefix replays causally");
}
