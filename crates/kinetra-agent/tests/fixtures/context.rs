//! Actual saved A source/read record into B context; B observation is controlled, no model/motion.
use super::*;
use kinetra_protocol::{AgentMemoryQueryRequest, MemoryQueryArchive, MemoryQueryOutcome};
use kinetra_runtime::{ContextAssemblyInput, ContextMemoryInput, MemoryIndex};
struct NoReceipts;
impl ContextReceiptSource for NoReceipts {
    fn inspect(&self, _: &ContextReceiptReference) -> MemorySourceStatus {
        panic!("B has no physical child")
    }
}
fn original_record(projection: &MemoryEpisodeProjection) -> MemoryRecord {
    projection
        .record(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            projection.source().recorded_at(),
            MemoryRetention::new(wall(0), wall(10000)).expect("retention"),
        )
        .expect("actual original fact projection")
}
#[test]
fn actual_saved_episode_and_original_query_record_enter_b_context_without_current_goal_or_authority()
 {
    let projection = original();
    let record = original_record(&projection);
    let original_snapshot = MemorySnapshot::new(
        scope(1),
        MemoryRevision::FIRST,
        std::slice::from_ref(&record),
        &[],
    )
    .expect("complete one-record fixture store");
    let loaded = AgentMemorySnapshot::new(&original_snapshot);
    let current = MemoryIndex::from_snapshot(&original_snapshot);
    let mut owner = TaskPlanCoordinator::<WorldMotionIntent>::new(declaration(128));
    let request = AgentMemoryQueryRequest::new(
        CorrelationId::new(90).expect("query cause"),
        declaration(128),
        at(1),
        "",
    )
    .expect("request");
    let AgentMemoryReadAdmission::Admitted(read) = queries()
        .begin_request(&mut owner, request, Some(conditions(3)), at(1))
        .expect("admission")
    else {
        panic!("original query must admit");
    };
    let outcome = queries()
        .finish_request(*read, &owner, view(&loaded, &projection), at(2))
        .expect("original read");
    let archive = MemoryQueryArchive::new(outcome);
    let bytes = archive.encode().expect("query record");
    let (reopened, digest) =
        MemoryQueryArchive::decode_with_digest(&bytes).expect("strict original-byte read");
    let MemoryQueryOutcome::Response(_) = reopened.outcome() else {
        panic!("original historical response");
    };
    let binding = AgentTaskBinding::new(
        declaration(128).identity(),
        &kinetra_protocol::encode_agent_task_declaration(&declaration(128)),
        at(0),
    )
    .expect("pinned B");
    let captured = AgentContextMemoryRecord::from_archive(&bytes, &binding, scope(1))
        .expect("actual original query record");
    let memory = captured
        .input(Some(&current), &projection)
        .expect("independent current source view");
    let result = assemble_b_context(&mut owner, memory);
    let packet = result.archive().recorded_packet();
    assert_eq!(result.ordinal(), 2);
    assert_eq!(result.request().requested_at(), at(3));
    assert_cold_context_query(&result);
    assert!(
        matches!(packet.memory().entries(),[ContextMemoryEntry::Historical {record:r,usage:ContextMemoryUse::Historical}] if **r==record)
    );
    assert_eq!(
        packet.memory().reference().expect("query source").digest(),
        digest
    );
    assert_eq!(packet.memory().queried_at(), Some(at(2)));
    assert_ne!(record.sources()[0].task(), packet.original().identity());
    assert_eq!(record.sources()[0], projection.source());
    assert_eq!(packet.progress().usage().queries, 2);
    assert_eq!(packet.progress().usage().memory_queries, 1);
    assert_eq!(packet.progress().usage().motions, 0);
    assert!(packet.progress().visited().is_empty());
    assert!(packet.receipts().is_empty());
    assert_eq!(packet.memory().health(), ContextMemoryHealth::Available);
    assert_cold_context(packet, &projection, digest);
    println!(
        "context_memory_record original_episode=true original_query=true independent_current_view=true original_charge=true historical_only=true provider=none"
    );
}

