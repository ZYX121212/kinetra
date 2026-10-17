//! Actual learning Worker plus controlled normalized model callbacks; no provider or motion.
use super::*;
use kinetra_core::{MemoryRevision, MemoryScope, MemorySnapshot, RobotId, TaskBudgetContract};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    process::Stdio,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};
const EPISODE: &[u8] = include_bytes!("../../kinetra-agent/tests/memory_stopped_episode.pb");
const ASSOCIATION: &[u8] =
    include_bytes!("../../kinetra-worker/tests/fixtures/stopped_independent_binding.pb");
#[path = "brain_record_learning_memory_process.rs"]
mod process;
use crate::brain_record::profile::Mode;
use process::{Worker, private, repository};
async fn fixture(binding: &LearningMemoryBinding) -> Fixture {
    fixture_version(binding, Mode::LearningMemory).await
}
async fn fixture_version(binding: &LearningMemoryBinding, mode: Mode) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-memory-model-{nonce}"));
    let clock = ClockId::new(nonce).expect("clock");
    let task = binding.original().identity();
    let scope = BrainRecordScope::new(task.id(), task.session()).expect("scope");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(30);
    let context = "Controlled actual learning Worker history consumption, no real provider or physical execution.";
    let tools = AllowedTools::new(&[
        ToolKind::DiscoverCapabilities,
        ToolKind::ReadMemory,
        ToolKind::SearchReferences,
        ToolKind::CancelTask,
    ])
    .expect("tools");
    let conversation = BrainConversation::for_learning_memory_task(
        config.clone(),
        binding,
        context,
        tools,
        deadline,
    )
    .expect("explicit Memory profile");
    let journal = match mode {
        Mode::LearningMemoryCompact => {
            BrainCallJournal::create_learning_memory_compact(
                scope, clock, &config, context, deadline, &directory,
            )
            .await
        }
        _ => {
            BrainCallJournal::create_learning_memory(
                scope, clock, &config, context, deadline, &directory,
            )
            .await
        }
    }
    .expect("original root");
    Fixture {
        directory,
        scope,
        clock,
        conversation,
        journal,
    }
}
async fn proposal(
    f: &mut Fixture,
    worker: &mut Worker,
    tool: ToolKind,
    args: serde_json::Value,
    index: usize,
) -> ModelTurn {
    let charge: serde_json::Value = serde_json::from_str(
        &worker
            .call(kinetra_protocol::LearningSimCommand::Model)
            .await,
    )
    .expect("charge");
    assert_eq!(charge["reserved"], "model");
    f.conversation.offer_tools(&[tool]).expect("one tool");
    let mut response = Fixture::response(&format!("learning-memory-response-{index}"));
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: format!("learning-memory-call-{index}"),
        name: tool.name().into(),
        raw_arguments: Some(args.to_string()),
        arguments: args,
        metadata: BTreeMap::new(),
    })];
    crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async move {
        Ok(response)
    })
    .await
    .expect("controlled normalized model callback")
}
async fn feedback(f: &mut Fixture, turn: &ModelTurn, text: &str) {
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("tool").call_id(),
            text,
        )
        .await
        .expect("original feedback and actual conversation commit");
}
#[test]
fn learning_memory_model_actual_worker_feedback_reaches_next_normalized_request_and_closed_replay()
{
    actual_worker_joint(Mode::LearningMemory, Mode::LearningMemory);
}
#[test]
fn compact_learning_memory_actual_worker_feedback_preserves_source_and_next_request_association() {
    actual_worker_joint(Mode::LearningMemoryCompact, Mode::LearningMemoryCompact);
}
#[test]
fn compact_learning_memory_refuses_original_projection_under_compact_root() {
    actual_worker_joint(Mode::LearningMemoryCompact, Mode::LearningMemory);
}
fn actual_worker_joint(mode: Mode, projection: Mode) {
    run(async {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let repo = std::env::temp_dir().join(format!("kinetra-learning-model-warehouse-{nonce}"));
        repository(&repo).await;
        let repo = repo.canonicalize().expect("canonical");
        let mut worker = Worker::open(&repo).await;
        let mut binding = LearningMemoryBinding::from_bootstrap(
            &worker.bootstrap,
            RobotId::new(77).expect("robot"),
        )
        .expect("real original goal");
        let original = binding.original().clone();
        let scope = binding.scope();
        let mut f = fixture_version(&binding, mode).await;
        let (raw, projected) = read_history(&mut f, &mut worker, &mut binding, projection).await;
        let next = proposal(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"controlled fixture, no retrieval"}),
            3,
        )
        .await;
        feedback(
            &mut f,
            &next,
            "{\"actual_retrieval\":false,\"fixture_only\":true}",
        )
        .await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed original producer");
        let history = BrainClosedHistory::read_from(
            &f.read("root.json"),
            &f.read("close.json"),
            &f.directory,
            f.scope,
            f.clock,
        )
        .expect("closed history");
        if mode != projection {
            assert!(
                history
                    .verify_learning_memory_feedback(&original, scope, &raw)
                    .is_err()
            );
            stop(&mut worker).await;
            std::fs::remove_dir_all(repo).expect("fixture cleanup");
            println!(
                "learning_memory_compact_version_fault closed_v2_root=true original_v1_projection=refused provider=none motions=0"
            );
            return;
        }
        assert_eq!(
            history
                .verify_learning_memory_feedback(&original, scope, &raw)
                .expect("full next-call association"),
            2
        );
        rejections(&history, &original, scope, &raw);
        save(
            &f,
            &repo,
            &worker.bootstrap,
            &raw,
            &projected,
            if mode == Mode::LearningMemoryCompact {
                "KINETRA_LEARNING_MEMORY_COMPACT_EVIDENCE"
            } else {
                "KINETRA_LEARNING_MEMORY_MODEL_EVIDENCE"
            },
        );
        stop(&mut worker).await;
        std::fs::remove_dir_all(repo).expect("fixture cleanup");
        if mode == Mode::LearningMemoryCompact {
            println!(
                "learning_memory_compact_joint actual_learning_worker=true original_wire=true next_request_contains_compact_history=true closed_v2_replay=true missing_extra_substituted=refused provider=none motions=0"
            );
        } else {
            println!(
                "learning_memory_model_joint actual_learning_worker=true normalized_model_fixture=true original_dance_goal=true complete_worker_receipt=true original_model_query_charges=true next_model_request_contains_history=true accepted_next_response=true closed_source_association=true missing_extra_substituted=refused real_provider=false physical_execution=false"
            );
        }
    });
}
async fn read_history(
    f: &mut Fixture,
    worker: &mut Worker,
    binding: &mut LearningMemoryBinding,
    projection: Mode,
) -> (Vec<String>, String) {
    let first = proposal(f, worker, ToolKind::DiscoverCapabilities, json!({}), 0).await;
    let body = worker
        .call(kinetra_protocol::LearningSimCommand::Body)
        .await;
    feedback(f, &first, &body).await;
    let terms = kinetra_core::MemorySearchTerms::new("stopped-motion-v1").expect("terms");
    let mut replies = Vec::new();
    let mut last_projection = String::new();
    // Both reads consume the original ledger. A first cold-read expiry remains feedback;
    // only the second, independently admitted read must provide the positive snapshot.
    for index in 1..=2 {
        let turn = proposal(
            f,
            worker,
            ToolKind::ReadMemory,
            json!({"query":"stopped-motion-v1"}),
            index,
        )
        .await;
        let raw = worker
            .call(kinetra_protocol::LearningSimCommand::Memory {
                query: "stopped-motion-v1".into(),
            })
            .await;
        let projected = match projection {
            Mode::LearningMemoryCompact => binding.project_compact(&raw, &terms),
            _ => binding.project(&raw, &terms),
        }
        .expect("independent full Worker receipt");
        if index == 2 {
            require_projection(&projected);
        } else {
            let data: serde_json::Value = serde_json::from_str(&projected).expect("projection");
            assert!(matches!(
                data["learning_memory"]["receipt"]["health"].as_str(),
                Some("Available" | "Expired")
            ));
        }
        feedback(f, &turn, &projected).await;
        replies.push(raw);
        last_projection = projected;
    }
    (replies, last_projection)
}

