//! Controlled evidence/phase fixtures; not persistent-device or real-model proof.
use super::*;
use crate::*;
use kinetra_core::*;
const MAP: FrameId = FrameId::from_u128(1);
const BODY: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const CAP: CapabilityId = CapabilityId::from_u128(10);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn pose(x: f64) -> PlanarPose {
    PlanarPose::new(MAP, x, 0.0, 0.0).expect("pose")
}
fn declaration() -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            time(1),
            time(150),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
            WorldEntityId::from_u128(6),
        )
        .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("task")
}
fn config() -> VisitGoalConfig {
    VisitGoalConfig::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("bounds"),
        Duration::from_nanos(10),
    )
    .expect("age")
}
fn home() -> StateSnapshot<MotionObservation> {
    StateSnapshot::new(
        MotionObservation::new(DEVICE, time(1), pose(0.0), PlanarVelocity::stationary(BODY)),
        StateVersion::new(1),
        StateSourceId::from_u128(8),
        time(1),
        time(2),
    )
    .expect("original anchor")
}
fn setup() -> (
    TaskPlanCoordinator<WorldMotionIntent>,
    VisitAndReturnEvaluator,
) {
    (
        TaskPlanCoordinator::new(declaration()),
        VisitAndReturnEvaluator::new(declaration(), home(), config()).expect("goal"),
    )
}
fn intent(entity: u128, x: f64) -> WorldMotionIntent {
    WorldMotionIntent::new(WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(entity),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(pose(x)),
            WorldEntityConfidence::new(1.0).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(9),
            time(1),
            time(120),
        )
        .expect("record"),
        WorldSceneRevision::new(1),
    ))
    .expect("intent")
}
fn step(
    task: &mut TaskPlanCoordinator<WorldMotionIntent>,
    n: u128,
    selected: WorldMotionIntent,
    at: u64,
) -> WorldChildOutcome {
    let descriptor = SkillDescriptor::new(
        SkillId::from_u128(11),
        SkillRevision::new(1).expect("revision"),
        &[CAP],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("skill");
    let identity = SkillRunIdentity::new(
        InvocationId::from_u128(n),
        ExecutionId::from_u128(n + 100),
        descriptor.skill_id(),
        descriptor.revision(),
        PrincipalId::from_u128(3),
        SessionId::from_u128(2),
        time(2),
        time(120),
    );
    let child = ExecutionId::from_u128(n + 1000);
    let child_intent = IntentId::from_u128(n + 2000);
    let bound = BoundSkillPlan::bind(
        identity,
        descriptor.clone(),
        SkillPlan::single(&descriptor, CAP, selected).expect("single"),
        &[ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Primary,
            child,
            child_intent,
        )],
    )
    .expect("bound");
    task.bind_plan(
        bound,
        SkillRunLease::new(identity, time(2), time(120)).expect("lease"),
        time(at),
    )
    .expect("bind");
    let availability = CapabilityDescriptor::new(
        CAP,
        DEVICE,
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
            time(120),
        )
        .expect("evidence"),
        time(at),
    )
    .expect("available");
    let proposal = task.activate(availability, time(at)).expect("active");
    let settlement = ChildSettlement::test_only(
        child,
        child_intent,
        ChildSettlementKind::VerifiedSuccess,
        time(at + 2),
    );
    let ack = DeviceDispatchAck::new(
        DEVICE,
        child,
        child_intent,
        ActionId::from_u128(n + 3000),
        time(at),
        time(at),
    )
    .expect("ack");
    let observation = MotionObservation::new(
        DEVICE,
        time(at + 1),
        selected.selection().record().geometry().pose(),
        PlanarVelocity::stationary(BODY),
    );
    WorldChildOutcome::test_only(settlement, &proposal, Some(ack), Some(observation))
}
fn apply(
    task: &mut TaskPlanCoordinator<WorldMotionIntent>,
    goal: &mut VisitAndReturnEvaluator,
    n: u128,
    selected: WorldMotionIntent,
    at: u64,
) -> WorldChildOutcome {
    let outcome = step(task, n, selected, at);
    task.settle(outcome.settlement(), time(at + 3))
        .expect("settle");
    goal.apply(task, &outcome, time(at + 3)).expect("goal fact");
    outcome
}
#[test]
fn goal_requires_all_unordered_visits_and_final_fresh_return_then_closes_work() {
    let (mut task, mut goal) = setup();
    apply(&mut task, &mut goal, 20, intent(5, 2.0), 10);
    assert!(goal.visited(WorldEntityId::from_u128(5)));
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    let early_home = apply(&mut task, &mut goal, 21, intent(6, 0.0), 20);
    assert!(goal.completion().is_none());
    assert!(matches!(
        goal.apply(&mut task, &early_home, time(23)),
        Err(VisitGoalError::DuplicateEvidence)
    ));
    apply(&mut task, &mut goal, 22, intent(4, 1.0), 30);
    assert!(goal.completion().is_none());
    let final_home = apply(&mut task, &mut goal, 23, intent(6, 0.0), 40);
    let completion = goal.completion().expect("all visits and actual return");
    assert_eq!(completion.task_id(), declaration().identity().id());
    assert_eq!(completion.observation().observed_at(), time(41));
    assert_eq!(completion.confirmed_at(), time(43));
    assert_eq!(
        completion.execution_id(),
        final_home.settlement().execution_id()
    );
    assert_eq!(task.phase(), TaskPlanPhase::Completed);
    assert_eq!(goal.home_anchor().valid_until(), time(2)); // Historical anchor, never refreshed.
    assert!(
        task.reserve_work(TaskWorkKind::ModelCall, time(44))
            .is_err()
    );
    task.stop(CancellationReason::CallerRequested, time(45))
        .expect("already complete");
    task.observe_time(time(200))
        .expect("completion remains historical");
    assert_eq!(task.phase(), TaskPlanPhase::Completed);
    assert!(matches!(
        goal.apply(&mut task, &final_home, time(200)),
        Err(VisitGoalError::AlreadyCompleted)
    ));
}
#[test]
fn goal_refuses_relocated_home_stale_feedback_and_backdating_without_marking_facts() {
    let (mut task, mut goal) = setup();
    let relocated = step(&mut task, 20, intent(6, 0.5), 10);
    task.settle(relocated.settlement(), time(13))
        .expect("settle");
    assert!(matches!(
        goal.apply(&mut task, &relocated, time(13)),
        Err(VisitGoalError::RelocatedHome)
    ));
    let old = step(&mut task, 21, intent(4, 1.0), 20);
    task.settle(old.settlement(), time(32))
        .expect("delayed delivery");
    assert!(matches!(
        goal.apply(&mut task, &old, time(32)),
        Err(VisitGoalError::StaleFeedback)
    ));
    assert!(goal.apply(&mut task, &old, time(23)).is_err());
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    assert!(goal.completion().is_none());
}
#[test]
fn goal_checks_sealed_full_intent_device_and_independent_stationary_limits() {
    let (mut task, mut goal) = setup();
    let original = step(&mut task, 20, intent(4, 1.0), 10);
    task.settle(original.settlement(), time(13))
        .expect("settle");
    let changed = WorldChildOutcome::test_only(
        original.settlement(),
        &altered_proposal(
            original.proposal(),
            intent(4, 1.1),
            PrincipalId::from_u128(3),
        ),
        original.acknowledgement(),
        original.observation(),
    );
    assert!(matches!(
        goal.apply(&mut task, &changed, time(13)),
        Err(VisitGoalError::WrongIntent)
    ));
    let observed = original.observation().expect("observation");
    let foreign = WorldChildOutcome::test_only(
        original.settlement(),
        original.proposal(),
        original.acknowledgement(),
        Some(MotionObservation::new(
            DeviceId::from_u128(99),
            observed.observed_at(),
            observed.pose(),
            observed.velocity(),
        )),
    );
    assert!(matches!(
        goal.apply(&mut task, &foreign, time(13)),
        Err(VisitGoalError::WrongDevice)
    ));
    let moving = WorldChildOutcome::test_only(
        original.settlement(),
        original.proposal(),
        original.acknowledgement(),
        Some(MotionObservation::new(
            DEVICE,
            observed.observed_at(),
            observed.pose(),
            PlanarVelocity::new(BODY, 0.02, 0.0, 0.0).expect("moving"),
        )),
    );
    assert!(matches!(
        goal.apply(&mut task, &moving, time(13)),
        Err(VisitGoalError::OutcomeMismatch)
    ));
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    goal.apply(&mut task, &original, time(13))
        .expect("rejections did not consume original");
}
#[test]
fn cancelled_task_late_success_and_failed_anchor_never_become_goal_success() {
    let (mut task, mut goal) = setup();
    let outcome = step(&mut task, 20, intent(4, 1.0), 10);
    task.stop(CancellationReason::CallerRequested, time(11))
        .expect("stop");
    task.settle(outcome.settlement(), time(13))
        .expect("late success");
    assert!(matches!(
        goal.apply(&mut task, &outcome, time(13)),
        Err(VisitGoalError::ClosedTask)
    ));
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    let wrong_time = StateSnapshot::new(
        *home().state(),
        StateVersion::new(1),
        StateSourceId::from_u128(8),
        time(0),
        time(2),
    )
    .expect("different metadata time");
    assert!(matches!(
        VisitAndReturnEvaluator::new(declaration(), wrong_time, config()),
        Err(VisitGoalError::InvalidAnchor)
    ));
    let expired = StateSnapshot::new(
        *home().state(),
        StateVersion::new(1),
        StateSourceId::from_u128(8),
        time(1),
        time(1),
    )
    .expect("empty freshness");
    assert!(matches!(
        VisitAndReturnEvaluator::new(declaration(), expired, config()),
        Err(VisitGoalError::Freshness(_))
    ));
    assert!(VisitGoalConfig::new(config().verification, Duration::ZERO).is_err());
    assert!(VisitGoalConfig::new(config().verification, Duration::from_secs(6)).is_err());
}