fn assert_cold_context(
    packet: &ContextPacket,
    source: &MemoryEpisodeProjection,
    query_digest: [u8; 32],
) {
    use kinetra_protocol::{ContextArchive, ContextArchiveFreshness};
    use std::{
        fs::{File, OpenOptions},
        os::unix::fs::OpenOptionsExt,
    };
    let archive = ContextArchive::new(packet.clone());
    let bytes = archive.encode().expect("complete context record");
    let (_, original_digest) =
        ContextArchive::decode_with_digest(&bytes).expect("original complete-byte reference");
    let path = std::env::temp_dir().join(format!(
        "kinetra-context-cold-{}-{}.ctx",
        std::process::id(),
        packet.id().get()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .expect("exclusive private test file");
    archive
        .write_to(&mut file)
        .expect("original write and flush");
    file.sync_all().expect("explicit test durability");
    drop(file);
    let mut reopened_file = File::open(&path).expect("independent cold open");
    let reopened =
        ContextArchive::read_from(&mut reopened_file).expect("bounded historical decode");
    drop(reopened_file);
    std::fs::remove_file(&path).expect("cleanup test file");
    assert_eq!(reopened.freshness(), ContextArchiveFreshness::Historical);
    assert_eq!(reopened.recorded_packet(), packet);
    let reencoded = reopened.encode().expect("no refreshed metadata");
    assert_eq!(reencoded, bytes);
    assert_eq!(
        ContextArchive::decode_with_digest(&reencoded)
            .expect("full digest")
            .1,
        original_digest
    );
    let old = reopened.recorded_packet();
    assert_eq!(
        old.memory()
            .reference()
            .expect("original query record")
            .digest(),
        query_digest
    );
    let ContextMemoryEntry::Historical { record, .. } = &old.memory().entries()[0] else {
        panic!("original A fact")
    };
    assert_eq!(
        source.inspect(&record.sources()[0], record),
        MemorySourceStatus::Verified
    );
    assert_ne!(record.sources()[0].task(), old.original().identity());
    assert_eq!(record.sources()[0], source.source());
    assert_eq!(old.assembled_at(), at(3));
    assert_eq!(old.memory().queried_at(), Some(at(2)));
    assert!(old.robot().is_none());
    assert!(old.world().is_empty());
}

fn assemble_b_context(
    owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
    memory: ContextMemoryInput<'_>,
) -> kinetra_protocol::AgentContextQueryResponse {
    assemble_b_context_current(owner, memory, Some(conditions(3)), Some(wall(10)))
}

fn assemble_b_context_current(
    owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
    memory: ContextMemoryInput<'_>,
    current_conditions: Option<MemoryConditions>,
    retention_now: Option<Timestamp>,
) -> kinetra_protocol::AgentContextQueryResponse {
    let binding = AgentTaskBinding::new(
        declaration(128).identity(),
        &kinetra_protocol::encode_agent_task_declaration(&declaration(128)),
        at(0),
    )
    .expect("pinned B declaration");
    let facade = AgentContextQueries::new(&binding, scope(1)).expect("commissioned B context");
    let request = kinetra_protocol::AgentContextQueryRequest::new(
        ContextId::new(91).expect("context cause"),
        declaration(128),
        at(3),
    )
    .expect("original B request");
    let AgentContextReadAdmission::Admitted(read) = facade
        .begin_request(
            owner,
            request,
            AgentContextProfile {
                conditions: current_conditions,
                control_frame: FrameId::from_u128(1),
                minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
                scene_revision: WorldSceneRevision::new(1),
            },
            at(3),
        )
        .expect("original pre-capture admission")
    else {
        panic!("B context must admit")
    };
    let outcome = facade
        .finish_request(
            *read,
            owner,
            ContextAssemblyInput {
                id: ContextId::new(91).expect("context cause"),
                conditions: current_conditions,
                retention_now,
                control_frame: FrameId::from_u128(1),
                minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
                scene_revision: WorldSceneRevision::new(1),
                robot: None,
                world: &[],
                capabilities: &[],
                receipts: &[],
                receipt_sources: &NoReceipts,
                bulk: &[],
                memory,
                conflicts: &[],
            },
            at(3),
        )
        .expect("independent B context");
    let kinetra_protocol::ContextQueryOutcome::Response(response) = outcome else {
        panic!("B response must retain original context");
    };
    *response
}

fn assert_cold_context_query(response: &kinetra_protocol::AgentContextQueryResponse) {
    use kinetra_protocol::{ContextQueryArchive, ContextQueryOutcome};
    use std::{
        fs::{File, OpenOptions},
        os::unix::fs::OpenOptionsExt,
    };
    let record =
        ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(response.clone())));
    let bytes = record.encode().expect("whole original response");
    let path = std::env::temp_dir().join(format!(
        "kinetra-context-query-cold-{}-{}.cqa",
        std::process::id(),
        response.request().context_id().get()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .expect("exclusive test record");
    record.write_to(&mut file).expect("write and flush");
    file.sync_all().expect("explicit test sync");
    drop(file);
    let reopened =
        ContextQueryArchive::read_from(&mut File::open(&path).expect("independent open"))
            .expect("historical receipt");
    std::fs::remove_file(path).expect("cleanup");
    assert_eq!(reopened, record);
    assert_eq!(reopened.encode().expect("original canonical bytes"), bytes);
    let (decoded, digest) =
        ContextQueryArchive::decode_with_digest(&bytes).expect("full byte digest");
    assert_eq!(decoded, record);
    assert_ne!(digest, [0; 32]);
}

fn capture_record(
    owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
    read_view: AgentMemoryView<'_>,
    completed_at: Timestamp,
) -> Vec<u8> {
    let request = AgentMemoryQueryRequest::new(
        CorrelationId::new(90).expect("cause"),
        declaration(128),
        at(1),
        "",
    )
    .expect("request");
    let AgentMemoryReadAdmission::Admitted(read) = queries()
        .begin_request(owner, request, Some(conditions(3)), at(1))
        .expect("admission")
    else {
        panic!("original read");
    };
    MemoryQueryArchive::new(
        queries()
            .finish_request(*read, owner, read_view, completed_at)
            .expect("original completion"),
    )
    .encode()
    .expect("full canonical original record")
}
fn pinned_binding(queries: u16) -> AgentTaskBinding {
    AgentTaskBinding::new(
        declaration(queries).identity(),
        &kinetra_protocol::encode_agent_task_declaration(&declaration(queries)),
        at(0),
    )
    .expect("pinned complete task")
}

#[test]
fn captured_original_record_rejects_foreign_full_task_robot_current_store_and_trailing_bytes() {
    let projection = original();
    let snapshot = snapshot(&projection);
    let mut owner = TaskPlanCoordinator::<WorldMotionIntent>::new(declaration(128));
    let bytes = capture_record(&mut owner, view(&snapshot, &projection), at(2));
    assert!(matches!(
        AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(127), scope(1)),
        Err(AgentContextMemoryRecordError::Binding)
    ));
    assert!(matches!(
        AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(128), scope(2)),
        Err(AgentContextMemoryRecordError::Binding)
    ));
    let record = AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(128), scope(1))
        .expect("original");
    assert!(matches!(
        record.input(Some(&MemoryIndex::new(scope(2))), &projection),
        Err(AgentContextMemoryRecordError::Binding)
    ));
    let mut trailing = bytes;
    trailing.push(0);
    assert!(matches!(
        AgentContextMemoryRecord::from_archive(&trailing, &pinned_binding(128), scope(1)),
        Err(AgentContextMemoryRecordError::Archive(_))
    ));
    assert_eq!(owner.memory_queries_used(), 1);
}

