//! Real trusted publication process and independent Worker queries; all statements are fixtures.
use super::*;
use kinetra_core::{
    ClockDomain, ClockId, ClockKind, KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic,
    MemoryEvidence, MemoryId, MemoryKind, MemoryRetention, MemoryRevision, MemoryScope,
    MemorySnapshot, RobotId, Timestamp,
};
use kinetra_protocol::{KnowledgeSourceArchive, TaskOriginArchive};
use std::{
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
struct KnowledgeFixture {
    repository: SharedMemory,
    first: Recorded,
    second: Recorded,
    source1: PathBuf,
    source2: PathBuf,
    archive1: KnowledgeSourceArchive,
}
fn origin(recording: &Recorded) -> TaskOriginArchive {
    TaskOriginArchive::read_from(
        &mut std::fs::File::open(recording.directory.join("origin.pb"))
            .expect("independent original Task root"),
    )
    .expect("canonical root")
}
fn write(path: &Path, archive: &KnowledgeSourceArchive) {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .expect("private exclusive source");
    archive
        .write_to(&mut file)
        .expect("complete original assertions");
    file.sync_all().expect("source durability");
}
impl KnowledgeFixture {
    fn new() -> Self {
        let repository = SharedMemory::new();
        let mut first = Recorded::new();
        let mut second = Recorded::new();
        let a = origin(&first);
        let b = origin(&second);
        assert_ne!(
            a.declaration().identity().id(),
            b.declaration().identity().id()
        );
        assert_eq!(
            a.declaration().identity().principal(),
            b.declaration().identity().principal()
        );
        let scope = MemoryScope::new(
            a.declaration().identity().principal(),
            RobotId::new(77).expect("operator robot"),
        )
        .expect("scope");
        let civil = ClockDomain::new(ClockKind::Realtime, ClockId::new(1).expect("civil epoch"));
        let now = u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
        )
        .expect("civil nanos");
        let retention = MemoryRetention::new(
            Timestamp::from_nanos(civil, now),
            Timestamp::from_nanos(civil, now + 3_600_000_000_000),
        )
        .expect("finite retention");
        let statement=KnowledgeStatement::new(scope,a.declaration().identity(),a.declaration().identity().declared_at(),KnowledgeTopic::Scene,KnowledgeAttribution::ModelSummary,None,"Fixture model summary: a landmark is usually near a table; this is not an observation.").expect("explicit fixture attribution");
        let archive1 = KnowledgeSourceArchive::new(
            MemoryId::new(0x4b4e).expect("stable fixture id"),
            retention,
            a.declaration().clone(),
            statement,
        )
        .expect("complete first source");
        let statement=KnowledgeStatement::new(scope,b.declaration().identity(),b.declaration().identity().declared_at(),KnowledgeTopic::Scene,KnowledgeAttribution::OperatorStatement,None,"Fixture operator correction: earlier scene summary is uncertain; obtain fresh observations.").expect("explicit fixture operator entry");
        let archive2 = archive1
            .append(b.declaration().clone(), statement)
            .expect("complete causal correction prefix");
        let source1 = first
            .directory
            .canonicalize()
            .expect("private first directory")
            .join("knowledge.pb");
        let source2 = second
            .directory
            .canonicalize()
            .expect("private second directory")
            .join("knowledge.pb");
        write(&source1, &archive1);
        write(&source2, &archive2);
        let initial = MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[])
            .expect("explicit fixture warehouse initialization");
        drop(
            kinetra_platform::process::MemoryArchiveStore::create(&repository.0, &initial)
                .expect("sole fixture initializer"),
        );
        for recording in [&mut first, &mut second] {
            recording.session.send("stop");
            recording.session.read();
            recording.session.close();
        }
        Self {
            repository,
            first,
            second,
            source1,
            source2,
            archive1,
        }
    }
    fn publish(
        &self,
        expected: u64,
        current: &Path,
        origin_task: &Recorded,
        robot: u128,
    ) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--memory-publish-knowledge")
            .arg(&self.repository.0)
            .arg(format!("{robot:032x}"))
            .arg(expected.to_string())
            .arg(current)
            .arg(&self.source1)
            .arg(
                origin_task
                    .directory
                    .canonicalize()
                    .expect("independent root directory")
                    .join("origin.pb"),
            )
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("actual separate operator process")
    }
    fn insert(&self) {
        let output = self.publish(0, &self.source1, &self.first, 77);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8(output.stdout)
                .expect("receipt")
                .contains("physical_truth=false")
        );
    }
    fn record(&self) -> kinetra_core::MemoryRecord {
        self.repository
            .snapshot()
            .records()
            .iter()
            .find(|r| r.kind() == MemoryKind::Knowledge)
            .expect("only attributed knowledge")
            .clone()
    }
}
fn close(reader: &mut Recorded) {
    reader.session.send("stop");
    reader.session.read();
    reader.session.close();
}
#[test]
fn actual_knowledge_publication_cross_task_query_correction_revocation_and_deletion_preserve_history()
 {
    let fixture = KnowledgeFixture::new();
    fixture.insert();
    let snapshot1 = fixture.repository.snapshot();
    let old = fixture.record();
    assert_eq!(old.evidence(), MemoryEvidence::UnverifiedSummary);
    let mut reader = memory_reader(&fixture.repository);
    let initial = delivered_memory_query(&mut reader, "knowledge-v1");
    assert_eq!(
        response(&initial)
            .hits()
            .expect("independent third task")
            .records(),
        std::slice::from_ref(&old)
    );
    assert_ne!(
        response(&initial).request().declaration().identity(),
        old.sources()[0].task()
    );
    let original_query = initial.encode().expect("original immutable delivery");
    let first_context = context_memory::context(&mut reader);
    assert_idle_context(&first_context);
    let output = fixture.publish(1, &fixture.source2, &fixture.second, 77);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let snapshot2 = fixture.repository.snapshot();
    let current = fixture.record();
    assert_eq!(current.revision().get(), 2);
    assert_eq!(current.created_at(), old.created_at());
    assert_eq!(current.retention(), old.retention());
    assert_eq!(current.evidence(), MemoryEvidence::RecordedFact);
    assert!(
        current
            .body()
            .contains("not an independently observed scene")
    );
    let revoked = context_memory::context(&mut reader);
    assert!(
        matches!(context_memory::packet(&revoked).memory().entries(),[kinetra_core::ContextMemoryEntry::Excluded {revision,..}] if *revision==old.revision())
    );
    let updated = delivered_memory_query(&mut reader, "knowledge-v1");
    assert_eq!(
        response(&updated)
            .hits()
            .expect("current exact source prefix")
            .records(),
        std::slice::from_ref(&current)
    );
    let recovery = check_source_restore_and_stale(&fixture, &current, &mut reader);
    remove_knowledge(&fixture, &current);
    let removed = delivered_memory_query(&mut reader, "knowledge-v1");
    assert!(
        response(&removed)
            .hits()
            .expect("no resurrection")
            .records()
            .is_empty()
    );
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.first, 77)
            .status
            .success()
    );
    assert_eq!(
        initial.encode().expect("past delivery unchanged"),
        original_query
    );
    assert!(
        fixture
            .repository
            .snapshot()
            .tombstones()
            .iter()
            .any(|t| t.id() == current.id())
    );
    close(&mut reader);
    retain_evidence(
        &fixture,
        &reader,
        &snapshot1,
        &snapshot2,
        &[
            ("initial", &initial),
            ("updated", &updated),
            ("removed", &removed),
            ("missing", &recovery.0),
            ("unsafe", &recovery.1),
            ("restored", &recovery.2),
        ],
        &[("initial", &first_context), ("revoked", &revoked)],
    );
    println!(
        "knowledge_worker actual_operator_process=true independent_task_reader=true model_summary_unverified=true explicit_correction=true same_creation_retention=true old_context_revoked=true source_loss_missing=true exact_restore=true deletion_tombstone=true no_resurrection=true motions=0 provider=none"
    );
}
#[test]
fn actual_knowledge_operator_rejects_wrong_root_scope_active_writer_and_missing_old_anchor() {
    let fixture = KnowledgeFixture::new();
    let original =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("initial warehouse");
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.second, 77)
            .status
            .success()
    );
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.first, 78)
            .status
            .success()
    );
    let scope = fixture.repository.snapshot().scope();
    let writer = kinetra_platform::process::MemoryArchiveStore::open(&fixture.repository.0, scope)
        .expect("actual existing writer");
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.first, 77)
            .status
            .success()
    );
    drop(writer);
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("never overwritten"),
        original
    );
    fixture.insert();
    let record = fixture.record();
    let source = warehouse_path(&fixture.repository, &record.sources()[0], "task");
    std::fs::remove_file(&source).expect("anchor loss");
    let before = std::fs::read(fixture.repository.0.join("memory.archive")).expect("old record");
    assert!(
        !fixture
            .publish(1, &fixture.source2, &fixture.second, 77)
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("old evidence retained"),
        before
    );
    assert_eq!(fixture.archive1.revision(), MemoryRevision::FIRST);
    println!(
        "knowledge_worker_fault wrong_task_root=refused foreign_robot=refused active_writer=refused stale_revision=refused missing_anchor=refused old_snapshot_unchanged=true no_model_write_tool=true provider=none"
    );
}

