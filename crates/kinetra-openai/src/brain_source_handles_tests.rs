//! Trusted provenance resolution; no provider calls, reservation or task resumption.
use super::*;
use crate::ToolArguments;
fn prepared() -> (BrainConversation, Vec<Message>, serde_json::Value) {
    let (_, messages, f) = source();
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
    .expect("conversation");
    c.rules.history = window::HistoryMode::LearningSourceHandles;
    c.messages = messages[..22].to_vec();
    c.offered = AllowedTools::new(&[
        ToolKind::ReadResearchDocument,
        ToolKind::ReviewResearchReference,
        ToolKind::CancelTask,
    ])
    .expect("offer");
    (c, messages, f)
}
fn native(f: &serde_json::Value) -> serde_json::Value {
    let args = f["turns"][10]["response"]["content"]
        .as_array()
        .expect("parts")
        .iter()
        .find(|p| p["type"] == "tool_call")
        .expect("source call")["arguments"]
        .clone();
    json!({"document_handle":args["document_handle"],"offset":args["offset"],"maximum_bytes":1024})
}
#[test]
fn only_task_bound_handle_and_range_resolve_to_original_provenance() {
    let (c, _, f) = prepared();
    let args = native(&f);
    let parsed = c
        .parse_offered(
            "read_research_document",
            &args.to_string(),
            "source-resolution",
        )
        .expect("native selection resolved");
    let ToolArguments::ReadResearchDocument(read) = parsed.arguments() else {
        panic!("typed read")
    };
    let original = &f["turns"][10]["response"]["content"]
        .as_array()
        .expect("parts")
        .iter()
        .find(|p| p["type"] == "tool_call")
        .expect("original read")["arguments"];
    assert_eq!(
        read.source_attempt(),
        u16::try_from(original["source_attempt"].as_u64().expect("source"))
            .expect("bounded attempt")
    );
    assert_eq!(json!(read.pin_sha256()), original["pin_sha256"]);
    assert_eq!(read.maximum_bytes(), 1024);
    for key in ["source_attempt", "candidate_index", "pin_sha256"] {
        let mut wrong = args.clone();
        wrong[key] = original[key].clone();
        assert!(matches!(
            c.parse_offered(
                "read_research_document",
                &wrong.to_string(),
                "private-field"
            ),
            Err(OpenAiError::InvalidTool)
        ));
    }
    for (key, value) in [
        ("document_handle", json!("f".repeat(64))),
        ("maximum_bytes", json!(1025)),
        ("maximum_bytes", json!(0)),
        ("offset", json!(-1)),
    ] {
        let mut wrong = args.clone();
        wrong[key] = value;
        assert!(
            c.parse_offered(
                "read_research_document",
                &wrong.to_string(),
                "invalid-selection"
            )
            .is_err()
        );
    }
    let review = json!({"selection":args,"quoted_text":"literal source claim","movement_idea":"pause","body_adaptation":"planar"});
    assert!(
        c.parse_offered(
            "review_research_reference",
            &review.to_string(),
            "native-review"
        )
        .is_ok()
    );
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
}
#[test]
fn source_registry_and_current_schemas_are_rederived_from_originals() {
    let (c, _, f) = prepared();
    let request = c.normalized_request().expect("handle view");
    let m = &request.metadata["kinetra_state_window"];
    assert_eq!(m["profile"]["version"], 36);
    assert!(
        m["task_source_handles"]
            .as_array()
            .expect("bounded sources")
            .len()
            <= 6
    );
    for t in &request.tools {
        if t.name == "read_research_document" {
            assert_eq!(
                t.input_schema["required"],
                json!(["document_handle", "offset", "maximum_bytes"])
            );
            assert!(t.input_schema["properties"].get("pin_sha256").is_none());
        }
    }
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_source_handles_profile();
    let root=crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"));
    window::verify(&root, &request, &c.messages).expect("rederived handle view");
    let mut changed = request.clone();
    changed
        .metadata
        .get_mut("kinetra_state_window")
        .expect("metadata")["task_source_handles"][0]["pin_sha256"] = json!("e".repeat(64));
    assert!(window::verify(&root, &changed, &c.messages).is_err());
    let mut no_scope = c;
    let context_call = runifold::model::ToolCall {
        id: "refused-latest-context".into(),
        name: "read_context".into(),
        arguments: json!({}),
        raw_arguments: Some("{}".into()),
        metadata: std::collections::BTreeMap::new(),
    };
    no_scope.messages.push(
        Message::new(Role::Assistant, vec![ContentPart::ToolCall(context_call)])
            .expect("context attempt"),
    );
    no_scope.messages.push(
        crate::brain::feedback_message(
            "refused-latest-context",
            "read_context",
            &json!({"context_prepared":false}).to_string(),
            false,
        )
        .expect("refused Context"),
    );
    assert!(
        no_scope
            .parse_offered(
                "read_research_document",
                &native(&f).to_string(),
                "no-fallback-to-earlier-context"
            )
            .is_err()
    );
    no_scope.messages.truncate(2);
    assert!(
        no_scope
            .parse_offered(
                "read_research_document",
                &native(&f).to_string(),
                "no-scope"
            )
            .is_err()
    );
}

#[test]
fn original_r49_failed_provenance_is_unchanged_and_new_selection_uses_the_real_search() {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_source_handle_actual_failures.json"))
            .expect("original r49");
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
    .expect("pure history");
    let mut new_before_first_read = None;
    for (i, row) in f["turns"].as_array().expect("turns").iter().enumerate() {
        let original: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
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
        c.offered = AllowedTools::new(&kinds).expect("tools");
        c.rules.history = window::HistoryMode::LearningReadBudget;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original35")).expect("request"),
            row["request"]["request"]
        );
        if i == 6 {
            c.rules.history = window::HistoryMode::LearningSourceHandles;
            let args = &row["response"]["content"][0]["arguments"];
            let native = json!({"document_handle":args["document_handle"],"offset":args["offset"],"maximum_bytes":1024});
            let call = c
                .parse_offered(
                    "read_research_document",
                    &native.to_string(),
                    "new-handle-selection",
                )
                .expect("no guessed pin");
            let ToolArguments::ReadResearchDocument(read) = call.arguments() else {
                panic!("resolved source")
            };
            assert_eq!(read.source_attempt(), 5);
            assert_eq!(read.candidate_index(), 1);
            assert_ne!(json!(read.pin_sha256()), args["pin_sha256"]);
            assert!(
                c.parse_offered(
                    "read_research_document",
                    &args.to_string(),
                    "old-invalid-fields"
                )
                .is_err()
            );
            new_before_first_read = Some(
                c.normalized_request()
                    .expect("new hypothetical pre-read input"),
            );
        }
        if row["decision"]["accepted"] == false {
            assert_eq!(row["response"]["usage"]["input_tokens"], 8015);
            break;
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
            .expect("feedback"),
        );
    }
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_SOURCE_HANDLES_EVIDENCE") {
        std::fs::write(path,json!({"original_r49_requests_reconstructed":9,"original_wrong_source_and_pin_unchanged":true,"original_rejected_input_tokens":8015,"new_before_first_read":new_before_first_read,"hypothetical_view_only":true,"new_provider_calls":0,"new_reservations":0,"source_read_or_execution":false}).to_string()).expect("evidence");
    }
}

#[path = "brain_strict_tools_tests.rs"]
mod strict_tools;
