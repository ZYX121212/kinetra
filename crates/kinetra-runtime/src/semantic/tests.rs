use kinetra_core::{
    CancellationSupport, CapabilityStatus, CapabilityUnavailableReason, ConfigurationRevision,
    DeviceId, Health, HealthStatus, LifecycleState, OperatingMode, SkillDescriptor, SkillRevision,
};

use super::*;

const CAPABILITY_A: CapabilityId = CapabilityId::from_u128(10);
const CAPABILITY_B: CapabilityId = CapabilityId::from_u128(20);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        kinetra_core::ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn capacity(value: usize) -> RegistryCapacity {
    RegistryCapacity::new(value).expect("test capacity is non-zero")
}

fn requirement_limit(value: usize) -> SkillRequirementLimit {
    SkillRequirementLimit::new(value).expect("test requirement limit is non-zero")
}

fn capability(capability_id: CapabilityId) -> CapabilityDescriptor {
    CapabilityDescriptor::new(
        capability_id,
        DeviceId::from_u128(capability_id.as_u128() + 100),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
}

fn skill(skill_id: u128, required: &[CapabilityId], limit: usize) -> SkillDescriptor {
    SkillDescriptor::new(
        SkillId::from_u128(skill_id),
        SkillRevision::new(1).expect("test revision is non-zero"),
        required,
        requirement_limit(limit),
        CancellationSupport::Unsupported,
    )
    .expect("test descriptor meets its construction limit")
}

fn evidence(
    health: HealthStatus,
    lifecycle: LifecycleState,
    mode: OperatingMode,
    valid_until: u64,
) -> CapabilityEvidence {
    CapabilityEvidence::new(
        Health::new(health, time(10)),
        lifecycle,
        mode,
        Some(ConfigurationRevision::new(1)),
        time(valid_until),
    )
    .expect("test evidence validity is coherent")
}

#[test]
fn test_registry_capacity_rejects_zero() {
    assert_eq!(RegistryCapacity::new(0), Err(RegistryError::ZeroCapacity));
}

#[test]
fn test_capability_registry_orders_discovery_by_typed_id() {
    let mut registry = CapabilityRegistry::new(capacity(2));
    registry
        .register(capability(CAPABILITY_B))
        .expect("first capability fits");
    registry
        .register(capability(CAPABILITY_A))
        .expect("second capability fits");

    let discovered: Vec<_> = registry
        .descriptors()
        .map(|descriptor| descriptor.capability_id())
        .collect();
    assert_eq!(discovered, vec![CAPABILITY_A, CAPABILITY_B]);
}

#[test]
fn test_agent_snapshot_exposes_semantics_without_device_identity() {
    let mut capabilities = CapabilityRegistry::new(capacity(2));
    capabilities
        .register(capability(CAPABILITY_B))
        .expect("first capability fits");
    capabilities
        .register(capability(CAPABILITY_A))
        .expect("second capability fits");
    let mut skills = SkillRegistry::new(capacity(2), requirement_limit(1));
    skills
        .register(skill(20, &[CAPABILITY_B], 1), &capabilities)
        .expect("first skill fits");
    skills
        .register(skill(10, &[CAPABILITY_A], 1), &capabilities)
        .expect("second skill fits");

    let snapshot = capabilities.snapshot(&skills);
    assert_eq!(
        snapshot
            .capabilities()
            .iter()
            .map(|capability| capability.capability_id())
            .collect::<Vec<_>>(),
        vec![CAPABILITY_A, CAPABILITY_B]
    );
    assert_eq!(
        snapshot
            .skills()
            .iter()
            .map(SkillDescriptor::skill_id)
            .collect::<Vec<_>>(),
        vec![SkillId::from_u128(10), SkillId::from_u128(20)]
    );
}

#[test]
fn test_capability_registry_duplicate_is_atomic() {
    let mut registry = CapabilityRegistry::new(capacity(2));
    registry
        .register(capability(CAPABILITY_A))
        .expect("first capability fits");

    assert_eq!(
        registry.register(capability(CAPABILITY_A)),
        Err(RegistryError::DuplicateCapability(CAPABILITY_A))
    );
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.capacity(), 2);
}

#[test]
fn test_capability_registry_exhaustion_is_atomic() {
    let mut registry = CapabilityRegistry::new(capacity(1));
    registry
        .register(capability(CAPABILITY_A))
        .expect("first capability fits");

    assert_eq!(
        registry.register(capability(CAPABILITY_B)),
        Err(RegistryError::CapacityExhausted(RegistryKind::Capability))
    );
    assert!(registry.get(CAPABILITY_A).is_some());
    assert!(registry.get(CAPABILITY_B).is_none());
}

#[test]
fn test_skill_registry_unknown_dependency_is_atomic() {
    let capabilities = CapabilityRegistry::new(capacity(1));
    let mut skills = SkillRegistry::new(capacity(2), requirement_limit(2));

    assert_eq!(
        skills.register(skill(1, &[CAPABILITY_A], 2), &capabilities),
        Err(RegistryError::UnknownCapabilityDependency(CAPABILITY_A))
    );
    assert!(skills.is_empty());
}