fn save(
    f: &Fixture,
    repo: &std::path::Path,
    bootstrap: &str,
    raw: &[String],
    projected: &str,
    environment: &str,
) {
    let bootstrap_value: serde_json::Value =
        serde_json::from_str(bootstrap).expect("original bootstrap");
    for reply in raw {
        let response: serde_json::Value = serde_json::from_str(reply).expect("actual wire");
        let captured = PathBuf::from(
            bootstrap_value["evidence_directory"]
                .as_str()
                .expect("source path"),
        )
        .join(format!(
            "memory-read-{}-wire.json",
            response["memory_ordinal"].as_u64().expect("ordinal")
        ));
        assert_eq!(
            std::fs::read_to_string(captured).expect("producer original wire"),
            format!("{reply}\n")
        );
    }
    let Some(path) = std::env::var_os(environment) else {
        return;
    };
    let path = PathBuf::from(path);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("evidence");
    let model = path.join("model");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&model)
        .expect("model sources");
    for entry in std::fs::read_dir(&f.directory).expect("model files") {
        let entry = entry.expect("entry");
        std::fs::copy(entry.path(), model.join(entry.file_name())).expect("original model bytes");
    }
    let replies = path.join("replies");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&replies)
        .expect("reply extent");
    for (index, reply) in raw.iter().enumerate() {
        private(
            &replies.join(format!("memory-{index}.json")),
            reply.as_bytes(),
        );
    }
    private(&path.join("bootstrap.json"), bootstrap.as_bytes());
    private(&path.join("projection.json"), projected.as_bytes());
    let b: serde_json::Value = serde_json::from_str(bootstrap).expect("bootstrap");
    let worker = path.join("worker");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&worker)
        .expect("worker sources");
    for entry in std::fs::read_dir(b["evidence_directory"].as_str().expect("source"))
        .expect("actual source files")
    {
        let entry = entry.expect("entry");
        std::fs::copy(entry.path(), worker.join(entry.file_name()))
            .expect("original learning bytes");
    }
    let warehouse = path.join("warehouse");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&warehouse)
        .expect("registered sources");
    for entry in std::fs::read_dir(repo).expect("warehouse") {
        let entry = entry.expect("entry");
        if entry.file_type().expect("type").is_file() {
            std::fs::copy(entry.path(), warehouse.join(entry.file_name())).expect("original bytes");
        }
    }
    private(&path.join("binding.json"),&serde_json::to_vec(&json!({"task":format!("{:032x}",f.scope.task_id().as_u128()),"session":format!("{:032x}",f.scope.session_id().as_u128()),"recorder_clock":format!("{:032x}",f.clock.get()),"robot":format!("{:032x}",77),"normalized_fixture":true,"real_provider":false,"new_motion":0})).expect("binding"));
}
#[test]
fn learning_memory_profile_preserves_old_tool_limits_and_rejects_navigation_before_provider() {
    let bootstrap = include_str!("learning_memory_bootstrap.json");
    let binding =
        LearningMemoryBinding::from_bootstrap(bootstrap, RobotId::new(77).expect("robot"))
            .expect("fixture");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(5);
    for tool in [
        ToolKind::ReadContext,
        ToolKind::ReadState,
        ToolKind::InvokeSkill,
        ToolKind::ReadProgress,
    ] {
        assert!(
            BrainConversation::for_learning_memory_task(
                config.clone(),
                &binding,
                "scope fixture",
                AllowedTools::new(&[tool]).expect("tools"),
                deadline
            )
            .is_err()
        );
    }
    assert!(
        BrainConversation::for_learning(
            config.clone(),
            "old profile",
            AllowedTools::new(&[ToolKind::ReadMemory]).expect("tools"),
            deadline
        )
        .is_err()
    );
    assert!(
        BrainConversation::for_learning(
            config,
            "old profile",
            AllowedTools::new(&[ToolKind::ReadContext]).expect("tools"),
            deadline
        )
        .is_err()
    );
}

