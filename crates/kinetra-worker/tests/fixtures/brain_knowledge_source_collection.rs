//! Real bounded collection entrypoint; all assertions/data are synthetic fixtures.
use super::*;
use kinetra_core::Timestamp;
use std::{fmt::Write as _, io::Write};
fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut text, "{byte:02x}").expect("String formatting is infallible");
    }
    text
}
fn collect(
    fixture: &KnowledgeFixture,
    principal: u128,
    robot: u128,
    generation: u64,
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--memory-collect-expired-knowledge-sources")
        .arg(&fixture.repository.0)
        .arg(format!("{principal:032x}"))
        .arg(format!("{robot:032x}"))
        .arg(generation.to_string())
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .output()
        .expect("actual collection process")
}
fn expired_fixture() -> KnowledgeFixture {
    let mut fixture = KnowledgeFixture::new();
    let domain = fixture.archive1.retention().anchor().domain();
    replace_sources(
        &mut fixture,
        MemoryRetention::new(
            Timestamp::from_nanos(domain, 1),
            Timestamp::from_nanos(domain, 2),
        )
        .expect("explicit past fixture retention"),
    );
    fixture.insert();
    assert!(
        fixture
            .publish(1, &fixture.source2, &fixture.second, 77)
            .status
            .success()
    );
    fixture
}
fn expire_fixture(fixture: &KnowledgeFixture) {
    let initial = fixture.repository.snapshot();
    assert_eq!(
        receipt(&expire(fixture, 3, 77, initial.generation().get()))["expired_records"],
        1
    );
}
fn private_bytes(path: &Path, bytes: &[u8]) {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .expect("exclusive fixture file");
    file.write_all(bytes).expect("fixture bytes");
    file.sync_all().expect("fixture durability");
}
#[test]
fn actual_collection_protects_live_sources_then_collects_expired_tombstoned_sources_one_at_a_time()
{
    let fixture = expired_fixture();
    let before = fixture.repository.snapshot();
    let sources = source_inventory(&fixture);
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, before.generation().get()))["removed_sources"],
        0
    );
    assert_eq!(source_inventory(&fixture), sources);
    expire_fixture(&fixture);
    let snapshot = fixture.repository.snapshot();
    let bytes = std::fs::read(fixture.repository.0.join("memory.archive"))
        .expect("current tombstone archive");
    let root_bytes = origin(&fixture.first)
        .encode()
        .expect("actual original Task source");
    let (_, digest) =
        TaskOriginArchive::decode_with_digest(&root_bytes).expect("canonical actual root");
    let stem = hex(&digest);
    let task_path = fixture.repository.0.join(format!("source-{stem}.task.pb"));
    private_bytes(&task_path, &root_bytes);
    let physical_sentinel = fixture
        .repository
        .0
        .join("source-synthetic-physical-format.world.pb");
    private_bytes(
        &physical_sentinel,
        b"synthetic extension preservation marker; not physical evidence",
    );
    let mut receipts = Vec::new();
    let mut removed = Vec::new();
    for remaining in [2, 1] {
        let value = receipt(&collect(&fixture, 3, 77, snapshot.generation().get()));
        assert_eq!(value["eligible_sources"], remaining);
        assert_eq!(value["removed_sources"], 1);
        assert_eq!(value["eligible_sources_remaining"], remaining - 1);
        assert_eq!(value["memory_archive_changed"], false);
        assert_eq!(value["physical_sources_changed"], false);
        let digest = hex(&value["source_digest"]
            .as_array()
            .expect("digest")
            .iter()
            .map(|v| u8::try_from(v.as_u64().expect("byte")).expect("digest byte"))
            .collect::<Vec<_>>());
        let name = format!("source-{digest}.task.pb");
        assert!(!fixture.repository.0.join(&name).exists());
        removed.push(name);
        receipts.push(value);
        assert_eq!(
            std::fs::read(fixture.repository.0.join("memory.archive")).expect("unchanged"),
            bytes
        );
        assert!(
            !fixture
                .repository
                .0
                .join(".memory.knowledge-gc.pending")
                .exists()
        );
    }
    assert_ne!(removed[0], removed[1]);
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, snapshot.generation().get()))["removed_sources"],
        0
    );
    assert_eq!(fixture.repository.snapshot(), snapshot);
    assert_eq!(
        std::fs::read(&task_path).expect("original Task untouched"),
        root_bytes
    );
    assert_eq!(
        std::fs::read(&physical_sentinel).expect("non-Knowledge extension untouched"),
        b"synthetic extension preservation marker; not physical evidence"
    );
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.first, 77)
            .status
            .success()
    );
    let mut reader = memory_reader(&fixture.repository);
    let query = delivered_memory_query(&mut reader, "knowledge-v1");
    assert!(
        response(&query)
            .hits()
            .expect("no resurrection after source GC")
            .records()
            .is_empty()
    );
    close(&mut reader);
    retain_collection(&fixture, &reader, &sources, &bytes, &receipts);
    println!(
        "knowledge_collection_worker actual_operator=true live_references_preserved=true expired_tombstone_required=true one_source_per_call=true memory_archive_unchanged=true task_source_preserved=true physical_extension_preserved=true no_resurrection=true original_history_retained=true motions=0 provider=none"
    );
}
fn retain_collection(
    fixture: &KnowledgeFixture,
    reader: &Recorded,
    sources: &[(PathBuf, Vec<u8>)],
    archive: &[u8],
    receipts: &[serde_json::Value],
) {
    let Some(path) = std::env::var_os("KINETRA_COLLECTION_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    std::fs::create_dir(&path).expect("exclusive evidence");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("private");
    for (name, directory) in [
        ("repository", &fixture.repository.0),
        ("first", &fixture.first.directory),
        ("second", &fixture.second.directory),
        ("reader", &reader.directory),
    ] {
        let target = path.join(name);
        std::fs::create_dir(&target).expect("evidence child");
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).expect("private");
        for entry in std::fs::read_dir(directory).expect("originals") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_file() {
                std::fs::copy(entry.path(), target.join(entry.file_name()))
                    .expect("original byte copy");
            }
        }
    }
    for (index, (_, bytes)) in sources.iter().enumerate() {
        private_bytes(&path.join(format!("collected-source-{index}.pb")), bytes);
    }
    private_bytes(&path.join("unchanged.memory"), archive);
    private_bytes(
        &path.join("collection-receipts.json"),
        &serde_json::to_vec(receipts).expect("original receipts"),
    );
}
#[test]
fn actual_collection_refuses_corruption_permissions_links_orphans_and_pending_work_without_deleting_a_prefix()
 {
    let fixture = expired_fixture();
    expire_fixture(&fixture);
    let snapshot = fixture.repository.snapshot();
    let sources = source_inventory(&fixture);
    assert_eq!(sources.len(), 2);
    let (bad, original) = sources
        .last()
        .expect("later candidate corruption after valid first candidate");
    std::fs::write(bad, b"KNOWSRC1corrupt canonical source").expect("fixture corruption");
    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    assert!(sources[0].0.exists());
    std::fs::write(bad, original).expect("restore original");
    std::fs::set_permissions(bad, std::fs::Permissions::from_mode(0o644)).expect("unsafe");
    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    std::fs::set_permissions(bad, std::fs::Permissions::from_mode(0o600)).expect("private");
    let link = fixture.repository.0.join("hardlink-fixture");
    std::fs::hard_link(bad, &link).expect("unsafe hard link");
    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    std::fs::remove_file(link).expect("fixture cleanup");
    for pending in [".memory.knowledge-gc.pending", ".memory.pending"] {
        let path = fixture.repository.0.join(pending);
        private_bytes(&path, b"synthetic unresolved intent");
        assert!(
            !collect(&fixture, 3, 77, snapshot.generation().get())
                .status
                .success()
        );
        assert_eq!(
            std::fs::read(&path).expect("orphan preserved"),
            b"synthetic unresolved intent"
        );
        std::fs::remove_file(path).expect("explicit fixture-only orphan cleanup");
    }
    for (principal, robot, generation) in [
        (4, 77, snapshot.generation().get()),
        (3, 78, snapshot.generation().get()),
        (3, 77, snapshot.generation().get() - 1),
    ] {
        assert!(
            !collect(&fixture, principal, robot, generation)
                .status
                .success()
        );
    }
    let active = kinetra_platform::process::MemoryArchiveStore::open(
        &fixture.repository.0,
        snapshot.scope(),
    )
    .expect("active writer");
    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    drop(active);
    assert_eq!(source_inventory(&fixture), sources);
    assert_eq!(fixture.repository.snapshot(), snapshot);
    println!(
        "knowledge_collection_fault corrupt_later_source=refused unsafe_permissions=refused hardlinks=refused pending_collection=refused pending_archive=refused stale_generation=refused foreign_scope=refused active_writer=refused no_partial_prefix=true motions=0 provider=none"
    );
}
#[test]
fn actual_collection_preserves_unexpired_deleted_sources_and_unregistered_orphan_knowledge() {
    let fixture = KnowledgeFixture::new();
    fixture.insert();
    let original = fixture.record();
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--memory-remove")
        .arg(&fixture.repository.0)
        .arg(format!("{:032x}", 77))
        .arg(format!("{:032x}", original.id().get()))
        .arg(original.revision().get().to_string())
        .arg(
            fixture
                .first
                .directory
                .canonicalize()
                .expect("independent canonical root")
                .join("origin.pb"),
        )
        .output()
        .expect("trusted explicit removal");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let snapshot = fixture.repository.snapshot();
    let sources = source_inventory(&fixture);
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, snapshot.generation().get()))["removed_sources"],
        0
    );
    assert_eq!(source_inventory(&fixture), sources);
    let (task, statement) = fixture
        .archive1
        .statements()
        .next()
        .expect("original statement");
    let orphan = KnowledgeSourceArchive::new(
        MemoryId::new(999).expect("orphan id"),
        MemoryRetention::new(
            Timestamp::from_nanos(fixture.archive1.retention().anchor().domain(), 1),
            Timestamp::from_nanos(fixture.archive1.retention().anchor().domain(), 2),
        )
        .expect("expired orphan"),
        task.clone(),
        statement.clone(),
    )
    .expect("canonical orphan");
    let bytes = orphan.encode().expect("orphan bytes");
    let (_, digest) = KnowledgeSourceArchive::decode_with_digest(&bytes).expect("canonical");
    let stem = hex(&digest);
    let path = fixture.repository.0.join(format!("source-{stem}.task.pb"));
    private_bytes(&path, &bytes);
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, snapshot.generation().get()))["removed_sources"],
        0
    );
    assert_eq!(
        std::fs::read(path).expect("orphan not silently collected"),
        bytes
    );
    println!(
        "knowledge_collection_retention unexpired_deleted=preserved orphan_without_tombstone=preserved original_expiry_unchanged=true source_authentication_not_claimed=true motions=0 provider=none"
    );
}

