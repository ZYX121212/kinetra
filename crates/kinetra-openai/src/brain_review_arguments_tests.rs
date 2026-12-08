//! Original r44 reported-input rejection and exact retained-span review arguments.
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
pub(super) fn original() -> (BrainConversation, serde_json::Value, Vec<usize>) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_review_actual_reported_capacity.json"
    ))
    .expect("original ten requests and rejected tail");
    let declaration =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("original task"))
            .expect("declaration");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &declaration,
        f["root"]["original_context"]
            .as_str()
            .expect("original guidance"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("pure representation");
    c.rules.history = window::HistoryMode::LearningDocumentProgress;
    let mut sizes = Vec::new();
    for row in f["turns"].as_array().expect("complete original requests") {
        let request: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let tools = request
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("kind")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&tools).expect("original offer");
        let current = c.normalized_request().expect("original view");
        assert_eq!(
            serde_json::to_value(&current).expect("value"),
            row["request"]["request"]
        );
        sizes.push(serde_json::to_vec(&current).expect("bytes").len());
        if row["decision"]["accepted"] == false {
            assert_eq!(row["decision"]["rejection"], "capacity");
            break;
        }
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("source response");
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
            .expect("one source call");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(
                &call.id,
                &call.name,
                row["tool-result"]["original_result"]
                    .as_str()
                    .expect("source result"),
                false,
            )
            .expect("feedback"),
        );
    }
    (c, f, sizes)
}
fn root(f: &serde_json::Value, context: &str) -> crate::BrainRecord {
    let mut p = f["root"].clone();
    p["original_context"] = json!(context);
    p["message_window_profile"] = window::learning_review_arguments_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":p})).expect("unadmitted controlled profile assertion"))
}
fn current(c: &mut BrainConversation, f: &serde_json::Value) -> ModelRequest {
    c.messages[1] = Message::user(
        f["current_review_context"]
            .as_str()
            .expect("current production guide"),
    );
    c.rules.history = window::HistoryMode::LearningReviewArguments;
    c.normalized_request().expect("new unadmitted view")
}
#[test]
fn original_r44_replays_and_literal_retained_span_selector_fits_unchanged_budget() {
    let (mut c, f, sizes) = original();
    assert_eq!(sizes.len(), 10);
    let request = current(&mut c, &f);
    let budget =
        crate::brain::input_budget::request_record(&request).expect("original 8000 input bound");
    let offer: serde_json::Value = serde_json::from_str(
        match request.messages.last().expect("offer").content.as_slice() {
            [ContentPart::Text { text }] => text,
            _ => panic!("offer"),
        },
    )
    .expect("offer value");
    let selection: kinetra_protocol::LearningResearchRead =
        serde_json::from_value(offer["retained_reference_selection"].clone())
            .expect("exact native selector");
    assert_eq!((selection.offset(), selection.maximum_bytes()), (0, 3584));
    let pin: serde_json::Value =
        serde_json::from_str(f["source_pin_utf8"].as_str().expect("original pin")).expect("pin");
    let document = crate::ResearchDocument::restore_complete(
        &pin["metadata"].to_string(),
        f["complete_source_utf8"]
            .as_str()
            .expect("original full body")
            .as_bytes()
            .to_vec(),
    )
    .expect("complete independent source");
    let args = f["turns"][9]["response"]["content"]
        .as_array()
        .expect("parts")
        .iter()
        .find(|p| p["type"] == "tool_call")
        .expect("raw returned proposal")["arguments"]
        .clone();
    let original_review: kinetra_protocol::LearningReferenceReview =
        serde_json::from_value(args.clone()).expect("original proposal shape");
    assert!(
        original_review
            .validate_for(
                &document
                    .selected_learning_reference(original_review.selection())
                    .expect("original selected range")
            )
            .is_err()
    );
    let mut amended = args;
    amended["selection"] = serde_json::to_value(&selection).expect("hypothetical selector");
    let hypothetical: kinetra_protocol::LearningReferenceReview =
        serde_json::from_value(amended).expect("pure new test proposal, never sent");
    hypothetical
        .validate_for(
            &document
                .selected_learning_reference(&selection)
                .expect("exact retained bytes"),
        )
        .expect("literal quote membership only");
    let controlled_root = root(&f, f["current_review_context"].as_str().expect("guide"));
    window::verify(&controlled_root, &request, &c.messages).expect("rederived native template");
    assert_eq!(c.usage().turns, 0);
    assert_eq!(c.usage().tokens, 0);
    if let Some(path) = std::env::var_os("KINETRA_REVIEW_ARGUMENTS_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_requests_reconstructed":10,"original_request_bytes":sizes,"controlled_request":request,"input_budget":budget,"original_reported_input":8287,"original_rejection_preserved":true,"original_quote_offset":1549,"original_selection_quote_mismatch":true,"hypothetical_new_selection_literal_membership":true,"new_provider_calls":0,"new_reservations":0,"source_task_resumed":false}).to_string()).expect("controlled selector evidence");
    }
}
#[test]
fn returned_reported_usage_is_rejected_before_any_review_proposal_can_be_admitted() {
    let (mut c, f, _) = original();
    let _ = current(&mut c, &f);
    c.begin()
        .expect("one controlled test admission, no provider");
    let prior = c.messages.clone();
    let response: ModelResponse =
        serde_json::from_value(f["turns"][9]["response"].clone()).expect("original response");
    assert_eq!(response.usage.input_tokens, 8287);
    assert!(matches!(c.accept(response), Err(OpenAiError::Capacity)));
    assert_eq!(c.messages, prior);
    assert!(c.pending.is_none());
    assert_eq!(c.usage().turns, 1);
}
#[test]
fn missing_review_offer_or_invalid_latest_receipt_cannot_publish_selection_and_tampering_is_refused()
 {
    let (mut c, f, _) = original();
    let request = current(&mut c, &f);
    let controlled_root = root(&f, f["current_review_context"].as_str().expect("guide"));
    let mut changed = request.clone();
    let [ContentPart::Text { text }] = changed
        .messages
        .last_mut()
        .expect("offer")
        .content
        .as_mut_slice()
    else {
        panic!("offer")
    };
    let mut offer: serde_json::Value = serde_json::from_str(text).expect("value");
    offer["retained_reference_selection"]["offset"] = json!(2560);
    *text = offer.to_string();
    let hash = kinetra_protocol::learning_content_digest(
        &serde_json::to_string(changed.messages.last().expect("offer"))
            .expect("exact serialized offer"),
    );
    changed
        .metadata
        .get_mut("kinetra_state_window")
        .expect("manifest")["current_request_offer"]["offer_message_sha256"] = json!(hash);
    assert!(window::verify(&controlled_root, &changed, &c.messages).is_err());
    c.offered = AllowedTools::new(&[ToolKind::CancelTask]).expect("cancel only");
    let request = c.normalized_request().expect("offer without review");
    let value: serde_json::Value = serde_json::from_str(
        match request.messages.last().expect("offer").content.as_slice() {
            [ContentPart::Text { text }] => text,
            _ => panic!("offer"),
        },
    )
    .expect("value");
    assert!(value.get("retained_reference_selection").is_none());
    c.offered = AllowedTools::new(&[ToolKind::ReviewResearchReference, ToolKind::CancelTask])
        .expect("review offer");
    let [ContentPart::ToolResult(result)] = c
        .messages
        .last_mut()
        .expect("latest result")
        .content
        .as_mut_slice()
    else {
        panic!("source")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: serde_json::Value = serde_json::from_str(text).expect("source");
    value["original_reservation_sha256"] = json!("0".repeat(64));
    *text = value.to_string();
    let request = c.normalized_request().expect("opaque source remains data");
    let value: serde_json::Value = serde_json::from_str(
        match request.messages.last().expect("offer").content.as_slice() {
            [ContentPart::Text { text }] => text,
            _ => panic!("offer"),
        },
    )
    .expect("value");
    assert!(value.get("retained_reference_selection").is_none());
}