fn rejections(
    history: &BrainClosedHistory,
    original: &kinetra_core::DanceTaskDeclaration,
    scope: MemoryScope,
    raw: &[String],
) {
    assert!(
        history
            .verify_learning_memory_feedback(original, scope, &[])
            .is_err()
    );
    let mut extra = raw.to_vec();
    extra.push(raw[0].clone());
    assert!(
        history
            .verify_learning_memory_feedback(original, scope, &extra)
            .is_err()
    );
    for field in ["charge", "query"] {
        let mut changed: serde_json::Value = serde_json::from_str(&raw[1]).expect("wire");
        if field == "charge" {
            changed["status"]["model_calls"] = json!(1);
        } else {
            changed["query_id"] = json!(format!("{:032x}", 9));
        }
        let mut altered = raw.to_vec();
        altered[1] = changed.to_string();
        assert!(
            history
                .verify_learning_memory_feedback(original, scope, &altered)
                .is_err()
        );
    }
}

async fn stop(worker: &mut Worker) {
    let stopped: serde_json::Value = serde_json::from_str(
        &worker
            .call(kinetra_protocol::LearningSimCommand::Stop)
            .await,
    )
    .expect("stop");
    assert_eq!(stopped["stationary"], true);
    assert_eq!(stopped["task_completed"], false);
    assert!(worker.child.wait().await.expect("reaped").success());
}

