//! Actual learning-task reads, with saved source and explicit scope; no model or web call.
use super::*;
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};
const EPISODE: &[u8] = include_bytes!("../../../kinetra-agent/tests/memory_stopped_episode.pb");
const BINDING: &[u8] = include_bytes!("stopped_independent_binding.pb");
const STEM: &str = "6eb62cc2a695ea40a7e536e1ccfb9b801f0796befa71704c79c850d354745913";
struct Repository(PathBuf);
fn private(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("fixture");
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("private");
}
impl Repository {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-learning-memory-{}-{nonce}",
            std::process::id()
        ));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .expect("private warehouse");
        let path = path.canonicalize().expect("canonical");
        let scope = kinetra_protocol::MemoryArchive::decode(BINDING)
            .expect("original association")
            .snapshot()
            .scope();
        let snapshot = kinetra_runtime::MemoryIndex::new(scope)
            .snapshot()
            .expect("empty snapshot");
        drop(
            kinetra_platform::process::MemoryArchiveStore::create(&path, &snapshot)
                .expect("explicit existing warehouse"),
        );
        Self(path)
    }
    fn publish(&self) {
        let input = self.0.join("input");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&input)
            .expect("private independent input");
        private(&input.join("binding.pb"), BINDING);
        private(&input.join("episode.pb"), EPISODE);
        let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--memory-publish-stopped")
            .arg(&self.0)
            .args([
                "00000000000000000000000000000003",
                "0000000000000000000000000000004d",
                "1",
            ])
            .arg(input.join("binding.pb"))
            .arg(input.join("episode.pb"))
            .args([
                "0000000000000000b54eb2377ac8f66a",
                "00000000000018deb54eb2377ac8f66a",
                "000000000438ad25cf21320e86ad02c0",
            ])
            .output()
            .expect("actual publisher");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fn source(&self, suffix: &str) -> PathBuf {
        self.0.join(format!("source-{STEM}.{suffix}.pb"))
    }
    fn snapshot(&self) -> kinetra_core::MemorySnapshot {
        kinetra_protocol::MemoryArchive::decode(
            &fs::read(self.0.join("memory.archive")).expect("current warehouse"),
        )
        .expect("archive")
        .snapshot()
        .clone()
    }
}
impl Drop for Repository {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("learning_memory_failure_repository={}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn query(session: &mut Session, text: &str) -> Value {
    session.call(LearningSimCommand::Memory { query: text.into() })
}
fn hex_bytes(value: &Value) -> Vec<u8> {
    let text = value.as_str().expect("original hex");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}
fn hits(value: &Value) -> kinetra_core::MemorySnapshot {
    assert_eq!(value["health"], "Available");
    assert!(
        serde_json::to_vec(value)
            .expect("bounded actual wire")
            .len()
            <= 16384
    );
    kinetra_protocol::MemoryArchive::decode(&hex_bytes(
        &serde_json::from_str::<Value>(
            value["memory_query_archive"]["payload"]
                .as_str()
                .expect("sealed payload"),
        )
        .expect("receipt")["memory_archive_hex"],
    ))
    .expect("full hits")
    .snapshot()
    .clone()
}
fn prepare(session: &mut Session) -> Value {
    let body = session.call(LearningSimCommand::Body);
    assert_eq!(body["status"]["queries"], 1);
    let first = query(session, "World");
    assert!(first["health"] == "Available" || first["health"] == "Expired");
    body
}
#[test]
fn learning_memory_actual_original_goal_queries_withdraw_sources_and_cold_deleted_history() {
    let repository = Repository::new();
    repository.publish();
    let snapshot = repository.snapshot();
    let mut session = Session::with_memory(Some(&repository.0));
    assert_eq!(session.original["memory_enabled"], true);
    let first_body = prepare(&mut session);
    let original = query(&mut session, "stopped-motion-v1");
    let captured = std::path::Path::new(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    )
    .join("memory-read-2-wire.json");
    assert_eq!(
        serde_json::from_slice::<Value>(
            &fs::read(captured).expect("original wire captured before emission")
        )
        .expect("wire"),
        original
    );
    assert_eq!(hits(&original).records(), snapshot.records());
    assert_eq!(original["query_ordinal"], 3);
    assert_eq!(original["memory_ordinal"], 2);
    assert_eq!(original["task_id"], session.original["task_id"]);
    assert_eq!(original["original_limits"]["queries"], 48);
    assert_eq!(original["status"]["phase"], "Reference");
    assert_eq!(original["status"]["motions"], 0);
    assert_ne!(
        session.original["task_id"],
        "0000000000000000b54eb2377ac8f66a"
    );
    let root = repository.source("stopped-root");
    let bytes = fs::read(&root).expect("original root");
    fs::remove_file(&root).expect("lost root");
    let missing = query(&mut session, "stopped-motion-v1");
    assert!(hits(&missing).records().is_empty());
    assert_eq!(missing["exclusions"]["source_missing"], 1);
    private(&root, b"corrupt original root");
    let corrupt = query(&mut session, "stopped-motion-v1");
    assert!(hits(&corrupt).records().is_empty());
    assert_eq!(corrupt["exclusions"]["source_corrupt"], 1);
    private(&root, &bytes);
    let restored = query(&mut session, "stopped-motion-v1");
    assert_eq!(hits(&restored).records(), snapshot.records());
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    let record = &snapshot.records()[0];
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("explicit delete");
    let removed = index.snapshot().expect("tombstone");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, snapshot.scope())
            .expect("sole writer");
    store
        .publish(snapshot.generation(), &removed)
        .expect("delete CAS");
    drop(store);
    let deleted = query(&mut session, "stopped-motion-v1");
    assert!(hits(&deleted).records().is_empty());
    assert_eq!(deleted["query_ordinal"], 7);
    assert_eq!(deleted["memory_ordinal"], 6);
    let last_body = session.call(LearningSimCommand::Body);
    assert_eq!(last_body["status"]["queries"], 8);
    save(
        &session,
        &repository,
        &snapshot,
        &original,
        &deleted,
        &first_body,
        &last_body,
    );
    assert_eq!(session.call(LearningSimCommand::Stop)["stationary"], true);
    let mut cold = Session::with_memory(Some(&repository.0));
    prepare(&mut cold);
    let result = query(&mut cold, "stopped-motion-v1");
    assert!(hits(&result).records().is_empty());
    assert_eq!(repository.snapshot(), removed);
    println!(
        "learning_memory_actual original_dance_goal=true queries_shared=8 missing_corrupt_restored=true deletion_cold=true original_failure=true no_navigation_substitution=true provider=none motions=0"
    );
}
fn save(
    session: &Session,
    repository: &Repository,
    snapshot: &kinetra_core::MemorySnapshot,
    original: &Value,
    deleted: &Value,
    first_body: &Value,
    last_body: &Value,
) {
    let Some(path) = std::env::var_os("KINETRA_LEARNING_MEMORY_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("evidence");
    let source = Path::new(
        session.original["evidence_directory"]
            .as_str()
            .expect("actual directory"),
    );
    for entry in fs::read_dir(source).expect("actual learning sources") {
        let entry = entry.expect("entry");
        fs::copy(entry.path(), path.join(entry.file_name())).expect("original bytes");
    }
    for suffix in ["binding", "stopped-root", "stopped"] {
        fs::copy(
            repository.source(suffix),
            path.join(format!("source.{suffix}.pb")),
        )
        .expect("registered source");
    }
    private(
        &path.join("initial-memory.pb"),
        &kinetra_protocol::MemoryArchive::new(snapshot.clone())
            .encode()
            .expect("snapshot"),
    );
    private(
        &path.join("deleted-memory.pb"),
        &fs::read(repository.0.join("memory.archive")).expect("deleted snapshot"),
    );
    private(
        &path.join("original-response.json"),
        &serde_json::to_vec(original).expect("response"),
    );
    private(
        &path.join("deleted-response.json"),
        &serde_json::to_vec(deleted).expect("response"),
    );
    for (name, value) in [
        ("body-first-response.json", first_body),
        ("body-last-response.json", last_body),
    ] {
        private(
            &path.join(name),
            &serde_json::to_vec(value).expect("actual body feedback"),
        );
    }
}
#[test]
fn learning_memory_disabled_and_body_reads_share_original_query_exhaustion_without_refund() {
    let mut session = Session::new();
    assert_eq!(session.original["memory_enabled"], false);
    for count in 1..=47 {
        let result = query(&mut session, "stopped-motion-v1");
        assert_eq!(result["health"], "Disabled");
        assert_eq!(result["query_ordinal"], count);
        assert!(result.get("memory_archive_hex").is_none());
    }
    assert_eq!(
        session.call(LearningSimCommand::Body)["status"]["queries"],
        48
    );
    let text = encode_learning_sim_command(LearningSimCommand::Memory {
        query: "history".into(),
    })
    .expect("query");
    let input = session.input.as_mut().expect("input");
    writeln!(input, "{text}").expect("write");
    input.flush().expect("flush");
    let mut line = String::new();
    assert_eq!(session.output.read_line(&mut line).expect("EOF"), 0);
    assert!(!session.child.wait().expect("exit").success());
    println!(
        "learning_memory_budget actual_worker=true disabled_not_empty=true total_queries=48 no_refund=true body_shared=true provider=none motions=0"
    );
}
#[test]
fn learning_memory_startup_refuses_unpaired_foreign_corrupt_or_unsafe_repository() {
    let repository = Repository::new();
    let original = fs::read(repository.0.join("memory.archive")).expect("original");
    let invoke = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--learning-sim-session")
            .args(args)
            .output()
            .expect("actual startup");
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    };
    invoke(&["--memory-repository"]);
    invoke(&[
        "--memory-repository",
        "relative",
        "--context-robot",
        "0000000000000000000000000000004d",
    ]);
    let directory = repository.0.to_str().expect("path");
    invoke(&[
        "--memory-repository",
        directory,
        "--context-robot",
        "0000000000000000000000000000004e",
    ]);
    private(
        &repository.0.join("memory.archive"),
        b"original damaged warehouse",
    );
    invoke(&[
        "--memory-repository",
        directory,
        "--context-robot",
        "0000000000000000000000000000004d",
    ]);
    assert_eq!(
        fs::read(repository.0.join("memory.archive")).expect("unchanged error"),
        b"original damaged warehouse"
    );
    private(&repository.0.join("memory.archive"), &original);
    fs::set_permissions(&repository.0, fs::Permissions::from_mode(0o755)).expect("unsafe");
    invoke(&[
        "--memory-repository",
        directory,
        "--context-robot",
        "0000000000000000000000000000004d",
    ]);
    println!(
        "learning_memory_startup actual_worker=true unpaired=refused relative=refused foreign_scope=refused corrupt=refused unsafe=refused no_empty_repair=true provider=none motions=0"
    );
}

