//! Original r61 quote/schema refusal and its unadmitted next input; no provider.
use super::*;
fn offer(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice() else {
        panic!("text")
    };
    serde_json::from_str(text).expect("offer")
}
fn file(f: &serde_json::Value, name: &str) -> serde_json::Value {
    serde_json::from_str(f["model_files"][name].as_str().expect("raw file")).expect("JSON")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut r = file(f, "root.json");
    r["payload"]["message_window_profile"] = window::learning_review_correction_profile();
    crate::BrainRecord(serde_json::from_value(r).expect("root"))
}
fn conversation(f: &serde_json::Value) -> BrainConversation {
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("bootstrap"),
    )
    .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        file(f, "root.json")["payload"]["original_context"]
            .as_str()
            .expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(90),
    )
    .expect("conversation");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    c.rules.history = window::HistoryMode::LearningReviewCorrection;
    c
}
fn append_pair(c: &mut BrainConversation, f: &serde_json::Value, i: usize) {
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
        .expect("feedback");
    let v: serde_json::Value = serde_json::from_str(text).expect("JSON");
    c.messages
        .push(Message::new(Role::Assistant, response.content).expect("assistant"));
    c.messages.push(
        crate::brain::feedback_message(&call.id, &call.name, text, v["proposal_rejected"] == true)
            .expect("feedback"),
    );
}
fn replay() -> (BrainConversation, serde_json::Value, ModelRequest) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_review_correction_actual_capacity.json"
    ))
    .expect("original r61");
    let mut c = conversation(&f);
    let mut estimates = Vec::new();
    for i in 0..12 {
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
        c.rules.history = window::HistoryMode::LearningCandidateReference;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("old42")).expect("JSON"),
            row["payload"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningReviewCorrection;
        let new = c.normalized_request().expect("new43");
        assert_eq!(new.tools, old.tools);
        let b = crate::brain::input_budget::request_record(&new).expect("original8000 bound");
        estimates.push(b["estimated_input_tokens"].clone());
        window::verify(&root(&f), &new, &c.messages).expect("cold view rederivation");
        if i == 11 {
            assert_eq!(
                offer(&new)["review_correction"]["reason"],
                "QuotedTextNotInSelectedSource"
            );
            assert_eq!(
                offer(&new)["review_correction"]["text_utf8_bytes"]["quoted_text"],
                287
            );
        }
        append_pair(&mut c, &f, i);
    }
    c.rules.history = window::HistoryMode::LearningCandidateReference;
    let old = c.normalized_request().expect("old frontier");
    assert_eq!(serde_json::to_value(&old).expect("JSON"), f["frontier"]);
    assert!(crate::brain::input_budget::request_record(&old).is_err());
    c.rules.history = window::HistoryMode::LearningReviewCorrection;
    let new = c.normalized_request().expect("new frontier");
    let budget = crate::brain::input_budget::request_record(&new);
    if budget.is_err()
        && let Some(path) = std::env::var_os("KINETRA_REVIEW_CORRECTION_EVIDENCE")
    {
        std::fs::write(path, json!({"unadmitted_request":new}).to_string()).expect("diagnostic");
    }
    let budget = budget.expect("new frontier within original8000");
    window::verify(&root(&f), &new, &c.messages).expect("derived new frontier");
    assert_eq!(
        window::correction_restore(&new.messages).expect("restored")[..new.messages.len() - 1],
        window::correction_unpool(&old.messages).expect("old frame")[..old.messages.len() - 1]
    );
    let v = offer(&new);
    assert_eq!(v["review_correction"]["reason"], "LocalSchemaRejection");
    assert_eq!(
        v["review_correction"]["text_utf8_bytes"]["quoted_text"],
        647
    );
    assert_eq!(v["review_correction"]["maximum_each"], 512);
    assert_eq!(v["review_correction"]["execution_authority"], false);
    assert_eq!(new.tools, old.tools);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_REVIEW_CORRECTION_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_inputs_exact":12,"new_frontier":new,"input_budget":budget,"prior_new_estimates":estimates,"whole_historical_messages_restored_exact":true,"source_and_native_arguments_unchanged":true,"provider_calls":0,"new_reservations":0,"ended_task_resumed":false}).to_string()).expect("evidence");
    }
    (c, f, new)
}
#[test]
fn original_schema_correction_frontier_restores_whole_messages_and_fits_without_quote_rewrite() {
    let _ = replay();
}
#[test]
fn changed_schema_names_duplicate_turns_or_rehashed_correction_counts_cannot_replace_originals() {
    let (c, f, new) = replay();
    let unpooled = window::correction_unpool(&new.messages).expect("unpool");
    let [ContentPart::Text { text }] = unpooled[2].content.as_slice() else {
        panic!("frame")
    };
    let original: serde_json::Value = serde_json::from_str(text).expect("frame");
    assert!(original["correction_schemas"].is_object());
    for n in 0..4 {
        let mut messages = unpooled.clone();
        let mut v = original.clone();
        match n {
            0 => v["correction_schemas"]["version"] = json!(2),
            1 => v["correction_schemas"]["turns"] = json!([11, 11]),
            2 => {
                v["entries"]
                    .as_array_mut()
                    .expect("entries")
                    .iter_mut()
                    .find(|e| e["turn"] == 11)
                    .expect("rejection")["result"]["expected_tools"]["names"][0] =
                    json!("execute_dance_candidate");
            }
            _ => v["correction_schemas"]["original_frame_sha256"] = json!("0".repeat(64)),
        }
        messages[2].content = vec![ContentPart::text(v.to_string())];
        assert!(window::correction_restore(&messages).is_err());
    }
    let mut forged = new.clone();
    let mut v = offer(&forged);
    v["review_correction"]["text_utf8_bytes"]["quoted_text"] = json!(512);
    forged.messages.last_mut().expect("offer").content = vec![ContentPart::text(v.to_string())];
    let digest = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(forged.messages.last().expect("offer")).expect("JSON"),
    );
    forged
        .metadata
        .get_mut("kinetra_state_window")
        .expect("metadata")["current_request_offer"]["offer_message_sha256"] = json!(digest);
    assert!(window::verify(&root(&f), &forged, &c.messages).is_err());
}
