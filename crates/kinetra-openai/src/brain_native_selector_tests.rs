//! Original r35 representation failure; no provider, Worker or new reservations.
use super::*;
use kinetra_core::TaskBudgetContract;
fn original_conversation() -> (BrainConversation, serde_json::Value, Vec<usize>) {
    reconstruct(
        include_str!("learning_native_actual_capacity.json"),
        window::HistoryMode::LearningResearchWindow,
    )
}
fn reconstruct(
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
    ];
    let mut conversation = BrainConversation::for_learning_research_task(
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
fn original_r35_capacity_after_digest_rejections_is_reconstructed_without_reservation() {
    let (conversation, _, sizes) = original_conversation();
    let request = conversation
        .normalized_request()
        .expect("original unadmitted next input");
    let bytes = serde_json::to_vec(&request).expect("normalized request");
    let ascii = bytes.iter().filter(|b| b.is_ascii()).count();
    let estimate = ascii.div_ceil(4) + (bytes.len() - ascii).div_ceil(3);
    assert!(matches!(
        super::input_budget::request_record(&request),
        Err(OpenAiError::Capacity)
    ));
    assert_eq!(conversation.usage().turns, 0);
    assert_eq!(conversation.usage().tokens, 0);
    println!(
        "original_r35_unadmitted_input original_requests=14 bytes={} estimated_tokens={estimate} original_limit=8000 reservations=0 provider_calls=0",
        bytes.len()
    );
    if let Some(path) = std::env::var_os("KINETRA_NATIVE_SELECTOR_CAPACITY_DIAGNOSIS") {
        std::fs::write(path,serde_json::json!({"verified":true,"original_requests_reconstructed":14,"original_request_bytes":sizes,"unadmitted_next_request":request,"unadmitted_next_request_bytes":bytes.len(),"estimated_tokens":estimate,"original_input_limit":8000,"new_reservations":0,"new_provider_calls":0,"not_resumed_task":true}).to_string()).expect("offline diagnostic artifact");
    }
}

#[test]
fn literal_native_arguments_preserve_original_source_and_fit_after_original_schema_rejection() {
    let (mut conversation, fixture, _) = original_conversation();
    conversation.rules.history = window::HistoryMode::LearningNativeSelections;
    let request = conversation
        .normalized_request()
        .expect("new bounded representation");
    let budget = super::input_budget::request_record(&request).expect("unchanged 8000 input limit");
    if let Some(path) = std::env::var_os("KINETRA_NATIVE_SELECTOR_CURRENT_VIEW") {
        std::fs::write(path,serde_json::json!({"verified":true,"controlled_unadmitted_request":request,"input_budget":budget,"new_provider_calls":0,"new_reservations":0,"not_resumed_task":true}).to_string()).expect("controlled current view");
    }

    let context: serde_json::Value = serde_json::from_str(
        fixture["last_context_utf8"]
            .as_str()
            .expect("original context"),
    )
    .expect("wire");
    let [ContentPart::Text { text }] = request
        .messages
        .last()
        .expect("current offer")
        .content
        .as_slice()
    else {
        panic!("offer");
    };
    let offer: serde_json::Value = serde_json::from_str(text).expect("literal current data");
    let reads = offer["native_reference_read_arguments"]["reads"]
        .as_array()
        .expect("literal selectors");
    assert_eq!(reads.len(), 1);
    let arguments = &reads[0]["arguments"];
    assert_eq!(arguments["context_id"], context["context_id"]);
    assert_eq!(arguments["source_index"], 2);
    assert_eq!(
        arguments["source_sha256"],
        context["source_materials"][2]["sha256"]
    );
    assert_eq!(arguments["offset"], 0);
    assert_eq!(arguments["maximum_bytes"], 512);
    let selected = AllowedTools::new(&[ToolKind::ReadEvidence])
        .expect("exact schema")
        .parse(
            "read_evidence",
            &arguments.to_string(),
            "controlled-unadmitted-selection",
        )
        .expect("native parser accepts literal data");
    assert!(matches!(
        selected.arguments(),
        crate::ToolArguments::ReadEvidence(_)
    ));
    for flag in [
        "execution_authority",
        "current_access_granted",
        "source_documents_consumed",
    ] {
        assert_eq!(reads[0][flag], false);
    }
    assert!(window::research_read_window_contains(
        &request.messages,
        conversation
            .messages
            .last()
            .expect("unchanged last refusal")
    ));
    let [ContentPart::Text { text }] = request.messages[2].content.as_slice() else {
        panic!("frame");
    };
    let frame: serde_json::Value = serde_json::from_str(text).expect("source view");
    let frame = window::expanded_shared_frame(&frame).expect("exact metadata inverse");
    let context = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "read_context")
        .expect("context");
    assert_eq!(
        context["result"]["context_projection"],
        "learning-context-decision-view-v2"
    );
    assert_eq!(context["result"]["source_documents_included"], false);
    assert_eq!(
        request.metadata["kinetra_state_window"]["profile"]["version"],
        27
    );
    assert_eq!(conversation.usage().turns, 0);
    println!(
        "native_literal_current_selector original_digest_array=true original_last_rejection=true all_original_limits=true input_budget={budget} provider_calls=0"
    );
}