#[test]
fn captured_query_rechecks_current_deletion_source_retention_and_conditions_without_recharging() {
    let projection = original();
    let original = original_record(&projection);
    let snapshot = snapshot(&projection);
    let current_snapshot = MemorySnapshot::new(
        scope(1),
        MemoryRevision::FIRST,
        std::slice::from_ref(&original),
        &[],
    )
    .expect("current");
    for (status, deleted, conditions, retention, reason) in [
        (
            MemorySourceStatus::Verified,
            true,
            Some(conditions(3)),
            Some(wall(10)),
            ContextMemoryExclusion::WithdrawnOrChanged,
        ),
        (
            MemorySourceStatus::Missing,
            false,
            Some(conditions(3)),
            Some(wall(10)),
            ContextMemoryExclusion::SourceMissing,
        ),
        (
            MemorySourceStatus::Corrupt,
            false,
            Some(conditions(3)),
            Some(wall(10)),
            ContextMemoryExclusion::SourceCorrupt,
        ),
        (
            MemorySourceStatus::Unchecked,
            false,
            Some(conditions(3)),
            Some(wall(10)),
            ContextMemoryExclusion::SourceUnchecked,
        ),
        (
            MemorySourceStatus::Verified,
            false,
            Some(conditions(4)),
            Some(wall(10)),
            ContextMemoryExclusion::ConditionsChanged,
        ),
        (
            MemorySourceStatus::Verified,
            false,
            Some(conditions(3)),
            Some(wall(10001)),
            ContextMemoryExclusion::Expired,
        ),
        (
            MemorySourceStatus::Verified,
            false,
            Some(conditions(3)),
            Some(wall(9)),
            ContextMemoryExclusion::ClockUncertain,
        ),
    ] {
        let mut owner = TaskPlanCoordinator::<WorldMotionIntent>::new(declaration(128));
        let bytes = capture_record(&mut owner, view(&snapshot, &projection), at(2));
        let captured =
            AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(128), scope(1))
                .expect("original");
        let mut current = MemoryIndex::from_snapshot(&current_snapshot);
        if deleted {
            current
                .remove(original.id(), original.revision(), at(2))
                .expect("current tombstone");
        }
        let sources = Probe {
            count: Cell::new(0),
            status,
        };
        let result = assemble_b_context_current(
            &mut owner,
            captured
                .input(Some(&current), &sources)
                .expect("current views"),
            conditions,
            retention,
        );
        let memory = result.archive().recorded_packet().memory();
        assert!(
            matches!(memory.entries(), [ContextMemoryEntry::Excluded { reason: actual, .. }] if *actual == reason)
        );
        assert_eq!(memory.queried_at(), Some(at(2)));
        assert_eq!(memory.reference(), Some(captured.reference()));
        assert_eq!(owner.memory_queries_used(), 1);
        assert_eq!(result.ordinal(), 2);
        if deleted || conditions != Some(super::conditions(3)) || retention != Some(wall(10)) {
            assert_eq!(
                sources.count.get(),
                0,
                "early exclusion must not inspect sources"
            );
        }
    }
}