#[test]
fn test_skill_registry_requirement_limit_is_atomic() {
    let mut capabilities = CapabilityRegistry::new(capacity(2));
    capabilities
        .register(capability(CAPABILITY_A))
        .expect("first capability fits");
    capabilities
        .register(capability(CAPABILITY_B))
        .expect("second capability fits");
    let mut skills = SkillRegistry::new(capacity(1), requirement_limit(1));

    assert_eq!(
        skills.register(skill(1, &[CAPABILITY_A, CAPABILITY_B], 2), &capabilities),
        Err(RegistryError::RequirementLimitExceeded {
            actual: 2,
            limit: 1
        })
    );
    assert!(skills.is_empty());
}

#[test]
fn test_skill_registry_orders_discovery_by_typed_id() {
    let mut capabilities = CapabilityRegistry::new(capacity(1));
    capabilities
        .register(capability(CAPABILITY_A))
        .expect("capability fits");
    let mut skills = SkillRegistry::new(capacity(2), requirement_limit(1));
    skills
        .register(skill(20, &[CAPABILITY_A], 1), &capabilities)
        .expect("first skill fits");
    skills
        .register(skill(10, &[CAPABILITY_A], 1), &capabilities)
        .expect("second skill fits");

    let discovered: Vec<_> = skills
        .descriptors()
        .map(SkillDescriptor::skill_id)
        .collect();
    assert_eq!(
        discovered,
        vec![SkillId::from_u128(10), SkillId::from_u128(20)]
    );
}

#[test]
fn test_skill_registry_duplicate_is_atomic() {
    let mut capabilities = CapabilityRegistry::new(capacity(1));
    capabilities
        .register(capability(CAPABILITY_A))
        .expect("capability fits");
    let mut skills = SkillRegistry::new(capacity(2), requirement_limit(1));
    skills
        .register(skill(1, &[CAPABILITY_A], 1), &capabilities)
        .expect("first skill fits");

    assert_eq!(
        skills.register(skill(1, &[CAPABILITY_A], 1), &capabilities),
        Err(RegistryError::DuplicateSkill(SkillId::from_u128(1)))
    );
    assert_eq!(skills.len(), 1);
}

#[test]
fn test_skill_registry_exhaustion_is_atomic() {
    let mut capabilities = CapabilityRegistry::new(capacity(1));
    capabilities
        .register(capability(CAPABILITY_A))
        .expect("capability fits");
    let mut skills = SkillRegistry::new(capacity(1), requirement_limit(1));
    skills
        .register(skill(1, &[CAPABILITY_A], 1), &capabilities)
        .expect("first skill fits");

    assert_eq!(
        skills.register(skill(2, &[CAPABILITY_A], 1), &capabilities),
        Err(RegistryError::CapacityExhausted(RegistryKind::Skill))
    );
    assert!(skills.get(SkillId::from_u128(1)).is_some());
    assert!(skills.get(SkillId::from_u128(2)).is_none());
}

#[test]
fn test_capability_evaluation_reflects_health_lifecycle_mode_and_freshness() {
    let mut registry = CapabilityRegistry::new(capacity(1));
    registry
        .register(capability(CAPABILITY_A))
        .expect("capability fits");

    let cases = [
        (
            evidence(
                HealthStatus::Unhealthy,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                30,
            ),
            CapabilityUnavailableReason::UnhealthyDevice,
        ),
        (
            evidence(
                HealthStatus::Healthy,
                LifecycleState::Degraded,
                OperatingMode::Autonomous,
                30,
            ),
            CapabilityUnavailableReason::InvalidLifecycleState,
        ),
        (
            evidence(
                HealthStatus::Healthy,
                LifecycleState::Running,
                OperatingMode::Manual,
                30,
            ),
            CapabilityUnavailableReason::OperatingModeRestriction,
        ),
        (
            evidence(
                HealthStatus::Healthy,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                20,
            ),
            CapabilityUnavailableReason::StaleEvidence,
        ),
    ];

    for (evidence, expected) in cases {
        let availability = registry
            .evaluate(CAPABILITY_A, evidence, time(20))
            .expect("evaluation time is coherent");
        assert_eq!(
            availability.status(),
            CapabilityStatus::Unavailable(expected)
        );
    }
}

#[test]
fn test_capability_registry_returns_typed_unknown_evaluation() {
    let registry = CapabilityRegistry::new(capacity(1));
    let availability = registry
        .evaluate(
            CAPABILITY_A,
            evidence(
                HealthStatus::Healthy,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                30,
            ),
            time(20),
        )
        .expect("unknown evaluation does not inspect unrelated evidence");

    assert_eq!(
        availability.status(),
        CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability)
    );
    assert_eq!(availability.evidence(), None);
}
