//! State-machine fault fixtures, not real-model or physical task acceptance.
use super::*;
use crate::ChildSettlementKind;
use kinetra_core::{
    CapabilityDescriptor, CapabilityEvidence, CapabilityId, ChildIdentityReservation, ChildRole,
    ClockDomain, ConfigurationRevision, DeviceId, Health, HealthStatus, LifecycleState,
    OperatingMode, PlanStepIndex, PrincipalId, SessionId, SkillDescriptor, SkillId, SkillPlan,
    SkillRequirementLimit, SkillRevision, SkillRunIdentity, TaskId, TaskIdentity, TaskLimits,
    VisitAndReturnGoal, WorldEntityId,
};
const CAP: CapabilityId = CapabilityId::from_u128(10);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn task() -> TaskPlanCoordinator<u8> {
    task_with_limits(2, 1)
}
fn task_with_limits(motions: u16, recoveries: u16) -> TaskPlanCoordinator<u8> {
    let identity = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        time(1),
        time(100),
    )
    .expect("identity");
    let goal = VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
        .expect("goal");
    TaskPlanCoordinator::new(
        TaskDeclaration::new(
            identity,
            goal,
            TaskLimits::new(motions, recoveries, 2, 1).expect("limits"),
        )
        .expect("declaration"),
    )
}
fn plan(
    n: u128,
    session: SessionId,
    deadline: u64,
    lease_until: u64,
) -> (BoundSkillPlan<u8>, SkillRunLease) {
    let descriptor = SkillDescriptor::new(
        SkillId::from_u128(11),
        SkillRevision::new(1).expect("revision"),
        &[CAP],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let identity = SkillRunIdentity::new(
        InvocationId::from_u128(n),
        ExecutionId::from_u128(n + 100),
        descriptor.skill_id(),
        descriptor.revision(),
        PrincipalId::from_u128(3),
        session,
        time(2),
        time(deadline),
    );
    let lease = SkillRunLease::new(identity, time(2), time(lease_until)).expect("lease");
    let bound = BoundSkillPlan::bind(
        identity,
        descriptor.clone(),
        SkillPlan::single(&descriptor, CAP, 7).expect("single"),
        &[ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Primary,
            ExecutionId::from_u128(n + 200),
            IntentId::from_u128(n + 300),
        )],
    )
    .expect("binding");
    (bound, lease)
}
fn bind(task: &mut TaskPlanCoordinator<u8>, n: u128, at: u64) {
    let (bound, lease) = plan(n, SessionId::from_u128(2), 100, 90);
    task.bind_plan(bound, lease, time(at)).expect("fresh plan");
}
fn availability(at: u64, cap: CapabilityId) -> CapabilityAvailability {
    CapabilityDescriptor::new(
        cap,
        DeviceId::from_u128(12),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
    .evaluate(
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(at)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(99),
        )
        .expect("evidence"),
        time(at),
    )
    .expect("availability")
}
fn settle(task: &mut TaskPlanCoordinator<u8>, n: u128, kind: ChildSettlementKind, at: u64) {
    task.settle(
        ChildSettlement::test_only(
            ExecutionId::from_u128(n + 200),
            IntentId::from_u128(n + 300),
            kind,
            time(at),
        ),
        time(at),
    )
    .expect("trusted fixture");
}
#[test]
fn task_replanning_preserves_budget_and_burns_cross_plan_identities() {
    let mut task = task();
    bind(&mut task, 20, 3);
    task.activate(availability(4, CAP), time(4))
        .expect("active");
    let (bound, lease) = plan(21, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(5)),
        Err(TaskPlanError::InvalidPhase(_))
    ));
    let wrong = ChildSettlement::test_only(
        ExecutionId::from_u128(999),
        IntentId::from_u128(320),
        ChildSettlementKind::VerifiedSuccess,
        time(5),
    );
    assert!(task.settle(wrong, time(5)).is_err());
    assert_eq!(task.phase(), TaskPlanPhase::Executing);
    settle(&mut task, 20, ChildSettlementKind::VerifiedSafeFailure, 6);
    assert_eq!(task.phase(), TaskPlanPhase::RecoveryReady);
    let (bound, lease) = plan(20, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(7)),
        Err(TaskPlanError::ReplayedIdentity)
    ));
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 1);
    let (bound, lease) = plan(120, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(7)),
        Err(TaskPlanError::ReplayedIdentity)
    ));
    assert_eq!(task.used(TaskWorkKind::Recovery), 0);
    bind(&mut task, 21, 7);
    task.activate(availability(8, CAP), time(8))
        .expect("second");
    settle(&mut task, 21, ChildSettlementKind::VerifiedSuccess, 9);
    assert_eq!(task.phase(), TaskPlanPhase::Ready); // A child success is not goal completion.
    assert!(task.last_receipt().is_some());
    let (bound, lease) = plan(22, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(10)),
        Err(TaskPlanError::HistoryFull)
    ));
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(task.used(TaskWorkKind::Recovery), 1);
    assert_eq!(task.declaration().identity().deadline(), time(100));
}
#[test]
fn invalid_owner_deadline_and_time_do_not_spend_motion_budget() {
    let mut task = task();
    let (bound, lease) = plan(20, SessionId::from_u128(99), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(3)),
        Err(TaskPlanError::ForeignOwner)
    ));
    let (bound, lease) = plan(20, SessionId::from_u128(2), 101, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(3)),
        Err(TaskPlanError::Time(_))
    ));
    let (bound, lease) = plan(0, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(3)),
        Err(TaskPlanError::ZeroIdentity)
    ));
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 0);
    task.reserve_work(TaskWorkKind::ModelCall, time(4))
        .expect("call");
    let (bound, lease) = plan(20, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(3)),
        Err(TaskPlanError::Time(_))
    ));
    bind(&mut task, 20, 4);
    assert_eq!(task.used(TaskWorkKind::ModelCall), 1);
}
#[test]
fn failed_capability_admission_retires_plan_without_refund_or_replay() {
    let mut task = task();
    bind(&mut task, 20, 3);
    assert!(
        task.activate(availability(4, CapabilityId::from_u128(99)), time(4))
            .is_err()
    );
    assert_eq!(task.phase(), TaskPlanPhase::RecoveryReady);
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 1);
    let (bound, lease) = plan(20, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(5)),
        Err(TaskPlanError::ReplayedIdentity)
    ));
}
#[test]
fn stop_is_independent_of_query_budget_and_late_success_never_reopens_task() {
    let mut task = task();
    task.reserve_work(TaskWorkKind::StateQuery, time(2))
        .expect("query");
    assert!(
        task.reserve_work(TaskWorkKind::StateQuery, time(3))
            .is_err()
    );
    bind(&mut task, 20, 3);
    task.activate(availability(4, CAP), time(4))
        .expect("active");
    assert_eq!(
        task.stop(CancellationReason::CallerRequested, time(5))
            .expect("stop"),
        Some(ExecutionId::from_u128(220))
    );
    assert_eq!(task.phase(), TaskPlanPhase::Stopping);
    settle(&mut task, 20, ChildSettlementKind::VerifiedSuccess, 6);
    assert_eq!(task.phase(), TaskPlanPhase::Stopped);
    assert!(task.reserve_work(TaskWorkKind::ModelCall, time(7)).is_err());
    let (bound, lease) = plan(21, SessionId::from_u128(2), 100, 90);
    assert!(task.bind_plan(bound, lease, time(7)).is_err());
}
#[test]
fn deadline_lease_expiry_and_uncertain_physics_close_task() {
    for received in [90, 100] {
        let mut task = task();
        bind(&mut task, 20, 3);
        task.activate(availability(4, CAP), time(4))
            .expect("active");
        task.settle(
            ChildSettlement::test_only(
                ExecutionId::from_u128(220),
                IntentId::from_u128(320),
                ChildSettlementKind::VerifiedSuccess,
                time(5),
            ),
            time(received),
        )
        .expect("delayed receipt");
        assert_eq!(task.phase(), TaskPlanPhase::Stopped);
    }
    let mut task = task();
    bind(&mut task, 20, 3);
    task.activate(availability(4, CAP), time(4))
        .expect("active");
    assert_eq!(
        task.observe_time(time(90)).expect("expired"),
        Some(ExecutionId::from_u128(220))
    );
    settle(
        &mut task,
        20,
        ChildSettlementKind::PhysicalStateUncertain,
        91,
    );
    assert_eq!(task.phase(), TaskPlanPhase::NeedsIntervention);
    task.observe_time(time(101)).expect("remains uncertain");
    assert_eq!(task.phase(), TaskPlanPhase::NeedsIntervention);
}

