use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ClockDomain,
    ConfigurationRevision, DeviceId, ExecutionId, GripperForce, Health, HealthStatus, InvocationId,
    LifecycleState, OperatingMode, PlanStepCount, PlanarPose, PrincipalId, SessionId,
    SkillDescriptor, SkillId, SkillProgressVersion, SkillRevision, SkillRunOutcome, SkillRunPhase,
    SkillRunProgress, SkillRunReceipt, Timestamp,
};

use super::*;
use crate::{RegistryCapacity, SessionLease, SessionLeaseError};

const CAPABILITY: CapabilityId = CapabilityId::from_u128(10);
const DEVICE: DeviceId = DeviceId::from_u128(900);
const SKILL: SkillId = SkillId::from_u128(20);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(30);
const SESSION: SessionId = SessionId::from_u128(40);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
        nanos,
    )
}

fn capability_registry() -> CapabilityRegistry {
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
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

fn skill_registry() -> SkillRegistry {
    let mut registry = SkillRegistry::new(
        RegistryCapacity::new(1).expect("capacity"),
        kinetra_core::SkillRequirementLimit::new(1).expect("requirement limit"),
    );
    registry
        .register(
            SkillDescriptor::new(
                SKILL,
                SkillRevision::new(1).expect("revision"),
                &[CAPABILITY],
                kinetra_core::SkillRequirementLimit::new(1).expect("requirement limit"),
                CancellationSupport::Supported,
            )
            .expect("skill is valid"),
            &capability_registry(),
        )
        .expect("skill fits");
    registry
}

fn gripper_edge() -> AgentEdge {
    let capabilities = capability_registry();
    let mut skills = SkillRegistry::new(
        RegistryCapacity::new(1).expect("capacity"),
        kinetra_core::SkillRequirementLimit::new(1).expect("requirement limit"),
    );
    skills
        .register(
            SkillDescriptor::new(
                SKILL,
                SkillRevision::new(1).expect("revision"),
                &[CAPABILITY],
                kinetra_core::SkillRequirementLimit::new(1).expect("requirement limit"),
                CancellationSupport::Supported,
            )
            .expect("skill is valid"),
            &capabilities,
        )
        .expect("skill fits");
    AgentEdge::new(
        capabilities,
        skills,
        RegistryCapacity::new(1).expect("capacity"),
    )
    .expect("edge is valid")
}

fn edge() -> AgentEdge {
    AgentEdge::new(
        capability_registry(),
        skill_registry(),
        RegistryCapacity::new(1).expect("capacity"),
    )
    .expect("edge is valid")
}

fn session(valid_until: u64) -> AgentSession {
    AgentSession::new(
        edge(),
        PRINCIPAL,
        SessionLease::new(SESSION, time(10), time(valid_until)).expect("session lease is valid"),
    )
}

fn motion_invocation() -> MotionSkillInvocation {
    MotionSkillInvocation::move_to(
        PlanarPose::new(kinetra_core::FrameId::from_u128(70), 1.0, 0.0, 0.0)
            .expect("pose is finite"),
    )
}

fn evidence() -> CapabilityEvidence {
    CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(1)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(100),
    )
    .expect("evidence is valid")
}

fn progress(
    invocation_id: InvocationId,
    version: SkillProgressVersion,
    phase: SkillRunPhase,
) -> SkillRunProgress {
    SkillRunProgress::new(
        ExecutionId::from_u128(1),
        invocation_id,
        version,
        time(20),
        PlanStepCount::new(1),
        PlanStepCount::new(0),
        None,
        None,
        phase,
    )
}

#[test]
fn agent_edge_invokes_motion_without_exposing_device_handle() {
    let mut edge = edge();
    let handle = edge
        .invoke_motion(
            InvocationId::from_u128(50),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            MotionSkillInvocation::move_to(
                PlanarPose::new(kinetra_core::FrameId::from_u128(70), 1.0, 0.0, 0.0).expect("pose"),
            ),
            evidence(),
            time(10),
            time(90),
        )
        .expect("motion invocation is admitted");

    assert_eq!(
        edge.read_invocation(handle).expect("handle is readable"),
        AgentInvocationStatus::Pending {
            skill_id: SKILL,
            revision: SkillRevision::new(1).expect("revision"),
            execution_id: ExecutionId::from_u128(1),
        }
    );
    assert!(matches!(
        edge.request(handle),
        Ok(AgentSkillRequest::Motion(_))
    ));
    assert_eq!(
        edge.capabilities().capabilities()[0].capability_id(),
        CAPABILITY
    );
}

