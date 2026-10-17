//! Vertical integration tests across state, safety, permit, device, and receipt.

use std::{fmt::Debug, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    CapabilityId, ClockDomain, DeviceId, EmergencyStopLatch, EpisodeId, EventId, ExecutionEvent,
    ExecutionEventKind, ExecutionEventPayload, ExecutionFailureReason, ExecutionId,
    ExecutionPermit, ExecutionReceipt, ExecutionStage, ExecutionTermination, FallbackTrigger,
    FrameId, IntentId, IntentSafetyDecision, MotionDevice, MotionIntent, OrphanBehavior,
    PermitStateEvidence, PermitUseLimit, PermitValidity, PlanarPose, PolicyId, PrincipalId,
    SafetyFinding, SafetyReason, SafetyRuleId, SessionId, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, VerificationConclusion,
};
use kinetra_runtime::{
    AngularControllerConfig, CausalReplay, EventBufferCapacity, LinearControllerConfig,
    MotionAdmissionConfig, MotionBoundStatus, MotionCancellationStatus, MotionControlCycle,
    MotionControlCycleStatus, MotionControlLoop, MotionControlOperation, MotionControlProgress,
    MotionCycleTiming, MotionExecutionOrchestrator, MotionExecutionRequest, MotionFallbackTiming,
    MotionObservationProgress, MotionPolicyDeadline, MotionSafetyRuntime, MotionStepOutcome,
    MotionSupervisor, MotionSupervisorCadence, MotionSupervisorStatus, MotionSupervisorTick,
    MotionVerificationConfig, MotionVerificationTiming, MotionVerifier, MoveToPolicy, ReplayError,
    ReplayPhase, SessionLease, VelocityLimitRule, WatchdogStatus, WorkspaceLimitRule,
};
use kinetra_sim::SimMobileBase;

const MOVE_ACTION: ActionId = ActionId::from_u128(1);
const BODY: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const MAP: FrameId = FrameId::from_u128(4);
const POLICY: PolicyId = PolicyId::from_u128(5);
const SOURCE: StateSourceId = StateSourceId::from_u128(6);
const STOP_ACTION: ActionId = ActionId::from_u128(10);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(11);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(12);
const EXECUTION: ExecutionId = ExecutionId::from_u128(13);
const INTENT: IntentId = IntentId::from_u128(14);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(15);
const EPISODE: EpisodeId = EpisodeId::from_u128(16);
const SESSION: SessionId = SessionId::from_u128(17);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(18);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(x_meters: f64) -> PlanarPose {
    PlanarPose::new(MAP, x_meters, 0.0, 0.0).expect("test pose is valid")
}

fn initial_move_timing() -> MotionCycleTiming {
    MotionCycleTiming::new(
        time(150_000_000),
        time(175_000_000),
        time(190_000_000),
        time(200_000_000),
    )
    .expect("move cycle timing is coherent")
}

fn policy_deadline() -> MotionPolicyDeadline {
    MotionPolicyDeadline::new(time(2_400_000_000))
}

fn safety() -> MotionSafetyRuntime {
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(7), MAP, -5.0, 5.0, -5.0, 5.0)
        .expect("test workspace is valid");
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(8), BODY, 0.25, 0.25, 0.25)
        .expect("test velocity limit is valid");
    MotionSafetyRuntime::new(SafetyRuleId::from_u128(9), workspace, velocity)
}

fn policy() -> MoveToPolicy {
    let linear = LinearControllerConfig::new(1.0, 1.0, 0.01).expect("test linear config is valid");
    let angular =
        AngularControllerConfig::new(0.5, 1.0, 0.01).expect("test angular config is valid");
    MoveToPolicy::new(POLICY, BODY, linear, angular)
}

fn permit(
    intent_decision: &IntentSafetyDecision<MotionIntent>,
    uses: u32,
    issued_at: Timestamp,
    expires_at: Timestamp,
) -> ExecutionPermit {
    let evidence = PermitStateEvidence::from_intent_decision(intent_decision)
        .expect("permitted intent produces permit evidence");
    let authority_evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(50_000_000),
        expires_at,
    )
    .expect("test authority validity is coherent");
    let authority = AuthorityDecision::Allow {
        evaluation: authority_evaluation,
    }
    .into_grant()
    .expect("allowed authority produces a grant");
    let use_limit = PermitUseLimit::new(uses).expect("test permit has finite non-zero uses");
    let validity = PermitValidity::new(issued_at, expires_at, use_limit)
        .expect("test permit validity is coherent");
    ExecutionPermit::issue(
        EXECUTION,
        INTENT,
        authority,
        OrphanBehavior::ControlledStop,
        validity,
        evidence,
    )
    .expect("permit issuance follows authority and intent safety")
}

