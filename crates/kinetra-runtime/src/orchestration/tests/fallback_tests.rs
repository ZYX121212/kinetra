use super::*;

use crate::ReplayError;
use kinetra_core::{EmergencyStopLatch, ExecutionEvent};

#[test]
fn test_fallback_dispatch_failure_is_explicit_terminal_evidence() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_fails = true;
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(50),
            policy_deadline(),
            MotionCycleTiming::new(time(40), time(51), time(52), time(53))
                .expect("test cycle timing is ordered"),
            &mut device,
        )
        .expect("fallback dispatch failure is a terminal domain outcome");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Dispatch,
                reason: ExecutionFailureReason::FallbackUnavailable,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("fallback dispatch failure history replays");
}

#[test]
fn test_moving_fallback_observation_reports_fallback_failure() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let moving = MotionObservation::new(
        DEVICE,
        time(60),
        pose(MAP, 0.25),
        PlanarVelocity::new(BODY, 0.25, 0.0, 0.0).expect("velocity is finite"),
    );
    let mut device = TestDevice::healthy(moving);
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(50),
            policy_deadline(),
            MotionCycleTiming::new(time(40), time(51), time(52), time(53))
                .expect("test cycle timing is ordered"),
            &mut device,
        )
        .expect("fallback is dispatched");
    orchestrator
        .observe(&device, time(60))
        .expect("fallback state is observed");
    let outcome = orchestrator
        .verify(verification_timing())
        .expect("moving fallback result is terminal evidence");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Verification,
                reason: ExecutionFailureReason::FallbackFailed,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("fallback mismatch history replays");
}

#[test]
fn test_exact_policy_deadline_dispatches_verified_fallback() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            MotionPolicyDeadline::new(time(45)),
            MotionCycleTiming::new(time(45), time(45), time(50), time(55))
                .expect("deadline fallback timing is coherent"),
            &mut device,
        )
        .expect("deadline miss is a fallback domain outcome");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            kinetra_core::ExecutionEventPayload::DeadlineExceeded {
                stage: ExecutionStage::Policy,
                deadline_at,
                detected_at,
            } if deadline_at == time(45) && detected_at == time(45)
        )
    }));
    orchestrator
        .observe(&device, time(60))
        .expect("fallback state is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("fallback result is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("missed deadline cannot complete"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Policy,
            reason: ExecutionFailureReason::DeadlineExceeded,
            occurred_at,
        } if occurred_at == time(45)
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("deadline fallback history replays");
}

#[test]
fn test_replay_rejects_deadline_outside_recorded_permit_window() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            MotionPolicyDeadline::new(time(45)),
            MotionCycleTiming::new(time(45), time(45), time(50), time(55))
                .expect("deadline fallback timing is coherent"),
            &mut device,
        )
        .expect("deadline fallback dispatches");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let deadline_event = events
        .iter_mut()
        .find(|event| event.kind() == kinetra_core::ExecutionEventKind::DeadlineExceeded)
        .expect("runtime records deadline evidence");
    *deadline_event = ExecutionEvent::new(
        deadline_event.event_id(),
        deadline_event.episode_id(),
        deadline_event.execution_id(),
        deadline_event.sequence(),
        deadline_event.recorded_at(),
        kinetra_core::ExecutionEventPayload::DeadlineExceeded {
            stage: ExecutionStage::Policy,
            deadline_at: time(29),
            detected_at: time(45),
        },
    )
    .expect("tampered event remains locally time-coherent");

    assert!(matches!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::InvalidPolicyDeadline { .. })
    ));
}

#[test]
fn test_policy_output_before_deadline_remains_normal_action() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(2),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            MotionPolicyDeadline::new(time(45)),
            MotionCycleTiming::new(time(44), time(45), time(50), time(55))
                .expect("normal timing is coherent"),
            &mut device,
        )
        .expect("policy output before deadline dispatches normally");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert!(matches!(
        device.last_action,
        Some(MotionAction::ApplyVelocity { .. })
    ));
    assert!(
        !orchestrator
            .events()
            .any(|event| event.kind() == kinetra_core::ExecutionEventKind::DeadlineExceeded)
    );
}

