use super::*;
use crate::{BoundedEventRecorder, EventBufferCapacity};
use kinetra_core::{
    AuthorityEvaluation, AuthorityId, AuthorityReason, CancellationReason, CancellationSupport,
    CapabilityDescriptor, CapabilityEvidence, ClockDomain, ConfigurationRevision, EpisodeId,
    EventId, ExecutionFailureReason, ExecutionTerminalReceipt, Health, HealthStatus, InferenceId,
    IntentId, LifecycleState, ModelId, ModelRevision, ModelStateInput, ModelStateTransportInput,
    ModelStateTransportReceipt, MotionIntent, OperatingMode, PolicyId, SessionId, SkillContext,
    SkillDescriptor, SkillRequirementLimit, SkillRevision, StateFieldId, StateFieldLineage,
    StateSourceId, StateVersion, StateViewBinding, StateViewLineage, Timestamp,
};

const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
const DEVICE: DeviceId = DeviceId::from_u128(2);
const EPISODE: EpisodeId = EpisodeId::from_u128(3);
const EXECUTION: ExecutionId = ExecutionId::from_u128(4);
const INTENT: IntentId = IntentId::from_u128(5);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(6);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn requested(at: u64) -> ExecutionEventPayload {
    ExecutionEventPayload::Requested {
        intent_id: INTENT,
        principal_id: PRINCIPAL,
        capability_id: CAPABILITY,
        device_id: DEVICE,
        requested_at: time(at),
    }
}

fn authority(capability_id: CapabilityId, at: u64) -> AuthorityEvaluation {
    AuthorityEvaluation::new(
        AuthorityId::from_u128(7),
        PRINCIPAL,
        capability_id,
        DEVICE,
        time(at),
        time(100),
    )
    .expect("test authority validity is coherent")
}

fn event(
    sequence: u64,
    event_id: u128,
    recorded_at: u64,
    payload: &ExecutionEventPayload,
) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(event_id),
        EPISODE,
        EXECUTION,
        EventSequence::new(sequence),
        time(recorded_at),
        *payload,
    )
    .expect("test event evidence is coherent")
}

fn recorder(capacity: usize) -> BoundedEventRecorder {
    let capacity = EventBufferCapacity::new(capacity).expect("test capacity is non-zero");
    BoundedEventRecorder::new(EPISODE, capacity)
}

fn model_state_input() -> ModelStateTransportInput {
    let binding = StateViewBinding::new(StateViewLineage::new(
        time(10),
        [StateFieldLineage::new(
            StateFieldId::from_u128(20),
            StateSourceId::from_u128(21),
            StateVersion::new(1),
            time(0),
            time(50),
        )],
    ))
    .expect("model state binding is coherent");
    let input = ModelStateInput::new(
        ModelId::from_u128(22),
        ModelRevision::new(1).expect("model revision is non-zero"),
        InferenceId::from_u128(23),
        EXECUTION,
        time(10),
        time(40),
        binding,
    )
    .expect("model state input is coherent");
    ModelStateTransportInput::from_input(input).expect("transport lineage is bounded")
}

#[test]
fn replay_accepts_and_deduplicates_heterogeneous_model_state_evidence() {
    let input = model_state_input();
    let receipt = ModelStateTransportReceipt::completed(input, time(20))
        .expect("model result is before deadline");
    let events = [
        event(
            0,
            40,
            10,
            &ExecutionEventPayload::ModelStateInferenceRequested { input },
        ),
        event(
            1,
            41,
            20,
            &ExecutionEventPayload::ModelStateInferenceCompleted { receipt },
        ),
    ];
    let summary = CausalReplay::replay(EXECUTION, events.iter(), None)
        .expect("heterogeneous model evidence is replayable");
    assert_eq!(summary.events_replayed(), 2);

    let duplicate = [
        events[0],
        event(
            1,
            42,
            11,
            &ExecutionEventPayload::ModelStateInferenceRequested { input },
        ),
    ];
    assert_eq!(
        CausalReplay::replay(EXECUTION, duplicate.iter(), None),
        Err(ReplayError::ModelEvidence(
            ModelReplayViolation::DuplicateStateRequest,
        ))
    );

    let original = model_state_input();
    let substituted = ModelStateTransportInput::new(
        original.model_id(),
        original.model_revision(),
        InferenceId::from_u128(99),
        original.execution_id(),
        original.requested_at(),
        original.deadline(),
        original.state(),
    )
    .expect("substituted request remains structurally valid");
    let substituted_receipt = ModelStateTransportReceipt::completed(substituted, time(20))
        .expect("substituted result is structurally valid");
    let substituted_events = [
        events[0],
        event(
            1,
            43,
            20,
            &ExecutionEventPayload::ModelStateInferenceCompleted {
                receipt: substituted_receipt,
            },
        ),
    ];
    assert_eq!(
        CausalReplay::replay(EXECUTION, substituted_events.iter(), None),
        Err(ReplayError::ModelEvidence(
            ModelReplayViolation::StateReceiptInputMismatch,
        ))
    );
}

#[test]
fn test_replay_validates_partial_prefix_but_reports_worker_loss() {
    let events = [event(0, 1, 0, &requested(0))];

    assert_eq!(
        CausalReplay::replay_interrupted_by_worker_loss(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceInterruptedByWorkerLoss)
    );
}

#[test]
fn test_worker_loss_does_not_hide_corrupt_partial_prefix() {
    let events = [event(1, 1, 0, &requested(0))];

    assert_eq!(
        CausalReplay::replay_interrupted_by_worker_loss(EXECUTION, events.iter(), None),
        Err(ReplayError::SequenceGap {
            expected: EventSequence::FIRST,
            actual: EventSequence::new(1),
        })
    );
}

#[test]
fn test_worker_loss_does_not_hide_missing_target_execution() {
    let events = [event(0, 1, 0, &requested(0))];
    let missing = ExecutionId::from_u128(99);

    assert_eq!(
        CausalReplay::replay_interrupted_by_worker_loss(missing, events.iter(), None),
        Err(ReplayError::ExecutionNotFound(missing))
    );
}

fn terminal_receipt(
    termination: ExecutionTermination,
    recorded_at: u64,
) -> ExecutionTerminalReceipt {
    ExecutionTerminalReceipt::new(EXECUTION, INTENT, termination, time(recorded_at))
        .expect("test receipt follows termination")
}

#[test]
fn test_replay_rejects_cancelled_receipt_without_cancellation_evidence() {
    let mut recorder = recorder(4);
    recorder
        .record(EventId::from_u128(1), EXECUTION, time(0), requested(0))
        .expect("request records");
    let termination = ExecutionTermination::Cancelled {
        reason: CancellationReason::CallerRequested,
        occurred_at: time(1),
    };
    let receipt = terminal_receipt(termination, 1);
    recorder
        .record(
            EventId::from_u128(2),
            EXECUTION,
            time(1),
            ExecutionEventPayload::Terminal { receipt },
        )
        .expect("terminal receipt records");

    assert_eq!(
        CausalReplay::replay(EXECUTION, recorder.events(), recorder.loss()),
        Err(ReplayError::TerminalMismatch)
    );
}

#[test]
fn test_replay_rejects_illegal_stage_transition() {
    let events = [
        event(0, 1, 0, &requested(0)),
        event(
            1,
            2,
            1,
            &ExecutionEventPayload::PolicyProduced {
                action_id: ActionId::from_u128(8),
                policy_id: PolicyId::from_u128(9),
                produced_at: time(1),
                state_source: StateSourceId::from_u128(10),
                state_version: StateVersion::new(1),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::InvalidTransition {
            phase: ReplayPhase::Requested,
            event: ExecutionEventKind::PolicyProduced,
        })
    );
}

#[test]
fn test_replay_rejects_loss_before_inspecting_retained_events() {
    let mut recorder = recorder(1);
    recorder
        .record(EventId::from_u128(1), EXECUTION, time(0), requested(0))
        .expect("first request records");
    recorder
        .record(EventId::from_u128(2), EXECUTION, time(1), requested(1))
        .expect("second event overwrites first");
    let loss = recorder.loss().expect("overwrite exposes loss");

    assert_eq!(
        CausalReplay::replay(EXECUTION, recorder.events(), Some(loss)),
        Err(ReplayError::IncompleteHistory(loss))
    );
}

#[test]
fn test_replay_rejects_sequence_gap_and_duplicate_event_id() {
    let gap = [
        event(0, 1, 0, &requested(0)),
        event(
            2,
            2,
            1,
            &ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(CAPABILITY, 1),
            },
        ),
    ];
    assert_eq!(
        CausalReplay::replay(EXECUTION, gap.iter(), None),
        Err(ReplayError::SequenceGap {
            expected: EventSequence::new(1),
            actual: EventSequence::new(2),
        })
    );

    let duplicate = [
        event(0, 1, 0, &requested(0)),
        event(
            1,
            1,
            1,
            &ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(CAPABILITY, 1),
            },
        ),
    ];
    assert_eq!(
        CausalReplay::replay(EXECUTION, duplicate.iter(), None),
        Err(ReplayError::DuplicateEventId(EventId::from_u128(1)))
    );
}

