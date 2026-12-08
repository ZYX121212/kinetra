//! Actual persistent Sim device and original replay evidence; virtual test clock.
use super::*;
use kinetra_core::{
    ClockDomain, Device, ExecutionEventPayload, PrincipalId, SessionId, TaskDeclaration, TaskId,
    TaskIdentity, TaskLimits, VisitAndReturnGoal,
};
use kinetra_runtime::{ChildSettlementKind, TaskWorkKind};
pub(super) fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
pub(super) fn owner() -> AutonomousSim {
    let identity = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("task identity");
    let goal = VisitAndReturnGoal::new(
        &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
        WorldEntityId::from_u128(6),
    )
    .expect("goal");
    AutonomousSim::new(TaskDeclaration::new(identity, goal, TaskLimits::SIMULATION).expect("task"))
        .expect("owner")
}
pub(super) fn finish(owner: &mut AutonomousSim, time: &mut u64) -> WorldChildOutcome {
    for _ in 0..(MAX_CYCLES * 3 + 6) {
        *time += 20_000_000;
        if owner.tick(at(*time)).expect("control tick") {
            return owner.settle_step(|| at(*time)).expect("original outcome");
        }
    }
    panic!("bounded Sim child did not terminate")
}
pub(super) fn move_to(
    owner: &mut AutonomousSim,
    entity: WorldEntityId,
    time: &mut u64,
) -> WorldChildOutcome {
    owner
        .refresh_world(at(*time), Duration::from_secs(30))
        .expect("fresh truth");
    let selection = owner.selection(entity, at(*time)).expect("selection");
    owner.start_step(selection, at(*time)).expect("child");
    finish(owner, time)
}
#[test]
fn persistent_device_visits_both_orders_and_returns_original_measured_home() {
    for order in [[4, 5, 6], [5, 4, 6]] {
        let mut owner = owner();
        let anchor = owner.goal.home_anchor().clone();
        let device = owner.device.id();
        let mut time = 0;
        let mut previous = owner.feedback(at(time)).expect("initial");
        for entity in order {
            owner
                .refresh_world(at(time), Duration::from_secs(30))
                .expect("fresh truth");
            let selected = owner
                .selection(WorldEntityId::from_u128(entity), at(time))
                .expect("selection");
            let version_before = owner.state_version;
            owner.start_step(selected, at(time)).expect("new child");
            assert_eq!(
                owner.feedback(at(time)).expect("continuous device").pose(),
                previous.pose()
            );
            let outcome = finish(&mut owner, &mut time);
            assert_eq!(
                outcome.settlement().kind(),
                ChildSettlementKind::VerifiedSuccess
            );
            let observed = outcome.observation().expect("measured outcome");
            assert_eq!(observed.device_id(), device);
            assert!(observed.observed_at().as_nanos() > previous.observed_at().as_nanos());
            assert!(observed.velocity().is_stationary());
            // The next actual admission state starts at the previous stopped pose.
            let events = owner.steps[owner.retained_steps - 1]
                .events()
                .copied()
                .collect::<Vec<_>>();
            assert!(events.iter().any(|e| matches!(
                e.payload(),
                ExecutionEventPayload::PolicyProduced { state_version, .. } if state_version.get() > version_before
            )));
            previous = observed;
        }
        assert_eq!(owner.goal.home_anchor(), &anchor);
        assert!(anchor.valid_until().as_nanos() < time);
        assert_eq!(owner.phase(), TaskPlanPhase::Completed);
        assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 3);
        assert_eq!(owner.task.used(TaskWorkKind::Recovery), 0);
        assert!(
            owner
                .refresh_world(at(time), Duration::from_secs(30))
                .is_err()
        );
        let final_pose = owner
            .goal
            .completion()
            .expect("completion")
            .observation()
            .pose();
        assert!(final_pose.x_meters().hypot(final_pose.y_meters()) <= 0.01);
        assert!(owner.state_version > 1);
    }
}
#[test]
fn naturally_expired_selection_is_unsubmitted_burned_and_requires_new_query_and_recovery() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_millis(1))
        .expect("short original frame");
    let old = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("original selection");
    let original_events = owner.source.events().copied().collect::<Vec<_>>();
    let refusal = owner
        .start_step(old, at(2_000_000))
        .expect_err("original source really expired");
    let OwnerError::Setup { source, .. } = refusal else {
        panic!("wrong original failure")
    };
    let Some(kinetra_runtime::TaskWorldActivationError::Bridge {
        error,
        settlement: None,
    }) = source.downcast_ref::<kinetra_runtime::TaskWorldActivationError>()
    else {
        panic!("missing original cause")
    };
    assert!(matches!(
        error.as_ref(),
        kinetra_runtime::WorldMotionSkillBridgeError::Skill(
            kinetra_runtime::WorldMotionSkillError::Precondition(
                kinetra_runtime::WorldMotionPreconditionError::Catalog(
                    kinetra_runtime::WorldEntityCatalogError::StaleEntity { .. }
                )
            )
        )
    ));

    assert_eq!(owner.phase(), TaskPlanPhase::RecoveryReady);
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 1);
    assert_eq!(owner.task.used(TaskWorkKind::Recovery), 0);
    assert!(owner.active.is_none());
    assert_eq!(owner.steps[0].events().len(), 0);
    assert!(
        owner
            .feedback(at(2_000_000))
            .expect("actual feedback")
            .velocity()
            .is_stationary()
    );
    assert_eq!(
        owner.source.events().copied().collect::<Vec<_>>(),
        original_events
    );
    let mut time = 2_000_000;
    let fresh = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    assert!(fresh.intent().selection().record().version().get() > old.record().version().get());
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(owner.task.used(TaskWorkKind::Recovery), 1);
    assert!(owner.goal.visited(WorldEntityId::from_u128(4)));
}
#[test]
fn cancellation_after_real_movement_stops_without_reset_or_goal_success() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selection, at(0)).expect("start");
    assert!(owner.refresh_world(at(0), Duration::from_secs(30)).is_err());
    owner.tick(at(0)).expect("velocity dispatch");
    let before = owner.feedback(at(100_000_000)).expect("moving pose");
    assert!(before.pose().x_meters() > 0.0);
    owner.cancel(at(100_000_000)).expect("cancel");
    let mut time = 100_000_000;
    let outcome = finish(&mut owner, &mut time);
    assert_ne!(
        outcome.settlement().kind(),
        ChildSettlementKind::VerifiedSuccess
    );
    let observed = outcome.observation().expect("physical stop");
    assert!(observed.velocity().is_stationary());
    assert_eq!(observed.pose(), before.pose());
    assert_eq!(owner.phase(), TaskPlanPhase::Stopped);
    assert!(owner.goal.completion().is_none());
    assert!(owner.start_step(selection, at(time)).is_err());
}

