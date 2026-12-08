//! Actual learning Worker replies plus controlled normalized model callbacks.
use super::*;
use kinetra_core::TaskBudgetContract;
use kinetra_protocol::LearningSimCommand;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
#[path = "brain_record_learning_context_process.rs"]
mod process;
use process::Worker;
#[path = "brain_record_learning_context_recovery_tests.rs"]
mod recovery;
#[path = "brain_record_learning_context_window_tests.rs"]
mod window;
async fn fixture(original: &kinetra_core::DanceTaskDeclaration, context_profile: bool) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-context-model-{nonce}"));
    let task = original.identity();
    let scope = BrainRecordScope::new(task.id(), task.session()).expect("original scope");
    let clock = ClockId::new(nonce).expect("clock");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(30);
    let context = "Controlled learning Context consumption; no provider, authority or execution.";
    let tools = AllowedTools::new(&[
        ToolKind::ReadContext,
        ToolKind::ReadMemory,
        ToolKind::DiscoverCapabilities,
    ])
    .expect("read tools");
    let conversation = BrainConversation::for_learning_context_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("explicit Context profile");
    let journal = if context_profile {
        BrainCallJournal::create_learning_context(
            scope, clock, &config, context, deadline, &directory,
        )
        .await
    } else {
        BrainCallJournal::create_learning(scope, clock, &config, context, deadline, &directory)
            .await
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
async fn proposal(f: &mut Fixture, worker: &mut Worker, kind: ToolKind, index: u16) -> ModelTurn {
    let charged: serde_json::Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Model).await)
            .expect("original charge");
    assert_eq!(charged["reserved"], "model");
    f.conversation.offer_tools(&[kind]).expect("one read tool");
    let mut response = Fixture::response(&format!("learning-context-response-{index}"));
    let arguments = if kind == ToolKind::ReadMemory {
        json!({"query":"World"})
    } else {
        json!({})
    };
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: format!("learning-context-call-{index}"),
        name: kind.name().into(),
        raw_arguments: Some(arguments.to_string()),
        arguments,
        metadata: BTreeMap::new(),
    })];
    crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async move {
        Ok(response)
    })
    .await
    .expect("accepted normalized callback")
}
async fn result(f: &mut Fixture, turn: &ModelTurn, raw: &str) {
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("original call").call_id(),
            raw,
        )
        .await
        .expect("confirmed original feedback");
}
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("closed original history")
}
#[test]
fn actual_learning_context_enters_next_accepted_model_request_without_navigation_or_motion() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap)
            .expect("independent original bootstrap");
        let mut f = fixture(&original, true).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 0).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let projected =
            learning_context_tool_feedback(&raw, &original).expect("original prepared source");
        result(&mut f, &turn, &projected).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 1).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        let stopped: serde_json::Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Stop).await).expect("stop");
        assert_eq!(stopped["stopped"], true);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original closure");
        let h = history(&f);
        assert_eq!(
            h.verify_learning_context_feedback(&original, std::slice::from_ref(&raw))
                .expect("next accepted model request"),
            1
        );
        assert!(h.verify_learning_context_feedback(&original, &[]).is_err());
        assert!(
            h.verify_learning_context_feedback(&original, &[raw.clone(), raw.clone()])
                .is_err()
        );
        let mut changed: serde_json::Value = serde_json::from_str(&raw).expect("original wire");
        changed["execution_authority"] = json!(true);
        assert!(
            h.verify_learning_context_feedback(&original, &[changed.to_string()])
                .is_err()
        );
        changed["execution_authority"] = json!(false);
        changed["status"]["model_calls"] = json!(0);
        assert!(
            h.verify_learning_context_feedback(&original, &[changed.to_string()])
                .is_err()
        );
        let request = f.read("attempt-01-request.json");
        assert!(
            request.payload()["input_budget"]["estimated_input_tokens"]
                .as_u64()
                .expect("input estimate")
                <= 8000
        );
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_MODEL_EVIDENCE",
            None,
        )
        .await;
        let owner: serde_json::Value = serde_json::from_str(&worker.bootstrap).expect("owner root");
        std::fs::remove_dir_all(
            owner["evidence_directory"]
                .as_str()
                .expect("original owned evidence"),
        )
        .expect("cleanup after retention");
        println!(
            "learning_context_model actual_worker=true original_dance_task=true explicit_context_profile=true original_raw_reply=true complete_projection=true next_accepted_normalized_request=true source_substitution=refused missing_extra_replies=refused original_reservations=20000 model_attempts=2 queries=2 motions=0 actual_provider=false new_execution=false"
        );
    });
}
async fn retain(
    bootstrap: &str,
    raw: &str,
    projected: &str,
    f: &Fixture,
    variable: &str,
    memory: Option<&str>,
) {
    let Some(destination) = std::env::var_os(variable) else {
        return;
    };
    let destination = PathBuf::from(destination);
    let model = f.directory.clone();
    let bootstrap = bootstrap.to_owned();
    let raw = raw.to_owned();
    let projected = projected.to_owned();
    let memory = memory.map(str::to_owned);
    let recorder_clock = format!("{:032x}", f.clock.get());
    let compact =
        f.conversation.rules.history == crate::brain::window::HistoryMode::LearningFeedbackCompact;
    tokio::task::spawn_blocking(move || {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&destination)
            .expect("exclusive evidence");
        let owner: serde_json::Value = serde_json::from_str(&bootstrap).expect("original owner");
        for (source, target) in [
            (
                PathBuf::from(owner["evidence_directory"].as_str().expect("owner path")),
                destination.join("worker"),
            ),
            (model, destination.join("model")),
        ] {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&target)
                .expect("private sources");
            for entry in std::fs::read_dir(source).expect("original sources") {
                let entry = entry.expect("entry");
                assert!(entry.file_type().expect("type").is_file());
                let path = target.join(entry.file_name());
                std::fs::copy(entry.path(), &path).expect("original bytes");
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                    .expect("private");
            }
        }
        let descriptor = json!({"actual_worker":true,"controlled_normalized_model":true,"actual_provider":false,"recorder_clock":recorder_clock,"task_id":owner["task_id"],"session_id":owner["session_id"],"new_execution":false,"model_window_compaction":compact});
        if let Some(memory) = memory {
            let path=destination.join("memory-reply.json");std::fs::write(&path,memory).expect("original Memory reply");std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600)).expect("private");
        }
        let path=destination.join("descriptor.json");std::fs::write(&path,descriptor.to_string()).expect("scope descriptor");std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600)).expect("private");
        for (name, text) in [
            ("bootstrap.json", bootstrap),
            ("reply.json", raw),
            ("projection.json", projected),
        ] {
            let path = destination.join(name);
            std::fs::write(&path, text).expect("retained bytes");
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .expect("private");
        }
    })
    .await
    .expect("off-executor source retention");
}
#[test]
fn learning_context_profile_keeps_old_learning_tools_and_scope_boundaries() {
    let raw = include_str!("learning_context_actual_bootstrap.json");
    let original = learning_context_declaration(raw).expect("Memory-disabled original");
    assert!(
        LearningMemoryBinding::from_bootstrap(raw, kinetra_core::RobotId::new(77).expect("robot"))
            .is_err()
    );
    for kind in [
        ToolKind::ReadState,
        ToolKind::InvokeSkill,
        ToolKind::ReadProgress,
    ] {
        assert!(
            BrainConversation::for_learning_context_task(
                BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config"),
                &original,
                "scope",
                AllowedTools::new(&[kind]).expect("tool"),
                Instant::now() + Duration::from_secs(30)
            )
            .is_err()
        );
    }
    assert!(
        BrainConversation::for_learning(
            BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config"),
            "old learning",
            AllowedTools::new(&[ToolKind::ReadContext]).expect("read"),
            Instant::now() + Duration::from_secs(30)
        )
        .is_err()
    );
    let mut changed: serde_json::Value = serde_json::from_str(raw).expect("bootstrap");
    changed["permit"] = json!("forged");
    assert!(learning_context_declaration(&changed.to_string()).is_err());
}
#[test]
fn old_learning_root_refuses_context_before_provider_or_request_publication() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("independent task");
        let mut f = fixture(&original, false).await;
        let result =
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("old root must refuse before provider")
            })
            .await;
        assert!(result.is_err());
        assert!(!f.directory.join("attempt-00-request.json").exists());
    });
}