#[test]
fn recovery_exhaustion_is_atomic_and_cannot_be_bypassed_by_manual_reservation() {
    let mut task = task_with_limits(3, 1);
    for (n, at) in [(20, 3), (21, 5)] {
        bind(&mut task, n, at);
        task.activate(availability(at + 1, CAP), time(at + 1))
            .expect("active");
        settle(
            &mut task,
            n,
            ChildSettlementKind::VerifiedSafeFailure,
            at + 1,
        );
    }
    assert_eq!(task.phase(), TaskPlanPhase::RecoveryReady);
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(task.used(TaskWorkKind::Recovery), 1);
    let (bound, lease) = plan(22, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        task.bind_plan(bound, lease, time(7)),
        Err(TaskPlanError::Budget(TaskBudgetError::Exhausted(
            TaskWorkKind::Recovery
        )))
    ));
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(task.used(TaskWorkKind::Recovery), 1);
    assert!(matches!(
        task.reserve_work(TaskWorkKind::Recovery, time(7)),
        Err(TaskPlanError::WorkRequiresPlan(TaskWorkKind::Recovery))
    ));
    assert!(matches!(
        task.reserve_work(TaskWorkKind::MotionAttempt, time(7)),
        Err(TaskPlanError::WorkRequiresPlan(TaskWorkKind::MotionAttempt))
    ));
    assert!(
        task.stop(CancellationReason::CallerRequested, time(7))
            .expect("stop")
            .is_none()
    );
    assert_eq!(task.phase(), TaskPlanPhase::Stopped);
    let mut task = task_with_limits(3, 0);
    bind(&mut task, 20, 3);
    assert!(
        task.activate(availability(4, CapabilityId::from_u128(99)), time(4))
            .is_err()
    );
    let (bound, lease) = plan(21, SessionId::from_u128(2), 100, 90);
    assert!(task.bind_plan(bound, lease, time(5)).is_err());
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 1);
    assert_eq!(task.used(TaskWorkKind::Recovery), 0);
}

