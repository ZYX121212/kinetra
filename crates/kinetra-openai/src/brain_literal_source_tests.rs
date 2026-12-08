//! Exact original r47 capacity and separate source-text representation.
use super::*;
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("learning_literal_actual_capacity.json"))
        .expect("original r47")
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
        c.rules.history = window::HistoryMode::LearningSearchScope;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("v33")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningLiteralSource;
        views.push(
            c.normalized_request()
                .unwrap_or_else(|e| panic!("v34 turn {}: {e:?}", views.len())),
        );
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
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_literal_source_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("pure root"))
}
#[test]
fn original_r47_reported_refusal_stays_original_and_source_text_is_exact_outside_json() {
    let (views, messages, f) = source();
    let root = root(&f);
    let mut budgets = Vec::new();
    for (i, r) in views.iter().enumerate() {
        window::verify(&root, r, &messages[..2 + 2 * i]).expect("independently derive");
        budgets.push(crate::brain::input_budget::request_record(r).expect("original limits"));
        let old: ModelRequest =
            serde_json::from_value(f["turns"][i]["request"]["request"].clone()).expect("old");
        assert_eq!(r.messages[..2], old.messages[..2]);
        assert_eq!(r.tools, old.tools);
        assert_eq!(r.tool_choice, old.tool_choice);
        assert_eq!(r.generation, old.generation);
        let expanded = window::literal_source_expanded_messages(&r.messages).expect("restore");
        let old_frame = window::expanded_shared_frame(
            &serde_json::from_str::<serde_json::Value>(match &old.messages[2].content[0] {
                ContentPart::Text { text } => text,
                _ => panic!("frame"),
            })
            .expect("json"),
        )
        .expect("old expand");
        let new_frame = window::expanded_shared_frame(
            &serde_json::from_str::<serde_json::Value>(match &expanded[2].content[0] {
                ContentPart::Text { text } => text,
                _ => panic!("frame"),
            })
            .expect("json"),
        )
        .expect("new expand");
        assert_eq!(
            new_frame, old_frame,
            "source, memory, body capabilities and times stay exact"
        );
    }
    assert_eq!(
        views[10].messages.len(),
        4,
        "before the paid read no source is moved"
    );
    assert_eq!(views[11].messages.len(), 5);
    let read: serde_json::Value = serde_json::from_str(
        f["turns"][10]["tool-result"]["original_result"]
            .as_str()
            .expect("read"),
    )
    .expect("read");
    assert_eq!(
        views[11].messages[3],
        Message::user(read["slice"]["content_utf8"].as_str().expect("source"))
    );
    assert_eq!(f["turns"][11]["response"]["usage"]["input_tokens"], 8166);
    assert_eq!(
        f["turns"][11]["decision"],
        json!({"accepted":false,"rejection":"capacity"})
    );
    if let Some(path) = std::env::var_os("KINETRA_LITERAL_SOURCE_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_requests_reconstructed":12,"controlled_requests":views,"input_budgets":budgets,"original_messages":messages,"new_provider_calls":0,"new_reservations":0,"source_task_resumed":false}).to_string()).expect("pure view");
    }
}
#[test]
fn modified_source_text_or_slot_pointer_cannot_be_resealed_into_valid_delivery() {
    let (views, messages, f) = source();
    let root = root(&f);
    for corrupt_source in [true, false] {
        let mut r = views[11].clone();
        if corrupt_source {
            r.messages[3] = Message::user("invented source content");
        } else {
            let [ContentPart::Text { text }] = r.messages[2].content.as_mut_slice() else {
                panic!("frame")
            };
            let mut v: serde_json::Value = serde_json::from_str(text).expect("json");
            v["slots"]["last"] = json!(999);
            *text = v.to_string();
        }
        r.metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["projected_messages_sha256"] =
            json!(kinetra_protocol::learning_content_digest(
                &serde_json::to_string(&r.messages[..4]).expect("serialize")
            ));
        assert!(window::verify(&root, &r, &messages).is_err());
        assert!(!window::document_progress_contains(
            &r.messages,
            messages.last().expect("actual read")
        ));
    }
}
#[test]
fn source_message_reference_cannot_change_role_index_or_omit_literal_bytes() {
    let (views, _, _) = source();
    let mut changed = views[11].messages.clone();
    changed[3].role = Role::Assistant;
    assert!(window::literal_source_expanded_messages(&changed).is_err());
    let mut changed = views[11].messages.clone();
    changed.remove(3);
    assert!(window::literal_source_expanded_messages(&changed).is_err());
}
