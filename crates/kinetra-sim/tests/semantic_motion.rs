//! End-to-end proof from a typed skill invocation to a physical receipt.

use std::{fmt::Debug, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationSupport,
    CapabilityDescriptor, CapabilityEvidence, CapabilityId, ClockDomain, ConfigurationRevision,
    DeviceId, EpisodeId, EventId, ExecutionId, FrameId, Health, HealthStatus, IntentId,
    InvocationId, LifecycleState, OperatingMode, OrphanBehavior, PermitUseLimit, PermitValidity,
    PlanarPose, PolicyId, PrincipalId, SafetyRuleId, SessionId, Skill, SkillContext,
    SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, VerificationConclusion,
};
use kinetra_runtime::{
    AngularControllerConfig, CapabilityRegistry, CausalReplay, EventBufferCapacity,
    LinearControllerConfig, MotionAdmissionConfig, MotionCycleTiming, MotionExecutionOrchestrator,
    MotionObservationProgress, MotionPolicyDeadline, MotionSafetyRuntime, MotionSkillBridge,
    MotionSkillInvocation, MotionStepOutcome, MotionVerificationConfig, MotionVerificationTiming,
    MotionVerifier, MoveToPolicy, MoveToSkill, RegistryCapacity, ReplayPhase, SessionLease,
    SkillRegistry, VelocityLimitRule, WorkspaceLimitRule,
};
use kinetra_sim::SimMobileBase;

const BODY: FrameId = FrameId::from_u128(1);
const MAP: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(4);
const SKILL: SkillId = SkillId::from_u128(5);
const INVOCATION: InvocationId = InvocationId::from_u128(6);
const EXECUTION: ExecutionId = ExecutionId::from_u128(7);
const INTENT: IntentId = IntentId::from_u128(8);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(9);
const SESSION: SessionId = SessionId::from_u128(10);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(11);
const POLICY: PolicyId = PolicyId::from_u128(12);
const SOURCE: StateSourceId = StateSourceId::from_u128(13);
const EPISODE: EpisodeId = EpisodeId::from_u128(14);
const MOVE_ACTION: ActionId = ActionId::from_u128(15);
const STOP_ACTION: ActionId = ActionId::from_u128(16);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(17);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(x_meters: f64) -> PlanarPose {
    PlanarPose::new(MAP, x_meters, 0.0, 0.0).expect("test pose is finite")
}

fn advanced<T: Debug>(outcome: MotionStepOutcome<T>) -> T {
    match outcome {
        MotionStepOutcome::Advanced(value) => value,
        MotionStepOutcome::Terminated(receipt) => {
            panic!("semantic execution terminated unexpectedly: {receipt:?}")
        }
    }
}

fn skill_descriptor() -> SkillDescriptor {
    SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).expect("test revision is non-zero"),
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("test limit is non-zero"),
        CancellationSupport::Supported,
    )
    .expect("test skill descriptor is bounded")
}

fn capability_registry() -> CapabilityRegistry {
    let mut registry = CapabilityRegistry::new(
        RegistryCapacity::new(1).expect("test registry capacity is non-zero"),
    );
    registry
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("test capability fits");
    registry
}

fn safety() -> MotionSafetyRuntime {
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(18), MAP, -5.0, 5.0, -5.0, 5.0)
        .expect("test workspace is valid");
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(19), BODY, 0.25, 0.25, 0.25)
        .expect("test velocity limits are valid");
    MotionSafetyRuntime::new(SafetyRuleId::from_u128(20), workspace, velocity)
}

fn orchestrator() -> MotionExecutionOrchestrator {
    let linear = LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear config is valid");
    let angular = AngularControllerConfig::new(0.5, 1.0, 0.01).expect("angular config is valid");
    let policy = MoveToPolicy::new(POLICY, BODY, linear, angular);
    let verifier = MotionVerifier::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
            .expect("verification config is valid"),
    );
    MotionExecutionOrchestrator::new(
        EPISODE,
        EventBufferCapacity::new(24).expect("semantic event capacity is non-zero"),
        EventId::from_u128(1),
        policy,
        safety(),
        verifier,
    )
}

