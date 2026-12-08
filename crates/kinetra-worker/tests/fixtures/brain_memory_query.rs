//! Actual Worker history queries: no provider or hardware acceptance.
use super::*;
fn start_task_memory_reader(repository: &SharedMemory) -> Recorded {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-task-memory-{}-{:?}-{nonce}",
        std::process::id(),
        std::thread::current().id()
    ));
    let session = Session::with_task_memory(
        Some(&directory),
        false,
        true,
        false,
        Some(&repository.0),
        TaskMemory::Enabled,
    );
    Recorded { directory, session }
}
fn task_memory_reader(repository: &SharedMemory) -> Recorded {
    let mut recording = start_task_memory_reader(repository);
    recording.session.send("record");
    assert!(recording.session.read().contains("recording_ready"));
    recording
}
fn assert_task_publication_refused(mut recording: Recorded) {
    recording.session.send("record");
    let mut response = String::new();
    assert_eq!(
        recording
            .session
            .reader
            .read_line(&mut response)
            .expect("terminal pipe"),
        0
    );
    recording.session.close_with_status(false);
    assert!(!recording.directory.join("step-0.pb").exists());
    assert!(!recording.directory.join("memory.archive").exists());
    assert!(recording.directory.join("origin.pb").exists());
}
#[test]
fn actual_worker_task_publication_refuses_active_writer_and_corrupt_repository_without_overwrite() {
    let repository = SharedMemory::new();
    let mut source = task_memory_reader(&repository);
    source.session.send("stop");
    source.session.read();
    source.session.close();
    let snapshot = repository.snapshot();
    let path = repository.0.join("memory.archive");
    let bytes = std::fs::read(&path).expect("original snapshot");
    let store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("active writer");
    assert_task_publication_refused(start_task_memory_reader(&repository));
    assert_eq!(std::fs::read(&path).expect("unchanged"), bytes);
    drop(store);
    std::fs::write(&path, b"actual current damaged warehouse").expect("corrupt");
    assert_task_publication_refused(start_task_memory_reader(&repository));
    assert_eq!(
        std::fs::read(&path).expect("original failure retained"),
        b"actual current damaged warehouse"
    );
    std::fs::write(&path, bytes).expect("restore original bytes");
    assert_eq!(repository.snapshot(), snapshot);
    println!(
        "task_memory_publication_fault actual_worker=true active_writer=refused corrupt_repository=refused no_empty_overwrite=true original_snapshot_preserved=true motions=0 provider=none"
    );
}
#[test]
fn actual_worker_task_declaration_is_published_queried_rechecked_and_foreign_task_excluded() {
    use kinetra_core::{ContextMemoryEntry, ContextMemoryExclusion, MemoryEvidence, MemoryKind};
    use std::os::unix::fs::PermissionsExt;
    let repository = SharedMemory::new();
    let mut reader = task_memory_reader(&repository);
    let snapshot = repository.snapshot();
    assert_eq!(snapshot.records().len(), 1);
    let record = &snapshot.records()[0];
    let source = record.sources()[0];
    let original = reader.prefix(0).origin().clone();
    assert_eq!(
        record.kind(),
        MemoryKind::Task(original.declaration().identity())
    );
    assert_eq!(record.evidence(), MemoryEvidence::RecordedFact);
    assert_eq!(
        source.recorded_at(),
        original.declaration().identity().declared_at()
    );
    let path = warehouse_path(&repository, &source, "task");
    let bytes = std::fs::read(&path).expect("independently registered Task source");
    assert_eq!(bytes, original.encode().expect("original bytes"));
    let first = delivered_memory_query(&mut reader, "task-declaration-v1");
    assert_eq!(
        response(&first)
            .hits()
            .expect("same-task source verified")
            .records(),
        snapshot.records()
    );
    let query_bytes = first.encode().expect("original query");
    let context = context_memory::context(&mut reader);
    assert!(
        matches!(context_memory::packet(&context).memory().entries(),
        [ContextMemoryEntry::Historical { record: hit, .. }] if **hit == *record)
    );
    std::fs::remove_file(&path).expect("actual source loss");
    let missing_context = context_memory::context(&mut reader);
    assert!(matches!(
        context_memory::packet(&missing_context).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::SourceMissing,
            ..
        }]
    ));
    let missing = delivered_memory_query(&mut reader, "task-declaration-v1");
    assert_eq!(response(&missing).exclusions().source_missing, 1);
    std::fs::write(&path, b"actual corrupt Task source").expect("corrupt");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("private");
    let corrupt = delivered_memory_query(&mut reader, "task-declaration-v1");
    assert_eq!(response(&corrupt).exclusions().source_corrupt, 1);
    std::fs::write(&path, &bytes).expect("restore original bytes");
    let restored = delivered_memory_query(&mut reader, "task-declaration-v1");
    assert_eq!(
        response(&restored)
            .hits()
            .expect("cold restored source")
            .records(),
        snapshot.records()
    );
    assert_eq!(
        response(&missing).query_ordinal() - response(&first).query_ordinal(),
        response(&missing).ordinal() - response(&first).ordinal() + 2
    );
    assert_eq!(
        response(&missing).request().query_id().as_u128()
            - response(&first).request().query_id().as_u128(),
        u128::from(response(&missing).query_ordinal() - response(&first).query_ordinal())
    );
    assert_paid_memory_continuation(&missing, &corrupt);
    assert_paid_memory_continuation(&corrupt, &restored);
    assert_eq!(
        response(&restored).query_ordinal(),
        response(&restored).ordinal() + 2
    );
    assert_eq!(
        first.encode().expect("original history retained"),
        query_bytes
    );
    reader.session.send("stop");
    let stop = reader.session.read();
    assert!(stop.contains("\"steps\":0"));
    assert!(stop.contains("\"stationary\":true"));
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
    assert_task_foreign_isolated(&repository, &path, &snapshot);
    println!(
        "task_memory_worker actual_workers=2 original_task_bytes=true declaration_only=true current_missing_corrupt_restored=true context_withdrawn=true foreign_task_excluded_before_source=true original_charge=true motions=0 provider=none"
    );
}
fn assert_task_foreign_isolated(
    repository: &SharedMemory,
    path: &std::path::Path,
    snapshot: &kinetra_core::MemorySnapshot,
) {
    let mut other = cold_memory_reader(repository);
    std::fs::remove_file(path).expect("isolation before source inspection");
    let isolated = delivered_memory_query(&mut other, "task-declaration-v1");
    assert!(
        response(&isolated)
            .hits()
            .expect("loaded task warehouse")
            .records()
            .is_empty()
    );
    assert_eq!(response(&isolated).exclusions().task_scope, 1);
    assert_eq!(response(&isolated).exclusions().source_missing, 0);
    other.session.send("stop");
    other.session.read();
    other.session.close();
    assert_eq!(repository.snapshot(), *snapshot);
}

