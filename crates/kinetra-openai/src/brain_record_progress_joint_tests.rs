//! Complete controlled model records joined to one actual autonomous-progress Worker task.
use super::*;
use kinetra_protocol::{ContextQueryArchive, ContextQueryOutcome, TaskCommandEvent as E};
#[test]
fn actual_task_progress_model_context_joint_history_requires_full_original_chain() {
    let root = directory();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(root.join("warehouse"))
        .expect("private warehouse");
    run(async {
        let model = root.join("model");
        let mut session =
            Session::open_progress(&root.join("warehouse"), &model.join("worker")).await;
        let mut f = Fixture::with_original(
            &[
                ToolKind::ReadMemory,
                ToolKind::ReadContext,
                ToolKind::ReadState,
                ToolKind::InvokeSkill,
            ],
            Some(session.scope()),
            Some(model.clone()),
        )
        .await;
        session.call("record").await;
        let path = model.join("worker/origin.pb");
        let original = tokio::task::spawn_blocking(move || {
            TaskOriginArchive::read_from(&mut std::fs::File::open(path).expect("independent root"))
                .expect("canonical root")
                .declaration()
                .clone()
        })
        .await
        .expect("root reopen");
        let scope = MemoryScope::new(
            original.identity().principal(),
            RobotId::new(77).expect("robot"),
        )
        .expect("scope");
        act_entity(&mut f, &mut session, 0, 4).await;
        progress_query(&mut f, &mut session, &original, scope).await;
        progress_context(&mut f, &mut session, &original, scope).await;
        act_entity(&mut f, &mut session, 4, 5).await;
        act_entity(&mut f, &mut session, 6, 6).await;
        drop(session.input);
        assert!(
            tokio::time::timeout_at(session.deadline.into(), session.child.wait())
                .await
                .expect("original deadline")
                .expect("reap")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original model close");
        let copied = model.clone();
        let declaration = original.clone();
        let (close, records, queries, contexts) = tokio::task::spawn_blocking(move || {
            let (close, records, queries) = reopen(&copied, &declaration);
            let context = ContextQueryArchive::read_from(
                &mut std::fs::File::open(copied.join("worker/context-query-8.pb"))
                    .expect("independent complete Context"),
            )
            .expect("canonical Context");
            (close, records, queries, vec![context])
        })
        .await
        .expect("cold sources");
        let h = history(&f);
        assert_memory_link(&f);
        assert_context_reference(&f);
        assert_eq!(
            h.verify_worker_context_observations(
                &close, &records, &original, scope, &queries, &contexts
            )
            .expect("complete progress joint history"),
            3
        );
        assert!(
            h.verify_worker_memory_observations(&close, &records, &original, scope, &queries)
                .is_err()
        );
        assert!(h.verify_worker_observations(&close, &records).is_err());
        for (q, c) in [
            (&[][..], contexts.as_slice()),
            (queries.as_slice(), &[][..]),
        ] {
            assert!(
                h.verify_worker_context_observations(&close, &records, &original, scope, q, c)
                    .is_err()
            );
        }
        refuse_worker_chain(&h, &close, &records, &original, scope, &queries, &contexts);
        replay_complete(&f).await;
        retain_joint_sources(&root).await;
        println!(
            "model_task_progress_joint actual_worker=true normalized_model_fixture=true original_model_records=true progress_query_original=true complete_context_v2=true original_query_digest=true fresh_state_each_action=true original_goal_complete=true verified_actions=3 original_admissions=8 original_reservation=80000 provider=none"
        );
    });
    std::fs::remove_dir_all(root).expect("owned after reap");
}
async fn retain_joint_sources(root: &std::path::Path) {
    let Some(destination) = std::env::var_os("KINETRA_MODEL_PROGRESS_JOINT_EVIDENCE") else {
        return;
    };
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let destination = PathBuf::from(destination);
        let mut pending = vec![(root, destination)];
        while let Some((source, target)) = pending.pop() {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&target)
                .expect("exclusive private evidence directory");
            for entry in std::fs::read_dir(source).expect("owned completed fixture") {
                let entry = entry.expect("fixture entry");
                let target = target.join(entry.file_name());
                let kind = entry.file_type().expect("fixture file type");
                if kind.is_dir() {
                    pending.push((entry.path(), target));
                } else {
                    assert!(kind.is_file(), "no linked evidence sources");
                    std::fs::copy(entry.path(), target).expect("original evidence bytes");
                }
            }
        }
    })
    .await
    .expect("completed source retention");
}
async fn progress_query(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
) {
    session.call("model").await;
    let turn = proposal(
        f,
        ToolKind::ReadMemory,
        json!({"query":"task-progress-v1"}),
        2,
    )
    .await;
    let raw = session
        .call("memory-hex 7461736b2d70726f67726573732d7631")
        .await;
    let feedback = crate::memory_tool_feedback(
        &raw,
        original,
        scope,
        &MemorySearchTerms::new("task-progress-v1").expect("terms"),
    )
    .expect("actual progress projection");
    let data: serde_json::Value = serde_json::from_str(&feedback).expect("projection");
    assert_eq!(data["memory_query"]["health"], "Available");
    let records = data["memory_query"]["snapshot"]["records"]
        .as_array()
        .expect("exact original records");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["revision"], 1);
    assert!(
        records[0]["body"]
            .as_str()
            .expect("full progress")
            .contains("physical_outcomes=1")
    );
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &feedback,
        )
        .await
        .expect("original progress delivery");
}
async fn progress_context(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
) {
    session.call("model").await;
    let turn = proposal(f, ToolKind::ReadContext, json!({}), 3).await;
    let raw = session.call("context").await;
    super::context_tests::projection_contract(&raw, original, scope);
    let archive =
        crate::context_feedback::context_bridge_archive(&raw).expect("actual original archive");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("actual complete Context");
    };
    assert_eq!(response.archive().encode().expect("original format")[8], 2);
    let feedback =
        crate::context_tool_feedback(&raw, original, scope).expect("normalized complete domain");
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &feedback,
        )
        .await
        .expect("original Context delivery");
}
fn refuse_worker_chain(
    h: &BrainClosedHistory,
    close: &TaskCommandCloseRecord,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    queries: &[MemoryQueryArchive],
    contexts: &[ContextQueryArchive],
) {
    for case in 0..4 {
        let changed = records
            .iter()
            .map(|r| {
                let mut event = r.event().clone();
                if r.input_index() == 8 {
                    match &mut event {
                        E::Response { bytes, .. } if case < 2 => {
                            let mut value: serde_json::Value =
                                serde_json::from_str(bytes).expect("original bridge");
                            if case == 0 {
                                value["execution_authority"] = json!(true);
                            } else {
                                value["context_query_archive_hex"] = json!("00");
                            }
                            *bytes = value.to_string();
                        }
                        E::LocalWriteCompleted if case == 2 => {
                            event = E::Rejected(kinetra_protocol::TaskCommandReason::Capacity);
                        }
                        E::Input { bytes, .. } if case == 3 => *bytes = b"state\n".to_vec(),
                        _ => {}
                    }
                }
                TaskCommandRecord::new(
                    r.scope(),
                    r.sequence(),
                    r.input_index(),
                    r.received_at(),
                    r.recorded_at(),
                    event,
                )
                .expect("resealed mutation assertions")
            })
            .collect::<Vec<_>>();
        assert!(
            h.verify_worker_context_observations(
                close, &changed, original, scope, queries, contexts
            )
            .is_err()
        );
    }
    println!(
        "model_task_progress_joint_fault original_context_missing=refused original_memory_missing=refused legacy_skip=refused authority_forgery=refused source_substitution=refused missing_delivery=refused wrong_input=refused provider=none"
    );
}
async fn replay_complete(f: &Fixture) {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let child = Command::new(target.join("debug/kinetra-supervisor"))
        .arg("--brain-sim-replay")
        .arg(target.join("debug/kinetra-worker"))
        .arg(f.directory.join("worker/origin.pb"))
        .arg(f.directory.join("root.json"))
        .arg(format!("{:032x}", f.clock.get()))
        .arg("7")
        .arg(&f.directory)
        .arg("16")
        .arg("--model-close")
        .arg(f.directory.join("close.json"))
        .arg("--planning-observations")
        .arg("--memory-robot")
        .arg(format!("{:032x}", 77))
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("actual original-source replay");
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .expect("replay deadline")
        .expect("reap");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("report");
    assert!(
        text.contains("task_goal_verified=true")
            && text.contains("physical_children=3")
            && text.contains("memory_history=original_query_archives_worker_delivery_fresh_state")
    );
}

