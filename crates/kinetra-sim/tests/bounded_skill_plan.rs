//! Two physical motion children coordinated by one bounded semantic parent.

use std::{fmt::Debug, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, AuthorityReason,
    CancellationSupport, CapabilityAvailability, CapabilityDescriptor, CapabilityEvidence,
    CapabilityId, ChildIdentityReservation, ChildRole, ClockDomain, ConfigurationRevision,
    DeviceId, EpisodeId, EventId, ExecutionEvent, ExecutionId, FrameId, Health, HealthStatus,
    IntentId, LifecycleState, MotionIntent, OperatingMode, OrphanBehavior, PermitUseLimit,
    PermitValidity, PlanStep, PlanStepIndex, PlanarPose, PolicyId, PrincipalId, RecoveryDirective,
    SafetyRuleId, SessionId, SkillDescriptor, SkillId, SkillPlanBuilder, SkillPlanLimit,
    SkillRequirementLimit, SkillRevision, SkillRunIdentity, SkillRunOutcome, StateSnapshot,
    StateSourceId, StateVersion, Timestamp, VerificationConclusion,
};
use kinetra_runtime::{
    AngularControllerConfig, BoundSkillPlan, CapabilityRegistry, ChildSettlement,
    ChildSettlementKind, EventBufferCapacity, LinearControllerConfig, MotionAdmissionConfig,
    MotionChildSettlementAdapter, MotionCycleTiming, MotionExecutionOrchestrator,
    MotionObservationProgress, MotionPolicyDeadline, MotionSafetyRuntime, MotionSkillBridge,
    MotionStepOutcome, MotionVerificationConfig, MotionVerificationTiming, MotionVerifier,
    MoveToPolicy, RegistryCapacity, SessionLease, SkillPlanCoordinator, SkillRunLease,
    VelocityLimitRule, WorkspaceLimitRule,
};
use kinetra_sim::SimMobileBase;

const BODY: FrameId = FrameId::from_u128(1);
const MAP: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(4);
const SKILL: SkillId = SkillId::from_u128(5);
const INVOCATION: kinetra_core::InvocationId = kinetra_core::InvocationId::from_u128(6);
const ROOT: ExecutionId = ExecutionId::from_u128(7);
const CHILD_0: ExecutionId = ExecutionId::from_u128(8);
const CHILD_1: ExecutionId = ExecutionId::from_u128(9);
const INTENT_0: IntentId = IntentId::from_u128(10);
const INTENT_1: IntentId = IntentId::from_u128(11);
const RECOVERY_CHILD: ExecutionId = ExecutionId::from_u128(17);
const RECOVERY_INTENT: IntentId = IntentId::from_u128(18);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(12);
const SESSION: SessionId = SessionId::from_u128(13);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(14);
const POLICY: PolicyId = PolicyId::from_u128(15);
const SOURCE: StateSourceId = StateSourceId::from_u128(16);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(x_meters: f64) -> PlanarPose {
    PlanarPose::new(MAP, x_meters, 0.0, 0.0).expect("finite pose")
}

fn advanced<T: Debug>(outcome: MotionStepOutcome<T>) -> T {
    match outcome {
        MotionStepOutcome::Advanced(value) => value,
        MotionStepOutcome::Terminated(receipt) => {
            panic!("planned physical child terminated unexpectedly: {receipt:?}")
        }
    }
}

fn descriptor() -> SkillDescriptor {
    SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).expect("non-zero revision"),
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("non-zero limit"),
        CancellationSupport::Supported,
    )
    .expect("valid descriptor")
}

fn capabilities() -> CapabilityRegistry {
    let mut registry =
        CapabilityRegistry::new(RegistryCapacity::new(1).expect("non-zero registry capacity"));
    registry
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("capability fits");
    registry
}

fn availability(registry: &CapabilityRegistry, evaluated_at: Timestamp) -> CapabilityAvailability {
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, evaluated_at),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(4_900_000_000),
    )
    .expect("coherent capability evidence");
    registry
        .evaluate(CAPABILITY, evidence, evaluated_at)
        .expect("coherent capability evaluation")
}

fn safety() -> MotionSafetyRuntime {
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(20), MAP, -5.0, 5.0, -5.0, 5.0)
        .expect("valid workspace");
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(21), BODY, 0.25, 0.25, 0.25)
        .expect("valid velocity limit");
    MotionSafetyRuntime::new(SafetyRuleId::from_u128(22), workspace, velocity)
}