#[test]
fn actual_worker_task_memory_keeps_original_goals_budget_and_fresh_state_execution_path() {
    let repository = SharedMemory::new();
    let mut reader = task_memory_reader(&repository);
    let original = reader.prefix(0).origin().clone();
    let snapshot = repository.snapshot();
    let query = delivered_memory_query(&mut reader, "task-declaration-v1");
    assert_eq!(
        response(&query).hits().expect("source").records(),
        snapshot.records()
    );
    let context = context_memory::context(&mut reader);
    assert_eq!(
        context_memory::packet(&context).original(),
        original.declaration()
    );
    for entity in [4, 5, 6] {
        let revision = reader.session.state();
        reader
            .session
            .send(&format!("invoke {entity:032x} {revision}"));
        let result: serde_json::Value =
            serde_json::from_str(&reader.session.read()).expect("actual physical result");
        assert_eq!(result["verified"], true);
        if entity == 6 {
            assert_eq!(result["feedback"]["task_completed"], true);
        }
    }
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
    for step in 0..3 {
        assert!(reader.directory.join(format!("step-{step}.pb")).exists());
    }
    assert_eq!(reader.prefix(0).origin(), &original);
    println!(
        "task_memory_execution actual_worker=true original_goals_limits=true actual_actions=3 fresh_state_each=true actual_goal_complete=true original_declaration_unchanged=true provider=none"
    );
}
fn cold_memory_reader(repository: &SharedMemory) -> Recorded {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-memory-reader-{}-{nonce}",
        std::process::id()
    ));
    let mut session =
        Session::with_memory_repository(Some(&directory), false, true, true, Some(&repository.0));
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    session.state();
    Recorded { directory, session }
}
fn memory_reader(repository: &SharedMemory) -> Recorded {
    let mut recording = cold_memory_reader(repository);
    let preparation = memory_query(&mut recording, "World");
    match preparation.outcome() {
        kinetra_protocol::MemoryQueryOutcome::Response(_) => {}
        kinetra_protocol::MemoryQueryOutcome::Rejected(rejection) => {
            assert_eq!(
                rejection.code(),
                kinetra_protocol::AgentMemoryRejectionCode::Expired
            );
            assert_eq!(rejection.charge(), Some((1, 2)));
        }
    }
    recording
}