#[test]
fn native_read_offer_is_rebuilt_from_original_sources_even_after_resealing() {
    let (mut conversation, fixture, _) = original_conversation();
    conversation.rules.history = window::HistoryMode::LearningNativeSelections;
    let request = conversation.normalized_request().expect("new exact view");
    let mut payload = fixture["root"].clone();
    payload["message_window_profile"] = window::learning_native_selections_profile();
    let frame:crate::brain_record_store::Frame=serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("controlled profile assertion; no stored task created");
    let root = crate::BrainRecord(frame);
    window::verify(&root, &request, &conversation.messages).expect("original reconstructed view");
    for case in 0..4 {
        let mut changed = request.clone();
        let [ContentPart::Text { text }] = changed
            .messages
            .last_mut()
            .expect("offer")
            .content
            .as_mut_slice()
        else {
            panic!("text");
        };
        let mut offer: serde_json::Value = serde_json::from_str(text).expect("offer");
        let arguments = &mut offer["native_reference_read_arguments"]["reads"][0]["arguments"];
        match case {
            0 => arguments["source_sha256"][0] = json!(1),
            1 => arguments["context_id"] = json!("00000000000000000000000000000001"),
            2 => arguments["offset"] = json!(512),
            _ => arguments["maximum_bytes"] = json!(4096),
        }
        *text = offer.to_string();
        let raw = serde_json::to_string(changed.messages.last().expect("offer"))
            .expect("canonical message");
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["current_request_offer"]["offer_message_sha256"] =
            json!(kinetra_protocol::learning_content_digest(&raw));
        assert!(
            window::verify(&root, &changed, &conversation.messages).is_err(),
            "case {case}"
        );
    }
}

#[test]
fn no_literal_read_is_offered_when_read_tool_is_absent_or_newest_context_refused() {
    let (mut conversation, fixture, _) = original_conversation();
    conversation.rules.history = window::HistoryMode::LearningNativeSelections;
    conversation.offered = AllowedTools::new(&[ToolKind::ReadContext]).expect("current offer");
    assert!(literal_choices(&conversation).is_empty());
    conversation.offered = AllowedTools::new(&[ToolKind::ReadEvidence]).expect("current read");
    let [ContentPart::ToolResult(result)] =
        conversation.messages[3 + 10 * 2].content.as_mut_slice()
    else {
        panic!("newest Context");
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("original outcome");
    };
    *text = fixture["turns"][0]["tool-result"]["original_result"]
        .as_str()
        .expect("same task original Context refusal")
        .to_owned();
    assert!(
        literal_choices(&conversation).is_empty(),
        "must not fall back to an older prepared Context"
    );
    let [ContentPart::ToolResult(result)] =
        conversation.messages[3 + 10 * 2].content.as_mut_slice()
    else {
        panic!("newest Context");
    };
    result.content = vec![ContentPart::Text { text: "{".into() }];
    assert!(
        literal_choices(&conversation).is_empty(),
        "malformed latest Context must remain unknown"
    );
}
fn literal_choices(conversation: &BrainConversation) -> Vec<serde_json::Value> {
    let request = conversation
        .normalized_request()
        .expect("bounded data representation");
    let [ContentPart::Text { text }] = request.messages.last().expect("offer").content.as_slice()
    else {
        panic!("text");
    };
    let offer: serde_json::Value = serde_json::from_str(text).expect("data");
    offer["native_reference_read_arguments"]["reads"]
        .as_array()
        .expect("bounded choices")
        .clone()
}

