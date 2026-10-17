use super::*;

pub(super) fn clock<const N: usize>(samples: [Timestamp; N]) -> impl FnMut() -> Timestamp {
    let mut samples = samples.into_iter();
    move || {
        samples
            .next()
            .expect("only the declared stage samples are allowed")
    }
}

fn admitted(intent: MotionIntent, uses: u32) -> MotionExecutionOrchestrator {
    let mut execution = orchestrator(EventId::from_u128(1));
    execution
        .begin(
            request(intent),
            authority(true),
            &snapshot(1_000),
            admission(uses),
        )
        .expect("admission");
    execution
}

fn moving() -> MotionIntent {
    MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    }
}

fn observed<const N: usize>(
    execution: &mut MotionExecutionOrchestrator,
    device: &mut TestDevice,
    state: &StateSnapshot<PlanarPose>,
    deadline: u64,
    samples: [Timestamp; N],
) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
    execution.dispatch_observed(
        ACTION,
        FALLBACK_ACTION,
        state,
        MotionPolicyDeadline::new(time(deadline)),
        time(30),
        device,
        clock(samples),
    )
}

fn replay(execution: &MotionExecutionOrchestrator) {
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("causal stage evidence");
}

#[test]
fn observed_stages_bind_separate_samples_and_complete_stop_replay() {
    let mut execution = admitted(MotionIntent::Stop, 3);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_clock = Some(Ok(time(56)));
    let result = observed(
        &mut execution,
        &mut device,
        &snapshot(1_000),
        700,
        [time(41), time(47), time(53)],
    )
    .expect("observed stop");
    assert!(matches!(result, MotionStepOutcome::Advanced(ack) if ack.dispatched_at() == time(56)));
    for (kind, at) in [
        (ExecutionEventKind::PolicyProduced, 41),
        (ExecutionEventKind::CommandAllowed, 47),
        (ExecutionEventKind::PermitUsed, 53),
        (ExecutionEventKind::Dispatched, 56),
    ] {
        let event = execution
            .events()
            .find(|event| event.kind() == kind)
            .expect("stage event");
        assert_eq!(event.recorded_at(), time(at));
        assert_eq!(event.evidence_at(), time(at));
    }
    execution
        .observe_observed(&device, clock([time(58), time(65)]))
        .expect("actual observation recording");
    execution
        .verify(verification_timing())
        .expect("verified stop");
    replay(&execution);
}

#[test]
fn fixed_and_observed_clocks_share_the_same_stage_evidence() {
    let mut fixed = admitted(MotionIntent::Stop, 3);
    let mut observed_execution = admitted(MotionIntent::Stop, 3);
    let mut fixed_device = TestDevice::healthy(stationary_observation(MAP));
    let mut observed_device = TestDevice::healthy(stationary_observation(MAP));
    observed_device.dispatch_clock = Some(Ok(time(55)));
    fixed
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            &mut fixed_device,
        )
        .expect("fixed path");
    observed(
        &mut observed_execution,
        &mut observed_device,
        &snapshot(1_000),
        700,
        [time(40), time(45), time(50)],
    )
    .expect("observed path");
    assert_eq!(
        fixed.events().collect::<Vec<_>>(),
        observed_execution.events().collect::<Vec<_>>()
    );
}

#[test]
fn command_checks_freshness_at_its_sample_not_policy_entry() {
    let mut execution = admitted(moving(), 3);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_clock = Some(Ok(time(48)));
    observed(
        &mut execution,
        &mut device,
        &snapshot(44),
        700,
        [time(40), time(45), time(46), time(47)],
    )
    .expect("stale command falls back");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::CommandInterrupted { finding, .. } if finding.evaluation().evaluated_at() == time(45))));
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::PermitUsed { evidence, .. } if evidence.used_at() == time(47))));
    replay(&execution);
}

#[test]
fn deadline_rechecked_before_safety_and_before_permit_only_dispatches_stop() {
    for before_permit in [false, true] {
        let mut execution = admitted(moving(), 3);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        device.dispatch_clock = Some(Ok(time(55)));
        if before_permit {
            observed(
                &mut execution,
                &mut device,
                &snapshot(1_000),
                50,
                [time(40), time(45), time(50), time(51), time(52)],
            )
            .expect("permit boundary deadline");
        } else {
            observed(
                &mut execution,
                &mut device,
                &snapshot(1_000),
                50,
                [time(40), time(50), time(51), time(52)],
            )
            .expect("safety boundary deadline");
        }
        assert_eq!(device.last_action, Some(MotionAction::Stop));
        assert_eq!(device.dispatch_count, 1);
        assert!(execution.events().any(|event| matches!(event.payload(),
            ExecutionEventPayload::DeadlineExceeded { detected_at, .. } if detected_at == time(50))));
        let uses: Vec<_> = execution
            .events()
            .filter_map(|event| match event.payload() {
                ExecutionEventPayload::PermitUsed { evidence, .. } => Some(evidence.action_id()),
                _ => None,
            })
            .collect();
        assert_eq!(uses, vec![FALLBACK_ACTION]);
        execution.observe(&device, time(60)).expect("observed stop");
        execution
            .verify(verification_timing())
            .expect("verified deadline stop");
        replay(&execution);
    }
}