#[test]
fn learning_memory_saved_receipt_without_next_normalized_request_is_not_model_consumption() {
    run(async {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let repo = std::env::temp_dir().join(format!("kinetra-learning-prefix-warehouse-{nonce}"));
        repository(&repo).await;
        let repo = repo.canonicalize().expect("canonical");
        let mut worker = Worker::open(&repo).await;
        let mut binding = LearningMemoryBinding::from_bootstrap(
            &worker.bootstrap,
            RobotId::new(77).expect("robot"),
        )
        .expect("binding");
        let mut f = fixture(&binding).await;
        let first = proposal(
            &mut f,
            &mut worker,
            ToolKind::DiscoverCapabilities,
            json!({}),
            0,
        )
        .await;
        let body = worker
            .call(kinetra_protocol::LearningSimCommand::Body)
            .await;
        feedback(&mut f, &first, &body).await;
        let memory = proposal(
            &mut f,
            &mut worker,
            ToolKind::ReadMemory,
            json!({"query":"stopped-motion-v1"}),
            1,
        )
        .await;
        let raw = worker
            .call(kinetra_protocol::LearningSimCommand::Memory {
                query: "stopped-motion-v1".into(),
            })
            .await;
        let projected = binding
            .project(
                &raw,
                &kinetra_core::MemorySearchTerms::new("stopped-motion-v1").expect("terms"),
            )
            .expect("actual original receipt");
        feedback(&mut f, &memory, &projected).await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("producer deliberately ends before next call");
        let history = BrainClosedHistory::read_from(
            &f.read("root.json"),
            &f.read("close.json"),
            &f.directory,
            f.scope,
            f.clock,
        )
        .expect("closed prefix");
        assert_eq!(
            history
                .verify()
                .expect("valid preparation/commit history")
                .admissions(),
            2
        );
        assert!(
            history
                .verify_learning_memory_feedback(
                    binding.original(),
                    binding.scope(),
                    std::slice::from_ref(&raw)
                )
                .is_err()
        );
        save(
            &f,
            &repo,
            &worker.bootstrap,
            std::slice::from_ref(&raw),
            &projected,
            "KINETRA_LEARNING_MEMORY_PREFIX_EVIDENCE",
        );
        stop(&mut worker).await;
        std::fs::remove_dir_all(repo).expect("cleanup");
        println!(
            "learning_memory_prefix actual_learning_worker=true original_receipt_saved=true feedback_committed=true closed_history=true next_request_absent=true model_consumption=refused provider=none physical_execution=false"
        );
    });
}

fn require_projection(projected: &str) {
    let data: serde_json::Value = serde_json::from_str(projected).expect("projection");
    assert_eq!(
        data["learning_memory"]["snapshot"]["records"][0]["evidence"],
        3
    );
    assert_eq!(data["learning_memory"]["receipt"]["query_ordinal"], 3);
}