fn memory_query(recording: &mut Recorded, text: &str) -> kinetra_protocol::MemoryQueryArchive {
    recording.session.send(&format!("memory {text}"));
    let line: serde_json::Value =
        serde_json::from_str(&recording.session.read()).expect("actual local response");
    assert_eq!(line["historical_record"], true);
    assert_eq!(line["execution_authority"], false);
    let hex = line["memory_query_archive_hex"]
        .as_str()
        .expect("whole original record");
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("record bytes"))
        .collect::<Vec<_>>();
    kinetra_protocol::MemoryQueryArchive::read_from(&mut bytes.as_slice())
        .expect("strict original query decode")
}
// Positive source-mutation scenarios need a delivered read. Retry only a real
// expiry, at most four original paid requests, preserving every original receipt.
fn delivered_memory_query(
    recording: &mut Recorded,
    text: &str,
) -> kinetra_protocol::MemoryQueryArchive {
    delivered_memory_query_observed(recording, text, |_, _| {})
}
fn delivered_memory_query_observed(
    recording: &mut Recorded,
    text: &str,
    mut observed: impl FnMut(&Recorded, &kinetra_protocol::MemoryQueryArchive),
) -> kinetra_protocol::MemoryQueryArchive {
    use kinetra_protocol::{AgentMemoryRejectionCode, MemoryQueryOutcome};
    let mut previous: Option<(kinetra_core::TaskDeclaration, (u16, u16), u128)> = None;
    for attempt in 0..4 {
        let query = memory_query(recording, text);
        observed(recording, &query);
        let request = query.outcome().request();
        let charge = match query.outcome() {
            MemoryQueryOutcome::Response(r) => (r.ordinal(), r.query_ordinal()),
            MemoryQueryOutcome::Rejected(r) => {
                assert_eq!(r.code(), AgentMemoryRejectionCode::Expired);
                let wait = request
                    .declaration()
                    .identity()
                    .deadline()
                    .checked_duration_since(request.requested_at())
                    .expect("original deadline")
                    .min(Duration::from_millis(100));
                assert!(r.wall_elapsed().is_some_and(|elapsed| elapsed >= wait));
                r.charge().expect("original paid refusal")
            }
        };
        if let Some((original, old_charge, old_cause)) = &previous {
            assert_eq!(request.declaration(), original);
            assert_eq!(charge, (old_charge.0 + 1, old_charge.1 + 1));
            assert_eq!(request.query_id().as_u128(), old_cause + 1);
        }
        if matches!(query.outcome(), MemoryQueryOutcome::Response(_)) {
            return query;
        }
        previous = Some((
            request.declaration().clone(),
            charge,
            request.query_id().as_u128(),
        ));
        if attempt < 3 {
            // This wait precedes the next admission; the expired request and original
            // task deadline remain unchanged while ordinary storage work can retire.
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    panic!("no original delivered read within four separately charged requests");
}

fn response(
    archive: &kinetra_protocol::MemoryQueryArchive,
) -> &kinetra_protocol::AgentMemoryQueryResponse {
    let kinetra_protocol::MemoryQueryOutcome::Response(response) = archive.outcome() else {
        panic!("original response required: {:?}", archive.outcome())
    };
    response
}
#[test]
fn actual_worker_memory_capacity_refuses_large_delivery_then_accepts_narrow_query_without_reset() {
    let repository = SharedMemory::new();
    let mut sources = Vec::with_capacity(6);
    for _ in 0..6 {
        let mut source = recorded_into(&repository);
        source.session.close();
        sources.push(source);
    }
    let snapshot = repository.snapshot();
    assert_eq!(snapshot.records().len(), 6);
    let mut reader = cold_memory_reader(&repository);
    let refused = capacity_query(&mut reader);
    let kinetra_protocol::MemoryQueryOutcome::Rejected(rejection) = refused.outcome() else {
        panic!("large history must not be delivered")
    };
    let charge = rejection.charge().expect("original charged read");
    let input = u16::try_from(rejection.request().query_id().as_u128() - 1).expect("bounded input");
    let prepared = kinetra_protocol::MemoryQueryArchive::read_from(
        &mut std::fs::File::open(reader.directory.join(format!("memory-query-{input}.pb")))
            .expect("complete prepared result"),
    )
    .expect("strict original result");
    assert!(prepared.encode().expect("complete bytes").len() > 7500);
    assert_eq!(
        response(&prepared)
            .hits()
            .expect("original six hits")
            .records()
            .len(),
        6
    );
    let cold = kinetra_protocol::MemoryQueryArchive::read_from(
        &mut std::fs::File::open(reader.directory.join(format!("memory-capacity-{input}.pb")))
            .expect("original capacity refusal"),
    )
    .expect("strict capacity result");
    assert_eq!(cold, refused);
    let absent = context_memory::context(&mut reader);
    assert!(
        context_memory::packet(&absent)
            .memory()
            .reference()
            .is_none()
    );
    let exact = format!("{:032x}", snapshot.records()[0].id().get());
    let narrow = delivered_memory_query(&mut reader, &exact);
    let narrow = response(&narrow);
    let paid = narrow
        .ordinal()
        .checked_sub(charge.0)
        .expect("original narrow query costs");
    assert!((1..=4).contains(&paid));
    assert_eq!(narrow.query_ordinal(), charge.1 + paid + 1); // original intervening Context charge.
    assert_eq!(
        narrow.hits().expect("available narrow result").records(),
        &snapshot.records()[..1]
    );
    let context = context_memory::context(&mut reader);
    assert_eq!(
        context_memory::packet(&context)
            .memory()
            .reference()
            .expect("only delivered narrow query")
            .cause(),
        narrow.request().query_id()
    );
    reader.session.send("progress");
    let progress = reader.session.read();
    assert!(progress.contains("\"steps\":0") && progress.contains("\"stationary\":true"));
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
    capture_capacity_path(&reader, &sources, &repository, &context);
    println!(
        "memory_delivery_capacity actual_workers=7 actual_source_replay=true prepared_large_retained=true capacity_cold_reopened=true no_undelivered_context_reference=true narrow_query_available=true original_charges_preserved=true no_new_motion=true provider=none"
    );
}
fn capture_capacity_path(
    reader: &Recorded,
    sources: &[Recorded],
    repository: &SharedMemory,
    context: &kinetra_protocol::ContextQueryArchive,
) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let Some(destination) = std::env::var_os("KINETRA_MEMORY_CAPACITY_WAKE_EVIDENCE") else {
        return;
    };
    let destination = std::path::PathBuf::from(destination);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&destination)
        .expect("exclusive capacity evidence");
    let mut directories = vec![
        ("reader".to_owned(), reader.directory.as_path()),
        ("repository".to_owned(), repository.0.as_path()),
    ];
    directories.extend(
        sources
            .iter()
            .enumerate()
            .map(|(index, source)| (format!("source-{index}"), source.directory.as_path())),
    );
    for (name, original) in directories {
        let copy = destination.join(name);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&copy)
            .expect("private original stream copy");
        for entry in std::fs::read_dir(original).expect("original source directory") {
            let entry = entry.expect("source entry");
            assert!(entry.file_type().expect("original source type").is_file());
            let path = copy.join(entry.file_name());
            std::fs::copy(entry.path(), &path).expect("exact source copy");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .expect("private source bytes");
        }
    }
    let path = destination.join("delivered-context.pb");
    std::fs::write(&path, context.encode().expect("original complete Context"))
        .expect("original Context evidence");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .expect("private original Context");
}
fn capacity_query(reader: &mut Recorded) -> kinetra_protocol::MemoryQueryArchive {
    // Ordinary test orchestration precedes admission; no admitted deadline is extended.
    std::thread::sleep(std::time::Duration::from_secs(1));
    for _ in 0..3 {
        let query = memory_query(reader, "World");
        match query.outcome() {
            kinetra_protocol::MemoryQueryOutcome::Rejected(rejected)
                if rejected.code() == kinetra_protocol::AgentMemoryRejectionCode::Capacity =>
            {
                return query;
            }
            kinetra_protocol::MemoryQueryOutcome::Rejected(rejected) => assert_eq!(
                rejected.code(),
                kinetra_protocol::AgentMemoryRejectionCode::Expired
            ),
            kinetra_protocol::MemoryQueryOutcome::Response(_) => {
                panic!("large source snapshot cannot cross local delivery bound")
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    panic!("original charged retries did not reach actual capacity boundary")
}
#[test]
fn actual_worker_memory_query_uses_independent_task_and_registered_sources_after_origin_directory_removal()
 {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let original_directory = original.directory.clone();
    drop(original);
    assert!(!original_directory.exists());
    let mut reader = memory_reader(&repository);
    let archive = delivered_memory_query(&mut reader, "World");
    let result = response(&archive);
    assert_eq!(
        result.health(),
        kinetra_protocol::AgentMemoryReadHealth::Available
    );
    let hits = result.hits().expect("historical records");
    assert_eq!(hits.records(), snapshot.records());
    assert_ne!(
        result.request().declaration().identity(),
        snapshot.records()[0].sources()[0].task()
    );
    assert_eq!(result.query_ordinal(), result.ordinal() + 1); // original State charge.
    let input =
        u16::try_from(result.request().query_id().as_u128() - 1).expect("bounded original input");
    let cold = kinetra_protocol::MemoryQueryArchive::read_from(
        &mut std::fs::File::open(reader.directory.join(format!("memory-query-{input}.pb")))
            .expect("original query file"),
    )
    .expect("cold canonical query");
    assert_eq!(cold, archive);
    assert!(!reader.directory.join("step-0.pb").exists());
    reader.session.send("progress");
    assert!(reader.session.read().contains("\"steps\":0"));
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
    println!(
        "world_memory_query_live actual_workers=2 original_source_directory_removed=true distinct_tasks=true current_registered_sources=true original_query_cold_reopened=true historical_only=true preparation_attempt_recorded=true motions=0 provider=none"
    );
}
#[test]
fn actual_worker_memory_queries_recheck_deleted_corrupt_and_restored_current_source() {
    use std::os::unix::fs::PermissionsExt;
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let source = snapshot.records()[0].sources()[0];
    let path = warehouse_path(&repository, &source, "world");
    let bytes = std::fs::read(&path).expect("original source");
    let mut reader = memory_reader(&repository);
    std::fs::remove_file(&path).expect("actual current deletion");
    let missing = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&missing).health(),
        kinetra_protocol::AgentMemoryReadHealth::Degraded
    );
    assert_eq!(response(&missing).exclusions().source_missing, 1);
    assert!(
        response(&missing)
            .hits()
            .expect("loaded index")
            .records()
            .is_empty()
    );
    std::fs::write(&path, b"actual current corruption").expect("corrupt source");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("private corruption");
    let corrupt = delivered_memory_query(&mut reader, "World");
    assert_eq!(response(&corrupt).exclusions().source_corrupt, 1);
    assert!(
        response(&corrupt)
            .hits()
            .expect("loaded index")
            .records()
            .is_empty()
    );
    std::fs::write(&path, bytes).expect("restore exact full source");
    let restored = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&restored).health(),
        kinetra_protocol::AgentMemoryReadHealth::Available
    );
    assert_eq!(
        response(&restored)
            .hits()
            .expect("historical source")
            .records(),
        snapshot.records()
    );
    assert!((2..=5).contains(&response(&missing).ordinal()));
    assert_paid_memory_continuation(&missing, &corrupt);
    assert_paid_memory_continuation(&corrupt, &restored);
    assert_eq!(
        response(&restored).query_ordinal(),
        response(&restored).ordinal() + 1
    );
    let original_charge = response(&restored).ordinal();
    reader.session.send("stop");
    reader.session.read();
    reader.session.close();
    println!(
        "world_memory_query_current actual_worker=true deleted=missing corrupt=excluded restored=verified original_query_charge={original_charge} original_records=true provider=none"
    );
}
fn assert_paid_memory_continuation(
    previous: &kinetra_protocol::MemoryQueryArchive,
    current: &kinetra_protocol::MemoryQueryArchive,
) {
    let previous = response(previous);
    let current = response(current);
    let paid = current
        .ordinal()
        .checked_sub(previous.ordinal())
        .expect("increasing original charge");
    assert!((1..=4).contains(&paid), "bounded separately paid reads");
    assert_eq!(
        current.request().declaration(),
        previous.request().declaration()
    );
    assert_eq!(current.query_ordinal(), previous.query_ordinal() + paid);
    assert_eq!(
        current.request().query_id().as_u128(),
        previous.request().query_id().as_u128() + u128::from(paid)
    );
}

