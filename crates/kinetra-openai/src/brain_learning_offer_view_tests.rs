//! Source-kind and exact legacy-history checks over the two real v19 failures.
use super::*;
fn original(label: &str) -> (Vec<Message>, ModelRequest) {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window19_messages.json"
    ))
    .expect("actual v19 failures");
    (
        serde_json::from_value(f[label]["original_messages"].clone()).expect("original messages"),
        serde_json::from_value(f[label]["recorded_v19_request"].clone()).expect("original request"),
    )
}
fn frame(message: &Message) -> Value {
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        panic!("snapshot")
    };
    serde_json::from_str(text).expect("JSON")
}
#[test]
fn window20_preserves_both_actual_v19_requests_and_complete_reference_body() {
    for label in ["detailed", "concise"] {
        let (messages, request) = original(label);
        assert_eq!(
            super::super::learning_window::digest(&messages).expect("canonical original"),
            request.metadata[super::super::KEY]["original_messages_sha256"]
        );
        let (old, manifest) =
            super::super::context_ledger::view(&request, &messages).expect("original v19");
        assert_eq!(old, request.messages);
        assert_eq!(manifest, request.metadata[super::super::KEY]);
        let (new, proof) = view(&request, &messages).expect("v20");
        assert_eq!(&new[..2], &messages[..2]);
        assert_eq!(proof["profile"]["version"], 20);
        assert_eq!(new.len(), old.len());
        for (a, b) in old.iter().zip(&new).take(old.len() - 1) {
            if a == b {
                continue;
            }
            let mut a = frame(a);
            let mut b = frame(b);
            assert_eq!(a["reading_progress"], "recorded-reference-byte-ranges-v1");
            a.as_object_mut().expect("old").remove("instruction");
            b.as_object_mut().expect("new").remove("instruction");
            assert_eq!(a, b);
        }
        let current = frame(new.last().expect("offer"));
        assert_eq!(
            current["offered_tools"],
            frame(old.last().expect("old offer"))["offered_tools"]
        );
        assert_eq!(
            current["tool_choice"],
            serde_json::to_value(&request.tool_choice).expect("choice")
        );
        println!(
            "window20_actual_v19={label} canonical_original=true legacy_request_exact=true source_body_and_latest_slice_exact=true old_bytes={} new_bytes={} provider_tokens_not_evaluated=true",
            serde_json::to_vec(&old).expect("old").len(),
            serde_json::to_vec(&new).expect("new").len()
        );
    }
}
#[test]
fn window20_source_stage_distinguishes_actual_reference_from_task_and_memory() {
    for (label, available, indexes) in [
        ("detailed", true, json!([2])),
        ("concise", false, json!([])),
    ] {
        let (messages, request) = original(label);
        let (output, _) = view(&request, &messages).expect("view");
        let offer = frame(output.last().expect("offer"));
        let stage = &offer["source_stage"];
        assert_eq!(stage["reference_in_recorded_context"], available);
        assert_eq!(stage["reference_source_indexes"], indexes);
        for flag in [
            "execution_authority",
            "current_access_granted",
            "source_documents_consumed",
        ] {
            assert_eq!(stage[flag], false);
        }
        assert_eq!(stage["historical_only"], true);
        let (base, _) = history(&messages).expect("base");
        let latest = base
            .iter()
            .rev()
            .find_map(|m| match m.content.as_slice() {
                [ContentPart::ToolResult(r)] if r.name.as_deref() == Some("read_context") => {
                    Some(r)
                }
                _ => None,
            })
            .expect("context");
        let [ContentPart::Text { text }] = latest.content.as_slice() else {
            panic!("context")
        };
        let context: Value = serde_json::from_str(text).expect("context JSON");
        assert_eq!(stage["context_id"], context["context_id"]);
    }
}
#[test]
fn window20_current_candidate_limits_are_derived_from_current_schema() {
    let (messages, mut request) = original("detailed");
    let tool = request
        .tools
        .iter_mut()
        .find(|t| t.name == "submit_dance_candidate")
        .expect("tool");
    tool.input_schema["properties"]["cues"]["minItems"] = json!(4);
    tool.input_schema["properties"]["cues"]["maxItems"] = json!(5);
    tool.input_schema["properties"]["cues"]["items"]["properties"]["arrive_ms"]["minimum"] =
        json!(10);
    let (output, _) = view(&request, &messages).expect("view");
    let data = frame(output.last().expect("offer"));
    let guide = &data["candidate_schema_guidance"];
    assert_eq!(guide["cue_count_minimum"], 4);
    assert_eq!(guide["cue_count_maximum"], 5);
    assert_eq!(guide["arrive_ms_minimum"], 10);
    assert_eq!(guide["candidate_supplied"], false);
    assert_eq!(guide["execution_authority"], false);
}
#[test]
fn window20_opaque_evidence_preserves_all_messages_and_source_stage_is_unknown() {
    let (mut messages, request) = original("detailed");
    let [ContentPart::ToolResult(result)] =
        messages.last_mut().expect("last").content.as_mut_slice()
    else {
        panic!("result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: Value = serde_json::from_str(text).expect("original result");
    value["worker_reply"]["status"]["future_field"] = json!(true);
    *text = value.to_string();
    let (base, proof) = history(&messages).expect("opaque");
    assert_eq!(base, messages);
    assert_eq!(proof["opaque_read_progress"], true);
    let (output, _) = view(&request, &messages).expect("opaque offer");
    let stage = frame(output.last().expect("offer"))["source_stage"].clone();
    assert!(stage["reference_in_recorded_context"].is_null());
    assert_eq!(stage["execution_authority"], false);
}
#[test]
fn window20_newer_unknown_context_never_reuses_older_healthy_stage() {
    let (messages, _) = original("detailed");
    let (mut base, _) = history(&messages).expect("base");
    assert_eq!(source_stage(&base)["reference_in_recorded_context"], true);
    base.push(
        crate::brain::feedback_message(
            "unknown-context",
            "read_context",
            r#"{"health":"SourceUnavailable"}"#,
            false,
        )
        .expect("unknown latest context"),
    );
    let stage = source_stage(&base);
    assert!(stage["reference_in_recorded_context"].is_null());
    assert_eq!(stage["reference_source_indexes"], json!([]));
}
