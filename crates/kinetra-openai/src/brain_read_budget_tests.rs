//! Exact original r48 capacity and separate source-text representation.
use super::*;
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("learning_packet_actual_capacity.json"))
        .expect("original r48")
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
        c.rules.history = window::HistoryMode::LearningLiteralSource;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("v34 original")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningReadBudget;
        if views.len() < 11 {
            views.push(c.normalized_request().expect("new bounded read view"));
        } else {
            assert!(
                c.normalized_request().is_err(),
                "old accepted4096-byte read cannot be claimed under new1024-byte admission"
            );
        }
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
        if row["decision"]["accepted"] == false {
            break;
        }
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
#[test]
fn original_r48_is_reconstructed_and_new_read_schema_rejects_oversize_before_dispatch() {
    let (views, messages, f) = source();
    assert_eq!(views.len(), 11);
    let mut budgets = Vec::new();
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_read_budget_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"));
    for (i, r) in views.iter().enumerate() {
        window::verify(&root, r, &messages[..2 + 2 * i]).expect("derive new view");
        budgets.push(crate::brain::input_budget::request_record(r).expect("original input limit"));
        for t in &r.tools {
            if t.name == "read_research_document" {
                assert_eq!(
                    t.input_schema["properties"]["maximum_bytes"]["maximum"],
                    1024
                );
            }
        }
    }
    assert_eq!(f["turns"][11]["response"]["usage"]["input_tokens"], 8139);
    assert_eq!(
        f["turns"][11]["decision"],
        json!({"accepted":false,"rejection":"capacity"})
    );
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        "controlled schema boundary",
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("conversation");
    c.rules.history = window::HistoryMode::LearningReadBudget;
    c.offered = AllowedTools::new(&[ToolKind::ReadResearchDocument]).expect("read");
    let mut args = f["turns"][10]["response"]["content"]
        .as_array()
        .expect("parts")
        .iter()
        .find(|p| p["type"] == "tool_call")
        .expect("call")["arguments"]
        .clone();
    for n in [1, 1024, 1025, 4096] {
        args["maximum_bytes"] = json!(n);
        let parsed = c.parse_offered(
            "read_research_document",
            &args.to_string(),
            "controlled-boundary",
        );
        assert_eq!(parsed.is_ok(), n <= 1024);
        assert!(
            AllowedTools::new(&[ToolKind::ReadResearchDocument])
                .expect("domain")
                .parse(
                    "read_research_document",
                    &args.to_string(),
                    "unchanged-global-domain"
                )
                .is_ok()
        );
    }
    if let Some(path) = std::env::var_os("KINETRA_READ_BUDGET_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_requests_reconstructed":12,"controlled_requests":views,"input_budgets":budgets,"new_read_limit":1024,"new_retained_limit":2048,"original_oversized_read_not_resumed":true,"old_domain_read_limit_unchanged":4096,"new_provider_calls":0,"new_reservations":0,"source_task_resumed":false}).to_string()).expect("controlled evidence");
    }
}

#[test]
fn a_resealed_wider_current_schema_cannot_restore_the_old_read_limit() {
    let (views, messages, f) = source();
    let mut r = views[10].clone();
    r.tools
        .iter_mut()
        .find(|t| t.name == "read_research_document")
        .expect("read")
        .input_schema["properties"]["maximum_bytes"]["maximum"] = json!(4096);
    r.metadata
        .get_mut("kinetra_state_window")
        .expect("metadata")["current_request_offer"]["original_tool_specs_sha256"] = json!(
        kinetra_protocol::learning_content_digest(&serde_json::to_string(&r.tools).expect("tools"))
    );
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_read_budget_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"));
    assert!(window::verify(&root, &r, &messages[..22]).is_err());
}

#[path = "brain_source_handles_tests.rs"]
mod source_handles;
