//! Actual file cold-reopen fixtures, with controlled sources; no live model or actuation.
use kinetra_core::*;
use kinetra_protocol::MemoryArchive;
use kinetra_runtime::{MemoryIndex, MemoryIndexError};
use std::{
    fs::{self, File},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("fixture epoch"), n)
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(2).expect("fixture civil epoch"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(1), RobotId::new(1).expect("robot")).expect("scope")
}
fn task(id: u128) -> TaskIdentity {
    TaskIdentity::new(
        TaskId::from_u128(id),
        SessionId::from_u128(id + 10),
        scope().principal(),
        at(0),
        at(100),
    )
    .expect("task")
}
fn record(id: u128, revision: u64, version: u64, text: &str) -> MemoryRecord {
    let source = MemorySourceReference::new(
        scope(),
        task(1),
        MemorySourceKind::Task,
        [1; 32],
        StateVersion::new(version),
        at(version + 10),
    )
    .expect("controlled source");
    MemoryRecord::new(
        MemoryId::new(id).expect("id"),
        MemoryRevision::new(revision).expect("revision"),
        scope(),
        MemoryKind::Knowledge,
        at(20),
        MemoryRetention::new(wall(0), wall(100)).expect("window"),
        MemoryEvidence::RecordedFact,
        None,
        text,
        &["cup"],
        &[source],
    )
    .expect("record")
}
struct Controlled;
impl MemorySource for Controlled {
    fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
        MemorySourceStatus::Verified
    }
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("civil clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-memory-cold-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("exclusive test directory");
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn publish_fixture(index: &MemoryIndex, path: &std::path::Path) {
    // This is a test-owned truncating writer, not the future guarded atomic publisher.
    let archive = MemoryArchive::new(index.snapshot().expect("bounded capture"));
    let mut file = File::create(path).expect("test-owned archive");
    archive.write_to(&mut file).expect("complete stream");
    file.sync_all().expect("sync fixture");
}

#[test]
fn corrected_and_deleted_memory_reopens_without_body_resurrection_or_revision_reset() {
    let dir = Directory::new();
    let path = dir.0.join("memory.json");
    let mut index = MemoryIndex::new(scope());
    index
        .insert(record(1, 1, 1, "cup original location"))
        .expect("insert");
    index
        .insert(record(2, 1, 1, "cup unique deleted text"))
        .expect("insert");
    publish_fixture(&index, &path);
    index
        .correct(
            MemoryRevision::FIRST,
            record(1, 2, 2, "cup corrected location"),
        )
        .expect("new evidence");
    index
        .remove(MemoryId::new(2).expect("id"), MemoryRevision::FIRST, at(30))
        .expect("tombstone");
    let generation = index.snapshot().expect("snapshot").generation();
    publish_fixture(&index, &path);
    drop(index);
    let saved = fs::read(&path).expect("saved bytes");
    let text = std::str::from_utf8(&saved).expect("JSON bytes");
    assert!(!text.contains("unique deleted text"));
    assert!(!text.contains("original location"));
    let archive = MemoryArchive::read_from(&mut File::open(&path).expect("independent reopen"))
        .expect("validated archive");
    assert_eq!(archive.snapshot().generation(), generation);
    assert_eq!(archive.snapshot().tombstones().len(), 1);
    let mut reopened = MemoryIndex::from_snapshot(archive.snapshot());
    assert_eq!(
        reopened.insert(record(2, 1, 1, "cup resurrected")),
        Err(MemoryIndexError::Duplicate)
    );
    assert_eq!(
        reopened.correct(MemoryRevision::FIRST, record(1, 2, 3, "cup stale update")),
        Err(MemoryIndexError::RevisionConflict)
    );
    let q = MemoryQuery::new(scope(), task(2), "cup", None, Some(wall(50)))
        .expect("independent task query");
    let result = reopened.query(&q, &Controlled).expect("historical query");
    assert_eq!(result.hits().len(), 1);
    assert_eq!(result.hits()[0].body(), "cup corrected location");
    assert_eq!(result.hits()[0].revision().get(), 2);
    assert_eq!(result.hits()[0].sources()[0].task(), task(1));
    assert_eq!(result.hits()[0].sources()[0].recorded_at(), at(12));
    let expired =
        MemoryQuery::new(scope(), task(2), "cup", None, Some(wall(100))).expect("expired query");
    assert_eq!(
        reopened
            .query(&expired, &Controlled)
            .expect("explicit expiry")
            .exclusions()
            .expired,
        1
    );
    assert_eq!(fs::read(&path).expect("source unchanged"), saved);
}

#[test]
fn tombstones_consume_fixed_capacity_and_snapshot_reopen_does_not_refund_it() {
    let mut index = MemoryIndex::new(scope());
    for id in 1..=MAX_MEMORY_RECORDS as u128 {
        index
            .insert(record(id, 1, 1, "cup"))
            .expect("finite repository");
    }
    for id in 1..=MAX_MEMORY_RECORDS as u128 {
        index
            .remove(
                MemoryId::new(id).expect("id"),
                MemoryRevision::FIRST,
                at(30),
            )
            .expect("bounded tombstone");
    }
    let bytes = MemoryArchive::new(index.snapshot().expect("snapshot"))
        .encode()
        .expect("bounded archive");
    let archive = MemoryArchive::decode(&bytes).expect("reopen");
    let mut reopened = MemoryIndex::from_snapshot(archive.snapshot());
    assert!(reopened.is_empty());
    assert_eq!(archive.snapshot().tombstones().len(), 256);
    assert_eq!(
        reopened.insert(record(257, 1, 1, "cup")),
        Err(MemoryIndexError::Capacity)
    );
    assert_eq!(
        reopened.insert(record(1, 1, 1, "cup")),
        Err(MemoryIndexError::Duplicate)
    );
}
