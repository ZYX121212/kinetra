use super::*;
use crate::{
    ActionId, AuthorityDecision, AuthorityEvaluation, ClockDomain, CommandSafetyDecision,
    ResourceCapacity, ResourceGeneration, ResourceId, ResourceRequest, SafetyReason, SafetyRuleId,
    StateSourceId, StateVersion, TimeError,
};

const ACTION: ActionId = ActionId::from_u128(1);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(2);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(3);
const DEVICE: DeviceId = DeviceId::from_u128(4);
const EXECUTION: ExecutionId = ExecutionId::from_u128(5);
const INTENT: IntentId = IntentId::from_u128(6);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(7);
const RULE: SafetyRuleId = SafetyRuleId::from_u128(8);
const SOURCE: StateSourceId = StateSourceId::from_u128(9);
const RESOURCE: ResourceId = ResourceId::from_u128(10);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn evaluation(at: u64, version: u64) -> SafetyEvaluation {
    SafetyEvaluation::new(time(at), SOURCE, StateVersion::new(version))
}

fn finding(reason: SafetyReason) -> SafetyFinding {
    SafetyFinding::new(RULE, reason, evaluation(10, 1))
}

fn evidence() -> PermitStateEvidence {
    let decision = IntentSafetyDecision::Allow {
        evaluation: evaluation(10, 1),
        intent: 1_u8,
    };
    PermitStateEvidence::from_intent_decision(&decision)
        .expect("allowed intent produces permit evidence")
}

fn authority_grant(evaluated_at: u64, valid_until: u64) -> AuthorityGrant {
    let evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(evaluated_at),
        time(valid_until),
    )
    .expect("test authority validity is coherent");
    AuthorityDecision::Allow { evaluation }
        .into_grant()
        .expect("allowed authority produces a grant")
}

fn permit_with_limit(limit: u32) -> ExecutionPermit {
    let use_limit = PermitUseLimit::new(limit).expect("test use limit is non-zero");
    let validity = PermitValidity::new(time(20), time(100), use_limit)
        .expect("test validity interval is coherent");
    ExecutionPermit::issue(
        EXECUTION,
        INTENT,
        authority_grant(15, 100),
        OrphanBehavior::ControlledStop,
        validity,
        evidence(),
    )
    .expect("issuance follows intent-safety evidence")
}

fn approved(evaluated_at: u64, source: StateSourceId, version: u64) -> SafetyApprovedAction<u8> {
    CommandSafetyDecision::Allow {
        action: 42_u8,
        evaluation: SafetyEvaluation::new(time(evaluated_at), source, StateVersion::new(version)),
    }
    .into_approved(ACTION)
    .expect("allow decision is command-safe")
}

fn permitted(used_at: u64) -> PermittedAction<u8> {
    permit_with_limit(1)
        .authorize(approved(30, SOURCE, 2), time(used_at))
        .expect("test action is authorized inside the permit interval")
}

fn resource_lease(execution: ExecutionId, valid_until: u64) -> ResourceLease {
    let request = ResourceRequest::new(
        RESOURCE,
        ResourceGeneration::new(1).expect("resource generation is non-zero"),
        execution,
        ResourceCapacity::new(1).expect("resource capacity is non-zero"),
        1,
        time(10),
        time(valid_until),
    )
    .expect("resource request is coherent");
    ResourceLease::from_request(request, time(20))
}

#[test]
fn test_use_limit_rejects_zero() {
    assert_eq!(
        PermitUseLimit::new(0),
        Err(PermitCreationError::ZeroUseLimit)
    );
}

#[test]
fn test_validity_rejects_empty_half_open_interval() {
    let limit = PermitUseLimit::new(1).expect("one use is valid");

    assert_eq!(
        PermitValidity::new(time(20), time(20), limit),
        Err(PermitCreationError::EmptyValidity)
    );
}

#[test]
fn test_rejected_intent_cannot_produce_permit_evidence() {
    let finding = finding(SafetyReason::Unauthorized);
    let decision = IntentSafetyDecision::<u8>::Reject { finding };

    assert_eq!(
        PermitStateEvidence::from_intent_decision(&decision),
        Err(PermitEvidenceError::IntentRejected(finding))
    );
}

