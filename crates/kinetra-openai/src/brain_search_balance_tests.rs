//! Cancelled real task: exact old views and a new finite Search/Cancel decision view.
use super::*;
fn recorded() -> (BrainConversation, serde_json::Value, ModelRequest) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_search_balance_actual_cancellation.json"
    ))
    .expect("original r58");
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("original task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(60),
    )
    .expect("pure conversation");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    for (n, row) in f["turns"].as_array().expect("turns").iter().enumerate() {
        let old: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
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
        c.rules.history = window::HistoryMode::LearningReviewDuplicates;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("unchanged39")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningSearchBalance;
        let new = c.normalized_request().expect("new view");
        crate::brain::input_budget::request_record(&new).expect("unchanged8000 guard");
        if n == 6 {
            return (c, f, new);
        }
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("response");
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
            .expect("native call");
        if call.name == "search_references" {
            let parsed = c
                .parse_offered(&call.name, &call.arguments.to_string(), "same-query")
                .expect("no query rewrite");
            let crate::ToolArguments::SearchReferences { query } = parsed.arguments() else {
                panic!("search")
            };
            assert_eq!(
                query,
                call.arguments["query"].as_str().expect("exact query")
            );
        }
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("original feedback");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, raw, false).expect("feedback"),
        );
    }
    panic!("all7 original inputs required")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_search_balance_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"))
}
fn offer(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice() else {
        panic!("text")
    };
    serde_json::from_str(text).expect("JSON")
}
#[test]
fn original_cancel_reconstructs_and_search_offer_has_typed_original_balances_without_retry() {
    let (c, f, new) = recorded();
    window::verify(&root(&f), &new, &c.messages).expect("rederived view");
    let v = offer(&new);
    let recovery = &v["research_recovery"];
    let b = &recovery["budget_at_last_context"];
    assert_eq!(
        v["offered_tools"],
        json!(["search_references", "cancel_task"])
    );
    assert_eq!(b["searches"], json!({"limit":3,"used":1,"remaining":2}));
    assert_eq!(
        b["model_calls"],
        json!({"limit":24,"used":6,"remaining":18})
    );
    assert_eq!(b["historical_only"], true);
    assert_eq!(b["current_allowance_verified"], false);
    assert_eq!(b["new_allowance"], false);
    assert_eq!(recovery["cancelled_task_resumable"], false);
    assert_eq!(recovery["execution_authority"], false);
    assert_eq!(
        v["research_query_decision"]["observed"]["declared_readme_response_bytes"],
        json!([512_000, 379_829])
    );
    let bootstrap: serde_json::Value =
        serde_json::from_str(f["bootstrap_utf8"].as_str().expect("bootstrap")).expect("JSON");
    assert_eq!(b["source_task_id"], bootstrap["task_id"]);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_SEARCH_BALANCE_EVIDENCE") {
        std::fs::write(path,json!({"original_inputs_exact":7,"new_current_request":new,"input_budget":crate::brain::input_budget::request_record(&new).expect("budget"),"exact_query_preserved":true,"new_provider_calls":0,"new_reservations":0,"cancelled_task_resumed":false}).to_string()).expect("evidence");
    }
}
#[test]
fn malformed_or_newer_unavailable_context_never_falls_back_to_old_budget() {
    let (mut c, _, _) = recorded();
    assert!(window::search_budget_snapshot(&c.messages).is_some());
    let [ContentPart::ToolResult(result)] = c
        .messages
        .last_mut()
        .expect("Context result")
        .content
        .as_mut_slice()
    else {
        panic!("result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let original = text.clone();
    let mut v: serde_json::Value = serde_json::from_str(text).expect("Context");
    v["original_packet"]["usage"][5] = json!(0);
    *text = v.to_string();
    assert!(window::search_budget_snapshot(&c.messages).is_none());
    let [ContentPart::ToolResult(result)] = c
        .messages
        .last_mut()
        .expect("result")
        .content
        .as_mut_slice()
    else {
        panic!("result")
    };
    result.content = vec![ContentPart::text(original)];
    assert!(window::search_budget_snapshot(&c.messages).is_some());
    let mut call = match &c.messages[c.messages.len() - 2].content[0] {
        ContentPart::ToolCall(c) => c.clone(),
        _ => panic!("call"),
    };
    call.id = "latest-refused-context".into();
    c.messages.push(
        Message::new(Role::Assistant, vec![ContentPart::ToolCall(call.clone())])
            .expect("assistant"),
    );
    c.messages.push(
        crate::brain::feedback_message(
            &call.id,
            &call.name,
            r#"{"context_projection":"learning-context-refusal-v1","available":false}"#,
            false,
        )
        .expect("refusal"),
    );
    assert!(window::search_budget_snapshot(&c.messages).is_none());
}
#[test]
fn resealed_budget_or_query_offer_cannot_override_original_history() {
    let (c, f, new) = recorded();
    for mode in 0..2 {
        let mut changed = new.clone();
        let mut value = offer(&changed);
        if mode == 0 {
            value["research_recovery"]["budget_at_last_context"]["searches"]["remaining"] =
                json!(3);
        } else {
            value["research_query_decision"]["observed"]["original_public_query"] =
                json!("forged query");
        }
        changed.messages.last_mut().expect("offer").content =
            vec![ContentPart::text(value.to_string())];
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["current_request_offer"]["offer_message_sha256"] =
            json!(kinetra_protocol::learning_content_digest(
                &serde_json::to_string(changed.messages.last().expect("offer")).expect("json")
            ));
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
    }
}
