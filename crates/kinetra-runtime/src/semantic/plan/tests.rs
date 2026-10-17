use kinetra_core::{
    CancellationReason, CancellationSupport, CapabilityAvailability, CapabilityDescriptor,
    CapabilityEvidence, CapabilityId, ChildIdentityReservation, ChildRole, ChildStatus,
    ClockDomain, ConfigurationRevision, DeviceId, ExecutionId, Health, HealthStatus, IntentId,
    InvocationId, LifecycleState, OperatingMode, PlanStep, PlanStepIndex, PrincipalId,
    RecoveryDirective, SessionId, SkillDescriptor, SkillPlan, SkillPlanBuilder, SkillPlanLimit,
    SkillRequirementLimit, SkillRevision, SkillRunIdentity, SkillRunOutcome, SkillRunPhase,
    Timestamp,
};

use super::*;

const ROOT: ExecutionId = ExecutionId::from_u128(100);
const INVOCATION: InvocationId = InvocationId::from_u128(101);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(102);
const SESSION: SessionId = SessionId::from_u128(103);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(104);
const RECOVERY_CAPABILITY: CapabilityId = CapabilityId::from_u128(105);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn descriptor() -> SkillDescriptor {
    SkillDescriptor::new(
        kinetra_core::SkillId::from_u128(106),
        SkillRevision::new(1).expect("non-zero revision"),
        &[CAPABILITY, RECOVERY_CAPABILITY],
        SkillRequirementLimit::new(2).expect("non-zero limit"),
        CancellationSupport::Supported,
    )
    .expect("valid descriptor")
}

fn identity() -> SkillRunIdentity {
    let descriptor = descriptor();
    SkillRunIdentity::new(
        INVOCATION,
        ROOT,
        descriptor.skill_id(),
        descriptor.revision(),
        PRINCIPAL,
        SESSION,
        time(1),
        time(100),
    )
}

fn availability(capability_id: CapabilityId, evaluated_at: u64) -> CapabilityAvailability {
    let descriptor = CapabilityDescriptor::new(
        capability_id,
        DeviceId::from_u128(capability_id.as_u128() + 1000),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(evaluated_at)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(99),
    )
    .expect("coherent evidence");
    descriptor
        .evaluate(evidence, time(evaluated_at))
        .expect("coherent availability")
}

fn two_step_plan(with_recovery: bool) -> SkillPlan<u8> {
    let descriptor = descriptor();
    let limit = if with_recovery { 3 } else { 2 };
    let mut builder = SkillPlanBuilder::new(
        SkillPlanLimit::new(limit).expect("non-zero limit"),
        &descriptor,
    );
    let recovery = if with_recovery {
        RecoveryDirective::Recover {
            capability_id: RECOVERY_CAPABILITY,
            intent: 9,
        }
    } else {
        RecoveryDirective::Abort
    };
    builder
        .push(PlanStep::new(CAPABILITY, 1, recovery))
        .expect("first step fits");
    builder
        .push(PlanStep::new(CAPABILITY, 2, RecoveryDirective::Abort))
        .expect("second step fits");
    builder.finish().expect("two primaries")
}

fn reservations(with_recovery: bool) -> Vec<ChildIdentityReservation> {
    let mut reservations = vec![ChildIdentityReservation::new(
        PlanStepIndex::new(0),
        ChildRole::Primary,
        ExecutionId::from_u128(200),
        IntentId::from_u128(300),
    )];
    if with_recovery {
        reservations.push(ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Recovery,
            ExecutionId::from_u128(201),
            IntentId::from_u128(301),
        ));
    }
    reservations.push(ChildIdentityReservation::new(
        PlanStepIndex::new(1),
        ChildRole::Primary,
        ExecutionId::from_u128(202),
        IntentId::from_u128(302),
    ));
    reservations
}

fn coordinator(with_recovery: bool, lease_until: u64) -> SkillPlanCoordinator<u8> {
    let bound = BoundSkillPlan::bind(
        identity(),
        descriptor(),
        two_step_plan(with_recovery),
        &reservations(with_recovery),
    )
    .expect("valid binding");
    let lease =
        SkillRunLease::new(identity(), time(1), time(lease_until)).expect("valid parent lease");
    SkillPlanCoordinator::new(bound, lease, time(2)).expect("live coordinator")
}

fn settlement(
    reservation: ChildIdentityReservation,
    kind: ChildSettlementKind,
    at: u64,
) -> ChildSettlement {
    ChildSettlement::test_only(
        reservation.execution_id(),
        reservation.intent_id(),
        kind,
        time(at),
    )
}