fn check_source_restore_and_stale(
    fixture: &KnowledgeFixture,
    current: &kinetra_core::MemoryRecord,
    reader: &mut Recorded,
) -> (
    kinetra_protocol::MemoryQueryArchive,
    kinetra_protocol::MemoryQueryArchive,
    kinetra_protocol::MemoryQueryArchive,
) {
    let source = warehouse_path(&fixture.repository, &current.sources()[0], "task");
    let original = std::fs::read(&source).expect("original independent anchor");
    std::fs::remove_file(&source).expect("actual source loss");
    let missing = delivered_memory_query(reader, "knowledge-v1");
    assert_eq!(response(&missing).exclusions().source_missing, 1);
    std::fs::write(&source, &original).expect("restore exact original bytes");
    let unsafe_restore = delivered_memory_query(reader, "knowledge-v1");
    assert_eq!(response(&unsafe_restore).exclusions().source_corrupt, 1);
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o600))
        .expect("restore original private source mode");
    let restored = delivered_memory_query(reader, "knowledge-v1");
    assert_eq!(
        response(&restored)
            .hits()
            .expect("no new truth or timestamp")
            .records(),
        std::slice::from_ref(current)
    );
    let before =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("published snapshot");
    assert!(
        !fixture
            .publish(1, &fixture.source2, &fixture.second, 77)
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("unchanged"),
        before
    );
    (missing, unsafe_restore, restored)
}

