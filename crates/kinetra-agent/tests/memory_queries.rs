//! Read-admission fixtures plus one actual saved Episode; no model execution.
use kinetra_agent::*;
use kinetra_core::*;
use kinetra_runtime::{
    MotionVerificationConfig, MotionVerifier, TaskMemoryReadError, TaskPlanCoordinator,
    TaskWorkKind,
};
use std::{cell::Cell, thread, time::Duration};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(2).expect("new task clock"), n)
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(1).expect("test retention clock"), n)
}
fn scope(robot: u64) -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(3),
        RobotId::new(u128::from(robot)).expect("robot"),
    )
    .expect("scope")
}
fn declaration(queries: u16) -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(20),
            SessionId::from_u128(21),
            scope(1).principal(),
            at(0),
            at(1_000_000_000),
        )
        .expect("original task"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::new(2, 0, 1, queries).expect("original limits"),
    )
    .expect("declaration")
}
fn queries() -> AgentMemoryQueries {
    AgentMemoryQueries::new(scope(1), declaration(128)).expect("trusted full binding")
}
fn owner() -> TaskPlanCoordinator<u8> {
    TaskPlanCoordinator::new(declaration(128))
}
fn conditions(revision: u64) -> MemoryConditions {
    MemoryConditions::new(
        StateVersion::new(1),
        SkillRevision::new(revision).expect("skill"),
    )
    .expect("body")
}

