//! Frozen r63 Candidate working material and reversible byte tables; no provider.
use super::*;
fn file(f: &serde_json::Value, name: &str) -> serde_json::Value {
    serde_json::from_str(f["model_files"][name].as_str().expect("original file")).expect("JSON")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut v = file(f, "root.json");
    v["payload"]["message_window_profile"] = window::learning_candidate_material_profile();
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
fn assert_original_review(f: &serde_json::Value, new: &ModelRequest) {
    let response: ModelResponse =
        serde_json::from_value(file(f, "attempt-12-response.json")["payload"].clone())
            .expect("review");
    let call = response
        .content
        .iter()
        .find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c)
            } else {
                None
            }
        })
        .expect("review call");
    let o = offer(new);
    let material = &o["original_model_review"];
    for key in ["movement_idea", "body_adaptation"] {
        assert_eq!(material[key], call.arguments[key]);
    }
    assert_eq!(material["interpretation_only"], true);
    assert_eq!(material["source"], "source_stage");
    assert_eq!(o["execution_authority"], false);
    assert_eq!(o["candidate_schema_guidance"]["candidate_supplied"], false);
}
fn replay() -> (BrainConversation, serde_json::Value, ModelRequest) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_candidate_material_actual_capacity.json"
    ))
    .expect("r63");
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
    for i in 0..17 {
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
        c.rules.history = window::HistoryMode::LearningCandidateBudget;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original44")).expect("JSON"),
            row["payload"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningCandidateMaterial;
        let new = c.normalized_request().expect("new45");
        assert_eq!(new.tools, old.tools);
        estimates.push(crate::brain::input_budget::request_record(&new).expect("bounded prior input")["estimated_input_tokens"].clone());
        window::verify(&root(&f), &new, &c.messages).expect("cold new view");
        if i >= 14 {
            assert_eq!(offer(&new)["candidate_call_budget"]["remaining"], 24 - i);
        }
        if i >= 14 {
            assert_original_review(&f, &new);
        }
        append(&mut c, &f, i);
    }
    c.rules.history = window::HistoryMode::LearningCandidateBudget;
    let old = c.normalized_request().expect("old frontier");
    assert_eq!(serde_json::to_value(&old).expect("JSON"), f["frontier"]);
    assert!(crate::brain::input_budget::request_record(&old).is_err());
    c.rules.history = window::HistoryMode::LearningCandidateMaterial;
    let new = c.normalized_request().expect("new frontier");
    let budget = crate::brain::input_budget::request_record(&new);
    if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_MATERIAL_EVIDENCE") {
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
    assert_eq!(calls["completed"], 17);
    assert_eq!(calls["remaining"], 7);
    assert_eq!(calls["nominal_minimum"], 5);
    assert_eq!(calls["new_allowance"], false);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_MATERIAL_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_inputs_exact":17,"prior_estimates":estimates,"new_frontier":new,"input_budget":budget,"whole_original_history_restored":true,"call_horizon":{"original_limit":24,"used":17,"remaining":7,"nominal_minimum":5},"new_provider_calls":0,"new_reservations":0,"ended_task_resumed":false}).to_string()).expect("evidence");
    }
    (c, f, new)
}
#[test]
fn original_seventeen_inputs_restore_and_original_model_working_material_stays_visible() {
    let _ = replay();
}

#[test]
fn changed_byte_table_rehashed_working_text_and_invalid_newest_context_are_rejected() {
    let (c, f, new) = replay();
    let mut forged = new.clone();
    let [ContentPart::Text { text }] = forged.messages[2].content.as_mut_slice() else {
        panic!("frame")
    };
    let mut value: serde_json::Value = serde_json::from_str(text).expect("frame");
    let replacement = if value["bytes_base85"]["values"][0] == "0".repeat(20) {
        format!("{}1", "0".repeat(19))
    } else {
        "0".repeat(20)
    };
    value["bytes_base85"]["values"][0] = json!(replacement);
    *text = value.to_string();
    assert!(window::correction_restore(&forged.messages).is_err());
    let mut forged = new.clone();
    let mut value = offer(&forged);
    value["original_model_review"]["body_adaptation"] = json!("unrelated working text");
    forged.messages.last_mut().expect("offer").content = vec![ContentPart::text(value.to_string())];
    let digest = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(forged.messages.last().expect("offer")).expect("JSON"),
    );
    forged
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] = json!(digest);
    assert!(window::verify(&root(&f), &forged, &c.messages).is_err());
    let mut messages = c.messages.clone();
    let [ContentPart::ToolResult(result)] = messages[2 + 13 * 2 + 1].content.as_mut_slice() else {
        panic!("Context")
    };
    result.content = vec![ContentPart::text("{}")];
    assert!(window::candidate_working_review(&messages).is_none());
    let mut messages = c.messages.clone();
    let call = messages[2 + 12 * 2]
        .content
        .iter_mut()
        .find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c)
            } else {
                None
            }
        })
        .expect("original review");
    call.arguments["movement_idea"] = json!("different original model idea");
    call.raw_arguments = None;
    assert!(window::candidate_working_review(&messages).is_none());
}