#[test]
fn test_issue_rejects_intent_safety_evidence_from_the_future() {
    let limit = PermitUseLimit::new(1).expect("one use is valid");
    let validity = PermitValidity::new(time(20), time(100), limit)
        .expect("test validity interval is coherent");
    let decision = IntentSafetyDecision::Allow {
        evaluation: evaluation(21, 1),
        intent: 1_u8,
    };
    let evidence = PermitStateEvidence::from_intent_decision(&decision)
        .expect("allowed intent produces evidence");

    assert!(matches!(
        ExecutionPermit::issue(
            EXECUTION,
            INTENT,
            authority_grant(15, 100),
            OrphanBehavior::ControlledStop,
            validity,
            evidence,
        ),
        Err(PermitCreationError::InvalidEvidenceTime(
            TimeError::BeforeStart { .. }
        ))
    ));
}

#[test]
fn test_issue_rejects_permit_beyond_authority_deadline() {
    let limit = PermitUseLimit::new(1).expect("one use is valid");
    let validity = PermitValidity::new(time(20), time(100), limit)
        .expect("test validity interval is coherent");

    assert_eq!(
        ExecutionPermit::issue(
            EXECUTION,
            INTENT,
            authority_grant(15, 99),
            OrphanBehavior::ControlledStop,
            validity,
            evidence(),
        ),
        Err(PermitCreationError::ExceedsAuthorityValidity {
            authority_valid_until: time(99),
            permit_expires_at: time(100),
        })
    );
}

#[test]
fn test_resource_lease_is_bound_to_permit_and_action_evidence() {
    let limit = PermitUseLimit::new(1).expect("one use is valid");
    let validity = PermitValidity::new(time(20), time(100), limit)
        .expect("test validity interval is coherent");
    let lease = resource_lease(EXECUTION, 100);
    let mut permit = ExecutionPermit::issue_with_resource(
        EXECUTION,
        INTENT,
        authority_grant(15, 100),
        OrphanBehavior::ControlledStop,
        validity,
        evidence(),
        lease,
    )
    .expect("resource lease covers permit");
    assert_eq!(permit.resource_lease(), Some(lease));
    let action = permit
        .authorize(approved(30, SOURCE, 2), time(40))
        .expect("live resource permits use");
    assert_eq!(action.evidence().resource_lease(), Some(lease));
}

#[test]
fn test_resource_lease_rejects_execution_or_interval_substitution() {
    let limit = PermitUseLimit::new(1).expect("one use is valid");
    let validity = PermitValidity::new(time(20), time(100), limit)
        .expect("test validity interval is coherent");
    assert!(matches!(
        ExecutionPermit::issue_with_resource(
            EXECUTION,
            INTENT,
            authority_grant(15, 100),
            OrphanBehavior::ControlledStop,
            validity,
            evidence(),
            resource_lease(ExecutionId::from_u128(99), 100),
        ),
        Err(PermitCreationError::ResourceExecutionMismatch { .. })
    ));
    assert!(matches!(
        ExecutionPermit::issue_with_resource(
            EXECUTION,
            INTENT,
            authority_grant(15, 100),
            OrphanBehavior::ControlledStop,
            validity,
            evidence(),
            resource_lease(EXECUTION, 99),
        ),
        Err(PermitCreationError::ResourceValidityMismatch { .. })
    ));
}

#[test]
fn test_authorize_binds_identity_scope_and_command_evidence() {
    let mut permit = permit_with_limit(2);
    let permitted = permit
        .authorize(approved(30, SOURCE, 2), time(40))
        .expect("fresh causally ordered approval is authorized");

    assert_eq!(permitted.action(), &42);
    assert_eq!(permitted.action_id(), ACTION);
    assert_eq!(permitted.subject().execution_id(), EXECUTION);
    assert_eq!(permitted.subject().intent_id(), INTENT);
    assert_eq!(permitted.subject().principal_id(), PRINCIPAL);
    assert_eq!(permitted.subject().authority_id(), AUTHORITY);
    assert_eq!(permitted.scope().capability_id(), CAPABILITY);
    assert_eq!(permitted.scope().device_id(), DEVICE);
    assert_eq!(
        permitted.scope().orphan_behavior(),
        OrphanBehavior::ControlledStop
    );
    assert_eq!(permitted.command_evaluation(), evaluation(30, 2));
    assert_eq!(permitted.used_at(), time(40));
    assert_eq!(permit.remaining_uses(), 1);
}