#[test]
fn session_expiry_during_policy_preempts_the_simultaneous_policy_deadline() {
    let mut execution = admitted(moving(), 3);
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(805),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    ));
    device.dispatch_clock = Some(Ok(time(803)));
    observed(
        &mut execution,
        &mut device,
        &snapshot(1_000),
        700,
        [time(40), time(800), time(801), time(802)],
    )
    .expect("watchdog stop");
    assert!(
        execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::WatchdogExpired)
    );
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::DeadlineExceeded)
    );
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    execution
        .observe(&device, time(806))
        .expect("observed stop");
    execution
        .verify(MotionVerificationTiming::new(time(807), time(808)).expect("timing"))
        .expect("verified session stop");
    replay(&execution);
}

#[test]
fn fallback_resamples_reserved_use_and_rejects_its_expiry_before_hal() {
    let mut execution = admitted(moving(), 3);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = observed(
        &mut execution,
        &mut device,
        &snapshot(1_000),
        45,
        [time(40), time(45), time(46), time(900)],
    )
    .expect("fallback expiry receipt");
    assert!(matches!(outcome, MotionStepOutcome::Terminated(receipt)
    if receipt.termination() == ExecutionTermination::Failed {
        stage: ExecutionStage::Permit, reason: ExecutionFailureReason::FallbackUnavailable, occurred_at: time(900),
    }));
    assert_eq!(device.dispatch_count, 0);
    assert_eq!(device.clock_samples.get(), 0);
    replay(&execution);
}

#[test]
fn clock_faults_at_each_stage_terminalize_without_hal_or_retry() {
    for stage in 0..3 {
        for foreign in [false, true] {
            let mut execution = admitted(moving(), 3);
            let mut device = TestDevice::healthy(stationary_observation(MAP));
            let bad = if foreign {
                watchdog_time(100)
            } else {
                time(29)
            };
            let samples = match stage {
                0 => [bad, bad, bad],
                1 => [time(40), bad, bad],
                _ => [time(40), time(45), bad],
            };
            let result = observed(&mut execution, &mut device, &snapshot(1_000), 700, samples)
                .expect("clock fault is terminal");
            assert!(matches!(result, MotionStepOutcome::Terminated(_)));
            assert_eq!(execution.phase(), MotionExecutionPhase::Terminal);
            assert_eq!(device.dispatch_count, 0);
            assert_eq!(device.clock_samples.get(), 0);
            assert!(observed(&mut execution, &mut device, &snapshot(1_000), 700, []).is_err());
            replay(&execution);
        }
    }
}

#[test]
fn fallback_clock_fault_cannot_resume_an_unrecorded_stop() {
    for samples in [
        [time(40), time(45), time(44), time(44)],
        [time(40), time(45), time(46), watchdog_time(47)],
    ] {
        let mut execution = admitted(moving(), 3);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        assert!(matches!(
            observed(&mut execution, &mut device, &snapshot(1_000), 45, samples)
                .expect("fallback clock failure"),
            MotionStepOutcome::Terminated(_)
        ));
        assert_eq!(device.dispatch_count, 0);
        replay(&execution);
    }
}

#[test]
fn reserve_stop_samples_its_own_safety_and_use_after_normal_evaluation() {
    let mut execution = admitted(moving(), 1);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    observed(
        &mut execution,
        &mut device,
        &snapshot(1_000),
        700,
        [time(40), time(45), time(50), time(51), time(52)],
    )
    .expect("reserved stop");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::PermitUsed { evidence, remaining_uses: 0 }
            if evidence.used_at() == time(52) && evidence.command_evaluation().evaluated_at() == time(51))));
    replay(&execution);
}

#[test]
fn recorder_failure_prevents_sampling_later_stages() {
    let mut execution = admitted(moving(), 3);
    execution.event_ids_exhausted = true;
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert!(
        observed(
            &mut execution,
            &mut device,
            &snapshot(1_000),
            700,
            [time(40)]
        )
        .is_err()
    );
    assert_eq!(execution.phase(), MotionExecutionPhase::RecordingFailed);
    assert_eq!(device.dispatch_count, 0);
}