fn orchestrator(episode: EpisodeId) -> MotionExecutionOrchestrator {
    let linear = LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear config");
    let angular = AngularControllerConfig::new(0.5, 1.0, 0.01).expect("angular config");
    let policy = MoveToPolicy::new(POLICY, BODY, linear, angular);
    let verifier = MotionVerifier::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("verification config"),
    );
    MotionExecutionOrchestrator::new(
        episode,
        EventBufferCapacity::new(24).expect("non-zero event capacity"),
        EventId::from_u128(1),
        policy,
        safety(),
        verifier,
    )
}

#[derive(Debug, Clone, Copy)]
struct ChildTiming {
    requested: Timestamp,
    authority: Timestamp,
    admitted: Timestamp,
    permit_issued: Timestamp,
    dispatch: Timestamp,
    arrival: Timestamp,
    verified: Timestamp,
    recorded: Timestamp,
}

#[derive(Debug, Clone, Copy)]
struct ChildExecutionSpec {
    timing: ChildTiming,
    episode: EpisodeId,
    move_action: ActionId,
    stop_action: ActionId,
    fallback_action: ActionId,
    next_state_version: StateVersion,
}

fn admitted_child_runtime(
    proposal: &kinetra_core::IntentProposal<MotionIntent>,
    registry: &CapabilityRegistry,
    timing: ChildTiming,
    episode: EpisodeId,
    initial_snapshot: &StateSnapshot<PlanarPose>,
) -> MotionExecutionOrchestrator {
    let semantic_request = MotionSkillBridge::bridge(*proposal, registry, timing.requested)
        .expect("fresh bound proposal bridges to child admission");
    let authority = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            timing.authority,
            time(5_000_000_000),
        )
        .expect("authority validity is coherent"),
    };
    let validity = PermitValidity::new(
        timing.permit_issued,
        time(5_000_000_000),
        PermitUseLimit::new(2).expect("move and stop uses"),
    )
    .expect("permit validity is coherent");
    let child_lease = SessionLease::new(SESSION, timing.requested, time(4_800_000_000))
        .expect("child session lease is coherent");
    let admission = MotionAdmissionConfig::new(
        timing.admitted,
        validity,
        OrphanBehavior::ControlledStop,
        child_lease,
    );
    let mut runtime = orchestrator(episode);
    advanced(
        runtime
            .begin_skill(semantic_request, authority, initial_snapshot, admission)
            .expect("child enters complete trusted path"),
    );
    runtime
}

