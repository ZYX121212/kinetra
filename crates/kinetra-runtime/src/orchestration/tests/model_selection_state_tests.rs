use super::*;

fn updated(version: u64, observed: u64, until: u64, x: f64) -> StateSnapshot<PlanarPose> {
    StateSnapshot::new(
        pose(MAP, x),
        StateVersion::new(version),
        SOURCE,
        time(observed),
        time(until),
    )
    .expect("coherent state snapshot")
}

fn failed(input: &MotionModelInput) -> MotionModelReceipt {
    MotionModelReceipt::new(
        *input,
        ModelInferenceOutcome::BackendFailed {
            failure: ModelBackendFailure::new(ModelBackendFailureCode::Inference),
            failed_at: time(38),
        },
    )
}

fn dispatch(
    execution: &mut MotionExecutionOrchestrator,
    receipt: &MotionModelReceipt,
    state: &StateSnapshot<PlanarPose>,
    timing: MotionCycleTiming,
    device: &mut TestDevice,
) -> MotionStepOutcome<DeviceDispatchAck> {
    execution
        .dispatch_model(
            model_descriptor(),
            receipt,
            ACTION,
            FALLBACK_ACTION,
            state,
            policy_deadline(),
            timing,
            device,
        )
        .expect("typed dispatch outcome")
}

fn assert_rule_motion(execution: &MotionExecutionOrchestrator, device: &TestDevice, speed: f64) {
    assert_eq!(device.dispatch_count, 1);
    assert!(
        matches!(device.last_action, Some(MotionAction::ApplyVelocity { velocity })
        if (velocity.x_meters_per_second() - speed).abs() < 1.0e-12)
    );
    assert!(!execution.events().any(|event| matches!(
        event.kind(),
        ExecutionEventKind::FallbackStarted | ExecutionEventKind::ModelPolicySelected
    )));
    let events: Vec<_> = execution.events().copied().collect();
    let replay = CausalReplay::replay_with_deployment_history(
        EXECUTION,
        &events,
        None,
        events[0].episode_id(),
        &deployment_history(34),
        1,
    )
    .expect("rule evidence replays");
    assert_eq!(replay.selections_validated(), 0);
}

#[test]
fn selection_view_rereads_fresh_unchanged_state_without_retiming_observation() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let original = input.state_lineage().expect("request view");
    let current = fallback_state_lineage(&input, &snapshot(100), time(40))
        .expect("fresh selection view")
        .expect("one field");
    assert_eq!(original.at(), time(35));
    assert_eq!(current.at(), time(40));
    assert_eq!(current.fields(), original.fields());
    assert_eq!(input.state_lineage(), Some(original));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &failed(&input),
        &snapshot(100),
        cycle(),
        &mut device,
    );
    assert_rule_motion(&execution, &device, 1.0);
}

#[test]
fn newer_owned_state_drives_rule_instead_of_reusing_old_model_action() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let receipt = eligible_receipt(
        &input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(input, MotionAction::Stop, time(38)).expect("old model action"),
        ),
    );
    let state = updated(2, 36, 120, 0.25);
    let current = fallback_state_lineage(&input, &state, time(40))
        .expect("new state")
        .expect("view");
    let [field] = current.fields();
    assert_eq!(
        field.field_id(),
        input.state_lineage().expect("request view").fields()[0].field_id()
    );
    assert_eq!(field.version(), StateVersion::new(2));
    assert_eq!(field.observed_at(), time(36));
    assert_eq!(field.valid_until(), time(120));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(&mut execution, &receipt, &state, cycle(), &mut device);
    assert_rule_motion(&execution, &device, 0.75);
    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::ModelInferenceRejected {
            reason: ModelInferenceRejectionReason::LineageMismatch(ModelLineageField::StateVersion),
            ..
        }
    )));
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::PolicyProduced { state_version, .. } if state_version == StateVersion::new(2))));
}

#[test]
fn expired_request_state_does_not_prevent_rule_using_a_new_fresh_observation() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let state = updated(2, 105, 200, 0.5);
    let timing =
        MotionCycleTiming::new(time(110), time(115), time(120), time(125)).expect("timing");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(&mut execution, &failed(&input), &state, timing, &mut device);
    assert_rule_motion(&execution, &device, 0.5);
    assert_eq!(input.state_valid_until(), time(100));
}

#[test]
fn same_version_cannot_change_value_observation_or_freshness_deadline() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    for state in [
        updated(1, 0, 100, 0.25),
        updated(1, 1, 100, 0.0),
        updated(1, 0, 101, 0.0),
        updated(1, 0, 99, 0.0),
    ] {
        assert_eq!(
            fallback_state_lineage(&input, &state, time(40)),
            Err(MoveToPolicyError::StateLineageMismatch)
        );
    }
}

