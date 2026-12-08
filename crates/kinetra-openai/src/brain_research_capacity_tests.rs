use super::*;
use kinetra_core::TaskBudgetContract;
fn original_r33_read_conversation() -> (BrainConversation, serde_json::Value, Vec<usize>) {
    let original: serde_json::Value =
        serde_json::from_str(include_str!("learning_research_actual_capacity.json"))
            .expect("preserved original r33 history");
    let original_context = original["root"]["original_context"]
        .as_str()
        .expect("original context");
    let config = BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro")
        .expect("original model configuration");
    // Pure representation comparison, never a resumed live task or journal.
    let declaration = crate::learning_context_declaration(
        original["bootstrap_utf8"]
            .as_str()
            .expect("original declaration bytes"),
    )
    .expect("original v5 task contract");
    let tools = AllowedTools::new(&[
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
    ])
    .expect("original ten-tool allowlist");
    let mut c = BrainConversation::for_learning_research_task(
        config,
        &declaration,
        original_context,
        tools,
        Instant::now() + Duration::from_secs(30),
    )
    .expect("offline representation comparison");
    c.rules = crate::brain_record::profile::Mode::LearningResearch.rules();
    c.rules.history = window::HistoryMode::LearningEvidenceSharedMetadata;
    let kinds = [
        ToolKind::ReadContext,
        ToolKind::DiscoverCapabilities,
        ToolKind::ReadMemory,
        ToolKind::SearchReferences,
        ToolKind::ReadEvidence,
        ToolKind::ReadResearchDocument,
    ];
    let mut sizes = Vec::new();
    for row in original["turns"].as_array().expect("eight complete turns") {
        sizes.push(replay_r33_turn(&mut c, row, &kinds));
    }
    (c, original, sizes)
}
fn replay_r33_turn(
    c: &mut BrainConversation,
    row: &serde_json::Value,
    kinds: &[ToolKind],
) -> usize {
    assert_eq!(row["decision"]["accepted"], true);
    assert_eq!(row["tool-result-decision"]["accepted"], true);
    let request: ModelRequest = serde_json::from_value(row["request"]["request"].clone())
        .expect("original normalized request");
    let offered = request
        .tools
        .iter()
        .map(|tool| {
            *kinds
                .iter()
                .find(|kind| kind.name() == tool.name)
                .expect("original read/search tool")
        })
        .collect::<Vec<_>>();
    c.offered = AllowedTools::new(&offered).expect("exact original offered tools");
    let rebuilt = c
        .normalized_request()
        .expect("exact pure request construction");
    assert_eq!(
        serde_json::to_value(&rebuilt).expect("reconstructed request"),
        row["request"]["request"]
    );
    let size = serde_json::to_vec(&rebuilt)
        .expect("whole normalized request")
        .len();
    let response: ModelResponse =
        serde_json::from_value(row["response"].clone()).expect("original normalized response");
    let call = response
        .content
        .iter()
        .find_map(|part| {
            if let ContentPart::ToolCall(call) = part {
                Some(call.clone())
            } else {
                None
            }
        })
        .expect("original single tool");
    c.messages
        .push(Message::new(Role::Assistant, response.content).expect("original assistant message"));
    c.messages.push(
        super::feedback_message(
            &call.id,
            &call.name,
            row["tool-result"]["original_result"]
                .as_str()
                .expect("exact original result"),
            false,
        )
        .expect("original trusted caller feedback"),
    );
    size
}
#[test]
fn original_v5_document_read_capacity_is_reconstructed_without_provider_or_new_reservation() {
    let (c, _, sizes) = original_r33_read_conversation();
    // Supervisor leaves the Reference phase and offered tools unchanged after
    // ReadResearchDocument; it does not invalidate Context on that read.
    let request = c.normalized_request().expect("unadmitted ninth request");
    let bytes = serde_json::to_vec(&request).expect("complete unadmitted request");
    let ascii = bytes.iter().filter(|b| b.is_ascii()).count();
    let estimate = ascii.div_ceil(4) + (bytes.len() - ascii).div_ceil(3);
    assert!(matches!(
        super::input_budget::request_record(&request),
        Err(OpenAiError::Capacity)
    ));
    let (projected, manifest) = window::preview_research_read_window(&request, &c.messages)
        .expect("new source-linked reading view");
    let mut optimized = request.clone();
    optimized.messages = projected;
    optimized
        .metadata
        .insert("kinetra_state_window".into(), manifest);
    let optimized_bytes = serde_json::to_vec(&optimized).expect("new complete request");
    println!(
        "research_v26 controlled_next_bytes={} local_input_gate={:?}",
        optimized_bytes.len(),
        super::input_budget::request_record(&optimized)
    );
    assert!(super::input_budget::request_record(&optimized).is_ok());
    assert!(window::research_read_window_contains(
        &optimized.messages,
        c.messages.last().expect("original read feedback")
    ));
    assert_eq!(c.usage().turns, 0);
    assert_eq!(c.usage().tokens, 0);
    println!(
        "original_v5_next_input reconstructed_prior_requests=8 normalized_bytes={} estimated_tokens={} input_limit=8000 reserved_new_calls=0 provider_calls=0",
        bytes.len(),
        estimate
    );
    if let Some(path) = std::env::var_os("KINETRA_ACTUAL_RESEARCH_CAPACITY_DIAGNOSIS") {
        std::fs::write(path,serde_json::json!({"verified":true,"prior_normalized_request_sizes":sizes,"unadmitted_next_request":request,"controlled_v26_request":optimized,"controlled_v26_input":super::input_budget::request_record(&optimized).expect("v26 bound"),"unadmitted_next_request_bytes":bytes.len(),"estimated_tokens":estimate,"original_input_limit":8000,"new_reservations":0,"new_provider_calls":0,"not_a_resumed_task":true}).to_string()).expect("offline diagnostic artifact");
    }
}

