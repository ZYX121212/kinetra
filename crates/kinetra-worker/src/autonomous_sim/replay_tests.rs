//! Historical reconstruction from one actual Sim owner, without actuating in replay.
use super::{
    tests::{at, finish, move_to, owner},
    *,
};
use kinetra_core::CancellationReason;
use kinetra_runtime::{
    MotionVerificationConfig, TaskJournalReplay, TaskReplayError, TaskReplayInput,
    TaskReplayRecord, TaskReplaySummary, TaskTransition, TaskWorkKind, VisitGoalConfig,
};

struct Fixture {
    owner: AutonomousSim,
    home: StateSnapshot<MotionObservation>,
    physical: Vec<WorldChildOutcome>,
    records: Vec<TaskReplayRecord>,
}
impl Fixture {
    fn complete() -> Self {
        let mut owner = owner();
        let home = owner.goal.home_anchor().clone();
        let mut time = 0;
        let physical = [5, 4, 6]
            .map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time))
            .to_vec();
        let records = owner
            .task
            .journal()
            .records()
            .map(TaskReplayRecord::from)
            .collect();
        Self {
            owner,
            home,
            physical,
            records,
        }
    }
    fn replay(
        &self,
        records: &[TaskReplayRecord],
        physical: &[WorldChildOutcome],
    ) -> Result<TaskReplaySummary, TaskReplayError> {
        let declaration = self.owner.task.declaration();
        TaskJournalReplay::world(
            declaration,
            TaskReplayInput::new(declaration, records, records.len(), false)?,
            &self.home,
            physical,
            &self.owner.capabilities,
            &self.owner.profile,
            VisitGoalConfig::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
                Duration::from_millis(100),
            )
            .expect("age"),
        )
    }
    fn replace(
        &self,
        index: usize,
        transition: TaskTransition<WorldMotionIntent>,
    ) -> Vec<TaskReplayRecord> {
        let mut records = self.records.clone();
        records[index] = TaskReplayRecord::new(index, records[index].recorded_at(), transition);
        records
    }
}
#[test]
fn historical_task_replay_recomputes_original_completion_and_never_moves_owner() {
    let mut fixture = Fixture::complete();
    let time = fixture
        .owner
        .goal
        .completion()
        .expect("original completion")
        .confirmed_at();
    let before = fixture.owner.feedback(time).expect("original feedback");
    let versions = (
        fixture.owner.state_version,
        fixture.owner.world_version,
        fixture.owner.task.journal().produced_count(),
    );
    let replay = fixture
        .replay(&fixture.records, &fixture.physical)
        .expect("historical replay");
    assert_eq!(replay.phase(), TaskPlanPhase::Completed);
    assert_eq!(replay.completion(), fixture.owner.goal.completion());
    assert_eq!(replay.records_replayed(), 15);
    assert_eq!(replay.physical_outcomes_replayed(), 3);
    assert_eq!(replay.used(TaskWorkKind::MotionAttempt), 3);
    assert_eq!(replay.used(TaskWorkKind::StateQuery), 3);
    assert_eq!(replay.used(TaskWorkKind::Recovery), 0);
    assert_eq!(replay.used(TaskWorkKind::ModelCall), 0);
    assert!(fixture.home.valid_until().as_nanos() < time.as_nanos());
    assert_eq!(
        fixture.owner.feedback(time).expect("unmoved feedback"),
        before
    );
    assert_eq!(
        (
            fixture.owner.state_version,
            fixture.owner.world_version,
            fixture.owner.task.journal().produced_count()
        ),
        versions
    );
}
#[test]
fn task_replay_refuses_counts_order_ordinals_flags_and_receipt_changes() {
    let fixture = Fixture::complete();
    let declaration = fixture.owner.task.declaration();
    assert!(matches!(
        TaskReplayInput::new(declaration, &fixture.records[..14], 15, false),
        Err(TaskReplayError::Incomplete)
    ));
    assert!(matches!(
        TaskReplayInput::new(declaration, &fixture.records, 15, true),
        Err(TaskReplayError::Incomplete)
    ));
    assert!(matches!(
        TaskReplayInput::new(declaration, &fixture.records, 404, false),
        Err(TaskReplayError::Bounds)
    ));
    let mut reordered = fixture.records.clone();
    reordered[0] = TaskReplayRecord::new(
        1,
        reordered[0].recorded_at(),
        reordered[0].transition().clone(),
    );
    assert!(matches!(
        fixture.replay(&reordered, &fixture.physical),
        Err(TaskReplayError::Record { sequence: 0 })
    ));
    let wrong_ordinal = fixture.replace(
        0,
        TaskTransition::WorkReserved {
            kind: TaskWorkKind::StateQuery,
            ordinal: 2,
        },
    );
    assert!(matches!(
        fixture.replay(&wrong_ordinal, &fixture.physical),
        Err(TaskReplayError::Record { sequence: 0 })
    ));
    for (index, record) in fixture.records.iter().enumerate() {
        match record.transition() {
            TaskTransition::GoalAccepted {
                execution,
                intent,
                phase: TaskPlanPhase::Ready,
            } => {
                let forged = fixture.replace(
                    index,
                    TaskTransition::GoalAccepted {
                        execution: *execution,
                        intent: *intent,
                        phase: TaskPlanPhase::Completed,
                    },
                );
                assert!(matches!(
                    fixture.replay(&forged, &fixture.physical),
                    Err(TaskReplayError::Record { .. })
                ));
            }
            TaskTransition::ChildSettled {
                settlement,
                phase,
                receipt: Some(_),
            } => {
                let forged = fixture.replace(
                    index,
                    TaskTransition::ChildSettled {
                        settlement: *settlement,
                        phase: *phase,
                        receipt: None,
                    },
                );
                assert!(matches!(
                    fixture.replay(&forged, &fixture.physical),
                    Err(TaskReplayError::Record { .. })
                ));
            }
            _ => {}
        }
    }
    let mut no_op = fixture.records.clone();
    let at = no_op.last().expect("final record").recorded_at();
    no_op.push(TaskReplayRecord::new(
        15,
        at,
        TaskTransition::StopRequested {
            reason: CancellationReason::CallerRequested,
            phase: TaskPlanPhase::Completed,
            stop_child: None,
        },
    ));
    assert!(matches!(
        fixture.replay(&no_op, &fixture.physical),
        Err(TaskReplayError::Record { sequence: 15 })
    ));
}
#[test]
fn task_replay_rejects_missing_duplicated_and_unused_physical_sources() {
    let fixture = Fixture::complete();
    assert!(matches!(
        fixture.replay(&fixture.records, &fixture.physical[1..]),
        Err(TaskReplayError::MissingPhysical)
    ));
    let duplicate = [fixture.physical[0], fixture.physical[0]];
    assert!(matches!(
        fixture.replay(&fixture.records, &duplicate),
        Err(TaskReplayError::DuplicatePhysical)
    ));
    assert!(matches!(
        fixture.replay(&fixture.records[..5], &fixture.physical),
        Err(TaskReplayError::UnusedPhysical)
    ));
    let prefix = fixture
        .replay(&fixture.records[..5], &fixture.physical[..1])
        .expect("original unfinished prefix");
    assert_eq!(prefix.phase(), TaskPlanPhase::Ready);
    assert!(prefix.completion().is_none());
}
#[test]
fn task_replay_reproduces_stale_unsubmitted_refusal_and_original_recovery_charge() {
    let mut owner = owner();
    let home = owner.goal.home_anchor().clone();
    owner
        .refresh_world(at(0), Duration::from_millis(1))
        .expect("original short validity");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("original selection");
    owner
        .start_step(selection, at(2_000_000))
        .expect_err("original stale bridge refusal");
    assert!(owner.active.is_none());
    assert_eq!(owner.steps[0].events().len(), 0);
    let mut time = 2_000_000;
    let physical = [4, 5, 6]
        .map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time))
        .to_vec();
    let records = owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect();
    let fixture = Fixture {
        owner,
        home,
        physical,
        records,
    };
    let replay = fixture
        .replay(&fixture.records, &fixture.physical)
        .expect("reproduced original unsubmitted refusal");
    assert_eq!(replay.phase(), TaskPlanPhase::Completed);
    assert_eq!(replay.used(TaskWorkKind::MotionAttempt), 4);
    assert_eq!(replay.used(TaskWorkKind::Recovery), 1);
    assert_eq!(replay.used(TaskWorkKind::StateQuery), 4);
    assert_eq!(replay.physical_outcomes_replayed(), 3);
    let end = fixture
        .records
        .iter()
        .position(|r| {
            matches!(
                r.transition(),
                TaskTransition::ChildSettled {
                    phase: TaskPlanPhase::RecoveryReady,
                    ..
                }
            )
        })
        .expect("original refusal")
        + 1;
    let records = &fixture.records[..end];
    let progress = fixture
        .progress(&fixture.progress_source(records), records, &[])
        .expect("original failed prefix");
    assert!(progress.body().contains("FailedBeforePhysicalEffect"));
    assert!(progress.body().contains("phase=RecoveryReady"));
    assert!(progress.body().contains("original usage=[1,0,0,1,0,0,0]"));
    assert!(progress.body().contains("final_return_confirmed=false"));
    println!(
        "task_progress_refusal original_failed_attempt=true original_usage=true unresolved_retained=true no_physical_success=true provider=none"
    );
}
#[test]
fn task_replay_keeps_cancelled_physics_distinct_from_goal_completion() {
    let mut owner = owner();
    let home = owner.goal.home_anchor().clone();
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("original truth");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selection, at(0)).expect("start");
    owner.tick(at(0)).expect("actual dispatch");
    owner
        .cancel(at(100_000_000))
        .expect("original cancellation");
    let mut time = 100_000_000;
    let outcome = finish(&mut owner, &mut time);
    let records = owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect();
    let fixture = Fixture {
        owner,
        home,
        physical: vec![outcome],
        records,
    };
    let replay = fixture
        .replay(&fixture.records, &fixture.physical)
        .expect("original stopped reconstruction");
    assert_eq!(replay.phase(), TaskPlanPhase::Stopped);
    assert!(replay.completion().is_none());
    let progress = fixture
        .progress(
            &fixture.progress_source(&fixture.records),
            &fixture.records,
            &fixture.physical,
        )
        .expect("original cancelled history");
    assert!(progress.body().contains("phase=Stopped"));
    assert!(progress.body().contains("stop_requested="));
    assert!(progress.body().contains("Unresolved targets=[00000000000000000000000000000004,00000000000000000000000000000005,]; final_return_confirmed=false"));
    println!(
        "task_progress_cancel actual_sim=true original_stop=true final_return=false unresolved_retained=true no_goal_success=true provider=none"
    );
    let mut forged = fixture.records.clone();
    forged.push(TaskReplayRecord::new(
        forged.len(),
        at(time),
        TaskTransition::GoalAccepted {
            execution: outcome.settlement().execution_id(),
            intent: outcome.settlement().intent_id(),
            phase: TaskPlanPhase::Completed,
        },
    ));
    assert!(fixture.replay(&forged, &fixture.physical).is_err());
}