#[test]
fn test_replay_rejects_authority_scope_that_differs_from_request() {
    let other_capability = CapabilityId::from_u128(99);
    let events = [
        event(0, 1, 0, &requested(0)),
        event(
            1,
            2,
            1,
            &ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(other_capability, 1),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: ReplayEvidenceField::Capability,
            expected: CAPABILITY.as_u128(),
            actual: other_capability.as_u128(),
        })
    );
}

#[test]
fn test_replay_requires_terminal_receipt_to_match_rejection_stage() {
    let rejection = ExecutionEventPayload::AuthorityRejected {
        evaluation: authority(CAPABILITY, 1),
        reason: AuthorityReason::CapabilityNotAllowed,
    };
    let wrong_termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Policy,
        reason: ExecutionFailureReason::PolicyFailed,
        occurred_at: time(2),
    };
    let events = [
        event(0, 1, 0, &requested(0)),
        event(1, 2, 1, &rejection),
        event(
            2,
            3,
            2,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(wrong_termination, 2),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::TerminalMismatch)
    );
}

#[test]
fn test_replay_requires_terminal_failure_reason_to_match_rejection() {
    let rejection = ExecutionEventPayload::AuthorityRejected {
        evaluation: authority(CAPABILITY, 1),
        reason: AuthorityReason::CapabilityNotAllowed,
    };
    let wrong_termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Authority,
        reason: ExecutionFailureReason::CommandRejected,
        occurred_at: time(2),
    };
    let events = [
        event(0, 1, 0, &requested(0)),
        event(1, 2, 1, &rejection),
        event(
            2,
            3,
            2,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(wrong_termination, 2),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::TerminalMismatch)
    );
}

#[test]
fn test_replay_requires_terminal_occurrence_to_match_rejection() {
    let rejection = ExecutionEventPayload::AuthorityRejected {
        evaluation: authority(CAPABILITY, 1),
        reason: AuthorityReason::CapabilityNotAllowed,
    };
    let shifted_termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Authority,
        reason: ExecutionFailureReason::AuthorityDenied,
        occurred_at: time(2),
    };
    let events = [
        event(0, 1, 0, &requested(0)),
        event(1, 2, 1, &rejection),
        event(
            2,
            3,
            2,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(shifted_termination, 2),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::TerminalOccurrenceMismatch {
            expected: time(1),
            actual: time(2),
        })
    );
}

#[test]
fn test_replay_rejects_failure_at_illegal_execution_stage() {
    let wrong_termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Policy,
        reason: ExecutionFailureReason::PolicyFailed,
        occurred_at: time(1),
    };
    let events = [
        event(0, 1, 0, &requested(0)),
        event(
            1,
            2,
            1,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(wrong_termination, 1),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::TerminalMismatch)
    );
}

const INVOCATION: InvocationId = InvocationId::from_u128(20);
const SKILL: SkillId = SkillId::from_u128(21);
const SESSION: SessionId = SessionId::from_u128(22);

fn semantic_availability(
    capability_id: CapabilityId,
    status: HealthStatus,
) -> CapabilityAvailability {
    let descriptor = CapabilityDescriptor::new(
        capability_id,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let evidence = CapabilityEvidence::new(
        Health::new(status, time(1)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(9),
    )
    .expect("test capability evidence is coherent");
    descriptor
        .evaluate(evidence, time(2))
        .expect("test evaluation time is coherent")
}

fn semantic_proposal(
    invocation_id: InvocationId,
    skill_id: SkillId,
    intent_id: IntentId,
    capability_id: CapabilityId,
) -> IntentProposal<MotionIntent> {
    semantic_proposal_with_intent(
        invocation_id,
        skill_id,
        intent_id,
        capability_id,
        MotionIntent::Stop,
    )
}

fn semantic_proposal_with_intent<I>(
    invocation_id: InvocationId,
    skill_id: SkillId,
    intent_id: IntentId,
    capability_id: CapabilityId,
    intent: I,
) -> IntentProposal<I> {
    let availability = semantic_availability(capability_id, HealthStatus::Healthy);
    let revision = SkillRevision::new(1).expect("test revision is non-zero");
    let descriptor = SkillDescriptor::new(
        skill_id,
        revision,
        &[capability_id],
        SkillRequirementLimit::new(1).expect("test requirement limit is non-zero"),
        CancellationSupport::Unsupported,
    )
    .expect("test skill descriptor is valid");
    let context = SkillContext::new(
        invocation_id,
        EXECUTION,
        intent_id,
        skill_id,
        revision,
        PRINCIPAL,
        SESSION,
        capability_id,
        time(1),
        time(10),
        availability,
    )
    .expect("test skill context is coherent");
    context
        .propose(&descriptor, intent, time(2))
        .expect("test proposal is valid")
}

fn skill_invoked() -> ExecutionEventPayload {
    ExecutionEventPayload::SkillInvoked {
        invocation_id: INVOCATION,
        intent_id: INTENT,
        skill_id: SKILL,
        revision: SkillRevision::new(1).expect("test revision is non-zero"),
        principal_id: PRINCIPAL,
        session_id: SESSION,
        capability_id: CAPABILITY,
        invoked_at: time(1),
        deadline: time(10),
    }
}

#[test]
fn test_replay_accepts_semantic_prefix_before_existing_request() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let proposal = semantic_proposal(INVOCATION, SKILL, INTENT, CAPABILITY);
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(2, 3, 2, &ExecutionEventPayload::IntentProposed { proposal }),
        event(3, 4, 3, &requested(3)),
    ];

    let summary = CausalReplay::replay(EXECUTION, events.iter(), None)
        .expect("semantic prefix is causally coherent");
    assert_eq!(summary.phase(), ReplayPhase::Requested);
    assert_eq!(summary.events_replayed(), 4);
}

#[test]
fn test_replay_rejects_skill_substitution_in_proposal() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let proposal = semantic_proposal(INVOCATION, SkillId::from_u128(99), INTENT, CAPABILITY);
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(2, 3, 2, &ExecutionEventPayload::IntentProposed { proposal }),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: ReplayEvidenceField::Skill,
            expected: SKILL.as_u128(),
            actual: 99,
        })
    );
}

#[test]
fn test_replay_rejects_invocation_substitution_in_proposal() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let proposal = semantic_proposal(InvocationId::from_u128(99), SKILL, INTENT, CAPABILITY);
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(2, 3, 2, &ExecutionEventPayload::IntentProposed { proposal }),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: ReplayEvidenceField::Invocation,
            expected: INVOCATION.as_u128(),
            actual: 99,
        })
    );
}

#[test]
fn test_replay_rejects_capability_substitution_in_proposal() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let other_capability = CapabilityId::from_u128(99);
    let proposal = semantic_proposal(INVOCATION, SKILL, INTENT, other_capability);
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(2, 3, 2, &ExecutionEventPayload::IntentProposed { proposal }),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: ReplayEvidenceField::Capability,
            expected: CAPABILITY.as_u128(),
            actual: 99,
        })
    );
}

#[test]
fn test_replay_rejects_reserved_intent_substitution_in_proposal() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let other_intent = IntentId::from_u128(99);
    let proposal = semantic_proposal(INVOCATION, SKILL, other_intent, CAPABILITY);
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(2, 3, 2, &ExecutionEventPayload::IntentProposed { proposal }),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: ReplayEvidenceField::Intent,
            expected: INTENT.as_u128(),
            actual: 99,
        })
    );
}

#[test]
fn test_replay_accepts_capability_unavailable_terminal_without_request() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Unhealthy);
    let termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Capability,
        reason: ExecutionFailureReason::CapabilityUnavailable,
        occurred_at: time(2),
    };
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(
            2,
            3,
            2,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(termination, 2),
            },
        ),
    ];

    let summary = CausalReplay::replay(EXECUTION, events.iter(), None)
        .expect("unavailable capability has a distinct coherent terminal path");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
    assert_eq!(summary.termination(), Some(termination));
}

#[test]
fn test_replay_rejects_capability_terminal_disguised_as_authority_failure() {
    let availability = semantic_availability(CAPABILITY, HealthStatus::Unhealthy);
    let wrong_termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Authority,
        reason: ExecutionFailureReason::AuthorityDenied,
        occurred_at: time(2),
    };
    let events = [
        event(0, 1, 1, &skill_invoked()),
        event(
            1,
            2,
            2,
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        event(
            2,
            3,
            2,
            &ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(wrong_termination, 2),
            },
        ),
    ];

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::TerminalMismatch)
    );
}

#[test]
fn fallback_observation_failure_requires_acknowledged_fallback() {
    let termination = ExecutionTermination::Failed {
        stage: ExecutionStage::Observation,
        reason: ExecutionFailureReason::ObservationInvalid,
        occurred_at: time(8),
    };
    for phase in [
        ReplayPhase::Dispatched,
        ReplayPhase::Acknowledged,
        ReplayPhase::Observed,
    ] {
        for fallback_active in [false, true] {
            let mut replay = ReplayMachine::new(EXECUTION);
            replay.phase = phase;
            replay.fallback_active = fallback_active;
            assert_eq!(
                replay.pending_terminal_match(
                    PendingTermination::Cancellation(CancellationReason::CallerRequested),
                    termination,
                ),
                if fallback_active && phase == ReplayPhase::Acknowledged {
                    PendingTerminalMatch::LaterFallbackFailure
                } else {
                    PendingTerminalMatch::Mismatch
                },
            );
        }
    }
}