#[test]
fn controlled_unadmitted_windows_cover_the_complete_source_within_original_input_and_task_limits() {
    let (mut c, fixture, _) = original_r33_read_conversation();
    let original = crate::learning_context_declaration(
        fixture["bootstrap_utf8"]
            .as_str()
            .expect("original bootstrap"),
    )
    .expect("original task contract");
    let (document, body) = restored_source(&fixture);
    let last: serde_json::Value = serde_json::from_str(
        fixture["turns"][7]["tool-result"]["original_result"]
            .as_str()
            .expect("original read"),
    )
    .expect("read");
    let template: serde_json::Value = serde_json::from_str(
        last["original_reservation_utf8"]
            .as_str()
            .expect("original reservation"),
    )
    .expect("wire");
    c.rules.history = window::HistoryMode::LearningResearchWindow;
    let mut offset = 0;
    let mut windows = 0_u64;
    let mut maximum = 0;
    while offset < body.len() {
        windows += 1;
        let selection = kinetra_protocol::LearningResearchRead::new(
            document.metadata().handle().as_str(),
            6,
            1,
            last["selection"]["pin_sha256"]
                .as_str()
                .expect("original pin digest"),
            u32::try_from(offset).expect("bounded offset"),
            2048,
        )
        .expect("original window bounds");
        let query = 7 + windows;
        let result = controlled_window_reply(&template, &original, &selection, &document, windows);
        let value: serde_json::Value = serde_json::from_str(&result).expect("window");
        let end = usize::try_from(value["slice"]["next_offset"].as_u64().expect("next offset"))
            .expect("offset");
        assert_eq!(
            value["slice"]["content_utf8"]
                .as_str()
                .expect("exact window")
                .as_bytes(),
            &body.as_bytes()[offset..end]
        );
        let id = format!("controlled-unadmitted-source-{windows}");
        c.messages.push(
            Message::new(
                Role::Assistant,
                vec![ContentPart::ToolCall(NativeCall {
                    id: id.clone(),
                    name: "read_research_document".into(),
                    arguments: serde_json::to_value(&selection).expect("selection"),
                    raw_arguments: None,
                    metadata: BTreeMap::new(),
                })],
            )
            .expect("controlled proposal data"),
        );
        let feedback =
            super::super::feedback_message(&id, "read_research_document", &result, false)
                .expect("controlled feedback data");
        c.messages.push(feedback.clone());
        let request = c
            .normalized_request()
            .expect("pure unadmitted representation");
        let budget =
            super::super::input_budget::request_record(&request).expect("original8k input bound");
        maximum = maximum.max(budget["estimated_input_tokens"].as_u64().expect("estimate"));
        assert!(window::research_read_window_contains(
            &request.messages,
            &feedback
        ));
        assert!(query <= u64::from(original.limits().queries()));
        assert!(8 + windows <= u64::from(original.limits().model_calls()));
        offset = end;
    }
    assert_eq!(offset, 25005);
    assert!(windows <= 13);
    assert!((8 + windows) * 10_000 <= 250_000);
    assert_eq!(c.usage().turns, 0);
    assert_eq!(c.usage().tokens, 0);
    println!(
        "research_v26 controlled_complete_source_bytes={offset} windows={windows} total_hypothetical_calls={} highest_estimated_input={maximum} actual_new_calls=0 learning_proved=false",
        8 + windows
    );
}

fn controlled_window_reply(
    template: &serde_json::Value,
    original: &kinetra_core::DanceTaskDeclaration,
    selection: &kinetra_protocol::LearningResearchRead,
    document: &crate::ResearchDocument,
    windows: u64,
) -> String {
    let query = 7 + windows;
    let at = template["requested_at_nanos"].as_u64().expect("time") + windows * 1_000_000;
    let mut wire = template.clone();
    wire["selection"] = serde_json::to_value(selection).expect("selection");
    wire["query_ordinal"] = json!(query);
    wire["cause"] = json!(format!(
        "{:032x}",
        original.identity().session().as_u128() + u128::from(query)
    ));
    wire["requested_at_nanos"] = json!(at);
    wire["deadline_nanos"] = json!(at + 100_000_000);
    wire["status"]["model_calls"] = json!(8 + windows);
    wire["status"]["queries"] = json!(query);
    wire["status"]["simulation_time_nanos"] = json!(at);
    let raw = format!("{wire}\n");
    // Controlled data only: no Worker reservation, model callback or source
    // IO is performed. This checks representation capacity and exact bytes.
    crate::learning_research_document_feedback(
        &raw,
        original,
        selection,
        document,
        Duration::from_millis(1),
    )
    .expect("bounded source window")
}