#[test]
fn task_replay_requires_independent_full_contract_and_original_goal_time() {
    use kinetra_core::{TaskDeclaration, VisitAndReturnGoal};
    let fixture = Fixture::complete();
    let expected = fixture.owner.task.declaration();
    let changed = TaskDeclaration::new(
        expected.identity(),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(6))
            .expect("changed goal"),
        expected.limits(),
    )
    .expect("untrusted declaration");
    let config = VisitGoalConfig::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
        Duration::from_millis(100),
    )
    .expect("age");
    let input = TaskReplayInput::new(&changed, &fixture.records, fixture.records.len(), false)
        .expect("consistent untrusted source");
    assert!(matches!(
        TaskJournalReplay::world(
            expected,
            input,
            &fixture.home,
            &fixture.physical,
            &fixture.owner.capabilities,
            &fixture.owner.profile,
            config
        ),
        Err(TaskReplayError::Declaration)
    ));
    let mut late = fixture.records.clone();
    let last = late.last_mut().expect("original final goal");
    *last = TaskReplayRecord::new(
        last.sequence(),
        at(last.recorded_at().as_nanos() + 200_000_000),
        last.transition().clone(),
    );
    let error = fixture
        .replay(&late, &fixture.physical)
        .expect_err("original feedback age cannot be refreshed");
    assert!(matches!(error, TaskReplayError::Goal(_)));
    assert!(std::error::Error::source(&error).is_some());
}

