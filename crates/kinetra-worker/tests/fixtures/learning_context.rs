//! Actual local Worker captures; candidates/references are controlled fixtures, not AI learning.
use super::*;
use kinetra_core::{LearningContextPhase, LearningContextSourceKind, TaskBudgetContract};
use kinetra_protocol::{ContextArchiveFreshness, LearningContextArchive};
use std::{
    collections::BTreeMap,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
pub(super) fn query(session: &mut Session) -> (Value, Vec<u8>) {
    let input = session.input.as_mut().expect("original stdin");
    writeln!(
        input,
        "{}",
        encode_learning_sim_command(LearningSimCommand::Context).expect("v3")
    )
    .expect("write");
    input.flush().expect("flush");
    let mut line = String::new();
    session
        .output
        .read_line(&mut line)
        .expect("actual response");
    assert!(line.len() <= kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 1);
    let value: Value = serde_json::from_str(&line).expect("whole reply");
    let ordinal = value["query_ordinal"].as_u64().expect("original charge");
    let original = PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    );
    assert_eq!(
        fs::read(original.join(format!("context-read-{ordinal}-wire.json")))
            .expect("durable before output"),
        line.as_bytes()
    );
    if value["health"] == "Prepared" {
        assert_original_material_bytes(&value, &original);
    }
    (value, line.into_bytes())
}
fn assert_original_material_bytes(wire: &Value, root: &Path) {
    let manifest = wire["source_manifest"]["sources"]
        .as_array()
        .expect("whole source manifest");
    let materials = wire["source_materials"]
        .as_array()
        .expect("bounded materials");
    assert_eq!(materials.len(), manifest.len());
    for material in materials {
        assert_eq!(material["encoding"], "original-json-utf8-v1");
        assert!(
            material.get("document").is_none(),
            "no rounded numeric projection"
        );
        let source = manifest
            .iter()
            .find(|source| source["cause"] == material["cause"])
            .expect("exact original source cause");
        assert_eq!(material["sha256"], source["artifact"]["sha256"]);
        let path = root.join(
            source["artifact"]["file"]
                .as_str()
                .expect("original source"),
        );
        assert_eq!(
            material["document_json"]
                .as_str()
                .expect("original JSON text")
                .as_bytes(),
            fs::read(path).expect("independent original material bytes")
        );
    }
}
pub(super) fn decode(value: &Value) -> LearningContextArchive {
    let text = value["context_archive_hex"]
        .as_str()
        .expect("complete historical archive");
    assert!(text.len() <= 2 * 65536 && text.len() % 2 == 0);
    let bytes = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("canonical hex"))
        .collect::<Vec<_>>();
    let (record, digest) =
        LearningContextArchive::decode_with_digest(&bytes).expect("closed context");
    assert_eq!(json!(digest), value["context_archive_sha256"]);
    assert_eq!(record.freshness(), ContextArchiveFreshness::Historical);
    record
}
fn checked(
    session: &mut Session,
    phase: LearningContextPhase,
    ordinal: u16,
    replies: &mut BTreeMap<String, Vec<u8>>,
    label: &str,
) -> LearningContextArchive {
    let (value, raw) = query(session);
    assert_eq!(value["health"], "Prepared");
    assert_eq!(value["query_ordinal"], ordinal);
    assert_eq!(value["source_contents_verified"], true);
    assert_eq!(value["execution_authority"], false);
    assert_eq!(value["producer_authenticated"], false);
    assert_eq!(value["current_freshness_verified"], false);
    assert_eq!(value["result_delivered"], false);
    let record = decode(&value);
    let p = record.packet();
    assert_eq!(
        format!("{:032x}", p.original().identity().id().as_u128()),
        session.original["task_id"]
    );
    assert_eq!(
        format!("{:032x}", p.original().identity().session().as_u128()),
        session.original["session_id"]
    );
    assert_eq!(p.original().duration(), std::time::Duration::from_secs(8));
    assert_eq!(p.original().minimum_cues(), 3);
    assert_eq!(p.usage().queries, ordinal);
    assert_eq!(format!("{:032x}", p.id().get()), value["context_id"]);
    assert_eq!(p.phase(), phase);
    assert_eq!(p.observation().observed_at(), p.assembled_at());
    assert!(p.observation().state().velocity().is_stationary());
    assert_eq!(
        p.observation().state().pose().x_meters().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        p.observation().state().pose().y_meters().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(p.usage().model_calls, 0);
    replies.insert(format!("{label}.json"), raw);
    record
}
#[test]
fn actual_worker_learning_context_binds_failed_and_passed_trials_and_rejects_changed_child_without_refund()
 {
    let mut session = Session::new();
    let mut replies = BTreeMap::new();
    let initial = checked(
        &mut session,
        LearningContextPhase::Reference,
        1,
        &mut replies,
        "initial",
    );
    assert_eq!(initial.packet().sources().len(), 1);
    assert_eq!(
        initial.packet().memory(),
        kinetra_core::LearningContextMemory::NotConfigured
    );
    let proposal = session.prepare();
    let mut rushed = proposal.clone();
    rushed.cues[0].arrive_ms = 900;
    assert_eq!(
        session.call(LearningSimCommand::Candidate { proposal: rushed })["candidate_accepted"],
        true
    );
    checked(
        &mut session,
        LearningContextPhase::Trial,
        2,
        &mut replies,
        "candidate-one",
    );
    let failed = session.call(LearningSimCommand::Trial { revision: 1 });
    assert_eq!(failed["trial_passed"], false);
    assert_eq!(failed["retry_allowed"], true);
    assert_eq!(
        failed["failed_evidence"]["durable_failed_episodes_replayed"],
        1
    );
    let failed_context = checked(
        &mut session,
        LearningContextPhase::Candidate,
        3,
        &mut replies,
        "failed",
    );
    assert!(
        failed_context
            .packet()
            .sources()
            .iter()
            .any(|s| s.kind() == LearningContextSourceKind::TrialFailed)
    );
    assert_eq!(failed_context.packet().usage().motions, 1);
    assert_eq!(
        session.call(LearningSimCommand::Candidate { proposal })["candidate_accepted"],
        true
    );
    checked(
        &mut session,
        LearningContextPhase::Trial,
        4,
        &mut replies,
        "candidate-two",
    );
    let passed = session.call(LearningSimCommand::Trial { revision: 2 });
    assert_eq!(passed["trial_passed"], true);
    let ready = checked(
        &mut session,
        LearningContextPhase::Execute,
        5,
        &mut replies,
        "passed",
    );
    assert_eq!(ready.packet().sources().len(), 6);
    assert_eq!(ready.packet().usage().motions, 4);
    assert_eq!(ready.packet().usage().trials, 2);
    changed_child(&mut session, &mut replies);
    let restored = checked(
        &mut session,
        LearningContextPhase::Execute,
        7,
        &mut replies,
        "restored",
    );
    assert_eq!(restored.packet().usage().motions, 4);
    assert_eq!(restored.packet().usage().candidates, 2);
    let stop = session.call(LearningSimCommand::Stop);
    assert_eq!(stop["stationary"], true);
    assert_eq!(stop["task_completed"], false);
    assert!(
        session
            .child
            .wait()
            .expect("reaped original worker")
            .success()
    );
    save(&session, &replies, &stop);
    println!(
        "learning_context_worker actual_worker=true original_dance=true source_bytes_pinned=true failed_trial_retained=true passed_trial_revision=2 original_queries=7 original_motions=4 physical_children=4 changed_child=unavailable restored=original no_formal_execution=true provider=none"
    );
}
fn save(session: &Session, replies: &BTreeMap<String, Vec<u8>>, stop: &Value) {
    let Some(path) = std::env::var_os("KINETRA_LEARNING_CONTEXT_WORKER_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    fs::create_dir(&path).expect("exclusive evidence");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("private evidence");
    let worker = path.join("worker");
    fs::create_dir(&worker).expect("original source extent");
    fs::set_permissions(&worker, fs::Permissions::from_mode(0o700)).expect("private sources");
    let original = Path::new(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    );
    for entry in fs::read_dir(original).expect("original files") {
        let entry = entry.expect("entry");
        let output = worker.join(entry.file_name());
        fs::copy(entry.path(), &output).expect("whole original bytes");
        fs::set_permissions(output, fs::Permissions::from_mode(0o600)).expect("private source");
    }
    for (name, bytes) in replies {
        private(&path.join(name), bytes);
    }
    private(
        &path.join("bootstrap.json"),
        &serde_json::to_vec(&session.original).expect("bootstrap"),
    );
    private(
        &path.join("stop.json"),
        &serde_json::to_vec(stop).expect("original stop"),
    );
    private(&path.join("descriptor.json"),&serde_json::to_vec(&json!({"actual_worker_process":true,"controlled_candidate":true,"actual_search":false,"real_provider":false,"actual_physical_hardware":false,"formal_execution":false,"original_queries":7,"original_motions":4,"original_trials":2,"physical_children":4,"source_truth_authenticated":false})).expect("descriptor"));
}
fn private(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("evidence");
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("private");
}
#[test]
fn actual_worker_learning_context_collision_blocks_reply_and_preserves_original_marker() {
    for stage in ["admitted", "wire"] {
        let mut session = Session::new();
        let directory = PathBuf::from(
            session.original["evidence_directory"]
                .as_str()
                .expect("source"),
        );
        let path = directory.join(format!("context-read-1-{stage}.json"));
        let marker = b"original exclusive marker";
        fs::write(&path, marker).expect("collision");
        let input = session.input.as_mut().expect("stdin");
        writeln!(
            input,
            "{}",
            encode_learning_sim_command(LearningSimCommand::Context).expect("v3")
        )
        .expect("write");
        input.flush().expect("flush");
        let mut raw = String::new();
        assert_eq!(session.output.read_line(&mut raw).expect("EOF"), 0);
        assert!(!session.child.wait().expect("reaped").success());
        assert_eq!(fs::read(path).expect("original"), marker);
    }
    println!(
        "learning_context_collision actual_worker=true original_marker_retained=true no_unrecorded_reply=true prepared_not_delivery=true provider=none motions=0"
    );
}

fn changed_child(session: &mut Session, replies: &mut BTreeMap<String, Vec<u8>>) {
    let directory = PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    );
    let path = directory.join("trial-2-cue-0.pb");
    let original = fs::read(&path).expect("original physical child");
    let mut changed = original.clone();
    *changed.last_mut().expect("nonempty") ^= 1;
    fs::write(&path, changed).expect("fault");
    let (refused, raw) = query(session);
    assert_eq!(refused["health"], "SourceUnavailable");
    assert_eq!(refused["query_ordinal"], 6);
    assert!(refused["context_archive_hex"].is_null());
    assert_eq!(refused["status"]["motions"], 4);
    replies.insert("changed-child.json".into(), raw);
    fs::write(&path, &original).expect("restore exact original bytes");
}

#[test]
fn actual_worker_learning_context_disabled_query_is_historical_unavailable_not_healthy_empty() {
    let mut session = Session::new();
    let memory = session.call(LearningSimCommand::Memory {
        query: "history".into(),
    });
    assert_eq!(memory["health"], "Disabled");
    assert_eq!(memory["query_ordinal"], 1);
    let (wire, _) = query(&mut session);
    assert_eq!(wire["health"], "Prepared");
    assert_eq!(wire["memory_configured"], false);
    assert_eq!(wire["memory_current_repository_verified"], false);
    let record = decode(&wire);
    assert_eq!(record.packet().usage().memory_queries, 1);
    assert_eq!(record.packet().usage().queries, 2);
    assert_eq!(
        record.packet().memory(),
        kinetra_core::LearningContextMemory::PreparedHistory
    );
    let material = wire["source_materials"]
        .as_array()
        .expect("materials")
        .iter()
        .find(|v| v["kind"] == "MemoryReply")
        .expect("original refusal");
    let document: Value = serde_json::from_str(
        material["document_json"]
            .as_str()
            .expect("original exact material text"),
    )
    .expect("original JSON");
    let payload: Value =
        serde_json::from_str(document["payload"].as_str().expect("original receipt"))
            .expect("receipt");
    assert_eq!(payload["health"], "Disabled");
    assert!(payload["memory_archive_hex"].is_null());
    assert_eq!(session.call(LearningSimCommand::Stop)["stopped"], true);
}
#[test]
fn actual_worker_learning_context_refuses_inconsistent_phase_without_stopping_or_refunding_query() {
    let mut session = Session::new();
    let rejected = session.call(LearningSimCommand::Candidate {
        proposal: candidate(learning_content_digest("no reference")),
    });
    assert_eq!(rejected["proposal_rejected"], true);
    let (wire, _) = query(&mut session);
    assert_eq!(wire["health"], "SourceUnavailable");
    assert!(wire["context_archive_hex"].is_null());
    assert_eq!(wire["status"]["candidates"], 1);
    assert_eq!(wire["status"]["queries"], 1);
    assert_eq!(wire["status"]["motions"], 0);
    assert_eq!(session.call(LearningSimCommand::Stop)["stopped"], true);
}

#[test]
fn actual_worker_learning_context_parent_eof_keeps_charge_and_records_cancellation_or_original_reply()
 {
    let mut session = Session::new();
    let directory = PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    );
    let input = session.input.as_mut().expect("stdin");
    writeln!(
        input,
        "{}",
        encode_learning_sim_command(LearningSimCommand::Context).expect("v3")
    )
    .expect("write");
    input.flush().expect("flush");
    drop(session.input.take());
    let mut raw = String::new();
    session
        .output
        .read_line(&mut raw)
        .expect("original result or EOF");
    assert!(
        session
            .child
            .wait()
            .expect("reaped original producer")
            .success()
    );
    let admitted: Value = serde_json::from_slice(
        &fs::read(directory.join("context-read-1-admitted.json")).expect("original admission"),
    )
    .expect("JSON");
    assert_eq!(admitted["query_ordinal"], 1);
    assert_eq!(admitted["status"]["motions"], 0);
    let cancelled = directory.join("context-read-1-cancelled.json");
    if cancelled.exists() {
        assert!(raw.is_empty());
        let value: Value =
            serde_json::from_slice(&fs::read(cancelled).expect("original cancel")).expect("JSON");
        assert_eq!(value["health"], "Cancelled");
        assert_eq!(value["status"]["queries"], 1);
        assert_eq!(value["result_delivered"], false);
        assert!(!directory.join("context-read-1.pb").exists());
    } else {
        assert_eq!(
            fs::read(directory.join("context-read-1-wire.json")).expect("original reply"),
            raw.as_bytes()
        );
        let value: Value = serde_json::from_str(&raw).expect("explicit original reply");
        assert_eq!(value["query_ordinal"], 1);
        assert_eq!(value["status"]["motions"], 0);
        assert_eq!(value["execution_authority"], false);
    }
}