fn owner() -> MotionControlLoop<TestDevice> {
    MotionControlLoop::new(
        admitted(moving(), 4),
        MotionSupervisor::new(
            time(30),
            MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("cadence"),
        )
        .expect("supervisor"),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("single actuator owner")
}

fn tick(at: u64) -> MotionSupervisorTick {
    MotionSupervisorTick::new(time(at), FALLBACK_ACTION, fallback_timing(at), None)
}

#[test]
fn observed_control_keeps_actual_event_floor_without_extending_cadence() {
    let mut control = owner();
    control
        .cycle_with_observed_dispatch(
            tick(40),
            ACTION,
            policy_deadline(),
            &snapshot(1_000),
            clock([time(150), time(151), time(152)]),
        )
        .expect("observed control dispatch");
    assert_eq!(control.supervisor().last_tick_at(), time(40));
    assert_eq!(control.last_local_event_at(), Some(time(152)));
    assert!(control.heartbeat(SESSION, time(151), time(900)).is_err());
    let outcome = control
        .cycle_with_observed_dispatch(
            tick(153),
            ACTION,
            policy_deadline(),
            &snapshot(1_000),
            clock([time(154), time(155)]),
        )
        .expect("supervisor overrun preempts wrong phase");
    assert!(matches!(
        outcome,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::DeadlineExceeded,
            ..
        })
    ));
    assert_eq!(control.last_local_event_at(), Some(time(155)));
    let (execution, _, device) = control.into_parts();
    assert_eq!(device.dispatch_count, 2);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    replay(&execution);
}

#[test]
fn supervisor_emergency_samples_only_stop_stages_and_preempts_normal_policy() {
    let mut control = owner();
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
        .cycle_with_observed_dispatch(
            emergency,
            ACTION,
            policy_deadline(),
            &snapshot(1_000),
            clock([time(41), time(42)]),
        )
        .expect("emergency priority");
    assert!(matches!(
        outcome,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::EmergencyStop,
            ..
        })
    ));
    let (execution, _, device) = control.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(
        !execution
            .events()
            .any(|event| event.kind() == ExecutionEventKind::PolicyProduced)
    );
    assert!(execution.events().any(|event| matches!(event.payload(),
        ExecutionEventPayload::PermitUsed { evidence, .. } if evidence.used_at() == time(42))));
    replay(&execution);
}

#[test]
fn observed_entry_rejects_cross_clock_lease_before_sampling_or_dispatch() {
    let mut execution = orchestrator(EventId::from_u128(1));
    let lease = SessionLease::new(SESSION, watchdog_time(0), watchdog_time(800)).expect("lease");
    execution
        .begin(
            request(moving()),
            authority(true),
            &snapshot(1_000),
            MotionAdmissionConfig::new_with_lease_check(
                time(20),
                admission(3).permit_validity(),
                OrphanBehavior::ControlledStop,
                lease,
                watchdog_time(20),
            ),
        )
        .expect("separate source clock admission");
    let count = execution.event_count();
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert_eq!(
        observed(&mut execution, &mut device, &snapshot(1_000), 700, []),
        Err(MotionExecutionError::ExternalWatchdogCheckRequired)
    );
    assert_eq!(execution.event_count(), count);
    assert_eq!(device.dispatch_count, 0);
}

#[test]
fn replay_does_not_extend_midcycle_policy_triggers_past_commit_or_inside_stop() {
    for inside_stop in [false, true] {
        let mut execution = admitted(moving(), 3);
        let mut device = TestDevice::healthy(stationary_observation(MAP));
        if inside_stop {
            observed(
                &mut execution,
                &mut device,
                &snapshot(1_000),
                50,
                [time(40), time(50), time(51), time(52)],
            )
            .expect("stop prefix");
        } else {
            observed(
                &mut execution,
                &mut device,
                &snapshot(1_000),
                700,
                [time(40), time(45), time(50)],
            )
            .expect("normal prefix");
        }
        let mut events: Vec<_> = execution.events().copied().collect();
        let index = events
            .iter()
            .position(|event| {
                event.kind()
                    == if inside_stop {
                        ExecutionEventKind::PermitUsed
                    } else {
                        ExecutionEventKind::Dispatched
                    }
            })
            .expect("replace next stage");
        let next = events[index];
        events.truncate(index);
        events.push(
            ExecutionEvent::new(
                next.event_id(),
                next.episode_id(),
                next.execution_id(),
                next.sequence(),
                next.recorded_at(),
                ExecutionEventPayload::DeadlineExceeded {
                    stage: ExecutionStage::Policy,
                    deadline_at: time(50),
                    detected_at: next.recorded_at(),
                },
            )
            .expect("locally valid forged trigger"),
        );
        assert!(matches!(
            CausalReplay::replay(EXECUTION, &events, None),
            Err(ReplayError::InvalidTransition {
                event: ExecutionEventKind::DeadlineExceeded,
                ..
            })
        ));
    }
}
