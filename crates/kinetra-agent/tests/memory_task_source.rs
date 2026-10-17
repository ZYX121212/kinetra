//! Independent original Task byte binding and declaration-only historical facts.
use kinetra_agent::AgentMemoryTaskReader;
use kinetra_core::*;
use kinetra_protocol::{TASK_ORIGIN_ARCHIVE_VERSION, TaskOriginArchive};
use kinetra_runtime::MemoryIndex;
use std::time::Duration;
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn origin() -> TaskOriginArchive {
    let declaration = TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            time(10),
            time(1000),
        )
        .expect("task"),
        VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
            WorldEntityId::from_u128(6),
        )
        .expect("goal"),
        TaskLimits::SIMULATION
            .with_learning(2, 3, 4)
            .expect("learning budgets"),
    )
    .expect("declaration");
    let frame = FrameId::from_u128(7);
    let home = MotionObservation::new(
        DeviceId::from_u128(8),
        time(8),
        PlanarPose::new(frame, 0.0, 0.0, 0.0).expect("pose"),
        PlanarVelocity::new(frame, 0.0, 0.0, 0.0).expect("velocity"),
    );
    TaskOriginArchive::new(
        RuntimeId::new(9).expect("runtime"),
        RuntimeGenerationId::new(10).expect("generation"),
        declaration,
        StateSnapshot::new(
            home,
            StateVersion::new(1),
            StateSourceId::from_u128(11),
            time(8),
            time(12),
        )
        .expect("snapshot"),
    )
    .expect("original")
}
fn source(
    origin: &TaskOriginArchive,
    digest: [u8; 32],
    version: u64,
    recorded: Timestamp,
) -> MemorySourceReference {
    MemorySourceReference::new(
        MemoryScope::new(
            origin.declaration().identity().principal(),
            RobotId::new(77).expect("robot"),
        )
        .expect("scope"),
        origin.declaration().identity(),
        MemorySourceKind::Task,
        digest,
        StateVersion::new(version),
        recorded,
    )
    .expect("source")
}
fn retention() -> MemoryRetention {
    let now = Timestamp::from_nanos(ClockDomain::realtime(1).expect("clock"), 1);
    MemoryRetention::new(
        now,
        now.checked_add(Duration::from_secs(86400)).expect("end"),
    )
    .expect("retention")
}
#[test]
fn task_source_preserves_all_declared_goals_limits_and_isolation_without_current_authority() {
    let origin = origin();
    let bytes = origin.encode().expect("canonical source");
    let (cold, digest) = TaskOriginArchive::decode_with_digest(&bytes).expect("whole source");
    assert_eq!(cold, origin);
    let source = source(
        &origin,
        digest,
        TASK_ORIGIN_ARCHIVE_VERSION.into(),
        time(10),
    );
    let facts = AgentMemoryTaskReader::new(source)
        .decode(&bytes)
        .expect("trusted source");
    let record = facts
        .record(MemoryId::new(1).expect("id"), retention())
        .expect("declaration facts");
    assert_eq!(
        record.kind(),
        MemoryKind::Task(origin.declaration().identity())
    );
    assert_eq!(record.evidence(), MemoryEvidence::RecordedFact);
    assert_eq!(record.created_at(), time(10));
    assert_eq!(record.sources(), &[source]);
    for text in [
        "00000000000000000000000000000004",
        "00000000000000000000000000000005",
        "home=00000000000000000000000000000006",
        "deadline_ns=1000",
        "motion_attempts=6",
        "recoveries=2",
        "model_calls=24",
        "queries=48",
        "searches=2",
        "candidates=3",
        "trials=4",
        "no plan, progress, physical outcome, current state or execution authority asserted",
    ] {
        assert!(record.body().contains(text), "missing original {text}");
    }
    assert_eq!(
        facts.inspect(&source, &record),
        MemorySourceStatus::Verified
    );
    assert!(facts.world_selection(&source, &record).is_none());
    assert!(origin.home().require_fresh_at(time(12)).is_err());
    assert!(source.task().require_live_at(time(1000)).is_err());
    let mut index = MemoryIndex::new(source.scope());
    index.insert(record).expect("insert");
    let query = MemoryQuery::new(
        source.scope(),
        source.task(),
        "task-declaration-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("query");
    assert_eq!(
        index.query(&query, &facts).expect("same task").hits().len(),
        1
    );
    let other = TaskIdentity::new(
        TaskId::from_u128(20),
        SessionId::from_u128(21),
        source.task().principal(),
        time(10),
        time(1000),
    )
    .expect("foreign task");
    let query = MemoryQuery::new(
        source.scope(),
        other,
        "task-declaration-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("query");
    let result = index.query(&query, &facts).expect("isolated");
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().task_scope, 1);
    println!(
        "task_memory_source original_complete_bytes=true all_goals_limits=true task_isolation=true declaration_only=true no_authority=true provider=none"
    );
}
#[test]
fn task_source_refuses_changed_canonical_bytes_source_version_time_and_forged_record() {
    let origin = origin();
    let bytes = origin.encode().expect("source");
    let (_, digest) = TaskOriginArchive::decode_with_digest(&bytes).expect("digest");
    let reference = source(&origin, digest, 1, time(10));
    let reader = AgentMemoryTaskReader::new(reference);
    let facts = reader.decode(&bytes).expect("original");
    let changed = TaskOriginArchive::new(
        RuntimeId::new(99).expect("runtime"),
        origin.generation(),
        origin.declaration().clone(),
        origin.home().clone(),
    )
    .expect("different canonical source")
    .encode()
    .expect("resealed");
    assert!(TaskOriginArchive::decode(&changed).is_ok());
    assert!(reader.decode(&changed).is_err());
    assert!(
        AgentMemoryTaskReader::new(source(&origin, digest, 2, time(10)))
            .decode(&bytes)
            .is_err()
    );
    assert!(
        AgentMemoryTaskReader::new(source(&origin, digest, 1, time(11)))
            .decode(&bytes)
            .is_err()
    );
    for length in 0..bytes.len() {
        assert!(reader.decode(&bytes[..length]).is_err());
    }
    let mut corrupt = bytes.clone();
    corrupt[20] ^= 1;
    assert!(reader.decode(&corrupt).is_err());
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(reader.decode(&trailing).is_err());
    assert!(
        reader
            .decode(&vec![
                0;
                kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES + 1
            ])
            .is_err()
    );
    for (body, evidence, kind, created) in [
        (
            "Task completed",
            MemoryEvidence::RecordedFact,
            MemoryKind::Task(reference.task()),
            time(10),
        ),
        (
            facts.body(),
            MemoryEvidence::UnverifiedSummary,
            MemoryKind::Task(reference.task()),
            time(10),
        ),
        (
            facts.body(),
            MemoryEvidence::RecordedFact,
            MemoryKind::Knowledge,
            time(10),
        ),
        (
            facts.body(),
            MemoryEvidence::RecordedFact,
            MemoryKind::Task(reference.task()),
            time(11),
        ),
    ] {
        let forged = MemoryRecord::new(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            reference.scope(),
            kind,
            created,
            retention(),
            evidence,
            None,
            body,
            &["task-declaration-v1"],
            &[reference],
        )
        .expect("bounded data");
        assert_eq!(
            facts.inspect(&reference, &forged),
            MemorySourceStatus::Corrupt
        );
    }
    println!(
        "task_memory_source_fault changed_canonical=refused full_digest=true malformed=refused retimed=refused forged_fact=refused provider=none"
    );
}
