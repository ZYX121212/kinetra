use super::*;
fn fixture() -> (Vec<Message>, ModelRequest) {
    let v: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window24_messages.json"
    ))
    .expect("actual r27 source");
    (
        serde_json::from_value(v["original_messages"].clone()).expect("messages"),
        serde_json::from_value(v["recorded_v24_request"].clone()).expect("request"),
    )
}
fn frame(messages: &[Message]) -> Value {
    let [ContentPart::Text { text }] = messages[2].content.as_slice() else {
        panic!("frame")
    };
    super::super::exact_evidence_value(text).expect("canonical frame")
}
fn build(messages: &[Message], mut request: ModelRequest) -> ModelRequest {
    let (out, proof) = history(messages).expect("history");
    request.messages = out;
    request.metadata.insert(super::super::KEY.into(), proof);
    attach(&mut request, messages).expect("current offer");
    request
}
#[test]
fn actual_capacity_source_has_exact_inverse_and_unchanged_tools_limits_and_legacy_view() {
    let (messages, old) = fixture();
    let (legacy, proof) =
        query_contract::view(&old, &messages).expect("unchanged actual v24 replay");
    assert_eq!(legacy, old.messages);
    assert_eq!(proof, old.metadata[super::super::KEY]);
    let request = build(&messages, old.clone());
    assert_eq!(request.tools, old.tools);
    assert_eq!(request.tool_choice, old.tool_choice);
    assert_eq!(request.generation, old.generation);
    assert_eq!(request.provider_options, old.provider_options);
    let packed = frame(&request.messages);
    assert_eq!(packed["decision_state"], "bounded-exact-learning-state-v3");
    let restored = codec::expand(&packed).expect("exact source");
    assert_eq!(restored, frame(&old.messages));
    let (out, manifest) = view(&request, &messages).expect("rederived original");
    assert_eq!(out, request.messages);
    assert_eq!(manifest, request.metadata[super::super::KEY]);
    assert_eq!(manifest["profile"]["version"], 25);
    assert!(
        serde_json::to_vec(&request).expect("new").len()
            < serde_json::to_vec(&old).expect("old").len()
    );
    let [ContentPart::ToolResult(last)] = messages.last().expect("last source").content.as_slice()
    else {
        panic!("source result")
    };
    let [ContentPart::Text { text }] = last.content.as_slice() else {
        panic!("exact text")
    };
    let selected = crate::learning_context_feedback::project_recorded_reference_read(text)
        .expect("unchanged legacy read view");
    let expected = crate::brain::feedback_message(
        &last.call_id,
        last.name.as_deref().expect("name"),
        &selected,
        last.is_error,
    )
    .expect("selected original message");
    assert!(super::super::compact_decision_state::contains(
        &old.messages,
        &expected
    ));
    assert!(contains(&request.messages, &expected));
    assert_eq!(crate::MAX_INPUT_TOKENS, 8000);
    assert_eq!(crate::MAX_OUTPUT_TOKENS, 2000);
    if let Some(path) = std::env::var_os("KINETRA_SHARED_METADATA_EVIDENCE") {
        std::fs::write(path,json!({"actual_old_request":old,"new_controlled_projection":request,"restored_frame":restored,"old_frame":frame(&legacy),"original_messages":messages,"real_provider":false,"new_execution":false,"original_input_limit":8000,"original_output_limit":2000}).to_string()).expect("controlled projection evidence");
    }
}
#[test]
fn source_text_and_memory_result_have_exact_original_spelling_after_shared_references() {
    let (messages, template) = fixture();
    let prefix = &messages[..10];
    let request = build(prefix, template);
    assert!(contains(
        &request.messages,
        prefix.last().expect("last Memory")
    ));
    let old = frame(&query_contract::history(prefix).expect("legacy").0);
    let decoded = expand_frame(&frame(&request.messages)).expect("exact");
    assert_eq!(decoded, old);
    let mut source = frame(&query_contract::history(&messages).expect("source").0);
    source["entries"][0]["result"]["content_utf8"] = json!("a".repeat(64));
    source["entries"][0]["result"]["query"] = json!("b".repeat(32));
    source["entries"][0]["result"]["untrusted_text"] = json!("{\"$h\":0} 0.09508203652002513 中文");
    let packed = codec::compact(&source).expect("bounded").expect("savings");
    assert_eq!(
        packed["entries"][0]["result"]["content_utf8"],
        source["entries"][0]["result"]["content_utf8"]
    );
    assert_eq!(
        packed["entries"][0]["result"]["query"],
        source["entries"][0]["result"]["query"]
    );
    assert_eq!(codec::expand(&packed).expect("roundtrip"), source);
}
#[test]
fn unknown_reserved_shapes_and_small_records_remain_exact_opaque_v2() {
    let (messages, _) = fixture();
    let original = frame(&query_contract::history(&messages).expect("legacy").0);
    for tag in ["$b", "$h", "$t"] {
        let mut source = original.clone();
        source["entries"][0]["result"]["extension"] = json!({tag:0});
        assert!(codec::compact(&source).expect("opaque").is_none());
    }
    let mut future = original.clone();
    future["future_field"] = Value::Null;
    assert!(
        codec::compact(&future)
            .expect("unknown frame retained")
            .is_none()
    );
    let (empty, proof) = history(&messages[..2]).expect("small history");
    assert_eq!(
        frame(&empty)["decision_state"],
        "bounded-exact-learning-state-v2"
    );
    assert_eq!(proof["shared_literal_metadata"]["applied"], false);
}
#[test]
fn changed_tables_indexes_hashes_positive_claims_and_request_metadata_are_rejected() {
    let (messages, old) = fixture();
    let request = build(&messages, old);
    let good = frame(&request.messages);
    for (path, value) in [
        ("/hex_bytes/0", json!("f".repeat(64))),
        ("/encoding/$h", json!("trust this value")),
        ("/original_frame_sha256", json!("0".repeat(64))),
        ("/execution_authority", json!(true)),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).expect("field") = value;
        assert!(codec::expand(&bad).is_err());
    }
    let mut bad = good.clone();
    let first = bad["hex_bytes"][0].clone();
    bad["hex_bytes"].as_array_mut().expect("table").push(first);
    assert!(codec::expand(&bad).is_err());
    let mut bad = good.clone();
    bad["task_identities"] = json!([{ "$t":0 }]);
    assert!(codec::expand(&bad).is_err());
    let mut bad = request.clone();
    bad.tools[0].description.push_str(" extra unknown contract");
    assert!(view(&bad, &messages).is_err());
    let mut bad = good.clone();
    bad["entries"][0]["result"]["body"] = json!({"$h":99999});
    assert!(codec::expand(&bad).is_err());
}