#[test]
fn actual_worker_memory_queries_reload_current_generation_and_keep_explicit_storage_failure() {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let mut reader = memory_reader(&repository);
    let first = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&first)
            .hits()
            .expect("original snapshot")
            .records()
            .len(),
        1
    );
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    let record = &snapshot.records()[0];
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("trusted tombstone");
    let removed = index.snapshot().expect("complete deletion snapshot");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("independent sole writer");
    store
        .publish(snapshot.generation(), &removed)
        .expect("actual latest publication");
    drop(store);
    let second = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&second)
            .hits()
            .expect("current loaded snapshot")
            .generation(),
        removed.generation()
    );
    assert!(
        response(&second)
            .hits()
            .expect("current tombstone")
            .records()
            .is_empty()
    );
    let path = repository.0.join("memory.archive");
    let bytes = std::fs::read(&path).expect("latest archive");
    std::fs::write(&path, b"actual damaged repository").expect("current corruption");
    let unavailable = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&unavailable).health(),
        kinetra_protocol::AgentMemoryReadHealth::StorageUnavailable
    );
    assert!(response(&unavailable).hits().is_none());
    std::fs::write(&path, bytes).expect("restore original committed bytes");
    reader.session.send("stop");
    reader.session.read();
    reader.session.close();
    assert_eq!(repository.snapshot(), removed);
}