#[test]
fn joint_observation_uses_bounded_recorder_and_replay_checks_actual_device_and_ack_time() {
    use kinetra_core::{JointAngle, JointCurrent, JointObservation, JointState, JointVelocity};
    for (device, observed_at, accepted) in [
        (DEVICE, 10, true),
        (DEVICE, 9, false),
        (DeviceId::from_u128(99), 10, false),
    ] {
        let state = JointState::new(
            JointObservation::new(
                device,
                time(observed_at),
                JointAngle::ZERO,
                JointVelocity::ZERO,
                JointCurrent::ZERO,
            ),
            StateSourceId::from_u128(30),
            StateVersion::new(2),
            time(30),
        )
        .expect("state");
        let payload = ExecutionEventPayload::JointObserved { state };
        let mut buffer = recorder(2);
        buffer
            .record(EventId::from_u128(31), EXECUTION, time(20), payload)
            .expect("bounded recording");
        let mut machine = ReplayMachine::new(EXECUTION);
        machine
            .apply(&event(0, 1, 0, &requested(0)))
            .expect("request scope");
        // Isolate the same observation phase used by full causal replay.
        machine.phase = ReplayPhase::Acknowledged;
        machine.acknowledged_at = Some(time(10));
        let recorded = buffer.events().next().expect("retained joint event");
        assert_eq!(recorded.payload(), payload);
        let result = machine.apply(recorded);
        assert_eq!(result.is_ok(), accepted);
        if accepted {
            assert_eq!(machine.phase, ReplayPhase::Observed);
        }
    }
}

#[test]
fn joint_proposal_replay_retains_target_and_rejects_semantic_identity_substitution() {
    use kinetra_core::{JointAngle, JointIntent};
    for (invocation, skill, intent, capability, accepted) in [
        (INVOCATION, SKILL, INTENT, CAPABILITY, true),
        (
            InvocationId::from_u128(99),
            SKILL,
            INTENT,
            CAPABILITY,
            false,
        ),
        (
            INVOCATION,
            SkillId::from_u128(99),
            INTENT,
            CAPABILITY,
            false,
        ),
        (
            INVOCATION,
            SKILL,
            IntentId::from_u128(99),
            CAPABILITY,
            false,
        ),
        (
            INVOCATION,
            SKILL,
            INTENT,
            CapabilityId::from_u128(99),
            false,
        ),
    ] {
        let proposal = semantic_proposal_with_intent(
            invocation,
            skill,
            intent,
            capability,
            JointIntent::MoveTo(JointAngle::new(-0.25).expect("angle")),
        );
        let mut machine = ReplayMachine::new(EXECUTION);
        machine
            .apply(&event(0, 1, 1, &skill_invoked()))
            .expect("invocation");
        machine
            .apply(&event(
                1,
                2,
                2,
                &ExecutionEventPayload::CapabilityEvaluated {
                    invocation_id: INVOCATION,
                    availability: semantic_availability(CAPABILITY, HealthStatus::Healthy),
                },
            ))
            .expect("capability");
        let result = machine.apply(&event(
            2,
            3,
            2,
            &ExecutionEventPayload::JointIntentProposed { proposal },
        ));
        assert_eq!(result.is_ok(), accepted);
        if accepted {
            assert_eq!(
                machine.semantic().expect("semantic context").joint_proposal,
                Some(proposal)
            );
            machine
                .apply(&event(3, 4, 3, &requested(3)))
                .expect("same semantic scope admits request");
            assert_eq!(machine.phase, ReplayPhase::Requested);
        }
    }
}

#[test]
fn replay_rejects_observation_domain_substitution_after_typed_proposal() {
    use kinetra_core::{
        GripperForce, GripperObservation, GripperVelocity, GripperWidth, JointAngle, JointCurrent,
        JointIntent, JointObservation, JointState, JointVelocity,
    };
    for joint in [false, true] {
        let proposal = if joint {
            ExecutionEventPayload::JointIntentProposed {
                proposal: semantic_proposal_with_intent(
                    INVOCATION,
                    SKILL,
                    INTENT,
                    CAPABILITY,
                    JointIntent::MoveTo(JointAngle::ZERO),
                ),
            }
        } else {
            ExecutionEventPayload::IntentProposed {
                proposal: semantic_proposal(INVOCATION, SKILL, INTENT, CAPABILITY),
            }
        };
        let mut machine = ReplayMachine::new(EXECUTION);
        machine
            .apply(&event(0, 1, 1, &skill_invoked()))
            .expect("invocation");
        machine
            .apply(&event(
                1,
                2,
                2,
                &ExecutionEventPayload::CapabilityEvaluated {
                    invocation_id: INVOCATION,
                    availability: semantic_availability(CAPABILITY, HealthStatus::Healthy),
                },
            ))
            .expect("capability");
        machine.apply(&event(2, 3, 2, &proposal)).expect("proposal");
        machine
            .apply(&event(3, 4, 3, &requested(3)))
            .expect("request");
        machine.phase = ReplayPhase::Acknowledged;
        machine.acknowledged_at = Some(time(3));
        let wrong_domain = if joint {
            ExecutionEventPayload::GripperObserved {
                observation: GripperObservation::new(
                    DEVICE,
                    time(4),
                    GripperWidth::new(0.0).expect("width"),
                    GripperForce::new(0.0).expect("force"),
                    GripperVelocity::new(0.0).expect("velocity"),
                    false,
                ),
            }
        } else {
            ExecutionEventPayload::JointObserved {
                state: JointState::new(
                    JointObservation::new(
                        DEVICE,
                        time(4),
                        JointAngle::ZERO,
                        JointVelocity::ZERO,
                        JointCurrent::ZERO,
                    ),
                    StateSourceId::from_u128(30),
                    StateVersion::new(1),
                    time(9),
                )
                .expect("state"),
            }
        };
        assert!(machine.apply(&event(4, 5, 4, &wrong_domain)).is_err());
    }
}

fn joint_command_prefix() -> (ReplayMachine, kinetra_core::JointCommandEvidence) {
    joint_command_prefix_with_action(ActionId::from_u128(31))
}

fn joint_command_prefix_with_action(
    action_id: ActionId,
) -> (ReplayMachine, kinetra_core::JointCommandEvidence) {
    let (events, command) = joint_command_events(action_id);
    let mut machine = ReplayMachine::new(EXECUTION);
    for event in &events {
        machine.apply(event).expect("complete trusted prefix");
    }
    (machine, command)
}

fn joint_command_events(
    action_id: ActionId,
) -> (Vec<ExecutionEvent>, kinetra_core::JointCommandEvidence) {
    joint_command_events_with_expiry(action_id, 9)
}

fn joint_command_events_with_expiry(
    action_id: ActionId,
    expires: u64,
) -> (Vec<ExecutionEvent>, kinetra_core::JointCommandEvidence) {
    use kinetra_core::{
        AuthorityDecision, CommandSafetyDecision, ExecutionPermit, IntentSafetyDecision,
        JointAction, JointAngle, JointCommandEvidence, JointIntent, PermitUseLimit,
    };
    let evaluation =
        SafetyEvaluation::new(time(3), StateSourceId::from_u128(30), StateVersion::new(1));
    let grant = AuthorityDecision::Allow {
        evaluation: authority(CAPABILITY, 3),
    }
    .into_grant()
    .expect("grant");
    let intent_evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        intent: (),
        evaluation,
    })
    .expect("intent evidence");
    let validity =
        PermitValidity::new(time(3), time(expires), PermitUseLimit::new(1).expect("one"))
            .expect("window");
    let mut permit = ExecutionPermit::issue(
        EXECUTION,
        INTENT,
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        intent_evidence,
    )
    .expect("permit");
    let approved = CommandSafetyDecision::Allow {
        action: JointAction::Stop,
        evaluation,
    }
    .into_approved(action_id)
    .expect("approval");
    let token = permit.authorize(approved, time(3)).expect("use");
    let evidence = token.evidence();
    let command = JointCommandEvidence::new(JointAction::Stop, evidence, time(6)).expect("command");
    let proposal = semantic_proposal_with_intent(
        INVOCATION,
        SKILL,
        INTENT,
        CAPABILITY,
        JointIntent::MoveTo(JointAngle::ZERO),
    );
    let payloads = vec![
        skill_invoked(),
        ExecutionEventPayload::CapabilityEvaluated {
            invocation_id: INVOCATION,
            availability: semantic_availability(CAPABILITY, HealthStatus::Healthy),
        },
        ExecutionEventPayload::JointIntentProposed { proposal },
        requested(3),
        ExecutionEventPayload::AuthorityAllowed {
            evaluation: authority(CAPABILITY, 3),
        },
        ExecutionEventPayload::IntentAllowed { evaluation },
        ExecutionEventPayload::PermitIssued {
            subject: evidence.subject(),
            scope: evidence.scope(),
            validity,
            evidence: intent_evidence,
            resource_lease: None,
        },
        ExecutionEventPayload::WatchdogArmed {
            session_id: SESSION,
            heartbeat_at: time(3),
            valid_until: time(8),
            armed_at: time(3),
        },
        ExecutionEventPayload::PolicyProduced {
            action_id: evidence.action_id(),
            policy_id: PolicyId::from_u128(32),
            state_source: evaluation.state_source(),
            state_version: evaluation.state_version(),
            produced_at: time(3),
        },
        ExecutionEventPayload::CommandAllowed {
            action_id: evidence.action_id(),
            evaluation,
        },
        ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses: 0,
        },
    ];
    let events = payloads
        .iter()
        .enumerate()
        .map(|(index, payload)| event(index as u64, index as u128 + 1, 3, payload))
        .collect();
    (events, command)
}