#[test]
fn actual_collection_preserves_a_source_referenced_by_any_current_record_even_after_original_deletion()
 {
    let fixture = expired_fixture();
    let record = fixture.record();
    expire_fixture(&fixture);
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&fixture.repository.0, record.scope())
            .expect("explicit fixture writer");
    let initial = store.load().expect("original tombstone");
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&initial);
    let pin = kinetra_core::MemoryRecord::new(
        MemoryId::new(999).expect("synthetic pin"),
        MemoryRevision::FIRST,
        record.scope(),
        MemoryKind::Knowledge,
        record.created_at(),
        record.retention(),
        MemoryEvidence::UnverifiedSummary,
        None,
        "Synthetic unresolved reference; this is not a verified knowledge projection.",
        &[],
        &record.sources()[..1],
    )
    .expect("explicit unverified fixture reference");
    index.insert(pin).expect("bounded pin");
    store
        .publish(initial.generation(), &index.snapshot().expect("complete"))
        .expect("fixture publication");
    drop(store);
    let snapshot = fixture.repository.snapshot();
    let first_digest = hex(&record.sources()[0].digest());
    let path = fixture
        .repository
        .0
        .join(format!("source-{first_digest}.task.pb"));
    let original = std::fs::read(&path).expect("original first source");
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, snapshot.generation().get()))["removed_sources"],
        1
    );
    assert_eq!(
        std::fs::read(&path).expect("referenced source protected"),
        original
    );
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, snapshot.generation().get()))["removed_sources"],
        0
    );
    assert_eq!(fixture.repository.snapshot(), snapshot);
    assert_eq!(
        receipt(&expire(&fixture, 3, 77, snapshot.generation().get()))["expired_records"],
        1
    );
    let next = fixture.repository.snapshot();
    assert_eq!(
        receipt(&collect(&fixture, 3, 77, next.generation().get()))["removed_sources"],
        1
    );
    assert!(!path.exists());
    println!(
        "knowledge_collection_references any_current_record=protects_source unverified_reference_not_ignored=true original_tombstone_not_sufficient=true explicit_expiry_releases_reference=true motions=0 provider=none"
    );
}
#[test]
fn actual_collection_refuses_incomparable_source_retention_clock_without_removing_other_candidates()
{
    let fixture = expired_fixture();
    expire_fixture(&fixture);
    let snapshot = fixture.repository.snapshot();
    let before = source_inventory(&fixture);
    let (task, statement) = fixture
        .archive1
        .statements()
        .next()
        .expect("original claim");
    let clock = ClockDomain::realtime(2).expect("foreign civil epoch");
    let archive = KnowledgeSourceArchive::new(
        fixture.archive1.id(),
        MemoryRetention::new(
            Timestamp::from_nanos(clock, 1),
            Timestamp::from_nanos(clock, 2),
        )
        .expect("foreign bounded retention"),
        task.clone(),
        statement.clone(),
    )
    .expect("canonical foreign source");
    let bytes = archive.encode().expect("full bytes");
    let (_, digest) = KnowledgeSourceArchive::decode_with_digest(&bytes).expect("full digest");
    let stem = hex(&digest);
    let path = fixture.repository.0.join(format!("source-{stem}.task.pb"));
    private_bytes(&path, &bytes);
    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    assert_eq!(std::fs::read(&path).expect("uncertain source kept"), bytes);
    for (path, bytes) in before {
        assert_eq!(std::fs::read(path).expect("other candidate kept"), bytes);
    }
    assert_eq!(fixture.repository.snapshot(), snapshot);
    println!(
        "knowledge_collection_clock foreign_epoch=refused entire_preflight_no_deletion=true original_clock_not_refreshed=true motions=0 provider=none"
    );
}
#[test]
fn actual_collection_rejects_an_oversized_catalog_before_any_unlink() {
    let fixture = expired_fixture();
    expire_fixture(&fixture);
    let snapshot = fixture.repository.snapshot();
    let before = source_inventory(&fixture);
    let maximum = kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS * 3 + 2;
    for index in 0..maximum {
        // Counting refuses the oversized catalog before inspecting these empty entries.
        std::fs::File::create(
            fixture
                .repository
                .0
                .join(format!("catalog-bound-fixture-{index}")),
        )
        .expect("bounded catalog fixture");
    }

    assert!(
        !collect(&fixture, 3, 77, snapshot.generation().get())
            .status
            .success()
    );
    for (path, bytes) in before {
        assert_eq!(std::fs::read(path).expect("source kept"), bytes);
    }
    assert_eq!(fixture.repository.snapshot(), snapshot);
    assert!(
        !fixture
            .repository
            .0
            .join(".memory.knowledge-gc.pending")
            .exists()
    );
    println!(
        "knowledge_collection_capacity catalog_scan=bounded oversized_catalog=refused unlink_count=0 pending_not_created=true motions=0 provider=none"
    );
}