#[test]
fn original_r36_capacity_after_first_valid_read_is_reconstructed_without_reservation() {
    let (conversation, _, sizes) = reconstruct(
        include_str!("learning_read_actual_capacity.json"),
        window::HistoryMode::LearningNativeSelections,
    );
    let request = conversation
        .normalized_request()
        .expect("original unadmitted representation");
    let bytes = serde_json::to_vec(&request).expect("whole request");
    let ascii = bytes.iter().filter(|b| b.is_ascii()).count();
    let tokens = ascii.div_ceil(4) + (bytes.len() - ascii).div_ceil(3);
    assert!(matches!(
        super::input_budget::request_record(&request),
        Err(OpenAiError::Capacity)
    ));
    assert_eq!(conversation.usage().turns, 0);
    assert_eq!(conversation.usage().tokens, 0);
    println!(
        "original_r36_unadmitted original_requests=10 bytes={} estimated_input_tokens={tokens} original_limit=8000 reservations=0 provider_calls=0",
        bytes.len()
    );
    if let Some(path) = std::env::var_os("KINETRA_FIRST_READ_CAPACITY_DIAGNOSIS") {
        std::fs::write(path,serde_json::json!({"verified":true,"original_requests_reconstructed":10,"original_request_bytes":sizes,"unadmitted_next_request":request,"unadmitted_next_request_bytes":bytes.len(),"estimated_tokens":tokens,"original_input_limit":8000,"new_provider_calls":0,"new_reservations":0,"not_resumed_task":true}).to_string()).expect("offline diagnostic artifact");
    }
}

#[test]
fn delivered_alternative_catalog_preserves_primary_text_and_fits_original_r36_limit() {
    let (mut conversation, fixture, _) = reconstruct(
        include_str!("learning_read_actual_capacity.json"),
        window::HistoryMode::LearningNativeSelections,
    );
    conversation.rules.history = window::HistoryMode::LearningRetainedReference;
    let request = conversation
        .normalized_request()
        .expect("new historical view");
    let budget = super::input_budget::request_record(&request);
    println!(
        "retained_reference_current_view bytes={} budget={budget:?}",
        serde_json::to_vec(&request).expect("normalized").len()
    );
    assert!(budget.is_ok(), "must fit the original 8000 estimate");
    let frame = expanded_frame(&request);
    let search = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "search_references")
        .expect("search");
    let original: serde_json::Value = serde_json::from_str(
        fixture["turns"][7]["tool-result"]["original_result"]
            .as_str()
            .expect("original success"),
    )
    .expect("source");
    assert_eq!(
        search["result"]["reference"], original["reference"],
        "partial reads must not remove the full primary reference text"
    );
    assert_eq!(
        search["result"]["rejected_source_inspection"]["encoding"],
        "already-delivered-untrusted-alternatives-v1"
    );
    let owners = search["result"]["rejected_source_inspection"]["owners"]
        .as_array()
        .expect("source selections");
    assert_eq!(owners.len(), 1);
    assert_eq!(
        owners[0]["document_handle"],
        original["rejected_source_inspection"]["candidate_previews"][0]["metadata"]["handle"]
    );
    let raw = fixture["turns"][9]["tool-result"]["original_result"]
        .as_str()
        .expect("original complete read receipt");
    let projected = crate::learning_context_feedback::project_recorded_reference_read(raw)
        .expect("reviewed selected read view");
    let id = fixture["turns"][9]["tool-result"]["call_id"]
        .as_str()
        .expect("original call");
    let expected =
        super::feedback_message(id, "read_evidence", &projected, false).expect("selected read");
    assert!(window::research_read_window_contains(
        &request.messages,
        &expected
    ));
    assert_eq!(conversation.usage().turns, 0);
    assert_eq!(conversation.usage().tokens, 0);
    if let Some(path) = std::env::var_os("KINETRA_RETAINED_REFERENCE_CURRENT_VIEW") {
        std::fs::write(path,serde_json::json!({"verified":true,"controlled_unadmitted_request":request,"input_budget":budget.expect("original bound"),"new_provider_calls":0,"new_reservations":0,"not_resumed_task":true}).to_string()).expect("controlled source view");
    }
}
fn expanded_frame(request: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = request.messages[2].content.as_slice() else {
        panic!("source view");
    };
    let value: serde_json::Value = serde_json::from_str(text).expect("frame");
    window::expanded_shared_frame(&value).expect("exact metadata inverse")
}