fn verifier() -> MotionVerifier {
    let config = MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
        .expect("test verification tolerances are valid");
    MotionVerifier::new(config)
}

fn advanced<T: Debug>(outcome: MotionStepOutcome<T>) -> T {
    match outcome {
        MotionStepOutcome::Advanced(value) => value,
        MotionStepOutcome::Terminated(receipt) => {
            panic!("vertical execution terminated unexpectedly: {receipt:?}")
        }
    }
}

fn execution_orchestrator() -> MotionExecutionOrchestrator {
    let capacity = EventBufferCapacity::new(20).expect("vertical event capacity is non-zero");
    MotionExecutionOrchestrator::new(
        EPISODE,
        capacity,
        EventId::from_u128(1),
        policy(),
        safety(),
        verifier(),
    )
}

fn admitted_orchestrator(
    target: PlanarPose,
    initial_snapshot: &StateSnapshot<PlanarPose>,
) -> MotionExecutionOrchestrator {
    let authority_evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(50_000_000),
        time(3_000_000_000),
    )
    .expect("vertical authority validity is coherent");
    let validity = PermitValidity::new(
        time(125_000_000),
        time(3_000_000_000),
        PermitUseLimit::new(2).expect("vertical execution has two finite uses"),
    )
    .expect("vertical permit validity is coherent");
    let request = MotionExecutionRequest::new(
        EXECUTION,
        INTENT,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(25_000_000),
        MotionIntent::MoveTo { target },
    );
    let lease = SessionLease::new(SESSION, time(25_000_000), time(2_500_000_000))
        .expect("vertical session lease is coherent");
    let admission = MotionAdmissionConfig::new(
        time(100_000_000),
        validity,
        OrphanBehavior::ControlledStop,
        lease,
    );
    let mut runtime = execution_orchestrator();
    advanced(
        runtime
            .begin(
                request,
                AuthorityDecision::Allow {
                    evaluation: authority_evaluation,
                },
                initial_snapshot,
                admission,
            )
            .expect("vertical request is admitted"),
    );
    runtime
}

fn fallback_timing(started_at: Timestamp) -> MotionFallbackTiming {
    MotionFallbackTiming::new(
        started_at,
        started_at,
        started_at
            .checked_add(Duration::from_millis(10))
            .expect("test fallback permit time is representable"),
        started_at
            .checked_add(Duration::from_millis(20))
            .expect("test fallback dispatch time is representable"),
    )
    .expect("test fallback timing is coherent")
}

fn supervisor_tick_at(checked_at: Timestamp) -> MotionSupervisorTick {
    MotionSupervisorTick::new(
        checked_at,
        FALLBACK_ACTION,
        fallback_timing(checked_at),
        None,
    )
}

fn initial_motion_snapshot() -> StateSnapshot<PlanarPose> {
    StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent")
}

fn moving_execution() -> (
    MotionExecutionOrchestrator,
    SimMobileBase,
    StateSnapshot<PlanarPose>,
) {
    let initial_snapshot = initial_motion_snapshot();
    let mut runtime = admitted_orchestrator(pose(2.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    advanced(
        runtime
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &initial_snapshot,
                policy_deadline(),
                initial_move_timing(),
                &mut device,
            )
            .expect("runtime dispatches motion"),
    );
    device
        .advance_to(time(1_200_000_000))
        .expect("simulation advances while commanded");
    let moving = match advanced(
        runtime
            .observe(&device, time(1_200_000_000))
            .expect("runtime records moving state"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("motion should still be active"),
    };
    assert!(!moving.velocity().is_stationary());
    let fallback_snapshot = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        time(1_200_000_000),
        Duration::from_secs(2),
    )
    .expect("fallback snapshot validity is coherent");
    (runtime, device, fallback_snapshot)
}

fn control_loop_after_supervisor_overrun()
-> (MotionControlLoop<SimMobileBase>, StateSnapshot<PlanarPose>) {
    let (runtime, device, fallback_snapshot) = moving_execution();
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let supervisor =
        MotionSupervisor::new(time(1_200_000_000), cadence).expect("supervisor can be armed");
    let mut control_loop =
        MotionControlLoop::new(runtime, supervisor, device).expect("active motion enters loop");
    let detected_at = time(1_301_000_000);
    let fallback = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    MotionSupervisorTick::new(
                        detected_at,
                        FALLBACK_ACTION,
                        fallback_timing(detected_at),
                        None,
                    ),
                    MotionControlOperation::Dispatch {
                        action_id: STOP_ACTION,
                        policy_deadline: policy_deadline(),
                        timing: MotionCycleTiming::new(
                            time(1_310_000_000),
                            time(1_311_000_000),
                            time(1_312_000_000),
                            time(1_313_000_000),
                        )
                        .expect("ignored operation timing is coherent"),
                    },
                ),
                &fallback_snapshot,
            )
            .expect("supervisor overrun preempts normal dispatch"),
    );
    assert!(matches!(
        fallback,
        MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::DeadlineExceeded,
            ..
        }
    ));
    (control_loop, fallback_snapshot)
}

