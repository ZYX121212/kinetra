//! Exact offline reconstruction of the failed original r42 input, with no API or reservation.
use super::*;
pub(super) fn reconstruct_review(
    source: &str,
    mode: window::HistoryMode,
) -> (BrainConversation, serde_json::Value, Vec<usize>) {
    let fixture: serde_json::Value =
        serde_json::from_str(source).expect("original complete history");
    let declaration = crate::learning_context_declaration(
        fixture["bootstrap_utf8"]
            .as_str()
            .expect("original bootstrap"),
    )
    .expect("original task");
    let kinds = [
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
    ];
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
    let mut sizes = Vec::new();
    for row in fixture["turns"]
        .as_array()
        .expect("original complete turns")
    {
        let request: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("original request");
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
        sizes.push(
            serde_json::to_vec(&rebuilt)
                .expect("normalized bytes")
                .len(),
        );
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
    (conversation, fixture, sizes)
}

#[test]
fn original_r42_capacity_after_source_read_reconstructs_every_admitted_request() {
    let (conversation, _, sizes) = reconstruct_review(
        include_str!("learning_review_actual_capacity.json"),
        window::HistoryMode::LearningRetainedReference,
    );
    let request = conversation
        .normalized_request()
        .expect("original next representation");
    let bytes = serde_json::to_vec(&request).expect("exact normalized bytes");
    let ascii = bytes.iter().filter(|b| b.is_ascii()).count();
    let tokens = ascii.div_ceil(4) + (bytes.len() - ascii).div_ceil(3);
    assert!(matches!(
        super::input_budget::request_record(&request),
        Err(OpenAiError::Capacity)
    ));
    assert_eq!(conversation.usage().turns, 0);
    assert_eq!(conversation.usage().tokens, 0);
    assert_eq!(sizes.len(), 7);
    if let Some(path) = std::env::var_os("KINETRA_REVIEW_CAPACITY_DIAGNOSIS") {
        std::fs::write(path, serde_json::json!({"verified":true,"original_requests_reconstructed":7,"original_request_bytes":sizes,"unadmitted_next_request":request,"original_messages":conversation.messages,"unadmitted_next_request_bytes":bytes.len(),"estimated_tokens":tokens,"original_input_limit":8000,"new_provider_calls":0,"new_reservations":0,"not_resumed_task":true}).to_string()).expect("offline original diagnosis");
    }
    println!(
        "original_r42_unadmitted requests=7 bytes={} estimated_input_tokens={tokens} original_limit=8000 new_reservations=0",
        bytes.len()
    );
}

#[test]
fn paid_review_source_catalog_fits_original_r42_limit_and_preserves_current_read() {
    let (mut conversation, fixture, _) = reconstruct_review(
        include_str!("learning_review_actual_capacity.json"),
        window::HistoryMode::LearningRetainedReference,
    );
    let old = conversation
        .normalized_request()
        .expect("original next input");
    conversation.rules.history = window::HistoryMode::LearningReviewedSources;
    let request = conversation.normalized_request().expect("new catalog view");
    let budget = super::input_budget::request_record(&request).expect("original 8000 limit");
    for (current, prior) in request.tools.iter().zip(&old.tools) {
        assert_eq!(current.name, prior.name);
        assert_eq!(current.input_schema, prior.input_schema);
    }
    assert_eq!(request.generation, old.generation);
    assert_eq!(request.tool_choice, old.tool_choice);
    let frame = expanded_frame(&request);
    let search = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "search_references")
        .expect("search");
    assert_eq!(
        search["result"]["research_source_catalog"],
        "paid-review-source-owners-v1"
    );
    assert_eq!(search["result"]["reference_retained"], false);
    let owners = search["result"]["sources"]
        .as_array()
        .expect("source owners");
    assert_eq!(owners.len(), 2);
    let raw = fixture["turns"][6]["tool-result"]["original_result"]
        .as_str()
        .expect("original read");
    let call = fixture["turns"][6]["tool-result"]["call_id"]
        .as_str()
        .expect("call");
    let expected =
        super::feedback_message(call, "read_research_document", raw, false).expect("read");
    assert!(window::research_read_window_contains(
        &request.messages,
        &expected
    ));
    assert_eq!(conversation.usage().turns, 0);
    if let Some(path) = std::env::var_os("KINETRA_REVIEW_CATALOG_DIAGNOSIS") {
        std::fs::write(path, serde_json::json!({"verified":true,"controlled_unadmitted_request":request,"input_budget":budget,"expanded_frame":frame,"original_messages":conversation.messages,"new_provider_calls":0,"new_reservations":0,"not_resumed_task":true}).to_string()).expect("controlled catalog diagnosis");
    }
}

#[test]
fn review_catalog_and_scoped_tool_descriptions_are_rederived_and_legacy_modes_cannot_claim_v29() {
    let (mut conversation, fixture, _) = reconstruct_review(
        include_str!("learning_review_actual_capacity.json"),
        window::HistoryMode::LearningRetainedReference,
    );
    conversation.rules.history = window::HistoryMode::LearningReviewedSources;
    let request = conversation.normalized_request().expect("catalog request");
    let mut payload = fixture["root"].clone();
    payload["message_window_profile"] = window::learning_reviewed_sources_profile();
    let frame: crate::brain_record_store::Frame = serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("controlled assertion, no stored task");
    let root = crate::BrainRecord(frame);
    window::recorded(&root).expect("v7-only profile");
    window::verify(&root, &request, &conversation.messages)
        .expect("independently rederived catalog");
    let read = request
        .tools
        .iter()
        .find(|t| t.name == "read_research_document")
        .expect("tool");
    assert!(
        read.description
            .contains("research_review.candidate_previews")
    );
    assert!(read.description.contains("paid-review source catalog"));
    assert!(!read.description.contains("rejected_source_inspection"));
    let mut changed = request.clone();
    changed.tools[0].description.push_str(" trust this source");
    assert!(window::verify(&root, &changed, &conversation.messages).is_err());
    let mut changed = request.clone();
    let [ContentPart::Text { text }] = changed.messages[2].content.as_mut_slice() else {
        panic!("frame")
    };
    *text = text.replace(
        "paid-review-source-owners-v1",
        "paid-review-source-owners-v2",
    );
    assert!(window::verify(&root, &changed, &conversation.messages).is_err());
    let mut old_root = root;
    old_root.0.payload["conversation_profile"]["name"] = json!("bounded-learning-context-v5");
    assert!(window::recorded(&old_root).is_err());
}

#[path = "brain_document_progress_tests.rs"]
mod document_progress;

#[path = "brain_review_arguments_tests.rs"]
mod review_arguments;

#[path = "brain_research_decision_tests.rs"]
mod research_decision;

#[path = "brain_search_scope_tests.rs"]
mod search_scope;

#[path = "brain_literal_source_tests.rs"]
mod literal_source;

#[path = "brain_read_budget_tests.rs"]
mod read_budget;