#[test]
fn controlled_remaining_r36_windows_keep_one_complete_reference_body_within_original_limits() {
    let (mut conversation, fixture, _) = reconstruct(
        include_str!("learning_read_actual_capacity.json"),
        window::HistoryMode::LearningNativeSelections,
    );
    conversation.rules.history = window::HistoryMode::LearningRetainedReference;
    let context = fixture["last_context_utf8"]
        .as_str()
        .expect("original Context");
    let original = crate::learning_context_declaration(
        fixture["bootstrap_utf8"].as_str().expect("original task"),
    )
    .expect("task");
    let packet: serde_json::Value = serde_json::from_str(context).expect("Context");
    let source = packet["source_materials"][2]["document_json"]
        .as_str()
        .expect("complete original Reference record");
    let last: serde_json::Value = serde_json::from_str(
        fixture["turns"][9]["tool-result"]["original_result"]
            .as_str()
            .expect("original read"),
    )
    .expect("read");
    let mut offset = 512_usize;
    let mut count = 0_u64;
    let mut maximum = 0_u64;
    while offset < source.len() {
        count += 1;
        let mut end = (offset + 512).min(source.len());
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        let (selection, feedback) = controlled_followup_read(
            &last["worker_reply"],
            context,
            &original,
            source,
            offset,
            end,
            count,
        );
        let id = format!("controlled-unadmitted-r36-source-{count}");
        conversation.messages.push(
            Message::new(
                Role::Assistant,
                vec![ContentPart::ToolCall(NativeCall {
                    id: id.clone(),
                    name: "read_evidence".into(),
                    arguments: serde_json::to_value(&selection).expect("native shape"),
                    raw_arguments: None,
                    metadata: BTreeMap::new(),
                })],
            )
            .expect("controlled proposal data"),
        );
        conversation.messages.push(
            super::feedback_message(&id, "read_evidence", &feedback, false)
                .expect("controlled outcome data"),
        );
        let request = conversation
            .normalized_request()
            .expect("controlled representation");
        let budget =
            super::input_budget::request_record(&request).expect("original 8000 input bound");
        maximum = maximum.max(
            budget["estimated_input_tokens"]
                .as_u64()
                .expect("input estimate"),
        );
        offset = end;
    }
    assert_eq!(offset, 2330);
    assert_eq!(count, 4);
    assert_eq!(conversation.usage().turns, 0);
    assert_eq!(conversation.usage().tokens, 0);
    let request = conversation
        .normalized_request()
        .expect("complete controlled source view");
    assert_complete_reference_view(&request, source);
    assert!(10 + count < u64::from(original.limits().model_calls()));
    assert!((10 + count + 1) * 10_000 <= 250_000);
    assert!(
        last["worker_reply"]["query_ordinal"]
            .as_u64()
            .expect("original query")
            + count
            <= u64::from(original.limits().queries())
    );
    println!(
        "retained_reference_controlled original_record_bytes=2330 original_first_read_bytes=512 hypothetical_remaining_windows={count} highest_estimated_input={maximum} reservations=0 provider_calls=0 learning=false"
    );
}
fn controlled_followup_read(
    template: &serde_json::Value,
    context: &str,
    task: &kinetra_core::DanceTaskDeclaration,
    source: &str,
    start: usize,
    end: usize,
    step: u64,
) -> (kinetra_protocol::LearningEvidenceRequest, String) {
    let mut wire = template.clone();
    wire["selection"]["offset"] = json!(start);
    let selection: kinetra_protocol::LearningEvidenceRequest =
        serde_json::from_value(wire["selection"].clone())
            .expect("original source, new controlled window");
    let query = template["query_ordinal"].as_u64().expect("original query") + step;
    let at = template["completed_at_nanos"]
        .as_u64()
        .expect("original completion")
        + step * 2_000_000;
    wire["query_ordinal"] = json!(query);
    wire["requested_at_nanos"] = json!(at);
    wire["completed_at_nanos"] = json!(at + 1_000_000);
    wire["deadline_nanos"] = json!(at + 100_000_000);
    let cause = u128::from_str_radix(template["cause"].as_str().expect("cause"), 16)
        .expect("original cause");
    wire["cause"] = json!(format!("{:032x}", cause + u128::from(step)));
    wire["status"]["queries"] = json!(query);
    wire["status"]["model_calls"] = json!(10 + step);
    wire["status"]["simulation_time_nanos"] = wire["completed_at_nanos"].clone();
    let e = &mut wire["evidence"];
    e["offset"] = json!(start);
    e["next_offset"] = json!(end);
    e["returned_bytes"] = json!(end - start);
    e["reaches_end"] = json!(end == source.len());
    e["complete_document_included"] = json!(start == 0 && end == source.len());
    e["content_utf8"] = json!(&source[start..end]);
    let feedback = crate::learning_context_evidence_result_feedback(
        &wire.to_string(),
        context,
        task,
        &selection,
    )
    .expect("controlled source-binding formatter");
    (selection, feedback)
}