fn original() -> MemoryEpisodeProjection {
    const BYTES: &[u8] = include_bytes!("memory_episode_source.pb");
    let (_, digest) = kinetra_protocol::EpisodeArchive::<4096, 1>::decode_with_digest(BYTES)
        .expect("fixed original saved archive");
    let clock = ClockDomain::simulation(0x18db_af1c_0d00_daa8_68cc).expect("original clock");
    let time = |n| Timestamp::from_nanos(clock, n);
    let task = TaskIdentity::new(
        TaskId::from_u128(0xaf1c_0d00_daa8_68cc),
        SessionId::from_u128(0x18db_af1c_0d00_daa8_68cc),
        scope(1).principal(),
        time(0),
        time(180_000_000_000),
    )
    .expect("independent original fixture association");
    let source = MemorySourceReference::new(
        scope(1),
        task,
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(0x0413_bc01_1d84_4d66_50e2_5da6),
            execution: ExecutionId::from_u128(0x0413_bc01_1d84_4d66_50e2_5d43),
        },
        digest,
        StateVersion::new(2),
        time(29_636_720_289),
    )
    .expect("original pinned reference");
    let binding = MemoryEpisodeBinding::new(
        source,
        RuntimeId::new(0xaf1c_0d00_daa8_68cc).expect("runtime"),
        RuntimeGenerationId::new(0x18db_af1c_0d00_daa8_68cc).expect("generation"),
        conditions(3),
        DeviceId::from_u128(0x18db_af1c_0d00_daa8_68cc),
        MotionVerifier::new(
            MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
                .expect("independent original worker profile"),
        ),
    )
    .expect("independent source binding");
    AgentMemoryEpisodeReader::new(binding)
        .decode::<4096, 1>(BYTES)
        .expect("actual source facts")
}
fn snapshot(projection: &MemoryEpisodeProjection) -> AgentMemorySnapshot {
    let record = projection
        .record(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            projection.source().recorded_at(),
            MemoryRetention::new(wall(0), wall(10000)).expect("explicit retention fixture"),
        )
        .expect("canonical experience");
    AgentMemorySnapshot::new(
        &MemorySnapshot::new(scope(1), MemoryRevision::FIRST, &[record], &[]).expect("snapshot"),
    )
}
fn view<'a>(
    snapshot: &'a AgentMemorySnapshot,
    sources: &'a dyn MemorySource,
) -> AgentMemoryView<'a> {
    AgentMemoryView::Ready {
        snapshot,
        sources,
        conditions: Some(conditions(3)),
        retention_now: Some(wall(10)),
    }
}
struct Probe {
    count: Cell<usize>,
    status: MemorySourceStatus,
}
impl MemorySource for Probe {
    fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
        self.count.set(self.count.get() + 1);
        self.status
    }
}
#[test]
fn actual_task_a_facts_reach_bound_task_b_read_only_with_original_times_and_shared_charge() {
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    owner
        .reserve_work(TaskWorkKind::StateQuery, at(1))
        .expect("earlier actual total-query charge");
    let read = query
        .begin(&mut owner, "episode", Some(conditions(3)), at(2))
        .expect("admitted");
    assert_eq!(read.deadline(), at(100_000_002));
    let result = query
        .finish(read, &owner, view(&snapshot, &source), at(3))
        .expect("independent historical result");
    assert_eq!(result.availability(), AgentMemoryAvailability::Available);
    assert_eq!(result.ordinal(), 1);
    assert_eq!(result.query_ordinal(), 2);
    assert_eq!(result.task(), declaration(128).identity());
    assert_eq!(result.scope(), scope(1));
    assert_eq!(result.generation(), Some(MemoryRevision::FIRST));
    assert_eq!(result.requested_at(), at(2));
    assert_eq!(result.completed_at(), at(3));
    assert_eq!(result.hits().len(), 1);
    assert_eq!(result.hits()[0].sources(), [source.source()]);
    assert_ne!(result.hits()[0].sources()[0].task(), result.task());
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 2);
}
#[test]
fn forty_eight_unavailable_attempts_are_charged_across_recreated_facades_and_stop_stays_independent()
 {
    let mut owner = owner();
    owner
        .reserve_work(TaskWorkKind::StateQuery, at(0))
        .expect("other original query");
    for ordinal in 1_u16..=48 {
        let query = queries();
        let read = query
            .begin(&mut owner, "", None, at(u64::from(ordinal)))
            .expect("original subset");
        let result = query
            .finish(
                read,
                &owner,
                AgentMemoryView::Unavailable(AgentMemoryUnavailable::Storage),
                at(u64::from(ordinal)),
            )
            .expect("explicit unavailable");
        assert_eq!(result.ordinal(), ordinal);
        assert!(result.hits().is_empty());
        assert_eq!(result.generation(), None);
        assert_eq!(
            result.availability(),
            AgentMemoryAvailability::Unavailable(AgentMemoryUnavailable::Storage)
        );
    }
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 49);
    assert_eq!(owner.memory_queries_used(), 48);
    assert!(matches!(
        queries().begin(&mut owner, "", None, at(49)),
        Err(AgentMemoryQueryError::Task(TaskMemoryReadError::Exhausted))
    ));
    owner
        .stop(CancellationReason::CallerRequested, at(50))
        .expect("Stop needs no memory/query credit");
}
#[test]
fn smaller_original_total_query_budget_is_not_extended_to_forty_eight() {
    let original = declaration(1);
    let query = AgentMemoryQueries::new(scope(1), original.clone()).expect("binding");
    let mut owner = TaskPlanCoordinator::<u8>::new(original);
    let read = query
        .begin(&mut owner, "", None, at(1))
        .expect("single original query");
    drop(read);
    assert!(query.begin(&mut owner, "", None, at(2)).is_err());
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn source_rejection_and_clock_uncertainty_are_degraded_not_healthy_empty() {
    let original = original();
    let snapshot = snapshot(&original);
    let query = queries();
    let mut owner = owner();
    for status in [
        MemorySourceStatus::Missing,
        MemorySourceStatus::Corrupt,
        MemorySourceStatus::Unchecked,
    ] {
        let source = Probe {
            count: Cell::new(0),
            status,
        };
        let read = query
            .begin(&mut owner, "", Some(conditions(3)), at(1))
            .expect("charge");
        let result = query
            .finish(read, &owner, view(&snapshot, &source), at(2))
            .expect("degraded output");
        assert_eq!(result.availability(), AgentMemoryAvailability::Degraded);
        assert!(result.hits().is_empty());
        assert_eq!(source.count.get(), 1);
        let exclusions = result.exclusions();
        assert_eq!(
            exclusions.source_missing + exclusions.source_corrupt + exclusions.source_unchecked,
            1
        );
    }
}
#[test]
fn malformed_keywords_changed_declaration_and_foreign_snapshot_cannot_read_or_reset_usage() {
    let query = queries();
    let mut owner = owner();
    for text in ["x".repeat(257), "bad\nquery".into()] {
        assert!(query.begin(&mut owner, &text, None, at(0)).is_err());
    }
    assert_eq!(owner.memory_queries_used(), 0);
    let mut changed = TaskPlanCoordinator::<u8>::new(declaration(127));
    assert!(query.begin(&mut changed, "", None, at(0)).is_err());
    let read = query.begin(&mut owner, "", None, at(1)).expect("charge");
    let foreign = AgentMemorySnapshot::new(
        &MemorySnapshot::new(scope(2), MemoryRevision::FIRST, &[], &[]).expect("other robot"),
    );
    let source = Probe {
        count: Cell::new(0),
        status: MemorySourceStatus::Unchecked,
    };
    assert!(
        query
            .finish(
                read,
                &owner,
                AgentMemoryView::Ready {
                    snapshot: &foreign,
                    sources: &source,
                    conditions: None,
                    retention_now: Some(wall(1))
                },
                at(2)
            )
            .is_err()
    );
    assert_eq!(source.count.get(), 0);
    assert_eq!(owner.memory_queries_used(), 1);
}
#[test]
fn same_task_id_replacement_owner_and_post_stop_results_are_rejected_before_sources() {
    let query = queries();
    let mut old = owner();
    let read = query
        .begin(&mut old, "", Some(conditions(3)), at(1))
        .expect("old original admission");
    let mut replacement = owner();
    drop(
        query
            .begin(&mut replacement, "", Some(conditions(3)), at(1))
            .expect("matching ordinal on distinct owner"),
    );
    let original = original();
    let snapshot = snapshot(&original);
    let source = Probe {
        count: Cell::new(0),
        status: MemorySourceStatus::Unchecked,
    };
    assert!(matches!(
        query.finish(read, &replacement, view(&snapshot, &source), at(2)),
        Err(AgentMemoryQueryError::Task(TaskMemoryReadError::Owner))
    ));
    let read = query
        .begin(&mut old, "", Some(conditions(3)), at(2))
        .expect("second charge");
    old.stop(CancellationReason::CallerRequested, at(3))
        .expect("close");
    assert!(
        query
            .finish(read, &old, view(&snapshot, &source), at(4))
            .is_err()
    );
    assert_eq!(source.count.get(), 0);
}
#[test]
fn paused_simulation_clock_cannot_rescue_late_io_delivery_or_changed_body() {
    let query = queries();
    let mut owner = owner();
    let original = original();
    let snapshot = snapshot(&original);
    let read = query
        .begin(&mut owner, "", Some(conditions(3)), at(1))
        .expect("original deadline");
    thread::sleep(Duration::from_millis(120));
    assert!(matches!(
        query.finish(read, &owner, view(&snapshot, &original), at(2)),
        Err(AgentMemoryQueryError::Task(TaskMemoryReadError::Expired))
    ));
    let read = query
        .begin(&mut owner, "", Some(conditions(3)), at(3))
        .expect("new charged query");
    assert!(matches!(
        query.finish(
            read,
            &owner,
            AgentMemoryView::Ready {
                snapshot: &snapshot,
                sources: &original,
                conditions: Some(conditions(4)),
                retention_now: Some(wall(10))
            },
            at(4)
        ),
        Err(AgentMemoryQueryError::ConditionsChanged)
    ));
    assert_eq!(owner.memory_queries_used(), 2);
}
#[test]
fn foreign_clock_original_expiry_and_short_remaining_deadline_are_enforced() {
    let query = queries();
    let mut owner = owner();
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).expect("foreign clock kind"), 1);
    assert!(query.begin(&mut owner, "", None, foreign).is_err());
    assert!(
        query
            .begin(&mut owner, "", None, at(1_000_000_000))
            .is_err()
    );
    assert_eq!(owner.memory_queries_used(), 0);
    let read = query
        .begin(&mut owner, "", None, at(990_000_000))
        .expect("ten ms remain");
    assert_eq!(read.deadline(), at(1_000_000_000));
    assert!(
        query
            .finish(
                read,
                &owner,
                AgentMemoryView::Unavailable(AgentMemoryUnavailable::Source),
                at(1_000_000_000)
            )
            .is_err()
    );
}

