//! Original r45 cancellation and source-query role guidance, with no new searches.
use super::*;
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
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_search_actual_cancel.json"))
            .expect("original r45 history");
    let original =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("model"),
        &original,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("unadmitted representation");
    let mut views = Vec::new();
    for row in f["turns"].as_array().expect("twelve turns") {
        let original: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let kinds = original
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("original tool")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&kinds).expect("offer");
        c.rules.history = window::HistoryMode::LearningReviewArguments;
        let legacy = c.normalized_request().expect("exact v31");
        assert_eq!(
            serde_json::to_value(legacy).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningResearchDecision;
        views.push(c.normalized_request().expect("new view"));
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("accepted original");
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
                    .expect("original result"),
                false,
            )
            .expect("feedback"),
        );
    }
    assert_eq!(c.usage().turns, 0);
    assert_eq!(c.usage().tokens, 0);
    (views, c.messages, f)
}
fn offer(request: &ModelRequest) -> serde_json::Value {
    match request.messages.last().expect("offer").content.as_slice() {
        [ContentPart::Text { text }] => serde_json::from_str(text).expect("value"),
        _ => panic!("offer"),
    }
}
#[test]
fn original_cancel_replays_and_current_search_separates_memory_and_observed_response_bounds() {
    let (views, messages, f) = source();
    let first = offer(&views[4]);
    assert_eq!(
        first["research_query_decision"]["observed"]["outcome"],
        "NotSearched"
    );
    assert_eq!(
        first["research_query_decision"]["observed"]["last_requested_memory_query"],
        "stopped-motion-v1"
    );
    let no_page = offer(&views[7]);
    let data = &no_page["research_query_decision"]["observed"];
    assert_eq!(data["outcome"], "NoEligibleOnPage");
    assert_eq!(data["contains_exact_last_memory_query"], true);
    assert_eq!(
        data["original_public_query"],
        "stopped-motion-v1 planar dance movement reference in:readme"
    );
    let oversized = offer(&views[9]);
    let data = &oversized["research_query_decision"]["observed"];
    assert_eq!(data["outcome"], "NoRetainableCandidates");
    assert_eq!(
        data["declared_readme_response_bytes"],
        json!([512_000, 136_301])
    );
    assert_eq!(data["contains_exact_last_memory_query"], false);
    assert!(offer(&views[8]).get("research_query_decision").is_none());
    assert!(offer(&views[11]).get("research_query_decision").is_none());
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_research_decision_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("pure v32 assertion"));
    let mut budgets = Vec::new();
    for (i, r) in views.iter().enumerate() {
        let budget = crate::brain::input_budget::request_record(r).expect("original budget");
        budgets.push(budget);
        let old: &serde_json::Value = &f["turns"][i]["request"]["request"];
        assert_eq!(
            serde_json::to_value(&r.generation).expect("generation"),
            old["generation"]
        );
        assert_eq!(
            serde_json::to_value(&r.tool_choice).expect("choice"),
            old["tool_choice"]
        );
        assert_eq!(
            serde_json::to_value(&r.messages[..2]).expect("goal"),
            serde_json::to_value(&old["messages"].as_array().expect("messages")[..2])
                .expect("old goal")
        );
        window::verify(&root, r, &messages[..2 + 2 * i]).expect("rederived current guidance");
    }
    let mut changed = views[7].clone();
    let [ContentPart::Text { text }] = changed
        .messages
        .last_mut()
        .expect("offer")
        .content
        .as_mut_slice()
    else {
        panic!("text")
    };
    let mut data: serde_json::Value = serde_json::from_str(text).expect("data");
    data["research_query_decision"]["query_rewritten"] = json!(true);
    *text = data.to_string();
    let sha = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(changed.messages.last().expect("offer")).expect("serialize"),
    );
    changed
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] = json!(sha);
    assert!(window::verify(&root, &changed, &messages[..16]).is_err());
    if let Some(path) = std::env::var_os("KINETRA_RESEARCH_DECISION_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_requests_reconstructed":12,"controlled_requests":views,"input_budgets":budgets,"original_messages":messages,"original_queries_unchanged":true,"new_provider_calls":0,"new_reservations":0,"source_task_resumed":false}).to_string()).expect("controlled current decisions");
    }
}
#[test]
fn retained_documents_are_inspection_data_instead_of_a_forced_query_retry() {
    let (mut c, f, _) = super::review_arguments::original();
    c.messages[1] = Message::user(
        f["current_review_context"]
            .as_str()
            .expect("production guide"),
    );
    c.rules.history = window::HistoryMode::LearningResearchDecision;
    let request = c.normalized_request().expect("pending docs");
    assert!(offer(&request).get("research_query_decision").is_none());
    assert!(
        offer(&request)
            .get("retained_reference_selection")
            .is_some()
    );
    let desc = &request
        .tools
        .iter()
        .find(|t| t.name == "search_references")
        .expect("search")
        .description;
    assert!(desc.contains("Unactivated documents were reported"));
    assert!(desc.contains("not relevance"));
    crate::brain::input_budget::request_record(&request)
        .expect("same original input bound with document text");
}
