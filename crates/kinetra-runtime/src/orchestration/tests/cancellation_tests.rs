use super::*;

use crate::ReplayError;
use kinetra_core::{
    CancellationDisposition, EmergencyStopLatch, ExecutionEvent, ExecutionEventKind,
    ExecutionEventPayload,
};

fn moving_observation(observed_at: u64) -> MotionObservation {
    MotionObservation::new(
        DEVICE,
        time(observed_at),
        pose(MAP, 0.1),
        PlanarVelocity::new(BODY, 0.25, 0.0, 0.0).expect("test velocity is finite"),
    )
}

fn stationary_observation_at(observed_at: u64) -> MotionObservation {
    MotionObservation::new(
        DEVICE,
        time(observed_at),
        pose(MAP, 0.1),
        PlanarVelocity::stationary(BODY),
    )
}

fn admit_move(orchestrator: &mut MotionExecutionOrchestrator, uses: u32) {
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(100),
            admission(uses),
        )
        .expect("move execution is admitted");
}

#[test]
fn test_active_cancellation_dispatches_stop_without_assuming_device_quiescence() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let status = match orchestrator
        .cancel(
            cancellation_request(CancellationReason::SessionEnded, 35),
            &snapshot(100),
            &mut device,
        )
        .expect("active cancellation dispatches controlled stop")
    {
        MotionStepOutcome::Advanced(status) => status,
        MotionStepOutcome::Terminated(_) => {
            panic!("active cancellation cannot assume the device is stationary")
        }
    };

    assert!(matches!(
        status,
        MotionCancellationStatus::FallbackDispatched(_)
    ));
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::CancellationRequested {
                disposition: CancellationDisposition::ControlledStop,
                ..
            }
        )
    }));
    orchestrator
        .observe(&device, time(65))
        .expect("cancellation stop is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("cancellation stop is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("verified cancellation must terminate"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            ..
        }
    ));
    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        ),
        Err(MotionExecutionError::InvalidPhase {
            actual: MotionExecutionPhase::Terminal,
            ..
        })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("cancellation history replays");
}

#[test]
fn test_cancellation_fallback_at_permit_expiry_fails_before_hal() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    let outcome = orchestrator
        .cancel(
            cancellation_request(CancellationReason::SessionEnded, 885),
            &snapshot(100),
            &mut device,
        )
        .expect("expired fallback dispatch is a terminal domain outcome");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::FallbackUnavailable,
                occurred_at,
            } if occurred_at == time(900))
    ));
    assert_eq!(device.dispatch_count, 0);
    assert!(
        orchestrator
            .events()
            .any(|event| event.kind() == ExecutionEventKind::PermitUsed)
    );
    assert!(
        !orchestrator
            .events()
            .any(|event| event.kind() == ExecutionEventKind::Dispatched)
    );
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("expired fallback evidence replays");
}

#[test]
fn test_cancellation_cannot_move_event_time_backwards() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    assert!(matches!(
        orchestrator.cancel(
            cancellation_request(CancellationReason::CallerRequested, 29),
            &snapshot(100),
            &mut device,
        ),
        Err(MotionExecutionError::InvalidTiming(MotionTimingError {
            relation: MotionTimingRelation::EventAfterPrevious,
            ..
        }))
    ));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);
}