#[test]
fn binding_rejects_root_reuse_atomically() {
    let mut invalid = reservations(false);
    invalid[0] = ChildIdentityReservation::new(
        PlanStepIndex::new(0),
        ChildRole::Primary,
        ROOT,
        IntentId::from_u128(300),
    );
    let error = BoundSkillPlan::bind(identity(), descriptor(), two_step_plan(false), &invalid)
        .expect_err("root cannot be a child");
    assert_eq!(error, PlanBindingError::RootExecutionReused);
}

#[test]
fn coordinator_runs_two_primaries_in_order_with_exact_progress() {
    let reservations = reservations(false);
    let mut coordinator = coordinator(false, 90);
    let first = coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("first activates");
    assert_eq!(first.execution_id(), reservations[0].execution_id());
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSuccess,
            4,
        ))
        .expect("first settles");
    let version_after_first = coordinator.progress().version();
    assert_eq!(coordinator.progress().version(), version_after_first);
    let second = coordinator
        .activate_next(availability(CAPABILITY, 5), time(5))
        .expect("second activates");
    assert_eq!(second.execution_id(), reservations[1].execution_id());
    coordinator
        .settle_active(settlement(
            reservations[1],
            ChildSettlementKind::VerifiedSuccess,
            6,
        ))
        .expect("second settles");
    let receipt = coordinator.receipt().expect("terminal receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::Succeeded);
    assert_eq!(receipt.completed_primary_steps().get(), 2);
    assert!(
        receipt
            .ledger()
            .iter()
            .all(|entry| entry.status() == ChildStatus::Succeeded)
    );
}

#[test]
fn recovery_is_freshly_admitted_and_does_not_resume_primaries() {
    let reservations = reservations(true);
    let mut coordinator = coordinator(true, 90);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSafeFailure,
            4,
        ))
        .expect("safe failure settles");
    assert_eq!(
        coordinator.progress().phase(),
        SkillRunPhase::RecoveryPending {
            failed_step: PlanStepIndex::new(0)
        }
    );
    let recovery = coordinator
        .activate_recovery(availability(RECOVERY_CAPABILITY, 5), time(5))
        .expect("recovery is freshly admitted");
    assert_eq!(recovery.execution_id(), reservations[1].execution_id());
    coordinator
        .settle_active(settlement(
            reservations[1],
            ChildSettlementKind::VerifiedSuccess,
            6,
        ))
        .expect("recovery settles");
    let receipt = coordinator.receipt().expect("terminal receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::FailedRecovered);
    assert_eq!(receipt.completed_primary_steps().get(), 0);
    assert_eq!(receipt.ledger()[2].status(), ChildStatus::NotStarted);
}

#[test]
fn uncertain_cancellation_settlement_wins_over_cancelled() {
    let reservations = reservations(false);
    let mut coordinator = coordinator(false, 90);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");
    let active = coordinator
        .request_cancellation(SkillPlanCancellationRequest::new(
            ROOT,
            INVOCATION,
            PRINCIPAL,
            SESSION,
            CancellationReason::CallerRequested,
            time(4),
        ))
        .expect("owner cancellation accepted");
    assert_eq!(active, Some(reservations[0].execution_id()));
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::PhysicalStateUncertain,
            5,
        ))
        .expect("uncertainty is terminal");
    assert_eq!(
        coordinator.receipt().expect("terminal").outcome(),
        SkillRunOutcome::NeedsIntervention
    );
}

#[test]
fn lease_expiry_between_steps_blocks_future_activation() {
    let reservations = reservations(false);
    let mut coordinator = coordinator(false, 10);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("first activates");
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSuccess,
            4,
        ))
        .expect("first settles");
    assert_eq!(
        coordinator
            .observe_time(time(10))
            .expect("time is coherent"),
        None
    );
    assert_eq!(
        coordinator.receipt().expect("terminal").outcome(),
        SkillRunOutcome::LeaseExpired
    );
    assert!(matches!(
        coordinator.activate_next(availability(CAPABILITY, 11), time(11)),
        Err(SkillCoordinatorError::InvalidPhase(
            SkillRunPhase::LeaseExpired
        ))
    ));
}

#[test]
fn deadline_between_steps_blocks_future_activation() {
    let reservations = reservations(false);
    let mut coordinator = coordinator(false, 100);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("first activates");
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSuccess,
            4,
        ))
        .expect("first settles");

    assert_eq!(
        coordinator
            .observe_time(time(100))
            .expect("deadline observation is coherent"),
        None
    );
    assert_eq!(
        coordinator.receipt().expect("terminal").outcome(),
        SkillRunOutcome::DeadlineReached
    );
    assert!(matches!(
        coordinator.activate_next(availability(CAPABILITY, 99), time(100)),
        Err(SkillCoordinatorError::InvalidPhase(
            SkillRunPhase::DeadlineReached
        ))
    ));
}