fn remove_knowledge(fixture: &KnowledgeFixture, current: &kinetra_core::MemoryRecord) {
    let removal = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--memory-remove")
        .arg(&fixture.repository.0)
        .arg(format!("{:032x}", 77))
        .arg(format!("{:032x}", current.id().get()))
        .arg("2")
        .arg(
            fixture
                .second
                .directory
                .canonicalize()
                .expect("root directory")
                .join("origin.pb"),
        )
        .output()
        .expect("separate explicit removal");
    assert!(
        removal.status.success(),
        "{}",
        String::from_utf8_lossy(&removal.stderr)
    );
}

fn retain_evidence(
    fixture: &KnowledgeFixture,
    reader: &Recorded,
    first: &MemorySnapshot,
    current: &MemorySnapshot,
    queries: &[(&str, &kinetra_protocol::MemoryQueryArchive)],
    contexts: &[(&str, &kinetra_protocol::ContextQueryArchive)],
) {
    use std::os::unix::fs::DirBuilderExt;
    let Some(destination) = std::env::var_os("KINETRA_KNOWLEDGE_EVIDENCE") else {
        return;
    };
    let destination = PathBuf::from(destination);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&destination)
        .expect("exclusive evidence directory");
    for (source, name) in [
        (&fixture.repository.0, "repository"),
        (&fixture.first.directory, "first"),
        (&fixture.second.directory, "second"),
        (&reader.directory, "reader"),
    ] {
        let target = destination.join(name);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&target)
            .expect("private retained originals");
        for (count, entry) in std::fs::read_dir(source)
            .expect("owned bounded files")
            .enumerate()
        {
            assert!(count < 256);
            let entry = entry.expect("entry");
            assert!(entry.file_type().expect("type").is_file());
            std::fs::copy(entry.path(), target.join(entry.file_name()))
                .expect("exact original file bytes");
        }
    }
    for (name, snapshot) in [("initial", first), ("updated", current)] {
        let path = destination.join(format!("{name}.memory"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .expect("private snapshot");
        kinetra_protocol::MemoryArchive::new(snapshot.clone())
            .write_to(&mut file)
            .expect("original complete snapshot");
    }
    for (name, archive) in queries {
        let path = destination.join(format!("{name}.query"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .expect("original query");
        archive.write_to(&mut file).expect("complete query");
    }
    for (name, archive) in contexts {
        let path = destination.join(format!("{name}.context"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .expect("original Context");
        archive.write_to(&mut file).expect("complete Context");
    }
}

fn assert_idle_context(context: &kinetra_protocol::ContextQueryArchive) {
    assert_eq!(
        context_memory::packet(context).progress().usage().motions,
        0
    );
}

#[path = "brain_memory_expiration.rs"]
mod expiration;