#[test]
fn repeated_unsubmitted_refusals_exhaust_original_recovery_without_partial_new_charge() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_millis(1))
        .expect("original short observation");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("original");
    for n in 2..=4 {
        let error = owner
            .start_step(selection, at(n * 1_000_000))
            .expect_err("original bridge refuses");
        let OwnerError::Setup { source, .. } = error else {
            panic!("wrong refusal")
        };
        assert!(matches!(
            source.downcast_ref::<kinetra_runtime::TaskWorldActivationError>(),
            Some(kinetra_runtime::TaskWorldActivationError::Bridge {
                settlement: None,
                ..
            })
        ));
        assert_eq!(
            owner
                .task
                .last_receipt()
                .expect("original receipt")
                .outcome(),
            kinetra_core::SkillRunOutcome::Failed
        );
    }
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 3);
    assert_eq!(owner.task.used(TaskWorkKind::Recovery), 2);
    assert!(owner.start_step(selection, at(5_000_000)).is_err());
    assert_eq!(owner.retained_steps, 3);
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 3);
    assert_eq!(owner.task.used(TaskWorkKind::Recovery), 2);
    assert!(owner.steps.iter().all(|step| step.events().len() == 0));
    assert!(owner.active.is_none());
}

#[test]
fn changed_truth_after_movement_stops_with_original_sources_then_preserves_pose_in_recovery() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("initial truth");
    let selected = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("old selection");
    owner.start_step(selected, at(0)).expect("start");
    owner.tick(at(0)).expect("velocity dispatch");
    let before = owner.feedback(at(100_000_000)).expect("moved");
    assert!(before.pose().x_meters() > 0.0);
    // Independent fixture changes truth, not the old read instant or actual pose.
    owner.truth[0] = PlanarPose::new(before.pose().frame(), 0.4, 0.0, 0.0).expect("moved landmark");
    let ids = owner.entities();
    let records = ids.map(|id| {
        let index = ids
            .iter()
            .position(|value| *value == id)
            .expect("declared entity");
        kinetra_core::WorldEntityRecord::new(
            id,
            kinetra_core::WorldEntityClass::Landmark,
            kinetra_core::WorldEntityGeometry::point(owner.truth[index]),
            kinetra_core::WorldEntityConfidence::new(1.0).expect("truth confidence"),
            StateVersion::new(2),
            StateSourceId::from_u128(owner.id(14)),
            at(100_000_000),
            at(30_000_000_000),
        )
        .expect("new source")
    });
    let events = [108, 109, 110].map(|offset| kinetra_core::EventId::from_u128(owner.id(offset)));
    owner
        .catalog
        .publish_frame_with_full_recording(
            records,
            events,
            kinetra_core::EventId::from_u128(owner.id(111)),
            &mut owner.source,
            ExecutionId::from_u128(owner.base + 2),
            at(100_000_000),
        )
        .expect("complete independent truth frame");
    owner.world_version = 2;
    let mut time = 100_000_000;
    let stopped = finish(&mut owner, &mut time);
    assert_eq!(
        stopped.settlement().kind(),
        ChildSettlementKind::VerifiedFallback
    );
    let observed = stopped.observation().expect("actual stop");
    assert!(observed.velocity().is_stationary());
    assert!(observed.pose().x_meters() > 0.0);
    assert_eq!(owner.phase(), TaskPlanPhase::RecoveryReady);
    assert!(!owner.goal.visited(WorldEntityId::from_u128(4)));
    let recovered = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    assert_eq!(
        recovered.settlement().kind(),
        ChildSettlementKind::VerifiedSuccess
    );
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(owner.task.used(TaskWorkKind::Recovery), 1);
}

