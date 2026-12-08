//! Frozen r62 Candidate horizon and lossless literal slices; no provider.
use super::*;
fn file(f: &serde_json::Value, name: &str) -> serde_json::Value {
    serde_json::from_str(f["model_files"][name].as_str().expect("original file")).expect("JSON")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut v = file(f, "root.json");
    v["payload"]["message_window_profile"] = window::learning_candidate_budget_profile();
    crate::BrainRecord(serde_json::from_value(v).expect("root"))
}
fn offer(request: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = request.messages.last().expect("offer").content.as_slice()
    else {
        panic!("text")
    };
    serde_json::from_str(text).expect("offer")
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
        .expect("result");
    let value: serde_json::Value = serde_json::from_str(text).expect("JSON");
    c.messages
        .push(Message::new(Role::Assistant, response.content).expect("assistant"));
    c.messages.push(
        crate::brain::feedback_message(
            &call.id,
            &call.name,
            text,
            value["proposal_rejected"] == true,
        )
        .expect("feedback"),
    );
}
fn replay() -> (BrainConversation, serde_json::Value, ModelRequest) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_candidate_budget_actual_capacity.json"
    ))
    .expect("r62");
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("bootstrap"),
    )
    .expect("task");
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
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    let mut estimates = Vec::new();
    for i in 0..21 {
        let row = file(&f, &format!("attempt-{i:02}-request.json"));
        let old: ModelRequest =
            serde_json::from_value(row["payload"]["request"].clone()).expect("request");
        c.offered = AllowedTools::new(
            &old.tools
                .iter()
                .map(|t| {
                    *original_tools()
                        .iter()
                        .find(|k| k.name() == t.name)
                        .expect("kind")
                })
                .collect::<Vec<_>>(),
        )
        .expect("offer");
        c.rules.history = window::HistoryMode::LearningReviewCorrection;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original43")).expect("JSON"),
            row["payload"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningCandidateBudget;
        let new = c.normalized_request().expect("new44");
        assert_eq!(new.tools, old.tools);
        estimates.push(crate::brain::input_budget::request_record(&new).expect("bounded prior input")["estimated_input_tokens"].clone());
        window::verify(&root(&f), &new, &c.messages).expect("cold new view");
        if i >= 19 {
            assert_eq!(offer(&new)["candidate_call_budget"]["remaining"], 24 - i);
        }
        append(&mut c, &f, i);
    }
    c.rules.history = window::HistoryMode::LearningReviewCorrection;
    let old = c.normalized_request().expect("old frontier");
    assert_eq!(serde_json::to_value(&old).expect("JSON"), f["frontier"]);
    assert!(crate::brain::input_budget::request_record(&old).is_err());
    c.rules.history = window::HistoryMode::LearningCandidateBudget;
    let new = c.normalized_request().expect("new frontier");
    let budget = crate::brain::input_budget::request_record(&new);
    if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_BUDGET_EVIDENCE") {
        std::fs::write(
            path,
            json!({"new_frontier":new,"budget":format!("{budget:?}")}).to_string(),
        )
        .expect("diagnostic");
    }
    let budget = budget.expect("new frontier fits original8000");
    window::verify(&root(&f), &new, &c.messages).expect("cold frontier");
    assert_eq!(
        window::correction_restore(&new.messages).expect("new restored")[..new.messages.len() - 1],
        window::correction_restore(&old.messages).expect("old restored")[..old.messages.len() - 1]
    );
    let current = offer(&new);
    let calls = &current["candidate_call_budget"];
    assert_eq!(calls["original_limit"], 24);
    assert_eq!(calls["completed"], 21);
    assert_eq!(calls["remaining"], 3);
    assert_eq!(calls["nominal_minimum"], 5);
    assert_eq!(calls["new_allowance"], false);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_BUDGET_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_inputs_exact":21,"prior_estimates":estimates,"new_frontier":new,"input_budget":budget,"whole_original_history_restored":true,"call_horizon":{"original_limit":24,"used":21,"remaining":3,"nominal_minimum":5},"new_provider_calls":0,"new_reservations":0,"ended_task_resumed":false}).to_string()).expect("evidence");
    }
    (c, f, new)
}
#[test]
fn original_twenty_one_inputs_and_frontier_restore_exactly_and_candidate_horizon_never_resets() {
    let _ = replay();
}
fn poison(value: &mut serde_json::Value) -> bool {
    if value.get("$json_slice").is_some() {
        value["$json_slice"] = json!([511, 512]);
        return true;
    }
    match value {
        serde_json::Value::Array(a) => a.iter_mut().any(poison),
        serde_json::Value::Object(o) => o.values_mut().any(poison),
        _ => false,
    }
}
#[test]
fn changed_slice_rehashed_call_balance_and_newest_invalid_context_cannot_replace_originals() {
    let (c, f, new) = replay();
    let mut forged = new.clone();
    let [ContentPart::Text { text }] = forged.messages[2].content.as_mut_slice() else {
        panic!("frame")
    };
    let mut value: serde_json::Value = serde_json::from_str(text).expect("frame");
    assert!(poison(&mut value));
    *text = value.to_string();
    assert!(window::correction_restore(&forged.messages).is_err());
    let mut forged = new.clone();
    let mut value = offer(&forged);
    value["candidate_call_budget"]["remaining"] = json!(24);
    forged.messages.last_mut().expect("offer").content = vec![ContentPart::text(value.to_string())];
    forged
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] =
        json!(kinetra_protocol::learning_content_digest(
            &serde_json::to_string(forged.messages.last().expect("offer")).expect("JSON")
        ));
    assert!(window::verify(&root(&f), &forged, &c.messages).is_err());
    let mut messages = c.messages.clone();
    let [ContentPart::ToolResult(result)] = messages[2 + 18 * 2 + 1].content.as_mut_slice() else {
        panic!("context")
    };
    result.content = vec![ContentPart::text("{}")];
    assert!(window::candidate_budget_balance(&messages).is_none());
}
