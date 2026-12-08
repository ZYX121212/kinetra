//! Original r64 cancellation remains unchanged; alternatives add no search or authority.
use super::*;
fn file(f: &serde_json::Value, name: &str) -> serde_json::Value {
    serde_json::from_str(f["model_files"][name].as_str().expect("original file")).expect("JSON")
}
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "learning_reference_alternatives_actual_cancel.json"
    ))
    .expect("r64")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut v = file(f, "root.json");
    v["payload"]["message_window_profile"] = window::learning_reference_alternatives_profile();
    crate::BrainRecord(serde_json::from_value(v).expect("root"))
}
fn offer(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice() else {
        panic!("text")
    };
    serde_json::from_str(text).expect("offer")
}
fn conversation(f: &serde_json::Value) -> BrainConversation {
    let task = crate::learning_context_declaration(
        f["model_files"]["learning-wires/bootstrap-00.wire.json"]
            .as_str()
            .expect("bootstrap"),
    )
    .expect("task");
    BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        file(f, "root.json")["payload"]["original_context"]
            .as_str()
            .expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(90),
    )
    .expect("conversation")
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
    let f = file(f, &format!("attempt-{i:02}-tool-result.json"));
    let text = f["payload"]["original_result"].as_str().expect("result");
    let v: serde_json::Value = serde_json::from_str(text).expect("feedback");
    c.messages
        .push(Message::new(Role::Assistant, response.content).expect("assistant"));
    c.messages.push(
        crate::brain::feedback_message(&call.id, &call.name, text, v["proposal_rejected"] == true)
            .expect("feedback"),
    );
}
fn assert_alternatives(r: &ModelRequest, i: usize) {
    let o = offer(r);
    if i < 6 {
        assert!(o.get("reference_search_alternatives").is_none());
        return;
    }
    let b = &o["reference_search_alternatives"];
    assert_eq!(
        b["searches_at_context"],
        json!({"limit":3,"used":1,"remaining":2})
    );
    assert_eq!(b["context_id"], o["source_stage"]["context_id"]);
    assert_eq!(b["source_scope"], "GitHubPublicRepositoryReadme");
    assert_eq!(b["repository_pages"], 1);
    assert_eq!(b["maximum_candidates"], 2);
    assert_eq!(b["historical_only"], true);
    assert_eq!(b["current_allowance_verified"], false);
    assert_eq!(b["new_allowance"], false);
    assert_eq!(b["execution_authority"], false);
    assert!(r.tools.iter().any(|t| t.name == "cancel_task"));
}
fn replay() -> (Vec<Message>, serde_json::Value, ModelRequest) {
    let f = fixture();
    let mut c = conversation(&f);
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    let mut estimates = Vec::new();
    let mut last = None;
    for i in 0..10 {
        let record = file(&f, &format!("attempt-{i:02}-request.json"));
        let old: ModelRequest =
            serde_json::from_value(record["payload"]["request"].clone()).expect("old45");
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
        c.rules.history = window::HistoryMode::LearningCandidateMaterial;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original45")).expect("JSON"),
            record["payload"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningReferenceAlternatives;
        let new = c.normalized_request().expect("new46");
        assert_eq!(new.tools, old.tools);
        assert_eq!(
            new.messages[..new.messages.len() - 1],
            old.messages[..old.messages.len() - 1]
        );
        estimates.push(crate::brain::input_budget::request_record(&new).expect("original limit")["estimated_input_tokens"].clone());
        assert_alternatives(&new, i);
        window::verify(&root(&f), &new, &c.messages).expect("cold new view");
        if i == 9 {
            last = Some((c.messages.clone(), new));
        }
        append(&mut c, &f, i);
    }
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    let (messages, last) = last.expect("original cancel input");
    if let Some(path) = std::env::var_os("KINETRA_REFERENCE_ALTERNATIVES_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_inputs_exact":10,"new_estimates":estimates,"last_request":last,"native_tools_and_historical_messages_unchanged":true,"original_search_limit":3,"original_searches":1,"historical_searches_remaining":2,"original_cancel_not_reversed":true,"provider_calls":0,"new_reservations":0,"task_resumed":false}).to_string()).expect("evidence");
    }
    (messages, f, last)
}
#[test]
fn original_ten_inputs_restore_and_review_keeps_search_alternatives_without_renewal_or_forced_retry()
 {
    let _ = replay();
}
#[test]
fn rehashed_search_balance_and_invalid_newest_context_do_not_replace_originals() {
    let (messages, f, new) = replay();
    let mut forged = new.clone();
    let mut o = offer(&forged);
    o["reference_search_alternatives"]["searches_at_context"]["remaining"] = json!(3);
    forged.messages.last_mut().expect("offer").content = vec![ContentPart::text(o.to_string())];
    let digest = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(forged.messages.last().expect("offer")).expect("JSON"),
    );
    forged
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] = json!(digest);
    assert!(window::verify(&root(&f), &forged, &messages).is_err());
    let mut invalid = messages.clone();
    let [ContentPart::ToolResult(r)] = invalid[2 + 5 * 2 + 1].content.as_mut_slice() else {
        panic!("Context")
    };
    r.content = vec![ContentPart::text("{}")];
    assert!(window::reference_alternatives_budget(&invalid).is_none());
    let mut invalid = messages;
    let [ContentPart::ToolResult(r)] = invalid[2 + 5 * 2 + 1].content.as_mut_slice() else {
        panic!("Context")
    };
    r.is_error = true;
    assert!(window::reference_alternatives_budget(&invalid).is_none());
}