#[test]
fn test_authorize_expires_at_exclusive_deadline_without_consuming_use() {
    let mut permit = permit_with_limit(1);

    assert_eq!(
        permit.authorize(approved(90, SOURCE, 2), time(100)),
        Err(PermitUseError::Expired {
            expires_at: time(100),
            used_at: time(100),
        })
    );
    assert_eq!(permit.remaining_uses(), 1);
}

#[test]
fn test_authorize_rejects_reuse_after_limit() {
    let mut permit = permit_with_limit(1);
    permit
        .authorize(approved(30, SOURCE, 1), time(40))
        .expect("first use is valid");

    assert_eq!(
        permit.authorize(approved(50, SOURCE, 2), time(60)),
        Err(PermitUseError::Exhausted)
    );
}

#[test]
fn test_authorize_rejects_unrelated_state_owner_without_consuming_use() {
    let mut permit = permit_with_limit(1);
    let other_source = StateSourceId::from_u128(99);

    assert_eq!(
        permit.authorize(approved(30, other_source, 2), time(40)),
        Err(PermitUseError::StateSourceMismatch {
            permit_source: SOURCE,
            command_source: other_source,
        })
    );
    assert_eq!(permit.remaining_uses(), 1);
}

#[test]
fn test_authorize_rejects_regressed_state_version() {
    let mut permit = permit_with_limit(1);
    permit.evidence = PermitStateEvidence {
        evaluation: evaluation(10, 3),
        finding: None,
    };

    assert_eq!(
        permit.authorize(approved(30, SOURCE, 2), time(40)),
        Err(PermitUseError::StateVersionRegressed {
            permit_version: StateVersion::new(3),
            command_version: StateVersion::new(2),
        })
    );
}

#[test]
fn test_authorize_rejects_command_safety_before_permit_issuance() {
    let mut permit = permit_with_limit(1);

    assert!(matches!(
        permit.authorize(approved(19, SOURCE, 2), time(40)),
        Err(PermitUseError::InvalidTime {
            relation: PermitTimeRelation::SafetyAfterIssuance,
            ..
        })
    ));
}

#[test]
fn test_authorize_rejects_use_before_command_safety() {
    let mut permit = permit_with_limit(1);

    assert!(matches!(
        permit.authorize(approved(50, SOURCE, 2), time(40)),
        Err(PermitUseError::InvalidTime {
            relation: PermitTimeRelation::UseAfterSafety,
            ..
        })
    ));
}

#[test]
fn test_authorize_dispatch_binds_valid_physical_instant() {
    let dispatchable = permitted(40)
        .authorize_dispatch(time(99))
        .expect("dispatch before the exclusive deadline is valid");

    assert_eq!(dispatchable.action(), &42);
    assert_eq!(dispatchable.action_id(), ACTION);
    assert_eq!(dispatchable.subject().execution_id(), EXECUTION);
    assert_eq!(dispatchable.scope().device_id(), DEVICE);
    assert_eq!(dispatchable.used_at(), time(40));
    assert_eq!(dispatchable.dispatched_at(), time(99));
    assert_eq!(dispatchable.evidence().validity().expires_at(), time(100));
}

#[test]
fn test_authorize_dispatch_rejects_exclusive_expiry_boundary() {
    assert_eq!(
        permitted(40).authorize_dispatch(time(100)),
        Err(PermitDispatchError::Expired {
            dispatched_at: time(100),
            expires_at: time(100),
        })
    );
}

#[test]
fn test_authorize_dispatch_rejects_backdated_instant() {
    assert_eq!(
        permitted(40).authorize_dispatch(time(39)),
        Err(PermitDispatchError::InvalidTime {
            relation: PermitDispatchTimeRelation::DispatchAfterUse,
            error: TimeError::BeforeStart {
                start_nanos: 40,
                end_nanos: 39,
            },
        })
    );
}

#[test]
fn test_authorize_dispatch_rejects_another_clock_domain() {
    assert_eq!(
        permitted(40).authorize_dispatch(Timestamp::from_nanos(
            ClockDomain::simulation(1).expect("clock identity is non-zero"),
            41
        )),
        Err(PermitDispatchError::InvalidTime {
            relation: PermitDispatchTimeRelation::DispatchAfterUse,
            error: TimeError::ClockDomainMismatch {
                start: ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                end: ClockDomain::simulation(1).expect("clock identity is non-zero"),
            },
        })
    );
}