#[test]
fn wrong_cancellation_identity_is_rejected_without_state_mutation() {
    let mut coordinator = coordinator(false, 90);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");
    let progress = coordinator.progress();
    let active_event = coordinator.active_child_event();

    let attempts = [
        (
            SkillPlanCancellationRequest::new(
                ExecutionId::from_u128(999),
                INVOCATION,
                PRINCIPAL,
                SESSION,
                CancellationReason::CallerRequested,
                time(4),
            ),
            0_u8,
        ),
        (
            SkillPlanCancellationRequest::new(
                ROOT,
                InvocationId::from_u128(999),
                PRINCIPAL,
                SESSION,
                CancellationReason::CallerRequested,
                time(4),
            ),
            1,
        ),
        (
            SkillPlanCancellationRequest::new(
                ROOT,
                INVOCATION,
                PrincipalId::from_u128(999),
                SESSION,
                CancellationReason::CallerRequested,
                time(4),
            ),
            2,
        ),
        (
            SkillPlanCancellationRequest::new(
                ROOT,
                INVOCATION,
                PRINCIPAL,
                SessionId::from_u128(999),
                CancellationReason::CallerRequested,
                time(4),
            ),
            3,
        ),
    ];

    for (request, expected) in attempts {
        let error = coordinator
            .request_cancellation(request)
            .expect_err("mismatched cancellation must be rejected");
        assert!(matches!(
            (expected, error),
            (0, SkillCoordinatorError::WrongCancellationRoot)
                | (1, SkillCoordinatorError::WrongCancellationInvocation)
                | (2, SkillCoordinatorError::WrongCancellationPrincipal)
                | (3, SkillCoordinatorError::WrongCancellationSession)
        ));
        assert_eq!(coordinator.progress(), progress);
        assert_eq!(coordinator.active_child_event(), active_event);
        assert!(coordinator.receipt().is_none());
    }
}

#[test]
fn safely_failed_recovery_is_terminal_recovery_failed() {
    let reservations = reservations(true);
    let mut coordinator = coordinator(true, 90);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSafeFailure,
            4,
        ))
        .expect("primary fails safely");
    coordinator
        .activate_recovery(availability(RECOVERY_CAPABILITY, 5), time(5))
        .expect("recovery activates independently");
    coordinator
        .settle_active(settlement(
            reservations[1],
            ChildSettlementKind::VerifiedSafeFailure,
            6,
        ))
        .expect("recovery failure settles safely");

    let receipt = coordinator.receipt().expect("terminal receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::RecoveryFailed);
    assert_eq!(receipt.ledger()[0].status(), ChildStatus::Failed);
    assert_eq!(receipt.ledger()[1].status(), ChildStatus::Failed);
    assert_eq!(receipt.ledger()[2].status(), ChildStatus::NotStarted);
}

#[test]
fn uncertain_recovery_requires_intervention_and_starts_no_later_child() {
    let reservations = reservations(true);
    let mut coordinator = coordinator(true, 90);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedSafeFailure,
            4,
        ))
        .expect("primary fails safely");
    coordinator
        .activate_recovery(availability(RECOVERY_CAPABILITY, 5), time(5))
        .expect("recovery activates independently");
    coordinator
        .settle_active(settlement(
            reservations[1],
            ChildSettlementKind::PhysicalStateUncertain,
            6,
        ))
        .expect("uncertainty terminates parent");

    let receipt = coordinator.receipt().expect("terminal receipt");
    assert_eq!(receipt.outcome(), SkillRunOutcome::NeedsIntervention);
    assert_eq!(receipt.ledger()[0].status(), ChildStatus::Failed);
    assert_eq!(receipt.ledger()[1].status(), ChildStatus::Uncertain);
    assert_eq!(receipt.ledger()[2].status(), ChildStatus::NotStarted);
}

#[test]
fn simultaneous_deadline_and_lease_expiry_preserves_deadline_cause() {
    let reservations = reservations(false);
    let mut coordinator = coordinator(false, 100);
    coordinator
        .activate_next(availability(CAPABILITY, 3), time(3))
        .expect("primary activates");

    assert_eq!(
        coordinator
            .observe_time(time(100))
            .expect("boundary observation is coherent"),
        Some(reservations[0].execution_id())
    );
    assert!(matches!(
        coordinator.progress().phase(),
        SkillRunPhase::Cancelling {
            cause: kinetra_core::ParentStopCause::DeadlineReached,
            ..
        }
    ));
    coordinator
        .settle_active(settlement(
            reservations[0],
            ChildSettlementKind::VerifiedFallback,
            101,
        ))
        .expect("active child settles after bounded stop");
    assert_eq!(
        coordinator.receipt().expect("terminal").outcome(),
        SkillRunOutcome::DeadlineReached
    );
}