#[test]
fn missing_retention_anchor_excludes_history_as_degraded() {
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    let read = query
        .begin(&mut owner, "", Some(conditions(3)), at(1))
        .expect("charged read");
    let result = query
        .finish(
            read,
            &owner,
            AgentMemoryView::Ready {
                snapshot: &snapshot,
                sources: &source,
                conditions: Some(conditions(3)),
                retention_now: None,
            },
            at(2),
        )
        .expect("explicit uncertain retention");
    assert_eq!(result.availability(), AgentMemoryAvailability::Degraded);
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().clock_uncertain, 1);
    assert_eq!(owner.memory_queries_used(), 1);
}
#[test]
fn completion_crossing_wall_deadline_does_not_deliver_inspected_history() {
    struct Delayed;
    impl MemorySource for Delayed {
        fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
            // Deliberately invalid trusted-source implementation: test the final time guard.
            thread::sleep(Duration::from_millis(120));
            MemorySourceStatus::Missing
        }
    }
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    let read = query
        .begin(&mut owner, "", Some(conditions(3)), at(1))
        .expect("charged read");
    assert!(matches!(
        query.finish(read, &owner, view(&snapshot, &Delayed), at(2)),
        Err(AgentMemoryQueryError::Task(TaskMemoryReadError::Expired))
    ));
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}

#[path = "fixtures/memory_query_wire.rs"]
mod wire;

#[path = "fixtures/context.rs"]
mod context;
