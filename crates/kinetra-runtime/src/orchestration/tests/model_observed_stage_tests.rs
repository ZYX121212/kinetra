use super::super::observed_stage_tests::clock;
use super::*;

fn receipt(input: &MotionModelInput) -> MotionModelReceipt {
    eligible_receipt(
        input,
        ModelInferenceOutcome::Completed(
            MotionModelOutput::new(
                *input,
                MotionAction::ApplyVelocity {
                    velocity: PlanarVelocity::new(BODY, 5.0, 0.0, 0.0).expect("candidate"),
                },
                time(38),
            )
            .expect("completed inference"),
        ),
    )
}

#[test]
fn observed_model_selection_keeps_backend_time_and_samples_every_control_stage() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    execution
        .dispatch_model_observed(
            model_descriptor(),
            &receipt(&input),
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            time(35),
            &mut device,
            clock([time(41), time(47), time(53)]),
        )
        .expect("observed model path");
    let event = execution
        .events()
        .find(|event| event.kind() == ExecutionEventKind::ModelInferenceCompleted)
        .expect("retained model occurrence");
    assert_eq!(event.evidence_at(), time(38));
    assert_eq!(event.recorded_at(), time(41));
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::CommandClamped { finding, .. } if finding.evaluation().evaluated_at() == time(47))));
    assert!(
        matches!(device.last_action, Some(MotionAction::ApplyVelocity { velocity })
        if (velocity.x_meters_per_second() - 1.0).abs() < 1.0e-12)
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
    .expect("observed model joins deployed revision");
    assert_eq!(linked.selections_validated(), 1);
}

#[test]
fn model_action_cannot_use_state_that_expires_before_observed_command_safety() {
    let mut execution = admitted_model_execution();
    let input = request_input(&mut execution);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    execution
        .dispatch_model_observed(
            model_descriptor(),
            &receipt(&input),
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            time(35),
            &mut device,
            clock([time(41), time(100), time(101), time(102)]),
        )
        .expect("command expiry fallback");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("stopped learned action replay");
}

#[test]
fn observed_control_selects_available_model_or_abandons_for_current_rule_without_wait() {
    for available in [false, true] {
        let mut execution = admitted_model_execution();
        let input = request_input(&mut execution);
        let mut control = MotionControlLoop::new(
            execution,
            MotionSupervisor::new(
                time(35),
                MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("cadence"),
            )
            .expect("supervisor"),
            TestDevice::healthy(stationary_observation(MAP)),
        )
        .expect("single owner");
        let tick = MotionSupervisorTick::new(time(40), FALLBACK_ACTION, fallback_timing(40), None);
        let result = if available {
            control.cycle_with_observed_model_result(
                tick,
                ACTION,
                policy_deadline(),
                &model_descriptor(),
                &receipt(&input),
                &snapshot(100),
                clock([time(41), time(47), time(53)]),
            )
        } else {
            control.cycle_observed_without_model_result(
                tick,
                ACTION,
                policy_deadline(),
                &model_descriptor(),
                &snapshot(100),
                clock([time(41), time(47), time(53)]),
            )
        }
        .expect("observed control selection");
        assert!(matches!(
            result,
            MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorHealthy { .. })
        ));
        assert_eq!(control.supervisor().last_tick_at(), time(40));
        assert_eq!(control.last_local_event_at(), Some(time(53)));
        let (execution, _, device) = control.into_parts();
        assert_eq!(device.dispatch_count, 1);
        assert!(matches!(
            device.last_action,
            Some(MotionAction::ApplyVelocity { .. })
        ));
        assert_eq!(
            execution
                .events()
                .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected),
            available
        );
        CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
            .expect("observed control replay");
    }
}

#[test]
fn emergency_observed_model_cycle_preempts_missing_pending_request() {
    let mut control = MotionControlLoop::new(
        admitted_model_execution(),
        MotionSupervisor::new(
            time(30),
            MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("cadence"),
        )
        .expect("supervisor"),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("single owner");
    let tick = MotionSupervisorTick::new(
        time(40),
        FALLBACK_ACTION,
        fallback_timing(40),
        Some(kinetra_core::EmergencyStopLatch::new(
            SafetyRuleId::from_u128(99),
            time(35),
        )),
    );
    control
        .cycle_observed_without_model_result(
            tick,
            ACTION,
            policy_deadline(),
            &model_descriptor(),
            &snapshot(100),
            clock([time(41), time(42)]),
        )
        .expect("emergency before pending-model validation");
    let (execution, _, device) = control.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::ModelInferenceRequested)
    );
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("observed emergency replay");
}