fn altered_proposal(
    original: &IntentProposal<WorldMotionIntent>,
    intent: WorldMotionIntent,
    principal: PrincipalId,
) -> IntentProposal<WorldMotionIntent> {
    let descriptor = SkillDescriptor::new(
        original.skill_id(),
        original.revision(),
        &[CAP],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("skill");
    SkillContext::new(
        original.invocation_id(),
        original.execution_id(),
        original.intent_id(),
        original.skill_id(),
        original.revision(),
        principal,
        original.session_id(),
        original.capability_id(),
        original.invoked_at(),
        original.deadline(),
        original.availability(),
    )
    .expect("context")
    .propose(&descriptor, intent, original.proposed_at())
    .expect("proposal")
}
#[test]
fn goal_refuses_foreign_original_principal_even_with_identical_motion_and_child_ids() {
    let (mut task, mut goal) = setup();
    let original = step(&mut task, 20, intent(4, 1.0), 10);
    task.settle(original.settlement(), time(13))
        .expect("settle");
    let foreign = WorldChildOutcome::test_only(
        original.settlement(),
        &altered_proposal(
            original.proposal(),
            original.intent(),
            PrincipalId::from_u128(99),
        ),
        original.acknowledgement(),
        original.observation(),
    );
    assert!(matches!(
        goal.apply(&mut task, &foreign, time(13)),
        Err(VisitGoalError::WrongIntent)
    ));
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    goal.apply(&mut task, &original, time(13))
        .expect("original accepted");
    assert!(goal.visited(WorldEntityId::from_u128(4)));
}

#[test]
fn accepted_delayed_goal_fact_advances_task_time_before_any_new_work() {
    let (mut task, mut goal) = setup();
    let outcome = step(&mut task, 20, intent(4, 1.0), 10);
    task.settle(outcome.settlement(), time(13)).expect("settle");
    goal.apply(&mut task, &outcome, time(16))
        .expect("fresh delayed fact");
    assert!(goal.visited(WorldEntityId::from_u128(4)));
    assert!(matches!(
        task.reserve_work(TaskWorkKind::ModelCall, time(15)),
        Err(TaskPlanError::Time(_))
    ));
    assert_eq!(task.used(TaskWorkKind::ModelCall), 0);
    task.reserve_work(TaskWorkKind::ModelCall, time(16))
        .expect("no backdating");
    assert_eq!(task.used(TaskWorkKind::ModelCall), 1);
}

#[test]
fn next_selection_requires_unfinished_targets_and_original_home_without_mutating_facts() {
    let (mut task, mut goal) = setup();
    assert!(matches!(
        goal.require_next_selection(intent(6, 0.0).selection()),
        Err(VisitGoalError::HomeBeforeVisits)
    ));
    assert!(matches!(
        goal.require_next_selection(intent(7, 0.0).selection()),
        Err(VisitGoalError::ForeignEntity)
    ));
    assert!(
        goal.require_next_selection(intent(4, 1.0).selection())
            .is_ok()
    );
    assert!(!goal.visited(WorldEntityId::from_u128(4)));
    let wrong_frame = WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(4),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(99), 1.0, 0.0, 0.0).expect("other frame"),
            ),
            WorldEntityConfidence::new(1.0).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(9),
            time(1),
            time(120),
        )
        .expect("record"),
        WorldSceneRevision::new(1),
    );
    assert!(matches!(
        goal.require_next_selection(wrong_frame),
        Err(VisitGoalError::WrongFrame)
    ));
    apply(&mut task, &mut goal, 1, intent(4, 1.0), 2);
    assert!(matches!(
        goal.require_next_selection(intent(4, 1.0).selection()),
        Err(VisitGoalError::TargetAlreadyVisited)
    ));
    assert!(matches!(
        goal.require_next_selection(intent(6, 0.0).selection()),
        Err(VisitGoalError::HomeBeforeVisits)
    ));
    apply(&mut task, &mut goal, 2, intent(5, 2.0), 6);
    assert!(matches!(
        goal.require_next_selection(intent(6, 1.0).selection()),
        Err(VisitGoalError::RelocatedHome)
    ));
    assert!(
        goal.require_next_selection(intent(6, 0.0).selection())
            .is_ok()
    );
    apply(&mut task, &mut goal, 3, intent(6, 0.0), 10);
    assert!(matches!(
        goal.require_next_selection(intent(6, 0.0).selection()),
        Err(VisitGoalError::AlreadyCompleted)
    ));
}

