//! Exact original provider record and refused post-review Context; no task resumption.
use super::*;
fn recorded() -> (BrainConversation, serde_json::Value) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_review_duplicates_actual_capacity.json"
    ))
    .expect("original r55");
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(60),
    )
    .expect("pure view");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    for row in f["turns"].as_array().expect("turns") {
        let request: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let kinds = request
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
        c.rules.history = window::HistoryMode::LearningResearchChoice;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original38")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningReviewDuplicates;
        crate::brain::input_budget::request_record(&c.normalized_request().expect("new39"))
            .expect("same input guard");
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
            .expect("call");
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("result");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, raw, false).expect("feedback"),
        );
    }
    c.offered = AllowedTools::new(&[ToolKind::ReadContext]).expect("actual next offer");
    (c, f)
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_review_duplicates_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"))
}
#[test]
fn real_post_review_capacity_is_repaired_by_exact_reversible_duplicates_only() {
    let (mut c, f) = recorded();
    c.rules.history = window::HistoryMode::LearningResearchChoice;
    let old = c.normalized_request().expect("original next builds");
    assert_eq!(
        serde_json::to_value(&old).expect("value"),
        f["unadmitted_next_request"]
    );
    assert!(matches!(
        crate::brain::input_budget::request_record(&old),
        Err(OpenAiError::Capacity)
    ));
    c.rules.history = window::HistoryMode::LearningReviewDuplicates;
    let new = c.normalized_request().expect("new next");
    let budget = crate::brain::input_budget::request_record(&new).expect("same8000 bound");
    window::verify(&root(&f), &new, &c.messages).expect("rederived current view");
    assert_eq!(
        serde_json::to_value(
            window::literal_source_expanded_messages(&new.messages).expect("restore new")
        )
        .expect("value"),
        serde_json::to_value(
            window::literal_source_expanded_messages(&old.messages).expect("restore original")
        )
        .expect("value")
    );
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_REVIEW_DUPLICATES_EVIDENCE") {
        std::fs::write(path,json!({"original_inputs_exact":11,"new_next_context_request":new,"input_budget":budget,"old_estimate":8117,"old_limit":8000,"expanded_messages_equal":true,"new_provider_calls":0,"new_reservations":0,"old_task_resumed":false}).to_string()).expect("evidence");
    }
}
#[test]
fn duplicate_markers_and_source_tampering_are_not_accepted_after_outer_resealing() {
    let (c, f) = recorded();
    let new = c.normalized_request().expect("new view");
    for mode in 0..4 {
        let mut changed = new.clone();
        if mode == 0 {
            let [ContentPart::Text { text }] = changed.messages[3].content.as_mut_slice() else {
                panic!("source")
            };
            text.push('x');
        } else {
            let [ContentPart::Text { text }] = changed.messages[2].content.as_mut_slice() else {
                panic!("frame")
            };
            let mut frame: serde_json::Value = serde_json::from_str(text).expect("frame");
            if mode == 1 {
                frame["review_duplicates"]["reviews"][0]["source"] = json!(false);
            } else if mode == 2 {
                let row = frame["review_duplicates"]["reviews"][0].clone();
                frame["review_duplicates"]["reviews"]
                    .as_array_mut()
                    .expect("rows")
                    .push(row);
            } else {
                let e = frame["entries"]
                    .as_array_mut()
                    .expect("entries")
                    .iter_mut()
                    .find(|e| e["turn"] == 10)
                    .expect("review");
                e["proposed_arguments"]["movement_idea"] = json!("forged movement");
            }
            *text = frame.to_string();
        }
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["projected_messages_sha256"] =
            json!(kinetra_protocol::learning_content_digest(
                &serde_json::to_string(&changed.messages[..4]).expect("json")
            ));
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
        assert!(window::literal_source_expanded_messages(&changed.messages).is_err());
    }
}
