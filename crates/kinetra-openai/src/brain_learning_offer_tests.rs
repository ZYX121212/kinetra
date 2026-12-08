//! Original real mismatch regression; no new provider calls or physical actions.
use super::*;
fn original() -> (Vec<Message>, ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window12_messages.json"
    ))
    .expect("original actual v12 input");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("history"),
        serde_json::from_value(fixture["recorded_v12_request"].clone()).expect("request"),
    )
}
fn body(message: &Message) -> Value {
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        panic!("one text")
    };
    serde_json::from_str(text).expect("JSON body")
}
fn result(messages: &[Message], turn: usize, original: &[Message]) -> Value {
    let [ContentPart::ToolResult(source)] = original[3 + turn * 2].content.as_slice() else {
        panic!("source result")
    };
    messages
        .iter()
        .flat_map(|m| &m.content)
        .find_map(|p| {
            if let ContentPart::ToolResult(r) = p {
                if r.call_id != source.call_id {
                    return None;
                }
                let [ContentPart::Text { text }] = r.content.as_slice() else {
                    return None;
                };
                serde_json::from_str(text).ok()
            } else {
                None
            }
        })
        .expect("retained result")
}
#[test]
fn window13_keeps_actual_v12_request_exact_and_scopes_old_corrections() {
    let (messages, request) = original();
    let source = serde_json::to_vec(&messages).expect("source");
    let (old, manifest) =
        super::super::learning_window::evidence_notes_project(&messages).expect("old v12");
    assert_eq!(old.len(), request.messages.len());
    for (i, (a, b)) in old.iter().zip(&request.messages).enumerate() {
        assert!(
            serde_json::to_value(a).expect("a") == serde_json::to_value(b).expect("b"),
            "actual v12 mismatch at {i}"
        );
    }
    assert_eq!(manifest, request.metadata[KEY]);
    let (new, manifest) = view(&request, &messages).expect("new current offer");
    assert_eq!(manifest["profile"]["version"], 13);
    let last = body(new.last().expect("offer"));
    assert_eq!(last["offered_tools"], json!(["read_context"]));
    assert_eq!(
        last["tool_choice"],
        json!({"type":"named","name":"read_context"})
    );
    assert_eq!(last["execution_authority"], false);
    assert_eq!(last["scope"], "this_request_only");
    assert!(last.get("reading_notes_guidance").is_none());
    for turn in [3, 5] {
        let correction = result(&new, turn, &messages);
        assert_eq!(correction["historical_schema_correction"], true);
        assert_eq!(correction["offer_scope"], "original_request_only");
        assert_eq!(correction["proposal_rejected"], true);
        assert_eq!(correction["executed"], false);
        assert!(correction.get("expected_tools").is_none());
        assert!(
            correction.get("original_offered_tools").is_none(),
            "obsolete tool lists remain in the original journal/manifest, not current model guidance"
        );
    }
    assert_eq!(
        manifest["historical_schema_corrections"]
            .as_array()
            .expect("old correction refs")
            .len(),
        2
    );
    assert_eq!(
        serde_json::to_vec(&messages).expect("original unchanged"),
        source
    );
}
#[test]
fn window13_keeps_immediate_correction_schema_until_a_following_complete_turn() {
    let (messages, mut request) = original();
    let prefix = &messages[..10];
    let (mut projected, manifest) = history(prefix).expect("before next accepted correction");
    assert_eq!(manifest["historical_schema_corrections"], json!([]));
    assert!(result(&projected, 3, prefix)["expected_tools"].is_array());
    request.messages = std::mem::take(&mut projected);
    request.metadata.insert(KEY.into(), manifest);
    attach(&mut request, prefix).expect("current request frame");
    assert_eq!(
        body(request.messages.last().expect("snapshot"))["offered_tools"],
        json!(["read_context"])
    );
}
#[test]
fn window13_unknown_or_unmatched_correction_shapes_stay_opaque() {
    let (mut messages, _) = original();
    let [ContentPart::ToolResult(r)] = messages[9].content.as_mut_slice() else {
        panic!("correction")
    };
    let [ContentPart::Text { text }] = r.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: Value = serde_json::from_str(text).expect("source");
    value["unknown_future_field"] = json!(true);
    *text = value.to_string();
    let before = messages[9].clone();
    let (view, manifest) = history(&messages).expect("unknown source preserved");
    assert!(view.contains(&before));
    let references = manifest["historical_schema_corrections"]
        .as_array()
        .expect("remaining ref");
    assert_eq!(references.len(), 1);
    assert_eq!(references[0]["original_turn"], 5);
}
#[test]
fn window13_snapshot_follows_current_request_tools_and_replay_detects_substitution() {
    let (messages, request) = original();
    let (projected, manifest) = view(&request, &messages).expect("source view");
    let mut changed = request.clone();
    changed.tools[0].name = "read_evidence".into();
    changed.tool_choice = ToolChoice::Named {
        name: "read_evidence".into(),
    };
    let (other, other_manifest) = view(&changed, &messages).expect("different actual offer");
    assert_ne!(projected.last(), other.last());
    assert_ne!(
        manifest["current_request_offer"],
        other_manifest["current_request_offer"]
    );
    let mut descriptor = request.clone();
    descriptor.tools[0]
        .description
        .push_str(" changed original schema description");
    let (_, other) = view(&descriptor, &messages).expect("changed descriptor");
    assert_ne!(
        manifest["current_request_offer"]["original_tool_specs_sha256"],
        other["current_request_offer"]["original_tool_specs_sha256"]
    );
    let mut wrong_choice = request.clone();
    wrong_choice.tool_choice = ToolChoice::Named {
        name: "not_in_the_current_offer".into(),
    };
    assert!(snapshot(&wrong_choice, &messages).is_err());
    let mut duplicate = request.clone();
    duplicate.tools.push(duplicate.tools[0].clone());
    assert!(snapshot(&duplicate, &messages).is_err());
    let mut empty = request;
    empty.tools.clear();
    assert!(snapshot(&empty, &messages).is_err());
}
#[test]
fn window13_notebook_guidance_uses_latest_actual_evidence_query_and_no_permissions() {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window11_messages.json"
    ))
    .expect("original evidence source");
    let messages: Vec<Message> =
        serde_json::from_value(fixture["original_messages"].clone()).expect("source");
    let request: ModelRequest =
        serde_json::from_value(fixture["recorded_v11_request"].clone()).expect("tools");
    let (frame, _) = snapshot(&request, &messages).expect("current evidence offer");
    let data = body(&frame);
    let guide = &data["reading_notes_guidance"];
    assert_eq!(guide["through_evidence_query"], 8);
    assert_eq!(guide["maximum_note_utf8_bytes"], 1024);
    assert_eq!(guide["working_notes_profile"], "learning-working-notes-v1");
    assert_eq!(guide["source_documents_consumed"], false);
    assert_eq!(data["execution_authority"], false);
    let offered = data["offered_tools"].as_array().expect("current tools");
    assert!(
        guide["when"]
            .as_array()
            .expect("guidance scope")
            .iter()
            .all(|name| offered.contains(name))
    );
    assert!(
        guide.get("notes").is_none(),
        "no fake notebook findings supplied by the application"
    );
}