#[path = "../context_goal_tests.rs"]
mod context;

fn new_measurement(outcome: &WorldChildOutcome, at: u64) -> TaskGoalObservation {
    let old = outcome.observation().expect("physical observation");
    TaskGoalObservation::new(
        EventId::from_u128(90),
        declaration().identity(),
        outcome.settlement().execution_id(),
        outcome.settlement().intent_id(),
        StateSnapshot::new(
            MotionObservation::new(DEVICE, time(at), old.pose(), old.velocity()),
            StateVersion::new(2),
            home().source(),
            time(at),
            time(at + 5),
        )
        .expect("new snapshot"),
    )
    .expect("new owner measurement")
}
#[test]
fn independent_goal_sample_can_verify_delayed_settlement_without_retiming_original_feedback() {
    let (mut task, mut goal) = setup();
    let outcome = step(&mut task, 20, intent(4, 1.0), 10);
    let old = outcome
        .observation()
        .expect("original physical observation");
    task.settle(outcome.settlement(), time(32))
        .expect("original delayed settlement");
    assert!(matches!(
        goal.apply(&mut task, &outcome, time(33)),
        Err(VisitGoalError::StaleFeedback)
    ));
    let measurement = new_measurement(&outcome, 33);
    goal.apply_observation(&mut task, &outcome, &measurement, time(34))
        .expect("actually new sample");
    assert!(goal.visited(WorldEntityId::from_u128(4)));
    assert_eq!(outcome.observation(), Some(old));
    assert_eq!(task.used(TaskWorkKind::MotionAttempt), 1);
    assert_eq!(task.used(TaskWorkKind::StateQuery), 0);
    assert!(
        matches!(task.journal().records().last().expect("goal record").transition(),
        TaskTransition::GoalObserved { observation, .. } if *observation == measurement.id())
    );
    assert!(
        goal.apply_observation(&mut task, &outcome, &measurement, time(34))
            .is_err()
    );
}
#[test]
fn independent_goal_samples_reject_wrong_state_source_scope_version_and_expired_validity_atomically()
 {
    for case in 0..9 {
        let (mut task, mut goal) = setup();
        let outcome = step(&mut task, 20, intent(4, 1.0), 10);
        task.settle(outcome.settlement(), time(32))
            .expect("delayed original");
        let good = new_measurement(&outcome, 33);
        let observed = *good.snapshot().state();
        let (device, frame, x, speed, source, version, execution, sampled) = (
            if case == 0 {
                DeviceId::from_u128(99)
            } else {
                DEVICE
            },
            if case == 1 {
                FrameId::from_u128(99)
            } else {
                MAP
            },
            if case == 2 { 1.5 } else { 1.0 },
            if case == 3 { 0.2 } else { 0.0 },
            if case == 4 {
                StateSourceId::from_u128(99)
            } else {
                home().source()
            },
            if case == 5 { 1 } else { 2 },
            if case == 6 {
                ExecutionId::from_u128(99)
            } else {
                good.execution_id()
            },
            if case == 7 { 11 } else { 33 },
        );
        let bad = TaskGoalObservation::new(
            good.id(),
            good.task(),
            execution,
            good.intent_id(),
            StateSnapshot::new(
                MotionObservation::new(
                    device,
                    time(sampled),
                    PlanarPose::new(frame, x, 0.0, 0.0).expect("pose"),
                    PlanarVelocity::new(observed.velocity().frame(), speed, 0.0, 0.0)
                        .expect("velocity"),
                ),
                StateVersion::new(version),
                source,
                time(sampled),
                time(sampled + 5),
            )
            .expect("snapshot"),
        )
        .expect("untrusted measurement metadata");
        let count = task.journal().produced_count();
        assert!(
            goal.apply_observation(
                &mut task,
                &outcome,
                &bad,
                time(if case == 8 { 38 } else { 34 })
            )
            .is_err(),
            "case {case}"
        );
        assert_eq!(task.journal().produced_count(), count);
        assert!(!goal.visited(WorldEntityId::from_u128(4)));
        goal.apply_observation(&mut task, &outcome, &good, time(34))
            .expect("rejection consumed no goal evidence");
    }
}