fn execute_child(
    proposal: &kinetra_core::IntentProposal<MotionIntent>,
    registry: &CapabilityRegistry,
    spec: &ChildExecutionSpec,
    initial_snapshot: &StateSnapshot<PlanarPose>,
    device: &mut SimMobileBase,
) -> (
    ChildSettlement,
    StateSnapshot<PlanarPose>,
    Vec<ExecutionEvent>,
) {
    let child_execution = proposal.execution_id();
    let timing = spec.timing;
    let mut runtime =
        admitted_child_runtime(proposal, registry, timing, spec.episode, initial_snapshot);
    let move_timing = MotionCycleTiming::new(
        timing.dispatch,
        timing.dispatch,
        timing.dispatch,
        timing.dispatch,
    )
    .expect("move timing is coherent");
    advanced(
        runtime
            .dispatch(
                spec.move_action,
                spec.fallback_action,
                initial_snapshot,
                MotionPolicyDeadline::new(time(4_700_000_000)),
                move_timing,
                device,
            )
            .expect("policy and both safety stages admit move"),
    );
    device
        .advance_to(timing.arrival)
        .expect("simulated child reaches target deterministically");
    let moving = match advanced(
        runtime
            .observe(device, timing.arrival)
            .expect("moving observation is coherent"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("move must stop before verification"),
    };
    let arrival_snapshot = StateSnapshot::with_ttl(
        moving.pose(),
        spec.next_state_version,
        SOURCE,
        timing.arrival,
        Duration::from_secs(2),
    )
    .expect("arrival state is fresh");
    let stop_timing = MotionCycleTiming::new(
        timing.arrival,
        timing.arrival,
        timing.arrival,
        timing.arrival,
    )
    .expect("stop timing is coherent");
    advanced(
        runtime
            .dispatch(
                spec.stop_action,
                spec.fallback_action,
                &arrival_snapshot,
                MotionPolicyDeadline::new(time(4_700_000_000)),
                stop_timing,
                device,
            )
            .expect("trusted path dispatches bounded stop"),
    );
    let settled = match advanced(
        runtime
            .observe(device, timing.arrival)
            .expect("settled observation is coherent"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("bounded stop must settle"),
    };
    let receipt = advanced(
        runtime
            .verify(
                MotionVerificationTiming::new(timing.verified, timing.recorded)
                    .expect("verification timing is coherent"),
            )
            .expect("physical result verifies"),
    );
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert!(settled.velocity().is_stationary());
    let events: Vec<_> = runtime.events().copied().collect();
    let settlement =
        MotionChildSettlementAdapter::from_events(child_execution, &events, runtime.event_loss())
            .expect("complete child history proves safe settlement");
    (settlement, arrival_snapshot, events)
}

fn rejected_child_settlement(
    proposal: &kinetra_core::IntentProposal<MotionIntent>,
    registry: &CapabilityRegistry,
    timing: ChildTiming,
    episode: EpisodeId,
    initial_snapshot: &StateSnapshot<PlanarPose>,
) -> ChildSettlement {
    let semantic_request = MotionSkillBridge::bridge(*proposal, registry, timing.requested)
        .expect("fresh rejected proposal reaches authority");
    let evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        timing.authority,
        time(5_000_000_000),
    )
    .expect("rejected authority evidence is coherent");
    let authority = AuthorityDecision::Reject {
        evaluation,
        reason: AuthorityReason::CapabilityNotAllowed,
    };
    let validity = PermitValidity::new(
        timing.permit_issued,
        time(5_000_000_000),
        PermitUseLimit::new(2).expect("bounded validity"),
    )
    .expect("permit timing is coherent even though issuance is rejected");
    let lease = SessionLease::new(SESSION, timing.requested, time(4_800_000_000))
        .expect("child lease is coherent");
    let admission = MotionAdmissionConfig::new(
        timing.admitted,
        validity,
        OrphanBehavior::ControlledStop,
        lease,
    );
    let mut runtime = orchestrator(episode);
    let outcome = runtime
        .begin_skill(semantic_request, authority, initial_snapshot, admission)
        .expect("authority rejection is a typed terminal outcome");
    assert!(matches!(outcome, MotionStepOutcome::Terminated(_)));
    let events: Vec<_> = runtime.events().copied().collect();
    MotionChildSettlementAdapter::from_events(
        proposal.execution_id(),
        &events,
        runtime.event_loss(),
    )
    .expect("replay proves rejection preceded permit use and dispatch")
}

fn execute_stop_child(
    proposal: &kinetra_core::IntentProposal<MotionIntent>,
    registry: &CapabilityRegistry,
    spec: &ChildExecutionSpec,
    initial_snapshot: &StateSnapshot<PlanarPose>,
    device: &mut SimMobileBase,
) -> ChildSettlement {
    let mut runtime = admitted_child_runtime(
        proposal,
        registry,
        spec.timing,
        spec.episode,
        initial_snapshot,
    );
    let timing = MotionCycleTiming::new(
        spec.timing.dispatch,
        spec.timing.dispatch,
        spec.timing.dispatch,
        spec.timing.dispatch,
    )
    .expect("stop timing is coherent");
    advanced(
        runtime
            .dispatch(
                spec.stop_action,
                spec.fallback_action,
                initial_snapshot,
                MotionPolicyDeadline::new(time(4_700_000_000)),
                timing,
                device,
            )
            .expect("recovery stop passes policy and command safety"),
    );
    assert!(matches!(
        advanced(
            runtime
                .observe(device, spec.timing.arrival)
                .expect("stationary recovery observation is coherent")
        ),
        MotionObservationProgress::ReadyToVerify(_)
    ));
    let receipt = advanced(
        runtime
            .verify(
                MotionVerificationTiming::new(spec.timing.verified, spec.timing.recorded)
                    .expect("recovery verification timing is coherent"),
            )
            .expect("recovery stop verifies"),
    );
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    let events: Vec<_> = runtime.events().copied().collect();
    MotionChildSettlementAdapter::from_events(
        proposal.execution_id(),
        &events,
        runtime.event_loss(),
    )
    .expect("recovery physical history proves verified success")
}

fn planned_coordinator() -> (CapabilityRegistry, SkillPlanCoordinator<MotionIntent>) {
    let registry = capabilities();
    let descriptor = descriptor();
    let mut builder = SkillPlanBuilder::new(
        SkillPlanLimit::new(2).expect("non-zero plan limit"),
        &descriptor,
    );
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(0.25) },
            RecoveryDirective::Abort,
        ))
        .expect("first primary fits");
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(0.50) },
            RecoveryDirective::Abort,
        ))
        .expect("second primary fits");
    let identity = SkillRunIdentity::new(
        INVOCATION,
        ROOT,
        SKILL,
        SkillRevision::new(1).expect("non-zero revision"),
        PRINCIPAL,
        SESSION,
        time(10_000_000),
        time(5_000_000_000),
    );
    let plan = builder.finish().expect("two primary plan");
    let bound = BoundSkillPlan::bind(
        identity,
        descriptor,
        plan,
        &[
            ChildIdentityReservation::new(
                PlanStepIndex::new(0),
                ChildRole::Primary,
                CHILD_0,
                INTENT_0,
            ),
            ChildIdentityReservation::new(
                PlanStepIndex::new(1),
                ChildRole::Primary,
                CHILD_1,
                INTENT_1,
            ),
        ],
    )
    .expect("plan identities bind atomically");
    let lease = SkillRunLease::new(identity, time(10_000_000), time(4_500_000_000))
        .expect("parent lease is bounded by deadline");
    let coordinator = SkillPlanCoordinator::new(bound, lease, time(12_000_000))
        .expect("parent starts with live lease");
    (registry, coordinator)
}

