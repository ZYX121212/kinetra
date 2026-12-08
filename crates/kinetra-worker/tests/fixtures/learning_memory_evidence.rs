//! Actual Worker evidence reads against mutable current storage, without model calls.
use super::*;
use kinetra_core::ContextId;
use kinetra_protocol::LearningEvidenceRequest;
struct Selection {
    request: LearningEvidenceRequest,
    original: String,
    context_ordinal: u64,
}
// A cold preparation reply can expire under the original 100ms contract. This
// permits one new, separately charged identical query, never an old-lease renewal.
fn one_fresh_retry(first: Value, mut retry: impl FnMut(&str) -> Value) -> Value {
    if first["health"] != "Expired" {
        return first;
    }
    let text = first["query"].as_str().expect("original query");
    let next = retry(text);
    assert_eq!(next["query"], first["query"]);
    assert_ne!(next["query_id"], first["query_id"]);
    assert_eq!(
        next["query_ordinal"].as_u64(),
        first["query_ordinal"]
            .as_u64()
            .and_then(|n| n.checked_add(1))
    );
    assert_eq!(next["original_limits"], first["original_limits"]);
    let requested = next["requested_at_nanos"]
        .as_u64()
        .expect("fresh request time");
    assert!(
        requested
            >= first["completed_at_nanos"]
                .as_u64()
                .expect("original completion")
    );
    assert_eq!(
        next["deadline_nanos"].as_u64().expect("fresh deadline") - requested,
        first["deadline_nanos"].as_u64().expect("original deadline")
            - first["requested_at_nanos"]
                .as_u64()
                .expect("original request")
    );
    next
}
fn selected(session: &mut Session) -> Selection {
    prepare(session);
    let first = query(session, "stopped-motion-v1");
    let memory = one_fresh_retry(first, |text| query(session, text));
    assert_eq!(hits(&memory).records().len(), 1);
    let (context, _) = super::super::context::query(session);
    assert_eq!(context["health"], "Prepared");
    let sources = context["source_manifest"]["sources"]
        .as_array()
        .expect("sources");
    let slot = sources
        .iter()
        .position(|s| s["kind"] == "MemoryReply")
        .expect("memory");
    let request = LearningEvidenceRequest::new(
        ContextId::new(
            u128::from_str_radix(context["context_id"].as_str().expect("id"), 16).expect("hex"),
        )
        .expect("id"),
        u8::try_from(slot).expect("bounded source"),
        serde_json::from_value(sources[slot]["artifact"]["sha256"].clone()).expect("digest"),
        0,
        4096,
    )
    .expect("selection");
    let material = context["source_materials"]
        .as_array()
        .expect("materials")
        .iter()
        .find(|m| m["kind"] == "MemoryReply")
        .expect("original")["document_json"]
        .as_str()
        .expect("raw")
        .to_owned();
    Selection {
        request,
        original: material,
        context_ordinal: context["status"]["queries"]
            .as_u64()
            .expect("Context ordinal"),
    }
}
fn read(session: &mut Session, request: &LearningEvidenceRequest) -> Value {
    let value = session.call(LearningSimCommand::Evidence {
        request: request.clone(),
    });
    let ordinal = value["query_ordinal"].as_u64().expect("charged");
    let path = Path::new(
        session.original["evidence_directory"]
            .as_str()
            .expect("owner"),
    )
    .join(format!("context-read-{ordinal}-wire.json"));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).expect("persisted before delivery"))
            .expect("wire"),
        value
    );
    assert_eq!(value["memory_current_repository_verified"], false);
    assert_eq!(value["observation_refreshed"], false);
    assert_eq!(value["status"]["motions"], 0);
    value
}
fn assert_read(value: &Value, original: &str) {
    assert_eq!(value["health"], "Prepared");
    let e = &value["evidence"];
    let end = usize::try_from(e["next_offset"].as_u64().expect("end")).expect("bounded end");
    assert_eq!(
        e["content_utf8"].as_str().expect("raw slice"),
        &original[..end]
    );
    let proof = &e["selected_memory_access"];
    assert_eq!(proof["all_original_records_current"], true);
    assert_eq!(proof["historical_record_count"], 1);
    assert_eq!(proof["observation_refreshed"], false);
    assert_eq!(proof["continuing_access_lease"], false);
    assert_eq!(proof["execution_authority"], false);
}
fn assert_refused(value: &Value) {
    assert_eq!(value["health"], "SourceUnavailable");
    assert!(value["evidence"].is_null());
    assert_eq!(value["source_pins_checked"], false);
}
#[test]
fn selected_memory_evidence_recaptures_current_sources_and_refuses_deleted_record() {
    let repository = Repository::new();
    repository.publish();
    let snapshot = repository.snapshot();
    let mut session = Session::with_memory(Some(&repository.0));
    let Selection {
        request,
        original,
        context_ordinal,
    } = selected(&mut session);
    let first = read(&mut session, &request);
    assert_read(&first, &original);
    assert_eq!(first["query_ordinal"], context_ordinal + 1);
    let root = repository.source("stopped-root");
    let bytes = fs::read(&root).expect("source");
    fs::remove_file(&root).expect("withdraw");
    assert_refused(&read(&mut session, &request));
    private(&root, b"controlled source corruption");
    assert_refused(&read(&mut session, &request));
    private(&root, &bytes);
    let restored = read(&mut session, &request);
    assert_read(&restored, &original);
    assert_eq!(
        restored["evidence"]["original_record"],
        first["evidence"]["original_record"]
    );
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    let record = &snapshot.records()[0];
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("operator deletion");
    let removed = index.snapshot().expect("tombstone");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("sole writer");
    store
        .publish(snapshot.generation(), &removed)
        .expect("CAS delete");
    drop(store);
    let refused = read(&mut session, &request);
    assert_refused(&refused);
    assert_eq!(refused["query_ordinal"], context_ordinal + 5);
    assert!(original.contains("payload"));
    assert!(
        root.exists(),
        "original source retained; current deletion is authoritative"
    );
}
#[test]
fn selected_memory_evidence_refuses_changed_record_and_repository_scope() {
    let repository = Repository::new();
    repository.publish();
    let snapshot = repository.snapshot();
    let mut session = Session::with_memory(Some(&repository.0));
    let Selection {
        request, original, ..
    } = selected(&mut session);
    assert_read(&read(&mut session, &request), &original);
    let record = &snapshot.records()[0];
    let changed = kinetra_core::MemoryRecord::new(
        record.id(),
        record.revision().next().expect("next"),
        record.scope(),
        record.kind(),
        record.created_at(),
        record.retention(),
        record.evidence(),
        record.conditions(),
        record.body(),
        &record.tags().iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        record.sources(),
    )
    .expect("controlled version mutation");
    let next = kinetra_core::MemorySnapshot::new(
        snapshot.scope(),
        snapshot.generation().next().expect("next"),
        &[changed],
        &[],
    )
    .expect("snapshot");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("writer");
    store
        .publish(snapshot.generation(), &next)
        .expect("controlled changed snapshot");
    drop(store);
    assert_refused(&read(&mut session, &request));
    let other = kinetra_core::MemoryScope::new(
        snapshot.scope().principal(),
        kinetra_core::RobotId::new(78).expect("robot"),
    )
    .expect("scope");
    let foreign = kinetra_runtime::MemoryIndex::new(other)
        .snapshot()
        .expect("foreign");
    private(
        &repository.0.join("memory.archive"),
        &kinetra_protocol::MemoryArchive::new(foreign)
            .encode()
            .expect("archive"),
    );
    assert_refused(&read(&mut session, &request));
}