#[test]
fn original_search_inspection_stays_literal_until_following_response_and_unknown_sources_stay_literal()
 {
    let (mut conversation, fixture, _) = reconstruct(
        include_str!("learning_read_actual_capacity.json"),
        window::HistoryMode::LearningNativeSelections,
    );
    conversation.rules.history = window::HistoryMode::LearningRetainedReference;
    let original: serde_json::Value = serde_json::from_str(
        fixture["turns"][7]["tool-result"]["original_result"]
            .as_str()
            .expect("original search"),
    )
    .expect("search");
    let full = conversation.messages.clone();
    conversation.messages.truncate(2 + 8 * 2);
    conversation.offered =
        AllowedTools::new(&[ToolKind::ReadContext]).expect("actual next offered schema");
    let request = conversation.normalized_request().expect("first delivery");
    let frame = expanded_frame(&request);
    let e = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["turn"] == 7)
        .expect("search");
    assert_eq!(
        e["result"], original,
        "first complete search delivery is retained"
    );
    conversation.messages = full;
    conversation.offered = AllowedTools::new(&[ToolKind::ReadEvidence]).expect("read schema");
    for case in 0..3 {
        let mut changed = original.clone();
        match case {
            0 => changed["rejected_source_inspection"]["unreviewed_scope"] = json!(true),
            1 => {
                changed["rejected_source_inspection"]["candidate_previews"][0]["archive"]["task_id"] =
                    json!("00000000000000000000000000000001");
            }
            _ => {
                changed["rejected_source_inspection"]["candidate_previews"][0]["metadata"]["handle"] =
                    json!("1".repeat(64));
            }
        }
        let [ContentPart::ToolResult(result)] =
            conversation.messages[3 + 7 * 2].content.as_mut_slice()
        else {
            panic!("source");
        };
        result.content = vec![ContentPart::Text {
            text: changed.to_string(),
        }];
        let request = conversation
            .normalized_request()
            .expect("untrusted data retained");
        let frame = expanded_frame(&request);
        let e = frame["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|e| e["turn"] == 7)
            .expect("source slot");
        assert_eq!(
            e["result"], changed,
            "case {case}: do not retire unknown or foreign owner data"
        );
    }
}

fn assert_complete_reference_view(request: &ModelRequest, source: &str) {
    let frame = expanded_frame(request);
    let search = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "search_references")
        .expect("original search");
    assert!(search["result"]["reference"].get("content").is_none());
    assert_eq!(
        search["result"]["reference"]["reference_projection"],
        "complete-reading-progress-content-v1"
    );
    let progress = frame["read_coverage"]
        .as_array()
        .expect("coverage")
        .iter()
        .find(|v| v["reading_progress"] == "recorded-reference-byte-ranges-v1")
        .expect("source ranges");
    let reference: serde_json::Value = serde_json::from_str(source).expect("Reference");
    assert_eq!(
        progress["sources"][0]["retained_reference_text"],
        reference["content"]
    );
    assert_eq!(progress["model_understanding_verified"], false);
}

#[path = "brain_review_capacity_tests.rs"]
mod review_capacity;
