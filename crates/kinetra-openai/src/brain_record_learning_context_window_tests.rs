//! Actual post-trial Contexts through a bounded v2 history; controlled model only.
use super::*;
async fn fixture_window(original: &kinetra_core::DanceTaskDeclaration) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-context-window-{nonce}"));
    let identity = original.identity();
    let scope = BrainRecordScope::new(identity.id(), identity.session()).expect("scope");
    let clock = ClockId::new(nonce).expect("clock");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(30);
    let context = "Controlled post-trial source-complete Context window; no real provider or formal execution.";
    let tools = AllowedTools::new(&[ToolKind::ReadContext, ToolKind::DiscoverCapabilities])
        .expect("read-only tools");
    let conversation = BrainConversation::for_learning_context_window_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("explicit v2");
    let journal = BrainCallJournal::create_learning_context_window(
        scope, clock, &config, context, deadline, &directory,
    )
    .await
    .expect("v2 root");
    Fixture {
        directory,
        scope,
        clock,
        conversation,
        journal,
    }
}
async fn isolated_trial(worker: &mut Worker) {
    let source: serde_json::Value =
        serde_json::from_str(include_str!("learning_context_actual_passed.json"))
            .expect("actual original fixture data");
    let materials = source["source_materials"].as_array().expect("materials");
    let doc = materials
        .iter()
        .find(|m| m["kind"] == "Reference")
        .expect("reference");
    let document: kinetra_protocol::FetchedLearningReference = serde_json::from_str(
        doc["document_json"]
            .as_str()
            .expect("original reference document"),
    )
    .expect("controlled offline reference");
    worker.call(LearningSimCommand::Search).await;
    let retained: serde_json::Value = serde_json::from_str(
        &worker
            .call(LearningSimCommand::Reference { document })
            .await,
    )
    .expect("retained reference");
    assert_eq!(retained["reference_retained"], true);
    let candidate = materials
        .iter()
        .rev()
        .find(|m| m["kind"] == "Candidate")
        .expect("original passing input");
    let document: serde_json::Value = serde_json::from_str(
        candidate["document_json"]
            .as_str()
            .expect("candidate source"),
    )
    .expect("original proposal data");
    let proposal_input: kinetra_protocol::DanceCandidateInput =
        serde_json::from_value(document).expect("typed candidate input");
    let accepted: serde_json::Value = serde_json::from_str(
        &worker
            .call(LearningSimCommand::Candidate {
                proposal: proposal_input,
            })
            .await,
    )
    .expect("accepted new task candidate");
    assert_eq!(accepted["candidate_accepted"], true);
    let revision = accepted["candidate_revision"]
        .as_u64()
        .expect("actual current revision");
    let trial: serde_json::Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Trial { revision }).await)
            .expect("actual isolated trial result");
    assert_eq!(trial["trial_passed"], true);
}
#[test]
fn actual_post_trial_contexts_exceed_old_storage_bound_and_keep_next_inputs_bounded() {
    run(async {
        let mut worker = Worker::open().await;
        let original =
            learning_context_declaration(&worker.bootstrap).expect("independent original task");
        isolated_trial(&mut worker).await;
        let mut f = fixture_window(&original).await;
        let mut replies = Vec::new();
        let mut original_bytes = 0;
        for index in 0..16 {
            let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, index).await;
            let raw = worker.call(LearningSimCommand::Context).await;
            let text = crate::learning_context_result_feedback(&raw, &original)
                .expect("original full outcome");
            original_bytes += text.len();
            result(&mut f, &turn, &text).await;
            replies.push(raw);
            if original_bytes > crate::MAX_CONTEXT_BYTES {
                break;
            }
        }
        assert!(
            original_bytes > crate::MAX_CONTEXT_BYTES,
            "actual original history must exceed legacy capacity"
        );
        let last = u16::try_from(replies.len()).expect("bounded calls");
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, last).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        let request = f.read(&format!("attempt-{last:02}-request.json"));
        assert!(
            request.payload()["input_budget"]["estimated_input_tokens"]
                .as_u64()
                .expect("estimate")
                <= 8000
        );
        assert!(!request.payload()["request"]["metadata"]["kinetra_state_window"]["retired_learning_contexts"].as_array().expect("references").is_empty());
        worker.call(LearningSimCommand::Stop).await;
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
            h.verify_learning_context_results(&original, &replies)
                .expect("full original v2 association"),
            last
        );
        assert!(
            h.verify_learning_context_feedback(&original, &replies)
                .is_err()
        );
        let mut changed = replies.clone();
        changed.reverse();
        assert!(
            h.verify_learning_context_results(&original, &changed)
                .is_err()
        );
        println!(
            "learning_context_window actual_worker=true actual_isolated_trial=true original_full_bytes={original_bytes} legacy_limit_exceeded=true latest_context_full=true next_estimated_input_bounded=true cold_v2_history=true original_charges=true actual_provider=false formal_execution=false"
        );
        retain_window(&worker.bootstrap, &replies, &f, original_bytes).await;
    });
}