#[test]
fn backward_or_foreign_control_clock_never_dispatches_or_resets_the_device() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let selected = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selected, at(0)).expect("start");
    owner.tick(at(0)).expect("motion dispatch");
    let original = owner.feedback(at(100_000_000)).expect("current motion");
    let count = owner.steps[0].events().len();
    assert!(owner.tick(at(50_000_000)).is_err());
    let foreign = Timestamp::from_nanos(
        ClockDomain::simulation(2).expect("other clock"),
        150_000_000,
    );
    assert!(owner.tick(foreign).is_err());
    assert_eq!(owner.steps[0].events().len(), count);
    assert_eq!(
        owner.feedback(at(100_000_000)).expect("unchanged"),
        original
    );
    owner
        .cancel(at(100_000_000))
        .expect("authorized stop on original clock");
    let mut time = 100_000_000;
    let outcome = finish(&mut owner, &mut time);
    assert!(
        outcome
            .observation()
            .expect("stop feedback")
            .velocity()
            .is_stationary()
    );
    assert!(owner.goal.completion().is_none());
}

#[test]
fn goal_clock_is_resampled_after_replay_and_delayed_goal_proof_closes_new_work() {
    let mut owner = owner();
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let selected = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selected, at(0)).expect("start");
    let mut time = 0;
    let mut ended = false;
    for _ in 0..(MAX_CYCLES * 3 + 6) {
        time += 20_000_000;
        if owner.tick(at(time)).expect("actual control") {
            ended = true;
            break;
        }
    }
    assert!(ended);
    let mut reads = 0;
    let error = owner
        .settle_step(|| {
            reads += 1;
            if reads == 1 {
                at(time)
            } else {
                at(time + 200_000_000)
            }
        })
        .expect_err("new decision time rejects old feedback");
    assert_eq!(reads, 2);
    assert!(
        matches!(error, OwnerError::Goal {source, closing: None, ..} if matches!(*source, kinetra_runtime::VisitGoalError::StaleFeedback))
    );
    assert!(
        owner
            .device
            .observe()
            .expect("stopped device")
            .velocity()
            .is_stationary()
    );
    assert_eq!(owner.phase(), TaskPlanPhase::Stopped);
    assert!(!owner.goal.visited(WorldEntityId::from_u128(4)));
    assert!(owner.goal.completion().is_none());
    assert!(owner.start_step(selected, at(time + 200_000_000)).is_err());
}

