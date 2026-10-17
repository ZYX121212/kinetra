//! Trusted bounded-capture fixtures; no model, file backend or physical action.
use kinetra_agent::{
    AgentContextMemoryInput, AgentContextProfile, AgentContextQueries, AgentContextQueryError,
    AgentContextViews, AgentTaskBinding,
};
use kinetra_core::{
    CancellationReason, ClockDomain, ContextId, ContextPacket, ContextReceiptReference,
    ContextReceiptSource, FrameId, MemoryConditions, MemoryScope, MemorySourceStatus, PrincipalId,
    RobotId, SessionId, SkillRevision, StateVersion, TaskDeclaration, TaskId, TaskIdentity,
    TaskLimits, Timestamp, VisitAndReturnGoal, WorldEntityConfidence, WorldEntityId,
    WorldMotionIntent, WorldSceneRevision,
};
use kinetra_protocol::{ContextArchive, ContextArchiveFreshness, encode_agent_task_declaration};
use kinetra_runtime::{TaskContextAssemblyError, TaskPlanCoordinator, TaskPlanError, TaskWorkKind};
use std::time::Duration;
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(77).expect("epoch"), n)
}
fn scope(robot: u128) -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(3),
        RobotId::new(robot).expect("robot"),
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
        .expect("identity"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::new(2, 0, 1, queries).expect("limits"),
    )
    .expect("task")
}
fn queries(queries: u16, robot: u128) -> AgentContextQueries {
    let declaration = declaration(queries);
    let binding = AgentTaskBinding::new(
        declaration.identity(),
        &encode_agent_task_declaration(&declaration),
        at(0),
    )
    .expect("pinned task");
    AgentContextQueries::new(&binding, scope(robot)).expect("trusted facade")
}
fn profile() -> AgentContextProfile {
    AgentContextProfile {
        conditions: Some(
            MemoryConditions::new(StateVersion::new(1), SkillRevision::new(1).expect("skill"))
                .expect("conditions"),
        ),
        control_frame: FrameId::from_u128(1),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
        scene_revision: WorldSceneRevision::new(1),
    }
}
struct NoReceipts;
impl ContextReceiptSource for NoReceipts {
    fn inspect(&self, _: &ContextReceiptReference) -> MemorySourceStatus {
        panic!("task with no child must not inspect a physical receipt")
    }
}
fn views(id: u128, p: AgentContextProfile) -> AgentContextViews<'static> {
    AgentContextViews {
        id: ContextId::new(id).expect("cause"),
        conditions: p.conditions,
        retention_now: None,
        control_frame: p.control_frame,
        minimum_confidence: p.minimum_confidence,
        scene_revision: p.scene_revision,
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        receipt_sources: &NoReceipts,
        bulk: &[],
        memory: AgentContextMemoryInput::NotRequested,
        conflicts: &[],
    }
}
fn begin(
    q: &AgentContextQueries,
    owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
    id: u128,
) -> kinetra_agent::AgentContextRead {
    q.begin(owner, ContextId::new(id).expect("cause"), profile(), at(1))
        .expect("admitted")
}
fn assert_bound(packet: &ContextPacket) {
    assert_eq!(packet.original(), &declaration(128));
    assert_eq!(packet.scope(), scope(1));
    assert_eq!(packet.progress().usage().motions, 0);
    assert_eq!(packet.progress().usage().model_calls, 0);
    assert!(packet.progress().visited().is_empty());
}
#[test]
fn original_read_charged_before_capture_complete_record_and_digest_do_not_reset_usage() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let read = begin(&q, &mut owner, 9);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
    assert_eq!(read.id(), ContextId::new(9).expect("id"));
    assert_eq!(read.deadline(), at(100_000_001));
    // Other original work during capture remains in the completion snapshot.
    owner
        .reserve_work(TaskWorkKind::StateQuery, at(2))
        .expect("another read");
    let result = q
        .finish(read, &owner, views(9, profile()), at(3))
        .expect("context");
    assert_bound(result.packet());
    assert_eq!(result.packet().assembled_at(), at(3));
    assert_eq!(result.requested_at(), at(1));
    assert_eq!(result.ordinal(), 1);
    assert_eq!(result.packet().progress().usage().queries, 2);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 2);
    let (archive, digest) =
        ContextArchive::decode_with_digest(result.record()).expect("independent read");
    assert_eq!(archive.freshness(), ContextArchiveFreshness::Historical);
    assert_eq!(archive.recorded_packet(), result.packet());
    assert_eq!(digest, result.digest());
    assert_eq!(archive.encode().expect("same bytes"), result.record());
}
#[test]
fn replacement_owner_with_identical_declaration_and_ordinal_cannot_consume_original_read() {
    let q = queries(128, 1);
    let mut original = TaskPlanCoordinator::new(declaration(128));
    let read = begin(&q, &mut original, 9);
    let mut replacement = TaskPlanCoordinator::new(declaration(128));
    drop(begin(&q, &mut replacement, 9));
    assert!(matches!(
        q.finish(read, &replacement, views(9, profile()), at(2)),
        Err(AgentContextQueryError::Assembly(
            TaskContextAssemblyError::Binding
        ))
    ));
    assert_eq!(original.used(TaskWorkKind::StateQuery), 1);
    assert_eq!(replacement.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn facade_recreation_dropped_read_and_completion_failure_never_refund_or_reuse_id() {
    let mut owner = TaskPlanCoordinator::new(declaration(2));
    drop(begin(&queries(2, 1), &mut owner, 9));
    assert!(matches!(
        queries(2, 1).begin(
            &mut owner,
            ContextId::new(9).expect("cause"),
            profile(),
            at(2)
        ),
        Err(AgentContextQueryError::Assembly(
            TaskContextAssemblyError::Task(TaskPlanError::ReplayedIdentity)
        ))
    ));
    let read = queries(2, 1)
        .begin(
            &mut owner,
            ContextId::new(10).expect("cause"),
            profile(),
            at(2),
        )
        .expect("second");
    assert!(
        queries(2, 1)
            .finish(read, &owner, views(11, profile()), at(3))
            .is_err()
    );
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 2);
    assert!(
        queries(2, 1)
            .begin(
                &mut owner,
                ContextId::new(12).expect("cause"),
                profile(),
                at(3)
            )
            .is_err()
    );
    owner
        .stop(CancellationReason::CallerRequested, at(3))
        .expect("stop remains independent of query budget");
}
#[test]
fn changed_scope_profile_and_full_original_limits_are_refused_before_returning_data() {
    for mutation in 0..5 {
        let mut owner = TaskPlanCoordinator::new(declaration(128));
        let read = begin(&queries(128, 1), &mut owner, 9);
        let mut changed = profile();
        match mutation {
            0 => changed.conditions = None,
            1 => changed.control_frame = FrameId::from_u128(2),
            2 => changed.minimum_confidence = WorldEntityConfidence::new(0.9).expect("threshold"),
            3 => changed.scene_revision = WorldSceneRevision::new(2),
            _ => {}
        }
        let other = queries(128, if mutation == 4 { 2 } else { 1 });
        assert!(matches!(
            other.finish(read, &owner, views(9, changed), at(2)),
            Err(AgentContextQueryError::ProfileChanged)
        ));
        assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
    }
    let mut owner = TaskPlanCoordinator::new(declaration(127));
    assert!(
        queries(128, 1)
            .begin(
                &mut owner,
                ContextId::new(9).expect("cause"),
                profile(),
                at(1)
            )
            .is_err()
    );
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 0);
}
#[test]
fn stopped_backward_foreign_and_exact_substep_deadline_completion_are_refused() {
    for scenario in 0..4 {
        let q = queries(128, 1);
        let mut owner = TaskPlanCoordinator::new(declaration(128));
        let read = begin(&q, &mut owner, 9);
        let completion = match scenario {
            0 => {
                owner
                    .stop(CancellationReason::CallerRequested, at(2))
                    .expect("stop");
                at(3)
            }
            1 => at(0),
            2 => Timestamp::from_nanos(ClockDomain::simulation(78).expect("foreign"), 2),
            _ => at(100_000_001),
        };
        assert!(
            q.finish(read, &owner, views(9, profile()), completion)
                .is_err()
        );
        assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
    }
}
#[test]
fn paused_task_clock_does_not_extend_actual_wall_wait() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let read = begin(&q, &mut owner, 9);
    std::thread::sleep(Duration::from_millis(110));
    assert!(matches!(
        q.finish(read, &owner, views(9, profile()), at(2)),
        Err(AgentContextQueryError::Assembly(
            TaskContextAssemblyError::Expired
        ))
    ));
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn original_remaining_task_lifetime_shortens_both_capture_deadlines() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let start = at(999_000_000);
    let read = q
        .begin(
            &mut owner,
            ContextId::new(9).expect("cause"),
            profile(),
            start,
        )
        .expect("last millisecond");
    assert_eq!(read.deadline(), at(1_000_000_000));
    assert!(
        q.finish(read, &owner, views(9, profile()), at(1_000_000_000))
            .is_err()
    );
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}

#[path = "fixtures/context_query_wire.rs"]
mod wire;
