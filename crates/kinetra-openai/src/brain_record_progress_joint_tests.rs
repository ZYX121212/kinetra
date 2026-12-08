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
        let original_model_deadline = f.conversation.deadline;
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
        let scope = task_scope(&original);
        act_entity(&mut f, &mut session, 0, 4).await;
        let mut next = 2;
        let mut extra = 2;
        let memory_turn = progress_query(
            &mut f,
            &mut session,
            &original,
            scope,
            &mut next,
            &mut extra,
        )
        .await;
        let context_turn = progress_context(
            &mut f,
            &mut session,
            &original,
            scope,
            &mut next,
            &mut extra,
        )
        .await;
        act_entity(&mut f, &mut session, next, 5).await;
        act_entity(&mut f, &mut session, next + 2, 6).await;
        let last = next + 3;
        reap_completed(session, &f, original_model_deadline, last).await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original model close");
        let (close, records, queries, contexts) =
            cold_sources(model.clone(), original.clone()).await;
        let h = history(&f);
        assert_memory_link(&f, memory_turn, context_turn);
        assert_context_reference(&f, context_turn);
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
        replay_complete(&f, last).await;
        retain_joint_sources(&root).await;
        println!(
            "model_task_progress_joint actual_worker=true normalized_model_fixture=true original_model_records=true progress_query_original=true complete_context_v2=true original_query_digest=true fresh_state_each_action=true original_goal_complete=true verified_actions=3 original_admissions={} original_reservation={} provider=none",
            last + 1,
            u64::from(last + 1) * 10_000
        );
    });
    std::fs::remove_dir_all(root).expect("owned after reap");
}
fn task_scope(original: &TaskDeclaration) -> MemoryScope {
    MemoryScope::new(
        original.identity().principal(),
        RobotId::new(77).expect("robot"),
    )
    .expect("independent original scope")
}
/// Action reads consume the observation deadline declared before bootstrap.
/// Already-completed stationary cleanup consumes the original model deadline.
async fn reap_completed(mut session: Session, f: &Fixture, original_deadline: Instant, last: u16) {
    assert!(session.deadline <= original_deadline);
    assert_eq!(
        f.conversation.deadline, original_deadline,
        "no renewed model lifetime"
    );
    let source = f.read(&format!("attempt-{last:02}-tool-result.json"));
    let result: serde_json::Value = serde_json::from_str(
        source.payload()["original_result"]
            .as_str()
            .expect("original final result"),
    )
    .expect("complete final feedback");
    assert_eq!(result["verified"], true);
    assert_eq!(result["feedback"]["task_completed"], true);
    assert_eq!(result["feedback"]["stationary"], true);
    assert_eq!(result["feedback"]["steps"], 3);
    drop(session.input);
    let exit = tokio::time::timeout_at(original_deadline.into(), session.child.wait()).await;
    if exit.is_err() {
        session
            .child
            .start_kill()
            .expect("terminate this fixture's child only");
        tokio::time::timeout(Duration::from_secs(5), session.child.wait())
            .await
            .expect("bounded failed-child reap")
            .expect("reap before preserving failure");
    }
    assert!(
        exit.expect("original predeclared model deadline bounds completed cleanup")
            .expect("actual exit")
            .success()
    );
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
    next: &mut u16,
    extra: &mut u8,
) -> u16 {
    loop {
        let index = *next;
        session.call("model").await;
        let turn = proposal(
            f,
            ToolKind::ReadMemory,
            json!({"query":"task-progress-v1"}),
            index,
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
        .expect("original progress projection");
        let data: serde_json::Value = serde_json::from_str(&feedback).expect("projection");
        f.conversation
            .submit_tool_result_recorded(
                &mut f.journal,
                turn.tool_call().expect("call").call_id(),
                &feedback,
            )
            .await
            .expect("original paid result recorded");
        *next += 1;
        if data["memory_query"]["health"] == "Available" {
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
            return index;
        }
        retry_expired(&data, "memory_query", extra).await;
    }
}
async fn progress_context(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
    next: &mut u16,
    extra: &mut u8,
) -> u16 {
    loop {
        let index = *next;
        session.call("model").await;
        let turn = proposal(f, ToolKind::ReadContext, json!({}), index).await;
        let raw = session.call("context").await;
        super::context_tests::projection_contract(&raw, original, scope);
        let archive =
            crate::context_feedback::context_bridge_archive(&raw).expect("actual original archive");
        let feedback = crate::context_tool_feedback(&raw, original, scope)
            .expect("normalized complete domain");
        let data: serde_json::Value = serde_json::from_str(&feedback).expect("projection");
        f.conversation
            .submit_tool_result_recorded(
                &mut f.journal,
                turn.tool_call().expect("call").call_id(),
                &feedback,
            )
            .await
            .expect("original paid Context result");
        *next += 1;
        if let ContextQueryOutcome::Response(response) = archive.outcome() {
            assert_eq!(response.archive().encode().expect("original format")[8], 2);
            return index;
        }
        retry_expired(&data, "context_query", extra).await;
    }
}
/// Two additional paid model attempts share the pre-existing 100,000-token ceiling.
/// Refusals are delivered and retained before another admission; neither deadline renews.
async fn retry_expired(data: &serde_json::Value, field: &str, extra: &mut u8) {
    assert_eq!(data[field]["health"], "Rejected");
    assert_eq!(data[field]["reason"], "Expired");
    assert!(
        data[field]["wall_elapsed_nanos"]
            .as_u64()
            .expect("original elapsed")
            >= 100_000_000
    );
    assert!(*extra > 0, "original model reservation allowance exhausted");
    *extra -= 1;
    tokio::time::sleep(Duration::from_secs(1)).await;
}
async fn cold_sources(
    model: PathBuf,
    original: TaskDeclaration,
) -> (
    TaskCommandCloseRecord,
    Vec<TaskCommandRecord>,
    Vec<MemoryQueryArchive>,
    Vec<ContextQueryArchive>,
) {
    tokio::task::spawn_blocking(move || {
        let (close, records, queries) = reopen(&model, &original);
        let contexts = records
            .iter()
            .filter_map(|r| match r.event() {
                E::Input { bytes, .. } if bytes == b"context\n" => Some(
                    super::context_tests::delivered_context_archive(&model, r.input_index()),
                ),
                _ => None,
            })
            .collect();
        (close, records, queries, contexts)
    })
    .await
    .expect("complete original cold sources")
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
    let context_input = records
        .iter()
        .filter_map(|r| match r.event() {
            E::Input { bytes, .. } if bytes == b"context\n" => Some(r.input_index()),
            _ => None,
        })
        .next_back()
        .expect("original selected Context input");
    for case in 0..4 {
        let changed = records
            .iter()
            .map(|r| {
                let mut event = r.event().clone();
                if r.input_index() == context_input {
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
async fn replay_complete(f: &Fixture, last: u16) {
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
        .arg(last.to_string())
        .arg(&f.directory)
        .arg((2 * (last + 1)).to_string())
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

fn assert_memory_link(f: &Fixture, memory_turn: u16, context_turn: u16) {
    let next = f.read(&format!("attempt-{:02}-request.json", context_turn + 1));
    let links =
        next.payload()["request"]["metadata"]["kinetra_state_window"]["context_linked_memory"]
            .as_array()
            .expect("versioned duplicate-memory references");
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["memory_turn"], memory_turn);
    assert_eq!(links[0]["context_turn"], context_turn);
}

fn assert_context_reference(f: &Fixture, context_turn: u16) {
    let original = f
        .read(&format!("attempt-{:02}-request.json", context_turn + 2))
        .payload()
        .clone();
    let refs = &original["request"]["metadata"]["kinetra_state_window"]["retired_contexts"];
    assert_eq!(refs.as_array().expect("retired Context sources").len(), 1);
    assert_eq!(refs[0]["context_turn"], context_turn);
    assert_eq!(refs[0]["fresh_state_turn"], context_turn + 1);
    let source = f.read(&format!("attempt-{context_turn:02}-tool-result.json"));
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
            if result.call_id != format!("joint-call-{context_turn}") {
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
        super::super::history_tests::repair(
            f,
            &format!("attempt-{:02}-request.json", context_turn + 2),
            |frame| {
                let mut request: runifold::model::ModelRequest =
                    serde_json::from_value(frame.payload["request"].clone())
                        .expect("original request");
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
                                && result.call_id == format!("joint-call-{context_turn}")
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
                frame.payload["request"] =
                    serde_json::to_value(&request).expect("resealed request");
                frame.payload["input_budget"] =
                    crate::brain::input_budget::request_record(&request)
                        .expect("same bounded request");
            },
        );
        assert!(history(f).verify().is_err());
        super::super::history_tests::repair(
            f,
            &format!("attempt-{:02}-request.json", context_turn + 2),
            |frame| {
                frame.payload = original.clone();
            },
        );
    }
    println!(
        "model_context_window_joint actual_worker=true original_context_delivered=true subsequent_original_state=true complete_memory_retained=true guide_retained=true forged_state_reference=refused changed_history=refused provider=none"
    );
}