#[test]
fn task_journal_preserves_original_bindings_joint_charges_refusal_and_terminal_ledger() {
    let mut t = task();
    t.reserve_work(TaskWorkKind::StateQuery, time(2))
        .expect("query");
    bind(&mut t, 1, 2);
    let wrong = availability(3, CapabilityId::from_u128(99));
    let error = t
        .activate(wrong, time(3))
        .expect_err("original admission refuses");
    assert!(error.source().is_some());
    bind(&mut t, 2, 4);
    let accepted = availability(5, CAP);
    let proposal = t
        .activate(accepted, time(5))
        .expect("fresh original admission");
    let settled = ChildSettlement::test_only(
        proposal.execution_id(),
        proposal.intent_id(),
        ChildSettlementKind::VerifiedSuccess,
        time(6),
    );
    t.settle(settled, time(7))
        .expect("original settled fixture");
    t.stop(CancellationReason::CallerRequested, time(8))
        .expect("closed locally");
    let journal = t.journal();
    assert_eq!(journal.declaration(), t.declaration());
    journal
        .require_lossless()
        .expect("complete accepted history");
    let records = journal.records().collect::<Vec<_>>();
    assert_eq!(records.len(), 7);
    assert_eq!(journal.produced_count(), records.len());
    for (sequence, row) in records.iter().enumerate() {
        assert_eq!(row.sequence(), sequence);
    }
    assert!(matches!(
        records[0].transition(),
        TaskTransition::WorkReserved {
            kind: TaskWorkKind::StateQuery,
            ordinal: 1
        }
    ));
    for (row, motion, recovery, invocation) in
        [(records[1], 1, None, 1), (records[3], 2, Some(1), 2)]
    {
        let TaskTransition::PlanBound {
            descriptor,
            identity,
            child,
            lease,
            motion_ordinal,
            recovery_ordinal,
        } = row.transition()
        else {
            panic!("exact bound plan missing")
        };
        assert_eq!(*motion_ordinal, motion);
        assert_eq!(*recovery_ordinal, recovery);
        assert_eq!(
            identity.invocation_id(),
            InvocationId::from_u128(invocation)
        );
        assert_eq!(descriptor.skill_id(), identity.skill_id());
        assert_eq!(*child.intent(), 7);
        assert_eq!(child.capability_id(), CAP);
        assert_eq!(
            child.reservation().execution_id(),
            ExecutionId::from_u128(invocation + 200)
        );
        assert_eq!(lease.identity(), *identity);
        assert_eq!(lease.valid_until(), time(90));
    }
    assert!(
        matches!(records[2].transition(),TaskTransition::ActivationRefused{availability} if *availability==wrong)
    );
    assert!(
        matches!(records[4].transition(),TaskTransition::Activated{availability,proposal:p} if *availability==accepted && *p==proposal)
    );
    let TaskTransition::ChildSettled {
        settlement,
        receipt,
        phase,
    } = records[5].transition()
    else {
        panic!("terminal ledger absent")
    };
    assert_eq!(*settlement, settled);
    assert_eq!(*phase, TaskPlanPhase::Ready);
    assert_eq!(records[5].recorded_at(), time(7));
    assert_eq!(receipt.as_ref(), t.last_receipt());
    assert_eq!(receipt.as_ref().expect("complete ledger").ledger().len(), 1);
    assert!(matches!(
        records[6].transition(),
        TaskTransition::StopRequested {
            reason: CancellationReason::CallerRequested,
            phase: TaskPlanPhase::Stopped,
            stop_child: None
        }
    ));
}