async fn retain_window(bootstrap: &str, replies: &[String], f: &Fixture, original_bytes: usize) {
    let Some(destination) = std::env::var_os("KINETRA_LEARNING_CONTEXT_WINDOW_EVIDENCE") else {
        return;
    };
    let destination = PathBuf::from(destination);
    let bootstrap = bootstrap.to_owned();
    let replies = replies.to_vec();
    let model = f.directory.clone();
    let clock = format!("{:032x}", f.clock.get());
    tokio::task::spawn_blocking(move||{
        std::fs::DirBuilder::new().mode(0o700).create(&destination).expect("exclusive window evidence");
        let value:serde_json::Value=serde_json::from_str(&bootstrap).expect("original Worker");
        for (source,name) in [(PathBuf::from(value["evidence_directory"].as_str().expect("owner")),"worker"),(model,"model")] {
            let target=destination.join(name);std::fs::DirBuilder::new().mode(0o700).create(&target).expect("private original sources");
            for item in std::fs::read_dir(source).expect("source directory") {
                let item=item.expect("entry");assert!(item.file_type().expect("type").is_file());let path=target.join(item.file_name());std::fs::copy(item.path(),&path).expect("original complete source");std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600)).expect("private source");
            }
        }
        let descriptor=json!({"actual_worker":true,"actual_isolated_trial":true,"actual_provider":false,"controlled_normalized_model":true,"formal_execution":false,"recorder_clock":clock,"task_id":value["task_id"],"session_id":value["session_id"],"original_projection_bytes":original_bytes,"context_outcomes":replies.len(),"model_window_compaction":true});
        for (name,text) in [("bootstrap.json",bootstrap),("replies.json",serde_json::to_string(&replies).expect("exact original strings")),("descriptor.json",descriptor.to_string())] {
            let path=destination.join(name);std::fs::write(&path,text).expect("retained evidence");std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600)).expect("private");
        }
    }).await.expect("off-executor source retention");
}

#[test]
fn actual_unavailable_source_enters_next_model_as_refusal_without_empty_success() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let owner: serde_json::Value = serde_json::from_str(&worker.bootstrap).expect("owner");
        let source = PathBuf::from(owner["evidence_directory"].as_str().expect("directory"))
            .join("original-task.json");
        let mut f = fixture_window(&original).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 0).await;
        let backup = tokio::task::spawn_blocking(move || {
            let backup = std::fs::read(&source).expect("original bytes");
            std::fs::write(&source, b"corrupted original source").expect("source fault");
            (source, backup)
        })
        .await
        .expect("off-executor fault");
        let raw = worker.call(LearningSimCommand::Context).await;
        let value: serde_json::Value = serde_json::from_str(&raw).expect("actual refusal");
        assert_eq!(value["health"], "SourceUnavailable");
        let projected = crate::learning_context_result_feedback(&raw, &original)
            .expect("bound unavailable outcome");
        let value: serde_json::Value = serde_json::from_str(&projected).expect("projection");
        assert_eq!(value["available"], false);
        result(&mut f, &turn, &projected).await;
        tokio::task::spawn_blocking(move || std::fs::write(backup.0, backup.1))
            .await
            .expect("off-executor restore")
            .expect("restore original");
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 1).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        worker.call(LearningSimCommand::Stop).await;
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
            .expect("close");
        let h = history(&f);
        assert_eq!(
            h.verify_learning_context_results(&original, std::slice::from_ref(&raw))
                .expect("next accepted model sees unavailable"),
            1
        );
        assert!(h.verify_learning_context_results(&original, &[]).is_err());
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_REFUSAL_MODEL_EVIDENCE",
            None,
        )
        .await;
    });
}

#[test]
fn window_conversation_rejects_v1_journal_before_callback_or_request_publication() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("original declaration");
        let mut f = fixture(&original, true).await;
        f.conversation.rules.history = crate::brain::window::HistoryMode::LearningContext;
        let called = std::cell::Cell::new(false);
        let result =
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| {
                called.set(true);
                async { Ok(Fixture::response("must-not-be-called")) }
            })
            .await;
        assert!(result.is_err());
        assert!(!called.get());
        assert!(!f.directory.join("attempt-00-request.json").exists());
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("failed closure");
    });
}