#[test]
fn recorded_learning_context_without_next_model_acceptance_is_not_consumption() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture(&original, true).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 0).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let projected =
            learning_context_tool_feedback(&raw, &original).expect("actual prepared source");
        result(&mut f, &turn, &projected).await;
        let stopped: serde_json::Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Stop).await)
                .expect("original stop");
        assert_eq!(stopped["stopped"], true);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed recording");
        let h = history(&f);
        h.verify().expect("valid original closed recording alone");
        assert!(h.record(1, BrainRecordKind::Request).is_none());
        assert!(
            h.verify_learning_context_feedback(&original, &[raw])
                .is_err(),
            "recording a Context result is not next-request acceptance"
        );
        let owner: serde_json::Value = serde_json::from_str(&worker.bootstrap).expect("owner");
        std::fs::remove_dir_all(
            owner["evidence_directory"]
                .as_str()
                .expect("original owner path"),
        )
        .expect("owned fixture cleanup");
    });
}

#[test]
fn actual_learning_context_profile_preserves_compact_memory_and_both_next_requests() {
    run(async {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let repo = std::env::temp_dir().join(format!("kinetra-context-model-memory-{nonce}"));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&repo)
            .expect("private repository");
        let repo = repo
            .canonicalize()
            .expect("canonical independent repository");
        let scope = kinetra_core::MemoryScope::new(
            kinetra_core::PrincipalId::from_u128(3),
            kinetra_core::RobotId::new(77).expect("robot"),
        )
        .expect("independent scope");
        let bytes = kinetra_protocol::MemoryArchive::new(
            kinetra_core::MemorySnapshot::new(scope, kinetra_core::MemoryRevision::FIRST, &[], &[])
                .expect("explicit empty snapshot"),
        )
        .encode()
        .expect("original store");
        let path = repo.join("memory.archive");
        std::fs::write(&path, bytes).expect("original snapshot");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("private");
        let mut worker = Worker::open_in(Some(&repo)).await;
        let original = learning_context_declaration(&worker.bootstrap).expect("independent task");
        let mut binding = LearningMemoryBinding::from_bootstrap(&worker.bootstrap, scope.robot())
            .expect("configured Memory");
        let mut f = fixture(&original, true).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadMemory, 0).await;
        let memory = worker
            .call(LearningSimCommand::Memory {
                query: "World".into(),
            })
            .await;
        let projected_memory = binding
            .project_compact(
                &memory,
                &kinetra_core::MemorySearchTerms::new("World").expect("terms"),
            )
            .expect("original compact Memory");
        result(&mut f, &turn, &projected_memory).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 1).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let projected = learning_context_tool_feedback(&raw, &original)
            .expect("complete Context with original prepared Memory");
        result(&mut f, &turn, &projected).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 2).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        let stopped: serde_json::Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Stop).await).expect("stop");
        assert_eq!(stopped["stopped"], true);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("reap deadline")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original closure");
        let h = history(&f);
        assert_eq!(
            h.verify_learning_memory_feedback(&original, scope, std::slice::from_ref(&memory))
                .expect("Memory next-request association"),
            1
        );
        assert_eq!(
            h.verify_learning_context_feedback(&original, std::slice::from_ref(&raw))
                .expect("Context next-request association"),
            1
        );
        let packet: serde_json::Value = serde_json::from_str(&projected).expect("projection");
        assert_eq!(packet["decision_view"]["memory"], "PreparedHistory");
        assert_eq!(packet["memory_current_repository_verified"], false);
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_MODEL_MIXED_EVIDENCE",
            Some(&memory),
        )
        .await;
        let owner: serde_json::Value = serde_json::from_str(&worker.bootstrap).expect("owner");
        std::fs::remove_dir_all(owner["evidence_directory"].as_str().expect("owner path"))
            .expect("cleanup");
        std::fs::remove_dir_all(repo).expect("repository cleanup after evidence capture");
        println!(
            "learning_context_memory_model actual_worker=true explicit_context_profile=true original_memory_scope=true compact_memory=true complete_context=true both_next_accepted_requests=true prepared_memory_not_current=true original_reservations=30000 model_attempts=3 queries=3 memory_queries=1 motions=0 actual_provider=false new_execution=false"
        );
    });
}

#[path = "brain_record_learning_evidence_tests.rs"]
mod evidence;
