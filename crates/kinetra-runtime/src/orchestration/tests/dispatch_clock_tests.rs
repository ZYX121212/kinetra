use super::*;

fn admitted(fallback: bool) -> MotionExecutionOrchestrator {
    let mut execution = orchestrator(EventId::from_u128(1));
    let intent = if fallback {
        // One remaining permit use forces the normal move into its stop reserve.
        MotionIntent::MoveTo {
            target: pose(MAP, 1.0),
        }
    } else {
        MotionIntent::Stop
    };
    execution
        .begin(
            request(intent),
            authority(true),
            &snapshot(1_000),
            admission(1),
        )
        .expect("admitted execution");
    execution
}

fn run(
    execution: &mut MotionExecutionOrchestrator,
    device: &mut TestDevice,
) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
    execution.dispatch(
        ACTION,
        FALLBACK_ACTION,
        &snapshot(1_000),
        policy_deadline(),
        cycle(),
        device,
    )
}

fn replay(execution: &MotionExecutionOrchestrator) {
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("dispatch-clock evidence replays");
}

fn assert_failure(
    outcome: MotionStepOutcome<DeviceDispatchAck>,
    stage: ExecutionStage,
    reason: ExecutionFailureReason,
    occurred_at: Timestamp,
) {
    assert!(matches!(outcome, MotionStepOutcome::Terminated(receipt)
    if receipt.termination() == ExecutionTermination::Failed {
        stage, reason, occurred_at,
    }));
}

#[test]
fn test_adapter_sample_binds_normal_and_reserved_stop_ack_and_replay() {
    for fallback in [false, true] {
        let mut execution = admitted(fallback);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        device.dispatch_clock = Some(Ok(time(56)));
        let outcome = run(&mut execution, &mut device).expect("sample follows lower bound");
        assert!(matches!(outcome, MotionStepOutcome::Advanced(ack)
            if ack.dispatched_at() == time(56) && ack.acknowledged_at() == time(56)));
        assert_eq!(device.clock_samples.get(), 1);
        assert_eq!(device.dispatch_count, 1);
        assert_eq!(device.last_action, Some(MotionAction::Stop));
        let event = execution
            .events()
            .find(|event| event.kind() == ExecutionEventKind::Dispatched)
            .expect("physical dispatch event");
        assert_eq!(event.recorded_at(), time(56));
        assert_eq!(event.evidence_at(), time(56));
        execution
            .observe(&device, time(60))
            .expect("observation follows sampled ACK");
        execution
            .verify(verification_timing())
            .expect("verified stop");
        replay(&execution);
    }
}

#[test]
fn test_exclusive_expiry_at_sample_prevents_normal_and_fallback_device_calls() {
    for fallback in [false, true] {
        for at in [900, 901] {
            let mut execution = admitted(fallback);
            let mut device = TestDevice::healthy(stationary_observation(MAP));
            device.dispatch_clock = Some(Ok(time(at)));
            let outcome = run(&mut execution, &mut device).expect("expiry is a terminal outcome");
            assert_failure(
                outcome,
                ExecutionStage::Permit,
                if fallback {
                    ExecutionFailureReason::FallbackUnavailable
                } else {
                    ExecutionFailureReason::PermitInvalid
                },
                time(at),
            );
            assert_eq!(device.clock_samples.get(), 1);
            assert_eq!(device.dispatch_count, 0);
            assert_eq!(execution.phase(), MotionExecutionPhase::Terminal);
            assert!(
                execution
                    .events()
                    .all(|event| event.kind() != ExecutionEventKind::Dispatched)
            );
            replay(&execution);
        }
    }
}

#[test]
fn test_last_instant_before_expiry_still_authorizes_the_device() {
    let mut execution = admitted(false);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_clock = Some(Ok(time(899)));
    assert!(
        matches!(run(&mut execution, &mut device).expect("inside half-open permit"),
        MotionStepOutcome::Advanced(ack) if ack.dispatched_at() == time(899))
    );
    assert_eq!(device.dispatch_count, 1);
    replay(&execution);
}

