use super::*;

fn control() -> MotionControlLoop<TestDevice> {
    let cadence = MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("cadence");
    MotionControlLoop::new(
        admitted_model_execution(),
        MotionSupervisor::new(time(30), cadence).expect("supervisor"),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("exclusive control owner")
}

fn tick(at: u64) -> MotionSupervisorTick {
    MotionSupervisorTick::new(time(at), FALLBACK_ACTION, fallback_timing(at), None)
}

fn dispatch_cycle() -> MotionControlCycle {
    MotionControlCycle::new(
        tick(40),
        MotionControlOperation::Dispatch {
            action_id: ACTION,
            policy_deadline: policy_deadline(),
            timing: cycle(),
        },
    )
}

fn request(control: &mut MotionControlLoop<TestDevice>) -> kinetra_core::MotionModelInput {
    let state = snapshot(100);
    let lineage = StateViewLineage::new(
        time(35),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            state.source(),
            state.version(),
            state.observed_at(),
            state.valid_until(),
        )],
    );
    control
        .request_model_inference(
            InferenceId::from_u128(34),
            &model_descriptor(),
            &state,
            time(35),
            time(39),
            Some(lineage),
        )
        .expect("bound request")
}

fn receipt(input: &kinetra_core::MotionModelInput) -> MotionModelReceipt {
    eligible_receipt(
        input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(
                *input,
                MotionAction::ApplyVelocity {
                    velocity: PlanarVelocity::new(BODY, 5.0, 0.0, 0.0).expect("finite candidate"),
                },
                time(38),
            )
            .expect("on-time output"),
        ),
    )
}

fn replay(control: &MotionControlLoop<TestDevice>) {
    CausalReplay::replay(
        EXECUTION,
        control.orchestrator().events(),
        control.orchestrator().event_loss(),
    )
    .expect("causal model/control prefix");
}

#[test]
fn request_preserves_lineage_without_feeding_cadence_or_touching_device() {
    let mut control = control();
    let input = request(&mut control);
    assert!(input.state_lineage().is_some());
    assert_eq!(control.supervisor().last_tick_at(), time(30));
    assert_eq!(control.last_local_event_at(), Some(time(35)));
    assert!(matches!(
        control.request_model_inference(
            InferenceId::from_u128(35),
            &model_descriptor(),
            &snapshot(100),
            time(36),
            time(40),
            None
        ),
        Err(MotionControlLoopError::Orchestration(
            MotionExecutionError::ModelInferencePending
        ))
    ));
    assert!(
        matches!(control.request_model_inference(InferenceId::from_u128(35), &model_descriptor(),
        &snapshot(100), time(34), time(38), None), Err(MotionControlLoopError::Timing(error))
        if error.relation() == MotionControlTimingRelation::ModelRequestAfterPreviousLocalEvent)
    );
    let (_, supervisor, device) = control.into_parts();
    assert_eq!(supervisor.last_tick_at(), time(30));
    assert_eq!(device.dispatch_count, 0);
}

#[test]
fn newer_state_selects_live_rule_for_available_or_locally_abandoned_model_result() {
    use crate::{RobotStateStore, StateFieldDescriptor, StateViewPolicy};

    for available in [false, true] {
        let mut control = control();
        let field = StateFieldId::from_u128(90);
        let mut store = RobotStateStore::<PlanarPose, 1>::new().expect("bounded state store");
        store
            .register(StateFieldDescriptor::new(field, SOURCE))
            .expect("one owner");
        store.publish(field, snapshot(100)).expect("initial state");
        let input = {
            let view = store
                .read_view(StateViewPolicy::new([field], time(35)).expect("view policy"))
                .expect("fresh request view");
            let state = view.read(0).expect("pose field");
            control
                .request_model_inference(
                    InferenceId::from_u128(34),
                    &model_descriptor(),
                    state.snapshot(),
                    time(35),
                    time(39),
                    Some(view.lineage().expect("exact provenance")),
                )
                .expect("request from state store")
        };
        let current = StateSnapshot::new(
            pose(MAP, 0.25),
            StateVersion::new(2),
            SOURCE,
            time(36),
            time(120),
        )
        .expect("new owner observation");
        store
            .publish(field, current)
            .expect("owned state advances while model runs");
        let view = store
            .read_view(StateViewPolicy::new([field], time(40)).expect("view policy"))
            .expect("fresh selection view");
        let current = view.read(0).expect("current pose");
        let outcome = if available {
            control.cycle_with_model_result(
                dispatch_cycle(),
                &model_descriptor(),
                &receipt(&input),
                current.snapshot(),
            )
        } else {
            control.cycle_without_model_result(
                dispatch_cycle(),
                &model_descriptor(),
                current.snapshot(),
            )
        }
        .expect("nonblocking rule selection");
        assert!(matches!(
            outcome,
            MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorHealthy { .. })
        ));
        assert_eq!(control.supervisor().last_tick_at(), time(40));
        assert_eq!(control.last_local_event_at(), Some(time(55)));
        assert!(!control.orchestrator().events().any(|event| matches!(
            event.kind(),
            ExecutionEventKind::ModelPolicySelected | ExecutionEventKind::FallbackStarted
        )));
        replay(&control);
        let (_, _, device) = control.into_parts();
        assert_eq!(device.dispatch_count, 1);
        assert!(
            matches!(device.last_action, Some(MotionAction::ApplyVelocity { velocity })
            if (velocity.x_meters_per_second() - 0.75).abs() < 1.0e-12)
        );
    }
}

