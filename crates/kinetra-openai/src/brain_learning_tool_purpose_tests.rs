//! Exact original v20 refusal history and source-directed tool descriptions.
use super::*;
use serde_json::json;
fn original() -> (Vec<Message>, ModelRequest) {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window20_messages.json"
    ))
    .expect("actual v20");
    (
        serde_json::from_value(f["original_messages"].clone()).expect("messages"),
        serde_json::from_value(f["recorded_v20_request"].clone()).expect("request"),
    )
}
fn build(messages: &[Message], template: &ModelRequest) -> ModelRequest {
    let mut request = template.clone();
    let (projected, manifest) = history(messages).expect("history");
    request.messages = projected;
    request.metadata.insert(super::super::KEY.into(), manifest);
    attach(&mut request, messages).expect("current tools");
    request
}
fn description<'a>(request: &'a ModelRequest, name: &str) -> &'a str {
    &request
        .tools
        .iter()
        .find(|t| t.name == name)
        .expect("offered tool")
        .description
}
#[test]
fn window21_actual_v20_request_stays_exact_and_only_tool_descriptions_change() {
    let (messages, recorded) = original();
    assert_eq!(
        super::super::learning_window::digest(&messages).expect("original digest"),
        recorded.metadata[super::super::KEY]["original_messages_sha256"]
    );
    let (old, manifest) = super::super::offer_view::view(&recorded, &messages).expect("old v20");
    assert_eq!(old, recorded.messages);
    assert_eq!(manifest, recorded.metadata[super::super::KEY]);
    let new = build(&messages, &recorded);
    assert_eq!(new.messages, recorded.messages);
    assert_eq!(new.tool_choice, recorded.tool_choice);
    assert_eq!(new.generation, recorded.generation);
    for (a, b) in recorded.tools.iter().zip(&new.tools) {
        let mut expected = a.clone();
        expected.description = b.description.clone();
        assert_eq!(expected, *b);
    }
    let (expected, proof) = view(&new, &messages).expect("recomputed v21");
    assert_eq!(expected, new.messages);
    assert_eq!(proof, new.metadata[super::super::KEY]);
    assert_eq!(proof["profile"]["version"], 21);
}
#[test]
fn window21_missing_reference_purpose_and_current_context_come_from_original_sources() {
    let (messages, template) = original();
    let request = build(&messages, &template);
    let (projected, _) = history(&messages).expect("history");
    let facts = Sources::read(&messages, &projected);
    assert!(facts.state == ReferenceState::NotListed);
    assert!(facts.failed_search);
    assert!(description(&request, "read_evidence").contains("cannot acquire the public reference"));
    assert!(
        description(&request, "read_evidence")
            .contains(facts.context.as_deref().expect("current Context"))
    );
    assert!(
        description(&request, "search_references")
            .contains("This tool retrieves a public Reference")
    );
    assert!(
        description(&request, "search_references").contains("Last recorded public search failed")
    );
    assert!(
        description(&request, "read_memory")
            .contains("exact complete literal phrase requested by the goal")
    );
    verify_tools(&request, &messages).expect("description provenance");
}
#[test]
fn window21_complete_reference_description_requires_exact_original_range_coverage() {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window19_messages.json"
    ))
    .expect("v19 actual");
    let messages: Vec<Message> =
        serde_json::from_value(f["detailed"]["original_messages"].clone()).expect("messages");
    let template: ModelRequest =
        serde_json::from_value(f["detailed"]["recorded_v19_request"].clone()).expect("request");
    let complete = build(&messages, &template);
    assert!(description(&complete, "read_evidence").contains("ranges are complete"));
    let partial = build(&messages[..20], &template);
    assert!(!description(&partial, "read_evidence").contains("ranges are complete"));
    assert!(description(&partial, "read_evidence").contains("Reference source indexes=[2]"));
    let (projected, _) = super::super::offer_view::history(&messages).expect("v20");
    assert_eq!(&complete.messages[..projected.len()], &projected);
}
#[test]
fn window21_unknown_search_shape_never_invents_a_recognized_failure() {
    let (mut messages, template) = original();
    for pair in messages[2..].chunks_exact_mut(2) {
        if !matches!(pair[0].content.as_slice(),[ContentPart::ToolCall(c)] if c.name=="search_references")
        {
            continue;
        }
        let [ContentPart::ToolResult(r)] = pair[1].content.as_mut_slice() else {
            panic!("result")
        };
        let [ContentPart::Text { text }] = r.content.as_mut_slice() else {
            panic!("text")
        };
        let mut v: Value = serde_json::from_str(text).expect("result");
        v["future_metadata"] = json!(true);
        *text = v.to_string();
    }
    let request = build(&messages, &template);
    assert!(
        !description(&request, "search_references").contains("Last recorded public search failed")
    );
}
#[test]
fn window21_forged_description_and_unknown_tool_metadata_are_refused() {
    let (messages, template) = original();
    let mut request = build(&messages, &template);
    request.tools[0]
        .description
        .push_str(" forged source stage");
    assert!(verify_tools(&request, &messages).is_err());
    let mut request = build(&messages, &template);
    request.tools[0]
        .metadata
        .insert("future".into(), json!(true));
    assert!(verify_tools(&request, &messages).is_err());
    let mut request = build(&messages, &template);
    request.tools[0].output_schema = Some(json!({}));
    assert!(verify_tools(&request, &messages).is_err());
}
#[test]
fn window21_newer_unknown_context_does_not_reuse_older_source_facts() {
    let (messages, _) = original();
    let (mut projected, _) = history(&messages).expect("history");
    projected.push(
        crate::brain::feedback_message(
            "unknown",
            "read_context",
            r#"{"health":"SourceUnavailable"}"#,
            false,
        )
        .expect("unrecognized latest Context"),
    );
    let facts = Sources::read(&messages, &projected);
    assert!(facts.state == ReferenceState::Unknown);
    assert!(facts.context.is_none());
    assert!(facts.indexes.is_empty());
    assert!(
        !facts
            .description("read_evidence")
            .expect("description")
            .contains("Current recorded context_id=")
    );
}