#[test]
fn expired_preparation_can_only_request_one_new_paid_query_and_never_repairs_old_expiry() {
    let first: Value = serde_json::from_str(include_str!("learning_memory_evidence_expired.json"))
        .expect("original r53 expired reply");
    assert_eq!(first["health"], "Expired");
    let mut calls = 0;
    let next = one_fresh_retry(first.clone(), |text| {
        calls += 1;
        assert_eq!(text, "stopped-motion-v1");
        let mut reply = first.clone();
        reply["query_id"] = json!(format!(
            "{:032x}",
            u128::from_str_radix(first["query_id"].as_str().expect("id"), 16).expect("hex") + 1
        ));
        // This callback is a receipt-shape fixture, not a forged archive/source.
        reply
            .as_object_mut()
            .expect("reply")
            .remove("memory_query_archive");
        reply["completed_at_nanos"] = json!(352_529_210_u64);
        reply["query_ordinal"] = json!(4);
        reply["requested_at_nanos"] = json!(252_529_209_u64);
        reply["deadline_nanos"] = json!(352_529_209_u64);
        reply
    });
    assert_eq!(calls, 1);
    assert_eq!(
        next["health"], "Expired",
        "another expired query is not retried until success"
    );
    assert_eq!(first["query_ordinal"], 3);
    assert_eq!(first["deadline_nanos"], 211_475_790_u64);
    let mut unavailable = first;
    unavailable["health"] = json!("SourceUnavailable");
    let unchanged = one_fresh_retry(unavailable.clone(), |_| {
        panic!("non-expiry must not trigger a retry")
    });
    assert_eq!(unchanged, unavailable);
}
