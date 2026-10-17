use super::*;

use kinetra_core::{EmergencyStopLatch, ExecutionEventKind, TimeError};

fn supervisor(started_at: u64) -> MotionSupervisor {
    let cadence = MotionSupervisorCadence::new(Duration::from_nanos(100))
        .expect("test supervisor cadence is non-zero");
    MotionSupervisor::new(time(started_at), cadence).expect("test supervisor can be armed")
}

fn supervisor_tick(checked_at: u64) -> MotionSupervisorTick {
    MotionSupervisorTick::new(
        time(checked_at),
        FALLBACK_ACTION,
        fallback_timing(checked_at),
        None,
    )
}

fn dispatch_operation() -> MotionControlOperation {
    MotionControlOperation::Dispatch {
        action_id: ACTION,
        policy_deadline: policy_deadline(),
        timing: cycle(),
    }
}

fn admitted_stop_loop() -> MotionControlLoop<TestDevice> {
    let mut execution = orchestrator(EventId::from_u128(1));
    admit_stop(&mut execution).expect("stop execution is admitted");
    MotionControlLoop::new(
        execution,
        supervisor(30),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("admitted execution can enter the local loop")
}

fn admitted_move_loop() -> MotionControlLoop<TestDevice> {
    let mut execution = orchestrator(EventId::from_u128(1));
    execution
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move execution is admitted");
    MotionControlLoop::new(
        execution,
        supervisor(30),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("admitted execution can enter the local loop")
}

fn advanced(outcome: MotionStepOutcome<MotionControlCycleStatus>) -> MotionControlCycleStatus {
    match outcome {
        MotionStepOutcome::Advanced(status) => status,
        MotionStepOutcome::Terminated(receipt) => {
            panic!("control-loop test terminated unexpectedly: {receipt:?}")
        }
    }
}

fn trigger_emergency_fallback(control_loop: &mut MotionControlLoop<TestDevice>) {
    let tick = MotionSupervisorTick::new(
        time(40),
        FALLBACK_ACTION,
        fallback_timing(40),
        Some(EmergencyStopLatch::new(
            SafetyRuleId::from_u128(99),
            time(35),
        )),
    );
    let status = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    tick,
                    MotionControlOperation::Observe {
                        recorded_at: time(20),
                    },
                ),
                &snapshot(100),
            )
            .expect("emergency stop preempts invalid normal operation"),
    );
    assert!(matches!(
        status,
        MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::EmergencyStop,
            ..
        }
    ));
}

#[test]
fn test_control_loop_rejects_execution_without_active_authority() {
    let result = MotionControlLoop::new(
        orchestrator(EventId::from_u128(1)),
        supervisor(30),
        TestDevice::healthy(stationary_observation(MAP)),
    );

    assert!(matches!(
        result,
        Err(MotionControlLoopError::InactivePhase(
            MotionExecutionPhase::Ready
        ))
    ));
}

#[test]
fn test_control_loop_rejects_supervisor_from_another_clock_domain() {
    let mut execution = orchestrator(EventId::from_u128(1));
    admit_stop(&mut execution).expect("stop execution is admitted");
    let cadence = MotionSupervisorCadence::new(Duration::from_nanos(100))
        .expect("test supervisor cadence is non-zero");
    let supervisor = MotionSupervisor::new(
        Timestamp::from_nanos(
            ClockDomain::simulation(1).expect("clock identity is non-zero"),
            30,
        ),
        cadence,
    )
    .expect("simulation supervisor can be armed independently");

    assert!(matches!(
        MotionControlLoop::new(
            execution,
            supervisor,
            TestDevice::healthy(stationary_observation(MAP)),
        ),
        Err(MotionControlLoopError::Timing(error))
            if error.relation()
                == MotionControlTimingRelation::SupervisorMatchesExecutionClock
                && matches!(error.time_error(), TimeError::ClockDomainMismatch { .. })
    ));
}