#[test]
fn actual_worker_stop_during_cold_memory_preparation_preserves_original_query_without_motion() {
    let repository = SharedMemory::new();
    // This tests cold-read cancellation, not movement or visit-goal freshness.
    // Seed a real independently registered Task source without a physical action.
    let mut original = task_memory_reader(&repository);
    original.session.send("stop");
    assert!(original.session.read().contains("\"stopped\":true"));
    original.session.close();
    let snapshot = repository.snapshot();
    assert_eq!(snapshot.records().len(), 1);
    assert!(matches!(
        snapshot.records()[0].kind(),
        kinetra_core::MemoryKind::Task(_)
    ));
    assert!(!original.directory.join("step-0.pb").exists());
    let mut reader = cold_memory_reader(&repository);
    reader.session.send("memory task-declaration-v1");
    reader.session.send("stop");
    let mut stop = reader.session.read();
    if stop.contains("memory_query_archive_hex") {
        stop = reader.session.read();
    }
    assert!(stop.contains("\"stopped\":true"));
    assert!(stop.contains("\"stationary\":true"));
    assert!(stop.contains("\"steps\":0"));
    reader.session.close();
    let query = kinetra_protocol::MemoryQueryArchive::read_from(
        &mut std::fs::File::open(reader.directory.join("memory-query-2.pb"))
            .expect("original stopped query record"),
    )
    .expect("cold original query");
    assert_ne!(
        query.outcome().request().declaration().identity(),
        snapshot.records()[0].sources()[0].task()
    );
    if let kinetra_protocol::MemoryQueryOutcome::Rejected(rejection) = query.outcome() {
        assert_eq!(rejection.charge(), Some((1, 2)));
    }
    assert!(!reader.directory.join("step-0.pb").exists());
    assert_eq!(repository.snapshot(), snapshot);
    if let Some(target) = std::env::var_os("KINETRA_MEMORY_STOP_SEED_EVIDENCE") {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let target = std::path::PathBuf::from(target);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&target)
            .expect("exclusive evidence directory");
        let registered = warehouse_path(&repository, &snapshot.records()[0].sources()[0], "task");
        for (name, source) in [
            ("memory.archive", repository.0.join("memory.archive")),
            ("registered-task.pb", registered),
            ("producer-origin.pb", original.directory.join("origin.pb")),
            ("reader-origin.pb", reader.directory.join("origin.pb")),
            (
                "memory-query.pb",
                reader.directory.join("memory-query-2.pb"),
            ),
        ] {
            let destination = target.join(name);
            std::fs::copy(source, &destination).expect("exact original test evidence");
            std::fs::set_permissions(destination, std::fs::Permissions::from_mode(0o600))
                .expect("private evidence");
        }
        let report = serde_json::json!({"actual_workers":2,"source_kind":"Task","source_generation_without_motion":true,"reader_motions":0,"stop_reply_utf8":stop,"query_literal":"task-declaration-v1","query_charge":1,"query_ordinal":2,"provider":false,"snapshot_records":1,"memory_unchanged":true});
        std::fs::write(target.join("result.json"), report.to_string())
            .expect("controlled stop evidence");
    }
    println!(
        "world_memory_query_stop actual_worker=true seed=registered_task_declaration seed_motions=0 cold_preparation=true actual_stop=true stationary=true original_query_cold_reopened=true query_charge=1 motions=0 provider=none"
    );
}
#[test]
fn actual_worker_memory_cache_rechecks_all_current_binding_origin_and_world_files() {
    let repository = SharedMemory::new();
    let foreign_repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let mut foreign = recorded_into(&foreign_repository);
    foreign.session.close();
    let snapshot = repository.snapshot();
    let foreign_snapshot = foreign_repository.snapshot();
    let own = &snapshot.records()[0].sources()[0];
    let other = &foreign_snapshot.records()[0].sources()[0];
    assert_ne!(own.task(), other.task());
    let mut reader = memory_reader(&repository);
    for kind in ["binding", "origin", "world"] {
        let path = warehouse_path(&repository, own, kind);
        let bytes = std::fs::read(&path).expect("original full source");
        let changed = std::fs::read(warehouse_path(&foreign_repository, other, kind))
            .expect("valid independent foreign source");
        std::fs::write(&path, changed).expect("actual foreign substitution");
        let rejected = delivered_memory_query(&mut reader, "World");
        assert_eq!(response(&rejected).exclusions().source_corrupt, 1);
        assert!(
            response(&rejected)
                .hits()
                .expect("loaded repository")
                .records()
                .is_empty()
        );
        std::fs::write(&path, bytes).expect("original exact restoration");
        let restored = delivered_memory_query(&mut reader, "World");
        assert_eq!(
            response(&restored)
                .hits()
                .expect("historical records")
                .records(),
            snapshot.records()
        );
    }
    reader.session.send("stop");
    reader.session.read();
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
}