#[test]
fn test_cancelling_active_motion_dispatches_and_verifies_physical_stop() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_move(&mut orchestrator, 2);
    let mut device = TestDevice::healthy(moving_observation(60));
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
    orchestrator
        .observe(&device, time(60))
        .expect("moving observation returns execution to active");
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);

    let status = match orchestrator
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 65),
            &snapshot(100),
            &mut device,
        )
        .expect("active motion cancellation dispatches controlled stop")
    {
        MotionStepOutcome::Advanced(status) => status,
        MotionStepOutcome::Terminated(_) => panic!("possible motion cannot cancel immediately"),
    };
    assert!(matches!(
        status,
        MotionCancellationStatus::FallbackDispatched(_)
    ));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert_eq!(device.dispatch_count, 2);

    device.observation = stationary_observation_at(85);
    orchestrator
        .observe(&device, time(85))
        .expect("controlled stop is observed");
    let receipt = match orchestrator
        .verify(
            MotionVerificationTiming::new(time(90), time(95))
                .expect("cancellation verification timing is coherent"),
        )
        .expect("controlled stop is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("verified cancellation must terminate"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            occurred_at,
        } if occurred_at == time(65)
    ));
    assert_eq!(
        orchestrator
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::PermitUsed)
            .count(),
        2
    );
    assert_eq!(
        orchestrator
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        1
    );
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::CancellationRequested {
                disposition: CancellationDisposition::ControlledStop,
                ..
            }
        )
    }));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("physical cancellation history replays");
}

#[test]
fn test_cancelling_dispatched_stop_adopts_it_without_reusing_permit() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop execution is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("ordinary stop dispatches");

    let status = match orchestrator
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 60),
            &snapshot(100),
            &mut device,
        )
        .expect("existing stop is adopted")
    {
        MotionStepOutcome::Advanced(status) => status,
        MotionStepOutcome::Terminated(_) => panic!("dispatched stop still requires verification"),
    };
    assert_eq!(
        status,
        MotionCancellationStatus::ExistingStopAdopted { action_id: ACTION }
    );
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(
        orchestrator
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::PermitUsed)
            .count(),
        1
    );
    assert_eq!(
        orchestrator
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        0
    );

    orchestrator
        .observe(&device, time(65))
        .expect("adopted stop is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("adopted stop is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("adopted cancellation must terminate"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            ..
        }
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("adopted-stop cancellation history replays");
}

#[test]
fn test_cancellation_does_not_override_existing_emergency_fallback() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_move(&mut orchestrator, 1);
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    orchestrator
        .trigger_emergency_stop(
            EmergencyStopLatch::new(SafetyRuleId::from_u128(18), time(35)),
            FALLBACK_ACTION,
            &snapshot(100),
            fallback_timing(40),
            &mut device,
        )
        .expect("emergency fallback dispatches");

    let status = match orchestrator
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 60),
            &snapshot(100),
            &mut device,
        )
        .expect("secondary cancellation is recorded")
    {
        MotionStepOutcome::Advanced(status) => status,
        MotionStepOutcome::Terminated(_) => panic!("fallback still requires observation"),
    };
    assert_eq!(status, MotionCancellationStatus::AlreadyStopping);
    assert_eq!(device.dispatch_count, 1);

    orchestrator
        .observe(&device, time(65))
        .expect("emergency stop is observed");
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("emergency stop is verified")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("emergency fallback must terminate"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { .. }
    ));
    assert_eq!(
        orchestrator
            .events()
            .filter(|event| event.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        1
    );
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("secondary cancellation preserves emergency fallback replay");
}

#[test]
fn test_replay_rejects_tampered_adopted_stop_identity() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop execution is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("ordinary stop dispatches");
    orchestrator
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 60),
            &snapshot(100),
            &mut device,
        )
        .expect("ordinary stop is adopted");

    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let cancellation = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::CancellationRequested)
        .expect("runtime records cancellation disposition");
    *cancellation = ExecutionEvent::new(
        cancellation.event_id(),
        cancellation.episode_id(),
        cancellation.execution_id(),
        cancellation.sequence(),
        cancellation.recorded_at(),
        ExecutionEventPayload::CancellationRequested {
            reason: CancellationReason::CallerRequested,
            disposition: CancellationDisposition::AdoptedStop {
                action_id: ActionId::from_u128(999),
            },
            requested_at: time(60),
        },
    )
    .expect("tampered cancellation event remains locally coherent");

    assert!(matches!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch { .. })
    ));
}
