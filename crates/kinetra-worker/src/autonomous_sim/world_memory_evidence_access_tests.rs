//! Guard fixtures use actual registered Sim sources; receipt envelopes are controlled.
use super::super::super::tests::Fixture;
use super::*;
use kinetra_core::{MemoryRecord, MemoryRetention, MemoryRevision, MemorySnapshot, Timestamp};
use kinetra_platform::process::MemoryArchiveStore;
use std::time::Duration;
fn envelope(fixture: &Fixture, records: &[MemoryRecord]) -> String {
    let task = fixture.reference.task();
    let bytes = MemoryArchive::new(
        MemorySnapshot::new(
            fixture.scope,
            MemoryRevision::new(2).expect("generation"),
            records,
            &[],
        )
        .expect("snapshot"),
    )
    .encode()
    .expect("archive");
    let hex = bytes.iter().fold(String::new(), |mut hex, b| {
        use std::fmt::Write;
        write!(&mut hex, "{b:02x}").expect("string write");
        hex
    });
    let payload=json!({"profile":"learning-memory-v1","health":"Available","historical_only":true,
        "execution_authority":false,"caller_delivery_verified":false,"new_execution":false,
        "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),
        "principal_id":format!("{:032x}",fixture.scope.principal().as_u128()),"robot_id":format!("{:032x}",fixture.scope.robot().get()),
        "body_version":1,"skill_revision":1,"query":"World","memory_archive_hex":hex,
        "clock_kind":"simulation","clock_id":format!("{:032x}",task.declared_at().domain().id().get()),
        "declared_at_nanos":task.declared_at().as_nanos(),"task_deadline_nanos":task.deadline().as_nanos()}).to_string();
    json!({"version":1,"sha256":super::super::super::digest(payload.as_bytes()).expect("digest"),"payload":payload}).to_string()
}
fn publish(fixture: &Fixture, records: &[MemoryRecord]) {
    let mut store = MemoryArchiveStore::open(&fixture.directory, fixture.scope).expect("writer");
    let current = store.load().expect("load");
    let snapshot = MemorySnapshot::new(
        fixture.scope,
        current.generation().next().expect("next"),
        records,
        &[],
    )
    .expect("snapshot");
    store
        .publish(current.generation(), &snapshot)
        .expect("publish");
}
#[test]
fn current_memory_access_rejects_receipt_digest_binding_deadline_and_unknown_fields() {
    let fixture = Fixture::new();
    publish(&fixture, std::slice::from_ref(&fixture.record));
    let original = envelope(&fixture, std::slice::from_ref(&fixture.record));
    let mut reader = MemoryEvidenceAccess::new(fixture.directory.clone(), fixture.scope).reader();
    let task = fixture.reference.task();
    let until = || Instant::now() + Duration::from_secs(2);
    let proof = reader
        .verify(&original, task, until())
        .expect("actual source replay");
    assert_eq!(proof["historical_record_count"], 1);
    assert!(reader.verify(&original, task, Instant::now()).is_err());
    let mut bad: Value = serde_json::from_str(&original).expect("envelope");
    bad["sha256"] = json!(vec![0; 32]);
    assert!(reader.verify(&bad.to_string(), task, until()).is_err());
    let mut bad: Value = serde_json::from_str(&original).expect("envelope");
    bad["extra"] = json!(true);
    assert!(reader.verify(&bad.to_string(), task, until()).is_err());
    let other = TaskIdentity::new(
        kinetra_core::TaskId::from_u128(task.id().as_u128() + 1),
        task.session(),
        task.principal(),
        task.declared_at(),
        task.deadline(),
    )
    .expect("different task");
    assert!(reader.verify(&original, other, until()).is_err());
    let other_scope = MemoryScope::new(
        fixture.scope.principal(),
        kinetra_core::RobotId::new(78).expect("robot"),
    )
    .expect("scope");
    let mut foreign = MemoryEvidenceAccess::new(fixture.directory.clone(), other_scope).reader();
    assert!(foreign.verify(&original, task, until()).is_err());
}
#[test]
fn current_memory_access_refuses_identical_expired_records_without_renewing_retention() {
    let fixture = Fixture::new();
    let now = retention_now().expect("civil now").anchor();
    let retention = MemoryRetention::new(
        Timestamp::from_nanos(now.domain(), now.as_nanos() - 2_000_000_000),
        Timestamp::from_nanos(now.domain(), now.as_nanos() - 1_000_000_000),
    )
    .expect("already expired");
    let r = &fixture.record;
    let record = MemoryRecord::new(
        r.id(),
        r.revision(),
        r.scope(),
        r.kind(),
        r.created_at(),
        retention,
        r.evidence(),
        r.conditions(),
        r.body(),
        &r.tags().iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        r.sources(),
    )
    .expect("controlled expired fixture");
    publish(&fixture, std::slice::from_ref(&record));
    let original = envelope(&fixture, &[record]);
    let mut reader = MemoryEvidenceAccess::new(fixture.directory.clone(), fixture.scope).reader();
    assert!(
        reader
            .verify(
                &original,
                fixture.reference.task(),
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
    );
}
#[test]
fn empty_original_memory_can_be_read_only_with_a_current_bound_repository() {
    let fixture = Fixture::new();
    publish(&fixture, std::slice::from_ref(&fixture.record));
    let original = envelope(&fixture, &[]);
    let mut reader = MemoryEvidenceAccess::new(fixture.directory.clone(), fixture.scope).reader();
    let proof = reader
        .verify(
            &original,
            fixture.reference.task(),
            Instant::now() + Duration::from_secs(2),
        )
        .expect("current empty selection");
    assert_eq!(proof["historical_record_count"], 0);
    assert_eq!(proof["current_selected_hit_count"], 0);
    std::fs::remove_file(fixture.directory.join("memory.archive"))
        .expect("current repository lost");
    assert!(
        reader
            .verify(
                &original,
                fixture.reference.task(),
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
    );
}
