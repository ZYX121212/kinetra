//! Actual Worker Context recaptures a previously delivered query's current warehouse/source.
use super::*;
use kinetra_core::{
    ContextMemoryEntry, ContextMemoryExclusion, ContextMemoryHealth, ContextRobotState,
    ContextTemporalStatus,
};
use kinetra_protocol::{ContextQueryArchive, ContextQueryOutcome};
use std::os::unix::fs::PermissionsExt;
pub(super) fn context(recording: &mut Recorded) -> ContextQueryArchive {
    recording.session.send("context");
    let body: serde_json::Value =
        serde_json::from_str(&recording.session.read()).expect("actual complete context response");
    assert_eq!(body["historical_record"], true);
    assert_eq!(body["execution_authority"], false);
    let hex = body["context_query_archive_hex"]
        .as_str()
        .expect("whole record");
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
        .collect::<Vec<_>>();
    ContextQueryArchive::read_from(&mut bytes.as_slice()).expect("strict original context")
}
pub(super) fn packet(archive: &ContextQueryArchive) -> &kinetra_core::ContextPacket {
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("actual Context response: {:?}", archive.outcome());
    };
    response.archive().recorded_packet()
}
fn assert_current_packet(packet: &kinetra_core::ContextPacket) {
    assert_eq!(
        packet.robot_temporal(),
        Some(ContextTemporalStatus::Current)
    );
    assert!(
        matches!(packet.robot(),Some(ContextRobotState::Motion(state)) if state.state().velocity().is_stationary())
    );
    assert!(!packet.world().is_empty());
    assert!(!packet.capabilities().is_empty());
}
#[test]
fn actual_worker_context_memory_retains_delivered_query_and_rechecks_deleted_corrupt_restored_sources()
 {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    drop(original);
    let source = snapshot.records()[0].sources()[0];
    let path = warehouse_path(&repository, &source, "world");
    let bytes = std::fs::read(&path).expect("registered original source");
    let mut reader = memory_reader(&repository);
    let query = delivered_memory_query(&mut reader, "World");
    let original_response = response(&query);
    let query_bytes = query.encode().expect("whole original query");
    let query_digest = kinetra_protocol::MemoryQueryArchive::decode_with_digest(&query_bytes)
        .expect("whole digest")
        .1;
    let first = context(&mut reader);
    let first_packet = packet(&first);
    assert_eq!(
        first_packet.memory().health(),
        ContextMemoryHealth::Available
    );
    assert!(
        matches!(first_packet.memory().entries(),[ContextMemoryEntry::Historical {record, ..}] if **record==snapshot.records()[0])
    );
    assert_original_memory_binding(first_packet, original_response, query_digest, source.task());
    assert_eq!(
        first_packet.original(),
        original_response.request().declaration()
    );
    assert_eq!(
        first_packet.progress().usage().queries,
        original_response.query_ordinal() + 1
    );
    assert_eq!(
        first_packet.progress().usage().memory_queries,
        original_response.ordinal()
    );
    assert_eq!(first_packet.progress().usage().motions, 0);
    assert_current_packet(first_packet);
    let cold = ContextQueryArchive::read_from(
        &mut std::fs::File::open(original_context_path(&reader, &first))
            .expect("independent original context"),
    )
    .expect("cold complete context");
    assert_eq!(cold, first);
    std::fs::remove_file(&path).expect("current deletion");
    let missing = context(&mut reader);
    assert!(matches!(
        packet(&missing).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::SourceMissing,
            ..
        }]
    ));
    std::fs::write(&path, b"current corrupt source").expect("current corruption");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("private");
    let corrupt = context(&mut reader);
    assert!(matches!(
        packet(&corrupt).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::SourceCorrupt,
            ..
        }]
    ));
    std::fs::write(&path, &bytes).expect("restore original bytes");
    let restored = context(&mut reader);
    assert!(
        matches!(packet(&restored).memory().entries(),[ContextMemoryEntry::Historical {record,..}] if **record==snapshot.records()[0])
    );
    for archive in [&missing, &corrupt, &restored] {
        assert_eq!(
            packet(archive)
                .memory()
                .reference()
                .expect("same original query")
                .digest(),
            query_digest
        );
        assert_eq!(
            packet(archive).memory().queried_at(),
            Some(original_response.completed_at())
        );
        assert_eq!(
            packet(archive).progress().usage().memory_queries,
            original_response.ordinal()
        );
        assert_eq!(packet(archive).progress().usage().motions, 0);
    }
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    assert_eq!(repository.snapshot(), snapshot);
    println!(
        "context_memory_live actual_workers=2 delivered_original_query=true independent_current_capture=true current_robot_world_capability=true deleted=missing corrupt=excluded restored=original original_memory_charge_retained=true motions=0 provider=none"
    );
}
#[test]
fn actual_worker_context_memory_rechecks_durable_tombstone_and_storage_loss_without_requerying() {
    let repository = SharedMemory::new();
    let mut original = recorded_into(&repository);
    original.session.close();
    let snapshot = repository.snapshot();
    let mut reader = cold_memory_reader(&repository);
    let query = bounded_delivered_history(&mut reader);
    let original_memory_charge = response(&query).ordinal();
    assert_eq!(
        response(&query).hits().expect("original history").records(),
        snapshot.records()
    );
    let record = &snapshot.records()[0];
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("trusted deletion");
    let deleted = index.snapshot().expect("current tombstone");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("single writer");
    store
        .publish(snapshot.generation(), &deleted)
        .expect("actual durable tombstone");
    drop(store);
    let removed = context(&mut reader);
    assert_eq!(
        packet(&removed).progress().usage().memory_queries,
        original_memory_charge
    );
    assert!(matches!(
        packet(&removed).memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::WithdrawnOrChanged,
            ..
        }]
    ));
    let path = repository.0.join("memory.archive");
    let current_bytes = std::fs::read(&path).expect("tombstone original");
    std::fs::remove_file(&path).expect("current store unavailable");
    let missing = context(&mut reader);
    assert_eq!(
        packet(&missing).memory().health(),
        ContextMemoryHealth::Unavailable(kinetra_core::ContextMemoryUnavailable::Storage)
    );
    assert_eq!(
        packet(&missing).memory().queried_at(),
        Some(response(&query).completed_at())
    );
    assert!(packet(&missing).memory().entries().is_empty());
    assert_eq!(
        packet(&missing).progress().usage().memory_queries,
        original_memory_charge
    );
    std::fs::write(&path, &current_bytes).expect("restore tombstone for reader shutdown");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("restore private archive permission");
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    println!(
        "context_memory_current actual_worker=true durable_tombstone=excluded storage_loss=unavailable original_query_retained=true memory_recharged=false provider=none"
    );
}

