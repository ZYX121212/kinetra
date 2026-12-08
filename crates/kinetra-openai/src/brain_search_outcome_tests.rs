//! Immutable real r67 history; source-linked search data changes no tool or outcome.
use super::*;
use kinetra_core::TaskBudgetContract;
fn file(f: &serde_json::Value, name: &str) -> serde_json::Value {
    serde_json::from_str(f["model_files"][name].as_str().expect("original file")).expect("JSON")
}
fn frame(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages[2].content.as_slice() else {
        panic!("frame")
    };
    serde_json::from_str(text).expect("frame JSON")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut value = file(f, "root.json");
    value["payload"]["message_window_profile"] = window::learning_search_outcome_profile();
    crate::BrainRecord(serde_json::from_value(value).expect("root"))
}
fn append(c: &mut BrainConversation, f: &serde_json::Value, i: usize) {
    let response: ModelResponse = serde_json::from_value(
        file(f, &format!("attempt-{i:02}-response.json"))["payload"].clone(),
    )
    .expect("response");
    let call = response
        .content
        .iter()
        .find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c.clone())
            } else {
                None
            }
        })
        .expect("call");
    let feedback = file(f, &format!("attempt-{i:02}-tool-result.json"));
    let text = feedback["payload"]["original_result"]
        .as_str()
        .expect("original result");
    let v: serde_json::Value = serde_json::from_str(text).expect("feedback");
    c.messages
        .push(Message::new(Role::Assistant, response.content).expect("assistant"));
    c.messages.push(
        crate::brain::feedback_message(&call.id, &call.name, text, v["proposal_rejected"] == true)
            .expect("feedback"),
    );
}
fn replay() -> (
    Vec<Message>,
    serde_json::Value,
    ModelRequest,
    Vec<ModelRequest>,
) {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_search_outcome_actual_capacity.json"))
            .expect("r67 fixture");
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("task"),
    )
    .expect("declaration");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        file(&f, "root.json")["payload"]["original_context"]
            .as_str()
            .expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(90),
    )
    .expect("conversation");
    let mut estimates = Vec::new();
    let mut requests = Vec::new();
    for i in 0..16 {
        let old: ModelRequest = serde_json::from_value(
            file(&f, &format!("attempt-{i:02}-request.json"))["payload"]["request"].clone(),
        )
        .expect("old47");
        let kinds = old
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("kind")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&kinds).expect("offer");
        c.rules.history = window::HistoryMode::LearningReferenceRole;
        assert_eq!(c.normalized_request().expect("original47"), old);
        c.rules.history = window::HistoryMode::LearningSearchOutcome;
        let new = c.normalized_request().expect("new48");
        assert_eq!(new.tools, old.tools);
        assert_eq!(new.messages[..2], old.messages[..2]);
        assert_eq!(new.messages[3..], old.messages[3..]);
        assert_eq!(
            window::search_outcome_restore(&new, &c.messages)
                .expect("exact original journal restoration"),
            old.messages
        );
        window::verify(&root(&f), &new, &c.messages).expect("cold48");
        estimates.push(crate::brain::input_budget::request_record(&new).expect("original budget")["estimated_input_tokens"].clone());
        requests.push(new);
        append(&mut c, &f, i);
    }
    c.rules.history = window::HistoryMode::LearningReferenceRole;
    let old = c.normalized_request().expect("unadmitted old frontier");
    assert_eq!(serde_json::to_value(&old).expect("JSON"), f["frontier"]);
    assert!(crate::brain::input_budget::request_record(&old).is_err());
    c.rules.history = window::HistoryMode::LearningSearchOutcome;
    let new = c.normalized_request().expect("unadmitted new view");
    assert_eq!(new.tools, old.tools);
    assert_eq!(new.messages[3..], old.messages[3..]);
    assert_eq!(
        window::search_outcome_restore(&new, &c.messages).expect("exact frontier restore"),
        old.messages
    );
    window::verify(&root(&f), &new, &c.messages).expect("cold frontier representation");
    let budget = crate::brain::input_budget::request_record(&new)
        .expect("new representation fits only byte admission");
    assert!(budget["estimated_input_tokens"].as_u64().expect("estimate") <= 8000);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    assert!(f["model_files"].get("attempt-16-request.json").is_none());
    if let Some(path) = std::env::var_os("KINETRA_SEARCH_OUTCOME_EVIDENCE") {
        std::fs::write(path,serde_json::json!({"verified":true,"original_inputs_exact":16,"new_estimates":estimates,"old_frontier":old,"new_frontier":new,"new_frontier_budget":budget,"current_literal_source_and_tools_unchanged":true,"full_parent_messages_restore_from_original_journal":true,"provider_calls":0,"new_reservations":0,"old_task_resumed":false}).to_string()).expect("evidence");
    }
    (c.messages, f, new, requests)
}
#[test]
fn original_sixteen_inputs_restore_and_empty_search_reference_fits_without_new_task_or_source() {
    let _ = replay();
}
#[test]
fn rehashed_foreign_turn_digest_and_missing_original_journal_cannot_restore_search_metadata() {
    let (messages, f, new, _) = replay();
    for (field, value) in [
        ("original_turn", serde_json::json!(12)),
        (
            "original_tool_result_sha256",
            serde_json::json!("00".repeat(32)),
        ),
        ("execution_authority", serde_json::json!(true)),
    ] {
        let mut forged = new.clone();
        let mut data = frame(&new);
        let entries = data["entries"].as_array_mut().expect("entries");
        let entry = entries
            .iter_mut()
            .find(|e| e["result"].get("historical_search_outcome").is_some())
            .expect("empty page");
        entry["result"]["historical_search_outcome"][field] = value;
        forged.messages[2].content = vec![ContentPart::text(data.to_string())];
        forged
            .metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["projected_messages_sha256"] =
            serde_json::json!(kinetra_protocol::learning_content_digest(
                &serde_json::to_string(&&forged.messages[..4]).expect("JSON")
            ));
        assert!(window::verify(&root(&f), &forged, &messages).is_err());
        assert!(window::search_outcome_restore(&forged, &messages).is_err());
    }
    assert!(window::search_outcome_restore(&new, &messages[..messages.len() - 2]).is_err());
}