fn current_research_frame(c: &BrainConversation) -> serde_json::Value {
    let request = c.normalized_request().expect("pure source view");
    let [ContentPart::Text { text }] = request.messages[2].content.as_slice() else {
        panic!("frame")
    };
    window::expanded_shared_frame(&serde_json::from_str(text).expect("frame"))
        .expect("literal expansion")
}
#[test]
fn research_receipt_inverse_rejects_metadata_and_newline_substitutions() {
    let (mut c, _, _) = original_r33_read_conversation();
    c.rules.history = window::HistoryMode::LearningResearchWindow;
    let expected = c.messages.last().expect("original exact read feedback");
    let frame = current_research_frame(&c);
    assert!(window::research_read_window_contains(
        &[Message::user(frame.to_string())],
        expected
    ));
    for case in 0..5 {
        let mut changed = frame.clone();
        let result = &mut changed["entries"]
            .as_array_mut()
            .expect("entries")
            .last_mut()
            .expect("latest read")["result"];
        match case {
            0 => result["research_reservation_parts_v1"]["parts"]["deadline_nanos"] = json!(1),
            1 => result["research_reservation_parts_v1"]["trailing_lf"] = json!(false),
            2 => result["status"]["queries"] = json!(8),
            3 => result["research_reservation_parts_v1"]["parts"]["unreviewed"] = json!(true),
            _ => result["reference_activated"] = json!(true),
        }
        assert!(
            !window::research_read_window_contains(&[Message::user(changed.to_string())], expected),
            "case {case}"
        );
    }
}
#[test]
fn unreviewed_search_fields_remain_literal_instead_of_becoming_a_source_catalog() {
    let (mut c, _, _) = original_r33_read_conversation();
    c.rules.history = window::HistoryMode::LearningResearchWindow;
    let [ContentPart::ToolResult(result)] = c.messages[13].content.as_mut_slice() else {
        panic!("original search")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("original search bytes")
    };
    let mut value: serde_json::Value = serde_json::from_str(text).expect("search outcome");
    value["unreviewed_scope_change"] = json!(true);
    *text = value.to_string();
    let frame = current_research_frame(&c);
    let entry = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "search_references")
        .expect("original search slot");
    assert_eq!(entry["result"]["unreviewed_scope_change"], true);
    assert!(entry["result"].get("research_source_catalog").is_none());
}
#[test]
fn research_window_requires_explicit_v5_root_and_keeps_v25_roots_valid() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("learning_research_actual_capacity.json"))
            .expect("original payload");
    let frame:crate::brain_record_store::Frame=serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":fixture["root"]})).expect("untrusted root assertions");
    let mut record = crate::BrainRecord(frame);
    assert!(window::recorded(&record).expect("unchanged v25 root"));
    record.0.payload["message_window_profile"] =
        window::learning_evidence_research_window_profile();
    assert!(window::recorded(&record).expect("explicit v5/v26 root"));
    record.0.payload["message_window_profile"] = window::learning_native_selections_profile();
    assert!(window::recorded(&record).expect("explicit v5/v27 root"));
    record.0.payload["message_window_profile"] = window::learning_retained_reference_profile();
    assert!(window::recorded(&record).expect("explicit v5/v28 root"));
    record.0.payload["conversation_profile"]["name"] = json!("bounded-learning-context-v4");
    assert!(window::recorded(&record).is_err());
    record.0.payload["message_window_profile"] = window::learning_native_selections_profile();
    assert!(window::recorded(&record).is_err());
    record.0.payload["message_window_profile"] =
        window::learning_evidence_research_window_profile();
    assert!(window::recorded(&record).is_err());
    record.0.payload["message_window_profile"] =
        window::learning_evidence_shared_metadata_profile();
    assert!(window::recorded(&record).expect("legacy v4/v25 stays valid"));
}

fn restored_source(fixture: &serde_json::Value) -> (crate::ResearchDocument, &str) {
    let source = &fixture["selected_complete_source"];
    let pin: serde_json::Value =
        serde_json::from_str(source["pin_utf8"].as_str().expect("original pin")).expect("pin");
    let body = source["body_utf8"]
        .as_str()
        .expect("complete original source");
    let document = crate::ResearchDocument::restore_complete(
        &pin["metadata"].to_string(),
        body.as_bytes().to_vec(),
    )
    .expect("unchanged complete body digest");
    (document, body)
}