#[test]
fn available_model_result_passes_supervision_safety_permit_and_replay() {
    let mut control = control();
    let input = request(&mut control);
    let result = control
        .cycle_with_model_result(
            dispatch_cycle(),
            &model_descriptor(),
            &receipt(&input),
            &snapshot(100),
        )
        .expect("supervised model dispatch");
    assert!(matches!(
        result,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ActionDispatched(_),
            ..
        })
    ));
    let kinds: Vec<_> = control
        .orchestrator()
        .events()
        .map(|event| event.kind())
        .collect();
    assert!(kinds.contains(&ExecutionEventKind::ModelPolicySelected));
    assert!(kinds.contains(&ExecutionEventKind::CommandClamped));
    replay(&control);
    let events: Vec<_> = control.orchestrator().events().copied().collect();
    let linked = CausalReplay::replay_with_deployment_history(
        EXECUTION,
        &events,
        None,
        events[0].episode_id(),
        &deployment_history(34),
        1,
    )
    .expect("deployed model selection");
    assert_eq!(linked.selections_validated(), 1);
    let (_, _, device) = control.into_parts();
    assert_eq!(device.dispatch_count, 1);
    assert!(
        matches!(device.last_action, Some(MotionAction::ApplyVelocity { velocity })
        if (velocity.x_meters_per_second() - 1.0).abs() < f64::EPSILON)
    );
}

#[test]
fn unavailable_result_records_local_cancellation_and_dispatches_rule_without_waiting() {
    let mut control = control();
    let input = request(&mut control);
    control
        .cycle_without_model_result(dispatch_cycle(), &model_descriptor(), &snapshot(100))
        .expect("local rule fallback");
    assert!(control.orchestrator().events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::ModelInferenceRejected { receipt, reason: ModelInferenceRejectionReason::Cancelled, .. }
            if receipt.input() == input && matches!(receipt.outcome(), ModelInferenceOutcome::Cancelled { cancelled_at } if cancelled_at == time(40)))));
    assert!(
        !control
            .orchestrator()
            .events()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
    replay(&control);
    assert!(
        control
            .cycle_with_model_result(
                MotionControlCycle::new(
                    tick(60),
                    MotionControlOperation::Dispatch {
                        action_id: ACTION,
                        policy_deadline: policy_deadline(),
                        timing: MotionCycleTiming::new(time(60), time(61), time(62), time(63))
                            .expect("later cycle"),
                    }
                ),
                &model_descriptor(),
                &receipt(&input),
                &snapshot(100),
            )
            .is_err()
    );
    let (_, _, device) = control.into_parts();
    assert_eq!(device.dispatch_count, 1);
}