#[test]
fn ambiguous_same_version_state_stops_instead_of_evaluating_motion_on_changed_value() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &failed(&input),
        &updated(1, 0, 100, 0.25),
        cycle(),
        &mut device,
    );
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::PolicyProduced)
    );
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("safe stop evidence");
}

#[test]
fn newer_version_cannot_backdate_its_observation() {
    let original = updated(1, 10, 100, 0.0);
    let input = MotionModelInput::new_with_lineage(
        InferenceId::from_u128(34),
        model_descriptor(),
        EXECUTION,
        INTENT,
        MotionIntent::MoveTo {
            target: pose(MAP, 1.0),
        },
        &original,
        time(35),
        time(39),
        StateViewLineage::new(
            time(35),
            [StateFieldLineage::new(
                StateFieldId::from_u128(90),
                SOURCE,
                original.version(),
                original.observed_at(),
                original.valid_until(),
            )],
        ),
    )
    .expect("request with later source observation");
    assert_eq!(
        fallback_state_lineage(&input, &updated(2, 9, 120, 0.25), time(40)),
        Err(MoveToPolicyError::StateLineageMismatch)
    );
}

#[test]
fn view_cannot_change_owner_regress_version_or_use_future_or_foreign_state() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let foreign_owner = StateSnapshot::new(
        pose(MAP, 0.25),
        StateVersion::new(2),
        StateSourceId::from_u128(999),
        time(36),
        time(120),
    )
    .expect("other owner");
    let foreign_clock = StateSnapshot::new(
        pose(MAP, 0.25),
        StateVersion::new(2),
        SOURCE,
        watchdog_time(36),
        watchdog_time(120),
    )
    .expect("other clock");
    for state in [
        foreign_owner,
        foreign_clock,
        updated(0, 0, 100, 0.0),
        updated(2, 41, 120, 0.25),
    ] {
        assert_eq!(
            fallback_state_lineage(&input, &state, time(40)),
            Err(MoveToPolicyError::StateLineageMismatch)
        );
    }
    for at in [time(34), watchdog_time(40), time(100)] {
        assert_eq!(
            fallback_state_lineage(&input, &snapshot(100), at),
            Err(MoveToPolicyError::StateLineageMismatch)
        );
    }
}

#[test]
fn stale_selection_state_still_enters_verified_stop_path() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let timing =
        MotionCycleTiming::new(time(100), time(105), time(110), time(115)).expect("timing");
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(120),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    ));
    dispatch(
        &mut execution,
        &failed(&input),
        &snapshot(100),
        timing,
        &mut device,
    );
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::FallbackStarted {
            trigger: FallbackTrigger::PolicyFailure,
            ..
        }
    )));
    execution
        .observe(&device, time(125))
        .expect("observed stop");
    execution
        .verify(MotionVerificationTiming::new(time(130), time(135)).expect("timing"))
        .expect("verified failure stop");
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("stop replay");
}

#[test]
fn forged_receipt_cannot_replace_the_expected_field_identity_for_rule_fallback() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let state = snapshot(100);
    let replacement = StateViewLineage::new(
        time(35),
        [StateFieldLineage::new(
            StateFieldId::from_u128(999),
            SOURCE,
            state.version(),
            state.observed_at(),
            state.valid_until(),
        )],
    );
    let forged = MotionModelInput::new_with_lineage(
        input.inference_id(),
        model_descriptor(),
        EXECUTION,
        INTENT,
        input.intent(),
        &state,
        input.requested_at(),
        input.deadline(),
        replacement,
    )
    .expect("internally coherent other field");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &failed(&forged),
        &state,
        cycle(),
        &mut device,
    );
    assert_rule_motion(&execution, &device, 1.0);
    let view = fallback_state_lineage(&input, &state, time(40))
        .expect("expected mapping")
        .expect("view");
    assert_eq!(view.fields()[0].field_id(), StateFieldId::from_u128(90));
}