fn admitted_runtime() -> (MotionExecutionOrchestrator, StateSnapshot<PlanarPose>) {
    let capabilities = capability_registry();
    let descriptor = skill_descriptor();
    let mut skills = SkillRegistry::new(
        RegistryCapacity::new(1).expect("test registry capacity is non-zero"),
        SkillRequirementLimit::new(1).expect("test requirement limit is non-zero"),
    );
    skills
        .register(descriptor.clone(), &capabilities)
        .expect("skill dependency is locally known");
    assert_eq!(skills.get(SKILL), Some(&descriptor));

    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(5_000_000)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(2_000_000_000),
    )
    .expect("capability evidence validity is coherent");
    let availability = capabilities
        .evaluate(CAPABILITY, evidence, time(15_000_000))
        .expect("capability evaluation time is coherent");
    let context = SkillContext::new(
        INVOCATION,
        EXECUTION,
        INTENT,
        SKILL,
        SkillRevision::new(1).expect("test revision is non-zero"),
        PRINCIPAL,
        SESSION,
        CAPABILITY,
        time(10_000_000),
        time(40_000_000),
        availability,
    )
    .expect("skill context is available and causally coherent");
    let invocation = MotionSkillInvocation::move_to(pose(0.25));
    let proposal = MoveToSkill::new(descriptor)
        .propose(&invocation, context)
        .expect("move skill produces one typed intent");
    let semantic_request = MotionSkillBridge::bridge(proposal, &capabilities, time(25_000_000))
        .expect("fresh proposal bridges to trusted admission");

    let initial_snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(2),
    )
    .expect("initial snapshot is coherent");
    let authority = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            time(50_000_000),
            time(3_000_000_000),
        )
        .expect("authority validity is coherent"),
    };
    let validity = PermitValidity::new(
        time(125_000_000),
        time(3_000_000_000),
        PermitUseLimit::new(2).expect("execution has two finite permit uses"),
    )
    .expect("permit validity is coherent");
    let lease = SessionLease::new(SESSION, time(25_000_000), time(2_500_000_000))
        .expect("session lease is coherent");
    let admission = MotionAdmissionConfig::new(
        time(100_000_000),
        validity,
        OrphanBehavior::ControlledStop,
        lease,
    );
    let mut runtime = orchestrator();
    let other_session = SessionId::from_u128(999);
    let mismatched = MotionAdmissionConfig::new(
        admission.intent_evaluated_at(),
        validity,
        OrphanBehavior::ControlledStop,
        SessionLease::new(other_session, lease.heartbeat_at(), lease.valid_until())
            .expect("other lease"),
    );
    assert!(
        matches!(runtime.begin_skill(semantic_request, authority, &initial_snapshot, mismatched),
        Err(kinetra_runtime::MotionExecutionError::Lease(kinetra_runtime::SessionLeaseError::SessionMismatch { expected: SESSION, actual }))
            if actual == other_session)
    );
    assert_eq!(
        runtime.events().count(),
        0,
        "foreign session cannot begin admission"
    );
    advanced(
        runtime
            .begin_skill(semantic_request, authority, &initial_snapshot, admission)
            .expect("semantic request enters trusted admission"),
    );
    (runtime, initial_snapshot)
}

#[test]
fn replay_rejects_a_watchdog_armed_for_another_skill_session() {
    let (runtime, _) = admitted_runtime();
    let mut events: Vec<_> = runtime.events().copied().collect();
    CausalReplay::replay(EXECUTION, events.iter(), None).expect("valid admitted prefix");
    let event = events.last_mut().expect("watchdog event");
    let kinetra_core::ExecutionEventPayload::WatchdogArmed {
        heartbeat_at,
        valid_until,
        armed_at,
        ..
    } = event.payload()
    else {
        panic!("last admission event arms watchdog");
    };
    *event = kinetra_core::ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        kinetra_core::ExecutionEventPayload::WatchdogArmed {
            session_id: SessionId::from_u128(999),
            heartbeat_at,
            valid_until,
            armed_at,
        },
    )
    .expect("structurally valid session substitution");
    assert!(CausalReplay::replay(EXECUTION, events.iter(), None).is_err());
}

