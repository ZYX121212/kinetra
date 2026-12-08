//! Actual v18 source-preserving regression and unsupported-input boundaries.
use super::*;
fn original() -> (Vec<Message>, ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window18_messages.json"
    ))
    .expect("actual v18 journal fixture");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("original messages"),
        serde_json::from_value(fixture["recorded_v18_request"].clone())
            .expect("actual v18 request"),
    )
}
fn table(messages: &[Message]) -> Option<Value> {
    messages
        .iter()
        .filter_map(|m| match m.content.as_slice() {
            [ContentPart::Text { text }] if m.role == Role::User => {
                serde_json::from_str::<Value>(text).ok()
            }
            _ => None,
        })
        .find(|v| v["context_history"] == "superseded-context-reference-table-v1")
}
#[test]
fn window19_actual_v18_history_and_legacy_request_stay_exact_with_latest_full_source() {
    let (messages, request) = original();
    assert_eq!(
        super::super::learning_window::digest(&messages).expect("canonical original digest"),
        request.metadata[super::super::KEY]["original_messages_sha256"]
    );
    let (old, old_manifest) =
        super::super::learning_window::evidence_read_view(&request, &messages)
            .expect("old v18 view");
    assert_eq!(
        serde_json::to_value(&old).expect("old"),
        serde_json::to_value(&request.messages).expect("actual")
    );
    assert_eq!(old_manifest, request.metadata[super::super::KEY]);
    let (new, manifest) = view(&request, &messages).expect("new view");
    let rows = table(&new).expect("superseded references");
    assert_eq!(rows["rows"].as_array().expect("rows").len(), 3);
    assert_eq!(
        manifest["superseded_context_pairs"]
            .as_array()
            .expect("proofs")
            .len(),
        3
    );
    assert_eq!(&new[..2], &messages[..2]);
    // All non-retired source-bearing messages (including full text and the last slice) stay exact.
    for message in old.iter().skip(2) {
        let retired_tool = matches!(message.content.as_slice(),[ContentPart::ToolResult(r)] if r.name.as_deref()==Some("read_context") && serde_json::from_str::<Value>(match r.content.as_slice(){[ContentPart::Text{text}]=>text,_=>""}).is_ok_and(|v|v["context_projection"]=="learning-decision-journal-reference-v1"));
        let retired_call = matches!(message.content.as_slice(),[ContentPart::ToolCall(c)] if rows["rows"].as_array().expect("rows").iter().any(|row|row[0]==c.id));
        if !retired_tool && !retired_call {
            assert!(
                new.contains(message),
                "original latest source or guidance lost"
            );
        }
    }
    let old_bytes = serde_json::to_vec(&old).expect("old bytes").len();
    let new_bytes = serde_json::to_vec(&new).expect("new bytes").len();
    assert!(new_bytes + 1000 < old_bytes);
    println!(
        "window19_actual_original_v18=true legacy_exact=true original_full_reference_and_last_slice_exact=true context_pairs=3 old_bytes={old_bytes} new_bytes={new_bytes} provider_tokens_not_evaluated=true"
    );
}
#[test]
fn window19_table_rows_keep_exact_retired_identifiers_and_original_wire_bindings() {
    let (messages, _) = original();
    let (old, _) =
        super::super::learning_window::evidence_read_view_project(&messages).expect("v18");
    let (new, manifest) = history(&messages).expect("v19");
    let t = table(&new).expect("table");
    assert_eq!(t["columns"], json!(COLUMNS));
    for (i, row) in t["rows"].as_array().expect("rows").iter().enumerate() {
        let pair = old
            .windows(2)
            .find(|p| matches!(p[0].content.as_slice(),[ContentPart::ToolCall(c)] if c.id==row[0]))
            .expect("original retired pair");
        assert_eq!(retired(pair).expect("exact row"), *row);
        assert_eq!(
            manifest["superseded_context_pairs"][i]["projected_pair_sha256"],
            super::super::learning_window::digest(&pair).expect("pair digest")
        );
        for flag in [
            "execution_authority",
            "current_access_granted",
            "source_documents_included",
            "complete_source_consumption_verified",
        ] {
            assert_eq!(t[flag], false);
        }
        let mut changed = pair.to_vec();
        changed[0]
            .metadata
            .insert("future_metadata".into(), json!(true));
        assert!(retired(&changed).is_none());
        let mut changed = pair.to_vec();
        changed[0]
            .content
            .push(ContentPart::text("original model text"));
        assert!(retired(&changed).is_none());
        let mut changed = pair.to_vec();
        let [ContentPart::ToolResult(r)] = changed[1].content.as_mut_slice() else {
            panic!("tool")
        };
        r.structured_content = Some(json!({"future":true}));
        assert!(retired(&changed).is_none());
    }
}
#[test]
fn window19_opaque_read_result_preserves_every_original_message_and_adds_no_table() {
    let (mut messages, _) = original();
    let [ContentPart::ToolResult(result)] =
        messages.last_mut().expect("last").content.as_mut_slice()
    else {
        panic!("result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: Value = serde_json::from_str(text).expect("original");
    value["worker_reply"]["status"]["future_status"] = json!(true);
    *text = value.to_string();
    let (output, manifest) = history(&messages).expect("opaque");
    assert_eq!(output, messages);
    assert_eq!(manifest["opaque_read_progress"], true);
    assert!(table(&output).is_none());
}