#[test]
fn emergency_stop_preempts_even_a_missing_pending_model_and_invalid_operation() {
    let mut control = control();
    let emergency = MotionSupervisorTick::new(
        time(40),
        FALLBACK_ACTION,
        fallback_timing(40),
        Some(kinetra_core::EmergencyStopLatch::new(
            SafetyRuleId::from_u128(99),
            time(35),
        )),
    );
    let outcome = control
        .cycle_without_model_result(
            MotionControlCycle::new(
                emergency,
                MotionControlOperation::Observe {
                    recorded_at: time(20),
                },
            ),
            &model_descriptor(),
            &snapshot(100),
        )
        .expect("safety supervisor preempts model contract");
    assert!(matches!(
        outcome,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::EmergencyStop,
            ..
        })
    ));
    let (_, _, device) = control.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn cancelled_execution_ignores_model_result_and_preserves_controlled_stop() {
    let mut control = control();
    let input = request(&mut control);
    let outcome = control
        .cycle_with_model_result(
            MotionControlCycle::new(
                tick(40),
                MotionControlOperation::Cancel {
                    reason: CancellationReason::CallerRequested,
                    occurred_at: time(40),
                },
            ),
            &model_descriptor(),
            &receipt(&input),
            &snapshot(100),
        )
        .expect("cancel priority");
    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert!(
        !control
            .orchestrator()
            .events()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
    replay(&control);
    let (_, _, device) = control.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn model_result_cannot_replace_observation_or_feed_cadence_after_dispatch() {
    let mut control = control();
    let input = request(&mut control);
    let receipt = receipt(&input);
    control
        .cycle_with_model_result(
            dispatch_cycle(),
            &model_descriptor(),
            &receipt,
            &snapshot(100),
        )
        .expect("dispatch");
    let previous_tick = control.supervisor().last_tick_at();
    let observation = MotionControlCycle::new(
        tick(60),
        MotionControlOperation::Observe {
            recorded_at: time(60),
        },
    );
    assert!(matches!(
        control.cycle_with_model_result(observation, &model_descriptor(), &receipt, &snapshot(100)),
        Err(MotionControlLoopError::ModelResultOperationMismatch(
            MotionControlOperationKind::Observe
        ))
    ));
    assert_eq!(control.supervisor().last_tick_at(), previous_tick);
    control
        .cycle(observation, &snapshot(100))
        .expect("ordinary observation remains available");
}

#[test]
fn missing_request_and_future_receipt_do_not_feed_cadence_or_dispatch() {
    let mut control = control();
    assert!(matches!(
        control.cycle_without_model_result(dispatch_cycle(), &model_descriptor(), &snapshot(100)),
        Err(MotionControlLoopError::Orchestration(
            MotionExecutionError::NoModelInferencePending
        ))
    ));
    assert_eq!(control.supervisor().last_tick_at(), time(30));
    let input = request(&mut control);
    let future = MotionModelReceipt::new(
        input,
        ModelInferenceOutcome::Cancelled {
            cancelled_at: time(41),
        },
    );
    assert!(
        control
            .cycle_with_model_result(
                dispatch_cycle(),
                &model_descriptor(),
                &future,
                &snapshot(100)
            )
            .is_err()
    );
    assert_eq!(control.supervisor().last_tick_at(), time(30));
    let (_, _, device) = control.into_parts();
    assert_eq!(device.dispatch_count, 0);
}

#[test]
fn request_rejects_foreign_clock_and_lineage_before_recording() {
    let mut control = control();
    let foreign = Timestamp::from_nanos(
        kinetra_core::ClockDomain::simulation(99).expect("foreign clock"),
        35,
    );
    let count = control.orchestrator().events().count();
    assert!(
        control
            .request_model_inference(
                InferenceId::from_u128(34),
                &model_descriptor(),
                &snapshot(100),
                foreign,
                foreign
                    .checked_add(Duration::from_nanos(4))
                    .expect("deadline"),
                None
            )
            .is_err()
    );
    let state = snapshot(100);
    let lineage = StateViewLineage::new(
        time(35),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            StateSourceId::from_u128(99),
            state.version(),
            state.observed_at(),
            state.valid_until(),
        )],
    );
    assert!(
        control
            .request_model_inference(
                InferenceId::from_u128(34),
                &model_descriptor(),
                &state,
                time(35),
                time(39),
                Some(lineage)
            )
            .is_err()
    );
    assert_eq!(control.orchestrator().events().count(), count);
    assert_eq!(control.supervisor().last_tick_at(), time(30));
}

#[test]
fn missing_result_before_deadline_is_cancellation_not_a_fabricated_timeout() {
    let mut control = control();
    let input = control
        .request_model_inference(
            InferenceId::from_u128(34),
            &model_descriptor(),
            &snapshot(100),
            time(35),
            time(50),
            None,
        )
        .expect("request still in its window");
    control
        .cycle_without_model_result(dispatch_cycle(), &model_descriptor(), &snapshot(100))
        .expect("local fallback without backend wait");
    assert!(control.orchestrator().events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::ModelInferenceRejected { receipt, reason: ModelInferenceRejectionReason::Cancelled, .. }
        if receipt.input() == input && receipt.occurred_at().as_nanos() < input.deadline().as_nanos())));
    replay(&control);
}

#[test]
fn substituted_fallback_descriptor_cannot_relabel_rule_dispatch_evidence() {
    let mut control = control();
    let input = request(&mut control);
    let original = model_descriptor();
    let wrong = ModelDescriptor::new(
        original.model_id(),
        original.revision(),
        original.artifact_digest(),
        original.backend_id(),
        original.policy_id(),
        original.maximum_input_bytes(),
        original.maximum_output_bytes(),
        original.policy_contract_revision(),
        original.latency(),
        original.requirements(),
        ModelFallback::new(PolicyId::from_u128(999)),
    )
    .expect("substituted descriptor");
    let count = control.orchestrator().events().count();
    assert!(matches!(
        control.cycle_with_model_result(dispatch_cycle(), &wrong, &receipt(&input), &snapshot(100)),
        Err(MotionControlLoopError::Orchestration(
            MotionExecutionError::ModelFallbackMismatch { .. }
        ))
    ));
    assert_eq!(control.orchestrator().events().count(), count);
    assert_eq!(control.supervisor().last_tick_at(), time(30));
    control
        .cycle_without_model_result(dispatch_cycle(), &original, &snapshot(100))
        .expect("real configured fallback");
    replay(&control);
    let (_, _, device) = control.into_parts();
    assert_eq!(device.dispatch_count, 1);
}
