//! Original exhausted research task; new views are never a resumed task.
use super::*;
#[test]
fn exhausted_real_task_reconstructs_and_new_offer_exposes_exact_span_coverage_and_balance() {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_research_choice_actual_loop.json"))
            .expect("original real task");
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
    .expect("pure conversation");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    c.rules.history = window::HistoryMode::LearningResearchChoice;
    let mut checked = 0;
    let mut last = None;
    for (n, row) in f["turns"].as_array().expect("turns").iter().enumerate() {
        let original: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("original");
        let kinds = original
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
        c.rules.history = window::HistoryMode::LearningStrictTools;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("unchanged37")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningResearchChoice;
        let current = c.normalized_request().expect("new view");
        crate::brain::input_budget::request_record(&current).expect("original8000 input limit");
        let mut payload = f["root"].clone();
        payload["message_window_profile"] = window::learning_research_choice_profile();
        let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"));
        window::verify(&root, &current, &c.messages).expect("rederive full new view");
        if n >= 7 {
            check_choice(&current, &root, &c.messages, n);
            checked += 1;
            last = Some(current);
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
            .expect("call");
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("feedback");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, raw, false).expect("feedback"),
        );
    }
    assert_eq!(checked, 17);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_RESEARCH_CHOICE_EVIDENCE") {
        std::fs::write(path,json!({"original_requests_reconstructed":24,"new_views_verified":24,"read_decisions_checked":checked,"last_new_view":last,"new_provider_calls":0,"new_reservations":0,"old_task_resumed":false}).to_string()).expect("evidence");
    }
}

fn check_choice(current: &ModelRequest, root: &crate::BrainRecord, messages: &[Message], n: usize) {
    let [ContentPart::Text { text }] = current.messages.last().expect("offer").content.as_slice()
    else {
        panic!("text")
    };
    let offer: serde_json::Value = serde_json::from_str(text).expect("offer");
    let decision = &offer["research_choice"];
    assert_eq!(decision["model_calls"]["limit"], 24);
    assert_eq!(decision["model_calls"]["used_at_last_receipt"], n);
    assert_eq!(decision["model_calls"]["remaining_at_last_receipt"], 24 - n);
    let selection = &offer["retained_reference_selection"];
    assert_eq!(
        selection["offset"],
        decision["text_in_this_input"]["offset"]
    );
    assert_eq!(
        selection["document_handle"],
        decision["text_in_this_input"]["document_handle"]
    );
    assert_eq!(
        selection["offset"].as_u64().expect("offset")
            + selection["maximum_bytes"].as_u64().expect("length"),
        decision["text_in_this_input"]["next_offset"]
    );
    assert_eq!(decision["execution_authority"], false);
    if n >= 11 {
        assert_eq!(
            decision["documents"][0]["next_uncovered_offset"],
            serde_json::Value::Null
        );
    }
    let mut changed = current.clone();
    let [ContentPart::Text { text }] = changed
        .messages
        .last_mut()
        .expect("offer")
        .content
        .as_mut_slice()
    else {
        panic!("text")
    };
    let mut forged = offer;
    forged["research_choice"]["model_calls"]["remaining_at_last_receipt"] = json!(24);
    *text = forged.to_string();
    changed
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] =
        json!(kinetra_protocol::learning_content_digest(
            &serde_json::to_string(changed.messages.last().expect("offer")).expect("json")
        ));
    assert!(window::verify(root, &changed, messages).is_err());
}