#[test]
fn actual_worker_memory_query_excludes_expired_records_and_rejects_foreign_repository_scope() {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let record = &snapshot.records()[0];
    let tags: Vec<_> = record.tags().iter().map(AsRef::as_ref).collect();
    let retention = kinetra_core::MemoryRetention::new(
        record.retention().anchor(),
        record
            .retention()
            .anchor()
            .checked_add(Duration::from_nanos(1))
            .expect("finite expired window"),
    )
    .expect("retention");
    let expired = kinetra_core::MemoryRecord::new(
        record.id(),
        record.revision(),
        record.scope(),
        record.kind(),
        record.created_at(),
        retention,
        record.evidence(),
        record.conditions(),
        record.body(),
        &tags,
        record.sources(),
    )
    .expect("original historical identity with expired retention");
    let expired_snapshot =
        kinetra_core::MemorySnapshot::new(snapshot.scope(), snapshot.generation(), &[expired], &[])
            .expect("complete retained metadata");
    let path = repository.0.join("memory.archive");
    let bytes = std::fs::read(&path).expect("original repository");
    std::fs::write(
        &path,
        kinetra_protocol::MemoryArchive::new(expired_snapshot)
            .encode()
            .expect("canonical expired archive"),
    )
    .expect("trusted retention setup");
    let mut reader = cold_memory_reader(&repository);
    let result = delivered_memory_query(&mut reader, "World");
    assert_eq!(response(&result).exclusions().expired, 1);
    assert!(
        response(&result)
            .hits()
            .expect("loaded archive")
            .records()
            .is_empty()
    );
    let foreign_scope = kinetra_core::MemoryScope::new(
        snapshot.scope().principal(),
        kinetra_core::RobotId::new(78).expect("foreign robot"),
    )
    .expect("foreign scope");
    let foreign = kinetra_core::MemorySnapshot::new(foreign_scope, snapshot.generation(), &[], &[])
        .expect("valid foreign repository");
    std::fs::write(
        &path,
        kinetra_protocol::MemoryArchive::new(foreign)
            .encode()
            .expect("valid foreign archive"),
    )
    .expect("actual foreign replacement");
    let result = delivered_memory_query(&mut reader, "World");
    assert_eq!(
        response(&result).health(),
        kinetra_protocol::AgentMemoryReadHealth::StorageUnavailable
    );
    assert!(response(&result).hits().is_none());
    std::fs::write(&path, bytes).expect("restore original complete repository");
    reader.session.send("stop");
    reader.session.read();
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
}