#[test]
fn test_skill_invocation_reaches_verified_simulated_receipt_and_replays() {
    let (mut runtime, initial_snapshot) = admitted_runtime();

    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device contract is valid");
    let move_timing = MotionCycleTiming::new(
        time(150_000_000),
        time(175_000_000),
        time(190_000_000),
        time(200_000_000),
    )
    .expect("move timing is coherent");
    advanced(
        runtime
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &initial_snapshot,
                MotionPolicyDeadline::new(time(2_400_000_000)),
                move_timing,
                &mut device,
            )
            .expect("runtime dispatches safe motion"),
    );
    let arrival_time = time(1_200_000_000);
    device
        .advance_to(arrival_time)
        .expect("simulation deterministically reaches target");
    let moving = match advanced(
        runtime
            .observe(&device, arrival_time)
            .expect("runtime records moving observation"),
    ) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("move must be stopped first"),
    };
    let arrival_snapshot = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        arrival_time,
        Duration::from_secs(1),
    )
    .expect("arrival snapshot is coherent");
    let stop_timing =
        MotionCycleTiming::new(arrival_time, arrival_time, arrival_time, arrival_time)
            .expect("stop timing is coherent");
    advanced(
        runtime
            .dispatch(
                STOP_ACTION,
                FALLBACK_ACTION,
                &arrival_snapshot,
                MotionPolicyDeadline::new(time(2_400_000_000)),
                stop_timing,
                &mut device,
            )
            .expect("runtime dispatches bounded stop"),
    );
    let settled = match advanced(
        runtime
            .observe(&device, arrival_time)
            .expect("runtime records settled observation"),
    ) {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => panic!("stop must be ready to verify"),
    };
    let receipt = advanced(
        runtime
            .verify(
                MotionVerificationTiming::new(time(1_210_000_000), time(1_220_000_000))
                    .expect("verification timing is coherent"),
            )
            .expect("runtime verifies the physical result"),
    );
    let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("complete semantic history replays");

    assert!(settled.velocity().is_stationary());
    assert!((settled.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert_eq!(runtime.event_count(), 21);
    assert_eq!(replay.phase(), ReplayPhase::Completed);
    assert_eq!(replay.events_replayed(), 21);
}

#[allow(clippy::too_many_lines)] // Explicit typed fixture mirrors the trusted admission contracts.
fn world_sim_admission() -> (
    kinetra_runtime::WorldMotionExecutionOrchestrator,
    kinetra_runtime::WorldEntityCatalog<1>,
    StateSnapshot<PlanarPose>,
    kinetra_runtime::WorldMotionProfile,
) {
    use kinetra_core::{
        WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId,
        WorldEntityRecord, WorldEntitySelection,
    };
    use kinetra_runtime::{
        WorldEntityCatalog, WorldMotionExecutionOrchestrator, WorldMotionProfile,
        WorldMotionSkillBridge, WorldMotionSkillInvocation, WorldMoveToSkill,
    };
    let mut catalog = WorldEntityCatalog::<1>::new().expect("catalog");
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(30),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose(0.25)),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        SOURCE,
        time(0),
        time(3_000_000_000),
    )
    .expect("entity");
    let revision = catalog.publish(record).expect("publish");
    let profile =
        WorldMotionProfile::new(MAP, WorldEntityConfidence::new(0.8).expect("confidence"));
    let capabilities = capability_registry();
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(0)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(3_000_000_000),
    )
    .expect("evidence");
    let availability = capabilities
        .evaluate(CAPABILITY, evidence, time(15_000_000))
        .expect("availability");
    let context = SkillContext::new(
        INVOCATION,
        EXECUTION,
        INTENT,
        SKILL,
        SkillRevision::new(1).expect("revision"),
        PRINCIPAL,
        SESSION,
        CAPABILITY,
        time(10_000_000),
        time(2_400_000_000),
        availability,
    )
    .expect("context");
    let call = WorldMotionSkillInvocation::new(WorldEntitySelection::new(record, revision));
    let proposal = WorldMoveToSkill::new(skill_descriptor(), profile)
        .propose(&call, context)
        .expect("proposal");
    let request =
        WorldMotionSkillBridge::bridge(proposal, &capabilities, profile, time(25_000_000))
            .expect("request");
    let policy = MoveToPolicy::new(
        POLICY,
        BODY,
        LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear"),
        AngularControllerConfig::new(0.5, 1.0, 0.01).expect("angular"),
    );
    let verifier = MotionVerifier::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("verification"),
    );
    let mut owner = WorldMotionExecutionOrchestrator::new(
        EPISODE,
        EventBufferCapacity::new(64).expect("capacity"),
        EventId::from_u128(1),
        policy,
        safety(),
        verifier,
        profile,
    );
    let snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_secs(2),
    )
    .expect("snapshot");
    let authority = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            time(50_000_000),
            time(3_000_000_000),
        )
        .expect("authority"),
    };
    let validity = PermitValidity::new(
        time(125_000_000),
        time(3_000_000_000),
        PermitUseLimit::new(3).expect("two normal uses and fault stop reserve"),
    )
    .expect("validity");
    let config = MotionAdmissionConfig::new(
        time(100_000_000),
        validity,
        OrphanBehavior::ControlledStop,
        SessionLease::new(SESSION, time(25_000_000), time(2_500_000_000)).expect("lease"),
    );
    advanced(
        owner
            .begin(
                request,
                authority,
                &snapshot,
                config,
                kinetra_runtime::WorldMotionProjection::from_catalog(&catalog, record.entity_id()),
            )
            .expect("admit"),
    );
    (owner, catalog, snapshot, profile)
}