fn assert_replay_rejects_exact_supervisor_boundary(runtime: &MotionExecutionOrchestrator) {
    let mut tampered = runtime.events().copied().collect::<Vec<_>>();
    let deadline_event = tampered
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::DeadlineExceeded)
        .expect("supervisor miss records deadline evidence");
    let ExecutionEventPayload::DeadlineExceeded { deadline_at, .. } = deadline_event.payload()
    else {
        panic!("located event must carry deadline evidence");
    };
    *deadline_event = ExecutionEvent::new(
        deadline_event.event_id(),
        deadline_event.episode_id(),
        deadline_event.execution_id(),
        deadline_event.sequence(),
        deadline_event.recorded_at(),
        ExecutionEventPayload::DeadlineExceeded {
            stage: ExecutionStage::Supervisor,
            deadline_at,
            detected_at: deadline_at,
        },
    )
    .expect("tampered event remains structurally coherent");
    assert!(matches!(
        CausalReplay::replay(EXECUTION, tampered.iter(), None),
        Err(ReplayError::DeadlineBoundaryNotCrossed {
            stage: ExecutionStage::Supervisor,
            ..
        })
    ));
}

#[test]
fn test_vertical_slice_records_observed_outcome_mismatch() {
    let initial_time = time(0);
    let target = pose(2.0);
    let snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        initial_time,
        Duration::from_secs(1),
    )
    .expect("test snapshot validity is coherent");
    let safety = safety();
    let intent_decision = safety.evaluate_intent(
        &snapshot,
        time(100_000_000),
        MotionIntent::MoveTo { target },
    );
    let approved_intent = *intent_decision
        .permitted_intent()
        .expect("in-bounds fresh intent is permitted");
    let mut permit = permit(&intent_decision, 1, time(125_000_000), time(2_000_000_000));
    let output = policy()
        .evaluate(MOVE_ACTION, &snapshot, time(150_000_000), approved_intent)
        .expect("approved intent produces a candidate action");
    let command_decision = safety.evaluate_command(&snapshot, time(175_000_000), *output.action());

    assert_eq!(
        command_decision.finding().map(SafetyFinding::reason),
        Some(SafetyReason::VelocityLimit)
    );

    let approved = command_decision
        .into_approved(output.action_id())
        .expect("clamped command remains dispatchable");
    let permitted = permit
        .authorize(approved, time(190_000_000))
        .expect("command safety evidence satisfies the permit");
    let action_evidence = permitted.evidence();
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), initial_time)
        .expect("simulated device contract is valid");
    let dispatch_time = time(200_000_000);
    let dispatchable = permitted
        .authorize_dispatch(dispatch_time)
        .expect("physical dispatch remains inside the permit validity window");
    let acknowledgement = device
        .dispatch(dispatchable)
        .expect("permitted safety-approved action is accepted");
    device
        .advance_to(time(1_200_000_000))
        .expect("simulation advances deterministically");
    let observation = device.observe().expect("device feedback is available");
    let verification = verifier()
        .verify(target, acknowledgement, observation, time(1_250_000_000))
        .expect("coherent physical evidence can be verified");
    let receipt = ExecutionReceipt::new(
        action_evidence,
        acknowledgement,
        observation,
        verification,
        time(1_300_000_000),
    )
    .expect("causal execution evidence forms a receipt");

    assert_eq!(acknowledgement.device_id(), DEVICE);
    assert_eq!(acknowledgement.execution_id(), EXECUTION);
    assert_eq!(acknowledgement.intent_id(), INTENT);
    assert_eq!(acknowledgement.action_id(), MOVE_ACTION);
    assert_eq!(acknowledgement.dispatched_at(), dispatch_time);
    assert!((observation.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert!((observation.velocity().x_meters_per_second() - 0.25).abs() < 1.0e-12);
    assert_eq!(observation.observed_at(), time(1_200_000_000));
    assert_eq!(
        receipt.conclusion(),
        VerificationConclusion::OutcomeMismatch
    );
    let mismatch = receipt
        .verification()
        .mismatch()
        .expect("target was not reached and device is still moving");
    assert_eq!(mismatch.position(), MotionBoundStatus::Exceeded);
    assert_eq!(mismatch.linear_speed(), MotionBoundStatus::Exceeded);
    assert_eq!(receipt.recorded_at(), time(1_300_000_000));
}

#[test]
fn test_orchestrator_drives_vertical_slice_and_replays_its_events() {
    let initial_time = time(0);
    let target = pose(0.25);
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        initial_time,
        Duration::from_secs(2),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(target, &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), initial_time)
        .expect("simulated device contract is valid");
    let move_timing = initial_move_timing();
    advanced(
        runtime
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &initial_snapshot,
                policy_deadline(),
                move_timing,
                &mut device,
            )
            .expect("runtime dispatches first safe motion action"),
    );
    let arrival_time = time(1_200_000_000);
    device
        .advance_to(arrival_time)
        .expect("one second reaches the target deterministically");
    let moving_observation = match advanced(
        runtime
            .observe(&device, arrival_time)
            .expect("runtime records moving physical observation"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => {
            panic!("moving command cannot complete execution")
        }
    };
    let arrival_snapshot = StateSnapshot::with_ttl(
        moving_observation.pose(),
        StateVersion::new(2),
        SOURCE,
        arrival_time,
        Duration::from_secs(1),
    )
    .expect("arrival snapshot validity is coherent");
    let stop_timing =
        MotionCycleTiming::new(arrival_time, arrival_time, arrival_time, arrival_time)
            .expect("stop cycle timing is coherent");
    advanced(
        runtime
            .dispatch(
                STOP_ACTION,
                FALLBACK_ACTION,
                &arrival_snapshot,
                policy_deadline(),
                stop_timing,
                &mut device,
            )
            .expect("runtime dispatches bounded stop"),
    );
    let settled_observation = match advanced(
        runtime
            .observe(&device, arrival_time)
            .expect("runtime records settled physical observation"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("stop observation must be verified"),
    };
    let verification_timing =
        MotionVerificationTiming::new(time(1_210_000_000), time(1_220_000_000))
            .expect("verification timing is coherent");
    let receipt = advanced(
        runtime
            .verify(verification_timing)
            .expect("runtime verifies settled execution"),
    );
    let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("orchestrator-produced vertical history replays");

    assert!(settled_observation.velocity().is_stationary());
    assert!((settled_observation.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert_eq!(receipt.action_evidence().action_id(), STOP_ACTION);
    assert_eq!(runtime.event_count(), 18);
    assert_eq!(replay.phase(), ReplayPhase::Completed);
    assert_eq!(replay.events_replayed(), 18);
    assert_eq!(replay.conclusion(), Some(VerificationConclusion::Verified));
}

#[test]
fn test_watchdog_expiry_stops_real_simulated_motion_and_replays() {
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(pose(2.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    advanced(
        runtime
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &initial_snapshot,
                policy_deadline(),
                initial_move_timing(),
                &mut device,
            )
            .expect("runtime dispatches motion"),
    );
    device
        .advance_to(time(1_200_000_000))
        .expect("simulation advances while commanded");
    let moving = match advanced(
        runtime
            .observe(&device, time(1_200_000_000))
            .expect("runtime records moving state"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("motion should still be active"),
    };
    assert!(!moving.velocity().is_stationary());

    let fallback_snapshot = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        time(1_200_000_000),
        Duration::from_secs(2),
    )
    .expect("fallback snapshot validity is coherent");
    let status = advanced(
        runtime
            .check_watchdog(
                time(2_500_000_000),
                FALLBACK_ACTION,
                &fallback_snapshot,
                MotionFallbackTiming::new(
                    time(2_500_000_000),
                    time(2_500_000_000),
                    time(2_510_000_000),
                    time(2_520_000_000),
                )
                .expect("fallback timing is coherent"),
                &mut device,
            )
            .expect("expired watchdog dispatches fallback"),
    );
    assert!(matches!(status, WatchdogStatus::FallbackDispatched(_)));
    let stopped_at = device
        .observe()
        .expect("stopped state is observable")
        .pose();
    device
        .advance_to(time(2_800_000_000))
        .expect("simulation advances after stop");
    let settled = match advanced(
        runtime
            .observe(&device, time(2_800_000_000))
            .expect("runtime records settled state"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("fallback stop must be verified"),
    };
    assert!(settled.velocity().is_stationary());
    assert!((settled.pose().x_meters() - stopped_at.x_meters()).abs() < 1.0e-12);

    let receipt = match runtime
        .verify(
            MotionVerificationTiming::new(time(2_810_000_000), time(2_820_000_000))
                .expect("verification timing is coherent"),
        )
        .expect("runtime verifies fallback stop")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("expired execution cannot complete"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            ..
        }
    ));
    let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("watchdog fallback history replays");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn test_emergency_stop_latch_stops_real_simulated_motion_and_replays() {
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(pose(2.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    advanced(
        runtime
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &initial_snapshot,
                policy_deadline(),
                initial_move_timing(),
                &mut device,
            )
            .expect("runtime dispatches motion"),
    );
    device
        .advance_to(time(800_000_000))
        .expect("simulation advances while commanded");
    let moving = match advanced(
        runtime
            .observe(&device, time(800_000_000))
            .expect("runtime records moving state"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("motion should still be active"),
    };
    let fallback_snapshot = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        time(800_000_000),
        Duration::from_secs(1),
    )
    .expect("fallback snapshot validity is coherent");
    advanced(
        runtime
            .trigger_emergency_stop(
                EmergencyStopLatch::new(SafetyRuleId::from_u128(19), time(805_000_000)),
                FALLBACK_ACTION,
                &fallback_snapshot,
                MotionFallbackTiming::new(
                    time(810_000_000),
                    time(810_000_000),
                    time(820_000_000),
                    time(830_000_000),
                )
                .expect("emergency fallback timing is coherent"),
                &mut device,
            )
            .expect("latched emergency stop dispatches fallback"),
    );
    let stopped_at = device
        .observe()
        .expect("stopped state is observable")
        .pose();
    device
        .advance_to(time(1_100_000_000))
        .expect("simulation advances after emergency stop");
    let settled = match advanced(
        runtime
            .observe(&device, time(1_100_000_000))
            .expect("runtime records settled state"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("emergency stop must be verified"),
    };
    assert!(settled.velocity().is_stationary());
    assert!((settled.pose().x_meters() - stopped_at.x_meters()).abs() < 1.0e-12);
    let receipt = match runtime
        .verify(
            MotionVerificationTiming::new(time(1_110_000_000), time(1_120_000_000))
                .expect("verification timing is coherent"),
        )
        .expect("runtime verifies emergency stop")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("emergency execution cannot complete"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { finding, .. }
            if finding.reason() == SafetyReason::EmergencyStop
    ));
    let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("emergency-stop fallback history replays");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn test_supervisor_exact_cadence_boundary_is_healthy() {
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(pose(1.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let mut supervisor =
        MotionSupervisor::new(time(125_000_000), cadence).expect("supervisor can be armed");

    let status = advanced(
        supervisor
            .tick(
                &mut runtime,
                MotionSupervisorTick::new(
                    time(225_000_000),
                    FALLBACK_ACTION,
                    fallback_timing(time(225_000_000)),
                    None,
                ),
                &initial_snapshot,
                &mut device,
            )
            .expect("exact supervisor boundary remains healthy"),
    );

    assert!(matches!(
        status,
        MotionSupervisorStatus::Healthy {
            next_tick_deadline,
            session_valid_until,
        } if next_tick_deadline == time(325_000_000)
            && session_valid_until == time(2_500_000_000)
    ));
    assert_eq!(supervisor.last_tick_at(), time(225_000_000));
    assert_eq!(supervisor.next_tick_deadline(), time(325_000_000));
    assert!(
        !runtime
            .events()
            .any(|event| event.kind() == ExecutionEventKind::DeadlineExceeded)
    );
}

#[test]
fn test_supervisor_overrun_stops_motion_and_replays_supervisor_failure() {
    let (mut runtime, mut device, fallback_snapshot) = moving_execution();
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let mut supervisor =
        MotionSupervisor::new(time(1_200_000_000), cadence).expect("supervisor can be armed");
    let checked_at = time(1_301_000_000);
    let status = advanced(
        supervisor
            .tick(
                &mut runtime,
                MotionSupervisorTick::new(
                    checked_at,
                    FALLBACK_ACTION,
                    fallback_timing(checked_at),
                    None,
                ),
                &fallback_snapshot,
                &mut device,
            )
            .expect("late supervisor tick dispatches fallback"),
    );
    assert!(matches!(
        status,
        MotionSupervisorStatus::FallbackDispatched {
            trigger: FallbackTrigger::DeadlineExceeded,
            ..
        }
    ));

    device
        .advance_to(time(1_600_000_000))
        .expect("simulation advances after fallback stop");
    let settled = match advanced(
        runtime
            .observe(&device, time(1_600_000_000))
            .expect("runtime records stopped state"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("supervisor fallback must be verified"),
    };
    assert!(settled.velocity().is_stationary());
    let receipt = match runtime
        .verify(
            MotionVerificationTiming::new(time(1_610_000_000), time(1_620_000_000))
                .expect("verification timing is coherent"),
        )
        .expect("runtime verifies supervisor fallback")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("supervisor miss cannot complete"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::DeadlineExceeded,
            ..
        }
    ));
    let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("supervisor fallback history replays");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_replay_rejects_exact_supervisor_boundary(&runtime);
}

#[test]
fn test_supervisor_prioritizes_emergency_stop_over_other_expired_deadlines() {
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(pose(1.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let mut supervisor =
        MotionSupervisor::new(time(2_000_000_000), cadence).expect("supervisor can be armed");
    let checked_at = time(2_600_000_000);
    let status = advanced(
        supervisor
            .tick(
                &mut runtime,
                MotionSupervisorTick::new(
                    checked_at,
                    FALLBACK_ACTION,
                    fallback_timing(checked_at),
                    Some(EmergencyStopLatch::new(
                        SafetyRuleId::from_u128(19),
                        time(2_550_000_000),
                    )),
                ),
                &initial_snapshot,
                &mut device,
            )
            .expect("emergency stop wins deterministic priority"),
    );

    assert!(matches!(
        status,
        MotionSupervisorStatus::FallbackDispatched {
            trigger: FallbackTrigger::EmergencyStop,
            ..
        }
    ));
    assert!(
        runtime
            .events()
            .any(|event| event.kind() == ExecutionEventKind::EmergencyStopLatched)
    );
    assert!(!runtime.events().any(|event| matches!(
        event.kind(),
        ExecutionEventKind::WatchdogExpired | ExecutionEventKind::DeadlineExceeded
    )));
}

#[test]
fn test_supervisor_prioritizes_watchdog_expiry_over_cadence_overrun() {
    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial snapshot validity is coherent");
    let mut runtime = admitted_orchestrator(pose(1.0), &initial_snapshot);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let mut supervisor =
        MotionSupervisor::new(time(2_000_000_000), cadence).expect("supervisor can be armed");
    let checked_at = time(2_600_000_000);
    let status = advanced(
        supervisor
            .tick(
                &mut runtime,
                MotionSupervisorTick::new(
                    checked_at,
                    FALLBACK_ACTION,
                    fallback_timing(checked_at),
                    None,
                ),
                &initial_snapshot,
                &mut device,
            )
            .expect("watchdog expiry wins deterministic priority"),
    );

    assert!(matches!(
        status,
        MotionSupervisorStatus::FallbackDispatched {
            trigger: FallbackTrigger::WatchdogExpired,
            ..
        }
    ));
    assert!(
        runtime
            .events()
            .any(|event| event.kind() == ExecutionEventKind::WatchdogExpired)
    );
    assert!(
        !runtime
            .events()
            .any(|event| event.kind() == ExecutionEventKind::DeadlineExceeded)
    );
}

#[test]
fn test_control_loop_overrun_stops_and_recovers_real_simulated_motion() {
    let (mut control_loop, fallback_snapshot) = control_loop_after_supervisor_overrun();

    let observation = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    MotionSupervisorTick::new(
                        time(1_330_000_000),
                        FALLBACK_ACTION,
                        fallback_timing(time(1_330_000_000)),
                        None,
                    ),
                    MotionControlOperation::Observe {
                        recorded_at: time(1_340_000_000),
                    },
                ),
                &fallback_snapshot,
            )
            .expect("fallback recovery observes simulated stop"),
    );
    assert!(matches!(
        observation,
        MotionControlCycleStatus::FallbackRecovery {
            progress: MotionControlProgress::ObservationRecorded(
                MotionObservationProgress::ReadyToVerify(observation)
            ),
            ..
        } if observation.velocity().is_stationary()
    ));

    let receipt = match control_loop
        .cycle(
            MotionControlCycle::new(
                MotionSupervisorTick::new(
                    time(1_350_000_000),
                    FALLBACK_ACTION,
                    fallback_timing(time(1_350_000_000)),
                    None,
                ),
                MotionControlOperation::Verify {
                    timing: MotionVerificationTiming::new(time(1_350_000_000), time(1_360_000_000))
                        .expect("fallback verification timing is coherent"),
                },
            ),
            &fallback_snapshot,
        )
        .expect("fallback recovery verifies simulated stop")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("supervisor overrun must terminate"),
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
    .expect("control-loop fallback history replays");
    let (_runtime, _supervisor, device) = control_loop.into_parts();
    assert!(
        device
            .observe()
            .expect("simulated stop remains observable")
            .velocity()
            .is_stationary()
    );
}

#[test]
fn test_cancellation_stops_inherited_motion_before_fresh_execution_dispatch() {
    let (_previous_runtime, device, fallback_snapshot) = moving_execution();
    let runtime = admitted_orchestrator(pose(2.0), &initial_motion_snapshot());
    let cadence = MotionSupervisorCadence::new(Duration::from_millis(100))
        .expect("supervisor cadence is non-zero");
    let supervisor =
        MotionSupervisor::new(time(1_200_000_000), cadence).expect("supervisor can be armed");
    let mut control_loop =
        MotionControlLoop::new(runtime, supervisor, device).expect("active motion enters loop");
    let cancellation_at = time(1_210_000_000);
    let cancellation = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    supervisor_tick_at(cancellation_at),
                    MotionControlOperation::Cancel {
                        reason: CancellationReason::CallerRequested,
                        occurred_at: cancellation_at,
                    },
                ),
                &fallback_snapshot,
            )
            .expect("healthy cycle dispatches cancellation fallback"),
    );
    assert!(matches!(
        cancellation,
        MotionControlCycleStatus::SupervisorHealthy {
            progress: MotionControlProgress::Cancellation(
                MotionCancellationStatus::FallbackDispatched(_)
            ),
            ..
        }
    ));

    let observation = advanced(
        control_loop
            .cycle(
                MotionControlCycle::new(
                    supervisor_tick_at(time(1_240_000_000)),
                    MotionControlOperation::Observe {
                        recorded_at: time(1_250_000_000),
                    },
                ),
                &fallback_snapshot,
            )
            .expect("cancellation recovery observes simulated stop"),
    );
    assert!(matches!(
        observation,
        MotionControlCycleStatus::FallbackRecovery {
            progress: MotionControlProgress::ObservationRecorded(
                MotionObservationProgress::ReadyToVerify(observation)
            ),
            ..
        } if observation.velocity().is_stationary()
    ));

    let receipt = match control_loop
        .cycle(
            MotionControlCycle::new(
                supervisor_tick_at(time(1_260_000_000)),
                MotionControlOperation::Verify {
                    timing: MotionVerificationTiming::new(time(1_260_000_000), time(1_270_000_000))
                        .expect("cancellation verification timing is coherent"),
                },
            ),
            &fallback_snapshot,
        )
        .expect("cancellation recovery verifies simulated stop")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("verified cancellation must terminate"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            occurred_at,
        } if occurred_at == cancellation_at
    ));
    CausalReplay::replay(
        EXECUTION,
        control_loop.orchestrator().events(),
        control_loop.orchestrator().event_loss(),
    )
    .expect("control-loop cancellation history replays");
    let (_runtime, _supervisor, device) = control_loop.into_parts();
    assert!(
        device
            .observe()
            .expect("simulated cancellation stop remains observable")
            .velocity()
            .is_stationary()
    );
}
