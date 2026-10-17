//! A persistent physical Sim source serves independent Task B; no owner/budget restoration.
use super::*;
use kinetra_agent::{
    AgentContextMemoryRecord, AgentContextProfile, AgentContextQueries, AgentContextReadAdmission,
    AgentContextViews, AgentMemoryQueries, AgentMemoryReadAdmission, AgentMemorySnapshot,
    AgentMemoryView, AgentTaskBinding,
};
use kinetra_core::{
    ContextId, ContextMemoryEntry, ContextMemoryHealth, ContextMemoryUse, ContextReceiptReference,
    ContextReceiptSource, ContextRobotState, CorrelationId, MemorySourceStatus, StateSnapshot,
    StateSourceId, WorldEntityConfidence,
};
use kinetra_protocol::{
    AgentContextQueryRequest, AgentMemoryQueryRequest, ContextQueryArchive, ContextQueryOutcome,
    MemoryQueryArchive, encode_agent_task_declaration,
};
use kinetra_runtime::TaskPlanCoordinator;
struct NoReceipts;
impl ContextReceiptSource for NoReceipts {
    fn inspect(&self, _: &ContextReceiptReference) -> MemorySourceStatus {
        panic!("independent reader B executed no physical child")
    }
}
struct Reader {
    owner: TaskPlanCoordinator<kinetra_core::WorldMotionIntent>,
    binding: AgentTaskBinding,
    original: AgentContextMemoryRecord,
    current: MemoryIndex,
    history: kinetra_core::MemoryRecord,
}
fn reader(fixture: &Fixture, facts: &MemoryEpisodeProjection) -> Reader {
    let history = facts
        .record(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            at(fixture.time),
            MemoryRetention::new(retention_time(1), retention_time(1_000_000_001))
                .expect("retention"),
        )
        .expect("original replayed World facts");
    let mut index = MemoryIndex::new(fixture.queries.scope());
    index
        .insert(history.clone())
        .expect("source linked original history");
    let bytes = MemoryArchive::new(index.snapshot().expect("complete snapshot"))
        .encode()
        .expect("original memory bytes");
    let memory = MemoryArchive::decode(&bytes).expect("whole original cold memory");
    let start = at(fixture.time + 1);
    let declaration = TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(7),
            SessionId::from_u128(8),
            PrincipalId::from_u128(3),
            start,
            at(fixture.time + 180_000_000_001),
        )
        .expect("independent B identity"),
        fixture.root.declaration().goal().clone(),
        fixture.root.declaration().limits(),
    )
    .expect("independent B declaration");
    let binding = AgentTaskBinding::new(
        declaration.identity(),
        &encode_agent_task_declaration(&declaration),
        start,
    )
    .expect("independent B binding");
    let mut owner = TaskPlanCoordinator::new(declaration.clone());
    let queries =
        AgentMemoryQueries::new(fixture.queries.scope(), declaration.clone()).expect("B facade");
    let request = AgentMemoryQueryRequest::new(
        CorrelationId::new(90).expect("cause"),
        declaration,
        start,
        "World",
    )
    .expect("original B read");
    let AgentMemoryReadAdmission::Admitted(read) = queries
        .begin_request(&mut owner, request, Some(fixture.conditions()), start)
        .expect("original admission")
    else {
        panic!("original B read must admit");
    };
    let loaded = AgentMemorySnapshot::new(memory.snapshot());
    let outcome = queries
        .finish_request(
            *read,
            &owner,
            AgentMemoryView::Ready {
                conditions: Some(fixture.conditions()),
                snapshot: &loaded,
                sources: facts,
                retention_now: Some(retention_time(2)),
            },
            at(fixture.time + 2),
        )
        .expect("complete original B query");
    let bytes = MemoryQueryArchive::new(outcome)
        .encode()
        .expect("complete query bytes");
    let original =
        AgentContextMemoryRecord::from_archive(&bytes, &binding, fixture.queries.scope())
            .expect("original B query metadata");
    Reader {
        owner,
        binding,
        original,
        current: MemoryIndex::from_snapshot(memory.snapshot()),
        history,
    }
}
fn context(
    fixture: &mut Fixture,
    facts: &MemoryEpisodeProjection,
    reader: &mut Reader,
    id: u128,
    time: u64,
) -> ContextQueryArchive {
    let original = reader.owner.declaration().clone();
    let at = at(time);
    // The same persistent Sim body is independently captured for the new task. No second
    // device writer, frame alias, historical owner or restored execution permit is created.
    fixture
        .owner
        .refresh_world(at, Duration::from_secs(30))
        .expect("actual current source capture");
    let world = fixture
        .owner
        .entities()
        .iter()
        .map(|id| {
            fixture
                .owner
                .selection(*id, at)
                .expect("current original selection")
        })
        .collect::<Vec<_>>();
    let feedback = fixture
        .owner
        .feedback(at)
        .expect("actual physical body observation");
    let robot = StateSnapshot::with_ttl(
        feedback,
        StateVersion::new(fixture.owner.state_version + 1),
        StateSourceId::from_u128(fixture.owner.id(13)),
        at,
        Duration::from_millis(100),
    )
    .expect("current Robot snapshot");
    let profile = AgentContextProfile {
        conditions: Some(fixture.conditions()),
        control_frame: fixture.owner.profile.control_frame(),
        minimum_confidence: WorldEntityConfidence::new(0.9).expect("commissioned threshold"),
        scene_revision: world[0].scene_revision(),
    };
    let queries = AgentContextQueries::new(&reader.binding, fixture.queries.scope())
        .expect("B Context facade");
    let request = AgentContextQueryRequest::new(ContextId::new(id).expect("cause"), original, at)
        .expect("B Context request");
    let AgentContextReadAdmission::Admitted(read) = queries
        .begin_request(&mut reader.owner, request, profile, at)
        .expect("B original Context charge")
    else {
        panic!("B admitted");
    };
    let outcome = queries
        .finish_request(
            *read,
            &reader.owner,
            AgentContextViews {
                id: ContextId::new(id).expect("cause"),
                conditions: profile.conditions,
                retention_now: Some(retention_time(3)),
                control_frame: profile.control_frame,
                minimum_confidence: profile.minimum_confidence,
                scene_revision: profile.scene_revision,
                robot: Some(ContextRobotState::Motion(robot)),
                world: &world,
                capabilities: &[],
                receipts: &[],
                receipt_sources: &NoReceipts,
                bulk: &[],
                memory: reader
                    .original
                    .input(Some(&reader.current), facts)
                    .expect("current independent history"),
                conflicts: &[],
            },
            at,
        )
        .expect("B source comparison under original charge");
    ContextQueryArchive::new(outcome)
}
fn packet(archive: &ContextQueryArchive) -> &kinetra_core::ContextPacket {
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("original response");
    };
    response.archive().recorded_packet()
}
#[test]
fn actual_persistent_sim_world_source_marks_independent_task_history_contradicted_after_new_observation()
 {
    let mut fixture = Fixture::new();
    fixture.success();
    let facts = fixture.project();
    let old = facts
        .world_selection(
            &facts.source(),
            &facts
                .record(
                    MemoryId::new(1).expect("id"),
                    MemoryRevision::FIRST,
                    at(fixture.time),
                    MemoryRetention::new(retention_time(1), retention_time(1_000_000_001))
                        .expect("retention"),
                )
                .expect("historical record"),
        )
        .expect("unchanged structured replay fact");
    let mut reader = reader(&fixture, &facts);
    let time = fixture.time + 3;
    let before = context(&mut fixture, &facts, &mut reader, 91, time);
    assert!(matches!(
        packet(&before).memory().entries(),
        [ContextMemoryEntry::Historical {
            usage: ContextMemoryUse::Historical,
            ..
        }]
    ));
    let pose = fixture.owner.truth[0];
    fixture.owner.truth[0] = kinetra_core::PlanarPose::new(
        pose.frame(),
        pose.x_meters() + 0.1,
        pose.y_meters(),
        pose.heading_radians(),
    )
    .expect("operator-selected environment change");
    let changed = context(&mut fixture, &facts, &mut reader, 92, time + 1);
    let current = packet(&changed);
    assert_eq!(current.memory().health(), ContextMemoryHealth::Degraded);
    assert!(
        matches!(current.memory().entries(), [ContextMemoryEntry::Historical {
        record, usage: ContextMemoryUse::Contradicted(id)
    }] if **record == reader.history && *id == WorldEntityId::from_u128(4))
    );
    let selected = current
        .world()
        .iter()
        .find(|v| v.selection().record().entity_id() == WorldEntityId::from_u128(4))
        .expect("current entity");
    assert!(selected.is_current());
    assert_ne!(
        selected.selection().record().geometry(),
        old.record().geometry()
    );
    assert_eq!(current.progress().usage().memory_queries, 1);
    assert_eq!(current.progress().usage().motions, 0);
    assert!(current.progress().visited().is_empty());
    assert_eq!(
        current.memory().reference(),
        Some(reader.original.reference())
    );
    assert_ne!(current.original().identity(), facts.source().task());
    assert_eq!(fixture.owner.retained_steps, 1);
    let path = fixture.recording.directory.join("independent-b-context.pb");
    let mut file = File::create(&path).expect("original B Context fixture file");
    changed
        .write_to(&mut file)
        .expect("complete original context");
    file.sync_all().expect("durable fixture bytes");
    drop(file);
    let reopened = ContextQueryArchive::read_from(&mut File::open(path).expect("cold B context"))
        .expect("independent complete B Context");
    assert_eq!(reopened, changed);
    assert_eq!(
        facts.world_selection(&facts.source(), &reader.history),
        Some(old)
    );
    println!(
        "context_world_conflict actual_sim=true original_world_replay=true independent_task_b=true shared_physical_body=true current_world_changed=true original_memory_unchanged=true typed_contradiction=true original_context_cold_reopened=true motions_b=0 provider=none"
    );
}