#[test]
fn learning_memory_wire_collision_keeps_original_file_and_never_emits_unrecorded_reply() {
    let mut session = Session::new();
    let source = Path::new(
        session.original["evidence_directory"]
            .as_str()
            .expect("source path"),
    );
    let path = source.join("memory-read-1-wire.json");
    private(&path, b"independent collision marker, not a receipt");
    let text = encode_learning_sim_command(LearningSimCommand::Memory {
        query: "history".into(),
    })
    .expect("command");
    let input = session.input.as_mut().expect("input");
    writeln!(input, "{text}").expect("write");
    input.flush().expect("flush");
    let mut line = String::new();
    assert_eq!(session.output.read_line(&mut line).expect("EOF"), 0);
    assert!(!session.child.wait().expect("exit").success());
    assert_eq!(
        fs::read(path).expect("original retained"),
        b"independent collision marker, not a receipt"
    );
    let completed: Value = serde_json::from_slice(
        &fs::read(source.join("memory-read-1-completed.json")).expect("prepared result"),
    )
    .expect("sealed receipt");
    let receipt: Value =
        serde_json::from_str(completed["payload"].as_str().expect("payload")).expect("receipt");
    assert_eq!(receipt["query_ordinal"], 1);
    assert_eq!(receipt["health"], "Disabled");
    println!(
        "learning_memory_wire_collision actual_worker=true original_marker_retained=true prepared_result_not_delivered=true original_charge=1 no_unrecorded_reply=true provider=none motions=0"
    );
}