fn recovery_coordinator() -> (CapabilityRegistry, SkillPlanCoordinator<MotionIntent>) {
    let registry = capabilities();
    let descriptor = descriptor();
    let mut builder = SkillPlanBuilder::new(
        SkillPlanLimit::new(3).expect("primary, recovery, and second primary fit"),
        &descriptor,
    );
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(0.25) },
            RecoveryDirective::Recover {
                capability_id: CAPABILITY,
                intent: MotionIntent::Stop,
            },
        ))
        .expect("primary and recovery fit");
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(0.50) },
            RecoveryDirective::Abort,
        ))
        .expect("second primary fits");
    let identity = SkillRunIdentity::new(
        INVOCATION,
        ROOT,
        SKILL,
        SkillRevision::new(1).expect("non-zero revision"),
        PRINCIPAL,
        SESSION,
        time(10_000_000),
        time(5_000_000_000),
    );
    let plan = builder.finish().expect("two primaries and one recovery");
    let bound = BoundSkillPlan::bind(
        identity,
        descriptor,
        plan,
        &[
            ChildIdentityReservation::new(
                PlanStepIndex::new(0),
                ChildRole::Primary,
                CHILD_0,
                INTENT_0,
            ),
            ChildIdentityReservation::new(
                PlanStepIndex::new(0),
                ChildRole::Recovery,
                RECOVERY_CHILD,
                RECOVERY_INTENT,
            ),
            ChildIdentityReservation::new(
                PlanStepIndex::new(1),
                ChildRole::Primary,
                CHILD_1,
                INTENT_1,
            ),
        ],
    )
    .expect("recovery identity binds to its primary");
    let lease = SkillRunLease::new(identity, time(10_000_000), time(4_500_000_000))
        .expect("parent lease is valid");
    let coordinator =
        SkillPlanCoordinator::new(bound, lease, time(12_000_000)).expect("parent starts ready");
    (registry, coordinator)
}

