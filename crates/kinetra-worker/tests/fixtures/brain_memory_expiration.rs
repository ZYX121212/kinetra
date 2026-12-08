//! Actual operator expiry and independent queries; no live provider or physical claim.
use super::*;
use kinetra_core::{ContextMemoryEntry, PrincipalId};
fn expire(
    fixture: &KnowledgeFixture,
    principal: u128,
    robot: u128,
    generation: u64,
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--memory-expire")
        .arg(&fixture.repository.0)
        .arg(format!("{principal:032x}"))
        .arg(format!("{robot:032x}"))
        .arg(generation.to_string())
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .output()
        .expect("separate trusted retention process")
}
fn replace_sources(fixture: &mut KnowledgeFixture, retention: MemoryRetention) {
    let original = fixture
        .archive1
        .statements()
        .next()
        .expect("first assertion");
    let second = KnowledgeSourceArchive::read_from(
        &mut std::fs::File::open(&fixture.source2).expect("second source"),
    )
    .expect("canonical second");
    let last = second.statements().last().expect("second assertion");
    let first = KnowledgeSourceArchive::new(
        fixture.archive1.id(),
        retention,
        original.0.clone(),
        original.1.clone(),
    )
    .expect("explicit finite fixture retention");
    let current = first
        .append(last.0.clone(), last.1.clone())
        .expect("unaltered statement prefix");
    for (path, archive) in [(&fixture.source1, &first), (&fixture.source2, &current)] {
        std::fs::remove_file(path).expect("unpublished fixture source");
        write(path, archive);
    }
    fixture.archive1 = first;
}
fn source_inventory(fixture: &KnowledgeFixture) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = std::fs::read_dir(&fixture.repository.0)
        .expect("bounded fixture directory")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| {
            path.file_name()
                .expect("filename")
                .to_string_lossy()
                .starts_with("source-")
        })
        .map(|path| {
            let bytes = std::fs::read(&path).expect("original source");
            (path, bytes)
        })
        .collect::<Vec<_>>();
    files.sort();
    files
}
fn receipt(output: &std::process::Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("operator receipt")
}
#[test]
fn actual_expiration_clears_corrected_knowledge_body_withdraws_context_and_preserves_sources() {
    let mut fixture = KnowledgeFixture::new();
    let original_retention = fixture.archive1.retention();
    let now = original_retention.anchor();
    let expires = now
        .checked_add(std::time::Duration::from_secs(5))
        .expect("finite short fixture window");
    replace_sources(
        &mut fixture,
        MemoryRetention::new(now, expires).expect("short original retention"),
    );
    fixture.insert();
    let updated = fixture.publish(1, &fixture.source2, &fixture.second, 77);
    assert!(updated.status.success());
    let initial = fixture.repository.snapshot();
    let original = initial.records()[0].clone();
    assert_eq!(original.revision().get(), 2);
    let sources = source_inventory(&fixture);
    assert_eq!(sources.len(), 2);
    assert_eq!(
        receipt(&expire(&fixture, 3, 77, initial.generation().get()))["committed"],
        false
    );
    assert_eq!(fixture.repository.snapshot(), initial);
    let mut reader = memory_reader(&fixture.repository);
    let query = delivered_memory_query(&mut reader, "knowledge-v1");
    assert_eq!(
        response(&query).hits().expect("before expiry").records(),
        std::slice::from_ref(&original)
    );
    let query_bytes = query.encode().expect("original delivery");
    let context = context_memory::context(&mut reader);
    assert_idle_context(&context);
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("civil clock")
        .as_nanos();
    let remaining = u128::from(expires.as_nanos()).saturating_sub(seconds);
    assert!(remaining <= 5_000_000_000);
    std::thread::sleep(std::time::Duration::from_nanos(
        u64::try_from(remaining).expect("bounded wait"),
    ));
    let output = expire(&fixture, 3, 77, initial.generation().get());
    let result = receipt(&output);
    assert_eq!(result["expired_records"], 1);
    assert_eq!(result["retained_records"], 0);
    assert_eq!(result["tombstones"], 1);
    assert_eq!(result["identity_slots_reclaimed"], 0);
    assert_eq!(result["source_files_changed"], false);
    let after = fixture.repository.snapshot();
    assert!(after.records().is_empty());
    assert_eq!(after.generation().get(), initial.generation().get() + 1);
    assert_eq!(after.tombstones()[0].id(), original.id());
    assert_eq!(after.tombstones()[0].revision().get(), 3);
    assert!(after.tombstones()[0].removed_at().as_nanos() >= expires.as_nanos());
    let archive_bytes = std::fs::read(fixture.repository.0.join("memory.archive"))
        .expect("rewritten current warehouse");
    assert!(!String::from_utf8_lossy(&archive_bytes).contains("earlier scene summary"));
    let withdrawn = context_memory::context(&mut reader);
    assert!(
        matches!(context_memory::packet(&withdrawn).memory().entries(),[ContextMemoryEntry::Excluded {id,revision,..}] if *id==original.id() && *revision==original.revision())
    );
    let empty = delivered_memory_query(&mut reader, "knowledge-v1");
    assert!(
        response(&empty)
            .hits()
            .expect("removed")
            .records()
            .is_empty()
    );
    assert_eq!(query.encode().expect("history unchanged"), query_bytes);
    assert_eq!(source_inventory(&fixture), sources);
    assert_eq!(
        receipt(&expire(&fixture, 3, 77, after.generation().get()))["committed"],
        false
    );
    assert_eq!(fixture.repository.snapshot(), after);
    assert!(
        !fixture
            .publish(0, &fixture.source1, &fixture.first, 77)
            .status
            .success()
    );
    close(&mut reader);
    retain(
        &fixture,
        &reader,
        &query_bytes,
        &archive_bytes,
        &initial,
        &output.stdout,
    );
    println!(
        "memory_expiration_worker actual_operator=true corrected_knowledge=true expired_bodies_cleared=true tombstone_revision=3 old_context_withdrawn=true sources_unchanged=true idempotent=true no_resurrection=true motions=0 provider=none"
    );
}
fn retain(
    fixture: &KnowledgeFixture,
    reader: &Recorded,
    initial_query: &[u8],
    final_archive: &[u8],
    initial: &MemorySnapshot,
    receipt: &[u8],
) {
    let Some(path) = std::env::var_os("KINETRA_EXPIRATION_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    std::fs::create_dir(&path).expect("exclusive qualification evidence");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("private");
    for (name, directory) in [
        ("repository", &fixture.repository.0),
        ("first", &fixture.first.directory),
        ("second", &fixture.second.directory),
        ("reader", &reader.directory),
    ] {
        let destination = path.join(name);
        std::fs::create_dir(&destination).expect("evidence child");
        std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(0o700))
            .expect("private");
        for entry in std::fs::read_dir(directory).expect("originals") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_file() {
                std::fs::copy(entry.path(), destination.join(entry.file_name()))
                    .expect("original bytes");
            }
        }
    }
    let initial_archive = kinetra_protocol::MemoryArchive::new(initial.clone())
        .encode()
        .expect("original pre-expiry warehouse");
    for (name, bytes) in [
        ("initial-query.pb", initial_query),
        ("final.memory", final_archive),
        ("initial.memory", initial_archive.as_slice()),
        ("expiration-receipt.json", receipt),
    ] {
        std::fs::write(path.join(name), bytes).expect("original evidence");
        std::fs::set_permissions(path.join(name), std::fs::Permissions::from_mode(0o600))
            .expect("private");
    }
}
#[test]
fn actual_expiration_refuses_stale_scope_writer_corruption_and_uncertain_clock_without_mutation() {
    let mut fixture = KnowledgeFixture::new();
    let future = fixture.archive1.retention().expires();
    replace_sources(
        &mut fixture,
        MemoryRetention::new(
            future,
            future
                .checked_add(std::time::Duration::from_secs(60))
                .expect("future expiry"),
        )
        .expect("rollback relative to anchor"),
    );
    fixture.insert();
    let initial = fixture.repository.snapshot();
    let before =
        std::fs::read(fixture.repository.0.join("memory.archive")).expect("original bytes");
    let sources = source_inventory(&fixture);
    for (principal, robot, generation) in [
        (4, 77, initial.generation().get()),
        (3, 78, initial.generation().get()),
        (3, 77, initial.generation().get() - 1),
        (3, 77, initial.generation().get()),
    ] {
        assert!(
            !expire(&fixture, principal, robot, generation)
                .status
                .success()
        );
        assert_eq!(
            std::fs::read(fixture.repository.0.join("memory.archive")).expect("unchanged"),
            before
        );
    }
    let active = kinetra_platform::process::MemoryArchiveStore::open(
        &fixture.repository.0,
        MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(77).expect("robot"))
            .expect("scope"),
    )
    .expect("sole writer");
    assert!(
        !expire(&fixture, 3, 77, initial.generation().get())
            .status
            .success()
    );
    drop(active);
    let archive = fixture.repository.0.join("memory.archive");
    std::fs::write(&archive, b"corrupt current warehouse").expect("fixture corruption");
    assert!(
        !expire(&fixture, 3, 77, initial.generation().get())
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(&archive).expect("preserved failure"),
        b"corrupt current warehouse"
    );
    std::fs::write(&archive, before).expect("restore original");
    assert_eq!(source_inventory(&fixture), sources);
    println!(
        "memory_expiration_worker_fault stale_generation=refused foreign_scope=refused active_writer=refused corrupt_archive=refused rollback=refused no_empty_fallback=true sources_unchanged=true motions=0 provider=none"
    );
}

#[path = "brain_knowledge_source_collection.rs"]
mod collection;