impl Fixture {
    fn operations(&self) -> Vec<kinetra_runtime::TaskReplayOperationRecord> {
        self.records
            .iter()
            .map(kinetra_runtime::TaskReplayOperationRecord::from)
            .collect()
    }
    fn operation_replay(
        &self,
        records: &[kinetra_runtime::TaskReplayOperationRecord],
        check: impl FnMut(&kinetra_runtime::TaskJournalRecord<WorldMotionIntent>) -> bool,
    ) -> Result<TaskReplaySummary, TaskReplayError> {
        let context = kinetra_runtime::TaskReplayWorldContext::new(
            self.owner.task.declaration(),
            &self.home,
            &self.owner.capabilities,
            &self.owner.profile,
            VisitGoalConfig::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
                Duration::from_millis(100),
            )
            .expect("age"),
        );
        let input = kinetra_runtime::TaskReplayOperationInput::new(
            self.owner.task.declaration(),
            records,
            self.owner.task.journal().produced_count(),
            false,
        )?;
        TaskJournalReplay::world_operations(context, input, &self.physical, check)
    }
    fn original_matches(
        &self,
        rebuilt: &kinetra_runtime::TaskJournalRecord<WorldMotionIntent>,
    ) -> bool {
        self.records
            .get(rebuilt.sequence())
            .is_some_and(|original| {
                original.recorded_at() == rebuilt.recorded_at()
                    && original.transition() == rebuilt.transition()
            })
    }
}
#[test]
fn decoded_operations_regenerate_every_original_record_without_sealed_source_constructors() {
    let fixture = Fixture::complete();
    let operations = fixture.operations();
    let mut inspected = Vec::new();
    let result = fixture
        .operation_replay(&operations, |rebuilt| {
            inspected.push(rebuilt.sequence());
            fixture.original_matches(rebuilt)
        })
        .expect("complete original field comparison");
    assert_eq!(inspected, (0..15).collect::<Vec<_>>());
    assert_eq!(
        result,
        fixture
            .replay(&fixture.records, &fixture.physical)
            .expect("existing replay")
    );
    assert!(matches!(
        operations[3].operation(),
        kinetra_runtime::TaskReplayOperation::SettleChild { .. }
    ));
    assert_eq!(result.completion(), fixture.owner.goal.completion());
}
#[test]
fn decoded_operations_refuse_original_payload_mismatch_and_stop_comparison_at_first_failure() {
    let fixture = Fixture::complete();
    let TaskTransition::ChildSettled {
        settlement,
        phase,
        receipt: Some(_),
    } = fixture.records[3].transition()
    else {
        panic!("actual original terminal ledger");
    };
    // These source operations are unchanged by dropping the claimed receipt.
    // Only full comparison with the independently regenerated record catches it.
    let altered_source = fixture.replace(
        3,
        TaskTransition::ChildSettled {
            settlement: *settlement,
            phase: *phase,
            receipt: None,
        },
    );
    let operations: Vec<_> = altered_source
        .iter()
        .map(kinetra_runtime::TaskReplayOperationRecord::from)
        .collect();
    assert_eq!(operations, fixture.operations());
    let mut inspected = Vec::new();
    let result = fixture.operation_replay(&operations, |rebuilt| {
        inspected.push(rebuilt.sequence());
        altered_source
            .get(rebuilt.sequence())
            .is_some_and(|source| {
                source.recorded_at() == rebuilt.recorded_at()
                    && source.transition() == rebuilt.transition()
            })
    });
    assert!(matches!(
        result,
        Err(TaskReplayError::Record { sequence: 3 })
    ));
    assert_eq!(inspected, [0, 1, 2, 3]);
    assert_eq!(fixture.owner.task.journal().produced_count(), 15);
}
#[test]
fn decoded_operations_reject_foreign_settlement_and_missing_source_before_goal_comparison() {
    use kinetra_runtime::{TaskReplayOperation, TaskReplayOperationRecord};
    let fixture = Fixture::complete();
    let mut operations = fixture.operations();
    let original = operations[3].clone();
    let TaskReplayOperation::SettleChild {
        execution,
        settled_at,
        ..
    } = original.operation()
    else {
        panic!("settlement operation")
    };
    operations[3] = TaskReplayOperationRecord::new(
        original.sequence(),
        original.recorded_at(),
        TaskReplayOperation::SettleChild {
            execution: *execution,
            intent: kinetra_core::IntentId::from_u128(999),
            settled_at: *settled_at,
        },
    );
    assert!(matches!(
        fixture.operation_replay(&operations, |r| fixture.original_matches(r)),
        Err(TaskReplayError::PhysicalProposal)
    ));
    assert!(matches!(
        fixture.operation_replay(&operations[..14], |_| true),
        Err(TaskReplayError::Incomplete)
    ));
    assert!(matches!(
        kinetra_runtime::TaskReplayOperationInput::new(
            fixture.owner.task.declaration(),
            &operations,
            15,
            true
        ),
        Err(TaskReplayError::Incomplete)
    ));
}