#[test]
fn test_faulty_clocks_terminalize_without_clamping_retiming_or_refunding_use() {
    for fallback in [false, true] {
        for sample in [
            Ok(time(49)),
            Ok(time(54)),
            Ok(watchdog_time(56)),
            Err(TestDeviceError::Dispatch),
        ] {
            let mut execution = admitted(fallback);
            let mut device = TestDevice::healthy(stationary_observation(MAP));
            device.dispatch_clock = Some(sample);
            let outcome = run(&mut execution, &mut device).expect("clock fault is terminal");
            assert_failure(
                outcome,
                ExecutionStage::Dispatch,
                if fallback {
                    ExecutionFailureReason::FallbackUnavailable
                } else {
                    ExecutionFailureReason::DeviceFailed
                },
                time(50),
            );
            assert_eq!(device.clock_samples.get(), 1);
            assert_eq!(device.dispatch_count, 0);
            assert!(execution.events().any(|event| matches!(
                event.payload(),
                ExecutionEventPayload::PermitUsed {
                    remaining_uses: 0,
                    ..
                }
            )));
            device.dispatch_clock = Some(Ok(time(56)));
            assert!(matches!(
                run(&mut execution, &mut device),
                Err(MotionExecutionError::InvalidPhase { .. })
            ));
            assert_eq!(device.clock_samples.get(), 1);
            replay(&execution);
        }
    }
}

#[test]
fn test_recording_failure_before_permit_use_does_not_sample_or_dispatch() {
    let mut execution = admitted(false);
    execution.next_event_id = u128::MAX - 1;
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert!(run(&mut execution, &mut device).is_err());
    assert_eq!(execution.phase(), MotionExecutionPhase::RecordingFailed);
    assert_eq!(device.clock_samples.get(), 0);
    assert_eq!(device.dispatch_count, 0);
}

#[test]
fn test_dispatch_failure_uses_sampled_time_without_success_event() {
    for fallback in [false, true] {
        let mut execution = admitted(fallback);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        device.dispatch_clock = Some(Ok(time(56)));
        device.dispatch_fails = true;
        assert_failure(
            run(&mut execution, &mut device).expect("device failure receipt"),
            ExecutionStage::Dispatch,
            if fallback {
                ExecutionFailureReason::FallbackUnavailable
            } else {
                ExecutionFailureReason::DeviceFailed
            },
            time(56),
        );
        assert_eq!(device.clock_samples.get(), 1);
        assert!(
            execution
                .events()
                .all(|event| event.kind() != ExecutionEventKind::Dispatched)
        );
        replay(&execution);
    }
}

#[test]
fn test_ack_cannot_substitute_original_requested_time_for_sample() {
    for fallback in [false, true] {
        let mut execution = admitted(fallback);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        device.dispatch_clock = Some(Ok(time(56)));
        device.acknowledged_dispatch = Some(time(55));
        assert_failure(
            run(&mut execution, &mut device).expect("mismatched ACK receipt"),
            ExecutionStage::Acknowledgement,
            if fallback {
                ExecutionFailureReason::FallbackUnavailable
            } else {
                ExecutionFailureReason::AcknowledgementMissing
            },
            time(56),
        );
        assert_eq!(device.dispatch_count, 1);
        assert!(
            execution
                .events()
                .all(|event| event.kind() != ExecutionEventKind::Acknowledged)
        );
        replay(&execution);
    }
}

#[test]
fn test_control_loop_keeps_sampled_boundary_without_feeding_cadence() {
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_clock = Some(Ok(time(150)));
    let supervisor = MotionSupervisor::new(
        time(30),
        MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("bounded cadence"),
    )
    .expect("supervisor");
    let mut execution = orchestrator(EventId::from_u128(1));
    execution
        .begin(
            request(MotionIntent::Stop),
            authority(true),
            &snapshot(1_000),
            admission(3),
        )
        .expect("reserve permits for supervisor fallback");
    let mut owner = MotionControlLoop::new(execution, supervisor, device).expect("single owner");
    let tick = |at| MotionSupervisorTick::new(time(at), FALLBACK_ACTION, fallback_timing(at), None);
    owner
        .cycle(
            MotionControlCycle::new(
                tick(40),
                MotionControlOperation::Dispatch {
                    action_id: ACTION,
                    policy_deadline: policy_deadline(),
                    timing: cycle(),
                },
            ),
            &snapshot(1_000),
        )
        .expect("sampled dispatch");
    assert!(owner.heartbeat(SESSION, time(149), time(800)).is_err());
    // The next tick is past the original 40 + 100 deadline. It must preempt
    // verification with fallback, even though dispatch was sampled at 150.
    let outcome = owner
        .cycle(
            MotionControlCycle::new(
                tick(151),
                MotionControlOperation::Verify {
                    timing: verification_timing(),
                },
            ),
            &snapshot(1_000),
        )
        .expect("cadence preempts invalid operation");
    assert!(matches!(outcome, MotionStepOutcome::Terminated(_)));
    let (execution, _, device) = owner.into_parts();
    assert_eq!(device.clock_samples.get(), 2);
    assert_eq!(device.dispatch_count, 1); // fallback's fixed sample is now too early
    assert!(execution.events().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::DeadlineExceeded {
            stage: ExecutionStage::Supervisor,
            ..
        }
    )));
    replay(&execution);
}