#[test]
fn joint_replay_requires_exact_single_command_before_live_dispatch() {
    for (write_at, accepted) in [(5, true), (6, false), (7, false)] {
        let (mut machine, command) = joint_command_prefix();
        machine
            .apply(&event(
                10,
                11,
                3,
                &ExecutionEventPayload::JointCommandPrepared { command },
            ))
            .expect("exact command");
        let result = machine.apply(&event(
            11,
            12,
            write_at,
            &ExecutionEventPayload::Dispatched {
                action_id: command.permit().action_id(),
                device_id: DEVICE,
                dispatched_at: time(write_at),
            },
        ));
        assert_eq!(result.is_ok(), accepted);
        assert_eq!(machine.joint_command, Some(command));
    }
    let (mut missing, command) = joint_command_prefix();
    assert!(matches!(
        missing.apply(&event(
            10,
            11,
            5,
            &ExecutionEventPayload::Dispatched {
                action_id: command.permit().action_id(),
                device_id: DEVICE,
                dispatched_at: time(5)
            }
        )),
        Err(ReplayError::JointCommandContract)
    ));
    let (mut duplicate, command) = joint_command_prefix();
    let payload = ExecutionEventPayload::JointCommandPrepared { command };
    duplicate.apply(&event(11, 12, 3, &payload)).expect("first");
    assert!(matches!(
        duplicate.apply(&event(12, 13, 3, &payload)),
        Err(ReplayError::JointCommandContract)
    ));
    let (mut mismatch, _) = joint_command_prefix();
    let (_, command) = joint_command_prefix_with_action(ActionId::from_u128(99));
    assert!(matches!(
        mismatch.apply(&event(
            10,
            11,
            3,
            &ExecutionEventPayload::JointCommandPrepared { command }
        )),
        Err(ReplayError::JointCommandContract)
    ));
    let (mut wrong_domain, command) = joint_command_prefix();
    wrong_domain.semantic = None;
    assert!(matches!(
        wrong_domain.apply(&event(
            10,
            11,
            3,
            &ExecutionEventPayload::JointCommandPrepared { command }
        )),
        Err(ReplayError::JointCommandContract)
    ));
}

#[test]
fn deferred_joint_command_keeps_heartbeat_high_water_mark() {
    let (mut machine, command) = joint_command_prefix();
    machine
        .apply(&event(
            11,
            12,
            4,
            &ExecutionEventPayload::WatchdogHeartbeat {
                session_id: SESSION,
                received_at: time(4),
                applied_at: time(4),
                valid_until: time(9),
            },
        ))
        .expect("heartbeat after use");
    machine
        .apply(&event(
            12,
            13,
            4,
            &ExecutionEventPayload::JointCommandPrepared { command },
        ))
        .expect("deferred exact use evidence");
    assert_eq!(machine.last_evidence_at, Some(time(4)));
    assert_eq!(machine.phase, ReplayPhase::PermitUsed);
    machine
        .apply(&event(
            13,
            14,
            5,
            &ExecutionEventPayload::Dispatched {
                action_id: command.permit().action_id(),
                device_id: DEVICE,
                dispatched_at: time(5),
            },
        ))
        .expect("live write after heartbeat");
}