#[test]
fn journal_preserves_original_expiry_and_does_not_rewrite_stop_cause_on_polls() {
    let mut t = task();
    bind(&mut t, 1, 2);
    t.activate(availability(3, CAP), time(3))
        .expect("active fixture");
    let before = t.journal().produced_count();
    t.observe_time(time(90))
        .expect("original exclusive lease boundary");
    assert_eq!(t.phase(), TaskPlanPhase::Stopping);
    assert_eq!(t.journal().produced_count(), before + 1);
    assert!(matches!(
        t.journal()
            .records()
            .last()
            .expect("expiry record")
            .transition(),
        TaskTransition::DeadlineObserved {
            phase: TaskPlanPhase::Stopping,
            stop_child: Some(_),
            plan_phase: Some(SkillRunPhase::Cancelling { .. })
        }
    ));
    t.observe_time(time(91)).expect("same expiry cause poll");
    assert_eq!(t.journal().produced_count(), before + 1);
    t.journal()
        .require_lossless()
        .expect("bounded phase history");
    let mut requested = task();
    bind(&mut requested, 1, 2);
    requested
        .activate(availability(3, CAP), time(3))
        .expect("active fixture");
    requested
        .stop(CancellationReason::CallerRequested, time(4))
        .expect("original requested cause");
    let count = requested.journal().produced_count();
    requested
        .observe_time(time(90))
        .expect("still stopping for original request");
    assert_eq!(requested.journal().produced_count(), count);
    assert!(matches!(
        requested
            .journal()
            .records()
            .last()
            .expect("original stop")
            .transition(),
        TaskTransition::StopRequested {
            reason: CancellationReason::CallerRequested,
            ..
        }
    ));
}

