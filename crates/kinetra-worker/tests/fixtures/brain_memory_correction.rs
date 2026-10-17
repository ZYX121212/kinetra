//! Actual explicit cold management process; source success/failure and query revisions stay separate.
use super::*;
use kinetra_core::{ContextMemoryEntry, ContextMemoryExclusion, MemoryEvidence, MemoryRevision};
struct Fixture {
    repository: SharedMemory,
    source: Recorded,
    old: kinetra_core::MemoryRecord,
    new: kinetra_core::MemoryRecord,
}
impl Fixture {
    fn new() -> Self {
        let repository = SharedMemory::new();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-memory-correct-source-{}-{:?}-{nonce}",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut session = Session::with_memory_repository(
            Some(&directory),
            true,
            true,
            true,
            Some(&repository.0),
        );
        session.send("record");
        assert!(session.read().contains("recording_ready"));
        let version = session.state();
        session.send(&format!("invoke {:032x} {version}", 4));
        let failure: serde_json::Value =
            serde_json::from_str(&session.read()).expect("actual failure");
        assert_eq!(failure["verified"], false);
        assert_eq!(failure["simulation_scene_change"], true);
        assert_eq!(failure["feedback"]["stationary"], true);
        let version = session.state();
        session.send(&format!("invoke {:032x} {version}", 4));
        let success: serde_json::Value =
            serde_json::from_str(&session.read()).expect("actual new result");
        assert_eq!(success["verified"], true);
        assert_eq!(success["feedback"]["stationary"], true);
        assert_eq!(success["feedback"]["task_completed"], false);
        session.send("stop");
        assert!(session.read().contains("\"stopped\":true"));
        session.close();
        let snapshot = repository.snapshot();
        assert_eq!(snapshot.records().len(), 2);
        let old = snapshot
            .records()
            .iter()
            .find(|r| r.evidence() == MemoryEvidence::VerifiedFailure)
            .expect("original failed experience")
            .clone();
        let new = snapshot
            .records()
            .iter()
            .find(|r| r.evidence() == MemoryEvidence::VerifiedSuccess)
            .expect("independently successful new experience")
            .clone();
        Self {
            repository,
            source: Recorded { directory, session },
            old,
            new,
        }
    }
    fn invoke(&self, expected: u64, robot: u128, world: &std::path::Path) -> std::process::Output {
        let origin_path = self
            .source
            .directory
            .canonicalize()
            .expect("canonical source")
            .join("origin.pb");
        Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--memory-correct-world")
            .arg(&self.repository.0)
            .arg(format!("{robot:032x}"))
            .arg(format!("{:032x}", self.old.id().get()))
            .arg(expected.to_string())
            .arg(origin_path)
            .arg(world)
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("actual independent correction process")
    }
    fn world(&self) -> std::path::PathBuf {
        self.source
            .directory
            .canonicalize()
            .expect("canonical source")
            .join("step-1.pb")
    }
    fn removal(
        &self,
        expected: &str,
        robot: &str,
        origin: &std::path::Path,
    ) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--memory-remove")
            .arg(&self.repository.0)
            .arg(robot)
            .arg(format!("{:032x}", self.old.id().get()))
            .arg(expected)
            .arg(origin)
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("actual independent removal process")
    }
    fn origin(&self) -> std::path::PathBuf {
        self.source
            .directory
            .canonicalize()
            .expect("canonical original source")
            .join("origin.pb")
    }
}
fn single_query(
    recording: &mut Recorded,
    record: &kinetra_core::MemoryRecord,
) -> kinetra_protocol::MemoryQueryArchive {
    let kinetra_core::MemorySourceKind::Episode { execution, .. } = record.sources()[0].kind()
    else {
        panic!("original episode");
    };
    delivered_memory_query(recording, &format!("{:032x}", execution.as_u128()))
}
#[test]
fn actual_world_correction_commits_new_revision_and_reader_excludes_original_delivered_revision() {
    let fixture = Fixture::new();
    let mut reader = memory_reader(&fixture.repository);
    let query = single_query(&mut reader, &fixture.old);
    assert_eq!(
        response(&query)
            .hits()
            .expect("original delivered query")
            .records(),
        std::slice::from_ref(&fixture.old)
    );
    let original_query_bytes = query.encode().expect("original query bytes");
    let old_world = std::fs::read(warehouse_path(
        &fixture.repository,
        &fixture.old.sources()[0],
        "world",
    ))
    .expect("original old physical bytes");
    let before = fixture.repository.snapshot();
    let output = fixture.invoke(1, 77, &fixture.world());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let current = verify_commit(&fixture, &before, &output.stdout);
    let corrected = current
        .records()
        .iter()
        .find(|r| r.id() == fixture.old.id())
        .expect("corrected original identity");
    let archived = context_memory::context(&mut reader);
    assert!(matches!(
        context_memory::packet(&archived).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::WithdrawnOrChanged,
            ..
        }]
    ));
    assert_eq!(
        query.encode().expect("unchanged old query"),
        original_query_bytes
    );
    let fresh = delivered_memory_query(&mut reader, "World");
    assert!(
        response(&fresh)
            .hits()
            .expect("new source verified read")
            .records()
            .contains(corrected)
    );
    assert_eq!(
        std::fs::read(warehouse_path(
            &fixture.repository,
            &fixture.old.sources()[0],
            "world"
        ))
        .expect("old physical fact retained"),
        old_world
    );
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    assert_rejections(&fixture, &current);
    println!(
        "memory_world_correction actual_simulation_workers=2 actual_management_process=true original_failure_retained=true new_success_source_replayed=true revision_advanced=true original_query_excluded=true fresh_query_verified=true stale_writer_refused=true reused_source_refused=true foreign_scope_refused=true provider=none"
    );
}
fn verify_commit(
    fixture: &Fixture,
    before: &kinetra_core::MemorySnapshot,
    stdout: &[u8],
) -> kinetra_core::MemorySnapshot {
    let receipt: serde_json::Value = serde_json::from_slice(stdout).expect("causal commit receipt");
    assert_eq!(receipt["committed"], true);
    assert_eq!(receipt["revision"], 2);
    assert_eq!(receipt["execution_authority"], false);
    assert_eq!(receipt["new_execution"], false);
    assert!(
        receipt["causal_id"]
            .as_str()
            .is_some_and(|id| id.len() == 32)
    );
    assert!(
        receipt["published_at"]["nanos"]
            .as_u64()
            .is_some_and(|n| n > 0)
    );
    let current = fixture.repository.snapshot();
    let corrected = current
        .records()
        .iter()
        .find(|r| r.id() == fixture.old.id())
        .expect("corrected original identity");
    assert_eq!(
        corrected.revision(),
        MemoryRevision::new(2).expect("next revision")
    );
    assert_eq!(corrected.created_at(), fixture.old.created_at());
    assert_eq!(corrected.retention(), fixture.old.retention());
    assert_eq!(corrected.sources(), fixture.new.sources());
    assert_eq!(corrected.body(), fixture.new.body());
    assert_eq!(corrected.evidence(), MemoryEvidence::VerifiedSuccess);
    assert_eq!(
        current.generation(),
        before.generation().next().expect("next warehouse")
    );
    current
}
fn assert_rejections(fixture: &Fixture, expected: &kinetra_core::MemorySnapshot) {
    let before =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("committed warehouse");
    for (revision, robot) in [(1, 77), (2, 77), (2, 88)] {
        let output = fixture.invoke(revision, robot, &fixture.world());
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(fixture.repository.snapshot(), *expected);
        assert_eq!(
            std::fs::read(fixture.repository.0.join("memory.archive")).expect("unchanged archive"),
            before
        );
    }
}
#[test]
fn actual_world_correction_rejects_missing_old_and_corrupt_new_sources_without_committing() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let before =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("original warehouse");
    let path = warehouse_path(&fixture.repository, &fixture.old.sources()[0], "world");
    let bytes = std::fs::read(&path).expect("original source");
    std::fs::remove_file(&path).expect("actual current source removal");
    assert!(!fixture.invoke(1, 77, &fixture.world()).status.success());
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("old warehouse"),
        before
    );
    std::fs::write(&path, &bytes).expect("restore original source");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("private original");
    let corrupt = fixture
        .source
        .directory
        .canonicalize()
        .expect("canonical source")
        .join("corrupt-world.pb");
    std::fs::write(&corrupt, b"incomplete new physical source").expect("actual corrupt new source");
    std::fs::set_permissions(&corrupt, std::fs::Permissions::from_mode(0o600))
        .expect("private corrupt fixture");
    assert!(!fixture.invoke(1, 77, &corrupt).status.success());
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("old warehouse"),
        before
    );
    println!(
        "memory_world_correction_fault actual_management_process=true original_source_missing=refused new_source_corrupt=refused original_warehouse_unchanged=true provider=none"
    );
}
#[test]
fn actual_memory_removal_commits_tombstone_withdraws_old_query_and_cold_reopens_without_body() {
    let fixture = Fixture::new();
    let mut reader = memory_reader(&fixture.repository);
    let old_query = single_query(&mut reader, &fixture.old);
    assert_eq!(
        response(&old_query)
            .hits()
            .expect("original read")
            .records(),
        std::slice::from_ref(&fixture.old)
    );
    let old_query_bytes = old_query.encode().expect("original complete query");
    let old_world = std::fs::read(warehouse_path(
        &fixture.repository,
        &fixture.old.sources()[0],
        "world",
    ))
    .expect("original physical evidence");
    let before = fixture.repository.snapshot();
    let output = fixture.removal("1", &format!("{:032x}", 77), &fixture.origin());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let receipt: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("complete removal receipt");
    let current = verify_removal(&fixture, &before, &receipt);
    let context = context_memory::context(&mut reader);
    assert!(matches!(
        context_memory::packet(&context).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::WithdrawnOrChanged,
            ..
        }]
    ));
    let fresh = single_query(&mut reader, &fixture.old);
    assert!(
        response(&fresh)
            .hits()
            .expect("explicit healthy empty after deletion")
            .records()
            .is_empty()
    );
    assert_eq!(
        old_query.encode().expect("original query retained"),
        old_query_bytes
    );
    assert_eq!(
        std::fs::read(warehouse_path(
            &fixture.repository,
            &fixture.old.sources()[0],
            "world"
        ))
        .expect("original physical evidence retained"),
        old_world
    );
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    assert_eq!(fixture.repository.snapshot(), current);
    assert!(
        !fixture
            .removal("2", &format!("{:032x}", 77), &fixture.origin())
            .status
            .success()
    );
    assert_eq!(fixture.repository.snapshot(), current);
    let mut reopened = kinetra_runtime::MemoryIndex::from_snapshot(&current);
    assert!(matches!(
        reopened.insert(fixture.old.clone()),
        Err(kinetra_runtime::MemoryIndexError::Duplicate)
    ));
    println!(
        "memory_removal actual_simulation_workers=2 actual_management_process=true tombstone_cold_reopened=true original_query_excluded=true new_query_empty=true memory_body_absent=true physical_source_retained=true original_query_unchanged=true duplicate_identity_refused=true provider=none"
    );
}
fn verify_removal(
    fixture: &Fixture,
    before: &kinetra_core::MemorySnapshot,
    receipt: &serde_json::Value,
) -> kinetra_core::MemorySnapshot {
    let current = fixture.repository.snapshot();
    assert_eq!(receipt["committed"], true);
    assert_eq!(receipt["operation"], "remove");
    assert_eq!(receipt["execution_authority"], false);
    assert_eq!(receipt["new_execution"], false);
    assert_eq!(receipt["revision"], 2);
    assert_eq!(
        current.generation(),
        before
            .generation()
            .next()
            .expect("new warehouse generation")
    );
    assert_eq!(current.records(), std::slice::from_ref(&fixture.new));
    assert_eq!(current.tombstones().len(), 1);
    let tombstone = current.tombstones()[0];
    assert_eq!(tombstone.id(), fixture.old.id());
    assert_eq!(
        tombstone.revision(),
        MemoryRevision::new(2).expect("deletion revision")
    );
    assert_eq!(
        tombstone.removed_at().domain().kind(),
        kinetra_core::ClockKind::Realtime
    );
    assert_eq!(
        receipt["removed_at"]["nanos"],
        tombstone.removed_at().as_nanos()
    );
    assert!(
        receipt["published_at"]["nanos"]
            .as_u64()
            .expect("actual publication")
            >= tombstone.removed_at().as_nanos()
    );
    let bytes =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("cold committed bytes");
    assert!(
        !bytes
            .windows(fixture.old.body().len())
            .any(|w| w == fixture.old.body().as_bytes())
    );
    current
}
#[test]
fn actual_memory_removal_refuses_stale_scope_invalid_origin_and_locked_writer_without_commit() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let before =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("original bytes");
    for (expected, robot) in [
        ("2", format!("{:032x}", 77)),
        ("01", format!("{:032x}", 77)),
        ("+1", format!("{:032x}", 77)),
        ("0", format!("{:032x}", 77)),
        ("1", format!("{:032x}", 88)),
        ("1", format!("{:032X}", 77)),
    ] {
        let output = fixture.removal(expected, &robot, &fixture.origin());
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(
            std::fs::read(fixture.repository.0.join("memory.archive")).expect("no publication"),
            before
        );
    }
    assert!(
        !fixture
            .removal(
                "1",
                &format!("{:032x}", 77),
                std::path::Path::new("origin.pb")
            )
            .status
            .success()
    );
    let corrupt = fixture.origin().with_file_name("invalid-removal-origin.pb");
    std::fs::write(&corrupt, b"invalid original scope root").expect("actual invalid root");
    std::fs::set_permissions(&corrupt, std::fs::Permissions::from_mode(0o600))
        .expect("private invalid root");
    assert!(
        !fixture
            .removal("1", &format!("{:032x}", 77), &corrupt)
            .status
            .success()
    );
    let writer = kinetra_platform::process::MemoryArchiveStore::open(
        &fixture.repository.0,
        fixture.old.scope(),
    )
    .expect("actual active sole writer");
    assert!(
        !fixture
            .removal("1", &format!("{:032x}", 77), &fixture.origin())
            .status
            .success()
    );
    drop(writer);
    assert_eq!(
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("original remains"),
        before
    );
    println!(
        "memory_removal_refusal actual_management_process=true stale_revision_refused=true noncanonical_input_refused=true foreign_robot_refused=true foreign_path_refused=true locked_writer_refused=true original_bytes_unchanged=true provider=none"
    );
}
#[test]
fn actual_memory_removal_allows_missing_source_and_later_actual_publication_preserves_tombstone() {
    let fixture = Fixture::new();
    std::fs::remove_file(warehouse_path(
        &fixture.repository,
        &fixture.old.sources()[0],
        "world",
    ))
    .expect("actual missing deleted record source");
    let output = fixture.removal("1", &format!("{:032x}", 77), &fixture.origin());
    assert!(output.status.success());
    let removed = fixture.repository.snapshot();
    let mut later = recorded_into(&fixture.repository);
    later.session.close();
    let current = fixture.repository.snapshot();
    assert_eq!(current.tombstones(), removed.tombstones());
    assert_eq!(current.records().len(), removed.records().len() + 1);
    assert!(current.records().iter().all(|r| r.id() != fixture.old.id()));
    assert!(!fixture.invoke(1, 77, &fixture.world()).status.success());
    assert_eq!(fixture.repository.snapshot(), current);
    println!(
        "memory_removal_publication actual_workers=2 actual_new_physical_child=true missing_old_source_does_not_block_deletion=true tombstone_retained=true deleted_identity_absent=true correction_cannot_revive=true provider=none"
    );
}