fn joint_replay_verifier() -> crate::JointVerifier {
    use kinetra_core::{JointAngle, JointCurrent, JointLimits, JointVelocity};
    let limits = JointLimits::new(
        JointAngle::new(-1.0).expect("min"),
        JointAngle::new(1.0).expect("max"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    crate::JointVerifier::new(
        DEVICE,
        limits,
        JointAngle::new(0.01).expect("tolerance"),
        JointVelocity::ZERO,
    )
    .expect("verifier")
}

#[test]
fn public_joint_replay_recomputes_outcome_from_trusted_limits_and_recorded_feedback() {
    use kinetra_core::{
        DeviceDispatchAck, JointAction, JointAngle, JointCommandEvidence, JointCurrent,
        JointObservation, JointState, JointVelocity,
    };
    let verifier = joint_replay_verifier();
    let limits = verifier.limits();
    for mutation in 0..11 {
        let (mut events, original) = joint_command_events(ActionId::from_u128(31));
        let command = if mutation == 6 {
            JointCommandEvidence::new(
                JointAction::Velocity(JointVelocity::ZERO),
                original.permit(),
                original.dispatch_before(),
            )
            .expect("zero speed differs from stop")
        } else {
            original
        };
        let state = JointState::new(
            JointObservation::new(
                DEVICE,
                time(5),
                JointAngle::new(if matches!(mutation, 1 | 10) { 0.5 } else { 0.0 })
                    .expect("position"),
                JointVelocity::new(if mutation == 2 { 0.1 } else { 0.0 }).expect("velocity"),
                JointCurrent::new(if mutation == 3 { 1.1 } else { 0.0 }).expect("current"),
            ),
            StateSourceId::from_u128(if mutation == 4 { 99 } else { 30 }),
            StateVersion::new(u64::from(mutation != 5)),
            time(if mutation == 7 { 6 } else { 20 }),
        )
        .expect("state");
        let verified_at = time(if mutation == 8 { 10 } else { 6 });
        let conclusion = if matches!(mutation, 9 | 10) {
            VerificationConclusion::OutcomeMismatch
        } else {
            VerificationConclusion::Verified
        };
        let ack = DeviceDispatchAck::new(
            DEVICE,
            EXECUTION,
            INTENT,
            command.permit().action_id(),
            time(4),
            time(4),
        )
        .expect("ack");
        for (recorded_at, payload) in [
            (3, ExecutionEventPayload::JointCommandPrepared { command }),
            (
                4,
                ExecutionEventPayload::JointCompletionReceived {
                    completion: kinetra_core::JointDeviceCompletion::Acknowledged(ack),
                    received_at: time(4),
                },
            ),
            (
                6,
                ExecutionEventPayload::JointObservationChecked {
                    state,
                    checked_at: time(6),
                },
            ),
            (
                verified_at.as_nanos(),
                ExecutionEventPayload::VerificationCompleted {
                    conclusion,
                    verified_at,
                },
            ),
        ] {
            let index = events.len() as u64;
            events.push(event(index, u128::from(index) + 1, recorded_at, &payload));
        }
        let result = CausalReplay::replay_joint(EXECUTION, &events, None, verifier);
        assert_eq!(
            result.is_ok(),
            matches!(mutation, 0 | 10),
            "mutation {mutation}: {result:?}"
        );
        if mutation == 0 {
            assert!(matches!(
                CausalReplay::replay(EXECUTION, &events, None),
                Err(ReplayError::JointOutcomeContract)
            ));
            let wrong = crate::JointVerifier::new(
                DeviceId::from_u128(99),
                limits,
                JointAngle::ZERO,
                JointVelocity::ZERO,
            )
            .expect("other device");
            assert!(CausalReplay::replay_joint(EXECUTION, &events, None, wrong).is_err());
        }
    }
}

#[test]
fn joint_velocity_requires_unique_preconsumed_stop_reservation_before_dispatch() {
    use kinetra_core::{JointAction, JointCommandEvidence, JointVelocity};
    for mutation in 0..7 {
        let (mut machine, original) = joint_command_prefix();
        let command = JointCommandEvidence::new(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            original.permit(),
            original.dispatch_before(),
        )
        .expect("primary");
        machine
            .apply(&event(
                11,
                12,
                3,
                &ExecutionEventPayload::JointCommandPrepared { command },
            ))
            .expect("primary command");
        let (_, reserved) = joint_command_prefix_with_action(ActionId::from_u128(99));
        let reserved = JointCommandEvidence::new(
            JointAction::Stop,
            reserved.permit(),
            reserved.permit().validity().expires_at(),
        )
        .expect("complete reserve window");
        if mutation == 6 {
            machine.authority_evaluation = Some(
                AuthorityEvaluation::new(
                    AuthorityId::from_u128(7),
                    PRINCIPAL,
                    CAPABILITY,
                    DEVICE,
                    time(3),
                    time(8),
                )
                .expect("short authority"),
            );
        }
        let stop = if mutation == 2 {
            command
        } else if mutation == 3 {
            JointCommandEvidence::new(
                JointAction::Velocity(JointVelocity::ZERO),
                reserved.permit(),
                reserved.dispatch_before(),
            )
            .expect("not Stop")
        } else {
            reserved
        };
        let payload = ExecutionEventPayload::JointStopReserved {
            primary_action_id: if mutation == 1 {
                ActionId::from_u128(98)
            } else {
                command.permit().action_id()
            },
            stop,
        };
        if mutation != 4 {
            let result = machine.apply(&event(12, 13, 3, &payload));
            assert_eq!(result.is_ok(), matches!(mutation, 0 | 5));
            if matches!(mutation, 1..=3) {
                continue;
            }
        }
        if mutation == 5 {
            assert!(machine.apply(&event(13, 14, 3, &payload)).is_err());
            continue;
        }
        let result = machine.apply(&event(
            13,
            14,
            4,
            &ExecutionEventPayload::Dispatched {
                action_id: command.permit().action_id(),
                device_id: DEVICE,
                dispatched_at: time(4),
            },
        ));
        assert_eq!(result.is_ok(), mutation == 0);
        if mutation == 0 {
            assert_eq!(machine.joint_stop, Some((command.permit(), reserved)));
        }
    }
}

#[test]
fn joint_arrival_replay_joins_reserved_stop_and_requires_its_own_ack_and_fresh_outcome() {
    use kinetra_core::{
        JointAction, JointAngle, JointCommandEvidence, JointCurrent, JointObservation, JointState,
        JointVelocity,
    };
    for mutation in 0..11 {
        let (mut events, primary) = joint_command_events(ActionId::from_u128(31));
        let primary = JointCommandEvidence::new(
            JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
            primary.permit(),
            primary.dispatch_before(),
        )
        .expect("primary");
        let (_, stop) = joint_command_events_with_expiry(ActionId::from_u128(99), 20);
        let stop = JointCommandEvidence::new(
            JointAction::Stop,
            stop.permit(),
            stop.permit().validity().expires_at(),
        )
        .expect("reserve");
        let primary_state = JointState::new(
            JointObservation::new(
                DEVICE,
                time(5),
                JointAngle::new(if mutation == 1 { 0.5 } else { 0.0 }).expect("position"),
                JointVelocity::new(0.5).expect("moving"),
                JointCurrent::ZERO,
            ),
            StateSourceId::from_u128(if mutation == 2 { 99 } else { 30 }),
            StateVersion::new(1),
            time(20),
        )
        .expect("primary feedback");
        let final_state = JointState::new(
            JointObservation::new(
                DEVICE,
                time(7),
                JointAngle::ZERO,
                JointVelocity::ZERO,
                JointCurrent::ZERO,
            ),
            StateSourceId::from_u128(30),
            StateVersion::new(2),
            time(20),
        )
        .expect("stopped feedback");
        let verified_at = time(if mutation == 3 { 8 } else { 7 });
        let payloads = vec![
            ExecutionEventPayload::JointCommandPrepared { command: primary },
            ExecutionEventPayload::JointStopReserved {
                primary_action_id: ActionId::from_u128(31),
                stop,
            },
            ExecutionEventPayload::JointCompletionReceived {
                completion: kinetra_core::JointDeviceCompletion::Acknowledged(joint_replay_ack(
                    31, 4,
                )),
                received_at: time(4),
            },
            ExecutionEventPayload::JointObservationChecked {
                state: primary_state,
                checked_at: time(5),
            },
            ExecutionEventPayload::JointArrivalStopSubmitted {
                primary_action_id: ActionId::from_u128(if mutation == 5 { 98 } else { 31 }),
                stop_action_id: ActionId::from_u128(99),
                submitted_at: time(5),
                complete_before: time(if mutation == 6 { 5 } else { 8 }),
            },
            ExecutionEventPayload::JointCompletionReceived {
                completion: kinetra_core::JointDeviceCompletion::Acknowledged(joint_replay_ack(
                    if mutation == 7 { 31 } else { 99 },
                    6,
                )),
                received_at: time(6),
            },
            ExecutionEventPayload::JointObservationChecked {
                state: final_state,
                checked_at: time(7),
            },
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at,
            },
        ]
        .into_boxed_slice();
        for (index, payload) in payloads.iter().enumerate() {
            if mutation == 4 && index == 1 {
                continue;
            }
            let sequence = events.len() as u64;
            events.push(event(sequence, u128::from(sequence) + 1, 8, payload));
        }
        assert_joint_arrival_result(&events, mutation);
    }
}

fn joint_replay_ack(id: u128, at: u64) -> kinetra_core::DeviceDispatchAck {
    kinetra_core::DeviceDispatchAck::new(
        DEVICE,
        EXECUTION,
        INTENT,
        ActionId::from_u128(id),
        time(at),
        time(at),
    )
    .expect("ack")
}

fn joint_arrival_timing(mutation: u8) -> JointReplayConfig {
    JointReplayConfig::new(
        joint_replay_verifier(),
        std::time::Duration::from_nanos(match mutation {
            8 => 4,
            10 => 1,
            _ => 7,
        }),
        std::time::Duration::from_nanos(if mutation == 9 { 2 } else { 3 }),
    )
    .expect("nonzero timing")
}

#[test]
fn joint_replay_timing_requires_nonzero_budgets() {
    use std::time::Duration;
    assert!(
        JointReplayConfig::new(
            joint_replay_verifier(),
            Duration::ZERO,
            Duration::from_nanos(1)
        )
        .is_err()
    );
    assert!(
        JointReplayConfig::new(
            joint_replay_verifier(),
            Duration::from_nanos(1),
            Duration::ZERO
        )
        .is_err()
    );
}

fn assert_joint_arrival_result(events: &[ExecutionEvent], mutation: u8) {
    let result = CausalReplay::replay_joint_with_timing(
        EXECUTION,
        events,
        None,
        joint_arrival_timing(mutation),
    );
    assert_eq!(
        result.is_ok(),
        mutation == 0,
        "mutation {mutation}: {result:?}"
    );
    if mutation == 0 {
        assert!(matches!(
            CausalReplay::replay_joint(EXECUTION, events, None, joint_replay_verifier()),
            Err(ReplayError::JointTimingContract)
        ));
    }
}

#[test]
fn preissued_authority_preserves_request_time_floor_and_scope() {
    for requested_at in [10, 99, 100, 101] {
        let events = [
            event(0, 1, requested_at, &requested(requested_at)),
            event(
                1,
                2,
                requested_at,
                &ExecutionEventPayload::AuthorityAllowed {
                    evaluation: authority(CAPABILITY, 0),
                },
            ),
        ];
        let result = CausalReplay::replay(EXECUTION, events.iter(), None);
        assert_eq!(result.is_ok(), requested_at < 100);
        if let Ok(summary) = result {
            assert_eq!(summary.phase(), ReplayPhase::AuthorityAllowed);
        }
    }
    let prefix = [
        event(0, 1, 10, &requested(10)),
        event(
            1,
            2,
            10,
            &ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(CAPABILITY, 0),
            },
        ),
        event(
            2,
            3,
            10,
            &ExecutionEventPayload::IntentAllowed {
                evaluation: SafetyEvaluation::new(
                    time(9),
                    StateSourceId::from_u128(30),
                    StateVersion::new(1),
                ),
            },
        ),
    ];
    assert!(matches!(
        CausalReplay::replay(EXECUTION, prefix.iter(), None),
        Err(ReplayError::InvalidEvidenceTime(_))
    ));
    let foreign = [
        prefix[0],
        event(
            1,
            2,
            10,
            &ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(CapabilityId::from_u128(99), 0),
            },
        ),
    ];
    assert!(matches!(
        CausalReplay::replay(EXECUTION, foreign.iter(), None),
        Err(ReplayError::EvidenceMismatch { .. })
    ));
    let rejected = [
        prefix[0],
        event(
            1,
            2,
            10,
            &ExecutionEventPayload::AuthorityRejected {
                evaluation: authority(CAPABILITY, 0),
                reason: AuthorityReason::CapabilityNotAllowed,
            },
        ),
    ];
    assert!(matches!(
        CausalReplay::replay(EXECUTION, rejected.iter(), None),
        Err(ReplayError::InvalidEvidenceTime(_))
    ));
}

#[test]
fn joint_failure_replay_requires_exact_action_and_admission_time_and_never_completes() {
    use kinetra_core::{JointDeviceCompletion as Completion, JointDeviceFailure};
    for superseded in [false, true] {
        for (id, occurred, accepted) in [
            (31, 3, true),
            (31, 10, true),
            (99, 3, false),
            (31, 2, false),
        ] {
            let (mut machine, command) = joint_command_prefix();
            machine
                .apply(&event(
                    11,
                    12,
                    3,
                    &ExecutionEventPayload::JointCommandPrepared { command },
                ))
                .expect("prepared");
            let completion = if superseded {
                Completion::Superseded {
                    action_id: ActionId::from_u128(id),
                    superseded_at: time(occurred),
                }
            } else {
                Completion::Failed {
                    action_id: ActionId::from_u128(id),
                    detected_at: time(occurred),
                    reason: JointDeviceFailure::Expired,
                }
            };
            let payload = ExecutionEventPayload::JointCompletionReceived {
                completion,
                received_at: time(10),
            };
            assert_eq!(
                machine.apply(&event(12, 13, 10, &payload)).is_ok(),
                accepted
            );
            if accepted {
                assert_eq!(machine.phase, ReplayPhase::JointCompletionEnded);
                assert!(machine.apply(&event(13, 14, 10, &payload)).is_err());
                assert!(
                    machine
                        .apply(&event(
                            14,
                            15,
                            10,
                            &ExecutionEventPayload::VerificationCompleted {
                                conclusion: VerificationConclusion::Verified,
                                verified_at: time(10),
                            }
                        ))
                        .is_err()
                );
            }
        }
    }
}