#[test]
fn journal_capacity_loss_blocks_decisions_without_overwrite_and_keeps_stop_settlement_available() {
    let mut t = task();
    bind(&mut t, 1, 2);
    let proposal = t
        .activate(availability(3, CAP), time(3))
        .expect("active fixture");
    let capacity = t.journal().capacity();
    // Hostile private retention fault injection, not externally accepted work.
    while t.journal().produced_count() < capacity {
        t.journal.append(
            time(3),
            TaskTransition::WorkReserved {
                kind: TaskWorkKind::ModelCall,
                ordinal: 0,
            },
        );
    }
    assert!(matches!(
        t.reserve_work(TaskWorkKind::ModelCall, time(4)),
        Err(TaskPlanError::Journal(TaskJournalError::Capacity))
    ));
    assert_eq!(t.used(TaskWorkKind::ModelCall), 0);
    t.journal.append(
        time(3),
        TaskTransition::WorkReserved {
            kind: TaskWorkKind::ModelCall,
            ordinal: 0,
        },
    );
    assert!(matches!(
        t.journal().require_lossless(),
        Err(TaskJournalError::Loss)
    ));
    assert!(matches!(
        t.reserve_work(TaskWorkKind::StateQuery, time(4)),
        Err(TaskPlanError::Journal(TaskJournalError::Loss))
    ));
    assert_eq!(
        t.stop(CancellationReason::CallerRequested, time(4))
            .expect("stop never blocked"),
        Some(proposal.execution_id())
    );
    t.settle(
        ChildSettlement::test_only(
            proposal.execution_id(),
            proposal.intent_id(),
            ChildSettlementKind::VerifiedSafeFailure,
            time(5),
        ),
        time(5),
    )
    .expect("physical accounting remains available");
    assert_eq!(t.phase(), TaskPlanPhase::Stopped);
    assert_eq!(t.journal().records().len(), capacity);
    assert_eq!(
        t.journal()
            .records()
            .next()
            .expect("original first")
            .sequence(),
        0
    );
    assert!(matches!(
        t.journal()
            .records()
            .next()
            .expect("original binding")
            .transition(),
        TaskTransition::PlanBound {
            motion_ordinal: 1,
            ..
        }
    ));
    assert_eq!(t.journal().produced_count(), capacity + 3);
    assert!(t.journal().loss_detected());
}

#[test]
fn maximum_task_limits_preallocate_journal_and_rejected_work_never_advances_it() {
    let old = task();
    let declaration = TaskDeclaration::new(
        old.declaration().identity(),
        old.declaration().goal().clone(),
        TaskLimits::new(32, 16, 64, 128)
            .expect("max work")
            .with_learning(8, 16, 8)
            .expect("max learning"),
    )
    .expect("declaration");
    let mut t = TaskPlanCoordinator::<u8>::new(declaration);
    assert_eq!(
        t.journal().capacity(),
        super::super::MAX_TASK_JOURNAL_RECORDS
    );
    for (kind, limit) in [
        (TaskWorkKind::ModelCall, 64),
        (TaskWorkKind::StateQuery, 128),
        (TaskWorkKind::ReferenceSearch, 8),
        (TaskWorkKind::CandidateSubmission, 16),
        (TaskWorkKind::SimulationTrial, 8),
    ] {
        for ordinal in 1..=limit {
            assert_eq!(
                t.reserve_work(kind, time(2))
                    .expect("original reservation")
                    .ordinal(),
                ordinal
            );
        }
        let count = t.journal().produced_count();
        assert!(
            matches!(t.reserve_work(kind,time(3)),Err(TaskPlanError::Budget(TaskBudgetError::Exhausted(actual))) if actual==kind)
        );
        assert_eq!(t.journal().produced_count(), count);
    }
    assert_eq!(t.journal().records().len(), 224);
    assert!(t.reserve_work(TaskWorkKind::ModelCall, time(1)).is_err());
    assert_eq!(t.journal().produced_count(), 224);
    t.journal().require_lossless().expect("zero loss");
    let mut full = task();
    while full.journal().produced_count() < full.journal().capacity() {
        full.journal.append(
            time(1),
            TaskTransition::WorkReserved {
                kind: TaskWorkKind::StateQuery,
                ordinal: 0,
            },
        );
    }
    let (bound, lease) = plan(1, SessionId::from_u128(2), 100, 90);
    assert!(matches!(
        full.bind_plan(bound, lease, time(2)),
        Err(TaskPlanError::Journal(TaskJournalError::Capacity))
    ));
    assert_eq!(full.used(TaskWorkKind::MotionAttempt), 0);
    assert!(matches!(
        full.close_completed_at(
            ExecutionId::from_u128(201),
            IntentId::from_u128(301),
            time(2)
        ),
        Err(TaskPlanError::Journal(TaskJournalError::Capacity))
    ));
    assert_eq!(full.phase(), TaskPlanPhase::Ready);
}