#[test]
fn agent_edge_is_bounded_and_rejects_wrong_session() {
    let mut edge = edge();
    let first = edge
        .invoke_motion(
            InvocationId::from_u128(51),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            MotionSkillInvocation::move_to(
                PlanarPose::new(kinetra_core::FrameId::from_u128(70), 1.0, 0.0, 0.0).expect("pose"),
            ),
            evidence(),
            time(10),
            time(90),
        )
        .expect("first invocation is admitted");
    let second = edge.invoke_motion(
        InvocationId::from_u128(52),
        PRINCIPAL,
        SESSION,
        SKILL,
        SkillRevision::new(1).expect("revision"),
        CAPABILITY,
        MotionSkillInvocation::move_to(
            PlanarPose::new(kinetra_core::FrameId::from_u128(70), 1.0, 0.0, 0.0).expect("pose"),
        ),
        evidence(),
        time(10),
        time(90),
    );
    assert_eq!(second, Err(AgentEdgeError::Busy));
    assert!(matches!(
        edge.read_invocation(AgentInvocationHandle::new(
            first.invocation_id(),
            SessionId::from_u128(999),
        )),
        Err(AgentEdgeError::SessionMismatch { .. })
    ));
}

#[test]
fn agent_edge_invokes_gripper_without_device_handle() {
    let mut edge = gripper_edge();
    let handle = edge
        .invoke_gripper(
            InvocationId::from_u128(54),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            GripperSkillInvocation::Hold {
                force: GripperForce::new(1.0).expect("force"),
            },
            evidence(),
            time(10),
            time(90),
        )
        .expect("gripper invocation is admitted");
    assert!(
        matches!(edge.request(handle), Ok(AgentSkillRequest::Gripper(request))
        if request.execution_request().intent()
            == kinetra_core::GripperIntent::Hold {
                force: GripperForce::new(1.0).expect("force")
            })
    );
}

#[test]
fn agent_edge_settles_only_matching_receipt() {
    let mut edge = edge();
    let handle = edge
        .invoke_motion(
            InvocationId::from_u128(53),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            MotionSkillInvocation::move_to(
                PlanarPose::new(kinetra_core::FrameId::from_u128(70), 1.0, 0.0, 0.0).expect("pose"),
            ),
            evidence(),
            time(10),
            time(90),
        )
        .expect("invocation is admitted");
    let receipt = SkillRunReceipt::new(
        ExecutionId::from_u128(1),
        handle.invocation_id(),
        SkillRunOutcome::Succeeded,
        time(20),
        PlanStepCount::new(0),
        Vec::new().into_boxed_slice(),
    );
    edge.settle(handle, receipt.clone())
        .expect("receipt matches");
    assert_eq!(
        edge.read_invocation(handle).expect("terminal is readable"),
        AgentInvocationStatus::Terminal(receipt)
    );
}

#[test]
fn agent_edge_retains_monotonic_progress_and_settles_after_progress() {
    let mut edge = edge();
    let handle = edge
        .invoke_motion(
            InvocationId::from_u128(64),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(10),
            time(90),
        )
        .expect("invocation is admitted");
    let initial = progress(
        handle.invocation_id(),
        SkillProgressVersion::INITIAL,
        SkillRunPhase::Ready,
    );
    edge.publish_progress(handle, initial)
        .expect("initial progress");
    edge.publish_progress(handle, initial)
        .expect("identical replay is idempotent");
    assert_eq!(
        edge.read_invocation(handle).expect("progress is readable"),
        AgentInvocationStatus::Progress(initial)
    );

    let next_version = SkillProgressVersion::INITIAL
        .checked_next()
        .expect("version");
    let next = progress(
        handle.invocation_id(),
        next_version,
        SkillRunPhase::Succeeded,
    );
    edge.publish_progress(handle, next).expect("new progress");
    assert_eq!(
        edge.publish_progress(handle, initial),
        Err(AgentEdgeError::ProgressRegression {
            expected_at_least: next_version,
            actual: SkillProgressVersion::INITIAL,
        })
    );
    let conflict = progress(handle.invocation_id(), next_version, SkillRunPhase::Failed);
    assert_eq!(
        edge.publish_progress(handle, conflict),
        Err(AgentEdgeError::ProgressConflict(next_version))
    );

    let receipt = SkillRunReceipt::new(
        ExecutionId::from_u128(1),
        handle.invocation_id(),
        SkillRunOutcome::Succeeded,
        time(30),
        PlanStepCount::new(1),
        Vec::new().into_boxed_slice(),
    );
    edge.settle(handle, receipt.clone())
        .expect("settles after progress");
    assert_eq!(
        edge.read_invocation(handle).expect("terminal is readable"),
        AgentInvocationStatus::Terminal(receipt)
    );
    assert_eq!(
        edge.publish_progress(handle, next),
        Err(AgentEdgeError::AlreadyTerminal)
    );
}