#[test]
fn test_control_loop_rejects_first_tick_before_admission_evidence() {
    let mut execution = orchestrator(EventId::from_u128(1));
    admit_stop(&mut execution).expect("stop execution is admitted");
    let mut control_loop = MotionControlLoop::new(
        execution,
        supervisor(0),
        TestDevice::healthy(stationary_observation(MAP)),
    )
    .expect("admitted execution enters control loop");

    assert_eq!(control_loop.last_local_event_at(), Some(time(30)));
    assert!(matches!(
        control_loop.cycle(
            MotionControlCycle::new(supervisor_tick(20), dispatch_operation()),
            &snapshot(100),
        ),
        Err(MotionControlLoopError::Timing(error))
            if error.relation() == MotionControlTimingRelation::TickAfterPreviousLocalEvent
    ));
    assert_eq!(control_loop.supervisor().last_tick_at(), time(0));
    assert_eq!(control_loop.supervisor().next_tick_deadline(), time(100));

    let status = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(supervisor_tick(40), dispatch_operation()),
                &snapshot(100),
            )
            .expect("causally ordered first cycle dispatches"),
    );
    assert!(matches!(
        status,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ActionDispatched(_),
            ..
        }
    ));
}

#[test]
fn test_cross_clock_dispatch_requires_and_consumes_external_watchdog_check() {
    let mut execution = orchestrator(EventId::from_u128(1));
    let validity = PermitValidity::new(
        time(30),
        time(900),
        PermitUseLimit::new(1).expect("test permit use is non-zero"),
    )
    .expect("test permit validity is coherent");
    let lease = SessionLease::new(SESSION, watchdog_time(0), watchdog_time(800))
        .expect("test watchdog lease is coherent");
    execution
        .begin(
            request(MotionIntent::Stop),
            authority(true),
            &snapshot(1_000),
            MotionAdmissionConfig::new_with_lease_check(
                time(20),
                validity,
                OrphanBehavior::ControlledStop,
                lease,
                watchdog_time(20),
            ),
        )
        .expect("cross-clock execution is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    assert_eq!(
        execution.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        ),
        Err(MotionExecutionError::ExternalWatchdogCheckRequired)
    );
    assert_eq!(device.last_action, None);

    let mut control_loop = MotionControlLoop::new(execution, supervisor(30), device)
        .expect("cross-clock execution enters the local control loop");
    let tick = MotionSupervisorTick::new_with_watchdog_check(
        time(40),
        watchdog_time(40),
        FALLBACK_ACTION,
        fallback_timing(40),
        None,
    );
    let status = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(tick, dispatch_operation()),
                &snapshot(100),
            )
            .expect("source-clock watchdog clearance permits exactly this dispatch cycle"),
    );

    assert!(matches!(
        status,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ActionDispatched(_),
            session_valid_until,
            ..
        } if session_valid_until == watchdog_time(800)
    ));
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn test_control_loop_completes_dispatch_observe_verify_and_retains_receipt() {
    let mut control_loop = admitted_stop_loop();
    let dispatch = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(supervisor_tick(40), dispatch_operation()),
                &snapshot(100),
            )
            .expect("healthy dispatch cycle advances"),
    );
    assert!(matches!(
        dispatch,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ActionDispatched(_),
            next_tick_deadline,
            session_valid_until,
        } if next_tick_deadline == time(140) && session_valid_until == time(800)
    ));

    let observation = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    supervisor_tick(60),
                    MotionControlOperation::Observe {
                        recorded_at: time(65),
                    },
                ),
                &snapshot(100),
            )
            .expect("healthy observation cycle advances"),
    );
    assert!(matches!(
        observation,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ObservationRecorded(
                MotionObservationProgress::ReadyToVerify(_)
            ),
            ..
        }
    ));

    let verification = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    supervisor_tick(70),
                    MotionControlOperation::Verify {
                        timing: verification_timing(),
                    },
                ),
                &snapshot(100),
            )
            .expect("healthy verification cycle advances"),
    );
    assert!(matches!(
        verification,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::ExecutionVerified {
                conclusion: VerificationConclusion::Verified,
            },
            ..
        }
    ));
    assert_eq!(control_loop.phase(), MotionExecutionPhase::Completed);
    assert_eq!(
        control_loop
            .orchestrator()
            .completed_receipt()
            .expect("completed loop retains its receipt")
            .conclusion(),
        VerificationConclusion::Verified
    );
    CausalReplay::replay(
        EXECUTION,
        control_loop.orchestrator().events(),
        control_loop.orchestrator().event_loss(),
    )
    .expect("control-loop event history replays");
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn test_control_loop_requires_operation_matching_runtime_phase() {
    let mut control_loop = admitted_stop_loop();
    let result = control_loop.cycle(
        MotionControlCycle::new(
            supervisor_tick(40),
            MotionControlOperation::Observe {
                recorded_at: time(45),
            },
        ),
        &snapshot(100),
    );

    assert_eq!(
        result,
        Err(MotionControlLoopError::OperationPhaseMismatch {
            phase: MotionExecutionPhase::Active,
            expected: MotionControlOperationKind::Dispatch,
            actual: MotionControlOperationKind::Observe,
        })
    );
    assert_eq!(control_loop.supervisor().last_tick_at(), time(30));
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, None);
}