#[test]
fn joint_received_ack_replay_reuses_dispatch_cutoff_and_identity_checks() {
    for (id, write_at, accepted) in [
        (31, 5, true),
        (31, 6, false),
        (99, 5, false),
        (31, 2, false),
    ] {
        let (mut machine, command) = joint_command_prefix();
        machine
            .apply(&event(
                11,
                12,
                3,
                &ExecutionEventPayload::JointCommandPrepared { command },
            ))
            .expect("prepared");
        let payload = ExecutionEventPayload::JointCompletionReceived {
            completion: kinetra_core::JointDeviceCompletion::Acknowledged(joint_replay_ack(
                id, write_at,
            )),
            received_at: time(8),
        };
        assert_eq!(machine.apply(&event(12, 13, 8, &payload)).is_ok(), accepted);
        if accepted {
            assert_eq!(machine.phase, ReplayPhase::Acknowledged);
        }
    }
}

// Complete synthetic World logs exercise the shared authority/safety/permit
// machine; these are replay fixtures, not an implemented owner dispatch API.
#[allow(clippy::too_many_lines)] // Complete low-density causal fixture.
fn world_replay_fixture(
    action: kinetra_core::MotionAction,
) -> (
    Vec<(u64, ExecutionEventPayload)>,
    WorldReplayConfig,
    kinetra_core::ExecutionPermit,
) {
    use kinetra_core::*;
    let pose = PlanarPose::new(FrameId::from_u128(40), 1.0, 2.0, 0.0).expect("target");
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(41),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        StateSourceId::from_u128(42),
        time(1),
        time(8),
    )
    .expect("entity");
    let intent = WorldMotionIntent::new(WorldEntitySelection::new(
        record,
        WorldSceneRevision::new(1),
    ))
    .expect("World intent");
    let descriptor = SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).expect("revision"),
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Unsupported,
    )
    .expect("skill");
    let availability = semantic_availability(CAPABILITY, HealthStatus::Healthy);
    let proposal = SkillContext::new(
        INVOCATION,
        EXECUTION,
        INTENT,
        SKILL,
        descriptor.revision(),
        PRINCIPAL,
        SESSION,
        CAPABILITY,
        time(1),
        time(8),
        availability,
    )
    .expect("context")
    .propose(&descriptor, intent, time(2))
    .expect("proposal");
    let profile = crate::WorldMotionProfile::new(
        pose.frame(),
        WorldEntityConfidence::new(0.8).expect("threshold"),
    );
    let config = WorldReplayConfig::new(
        profile,
        crate::MotionVerifier::new(
            crate::MotionVerificationConfig::new(0.05, 0.01, 0.01, 0.01).expect("tolerances"),
        ),
    );
    let check = |stage, at| {
        WorldMotionCheck::evaluate(
            intent,
            stage,
            pose.frame(),
            WorldEntityConfidence::new(0.8).expect("threshold"),
            WorldSceneRevision::new(1),
            Some(record),
            time(at),
        )
    };
    let evaluation =
        SafetyEvaluation::new(time(3), StateSourceId::from_u128(30), StateVersion::new(1));
    let grant = AuthorityDecision::Allow {
        evaluation: authority(CAPABILITY, 3),
    }
    .into_grant()
    .expect("grant");
    let evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        intent: (),
        evaluation,
    })
    .expect("intent evidence");
    let validity = PermitValidity::new(time(3), time(12), PermitUseLimit::new(3).expect("uses"))
        .expect("finite Stop reserve");
    let mut permit = ExecutionPermit::issue(
        EXECUTION,
        INTENT,
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        evidence,
    )
    .expect("permit");
    let action_id = ActionId::from_u128(43);
    let token = permit
        .authorize(
            CommandSafetyDecision::Allow { action, evaluation }
                .into_approved(action_id)
                .expect("approved"),
            time(3),
        )
        .expect("use");
    let mut invoked = skill_invoked();
    if let ExecutionEventPayload::SkillInvoked { deadline, .. } = &mut invoked {
        *deadline = time(8);
    }
    let mut payloads = vec![
        (1, invoked),
        (
            2,
            ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: INVOCATION,
                availability,
            },
        ),
        (2, ExecutionEventPayload::WorldIntentProposed { proposal }),
        (
            3,
            ExecutionEventPayload::WorldMotionChecked {
                intent_id: INTENT,
                check: check(WorldMotionCheckStage::Admission, 3),
            },
        ),
        (3, requested(3)),
        (
            3,
            ExecutionEventPayload::AuthorityAllowed {
                evaluation: authority(CAPABILITY, 3),
            },
        ),
        (3, ExecutionEventPayload::IntentAllowed { evaluation }),
        (
            3,
            ExecutionEventPayload::PermitIssued {
                subject: token.subject(),
                scope: token.scope(),
                validity,
                evidence,
                resource_lease: None,
            },
        ),
    ];
    if action != MotionAction::Stop {
        payloads.push((
            3,
            ExecutionEventPayload::WorldMotionChecked {
                intent_id: INTENT,
                check: check(WorldMotionCheckStage::Command { action_id }, 3),
            },
        ));
    }
    payloads.extend(vec![
        (
            3,
            ExecutionEventPayload::PolicyProduced {
                action_id,
                policy_id: PolicyId::from_u128(44),
                state_source: evaluation.state_source(),
                state_version: evaluation.state_version(),
                produced_at: time(3),
            },
        ),
        (
            3,
            ExecutionEventPayload::CommandAllowed {
                action_id,
                evaluation,
            },
        ),
        (
            3,
            ExecutionEventPayload::PermitUsed {
                evidence: token.evidence(),
                remaining_uses: 2,
            },
        ),
        (
            3,
            ExecutionEventPayload::WorldCommandPrepared {
                intent_id: INTENT,
                action_id,
                target: pose,
                action,
                prepared_at: time(3),
            },
        ),
        (
            4,
            ExecutionEventPayload::Dispatched {
                action_id,
                device_id: DEVICE,
                dispatched_at: time(4),
            },
        ),
        (
            4,
            ExecutionEventPayload::Acknowledged {
                acknowledgement: DeviceDispatchAck::new(
                    DEVICE,
                    EXECUTION,
                    INTENT,
                    action_id,
                    time(4),
                    time(4),
                )
                .expect("ACK"),
            },
        ),
        (
            5,
            ExecutionEventPayload::Observed {
                observation: MotionObservation::new(
                    DEVICE,
                    time(5),
                    pose,
                    PlanarVelocity::new(FrameId::from_u128(45), 0.0, 0.0, 0.0)
                        .expect("body velocity"),
                ),
            },
        ),
    ]);
    (payloads, config, permit)
}

fn world_log(payloads: &[(u64, ExecutionEventPayload)]) -> Vec<ExecutionEvent> {
    payloads
        .iter()
        .enumerate()
        .map(|(index, (at, payload))| event(index as u64, index as u128 + 1, *at, payload))
        .collect()
}

fn world_fixture_intent(
    payloads: &[(u64, ExecutionEventPayload)],
) -> kinetra_core::WorldMotionIntent {
    let ExecutionEventPayload::WorldIntentProposed { proposal } = payloads[2].1 else {
        panic!("proposal")
    };
    *proposal.intent()
}

fn world_fixture_check(
    intent: kinetra_core::WorldMotionIntent,
    stage: kinetra_core::WorldMotionCheckStage,
    at: u64,
    revision: u64,
) -> ExecutionEventPayload {
    use kinetra_core::*;
    ExecutionEventPayload::WorldMotionChecked {
        intent_id: INTENT,
        check: WorldMotionCheck::evaluate(
            intent,
            stage,
            intent.target().frame(),
            WorldEntityConfidence::new(0.8).expect("threshold"),
            WorldSceneRevision::new(revision),
            Some(intent.selection().record()),
            time(at),
        ),
    }
}

fn world_movement() -> kinetra_core::MotionAction {
    kinetra_core::MotionAction::ApplyVelocity {
        velocity: kinetra_core::PlanarVelocity::new(
            kinetra_core::FrameId::from_u128(45),
            0.2,
            0.0,
            0.0,
        )
        .expect("body velocity"),
    }
}

#[test]
fn world_replay_requires_trusted_profile_and_preserves_prefix_phase() {
    let (payloads, config, _) = world_replay_fixture(world_movement());
    let events = world_log(&payloads);
    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::WorldEvidence(
            WorldReplayViolation::MissingConfiguration
        ))
    );
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, events.iter(), None, config)
            .expect("valid prefix")
            .phase(),
        ReplayPhase::Observed
    );
    let wrong = WorldReplayConfig::new(
        crate::WorldMotionProfile::new(
            kinetra_core::FrameId::from_u128(99),
            kinetra_core::WorldEntityConfidence::new(0.8).expect("threshold"),
        ),
        crate::MotionVerifier::new(
            crate::MotionVerificationConfig::new(0.05, 0.01, 0.01, 0.01).expect("config"),
        ),
    );
    assert!(CausalReplay::replay_world(EXECUTION, events.iter(), None, wrong).is_err());
    assert_eq!(
        CausalReplay::replay_world(
            EXECUTION,
            [event(0, 1, 1, &requested(1))].iter(),
            None,
            config
        ),
        Err(ReplayError::WorldEvidence(
            WorldReplayViolation::MissingProposal
        ))
    );
}

