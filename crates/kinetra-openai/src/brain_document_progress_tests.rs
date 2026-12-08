//! Original r43 reading-loop evidence and bounded literal source retention; no API.
use super::*;
fn original_request(row: &serde_json::Value) -> ModelRequest {
    serde_json::from_value(row["request"]["request"].clone()).expect("original request")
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
fn original_views() -> (Vec<ModelRequest>, Vec<Message>, serde_json::Value) {
    let source = include_str!("learning_reading_actual_loop.json");
    let mode = window::HistoryMode::LearningReviewedSources;
    let fixture: serde_json::Value =
        serde_json::from_str(source).expect("original complete history");
    let declaration = crate::learning_context_declaration(
        fixture["bootstrap_utf8"]
            .as_str()
            .expect("original bootstrap"),
    )
    .expect("original task");
    let kinds = original_tools();
    let mut conversation = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("original model"),
        &declaration,
        fixture["root"]["original_context"]
            .as_str()
            .expect("original context"),
        AllowedTools::new(&kinds).expect("original tool family"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("offline task representation");
    conversation.rules.history = mode;
    let mut views = Vec::new();
    for row in fixture["turns"]
        .as_array()
        .expect("original complete turns")
    {
        let request = original_request(row);
        let offered = request
            .tools
            .iter()
            .map(|t| {
                *kinds
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("original offered name")
            })
            .collect::<Vec<_>>();
        conversation.offered = AllowedTools::new(&offered).expect("exact original offer");
        let rebuilt = conversation
            .normalized_request()
            .expect("pure original representation");
        assert_eq!(
            serde_json::to_value(&rebuilt).expect("rebuilt original"),
            row["request"]["request"]
        );
        conversation.rules.history = window::HistoryMode::LearningDocumentProgress;
        views.push(
            conversation
                .normalized_request()
                .expect("current progress representation"),
        );
        conversation.rules.history = mode;
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("original accepted response");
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
            .expect("single native proposal");
        conversation
            .messages
            .push(Message::new(Role::Assistant, response.content).expect("original assistant"));
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("original feedback");
        let value: serde_json::Value = serde_json::from_str(raw).expect("original typed feedback");
        conversation.messages.push(
            super::feedback_message(
                &call.id,
                &call.name,
                raw,
                value["proposal_rejected"] == true,
            )
            .expect("original accepted feedback"),
        );
    }
    conversation.rules.history = window::HistoryMode::LearningDocumentProgress;
    views.push(
        conversation
            .normalized_request()
            .expect("controlled unadmitted tail view"),
    );
    (views, conversation.messages, fixture)
}

fn progress(request: &ModelRequest) -> serde_json::Value {
    expanded_frame(request)["read_coverage"]
        .as_array()
        .expect("coverage")
        .iter()
        .find(|v| v["research_document_progress"] == "bounded-source-reading-v1")
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}
#[test]
fn original_r43_inputs_replay_and_progress_retains_complete_source_without_repeating_reads() {
    let (views, messages, fixture) = original_views();
    let mut budgets = Vec::new();
    for request in &views {
        let bytes = serde_json::to_vec(request).expect("request");
        let ascii = bytes.iter().filter(|b| b.is_ascii()).count();
        budgets.push(ascii.div_ceil(4) + (bytes.len() - ascii).div_ceil(3));
    }
    if let Some(path) = std::env::var_os("KINETRA_DOCUMENT_PROGRESS_DIAGNOSIS") {
        std::fs::write(path,json!({"verified_original_requests":24,"controlled_views":views,"estimated_inputs":budgets,"original_messages":messages,"source_task_resumed":false,"new_provider_calls":0,"new_reservations":0}).to_string()).expect("offline progress artifact");
    }
    assert!(
        budgets.iter().all(|n| *n <= 8000),
        "unchanged input bound: {budgets:?}"
    );
    let complete = progress(&views[13]);
    assert_eq!(complete["retained_text"]["offset"], 0);
    assert_eq!(complete["retained_text"]["next_offset"], 2826);
    assert_eq!(
        complete["retained_text"]["complete_text_in_this_input"],
        true
    );
    let mut expected = String::new();
    for i in [10, 11, 12] {
        let value: serde_json::Value = serde_json::from_str(
            fixture["turns"][i]["tool-result"]["original_result"]
                .as_str()
                .expect("paid source"),
        )
        .expect("original body");
        expected.push_str(value["slice"]["content_utf8"].as_str().expect("literal"));
    }
    assert_eq!(complete["retained_text"]["content_utf8"], expected);
    assert_eq!(
        complete["documents"][1]["available_ranges"],
        json!([[0, 2826]])
    );
    assert_eq!(
        complete["documents"][1]["next_uncovered_offset"],
        serde_json::Value::Null
    );
    assert_eq!(
        complete["documents"][1]["previously_delivered_ranges"],
        json!([[0, 2048]])
    );
    assert_eq!(
        progress(&views[14])["documents"][1]["previously_delivered_ranges"],
        json!([[0, 2826]])
    );
    assert_eq!(
        progress(&views[23])["retained_text"]["content_utf8"],
        expected
    );
    let mut payload = fixture["root"].clone();
    payload["message_window_profile"] = window::learning_document_progress_profile();
    let frame:crate::brain_record_store::Frame=serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("pure profile assertion");
    let root = crate::BrainRecord(frame);
    for i in [7, 10, 13, 14, 23, 24] {
        window::verify(&root, &views[i], &messages[..2 + 2 * i])
            .expect("independent window derivation");
    }
    let last: serde_json::Value = serde_json::from_str(
        fixture["turns"][12]["tool-result"]["original_result"]
            .as_str()
            .expect("original read"),
    )
    .expect("result");
    let id = fixture["turns"][12]["tool-result"]["call_id"]
        .as_str()
        .expect("id");
    let expected_message =
        crate::brain::feedback_message(id, "read_research_document", &last.to_string(), false)
            .expect("original selected read");
    assert!(window::document_progress_contains(
        &views[13].messages,
        &expected_message
    ));
}