fn assert_memory_link(f: &Fixture) {
    let next = f.read("attempt-04-request.json");
    let links =
        next.payload()["request"]["metadata"]["kinetra_state_window"]["context_linked_memory"]
            .as_array()
            .expect("versioned duplicate-memory references");
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["memory_turn"], 2);
    assert_eq!(links[0]["context_turn"], 3);
}

fn assert_context_reference(f: &Fixture) {
    let original = f.read("attempt-05-request.json").payload().clone();
    let refs = &original["request"]["metadata"]["kinetra_state_window"]["retired_contexts"];
    assert_eq!(refs.as_array().expect("retired Context sources").len(), 1);
    assert_eq!(refs[0]["context_turn"], 3);
    assert_eq!(refs[0]["fresh_state_turn"], 4);
    let source = f.read("attempt-03-tool-result.json");
    let context: serde_json::Value = serde_json::from_str(
        source.payload()["original_result"]
            .as_str()
            .expect("complete original Context"),
    )
    .expect("original feedback");
    let request: runifold::model::ModelRequest =
        serde_json::from_value(original["request"].clone()).expect("original request");
    let retained = request
        .messages
        .iter()
        .flat_map(|m| &m.content)
        .find_map(|part| {
            let runifold::model::ContentPart::ToolResult(result) = part else {
                return None;
            };
            if result.call_id != "joint-call-3" {
                return None;
            }
            let runifold::model::ContentPart::Text { text } = &result.content[0] else {
                return None;
            };
            Some(serde_json::from_str::<serde_json::Value>(text).expect("referenced Context"))
        })
        .expect("offered Context reference");
    assert_eq!(
        retained["context_query"]["decision_view"],
        context["context_query"]["decision_view"]
    );
    assert_eq!(
        retained["context_query"]["packet"]["retained_memory"]["history"],
        context["context_query"]["packet"]["body"]["history"]
    );
    assert_eq!(retained["context_projection"], "journal-window-v1");
    for case in 0..2 {
        super::super::history_tests::repair(f, "attempt-05-request.json", |frame| {
            let mut request: runifold::model::ModelRequest =
                serde_json::from_value(frame.payload["request"].clone()).expect("original request");
            if case == 0 {
                request
                    .metadata
                    .get_mut("kinetra_state_window")
                    .expect("manifest")["retired_contexts"][0]["original_state_pair_sha256"] =
                    json!("ff".repeat(32));
            } else {
                for message in &mut request.messages {
                    for part in &mut message.content {
                        if let runifold::model::ContentPart::ToolResult(result) = part
                            && result.call_id == "joint-call-3"
                        {
                            let runifold::model::ContentPart::Text { text } =
                                &mut result.content[0]
                            else {
                                panic!("original text")
                            };
                            let mut value: serde_json::Value =
                                serde_json::from_str(text).expect("original projection");
                            value["context_query"]["packet"]["retained_memory"]["history"]["entries"]
                                [0]["record"]["revision"] = json!(99);
                            *text = value.to_string();
                        }
                    }
                }
            }
            frame.payload["request"] = serde_json::to_value(&request).expect("resealed request");
            frame.payload["input_budget"] =
                crate::brain::input_budget::request_record(&request).expect("same bounded request");
        });
        assert!(history(f).verify().is_err());
        super::super::history_tests::repair(f, "attempt-05-request.json", |frame| {
            frame.payload = original.clone();
        });
    }
    println!(
        "model_context_window_joint actual_worker=true original_context_delivered=true subsequent_original_state=true complete_memory_retained=true guide_retained=true forged_state_reference=refused changed_history=refused provider=none"
    );
}