#[test]
fn world_replay_recomputes_measured_arrival_and_requires_final_current_check() {
    use kinetra_core::*;
    for action in [MotionAction::Stop, world_movement()] {
        let (mut payloads, config, _) = world_replay_fixture(action);
        let intent = world_fixture_intent(&payloads);
        payloads.push((
            6,
            world_fixture_check(intent, WorldMotionCheckStage::Verification, 6, 1),
        ));
        payloads.push((
            6,
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at: time(6),
            },
        ));
        assert_eq!(
            CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config)
                .expect("measured arrival")
                .phase(),
            ReplayPhase::Completed
        );
        for case in 0..6 {
            let mut altered = payloads.clone();
            let observed = altered
                .iter_mut()
                .find_map(|(_, p)| {
                    if let ExecutionEventPayload::Observed { observation } = p {
                        Some(observation)
                    } else {
                        None
                    }
                })
                .expect("observation");
            match case {
                0 => {
                    *observed = MotionObservation::new(
                        DEVICE,
                        time(5),
                        PlanarPose::new(intent.target().frame(), 3.0, 2.0, 0.0)
                            .expect("wrong pose"),
                        observed.velocity(),
                    );
                }
                1 => {
                    *observed = MotionObservation::new(
                        DEVICE,
                        time(5),
                        observed.pose(),
                        PlanarVelocity::new(FrameId::from_u128(45), 0.2, 0.0, 0.0)
                            .expect("unsettled"),
                    );
                }
                2 => {
                    altered.remove(altered.len() - 2);
                }
                3 => {
                    let last = altered.len() - 2;
                    altered[last] = (
                        6,
                        world_fixture_check(intent, WorldMotionCheckStage::Verification, 6, 2),
                    );
                }
                4 => {
                    let last = altered.len() - 2;
                    altered[last] = (
                        5,
                        world_fixture_check(intent, WorldMotionCheckStage::Verification, 5, 1),
                    );
                }
                _ => {
                    let last = altered.len() - 1;
                    altered[last].1 = ExecutionEventPayload::VerificationCompleted {
                        conclusion: VerificationConclusion::OutcomeMismatch,
                        verified_at: time(6),
                    };
                }
            }
            assert!(
                CausalReplay::replay_world(EXECUTION, world_log(&altered).iter(), None, config)
                    .is_err(),
                "case {case}"
            );
        }
    }
}

#[test]
fn world_replay_rejects_missing_reused_substituted_or_expired_command_evidence() {
    use kinetra_core::*;
    let (payloads, config, _) = world_replay_fixture(world_movement());
    for case in 0..8 {
        let mut altered = payloads.clone();
        match case {
            0 => altered.retain(|(_, p)| !matches!(p, ExecutionEventPayload::WorldCommandPrepared { .. })),
            1 => altered.retain(|(_, p)| !matches!(p, ExecutionEventPayload::WorldMotionChecked { check, .. } if matches!(check.stage(), WorldMotionCheckStage::Command { .. }))),
            2 => { let i = altered.iter().position(|(_, p)| matches!(p, ExecutionEventPayload::WorldCommandPrepared { .. })).expect("command"); altered.insert(i + 1, altered[i]); }
            3 => { let (_, ExecutionEventPayload::WorldCommandPrepared { target, .. }) = altered.iter_mut().find(|(_, p)| matches!(p, ExecutionEventPayload::WorldCommandPrepared { .. })).expect("command") else { panic!("command") }; *target = PlanarPose::new(target.frame(), 1.1, 2.0, 0.0).expect("substituted target"); }
            4 => { let (_, ExecutionEventPayload::WorldCommandPrepared { action_id, .. }) = altered.iter_mut().find(|(_, p)| matches!(p, ExecutionEventPayload::WorldCommandPrepared { .. })).expect("command") else { panic!("command") }; *action_id = ActionId::from_u128(99); }
            5 => { let (_, ExecutionEventPayload::WorldMotionChecked { check, .. }) = &mut altered[8] else { panic!("command check") }; *check = WorldMotionCheck::evaluate(check.intent(), WorldMotionCheckStage::Command { action_id: ActionId::from_u128(99) }, check.control_frame(), check.minimum_confidence(), check.current_revision(), check.current_entity(), check.checked_at()); }
            6 => { altered.truncate(14); let (at, ExecutionEventPayload::Dispatched { dispatched_at, .. }) = altered.last_mut().expect("dispatch") else { panic!("dispatch") }; *at = 8; *dispatched_at = time(8); }
            _ => altered.retain(|(_, p)| !matches!(p, ExecutionEventPayload::WorldMotionChecked { check, .. } if check.stage() == WorldMotionCheckStage::Admission)),
        }
        assert!(
            CausalReplay::replay_world(EXECUTION, world_log(&altered).iter(), None, config)
                .is_err(),
            "case {case}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Full Stop settlement fixture and behavioral mutations.
fn world_replay_expiry_still_permits_verified_stop_but_never_task_success() {
    use kinetra_core::*;
    let (mut payloads, config, mut permit) = world_replay_fixture(world_movement());
    let intent = world_fixture_intent(&payloads);
    payloads.push((
        8,
        world_fixture_check(intent, WorldMotionCheckStage::Verification, 8, 1),
    ));
    let denied = world_log(&payloads);
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, denied.iter(), None, config)
            .expect("recorded denial prefix")
            .phase(),
        ReplayPhase::TerminationPending
    );
    let mut false_success = payloads.clone();
    false_success.push((
        8,
        ExecutionEventPayload::VerificationCompleted {
            conclusion: VerificationConclusion::Verified,
            verified_at: time(8),
        },
    ));
    assert!(
        CausalReplay::replay_world(EXECUTION, world_log(&false_success).iter(), None, config)
            .is_err()
    );
    let id = ActionId::from_u128(46);
    let evaluation =
        SafetyEvaluation::new(time(8), StateSourceId::from_u128(30), StateVersion::new(2));
    let token = permit
        .authorize(
            CommandSafetyDecision::Allow {
                action: MotionAction::Stop,
                evaluation,
            }
            .into_approved(id)
            .expect("Stop approved"),
            time(8),
        )
        .expect("Stop reserve");
    payloads.extend(vec![
        (
            8,
            ExecutionEventPayload::FallbackStarted {
                action_id: id,
                trigger: FallbackTrigger::WorldPrecondition,
                orphan_behavior: OrphanBehavior::ControlledStop,
                started_at: time(8),
            },
        ),
        (
            8,
            ExecutionEventPayload::CommandAllowed {
                action_id: id,
                evaluation,
            },
        ),
        (
            8,
            ExecutionEventPayload::PermitUsed {
                evidence: token.evidence(),
                remaining_uses: 1,
            },
        ),
        (
            8,
            ExecutionEventPayload::WorldCommandPrepared {
                intent_id: INTENT,
                action_id: id,
                target: intent.target(),
                action: MotionAction::Stop,
                prepared_at: time(8),
            },
        ),
        (
            9,
            ExecutionEventPayload::Dispatched {
                action_id: id,
                device_id: DEVICE,
                dispatched_at: time(9),
            },
        ),
        (
            9,
            ExecutionEventPayload::Acknowledged {
                acknowledgement: DeviceDispatchAck::new(
                    DEVICE,
                    EXECUTION,
                    INTENT,
                    id,
                    time(9),
                    time(9),
                )
                .expect("Stop ACK"),
            },
        ),
        (
            10,
            ExecutionEventPayload::Observed {
                observation: MotionObservation::new(
                    DEVICE,
                    time(10),
                    PlanarPose::new(intent.target().frame(), 0.0, 0.0, 0.0)
                        .expect("stopped elsewhere"),
                    PlanarVelocity::new(FrameId::from_u128(45), 0.0, 0.0, 0.0).expect("settled"),
                ),
            },
        ),
        (
            11,
            ExecutionEventPayload::FallbackVerified {
                action_id: id,
                conclusion: VerificationConclusion::Verified,
                verified_at: time(11),
            },
        ),
        (
            11,
            ExecutionEventPayload::Terminal {
                receipt: terminal_receipt(
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Verification,
                        reason: ExecutionFailureReason::WorldPreconditionFailed,
                        occurred_at: time(8),
                    },
                    11,
                ),
            },
        ),
    ]);
    let summary = CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config)
        .expect("expired World, independent Stop");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
    assert!(matches!(
        summary.termination(),
        Some(ExecutionTermination::Failed {
            reason: ExecutionFailureReason::WorldPreconditionFailed,
            ..
        })
    ));
    for case in 0..4 {
        let mut altered = payloads.clone();
        match case {
            0 => {
                let (_, ExecutionEventPayload::WorldCommandPrepared { action, .. }) = altered
                    .iter_mut()
                    .rev()
                    .find(|(_, p)| matches!(p, ExecutionEventPayload::WorldCommandPrepared { .. }))
                    .expect("Stop")
                else {
                    panic!("Stop")
                };
                *action = world_movement();
            }
            1 => {
                let (_, ExecutionEventPayload::FallbackStarted { trigger, .. }) = altered
                    .iter_mut()
                    .find(|(_, p)| matches!(p, ExecutionEventPayload::FallbackStarted { .. }))
                    .expect("trigger")
                else {
                    panic!("trigger")
                };
                *trigger = FallbackTrigger::PolicyFailure;
            }
            2 => {
                let (_, ExecutionEventPayload::Observed { observation }) = altered
                    .iter_mut()
                    .rev()
                    .find(|(_, p)| matches!(p, ExecutionEventPayload::Observed { .. }))
                    .expect("Stop feedback")
                else {
                    panic!("Stop feedback")
                };
                *observation = MotionObservation::new(
                    DEVICE,
                    time(10),
                    observation.pose(),
                    PlanarVelocity::new(FrameId::from_u128(45), 0.2, 0.0, 0.0).expect("moving"),
                );
            }
            _ => {
                altered
                    .retain(|(_, p)| !matches!(p, ExecutionEventPayload::FallbackVerified { .. }));
            }
        }
        assert!(
            CausalReplay::replay_world(EXECUTION, world_log(&altered).iter(), None, config)
                .is_err(),
            "Stop mutation {case}"
        );
    }
}

