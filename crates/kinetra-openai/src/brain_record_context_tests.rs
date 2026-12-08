//! Actual Context/model/Worker recording association; model proposals are controlled fixtures.
use super::*;
use kinetra_protocol::{ContextQueryArchive, TaskCommandEvent as E};
use serde_json::Value;
async fn setup(root: &std::path::Path) -> (Session, Fixture, TaskDeclaration, MemoryScope) {
    let repository = root.join("warehouse");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&repository)
        .expect("private warehouse");
    let mut source = Session::open(&repository, &root.join("source")).await;
    source.call("record").await;
    source.call("state").await;
    assert!(
        source
            .call("invoke 00000000000000000000000000000004 1")
            .await
            .contains("\"verified\":true")
    );
    source.close().await;
    let model = root.join("model");
    let mut session = Session::open(&repository, &model.join("worker")).await;
    let f = Fixture::with_original(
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
    let original = tokio::task::spawn_blocking(move || {
        TaskOriginArchive::read_from(
            &mut std::fs::File::open(model.join("worker/origin.pb"))
                .expect("independent original root"),
        )
        .expect("canonical root")
        .declaration()
        .clone()
    })
    .await
    .expect("ordinary root reopen");
    let scope = MemoryScope::new(
        original.identity().principal(),
        RobotId::new(77).expect("operator robot"),
    )
    .expect("scope");
    (session, f, original, scope)
}
async fn context(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
    index: u16,
    historical: bool,
) {
    context_versioned(
        f,
        session,
        original,
        scope,
        index,
        historical,
        TestProjection::Current,
    )
    .await;
}
#[derive(Clone, Copy)]
enum TestProjection {
    Legacy,
    V2,
    Current,
}
async fn context_versioned(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
    index: u16,
    historical: bool,
    projection: TestProjection,
) {
    session.call("model").await;
    let turn = proposal(f, ToolKind::ReadContext, json!({}), index).await;
    let raw = session.call("context").await;
    let legacy = matches!(projection, TestProjection::Legacy);
    let feedback = match projection {
        TestProjection::Legacy => {
            crate::context_feedback::legacy_context_tool_feedback(&raw, original, scope)
        }
        TestProjection::V2 => {
            crate::context_feedback::typed_v2_context_tool_feedback(&raw, original, scope)
        }
        TestProjection::Current => crate::context_tool_feedback(&raw, original, scope),
    }
    .expect("complete original projection");
    projection_contract(&raw, original, scope);
    let value: serde_json::Value = serde_json::from_str(&feedback).expect("JSON");
    assert_eq!(value["fresh_state_required"], true);
    assert_eq!(value["execution_authority"], false);
    if value["context_query"]["health"] == "Rejected" {
        assert_eq!(value["context_query"]["reason"], "Expired");
        assert!(value["context_query"]["packet"].is_null());
        assert!(value["context_query"].get("decision_view").is_none());
        assert!(value["context_query"]["ordinal"].as_u64().is_some());
    } else {
        assert_eq!(
            value["context_query"]["decision_view"]["missing_goal_observations"],
            3
        );
        let entries = &value["context_query"]["decision_view"]["memory_entries"];
        let has_history = if legacy {
            entries
                .as_str()
                .expect("legacy readable history")
                .contains("Historical")
        } else {
            entries
                .as_array()
                .expect("structured readable history")
                .iter()
                .any(|e| e["kind"] == "Historical")
        };
        assert_eq!(has_history, historical);
    }
    projection_failures(&raw, original, scope);
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &feedback,
        )
        .await
        .expect("confirmed original Context result");
}
fn projection_failures(raw: &str, original: &TaskDeclaration, scope: MemoryScope) {
    let body: serde_json::Value = serde_json::from_str(raw).expect("actual bridge");
    for (field, value) in [
        ("historical_record", json!(false)),
        ("execution_authority", json!(true)),
        ("device", json!("forged")),
        ("current_observation", json!(true)),
    ] {
        let mut changed = body.clone();
        changed[field] = value;
        assert!(crate::context_tool_feedback(&changed.to_string(), original, scope).is_err());
    }
    let mut changed = body.clone();
    let hex = changed["context_query_archive_hex"]
        .as_str()
        .expect("hex")
        .to_owned();
    changed["context_query_archive_hex"] = json!(format!("{hex}00"));
    assert!(crate::context_tool_feedback(&changed.to_string(), original, scope).is_err());
    changed["context_query_archive_hex"] = json!(hex.to_uppercase());
    assert!(crate::context_tool_feedback(&changed.to_string(), original, scope).is_err());
    let foreign = MemoryScope::new(scope.principal(), RobotId::new(78).expect("foreign robot"))
        .expect("scope");
    assert!(crate::context_tool_feedback(raw, original, foreign).is_err());
    assert!(crate::context_tool_feedback(&" ".repeat(16385), original, scope).is_err());
}
#[test]
fn actual_context_model_worker_joint_history_requires_independent_queries_nested_memory_and_fresh_state()
 {
    let root = directory();
    run(async {
        let (mut session, mut f, original, scope) = setup(&root).await;
        query(&mut f, &mut session, &original, scope, 0).await;
        let reads = positive_history(&mut f, &mut session, &original, scope).await;
        context(&mut f, &mut session, &original, scope, reads, true).await;
        context(&mut f, &mut session, &original, scope, reads + 1, true).await;
        act(&mut f, &mut session, reads + 2).await;
        session.close().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original model close");
        let copied = f.directory.clone();
        let original_copy = original.clone();
        let (close, records, queries, contexts) = tokio::task::spawn_blocking(move || {
            let (close, records, queries) = reopen(&copied, &original_copy);
            let contexts = [2 * reads + 2, 2 * reads + 4]
                .into_iter()
                .map(|input| delivered_context_archive(&copied, input))
                .collect::<Vec<_>>();
            (close, records, queries, contexts)
        })
        .await
        .expect("ordinary complete cold reopen");
        let h = history(&f);
        assert_eq!(
            h.verify_worker_context_observations(
                &close, &records, &original, scope, &queries, &contexts
            )
            .expect("complete joint association"),
            1
        );
        assert!(
            h.verify_worker_memory_observations(&close, &records, &original, scope, &queries)
                .is_err()
        );
        assert!(h.verify_worker_observations(&close, &records).is_err());
        for altered in [
            Vec::new(),
            contexts[..1].to_vec(),
            vec![contexts[1].clone(), contexts[0].clone()],
            vec![contexts[0].clone(), contexts[0].clone()],
        ] {
            assert!(
                h.verify_worker_context_observations(
                    &close, &records, &original, scope, &queries, &altered
                )
                .is_err()
            );
        }
        assert!(
            h.verify_worker_context_observations(
                &close,
                &records,
                &original,
                scope,
                &[],
                &contexts
            )
            .is_err()
        );
        refuse_context_worker_mutations(
            &h, &close, &records, &original, scope, &queries, &contexts,
        );
        replay(&f, reads + 3, 2 * reads + 8).await;
        references::refuse_resealed_nested_reference(
            &f, &close, &records, &original, scope, &queries, &contexts,
        );
        println!(
            "model_context_joint actual_workers=2 normalized_model_fixture=true complete_context_archives=true original_worker_delivery=true nested_memory_linked=true fresh_state_consumed=true original_physical_child=true legacy_skip_refused=true provider=none"
        );
    });
    std::fs::remove_dir_all(root).expect("owned root after process reap");
}
async fn positive_history(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
) -> u16 {
    for index in 1..4 {
        if query(f, session, original, scope, index).await {
            return index + 1;
        }
        let recorded = f.read(&format!("attempt-{index:02}-tool-result.json"));
        let value: Value = serde_json::from_str(
            recorded.payload()["original_result"]
                .as_str()
                .expect("original result"),
        )
        .expect("original projection");
        assert_eq!(value["memory_query"]["health"], "Rejected");
        assert_eq!(value["memory_query"]["reason"], "Expired");
        assert!(
            value["memory_query"]["wall_elapsed_nanos"]
                .as_u64()
                .expect("original elapsed")
                >= 100_000_000
        );
        if index < 3 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    panic!("four original paid reads did not produce required historical source");
}
fn refuse_context_worker_mutations(
    history: &BrainClosedHistory,
    close: &TaskCommandCloseRecord,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    queries: &[MemoryQueryArchive],
    contexts: &[ContextQueryArchive],
) {
    let context_input = records
        .iter()
        .find_map(|r| match r.event() {
            E::Input { bytes, .. } if bytes == b"context\n" => Some(r.input_index()),
            _ => None,
        })
        .expect("original Context input");
    let invoke_input = records
        .iter()
        .find_map(|r| match r.event() {
            E::Input { bytes, .. } if bytes.starts_with(b"invoke-once ") => Some(r.input_index()),
            _ => None,
        })
        .expect("original physical input");
    for case in 0..6 {
        let changed = records
            .iter()
            .map(|r| {
                let mut event = r.event().clone();
                if r.input_index() == context_input {
                    match &mut event {
                        E::Response {
                            bytes,
                            original_input: None,
                        } if case <= 3 => {
                            let mut value: serde_json::Value =
                                serde_json::from_str(bytes).expect("actual bridge");
                            match case {
                                0 => value["execution_authority"] = json!(true),
                                1 => value["historical_record"] = json!(false),
                                2 => value["device"] = json!("forged"),
                                _ => value["context_query_archive_hex"] = json!("00"),
                            }
                            *bytes = value.to_string();
                        }
                        E::LocalWriteCompleted if case == 4 => {
                            event = E::LocalWriteFailed;
                        }
                        _ => {}
                    }
                }
                if r.input_index() == invoke_input
                    && case == 5
                    && let E::Input { bytes, .. } = &mut event
                {
                    *bytes = b"context\n".to_vec();
                }
                kinetra_protocol::TaskCommandRecord::new(
                    r.scope(),
                    r.sequence(),
                    r.input_index(),
                    r.received_at(),
                    r.recorded_at(),
                    event,
                )
                .expect("resealed structurally valid original stage")
            })
            .collect::<Vec<_>>();
        assert!(
            history
                .verify_worker_context_observations(
                    close, &changed, original, scope, queries, contexts
                )
                .is_err(),
            "resealed mutation {case}"
        );
    }
}
async fn replay(f: &Fixture, attempt: u16, input: u16) {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let child = Command::new(target.join("debug/kinetra-supervisor"))
        .args(["--brain-sim-replay"])
        .arg(target.join("debug/kinetra-worker"))
        .arg(f.directory.join("worker/origin.pb"))
        .arg(f.directory.join("root.json"))
        .arg(format!("{:032x}", f.clock.get()))
        .arg(attempt.to_string())
        .arg(&f.directory)
        .arg(input.to_string())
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
        .expect("actual supervisor joint replay");
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .expect("deadline")
        .expect("actual child reaped");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("report");
    assert!(text.contains(
        "context_history=original_query_archives_worker_delivery_nested_memory_fresh_state"
    ));
    assert!(text.contains("physical_children=1"));
    assert!(text.contains("task_goal_verified=false"));
}

#[path = "brain_record_context_reference_tests.rs"]
mod references;

#[test]
fn actual_context_only_model_history_preserves_unknown_scene_and_does_not_invent_memory_read() {
    let root = directory();
    run(async {
        let (mut session, mut f, original, scope) = setup(&root).await;
        context(&mut f, &mut session, &original, scope, 0, false).await;
        act(&mut f, &mut session, 1).await;
        session.close().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("complete model close");
        let copied = f.directory.clone();
        let original_copy = original.clone();
        let (close, records, queries, archive) = tokio::task::spawn_blocking(move || {
            let (close, records, queries) = reopen(&copied, &original_copy);
            let context = delivered_context_archive(&copied, 2);
            (close, records, queries, context)
        })
        .await
        .expect("ordinary cold reopen");
        assert!(queries.is_empty());
        assert_eq!(
            history(&f)
                .verify_worker_context_observations(
                    &close,
                    &records,
                    &original,
                    scope,
                    &queries,
                    &[archive]
                )
                .expect("Context-only complete association"),
            1
        );
        replay(&f, 2, 6).await;
        println!(
            "model_context_only actual_worker=true normalized_model_fixture=true missing_scene_explicit=true memory_not_requested=true fresh_state_consumed=true original_physical_child=true provider=none"
        );
    });
    std::fs::remove_dir_all(root).expect("owned root after process reap");
}

pub(super) fn projection_contract(raw: &str, original: &TaskDeclaration, scope: MemoryScope) {
    let current =
        crate::context_tool_feedback(raw, original, scope).expect("complete v2 projection");
    let legacy = crate::context_feedback::legacy_context_tool_feedback(raw, original, scope)
        .expect("complete legacy projection");
    let typed_v2 = crate::context_feedback::typed_v2_context_tool_feedback(raw, original, scope)
        .expect("original typed v2");
    assert!(
        crate::context_feedback::projected_context_matches(raw, original, scope, &typed_v2)
            .expect("exact old typed match")
    );
    let compact: Value = serde_json::from_str(&current).expect("current projection");
    let old_typed: Value = serde_json::from_str(&typed_v2).expect("old typed projection");
    if compact["context_query"]["health"] == "Rejected" {
        assert_eq!(compact["context_query"], old_typed["context_query"]);
        for projected in [&current, &typed_v2, &legacy] {
            assert!(
                crate::context_feedback::projected_context_matches(raw, original, scope, projected)
                    .expect("exact explicit refusal projection")
            );
        }
        let mut forged = compact.clone();
        forged["context_query"]["health"] = json!("Available");
        assert!(
            !crate::context_feedback::projected_context_matches(
                raw,
                original,
                scope,
                &forged.to_string()
            )
            .unwrap_or(false)
        );
        return;
    }
    assert_shared_world(&compact, &old_typed);
    let old: Value = serde_json::from_str(&legacy).expect("original projection");
    assert_eq!(
        crate::original_context_packet(&compact["context_query"]["packet"])
            .expect("all source fields restored"),
        old["context_query"]["packet"]
    );
    assert_eq!(compact["query_archive_digest"], old["query_archive_digest"]);
    assert!(
        crate::context_feedback::projected_context_matches(raw, original, scope, &current)
            .expect("strict current match")
    );
    assert!(
        crate::context_feedback::projected_context_matches(raw, original, scope, &legacy)
            .expect("strict legacy match")
    );
    for case in 0..7 {
        let mut changed = compact.clone();
        match case {
            0 => changed["context_projection"] = json!("unknown-v3"),
            1 => changed["context_query"]["packet"]["body"]["omissions"] = json!([1, 2, 3]),
            2 => {
                changed["context_query"]["decision_view"]["missing_goal_observations"] = json!(
                    compact["context_query"]["decision_view"]["missing_goal_observations"]
                        .as_u64()
                        .expect("bounded original missing count")
                        + 1
                );
            }
            3 => changed["context_query"]["packet"]["clocks"][0]["epoch"] = json!("ff".repeat(16)),
            4 => {
                changed
                    .as_object_mut()
                    .expect("projection")
                    .remove("context_projection");
            }
            5 => {
                changed["context_query"]["decision_view"]["world"]["shared"]["class"] =
                    json!("forged");
            }
            _ => changed["context_projection"] = json!("complete-typed-v2"),
        }
        assert!(
            !crate::context_feedback::projected_context_matches(
                raw,
                original,
                scope,
                &changed.to_string()
            )
            .unwrap_or(false),
            "changed projection case {case}"
        );
    }
}
fn assert_shared_world(current: &Value, old: &Value) {
    let world = &current["context_query"]["decision_view"]["world"];
    assert_eq!(world["encoding"], "shared-fields-and-rows-v1");
    let shared = world["shared"].as_object().expect("complete common fields");
    let columns = world["columns"].as_array().expect("explicit columns");
    let rows = world["rows"].as_array().expect("original row count");
    let restored: Vec<Value> = rows
        .iter()
        .map(|row| {
            let row = row.as_array().expect("original scalar row");
            assert_eq!(row.len(), columns.len());
            let mut record = shared.clone();
            for (key, value) in columns.iter().zip(row) {
                assert!(
                    record
                        .insert(key.as_str().expect("column").into(), value.clone())
                        .is_none()
                );
            }
            Value::Object(record)
        })
        .collect();
    let mut restored_view = current["context_query"]["decision_view"].clone();
    restored_view["world"] = json!(restored);
    assert_eq!(restored_view, old["context_query"]["decision_view"]);
}
#[test]
fn actual_legacy_context_projection_remains_bound_to_original_query_delivery_and_fresh_action() {
    actual_old_projection(TestProjection::Legacy);
}
#[test]
fn actual_typed_v2_context_projection_remains_bound_to_original_query_delivery_and_fresh_action() {
    actual_old_projection(TestProjection::V2);
}
fn actual_old_projection(projection: TestProjection) {
    let root = directory();
    run(async {
        let (mut session, mut f, original, scope) = setup(&root).await;
        query(&mut f, &mut session, &original, scope, 0).await;
        let historical = query(&mut f, &mut session, &original, scope, 1).await;
        context_versioned(
            &mut f,
            &mut session,
            &original,
            scope,
            2,
            historical,
            projection,
        )
        .await;
        act(&mut f, &mut session, 3).await;
        session.close().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        let (close, records, queries) = reopen(&f.directory, &original);
        let context = delivered_context_archive(&f.directory, 6);
        assert_eq!(
            history(&f)
                .verify_worker_context_observations(
                    &close,
                    &records,
                    &original,
                    scope,
                    &queries,
                    &[context]
                )
                .expect("complete legacy association"),
            1
        );
        replay(&f, 4, 10).await;
        if matches!(projection, TestProjection::Legacy) {
            println!(
                "context_compact_legacy actual_workers=2 normalized_model_fixture=true original_debug_projection=true complete_query_delivery=true fresh_state_consumed=true physical_child_replayed=true provider=none"
            );
        } else {
            println!(
                "context_typed_v2_legacy actual_workers=2 original_typed_projection=true full_query=true fresh_state=true physical_replay=true provider=none"
            );
        }
    });
    std::fs::remove_dir_all(root).expect("owned root after process reap");
}

#[test]
fn actual_saved_healthy_typed_v2_projection_preserves_complete_original_worker_reply() {
    let original = TaskOriginArchive::read_from(
        &mut include_bytes!("context_actual_healthy_origin.pb").as_slice(),
    )
    .expect("independently saved original declaration");
    let raw = include_str!("context_actual_healthy_reply.json");
    let scope = MemoryScope::new(
        kinetra_core::PrincipalId::from_u128(3),
        RobotId::new(77).expect("operator robot"),
    )
    .expect("independent caller scope");
    projection_contract(raw, original.declaration(), scope);
    let projected =
        crate::context_feedback::typed_v2_context_tool_feedback(raw, original.declaration(), scope)
            .expect("actual saved healthy query");
    assert_eq!(
        projected,
        include_str!("context_actual_healthy_projection_v2.json")
    );
    let value: Value = serde_json::from_str(&projected).expect("complete projection");
    assert!(
        value["context_query"]["decision_view"]["memory_entries"]
            .as_array()
            .expect("history")
            .iter()
            .any(|v| v["kind"] == "Historical")
    );
    assert_eq!(value["current_observation"], false);
    assert_eq!(value["execution_authority"], false);
    let wrong = MemoryScope::new(
        kinetra_core::PrincipalId::from_u128(3),
        RobotId::new(78).expect("other robot"),
    )
    .expect("scope");
    assert!(
        crate::context_feedback::typed_v2_context_tool_feedback(raw, original.declaration(), wrong)
            .is_err()
    );
    println!(
        "context_typed_v2_original_positive actual_saved_worker=true complete_original_projection=true historical_entry_required=true source_authentication=false no_new_query=true provider=none"
    );
}

#[test]
fn actual_saved_expired_reads_keep_unavailable_context_without_inventing_historical_entries() {
    let origin = TaskOriginArchive::read_from(
        &mut include_bytes!("context_actual_unavailable_origin.pb").as_slice(),
    )
    .expect("independent original task");
    let raw = include_str!("context_actual_unavailable_reply.json");
    let scope = MemoryScope::new(
        kinetra_core::PrincipalId::from_u128(3),
        RobotId::new(77).expect("original operator robot"),
    )
    .expect("scope");
    projection_contract(raw, origin.declaration(), scope);
    for projected in [
        crate::context_feedback::typed_v2_context_tool_feedback(raw, origin.declaration(), scope)
            .expect("v2"),
        crate::context_tool_feedback(raw, origin.declaration(), scope).expect("current"),
    ] {
        let value: Value = serde_json::from_str(&projected).expect("complete result");
        assert!(
            value["context_query"]["decision_view"]["memory_entries"]
                .as_array()
                .expect("explicit structured entries")
                .is_empty()
        );
        assert_eq!(
            value["context_query"]["decision_view"]["missing_goal_observations"],
            3
        );
        assert_eq!(value["current_observation"], false);
        assert_eq!(value["execution_authority"], false);
    }
    println!(
        "context_typed_original_unavailable actual_saved_worker=true expired_reads=2 no_invented_historical_entries=true complete_v2_v3_projection=true no_new_query=true provider=none"
    );
}

/// Selects actual original delivery; a prepared archive alone is not delivery evidence.
pub(super) fn delivered_context_archive(root: &std::path::Path, input: u16) -> ContextQueryArchive {
    let prepared = ContextQueryArchive::read_from(
        &mut std::fs::File::open(root.join(format!("worker/context-query-{input}.pb")))
            .expect("independent prepared Context"),
    )
    .expect("canonical prepared Context");
    match std::fs::File::open(root.join(format!("worker/context-expired-{input}.pb"))) {
        Ok(mut file) => {
            let delivered = ContextQueryArchive::read_from(&mut file)
                .expect("canonical actual Context refusal");
            prepared
                .verify_delivery_expiry(&delivered)
                .expect("original request and charge binding");
            delivered
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => prepared,
        Err(error) => panic!("actual Context delivery source: {error}"),
    }
}