#[test]
fn unavailable_original_query_and_missing_current_store_retain_original_time_reference_and_charge()
{
    let projection = original();
    let snapshot = snapshot(&projection);
    for unavailable in [
        None,
        Some(AgentMemoryUnavailable::Storage),
        Some(AgentMemoryUnavailable::Source),
        Some(AgentMemoryUnavailable::Capacity),
    ] {
        let mut owner = TaskPlanCoordinator::<WorldMotionIntent>::new(declaration(128));
        let read_view = unavailable.map_or_else(
            || view(&snapshot, &projection),
            AgentMemoryView::Unavailable,
        );
        let bytes = capture_record(&mut owner, read_view, at(2));
        let captured =
            AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(128), scope(1))
                .expect("original unavailable record is valid history");
        let reason = match unavailable {
            Some(AgentMemoryUnavailable::Source) => ContextMemoryUnavailable::Source,
            Some(AgentMemoryUnavailable::Capacity) => ContextMemoryUnavailable::Capacity,
            _ => ContextMemoryUnavailable::Storage,
        };
        let result = assemble_b_context(
            &mut owner,
            captured
                .input(None, &projection)
                .expect("unavailable input"),
        );
        let memory = result.archive().recorded_packet().memory();
        assert_eq!(memory.health(), ContextMemoryHealth::Unavailable(reason));
        assert!(memory.entries().is_empty());
        assert_eq!(memory.reference(), Some(captured.reference()));
        assert_eq!(memory.queried_at(), Some(at(2)));
        assert_eq!(owner.memory_queries_used(), 1);
        assert_eq!(result.ordinal(), 2);
    }
}

#[test]
fn late_original_query_preserves_explicit_refusal_and_cannot_become_empty_context_history() {
    let projection = original();
    let snapshot = snapshot(&projection);
    let mut owner = TaskPlanCoordinator::<WorldMotionIntent>::new(declaration(128));
    let bytes = capture_record(&mut owner, view(&snapshot, &projection), at(1_000_000_001));
    let original = MemoryQueryArchive::decode_with_digest(&bytes)
        .expect("original refusal")
        .0;
    let MemoryQueryOutcome::Rejected(expected) = original.outcome() else {
        panic!("late completion must refuse");
    };
    let Err(AgentContextMemoryRecordError::Rejected(actual)) =
        AgentContextMemoryRecord::from_archive(&bytes, &pinned_binding(128), scope(1))
    else {
        panic!("explicit refusal retained");
    };
    assert_eq!(&actual, expected);
    assert_eq!(owner.memory_queries_used(), 1);
}