struct DerivedHistory(std::path::PathBuf);
impl Drop for DerivedHistory {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("retained_derived_search_history={}", self.0.display());
        } else {
            std::fs::remove_dir_all(&self.0).expect("remove only owned derived history");
        }
    }
}
fn derived_history(
    f: &serde_json::Value,
    requests: &[ModelRequest],
    pending: bool,
) -> (DerivedHistory, crate::BrainClosedHistory) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let directory = DerivedHistory(std::env::temp_dir().join(format!(
        "kinetra-search-outcome-{}-{nonce}",
        std::process::id()
    )));
    std::fs::create_dir(&directory.0).expect("exclusive derived history");
    let mut changed = std::collections::BTreeMap::new();
    for (name, text) in f["model_files"].as_object().expect("files") {
        let path = directory.0.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("supporting data");
        std::fs::write(&path, text.as_str().expect("original file"))
            .expect("original controlled copy");
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(text.as_str().expect("text"))
        else {
            continue;
        };
        if value.get("kind").is_none()
            || value.get("at_nanos").is_none()
            || value["kind"] == "Close"
        {
            continue;
        }
        if value["kind"] == "Root" {
            value["payload"]["message_window_profile"] = window::learning_search_outcome_profile();
        }
        if value["kind"] == "Request" {
            let i = usize::try_from(value["attempt"].as_u64().expect("attempt")).expect("index");
            value["payload"]["request"] =
                serde_json::to_value(&requests[i]).expect("new controlled request");
            value["payload"]["input_budget"] =
                crate::brain::input_budget::request_record(&requests[i])
                    .expect("unchanged admission budget");
        }
        let record =
            crate::BrainRecord(serde_json::from_value(value).expect("typed controlled frame"));
        let bytes = crate::brain_record_store::encode(&record.0).expect("canonical frame");
        let key = (format!("{:?}", record.kind()), record.attempt());
        changed.insert(
            key,
            kinetra_protocol::learning_content_digest(std::str::from_utf8(&bytes).expect("JSON")),
        );
        std::fs::write(path, bytes).expect("derived record");
    }
    let mut close = file(f, "close.json");
    let entries = close["payload"]["records"]
        .as_array_mut()
        .expect("close members");
    if pending {
        let end = entries
            .iter()
            .position(|e| e["kind"] == "Request" && e["attempt"] == 15)
            .expect("original final request");
        entries.truncate(end + 1);
    }
    for entry in entries {
        let key = (
            entry["kind"].as_str().expect("kind").to_owned(),
            u16::try_from(entry["attempt"].as_u64().expect("attempt")).expect("index"),
        );
        entry["digest"] = serde_json::json!(changed[&key]);
    }
    let close = crate::BrainRecord(serde_json::from_value(close).expect("derived closure"));
    std::fs::write(
        directory.0.join("close.json"),
        crate::brain_record_store::encode(&close.0).expect("canonical closure"),
    )
    .expect("controlled closure");
    let root = root(f);
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("task"),
    )
    .expect("task");
    let scope = crate::BrainRecordScope::new(task.identity().id(), task.identity().session())
        .expect("scope");
    let id = u128::from_str_radix(file(f, "root.json")["clock"].as_str().expect("clock"), 16)
        .expect("hex");
    let history = crate::BrainClosedHistory::read_from(
        &root,
        &close,
        &directory.0,
        scope,
        kinetra_core::ClockId::new(id).expect("clock"),
    )
    .expect("closed controlled replay");
    (directory, history)
}
#[test]
fn closed_prefix_source_delivery_restores_original_context_and_still_requires_next_response() {
    let (_, f, _, requests) = replay();
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("task"),
    )
    .expect("task");
    let scope = kinetra_core::MemoryScope::new(
        task.identity().principal(),
        kinetra_core::RobotId::new(77).expect("robot"),
    )
    .expect("memory scope");
    let wires = |kind: &str| {
        let mut files = f["model_files"]
            .as_object()
            .expect("files")
            .iter()
            .filter(|(name, _)| {
                name.starts_with(&format!("learning-wires/{kind}-")) && name.ends_with(".wire.json")
            })
            .map(|(name, text)| (name, text.as_str().expect("wire").to_owned()))
            .collect::<Vec<_>>();
        files.sort_by_key(|(name, _)| *name);
        files.into_iter().map(|(_, text)| text).collect::<Vec<_>>()
    };
    let contexts = wires("context");
    let memory = wires("memory");
    let (_directory, history) = derived_history(&f, &requests, false);
    let proof = history
        .verify()
        .expect("complete original decision accounting under derived view");
    assert_eq!(
        (
            proof.accepted_decisions(),
            proof.confirmed_feedback(),
            proof.reserved_tokens()
        ),
        (16, 16, 160_000)
    );
    let delivery = history
        .verify_learning_evidence_results(&task, &contexts, &[], Some((scope, &memory)))
        .expect("four original Context deliveries including after source-linked search");
    assert_eq!(
        (
            delivery.contexts(),
            delivery.reads(),
            delivery.memory_reads()
        ),
        (4, 0, 1)
    );
    let (_pending_directory, pending) = derived_history(&f, &requests, true);
    pending
        .verify()
        .expect("producer may close a pending provider tail");
    assert!(
        pending
            .verify_learning_evidence_results(&task, &contexts, &[], Some((scope, &memory)))
            .is_err(),
        "request15 without response15 cannot prove delivery of Context14"
    );
    assert_eq!(
        pending.closure().tail(),
        crate::BrainJournalTail::PendingProvider
    );
    if let Some(path) = std::env::var_os("KINETRA_SEARCH_OUTCOME_SDK_EVIDENCE") {
        std::fs::write(path,serde_json::json!({"verified":true,"controlled_reprojected_history":true,"accepted_decisions":proof.accepted_decisions(),"confirmed_feedback":proof.confirmed_feedback(),"reserved_tokens":proof.reserved_tokens(),"contexts":delivery.contexts(),"evidence_reads":delivery.reads(),"memory_reads":delivery.memory_reads(),"last_context_delivery_after_search_reference_verified":true,"pending_provider_tail_without_next_response_refused":true,"provider_calls":0,"task_resumed":false,"new_execution":false}).to_string()).expect("SDK evidence");
    }
}