#[test]
fn world_replay_rejects_consistently_rewritten_selection_and_check_profile() {
    use kinetra_core::*;
    let (payloads, config, _) = world_replay_fixture(world_movement());
    let original = world_fixture_intent(&payloads);
    let record = original.selection().record();
    for case in 0..9 {
        let changed_pose = if case == 0 {
            PlanarPose::new(original.target().frame(), 1.1, 2.0, 0.0).expect("geometry")
        } else {
            original.target()
        };
        let changed = WorldEntityRecord::new(
            record.entity_id(),
            record.class(),
            WorldEntityGeometry::point(changed_pose),
            if case == 5 {
                WorldEntityConfidence::new(0.8).expect("confidence")
            } else {
                record.confidence()
            },
            if case == 2 {
                StateVersion::new(2)
            } else {
                record.version()
            },
            if case == 1 {
                StateSourceId::from_u128(99)
            } else {
                record.source()
            },
            if case == 3 {
                time(0)
            } else {
                record.observed_at()
            },
            if case == 4 {
                time(9)
            } else {
                record.valid_until()
            },
        )
        .expect("rewritten record");
        let revision = if case == 6 {
            WorldSceneRevision::new(2)
        } else {
            original.selection().scene_revision()
        };
        let substituted = WorldMotionIntent::new(WorldEntitySelection::new(changed, revision))
            .expect("rewritten intent");
        let check = WorldMotionCheck::evaluate(
            substituted,
            WorldMotionCheckStage::Command {
                action_id: ActionId::from_u128(43),
            },
            if case == 8 {
                FrameId::from_u128(99)
            } else {
                original.target().frame()
            },
            WorldEntityConfidence::new(if case == 7 { 0.1 } else { 0.8 }).expect("profile"),
            revision,
            Some(changed),
            time(3),
        );
        let mut altered = payloads.clone();
        altered[8].1 = ExecutionEventPayload::WorldMotionChecked {
            intent_id: INTENT,
            check,
        };
        assert_eq!(
            CausalReplay::replay_world(EXECUTION, world_log(&altered).iter(), None, config),
            Err(ReplayError::WorldEvidence(
                WorldReplayViolation::CheckContract
            )),
            "rewrite {case}"
        );
    }
}

#[test]
fn world_replay_denied_admission_is_terminal_without_activating_a_permit() {
    use kinetra_core::*;
    let (mut payloads, config, _) = world_replay_fixture(world_movement());
    let intent = world_fixture_intent(&payloads);
    payloads.truncate(3);
    payloads.push((
        3,
        world_fixture_check(intent, WorldMotionCheckStage::Admission, 3, 2),
    ));
    payloads.push((
        3,
        ExecutionEventPayload::Terminal {
            receipt: terminal_receipt(
                ExecutionTermination::Failed {
                    stage: ExecutionStage::IntentSafety,
                    reason: ExecutionFailureReason::WorldPreconditionFailed,
                    occurred_at: time(3),
                },
                3,
            ),
        },
    ));
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config)
            .expect("denied before activation")
            .phase(),
        ReplayPhase::Terminal
    );
    payloads[4] = (3, requested(3));
    assert!(
        CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config).is_err()
    );
}

#[test]
fn world_replay_each_movement_needs_a_new_matching_check_but_stop_can_be_late() {
    use kinetra_core::*;
    let (payloads, config, mut permit) = world_replay_fixture(world_movement());
    let intent = world_fixture_intent(&payloads);
    let id = ActionId::from_u128(47);
    let evaluation =
        SafetyEvaluation::new(time(6), StateSourceId::from_u128(30), StateVersion::new(2));
    let token = permit
        .authorize(
            CommandSafetyDecision::Allow {
                action: world_movement(),
                evaluation,
            }
            .into_approved(id)
            .expect("approved"),
            time(6),
        )
        .expect("second use");
    for (check_id, accepted) in [
        (None, false),
        (Some(ActionId::from_u128(43)), false),
        (Some(id), true),
    ] {
        let mut second = payloads.clone();
        if let Some(check_id) = check_id {
            second.push((
                6,
                world_fixture_check(
                    intent,
                    WorldMotionCheckStage::Command {
                        action_id: check_id,
                    },
                    6,
                    1,
                ),
            ));
        }
        second.extend([
            (
                6,
                ExecutionEventPayload::PolicyProduced {
                    action_id: id,
                    policy_id: PolicyId::from_u128(44),
                    state_source: evaluation.state_source(),
                    state_version: evaluation.state_version(),
                    produced_at: time(6),
                },
            ),
            (
                6,
                ExecutionEventPayload::CommandAllowed {
                    action_id: id,
                    evaluation,
                },
            ),
            (
                6,
                ExecutionEventPayload::PermitUsed {
                    evidence: token.evidence(),
                    remaining_uses: 1,
                },
            ),
            (
                6,
                ExecutionEventPayload::WorldCommandPrepared {
                    intent_id: INTENT,
                    action_id: id,
                    target: intent.target(),
                    action: world_movement(),
                    prepared_at: time(6),
                },
            ),
            (
                7,
                ExecutionEventPayload::Dispatched {
                    action_id: id,
                    device_id: DEVICE,
                    dispatched_at: time(7),
                },
            ),
        ]);
        let result = CausalReplay::replay_world(EXECUTION, world_log(&second).iter(), None, config);
        assert_eq!(result.is_ok(), accepted);
        if let Ok(summary) = result {
            assert_eq!(summary.phase(), ReplayPhase::Dispatched);
        }
    }
}

#[test]
fn world_replay_stop_remains_dispatchable_after_world_expiry() {
    use kinetra_core::*;
    let (mut stop, config, _) = world_replay_fixture(MotionAction::Stop);
    let i = stop
        .iter()
        .position(|(_, p)| matches!(p, ExecutionEventPayload::Dispatched { .. }))
        .expect("dispatch");
    stop.truncate(i + 1);
    let (at, ExecutionEventPayload::Dispatched { dispatched_at, .. }) =
        stop.last_mut().expect("dispatch")
    else {
        panic!("dispatch")
    };
    *at = 9;
    *dispatched_at = time(9);
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, world_log(&stop).iter(), None, config)
            .expect("Stop after exclusive World expiry remains finite-permit scoped")
            .phase(),
        ReplayPhase::Dispatched
    );
}

#[test]
fn world_replay_admission_check_can_follow_request_but_must_precede_activation() {
    let (mut payloads, config, _) = world_replay_fixture(world_movement());
    let check = payloads.remove(3);
    let i = payloads
        .iter()
        .position(|(_, p)| matches!(p, ExecutionEventPayload::PermitIssued { .. }))
        .expect("activation");
    payloads.insert(i, check);
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config)
            .expect("check after request and authority but before activation")
            .phase(),
        ReplayPhase::Observed
    );
    let mut late = payloads.clone();
    let check = late.remove(i);
    late.insert(i + 1, check);
    assert!(CausalReplay::replay_world(EXECUTION, world_log(&late).iter(), None, config).is_err());
    payloads.truncate(i + 1);
    let (at, ExecutionEventPayload::WorldMotionChecked { check, .. }) =
        payloads.last_mut().expect("check")
    else {
        panic!("check")
    };
    *at = 4;
    *check = kinetra_core::WorldMotionCheck::evaluate(
        check.intent(),
        check.stage(),
        check.control_frame(),
        check.minimum_confidence(),
        check.current_revision(),
        check.current_entity(),
        time(4),
    );
    assert_eq!(
        CausalReplay::replay_world(EXECUTION, world_log(&payloads).iter(), None, config)
            .expect("later local check preserves original intake timestamp")
            .phase(),
        ReplayPhase::IntentPermitted
    );
}