impl Fixture {
    fn progress_source(&self, records: &[TaskReplayRecord]) -> kinetra_core::MemorySourceReference {
        use kinetra_core::*;
        let task = self.owner.task.declaration().identity();
        MemorySourceReference::new(
            MemoryScope::new(task.principal(), RobotId::new(77).expect("robot")).expect("scope"),
            task,
            MemorySourceKind::Task,
            [42; 32],
            StateVersion::new(1),
            records
                .last()
                .map_or(task.declared_at(), TaskReplayRecord::recorded_at),
        )
        .expect("trusted test source assertion, not authenticated bytes")
    }
    fn progress(
        &self,
        source: &kinetra_core::MemorySourceReference,
        records: &[TaskReplayRecord],
        physical: &[WorldChildOutcome],
    ) -> Result<kinetra_runtime::MemoryTaskProjection, kinetra_runtime::MemoryTaskError> {
        let declaration = self.owner.task.declaration();
        let context = kinetra_runtime::TaskReplayWorldContext::new(
            declaration,
            &self.home,
            &self.owner.capabilities,
            &self.owner.profile,
            VisitGoalConfig::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
                Duration::from_millis(100),
            )
            .expect("age"),
        );
        let input = TaskReplayInput::new(declaration, records, records.len(), false)
            .map_err(|e| kinetra_runtime::MemoryTaskError::Replay(Box::new(e)))?;
        kinetra_runtime::MemoryTaskProjection::from_world_history(*source, context, input, physical)
    }
}
#[test]
fn task_progress_memory_replays_actual_sim_plans_attempts_unresolved_goals_and_completion() {
    use kinetra_core::*;
    let fixture = Fixture::complete();
    let original_count = fixture.owner.task.journal().produced_count();
    let source = fixture.progress_source(&fixture.records);
    let complete = fixture
        .progress(&source, &fixture.records, &fixture.physical)
        .expect("independent progress replay");
    assert!(complete.body().contains("phase=Completed"));
    assert!(
        complete
            .body()
            .contains("Unresolved targets=[]; final_return_confirmed=true")
    );
    assert!(complete.body().contains("original usage=[3,0,0,3,0,0,0]"));
    for outcome in &fixture.physical {
        assert!(complete.body().contains(&format!(
            "{:032x}",
            outcome.settlement().execution_id().as_u128()
        )));
        assert!(complete.body().contains(&format!(
            "{:032x}",
            outcome.settlement().intent_id().as_u128()
        )));
    }
    let prefix_records = &fixture.records[..5];
    let prefix_source = fixture.progress_source(prefix_records);
    let prefix = fixture
        .progress(&prefix_source, prefix_records, &fixture.physical[..1])
        .expect("original unfinished prefix");
    assert!(prefix.body().contains("phase=Ready"));
    assert!(prefix.body().contains(
        "Unresolved targets=[00000000000000000000000000000004,]; final_return_confirmed=false"
    ));
    let before_goal = &fixture.records[..4];
    let unsettled_goal = fixture
        .progress(
            &fixture.progress_source(before_goal),
            before_goal,
            &fixture.physical[..1],
        )
        .expect("settled child without accepted goal");
    assert!(unsettled_goal.body().contains(
        "Unresolved targets=[00000000000000000000000000000004,00000000000000000000000000000005,]"
    ));
    assert!(unsettled_goal.body().contains("VerifiedSuccess"));
    let now = Timestamp::from_nanos(ClockDomain::realtime(1).expect("clock"), 1);
    let retention = MemoryRetention::new(
        now,
        now.checked_add(Duration::from_secs(86400)).expect("end"),
    )
    .expect("retention");
    let record = complete
        .record(MemoryId::new(9).expect("id"), retention)
        .expect("historical fact");
    assert_eq!(record.evidence(), MemoryEvidence::RecordedFact);
    assert_eq!(record.created_at(), source.recorded_at());
    assert_eq!(record.kind(), MemoryKind::Task(source.task()));
    assert_eq!(record.tags()[0].as_ref(), "task-progress-v1");
    assert_eq!(
        complete.inspect(&source, &record),
        MemorySourceStatus::Verified
    );
    assert_eq!(
        prefix.inspect(&prefix_source, &record),
        MemorySourceStatus::Corrupt
    );
    assert_eq!(
        fixture.owner.task.journal().produced_count(),
        original_count
    );
    println!(
        "task_progress_memory actual_sim=true full_plan_ids=true original_usage=true child_success_not_goal=true unresolved_exact=true original_time=true historical_only=true provider=none"
    );
}
#[test]
fn task_progress_memory_refuses_missing_physics_forged_completion_retiming_and_foreign_scope() {
    use kinetra_core::*;
    let fixture = Fixture::complete();
    let source = fixture.progress_source(&fixture.records);
    assert!(matches!(
        fixture.progress(&source, &fixture.records, &fixture.physical[..2]),
        Err(kinetra_runtime::MemoryTaskError::Replay(_))
    ));
    let mut forged = fixture.records[..5].to_vec();
    let last = forged.last_mut().expect("accepted goal");
    let TaskTransition::GoalAccepted {
        execution, intent, ..
    } = last.transition()
    else {
        panic!("original goal record")
    };
    *last = TaskReplayRecord::new(
        last.sequence(),
        last.recorded_at(),
        TaskTransition::GoalAccepted {
            execution: *execution,
            intent: *intent,
            phase: TaskPlanPhase::Completed,
        },
    );
    assert!(matches!(
        fixture.progress(
            &fixture.progress_source(&forged),
            &forged,
            &fixture.physical[..1]
        ),
        Err(kinetra_runtime::MemoryTaskError::Replay(_))
    ));
    let retimed = MemorySourceReference::new(
        source.scope(),
        source.task(),
        source.kind(),
        source.digest(),
        source.version(),
        source
            .recorded_at()
            .checked_add(Duration::from_nanos(1))
            .expect("later"),
    )
    .expect("untrusted source");
    assert!(matches!(
        fixture.progress(&retimed, &fixture.records, &fixture.physical),
        Err(kinetra_runtime::MemoryTaskError::Binding)
    ));
    let identity = source.task();
    let foreign = TaskIdentity::new(
        TaskId::from_u128(99),
        identity.session(),
        identity.principal(),
        identity.declared_at(),
        identity.deadline(),
    )
    .expect("foreign task");
    let foreign = MemorySourceReference::new(
        source.scope(),
        foreign,
        source.kind(),
        source.digest(),
        source.version(),
        source.recorded_at(),
    )
    .expect("foreign source");
    assert!(matches!(
        fixture.progress(&foreign, &fixture.records, &fixture.physical),
        Err(kinetra_runtime::MemoryTaskError::Binding)
    ));
    println!(
        "task_progress_memory_fault actual_sim=true missing_physics=refused forged_completion=refused retimed=refused foreign_task=refused no_execution=true provider=none"
    );
}