#[test]
fn test_invalid_operations_cannot_feed_supervisor_cadence() {
    let mut control_loop = admitted_move_loop();
    for checked_at in [40, 100] {
        assert!(matches!(
            control_loop.cycle(
                MotionControlCycle::new(
                    supervisor_tick(checked_at),
                    MotionControlOperation::Observe {
                        recorded_at: time(checked_at + 1),
                    },
                ),
                &snapshot(200),
            ),
            Err(MotionControlLoopError::OperationPhaseMismatch { .. })
        ));
        assert_eq!(control_loop.supervisor().last_tick_at(), time(30));
        assert_eq!(control_loop.supervisor().next_tick_deadline(), time(130));
    }

    let status = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    supervisor_tick(131),
                    MotionControlOperation::Observe {
                        recorded_at: time(132),
                    },
                ),
                &snapshot(200),
            )
            .expect("original cadence deadline preempts another invalid operation"),
    );
    assert!(matches!(
        status,
        MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::DeadlineExceeded,
            ..
        }
    ));
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn test_orchestration_error_does_not_commit_supervisor_cadence() {
    let mut control_loop = admitted_move_loop();
    let result = control_loop.cycle(
        MotionControlCycle::new(
            supervisor_tick(40),
            MotionControlOperation::Dispatch {
                action_id: ACTION,
                policy_deadline: MotionPolicyDeadline::new(time(900)),
                timing: cycle(),
            },
        ),
        &snapshot(100),
    );

    assert!(matches!(
        result,
        Err(MotionControlLoopError::Orchestration(_))
    ));
    assert_eq!(control_loop.phase(), MotionExecutionPhase::Active);
    assert_eq!(control_loop.supervisor().last_tick_at(), time(30));
    assert_eq!(control_loop.supervisor().next_tick_deadline(), time(130));
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, None);
}

#[test]
fn test_control_loop_rejects_operation_that_predates_healthy_tick() {
    let mut control_loop = admitted_stop_loop();
    let result = control_loop.cycle(
        MotionControlCycle::new(supervisor_tick(41), dispatch_operation()),
        &snapshot(100),
    );

    assert!(matches!(
        result,
        Err(MotionControlLoopError::Timing(error))
            if error.relation() == MotionControlTimingRelation::OperationAfterTick
    ));
    assert_eq!(control_loop.supervisor().last_tick_at(), time(30));
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, None);
}

#[test]
fn test_control_loop_rejects_tick_before_previous_device_acknowledgement() {
    let mut control_loop = admitted_stop_loop();
    advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(supervisor_tick(40), dispatch_operation()),
                &snapshot(100),
            )
            .expect("first cycle dispatches"),
    );
    let result = control_loop.cycle(
        MotionControlCycle::new(
            supervisor_tick(50),
            MotionControlOperation::Observe {
                recorded_at: time(60),
            },
        ),
        &snapshot(100),
    );

    assert!(matches!(
        result,
        Err(MotionControlLoopError::Timing(error))
            if error.relation() == MotionControlTimingRelation::TickAfterPreviousLocalEvent
    ));
    assert_eq!(
        control_loop.phase(),
        MotionExecutionPhase::AwaitingObservation
    );
}

#[test]
fn test_supervisor_fallback_preempts_wrong_phase_operation_in_control_loop() {
    let mut control_loop = admitted_move_loop();
    trigger_emergency_fallback(&mut control_loop);
    assert!(
        control_loop
            .orchestrator()
            .events()
            .any(|event| event.kind() == ExecutionEventKind::EmergencyStopLatched)
    );
    let (_execution, _supervisor, device) = control_loop.into_parts();
    assert_eq!(device.last_action, Some(MotionAction::Stop));
}