#[test]
fn actual_worker_context_memory_stop_retains_original_query_during_new_cold_source_capture() {
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let mut reader = memory_reader(&repository);
    let query = delivered_memory_query(&mut reader, "World");
    let context_input = u16::try_from(response(&query).request().query_id().as_u128())
        .expect("next original input");
    let context_charge = response(&query).query_ordinal() + 1;
    let before = repository.snapshot();
    assert_eq!(
        response(&query).hits().expect("original history").records(),
        before.records()
    );
    // A newly registered independent source is absent from B's previous read/cache.
    let mut c = recorded_into(&repository);
    c.session.close();
    let current = repository.snapshot();
    assert_eq!(current.records().len(), 2);
    reader.session.send("context");
    reader.session.send("stop");
    let mut stopped = reader.session.read();
    if stopped.contains("context_query_archive_hex") {
        stopped = reader.session.read();
    }
    assert!(stopped.contains("\"stopped\":true"));
    assert!(stopped.contains("\"stationary\":true"));
    assert!(stopped.contains("\"steps\":0"));
    reader.session.close();
    let cold = ContextQueryArchive::read_from(
        &mut std::fs::File::open(
            reader
                .directory
                .join(format!("context-query-{context_input}.pb")),
        )
        .expect("original charged context retained"),
    )
    .expect("strict cold context query");
    assert_eq!(
        cold.outcome().request().declaration(),
        response(&query).request().declaration()
    );
    match cold.outcome() {
        ContextQueryOutcome::Rejected(rejected) => {
            assert_eq!(rejected.ordinal(), Some(context_charge));
            assert!(matches!(
                rejected.code(),
                kinetra_protocol::AgentContextRejectionCode::Closed
                    | kinetra_protocol::AgentContextRejectionCode::Expired
            ));
        }
        ContextQueryOutcome::Response(response) => {
            assert_eq!(response.ordinal(), context_charge);
            assert_eq!(
                response
                    .archive()
                    .recorded_packet()
                    .progress()
                    .usage()
                    .memory_queries,
                2
            );
        }
    }
    assert!(!reader.directory.join("step-0.pb").exists());
    assert_eq!(repository.snapshot(), current);
    println!(
        "context_memory_stop actual_worker=true new_independent_cold_source=true actual_stop=true stationary=true original_context_cold_reopened=true motions=0 provider=none"
    );
}

#[path = "brain_context_world_conflict.rs"]
mod world_conflict;

// Reuse the bounded paid-read contract, keeping each original refusal before assertions.
fn bounded_delivered_history(reader: &mut Recorded) -> kinetra_protocol::MemoryQueryArchive {
    delivered_memory_query_observed(reader, "World", capture_current_read)
}
pub(super) fn original_context_path(
    reader: &Recorded,
    archive: &ContextQueryArchive,
) -> std::path::PathBuf {
    let index = archive
        .outcome()
        .request()
        .context_id()
        .get()
        .checked_sub(1)
        .expect("original input index");
    reader.directory.join(format!("context-query-{index}.pb"))
}
fn capture_current_read(reader: &Recorded, query: &kinetra_protocol::MemoryQueryArchive) {
    let Some(root) = std::env::var_os("KINETRA_CONTEXT_MEMORY_CURRENT_EVIDENCE") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    if !root.exists() {
        std::fs::create_dir(&root).expect("new evidence root");
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))
            .expect("private root");
    }
    let index = query.outcome().request().query_id().as_u128();
    let destination = root.join(format!("read-{index}"));
    std::fs::create_dir(&destination).expect("exclusive original read");
    std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(0o700))
        .expect("private");
    for entry in std::fs::read_dir(&reader.directory).expect("original Worker prefix") {
        let entry = entry.expect("entry");
        if entry.file_type().expect("type").is_file() {
            let path = destination.join(entry.file_name());
            std::fs::copy(entry.path(), &path).expect("original prefix bytes");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .expect("private");
        }
    }
    let path = destination.join("delivered-query.pb");
    std::fs::write(&path, query.encode().expect("original delivered receipt")).expect("evidence");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .expect("private receipt");
}

fn assert_original_memory_binding(
    first_packet: &kinetra_core::ContextPacket,
    original_response: &kinetra_protocol::AgentMemoryQueryResponse,
    query_digest: [u8; 32],
    source_task: kinetra_core::TaskIdentity,
) {
    assert_eq!(
        first_packet
            .memory()
            .reference()
            .expect("original query")
            .digest(),
        query_digest
    );
    assert_eq!(
        first_packet.memory().queried_at(),
        Some(original_response.completed_at())
    );
    assert_ne!(first_packet.original().identity(), source_task);
}
