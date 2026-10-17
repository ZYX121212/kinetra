use super::*;

fn deferred_events() -> (kinetra_core::MotionModelInput, Vec<ExecutionEvent>) {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let output = MotionModelOutput::new(input, MotionAction::Stop, time(38)).expect("output");
    let receipt = eligible_receipt(&input, ModelInferenceOutcome::Completed(output));
    execution
        .heartbeat(SESSION, time(39), time(850))
        .expect("interleaved heartbeat");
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
        .expect("receipt collected after the heartbeat still selects safely");
    (input, execution.events().copied().collect())
}

fn replace_payload(event: &mut ExecutionEvent, payload: &ExecutionEventPayload) {
    *event = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        *payload,
    )
    .expect("locally ordered forged fixture");
}

#[test]
fn asynchronous_completion_preserves_occurrence_but_records_at_collection() {
    let (_, events) = deferred_events();
    let completion = events
        .iter()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceCompleted)
        .expect("completed inference");
    assert_eq!(completion.evidence_at(), time(38));
    assert_eq!(completion.recorded_at(), time(40));
    let summary = CausalReplay::replay_with_deployment_history(
        EXECUTION,
        &events,
        None,
        EPISODE,
        &deployment_history(34),
        1,
    )
    .expect("deferred completion joins its active deployment");
    assert_eq!(summary.selections_validated(), 1);
}

#[test]
fn model_completion_still_cannot_predate_its_exact_request() {
    let (input, mut events) = deferred_events();
    let earlier = kinetra_core::MotionModelInput::new(
        input.inference_id(),
        model_descriptor(),
        input.execution_id(),
        input.intent_id(),
        input.intent(),
        &snapshot(100),
        time(33),
        time(39),
    )
    .expect("another earlier request using a reused identity");
    let forged = eligible_receipt(
        &input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(earlier, MotionAction::Stop, time(34)).expect("earlier output"),
        ),
    );
    let completion = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceCompleted)
        .expect("completion");
    replace_payload(
        completion,
        &ExecutionEventPayload::ModelInferenceCompleted { receipt: forged },
    );
    assert_eq!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::InvalidEvidenceTime(TimeError::BeforeStart {
            start_nanos: 35,
            end_nanos: 34
        }))
    );
}

#[test]
fn late_collection_does_not_allow_completion_at_the_exclusive_deadline() {
    let (input, mut events) = deferred_events();
    let expired = eligible_receipt(
        &input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(input, MotionAction::Stop, input.deadline())
                .expect("late output"),
        ),
    );
    let completion = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceCompleted)
        .expect("completion");
    replace_payload(
        completion,
        &ExecutionEventPayload::ModelInferenceCompleted { receipt: expired },
    );
    assert_eq!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::ModelEvidence(
            crate::ModelReplayViolation::CompletionOutcomeMismatch
        ))
    );
}

#[test]
fn deferred_completion_does_not_rewind_the_later_selection_floor() {
    let (input, mut events) = deferred_events();
    let selection = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
        .expect("selection");
    replace_payload(
        selection,
        &ExecutionEventPayload::ModelPolicySelected {
            selection: ModelPolicySelection::new(
                ACTION,
                input.inference_id(),
                input.policy_id(),
                input.state_source(),
                input.state_version(),
                time(38),
            ),
        },
    );
    assert_eq!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::InvalidEvidenceTime(TimeError::BeforeStart {
            start_nanos: 39,
            end_nanos: 38
        }))
    );
}