#[test]
fn task_progress_memory_refuses_full_history_over_body_capacity_without_truncation() {
    let mut owner = owner();
    let home = owner.goal.home_anchor().clone();
    let mut time = 0;
    for _ in 0..2 {
        owner
            .refresh_world(at(time), Duration::from_millis(1))
            .expect("original short validity");
        let selection = owner
            .selection(WorldEntityId::from_u128(4), at(time))
            .expect("original selection");
        time += 2_000_000;
        owner
            .start_step(selection, at(time))
            .expect_err("original stale bridge refusal");
    }
    let physical = [4, 5, 6]
        .map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time))
        .to_vec();
    let records = owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect();
    let fixture = Fixture {
        owner,
        home,
        physical,
        records,
    };
    let summary = fixture
        .replay(&fixture.records, &fixture.physical)
        .expect("complete original history");
    assert_eq!(summary.phase(), TaskPlanPhase::Completed);
    assert_eq!(summary.used(TaskWorkKind::MotionAttempt), 5);
    assert_eq!(summary.used(TaskWorkKind::Recovery), 2);
    let projected = fixture.progress(
        &fixture.progress_source(&fixture.records),
        &fixture.records,
        &fixture.physical,
    );

    assert!(matches!(
        projected,
        Err(kinetra_runtime::MemoryTaskError::Contract(
            kinetra_core::MemoryContractError::Capacity
        ))
    ));
    assert_eq!(fixture.owner.task.used(TaskWorkKind::MotionAttempt), 5);
    assert_eq!(fixture.owner.task.used(TaskWorkKind::Recovery), 2);
    println!(
        "task_progress_capacity actual_sim=true original_completed=true original_failed_attempts=2 full_replay=true projection=refused no_truncation=true original_usage=true provider=none"
    );
}

#[path = "task_memory_progress_update_tests.rs"]
mod task_memory_updates;

#[path = "task_memory_progress_archive_tests.rs"]
pub(in crate::autonomous_sim) mod task_progress_archives;
