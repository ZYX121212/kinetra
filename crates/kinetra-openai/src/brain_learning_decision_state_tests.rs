//! Original real-provider refusals and exact data-only decision input.
use super::*;
fn fixture() -> (Vec<Message>, ModelRequest) {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window21_messages.json"
    ))
    .expect("actual v21");
    (
        serde_json::from_value(f["original_messages"].clone()).expect("messages"),
        serde_json::from_value(f["recorded_v21_request"].clone()).expect("request"),
    )
}
fn build(messages: &[Message], template: &ModelRequest) -> ModelRequest {
    let mut request = template.clone();
    let (projected, manifest) = history(messages).expect("history");
    request.messages = projected;
    request.metadata.insert(super::super::KEY.into(), manifest);
    attach(&mut request, messages).expect("offer");
    request
}
fn data(request: &ModelRequest) -> Value {
    let [ContentPart::Text { text }] = request.messages[2].content.as_slice() else {
        panic!("data")
    };
    super::super::exact_evidence_value(text).expect("canonical data")
}
#[test]
fn window22_actual_v21_request_replays_exactly() {
    let (messages, request) = fixture();
    let (old, manifest) =
        super::super::tool_purpose::view(&request, &messages[..22]).expect("old window");
    assert_eq!(old, request.messages);
    assert_eq!(manifest, request.metadata[super::super::KEY]);
}
#[test]
fn window22_original_rejection_is_exact_data_and_fits_unchanged_budget() {
    let (messages, template) = fixture();
    let request = build(&messages, &template);
    assert_eq!(request.messages.len(), 4);
    assert_eq!(&request.messages[..2], &messages[..2]);
    assert!(request.messages[2..].iter().all(|m| m.role == Role::User));
    assert_eq!(request.tool_choice, template.tool_choice);
    assert_eq!(request.generation, template.generation);
    assert!(contains(&request.messages, messages.last().expect("last")));
    let d = data(&request);
    let last = d["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|v| v["call_id"] == d["slots"]["last"])
        .expect("last entry");
    assert!(last["proposed_arguments"]["notes"].is_string());
    assert_eq!(
        entry::unpack(last).expect("exact rejection"),
        *messages.last().expect("original")
    );
    assert_eq!(d["execution_authority"], false);
    let (expected, proof) = view(&request, &messages).expect("rederived");
    assert_eq!(expected, request.messages);
    assert_eq!(proof, request.metadata[super::super::KEY]);
    let budget = crate::brain::input_budget::request_record(&request).expect("same 8k budget");
    println!("window22 actual_v21_rejection_budget={budget}");
}
#[test]
fn window22_full_memory_retains_exact_original_query_and_cannot_prove_latest_delivery() {
    let (messages, template) = fixture();
    let request = build(&messages, &template);
    let d = data(&request);
    let memory = d["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|v| v["proposed_function"] == "read_memory")
        .expect("memory entry");
    let original = messages.iter().find(|m| matches!(m.content.as_slice(), [ContentPart::ToolResult(r)] if r.call_id == memory["call_id"])).expect("original memory");
    assert_eq!(entry::unpack(memory).expect("exact memory"), *original);
    assert!(!contains(&request.messages, original));
}
#[test]
fn window22_entry_preserves_unknown_noncanonical_and_numeric_text_and_refuses_tampering() {
    let (messages, _) = fixture();
    for raw in [
        "unknown\nfuture",
        " {\"x\": 1.000} \n",
        "{\"x\":0.10000000000000002}",
    ] {
        let mut message = messages.last().expect("last").clone();
        let [ContentPart::ToolResult(r)] = message.content.as_mut_slice() else {
            panic!("result")
        };
        r.content = vec![ContentPart::Text { text: raw.into() }];
        let packed = entry::pack(&message).expect("pack");
        assert_eq!(entry::unpack(&packed).expect("unpack"), message);
        let mut forged = packed;
        forged["projected_message_sha256"] = json!("forged");
        assert!(entry::unpack(&forged).is_err());
    }
}
#[test]
fn window22_complete_reference_coverage_remains_source_derived() {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window19_messages.json"
    ))
    .expect("actual v19");
    let messages: Vec<Message> =
        serde_json::from_value(f["detailed"]["original_messages"].clone()).expect("messages");
    let template: ModelRequest =
        serde_json::from_value(f["detailed"]["recorded_v19_request"].clone()).expect("request");
    let request = build(&messages, &template);
    let d = data(&request);
    let (legacy, _) = super::super::tool_purpose::history(&messages).expect("reviewed coverage");
    assert_eq!(
        d["read_coverage"],
        json!(coverage(&legacy).expect("exact original source coverage"))
    );
    assert!(
        d["read_coverage"]
            .as_array()
            .expect("coverage")
            .iter()
            .any(|v| v.to_string().contains("retained_reference_text"))
    );
    let (expected, _) = view(&request, &messages).expect("source replay");
    assert_eq!(expected, request.messages);
}

#[test]
fn window22_forged_data_or_manifest_cannot_equal_rederived_request() {
    let (messages, template) = fixture();
    let mut request = build(&messages, &template);
    let expected = view(&request, &messages).expect("rederive");
    let mut frame = data(&request);
    frame["slots"]["last"] = frame["slots"]["memory"].clone();
    request.messages[2] = Message::user(frame.to_string());
    assert_ne!(expected.0, request.messages);
    request
        .metadata
        .get_mut(super::super::KEY)
        .expect("manifest")["decision_state_source_pairs"]["count"] = json!(0);
    assert_ne!(expected.1, request.metadata[super::super::KEY]);
    let mut request = build(&messages, &template);
    request.tools[0]
        .description
        .push_str(" forged source permission");
    assert!(view(&request, &messages).is_err());
}
#[test]
fn window22_slot_count_stays_bounded_and_unknown_latest_result_stays_opaque() {
    let (mut messages, template) = fixture();
    let [ContentPart::ToolResult(result)] =
        messages.last_mut().expect("last").content.as_mut_slice()
    else {
        panic!("result")
    };
    result.content = vec![ContentPart::Text {
        text: "unknown future refusal\n".into(),
    }];
    let request = build(&messages, &template);
    let frame = data(&request);
    assert!(frame["entries"].as_array().expect("bounded entries").len() <= 8);
    assert!(contains(
        &request.messages,
        messages.last().expect("original")
    ));
    assert!(frame.get("historical_status_corrections").is_none());
}

#[test]
fn window22_actual_non_reference_slice_matches_exact_original_reply() {
    let (messages, template) = fixture();
    let request = build(&messages[..22], &template);
    let original = &messages[21];
    let frame = data(&request);
    let selected = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["call_id"] == frame["slots"]["last"])
        .expect("last read");
    assert_eq!(selected["proposed_function"], "read_evidence");
    assert!(contains(&request.messages, original));
    let mut forged = selected.clone();
    forged["projected_message_sha256"] = json!("changed");
    assert!(!entry::matches(&forged, original));
}