#[test]
fn two_step_plan_reaches_two_verified_physical_receipts_in_order() {
    let (registry, mut coordinator) = planned_coordinator();
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let initial = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial state is coherent");

    let first = coordinator
        .activate_next(availability(&registry, time(15_000_000)), time(15_000_000))
        .expect("first child receives fresh capability admission");
    let (first_settlement, first_state, first_events) = execute_child(
        &first,
        &registry,
        &ChildExecutionSpec {
            timing: ChildTiming {
                requested: time(25_000_000),
                authority: time(50_000_000),
                admitted: time(100_000_000),
                permit_issued: time(125_000_000),
                dispatch: time(150_000_000),
                arrival: time(1_150_000_000),
                verified: time(1_160_000_000),
                recorded: time(1_170_000_000),
            },
            episode: EpisodeId::from_u128(30),
            move_action: ActionId::from_u128(31),
            stop_action: ActionId::from_u128(32),
            fallback_action: ActionId::from_u128(33),
            next_state_version: StateVersion::new(2),
        },
        &initial,
        &mut device,
    );
    assert_eq!(
        first_settlement.kind(),
        ChildSettlementKind::VerifiedSuccess
    );
    coordinator
        .settle_active(first_settlement)
        .expect("first verified child enables handoff");

    let second = coordinator
        .activate_next(
            availability(&registry, time(1_250_000_000)),
            time(1_250_000_000),
        )
        .expect("second child is freshly and independently admitted");
    let (second_settlement, second_state, second_events) = execute_child(
        &second,
        &registry,
        &ChildExecutionSpec {
            timing: ChildTiming {
                requested: time(1_300_000_000),
                authority: time(1_325_000_000),
                admitted: time(1_350_000_000),
                permit_issued: time(1_375_000_000),
                dispatch: time(1_400_000_000),
                arrival: time(2_400_000_000),
                verified: time(2_410_000_000),
                recorded: time(2_420_000_000),
            },
            episode: EpisodeId::from_u128(40),
            move_action: ActionId::from_u128(41),
            stop_action: ActionId::from_u128(42),
            fallback_action: ActionId::from_u128(43),
            next_state_version: StateVersion::new(3),
        },
        &first_state,
        &mut device,
    );
    assert_eq!(
        second_settlement.kind(),
        ChildSettlementKind::VerifiedSuccess
    );
    coordinator
        .settle_active(second_settlement)
        .expect("second verified child completes parent");

    let receipt = coordinator.receipt().expect("parent terminal receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::Succeeded);
    assert_eq!(receipt.completed_primary_steps().get(), 2);
    assert_eq!(first_events.len(), 21);
    assert_eq!(second_events.len(), 21);
    assert!((second_state.state().x_meters() - 0.50).abs() < 1.0e-12);
}

#[test]
fn predispatch_primary_failure_runs_one_verified_physical_recovery() {
    let (registry, mut coordinator) = recovery_coordinator();
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let initial = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(3),
    )
    .expect("initial state is coherent");
    let primary = coordinator
        .activate_next(availability(&registry, time(15_000_000)), time(15_000_000))
        .expect("primary is freshly admitted by the parent");
    let failure = rejected_child_settlement(
        &primary,
        &registry,
        ChildTiming {
            requested: time(25_000_000),
            authority: time(50_000_000),
            admitted: time(100_000_000),
            permit_issued: time(125_000_000),
            dispatch: time(150_000_000),
            arrival: time(150_000_000),
            verified: time(160_000_000),
            recorded: time(170_000_000),
        },
        EpisodeId::from_u128(50),
        &initial,
    );
    assert_eq!(
        failure.kind(),
        ChildSettlementKind::FailedBeforePhysicalEffect
    );
    coordinator
        .settle_active(failure)
        .expect("safe predispatch failure enables declared recovery");
    let recovery = coordinator
        .activate_recovery(
            availability(&registry, time(200_000_000)),
            time(200_000_000),
        )
        .expect("recovery receives independent fresh admission");
    let recovery_settlement = execute_stop_child(
        &recovery,
        &registry,
        &ChildExecutionSpec {
            timing: ChildTiming {
                requested: time(225_000_000),
                authority: time(250_000_000),
                admitted: time(300_000_000),
                permit_issued: time(325_000_000),
                dispatch: time(350_000_000),
                arrival: time(350_000_000),
                verified: time(360_000_000),
                recorded: time(370_000_000),
            },
            episode: EpisodeId::from_u128(60),
            move_action: ActionId::from_u128(61),
            stop_action: ActionId::from_u128(62),
            fallback_action: ActionId::from_u128(63),
            next_state_version: StateVersion::new(2),
        },
        &initial,
        &mut device,
    );
    assert_eq!(
        recovery_settlement.kind(),
        ChildSettlementKind::VerifiedSuccess
    );
    coordinator
        .settle_active(recovery_settlement)
        .expect("verified recovery terminates parent");
    let receipt = coordinator.receipt().expect("terminal recovery receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::FailedRecovered);
    assert_eq!(receipt.completed_primary_steps().get(), 0);
}