#[test]
fn actual_worker_memory_query_during_motion_uses_original_controlled_stop_without_query_io() {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let mut reader = cold_memory_reader(&repository);
    let root = reader.prefix(0).origin().clone();
    reader
        .session
        .send("invoke 00000000000000000000000000000004 1");
    reader.session.send("memory World");
    let result = reader.session.read();
    assert!(result.contains("\"verified\":false"));
    assert!(result.contains("\"stationary\":true"));
    assert!(result.contains("\"stopped\":true"));
    reader.session.close_with_status(false);
    let close = kinetra_protocol::TaskSessionCloseRecord::read_from(
        &mut std::fs::File::open(reader.directory.join("session-close.pb"))
            .expect("original close"),
        &root,
    )
    .expect("original physical close");
    assert_eq!(close.child_count(), 1);
    assert!(!reader.directory.join("memory-query-3.pb").exists());
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--brain-sim-replay")
        .arg(reader.directory.join("origin.pb"))
        .arg(&reader.directory)
        .output()
        .expect("independent original physical replay");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .expect("replay report")
            .contains("task_goal_verified=false")
    );
    assert_eq!(repository.snapshot(), snapshot);
    println!(
        "world_memory_query_control actual_worker=true rejected_during_motion=true actual_stop=true stationary=true original_stop_replayed=true query_io=false provider=none"
    );
}

#[path = "brain_context_memory.rs"]
mod context_memory;

#[path = "brain_memory_correction.rs"]
mod correction;

#[path = "brain_task_progress_publication.rs"]
mod progress_publication;

#[path = "brain_knowledge_memory.rs"]
mod knowledge;

#[path = "brain_stopped_memory.rs"]
mod stopped;