#[test]
fn persistent_task_records_original_queries_plans_outcomes_and_goal_sequence() {
    use kinetra_runtime::TaskTransition;
    let mut owner = owner();
    let mut time = 0;
    let mut outcomes = Vec::new();
    for entity in [5, 4, 6] {
        owner
            .refresh_world(at(time), Duration::from_secs(30))
            .expect("fresh truth");
        let selected = owner
            .selection(WorldEntityId::from_u128(entity), at(time))
            .expect("original selection");
        owner
            .start_step(selected, at(time))
            .expect("original child");
        outcomes.push(finish(&mut owner, &mut time));
    }
    let journal = owner.task.journal();
    assert_eq!(journal.declaration(), owner.task.declaration());
    journal
        .require_lossless()
        .expect("all original transitions retained");
    assert_eq!(journal.produced_count(), 15);
    let records = journal.records().collect::<Vec<_>>();
    for (i, outcome) in outcomes.iter().enumerate() {
        let rows = &records[i * 5..(i + 1) * 5];
        assert!(
            matches!(rows[0].transition(),TaskTransition::WorkReserved{kind:TaskWorkKind::StateQuery,ordinal} if usize::from(*ordinal)==i+1)
        );
        let TaskTransition::PlanBound {
            identity,
            child,
            motion_ordinal,
            recovery_ordinal,
            ..
        } = rows[1].transition()
        else {
            panic!("original plan")
        };
        assert_eq!(usize::from(*motion_ordinal), i + 1);
        assert_eq!(*recovery_ordinal, None);
        assert_eq!(*child.intent(), outcome.intent());
        assert_eq!(
            child.reservation().execution_id(),
            outcome.settlement().execution_id()
        );
        assert_eq!(
            identity.principal_id(),
            owner.task.declaration().identity().principal()
        );
        assert!(
            matches!(rows[2].transition(),TaskTransition::Activated{proposal,..} if proposal==outcome.proposal())
        );
        assert!(
            matches!(rows[3].transition(),TaskTransition::ChildSettled{settlement,receipt:Some(_),phase:TaskPlanPhase::Ready} if *settlement==outcome.settlement())
        );
        let phase = if i == 2 {
            TaskPlanPhase::Completed
        } else {
            TaskPlanPhase::Ready
        };
        assert!(
            matches!(rows[4].transition(),TaskTransition::GoalAccepted{execution,intent,phase:p} if *execution==outcome.settlement().execution_id() && *intent==outcome.settlement().intent_id() && *p==phase)
        );
    }
    for (sequence, record) in records.iter().enumerate() {
        assert_eq!(record.sequence(), sequence);
        if sequence > 0 {
            assert!(
                record
                    .recorded_at()
                    .checked_duration_since(records[sequence - 1].recorded_at())
                    .is_ok()
            );
        }
    }
    assert_eq!(owner.phase(), TaskPlanPhase::Completed);
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 3);
    assert_eq!(owner.task.used(TaskWorkKind::ModelCall), 0);
}

#[test]
fn goal_admission_rejects_early_home_and_repeated_visit_without_new_child_or_motion() {
    let mut owner = owner();
    let mut time = 0;
    owner
        .refresh_world(at(time), Duration::from_secs(30))
        .expect("World");
    let home = owner
        .selection(WorldEntityId::from_u128(6), at(time))
        .expect("home");
    let original = owner.feedback(at(time)).expect("initial");
    let records = owner.task.journal().produced_count();
    assert!(matches!(
        owner.start_step(home, at(time)),
        Err(OwnerError::GoalAdmission(
            kinetra_runtime::VisitGoalError::HomeBeforeVisits
        ))
    ));
    assert_eq!(owner.retained_steps, 0);
    assert_eq!(owner.task.journal().produced_count(), records);
    assert_eq!(owner.feedback(at(time)).expect("unchanged"), original);
    move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    owner
        .refresh_world(at(time), Duration::from_secs(30))
        .expect("fresh new context");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(time))
        .expect("repeated");
    let original = owner.feedback(at(time)).expect("stopped");
    let records = owner.task.journal().produced_count();
    assert!(matches!(
        owner.start_step(selection, at(time)),
        Err(OwnerError::GoalAdmission(
            kinetra_runtime::VisitGoalError::TargetAlreadyVisited
        ))
    ));
    assert_eq!(owner.retained_steps, 1);
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 1);
    assert_eq!(owner.task.journal().produced_count(), records);
    assert_eq!(owner.feedback(at(time)).expect("unchanged"), original);
    move_to(&mut owner, WorldEntityId::from_u128(5), &mut time);
    move_to(&mut owner, WorldEntityId::from_u128(6), &mut time);
    assert_eq!(owner.phase(), TaskPlanPhase::Completed);
    assert_eq!(owner.retained_steps, 3);
}