#[test]
fn test_control_loop_recovers_fallback_without_redispatching_stop() {
    let mut control_loop = admitted_move_loop();
    trigger_emergency_fallback(&mut control_loop);
    let observation = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    MotionSupervisorTick::new(
                        time(60),
                        FALLBACK_ACTION,
                        fallback_timing(60),
                        Some(EmergencyStopLatch::new(
                            SafetyRuleId::from_u128(100),
                            time(58),
                        )),
                    ),
                    MotionControlOperation::Observe {
                        recorded_at: time(65),
                    },
                ),
                &snapshot(100),
            )
            .expect("on-time fallback recovery observes the stop"),
    );
    assert!(matches!(
        observation,
        MotionControlCycleStatus::FallbackRecovery {
            progress: MotionControlProgress::ObservationRecorded(
                MotionObservationProgress::ReadyToVerify(_)
            ),
            next_tick_deadline,
        } if next_tick_deadline == time(160)
    ));

    let receipt = match control_loop
        .cycle(
            MotionControlCycle::new(
                supervisor_tick(70),
                MotionControlOperation::Verify {
                    timing: verification_timing(),
                },
            ),
            &snapshot(100),
        )
        .expect("on-time fallback recovery verifies the stop")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("emergency fallback must terminate execution"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { .. }
    ));
    assert_eq!(
        control_loop
            .orchestrator()
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        1
    );
    assert_eq!(
        control_loop
            .orchestrator()
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::EmergencyStopLatched)
            .count(),
        2
    );
    CausalReplay::replay(
        EXECUTION,
        control_loop.orchestrator().events(),
        control_loop.orchestrator().event_loss(),
    )
    .expect("single-dispatch fallback recovery history replays");
}

#[test]
fn test_invalid_recovery_operation_keeps_new_estop_time_as_local_anchor() {
    let mut control_loop = admitted_move_loop();
    trigger_emergency_fallback(&mut control_loop);
    let new_latch = EmergencyStopLatch::new(SafetyRuleId::from_u128(100), time(58));
    let tick = MotionSupervisorTick::new(
        time(60),
        FALLBACK_ACTION,
        fallback_timing(60),
        Some(new_latch),
    );

    assert!(matches!(
        control_loop.cycle(
            MotionControlCycle::new(tick, dispatch_operation()),
            &snapshot(100),
        ),
        Err(MotionControlLoopError::OperationPhaseMismatch { .. })
    ));
    assert_eq!(control_loop.supervisor().last_tick_at(), time(40));
    assert_eq!(control_loop.supervisor().next_tick_deadline(), time(140));
    assert_eq!(control_loop.last_local_event_at(), Some(time(60)));
    assert_eq!(
        control_loop
            .orchestrator()
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::EmergencyStopLatched)
            .count(),
        2
    );

    assert!(matches!(
        control_loop.cycle(
            MotionControlCycle::new(
                supervisor_tick(59),
                MotionControlOperation::Observe {
                    recorded_at: time(65),
                },
            ),
            &snapshot(100),
        ),
        Err(MotionControlLoopError::Timing(error))
            if error.relation() == MotionControlTimingRelation::TickAfterPreviousLocalEvent
    ));
    assert_eq!(control_loop.supervisor().last_tick_at(), time(40));
}

#[test]
fn test_control_loop_fails_closed_when_fallback_recovery_misses_cadence() {
    let mut control_loop = admitted_move_loop();
    trigger_emergency_fallback(&mut control_loop);
    let receipt = match control_loop
        .cycle(
            MotionControlCycle::new(
                supervisor_tick(141),
                MotionControlOperation::Observe {
                    recorded_at: time(145),
                },
            ),
            &snapshot(200),
        )
        .expect("late fallback recovery becomes terminal evidence")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("late recovery cannot continue"),
    };

    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::DeadlineExceeded,
            ..
        }
    ));
    assert_eq!(
        control_loop
            .orchestrator()
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        1
    );
    CausalReplay::replay(
        EXECUTION,
        control_loop.orchestrator().events(),
        control_loop.orchestrator().event_loss(),
    )
    .expect("late recovery terminal history replays without a second dispatch");
}