#[test]
fn agent_edge_rejects_multi_capability_skill_with_single_evidence_argument() {
    let second_capability = CapabilityId::from_u128(11);
    let mut capabilities = CapabilityRegistry::new(RegistryCapacity::new(2).expect("capacity"));
    capabilities
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("first capability");
    capabilities
        .register(CapabilityDescriptor::new(
            second_capability,
            DeviceId::from_u128(901),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("second capability");
    let mut skills = SkillRegistry::new(
        RegistryCapacity::new(1).expect("capacity"),
        kinetra_core::SkillRequirementLimit::new(2).expect("requirement limit"),
    );
    skills
        .register(
            SkillDescriptor::new(
                SKILL,
                SkillRevision::new(1).expect("revision"),
                &[CAPABILITY, second_capability],
                kinetra_core::SkillRequirementLimit::new(2).expect("requirement limit"),
                CancellationSupport::Supported,
            )
            .expect("multi-capability skill"),
            &capabilities,
        )
        .expect("skill registration");
    let mut edge = AgentEdge::new(
        capabilities,
        skills,
        RegistryCapacity::new(1).expect("capacity"),
    )
    .expect("edge");
    assert_eq!(
        edge.invoke_motion(
            InvocationId::from_u128(65),
            PRINCIPAL,
            SESSION,
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(10),
            time(90),
        ),
        Err(AgentEdgeError::AmbiguousCapabilityScope {
            skill_id: SKILL,
            required: 2,
        })
    );
}

#[test]
fn agent_session_binds_principal_and_lease_before_admission() {
    let mut session = session(100);
    let handle = session
        .invoke_motion(
            InvocationId::from_u128(60),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(20),
            time(90),
        )
        .expect("live lease admits invocation");

    assert_eq!(handle.session_id(), SESSION);
    assert_eq!(session.principal_id(), PRINCIPAL);
    assert!(matches!(
        session.request(handle),
        Ok(AgentSkillRequest::Motion(request))
            if request.proposal().principal_id() == PRINCIPAL
                && request.proposal().session_id() == SESSION
    ));
}

#[test]
fn agent_session_rejects_expiry_and_deadline_overrun_without_using_edge_capacity() {
    let mut expired = session(20);
    assert!(matches!(
        expired.invoke_motion(
            InvocationId::from_u128(61),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(20),
            time(20),
        ),
        Err(AgentSessionError::SessionExpired { .. })
    ));

    let mut overrun = session(80);
    assert!(matches!(
        overrun.invoke_motion(
            InvocationId::from_u128(62),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(20),
            time(81),
        ),
        Err(AgentSessionError::DeadlineBeyondLease { .. })
    ));
    let handle = overrun
        .invoke_motion(
            InvocationId::from_u128(63),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(20),
            time(80),
        )
        .expect("boundary deadline remains inside half-open lease");
    assert_eq!(handle.invocation_id(), InvocationId::from_u128(63));
}

#[test]
fn agent_session_renewal_strictly_extends_the_same_session() {
    let mut session = session(30);
    session
        .renew(time(20), time(60))
        .expect("renewal extends lease");
    assert_eq!(session.lease().valid_until(), time(60));
    assert!(matches!(
        session.renew(time(60), time(90)),
        Err(AgentSessionError::Lease(
            SessionLeaseError::AlreadyExpired { .. }
        ))
    ));
}

#[test]
fn agent_session_revocation_is_idempotent_and_snapshots_active_work() {
    let mut session = session(100);
    let handle = session
        .invoke_motion(
            InvocationId::from_u128(66),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(20),
            time(90),
        )
        .expect("invocation");
    let revoked = session.revoke(time(30)).expect("revocation");
    assert_eq!(revoked.session_id(), SESSION);
    assert_eq!(revoked.revoked_at(), time(30));
    assert_eq!(revoked.active_invocations(), &[handle]);
    assert_eq!(session.revocation(), Some(&revoked));
    assert_eq!(session.revoke(time(30)).expect("idempotent"), revoked);
    assert_eq!(
        session.revoke(time(31)),
        Err(AgentSessionError::RevocationConflict {
            revoked_at: time(30),
            attempted_at: time(31),
        })
    );
    assert!(matches!(
        session.renew(time(40), time(120)),
        Err(AgentSessionError::SessionRevoked { revoked_at }) if revoked_at == time(30)
    ));
    assert!(matches!(
        session.invoke_motion(
            InvocationId::from_u128(67),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            motion_invocation(),
            evidence(),
            time(40),
            time(90),
        ),
        Err(AgentSessionError::SessionRevoked { revoked_at }) if revoked_at == time(30)
    ));

    let progress = progress(
        handle.invocation_id(),
        SkillProgressVersion::INITIAL,
        SkillRunPhase::Ready,
    );
    session
        .publish_progress(handle, progress)
        .expect("trusted progress remains allowed");
    let receipt = SkillRunReceipt::new(
        ExecutionId::from_u128(1),
        handle.invocation_id(),
        SkillRunOutcome::Cancelled,
        time(50),
        PlanStepCount::new(1),
        Vec::new().into_boxed_slice(),
    );
    session
        .settle(handle, receipt)
        .expect("trusted settlement remains allowed");
    let post_settlement = session.revoke(time(30)).expect("same evidence");
    assert_eq!(post_settlement.active_invocations(), &[handle]);
}

#[test]
fn agent_session_rejects_backdated_or_cross_clock_revocation() {
    let mut session = session(100);
    assert!(matches!(
        session.revoke(time(9)),
        Err(AgentSessionError::InvalidRevocationTime(_))
    ));
    assert!(matches!(
        session.revoke(Timestamp::from_nanos(
            ClockDomain::monotonic(2).expect("clock"),
            20,
        )),
        Err(AgentSessionError::InvalidRevocationTime(_))
    ));
}

fn world_invocation(
    class: kinetra_core::WorldEntityClass,
    frame: kinetra_core::FrameId,
    confidence: f64,
    expiry: u64,
) -> WorldMotionSkillInvocation {
    use kinetra_core::{
        StateSourceId, StateVersion, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId,
        WorldEntityRecord, WorldEntitySelection, WorldSceneRevision,
    };
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(80),
        class,
        WorldEntityGeometry::point(PlanarPose::new(frame, 1.0, 2.0, 0.5).expect("pose")),
        WorldEntityConfidence::new(confidence).expect("confidence"),
        StateVersion::new(5),
        StateSourceId::from_u128(81),
        time(1),
        time(expiry),
    )
    .expect("record");
    WorldMotionSkillInvocation::new(WorldEntitySelection::new(
        record,
        WorldSceneRevision::new(7),
    ))
}

fn world_profile() -> WorldMotionProfile {
    WorldMotionProfile::new(
        kinetra_core::FrameId::from_u128(70),
        kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence"),
    )
}

fn valid_world_invocation() -> WorldMotionSkillInvocation {
    world_invocation(
        kinetra_core::WorldEntityClass::Landmark,
        kinetra_core::FrameId::from_u128(70),
        0.9,
        100,
    )
}

fn invoke_world(
    session: &mut AgentSession,
    invocation: WorldMotionSkillInvocation,
    invoked_at: u64,
    deadline: u64,
) -> Result<AgentInvocationHandle, AgentSessionError> {
    session.invoke_world_motion(
        InvocationId::from_u128(50),
        SKILL,
        SkillRevision::new(1).expect("revision"),
        CAPABILITY,
        invocation,
        world_profile(),
        evidence(),
        time(invoked_at),
        time(deadline),
    )
}

#[test]
fn agent_world_admission_preserves_complete_selection_and_fixed_session_scope() {
    let mut session = session(100);
    let call = valid_world_invocation();
    let handle = invoke_world(&mut session, call, 10, 90).expect("admit selection");
    let AgentSkillRequest::WorldMotion(request) =
        session.request(handle).expect("retained request")
    else {
        panic!("World admission must not become coordinate motion");
    };
    let proposal = request.proposal();
    assert_eq!(proposal.intent().selection(), call.selection());
    assert_eq!(
        proposal.intent().target(),
        call.selection().record().geometry().pose()
    );
    assert_eq!(proposal.principal_id(), PRINCIPAL);
    assert_eq!(proposal.session_id(), SESSION);
    assert_eq!(proposal.capability_id(), CAPABILITY);
    assert_eq!(proposal.execution_id(), ExecutionId::from_u128(1));
    assert_eq!(proposal.intent_id(), IntentId::from_u128(1));
    assert_eq!(proposal.deadline(), time(90));
    assert_eq!(request.requested_at(), time(10));
    assert_eq!(request.device_id(), DEVICE);
    assert_eq!(
        AgentSkillRequest::WorldMotion(request).invocation_id(),
        handle.invocation_id()
    );
    assert_eq!(AgentSkillRequest::WorldMotion(request).skill_id(), SKILL);
    assert_eq!(
        AgentSkillRequest::WorldMotion(request).revision(),
        SkillRevision::new(1).expect("revision")
    );
    assert_eq!(session.capabilities().skills()[0].skill_id(), SKILL);
}

#[test]
fn agent_world_rejected_evidence_never_consumes_table_or_execution_identity() {
    use kinetra_core::{FrameId, WorldEntityClass};
    for invalid in [
        world_invocation(WorldEntityClass::Object, FrameId::from_u128(70), 0.9, 100),
        world_invocation(WorldEntityClass::Landmark, FrameId::from_u128(71), 0.9, 100),
        world_invocation(
            WorldEntityClass::Landmark,
            FrameId::from_u128(70),
            0.79,
            100,
        ),
        world_invocation(WorldEntityClass::Landmark, FrameId::from_u128(70), 0.9, 10),
        world_invocation(WorldEntityClass::Landmark, FrameId::from_u128(70), 0.9, 89),
    ] {
        let mut session = session(100);
        assert!(matches!(
            invoke_world(&mut session, invalid, 10, 90),
            Err(AgentSessionError::Edge(AgentEdgeError::WorldSkill(_)))
        ));
        let handle = invoke_world(&mut session, valid_world_invocation(), 10, 90)
            .expect("same slot and invocation remain available");
        assert!(matches!(session.read_invocation(handle),
            Ok(AgentInvocationStatus::Pending { execution_id, .. }) if execution_id == ExecutionId::from_u128(1)));
    }
}

#[test]
fn agent_world_deadline_cannot_exceed_capability_even_with_long_entity_and_lease() {
    let mut session = session(200);
    let call = world_invocation(
        kinetra_core::WorldEntityClass::Landmark,
        kinetra_core::FrameId::from_u128(70),
        0.9,
        200,
    );
    assert_eq!(
        invoke_world(&mut session, call, 10, 101),
        Err(AgentSessionError::Edge(AgentEdgeError::WorldSkill(
            WorldMotionSkillError::CapabilityDeadlineExtended
        )))
    );
    let handle = invoke_world(&mut session, call, 10, 100).expect("inclusive evidence bound");
    assert!(
        matches!(session.request(handle), Ok(AgentSkillRequest::WorldMotion(request))
        if request.proposal().deadline() == time(100))
    );
}

#[test]
fn agent_world_session_expiry_revocation_and_lease_deadline_reject_before_admission() {
    let mut expired = session(90);
    assert!(matches!(
        invoke_world(&mut expired, valid_world_invocation(), 90, 90),
        Err(AgentSessionError::SessionExpired { .. })
    ));
    let mut revoked = session(100);
    revoked.revoke(time(10)).expect("revoke");
    assert!(matches!(
        invoke_world(&mut revoked, valid_world_invocation(), 10, 90),
        Err(AgentSessionError::SessionRevoked { .. })
    ));
    let mut bounded = session(80);
    assert!(matches!(
        invoke_world(&mut bounded, valid_world_invocation(), 10, 90),
        Err(AgentSessionError::DeadlineBeyondLease { .. })
    ));
    let handle = invoke_world(&mut bounded, valid_world_invocation(), 10, 80)
        .expect("rejected request consumes no slot");
    assert!(
        matches!(bounded.read_invocation(handle), Ok(AgentInvocationStatus::Pending { execution_id, .. })
        if execution_id == ExecutionId::from_u128(1))
    );
}

#[test]
fn agent_world_duplicate_busy_and_foreign_handle_are_bounded() {
    let mut session = session(100);
    let handle = invoke_world(&mut session, valid_world_invocation(), 10, 90).expect("admit");
    assert_eq!(
        invoke_world(&mut session, valid_world_invocation(), 10, 90),
        Err(AgentSessionError::Edge(
            AgentEdgeError::DuplicateInvocation(handle)
        ))
    );
    assert_eq!(
        session.invoke_world_motion(
            InvocationId::from_u128(51),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            CAPABILITY,
            valid_world_invocation(),
            world_profile(),
            evidence(),
            time(10),
            time(90)
        ),
        Err(AgentSessionError::Edge(AgentEdgeError::Busy))
    );
    let foreign = AgentInvocationHandle::new(handle.invocation_id(), SessionId::from_u128(99));
    assert!(matches!(
        session.request(foreign),
        Err(AgentSessionError::Edge(
            AgentEdgeError::SessionMismatch { .. }
        ))
    ));
    assert!(matches!(
        session.request(handle),
        Ok(AgentSkillRequest::WorldMotion(_))
    ));
}

#[test]
fn commissioned_identity_start_preserves_original_world_request_and_rejects_zero() {
    let capacity = RegistryCapacity::new(1).expect("capacity");
    for (execution, intent) in [(0, 5), (4, 0)] {
        assert!(matches!(
            AgentEdge::new_with_identity_start(
                capability_registry(),
                skill_registry(),
                capacity,
                ExecutionId::from_u128(execution),
                IntentId::from_u128(intent),
            ),
            Err(AgentEdgeError::InvalidIdentityStart)
        ));
    }
    let edge = AgentEdge::new_with_identity_start(
        capability_registry(),
        skill_registry(),
        capacity,
        ExecutionId::from_u128(400),
        IntentId::from_u128(500),
    )
    .expect("disjoint commissioned identities");
    let mut session = AgentSession::new(
        edge,
        PRINCIPAL,
        SessionLease::new(SESSION, time(0), time(100)).expect("lease"),
    );
    let call = valid_world_invocation();
    let handle = invoke_world(&mut session, call, 10, 90).expect("original World admission");
    let AgentSkillRequest::WorldMotion(request) = session.request(handle).expect("retained") else {
        panic!("original request family");
    };
    assert_eq!(
        request.proposal().execution_id(),
        ExecutionId::from_u128(400)
    );
    assert_eq!(request.proposal().intent_id(), IntentId::from_u128(500));
    assert_eq!(request.proposal().intent().selection(), call.selection());
    assert_eq!(request.proposal().deadline(), time(90));
}

#[test]
fn commissioned_identity_exhaustion_does_not_advance_either_counter_or_claim_slot() {
    let mut edge = AgentEdge::new_with_identity_start(
        capability_registry(),
        skill_registry(),
        RegistryCapacity::new(1).expect("capacity"),
        ExecutionId::from_u128(400),
        IntentId::from_u128(u128::MAX),
    )
    .expect("finite commissioned range");
    for _ in 0..2 {
        assert!(matches!(
            edge.invoke_world_motion(
                InvocationId::from_u128(50),
                PRINCIPAL,
                SESSION,
                SKILL,
                SkillRevision::new(1).expect("revision"),
                CAPABILITY,
                valid_world_invocation(),
                world_profile(),
                evidence(),
                time(10),
                time(90),
            ),
            Err(AgentEdgeError::IdentityExhausted)
        ));
        assert_eq!(edge.next_execution_id, 400);
        assert_eq!(edge.next_intent_id, u128::MAX);
        assert!(edge.invocations.iter().all(Option::is_none));
    }
}
