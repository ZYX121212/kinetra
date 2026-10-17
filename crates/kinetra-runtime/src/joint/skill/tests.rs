use super::*;
use crate::RegistryCapacity;
use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ClockDomain,
    ConfigurationRevision, ExecutionId, Health, HealthStatus, IntentId, InvocationId,
    LifecycleState, OperatingMode, PrincipalId, SessionId, SkillId, SkillRequirementLimit,
    SkillRevision,
};

const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
const DEVICE: DeviceId = DeviceId::from_u128(2);
const SESSION: SessionId = SessionId::from_u128(8);
fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), nanos)
}
fn registry() -> CapabilityRegistry {
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    registry
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("registration");
    registry
}
fn skill(revision: u64) -> JointSkill {
    JointSkill::new(
        SkillDescriptor::new(
            SkillId::from_u128(3),
            SkillRevision::new(revision).expect("revision"),
            &[CAPABILITY],
            SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("descriptor"),
    )
}
fn context() -> SkillContext {
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(10)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(30),
    )
    .expect("evidence");
    let availability = registry()
        .get(CAPABILITY)
        .expect("registered")
        .evaluate(evidence, time(15))
        .expect("available");
    SkillContext::new(
        InvocationId::from_u128(4),
        ExecutionId::from_u128(5),
        IntentId::from_u128(6),
        SkillId::from_u128(3),
        SkillRevision::new(1).expect("revision"),
        PrincipalId::from_u128(7),
        SESSION,
        CAPABILITY,
        time(15),
        time(40),
        availability,
    )
    .expect("context")
}
fn lease(session: SessionId, expires: u64) -> SessionLease {
    SessionLease::new(session, time(10), time(expires)).expect("lease")
}

#[test]
fn skill_preserves_signed_target_and_causal_identity_then_derives_registered_scope() {
    for angle in [-0.2, 0.2] {
        let target = JointAngle::new(angle).expect("target");
        let proposal = skill(1).propose(&target, context()).expect("proposal");
        let request =
            JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 35), time(16))
                .expect("trusted input");
        assert_eq!(request.device_id(), DEVICE);
        assert_eq!(request.requested_at(), time(16));
        assert_eq!(request.lease().session_id(), SESSION);
        let retained = request.proposal();
        assert_eq!(*retained.intent(), JointIntent::MoveTo(target));
        assert_eq!(retained.invocation_id(), InvocationId::from_u128(4));
        assert_eq!(retained.execution_id(), ExecutionId::from_u128(5));
        assert_eq!(retained.intent_id(), IntentId::from_u128(6));
        assert_eq!(retained.principal_id(), PrincipalId::from_u128(7));
        assert_eq!(retained.availability(), proposal.availability());
    }
    assert!(
        skill(2).propose(&JointAngle::ZERO, context()).is_err(),
        "another revision cannot use this invocation"
    );
}

#[test]
fn bridge_rejects_foreign_session_expiry_stale_evidence_and_unregistered_scope() {
    let proposal = skill(1)
        .propose(&JointAngle::ZERO, context())
        .expect("proposal");
    assert!(matches!(
        JointSkillRequest::from_proposal(
            proposal,
            &registry(),
            lease(SessionId::from_u128(99), 35),
            time(16)
        ),
        Err(JointSkillRequestError::SessionMismatch)
    ));
    assert!(matches!(
        JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 20), time(20)),
        Err(JointSkillRequestError::SessionExpired)
    ));
    assert!(matches!(
        JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 50), time(40)),
        Err(JointSkillRequestError::ProposalExpired)
    ));
    assert!(matches!(
        JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 50), time(30)),
        Err(JointSkillRequestError::Capability(_))
    ));
    let empty = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    assert!(matches!(
        JointSkillRequest::from_proposal(proposal, &empty, lease(SESSION, 35), time(16)),
        Err(JointSkillRequestError::Unregistered(CAPABILITY))
    ));
    assert!(matches!(
        JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 35), time(14)),
        Err(JointSkillRequestError::Time(_))
    ));
}

#[test]
fn semantic_proposal_does_not_authorize_an_out_of_envelope_target() {
    use kinetra_core::{
        JointCurrent, JointLimits, JointObservation, JointState, JointVelocity, SafetyRuleId,
        StateSourceId, StateVersion,
    };
    let proposal = skill(1)
        .propose(&JointAngle::new(2.0).expect("finite target"), context())
        .expect("semantic proposal only");
    let request =
        JointSkillRequest::from_proposal(proposal, &registry(), lease(SESSION, 35), time(16))
            .expect("scope established");
    let limits = JointLimits::new(
        JointAngle::new(-1.0).expect("minimum"),
        JointAngle::new(1.0).expect("maximum"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits");
    let safety = crate::JointSafetyRuntime::new(
        request.device_id(),
        limits,
        std::time::Duration::from_millis(100),
        SafetyRuleId::from_u128(10),
    )
    .expect("safety");
    let state = JointState::new(
        JointObservation::new(
            DEVICE,
            time(16),
            JointAngle::ZERO,
            JointVelocity::ZERO,
            JointCurrent::ZERO,
        ),
        StateSourceId::from_u128(11),
        StateVersion::new(1),
        time(30),
    )
    .expect("state");
    assert!(
        safety
            .evaluate_intent(state, request.requested_at(), *request.proposal().intent())
            .finding()
            .is_some()
    );
    assert!(
        safety
            .policy_action(state, request.requested_at(), *request.proposal().intent())
            .is_err()
    );
}