#[allow(clippy::too_many_lines)] // One complete measured flight and its independent replay assertions.
fn run_world_simulated_motion(change_scene: bool) {
    use kinetra_core::{MotionDevice, WorldEntityId, WorldEntityRecord};
    use kinetra_runtime::{
        MotionFallbackTiming, WorldMotionProjection, WorldMotionVerificationProgress,
        WorldReplayConfig,
    };
    let (mut owner, mut catalog, snapshot, profile) = world_sim_admission();
    let entity_id = WorldEntityId::from_u128(30);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0)).expect("device");
    advanced(
        owner
            .dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                &snapshot,
                MotionPolicyDeadline::new(time(2_400_000_000)),
                MotionCycleTiming::new(
                    time(150_000_000),
                    time(175_000_000),
                    time(190_000_000),
                    time(200_000_000),
                )
                .expect("cycle"),
                WorldMotionProjection::from_catalog(&catalog, entity_id),
                &mut device,
            )
            .expect("move"),
    );
    let arrival_at = time(1_200_000_000);
    device.advance_to(arrival_at).expect("advance simulation");
    let moving = match advanced(owner.observe(&device, arrival_at).expect("observe moving")) {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => panic!("movement requires stop"),
    };
    assert!((moving.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert!(!moving.velocity().is_stationary());
    let arrived = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        arrival_at,
        Duration::from_secs(1),
    )
    .expect("arrival snapshot");
    if change_scene {
        let old = catalog.get(entity_id).expect("selected entity");
        catalog
            .publish(
                WorldEntityRecord::new(
                    entity_id,
                    old.class(),
                    old.geometry(),
                    old.confidence(),
                    StateVersion::new(2),
                    SOURCE,
                    arrival_at,
                    time(3_000_000_000),
                )
                .expect("new evidence"),
            )
            .expect("publish new scene");
    }
    let current = WorldMotionProjection::from_catalog(&catalog, entity_id);
    advanced(
        owner
            .dispatch(
                STOP_ACTION,
                FALLBACK_ACTION,
                &arrived,
                MotionPolicyDeadline::new(time(2_400_000_000)),
                MotionCycleTiming::new(arrival_at, arrival_at, arrival_at, arrival_at)
                    .expect("stop cycle"),
                current,
                &mut device,
            )
            .expect("stop"),
    );
    let settled = device.observe().expect("actual simulated feedback");
    assert!(settled.velocity().is_stationary());
    assert!((settled.pose().x_meters() - 0.25).abs() < 1.0e-12);
    owner
        .observe(&device, arrival_at)
        .expect("record stop feedback");
    let outcome = owner
        .verify(
            current,
            MotionVerificationTiming::new(time(1_210_000_000), time(1_220_000_000))
                .expect("verify timing"),
            ActionId::from_u128(31),
            &arrived,
            MotionFallbackTiming::new(
                time(1_210_000_000),
                time(1_210_000_000),
                time(1_210_000_000),
                time(1_210_000_000),
            )
            .expect("fault timing"),
            &mut device,
        )
        .expect("assess");
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        WorldReplayConfig::new(
            profile,
            MotionVerifier::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
            ),
        ),
    )
    .expect("actual simulation replay");
    if change_scene {
        assert!(matches!(outcome, MotionStepOutcome::Terminated(_)));
        assert!(owner.completed_receipt().is_none());
        assert_eq!(
            replay.termination(),
            owner
                .terminal_receipt()
                .map(kinetra_core::ExecutionTerminalReceipt::termination)
        );
    } else {
        assert_eq!(
            advanced(outcome),
            WorldMotionVerificationProgress::Completed
        );
        assert_eq!(
            owner
                .completed_receipt()
                .expect("measured receipt")
                .conclusion(),
            VerificationConclusion::Verified
        );
        assert_eq!(replay.phase(), ReplayPhase::Completed);
    }
}

#[test]
fn world_owner_simulated_landmark_motion_arrives_stops_and_replays() {
    run_world_simulated_motion(false);
}

#[test]
fn world_owner_simulated_scene_change_after_movement_stops_and_fails_task() {
    run_world_simulated_motion(true);
}