#[test]
fn replay_allows_rule_version_advance_but_not_owner_or_policy_substitution() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &failed(&input),
        &updated(2, 36, 120, 0.25),
        cycle(),
        &mut device,
    );
    let original: Vec<_> = execution.events().copied().collect();
    for (source, version, policy_id) in [
        (SOURCE, StateVersion::new(0), POLICY),
        (StateSourceId::from_u128(999), StateVersion::new(2), POLICY),
        (SOURCE, StateVersion::new(2), LEARNED_POLICY),
    ] {
        let mut events = original.clone();
        let event = events
            .iter_mut()
            .find(|event| event.kind() == ExecutionEventKind::PolicyProduced)
            .expect("rule output");
        *event = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            event.recorded_at(),
            ExecutionEventPayload::PolicyProduced {
                action_id: ACTION,
                policy_id,
                produced_at: time(40),
                state_source: source,
                state_version: version,
            },
        )
        .expect("locally coherent forged policy event");
        assert!(matches!(
            CausalReplay::replay(EXECUTION, &events, None),
            Err(ReplayError::ModelEvidence(
                crate::ModelReplayViolation::PolicyJoinMismatch
            ))
        ));
    }
}

#[test]
fn replay_still_rejects_a_learned_policy_on_a_newer_state_version() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let receipt = eligible_receipt(
        &input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(input, MotionAction::Stop, time(38)).expect("learned action"),
        ),
    );
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &receipt,
        &snapshot(100),
        cycle(),
        &mut device,
    );
    let mut events: Vec<_> = execution.events().copied().collect();
    let event = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PolicyProduced)
        .expect("learned policy output");
    *event = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        ExecutionEventPayload::PolicyProduced {
            action_id: ACTION,
            policy_id: LEARNED_POLICY,
            produced_at: time(40),
            state_source: SOURCE,
            state_version: StateVersion::new(2),
        },
    )
    .expect("locally coherent forged event");
    assert!(matches!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::ModelEvidence(
            crate::ModelReplayViolation::PolicyJoinMismatch
        ))
    ));
}

#[test]
fn replay_rejects_a_forged_state_expiry_even_after_backend_failure() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let receipt = failed(&input);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &receipt,
        &snapshot(100),
        cycle(),
        &mut device,
    );
    let mut events: Vec<_> = execution.events().copied().collect();
    let event = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceRejected)
        .expect("backend rejection");
    *event = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        ExecutionEventPayload::ModelInferenceRejected {
            receipt,
            reason: ModelInferenceRejectionReason::StateExpired,
            rejected_at: time(40),
        },
    )
    .expect("locally coherent forged event");
    assert!(matches!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::ModelEvidence(
            crate::ModelReplayViolation::RejectionReasonMismatch
        ))
    ));
}

#[test]
fn unavailable_or_mismatched_completion_falls_back_to_rule_with_replayable_reason() {
    for invalid_id in [false, true] {
        let mut execution = admitted_model_execution();
        let input = request_input(&mut execution);
        let output_input = if invalid_id {
            MotionModelInput::new(
                InferenceId::from_u128(999),
                model_descriptor(),
                EXECUTION,
                INTENT,
                input.intent(),
                &snapshot(100),
                time(35),
                time(39),
            )
            .expect("other inference")
        } else {
            input
        };
        let outcome = ModelInferenceOutcome::Completed(
            MotionModelOutput::new(output_input, MotionAction::Stop, time(38))
                .expect("typed output"),
        );
        let receipt = if invalid_id {
            eligible_receipt(&input, outcome)
        } else {
            MotionModelReceipt::new(input, outcome)
        };
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        dispatch(
            &mut execution,
            &receipt,
            &snapshot(100),
            cycle(),
            &mut device,
        );
        assert_rule_motion(&execution, &device, 1.0);
        let expected = if invalid_id {
            ModelInferenceRejectionReason::LineageMismatch(ModelLineageField::Inference)
        } else {
            ModelInferenceRejectionReason::ModelUnavailable
        };
        assert!(execution.events().any(|event| matches!(event.payload(),
            ExecutionEventPayload::ModelInferenceRejected { reason, .. } if reason == expected)));
    }
}

#[test]
fn replay_cannot_claim_a_valid_completed_model_was_unavailable() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let valid = eligible_receipt(
        &input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(input, MotionAction::Stop, time(38)).expect("eligible output"),
        ),
    );
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    dispatch(
        &mut execution,
        &failed(&input),
        &snapshot(100),
        cycle(),
        &mut device,
    );
    let mut events: Vec<_> = execution.events().copied().collect();
    let event = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceRejected)
        .expect("rejection");
    *event = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        ExecutionEventPayload::ModelInferenceRejected {
            receipt: valid,
            reason: ModelInferenceRejectionReason::ModelUnavailable,
            rejected_at: time(40),
        },
    )
    .expect("locally coherent forged reason");
    assert!(matches!(
        CausalReplay::replay(EXECUTION, &events, None),
        Err(ReplayError::ModelEvidence(
            crate::ModelReplayViolation::RejectionReasonMismatch
        ))
    ));
}
