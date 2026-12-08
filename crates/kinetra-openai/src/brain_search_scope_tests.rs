//! Reconstruct every r46 input before testing the new, unadmitted query view.
use super::*;
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("learning_scope_actual_cancel.json")).expect("original r46")
}
fn original_tools() -> [ToolKind; 11] {
    [
        ToolKind::DiscoverCapabilities,
        ToolKind::SearchReferences,
        ToolKind::SubmitDanceCandidate,
        ToolKind::TrialDanceCandidate,
        ToolKind::ExecuteDanceCandidate,
        ToolKind::CancelTask,
        ToolKind::ReadMemory,
        ToolKind::ReadContext,
        ToolKind::ReadEvidence,
        ToolKind::ReadResearchDocument,
        ToolKind::ReviewResearchReference,
    ]
}
fn source() -> (Vec<ModelRequest>, Vec<Message>, serde_json::Value) {
    let f = fixture();
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("pure representation");
    let mut views = Vec::new();
    for row in f["turns"].as_array().expect("turns") {
        let r: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let kinds = r
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("tool")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&kinds).expect("offer");
        c.rules.history = window::HistoryMode::LearningResearchDecision;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("v32")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningSearchScope;
        views.push(c.normalized_request().expect("v33"));
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("original");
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
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(
                &call.id,
                &call.name,
                row["tool-result"]["original_result"]
                    .as_str()
                    .expect("result"),
                false,
            )
            .expect("result"),
        );
    }
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    (views, c.messages, f)
}
fn offer(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice() else {
        panic!("text")
    };
    serde_json::from_str(text).expect("json")
}
#[test]
fn original_r46_replays_and_zero_result_conjunction_extension_is_visible_without_rewriting() {
    let (views, messages, f) = source();
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_search_scope_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("pure root"));
    let mut budgets = Vec::new();
    for (i, r) in views.iter().enumerate() {
        let old = &f["turns"][i]["request"]["request"];
        assert_eq!(
            serde_json::to_value(&r.messages[..2]).expect("initial"),
            serde_json::to_value(&old["messages"].as_array().expect("original")[..2])
                .expect("original")
        );
        assert_eq!(
            serde_json::to_value(&r.generation).expect("generation"),
            old["generation"]
        );
        assert_eq!(
            serde_json::to_value(&r.provider_options).expect("provider"),
            old["provider_options"]
        );
        assert_eq!(
            serde_json::to_value(&r.tool_choice).expect("choice"),
            old["tool_choice"]
        );
        budgets.push(crate::brain::input_budget::request_record(r).expect("original budget"));
        window::verify(&root, r, &messages[..2 + 2 * i]).expect("rederive");
    }
    assert_eq!(
        offer(&views[4])["research_search_scope"]["original_searches"],
        json!([])
    );
    let h = &offer(&views[8])["research_search_scope"]["original_searches"];
    assert_eq!(h.as_array().expect("history").len(), 2);
    assert_eq!(
        h[0]["original_query"],
        "stopped-motion planar dance choreography"
    );
    assert!(
        h[0]["simple_conjunction"].is_null(),
        "hyphens deliberately opaque"
    );
    assert_eq!(
        h[1]["simple_conjunction"]["exact_positive_terms"],
        json!(["planar", "dance", "choreography"])
    );
    assert!(
        offer(&views[10]).get("research_search_scope").is_none(),
        "cancel offers no search"
    );
    if let Some(path) = std::env::var_os("KINETRA_SEARCH_SCOPE_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_requests_reconstructed":11,"controlled_requests":views,"input_budgets":budgets,"final_original_searches":window::search_scope_observations(&messages),"original_messages":messages,"new_provider_calls":0,"new_reservations":0,"source_task_resumed":false}).to_string()).expect("controlled views");
    }
}
#[test]
fn lexical_relation_uses_original_complete_zero_page_and_never_claims_new_search_results() {
    let (_, messages, _) = source();
    // Last original search is available in history even though its next offer is cancel.
    let value = window::search_scope_observations(&messages).expect("known bounded history");
    assert_eq!(value[2]["strict_extension_of_zero_attempts"], json!([7]));
    assert_eq!(
        value[2]["original_query"],
        "planar dance choreography movement"
    );
}
#[test]
fn resealing_a_fabricated_search_comparison_does_not_make_it_valid() {
    let (views, messages, f) = source();
    let mut request = views[8].clone();
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_search_scope_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"));
    let [ContentPart::Text { text }] = request
        .messages
        .last_mut()
        .expect("offer")
        .content
        .as_mut_slice()
    else {
        panic!("text")
    };
    let mut value: serde_json::Value = serde_json::from_str(text).expect("data");
    value["research_search_scope"]["query_rewritten"] = json!(true);
    *text = value.to_string();
    let sha = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(request.messages.last().expect("offer")).expect("serialize"),
    );
    request
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] = json!(sha);
    assert!(window::verify(&root, &request, &messages[..18]).is_err());
}