#[test]
fn test_policy_deadline_must_leave_fallback_window_inside_permit() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(2),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            MotionPolicyDeadline::new(time(900)),
            cycle(),
            &mut device,
        ),
        Err(MotionExecutionError::PolicyDeadline(
            MotionPolicyDeadlineError::OutsidePermit { .. }
        ))
    ));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);
    assert_eq!(device.last_action, None);
    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            MotionPolicyDeadline::new(Timestamp::from_nanos(
                ClockDomain::simulation(1).expect("clock identity is non-zero"),
                700
            )),
            cycle(),
            &mut device,
        ),
        Err(MotionExecutionError::PolicyDeadline(
            MotionPolicyDeadlineError::ClockMismatch { .. }
        ))
    ));
}

#[test]
fn test_emergency_stop_latch_dispatches_and_verifies_fallback() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let rule_id = SafetyRuleId::from_u128(18);
    let latch = EmergencyStopLatch::new(rule_id, time(35));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .trigger_emergency_stop(
            latch,
            FALLBACK_ACTION,
            &snapshot(100),
            fallback_timing(40),
            &mut device,
        )
        .expect("latched emergency stop enters fallback");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    orchestrator
        .observe(&device, time(60))
        .expect("emergency fallback state is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("emergency fallback is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("emergency stop cannot complete normally"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { finding, .. }
            if finding.reason() == SafetyReason::EmergencyStop
                && finding.rule_id() == rule_id
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("emergency-stop fallback history replays");
}

#[test]
fn test_recording_degradation_dispatches_verified_fallback_and_replays() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .trigger_recording_degraded(
            time(40),
            FALLBACK_ACTION,
            &snapshot(100),
            fallback_timing(40),
            &mut device,
        )
        .expect("recording pressure enters fallback");

    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            kinetra_core::ExecutionEventPayload::RecordingDegraded { detected_at }
                if detected_at == time(40)
        )
    }));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            kinetra_core::ExecutionEventPayload::FallbackStarted {
                trigger: FallbackTrigger::RecordingDegraded,
                ..
            }
        )
    }));
    orchestrator
        .observe(&device, time(60))
        .expect("fallback state is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("recording fallback is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("recording failure cannot complete normally"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Recording,
            reason: ExecutionFailureReason::RecordingDegraded,
            occurred_at,
        } if occurred_at == time(40)
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("recording-degradation fallback history replays");
}

#[test]
fn test_emergency_stop_detection_cannot_predate_latch() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    assert!(matches!(
        orchestrator.trigger_emergency_stop(
            EmergencyStopLatch::new(SafetyRuleId::from_u128(18), time(50)),
            FALLBACK_ACTION,
            &snapshot(100),
            fallback_timing(40),
            &mut device,
        ),
        Err(MotionExecutionError::InvalidTiming(MotionTimingError {
            relation: MotionTimingRelation::EmergencyStopDetectionAfterLatch,
            ..
        }))
    ));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);
    assert_eq!(device.last_action, None);
}

#[test]
fn test_emergency_stop_preempts_action_awaiting_observation() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(2),
        )
        .expect("move request is admitted");
    let observation = MotionObservation::new(
        DEVICE,
        time(75),
        pose(MAP, 0.1),
        PlanarVelocity::stationary(BODY),
    );
    let mut device = TestDevice::healthy(observation);
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("ordinary motion dispatches");
    assert_eq!(
        orchestrator.phase(),
        MotionExecutionPhase::AwaitingObservation
    );
    orchestrator
        .trigger_emergency_stop(
            EmergencyStopLatch::new(SafetyRuleId::from_u128(18), time(56)),
            FALLBACK_ACTION,
            &snapshot(100),
            MotionFallbackTiming::new(time(60), time(60), time(65), time(70))
                .expect("preemption timing is coherent"),
            &mut device,
        )
        .expect("emergency stop preempts pending observation");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    orchestrator
        .observe(&device, time(75))
        .expect("fallback observation replaces ordinary pending observation");
    let receipt = match orchestrator
        .verify(
            MotionVerificationTiming::new(time(80), time(85))
                .expect("verification timing is coherent"),
        )
        .expect("preempting fallback verifies")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("emergency preemption cannot complete"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { finding, .. }
            if finding.reason() == SafetyReason::EmergencyStop
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("preempted acknowledgement history replays");
}