#[test]
fn learning_context_memory_keeps_original_prepared_receipt_without_requerying_missing_repository() {
    use kinetra_core::{LearningContextMemory, LearningContextSourceKind};
    let repository = Repository::new();
    repository.publish();
    let mut session = Session::with_memory(Some(&repository.0));
    let (initial, _) = super::context::query(&mut session);
    assert_eq!(initial["health"], "Prepared");
    assert_eq!(initial["query_ordinal"], 1);
    assert_eq!(
        super::context::decode(&initial).packet().memory(),
        LearningContextMemory::NotQueried
    );
    let memory = query(&mut session, "stopped-motion-v1");
    assert!(memory["health"] == "Available" || memory["health"] == "Expired");
    assert_eq!(memory["memory_ordinal"], 1);
    assert_eq!(memory["query_ordinal"], 2);
    let (prepared, _) = super::context::query(&mut session);
    assert_eq!(prepared["health"], "Prepared");
    let record = super::context::decode(&prepared);
    assert_eq!(
        record.packet().memory(),
        LearningContextMemory::PreparedHistory
    );
    assert_eq!(record.packet().usage().memory_queries, 1);
    assert_eq!(record.packet().usage().queries, 3);
    assert!(
        record
            .packet()
            .sources()
            .iter()
            .any(|s| s.kind() == LearningContextSourceKind::MemoryReply)
    );
    let path = repository.0.join("memory.archive");
    let snapshot = fs::read(&path).expect("original repository");
    fs::remove_file(&path).expect("make current repository unavailable");
    let (historical, _) = super::context::query(&mut session);
    assert_eq!(historical["health"], "Prepared");
    assert_eq!(historical["memory_current_repository_verified"], false);
    let kept = super::context::decode(&historical);
    assert_eq!(kept.packet().usage().memory_queries, 1);
    assert_eq!(kept.packet().usage().queries, 4);
    let material = historical["source_materials"]
        .as_array()
        .expect("materials")
        .iter()
        .find(|v| v["kind"] == "MemoryReply")
        .expect("original query");
    assert_eq!(material["encoding"], "original-json-utf8-v1");
    assert!(material.get("document").is_none());
    let original_receipt: Value = serde_json::from_str(
        material["document_json"]
            .as_str()
            .expect("original receipt JSON text"),
    )
    .expect("complete original receipt");
    assert_eq!(original_receipt, memory["memory_query_archive"]);
    private(&path, &snapshot);
    assert_eq!(session.call(LearningSimCommand::Stop)["stopped"], true);
    assert!(session.child.wait().expect("reaped").success());
    save_context_memory(
        &session,
        &repository,
        &initial,
        &memory,
        &prepared,
        &historical,
    );
    println!(
        "learning_context_memory actual_worker=true configured_unqueried=true exact_original_receipt=true current_repository_removed=true historical_not_current=true original_queries=4 memory_queries=1 no_requery=true provider=none motions=0"
    );
}
fn save_context_memory(
    session: &Session,
    repository: &Repository,
    initial: &Value,
    memory: &Value,
    prepared: &Value,
    historical: &Value,
) {
    let Some(path) = std::env::var_os("KINETRA_LEARNING_CONTEXT_MEMORY_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("exclusive evidence");
    let worker = path.join("worker");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&worker)
        .expect("original sources");
    for entry in fs::read_dir(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    )
    .expect("sources")
    {
        let entry = entry.expect("entry");
        let dest = worker.join(entry.file_name());
        fs::copy(entry.path(), &dest).expect("original");
        fs::set_permissions(dest, fs::Permissions::from_mode(0o600)).expect("private");
    }
    let warehouse = path.join("warehouse");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&warehouse)
        .expect("warehouse");
    for entry in fs::read_dir(&repository.0).expect("original warehouse") {
        let entry = entry.expect("entry");
        if entry.file_type().expect("type").is_file() {
            let dest = warehouse.join(entry.file_name());
            fs::copy(entry.path(), &dest).expect("original");
            fs::set_permissions(dest, fs::Permissions::from_mode(0o600)).expect("private");
        }
    }
    for (name, value) in [
        ("bootstrap", &session.original),
        ("initial", initial),
        ("memory", memory),
        ("prepared", prepared),
        ("historical", historical),
    ] {
        private(
            &path.join(format!("{name}.json")),
            &serde_json::to_vec(value).expect("complete result"),
        );
    }
}

#[path = "learning_memory_evidence.rs"]
mod evidence;
