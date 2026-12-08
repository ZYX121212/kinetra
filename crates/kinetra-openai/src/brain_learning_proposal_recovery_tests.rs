//! Original real v14 rejection and capacity regressions; no provider or device calls.
use super::*;
fn original() -> (Vec<Message>, ModelRequest, ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window14_messages.json"
    ))
    .expect("original real v14 records");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("messages"),
        serde_json::from_value(fixture["recorded_v14_request"].clone()).expect("request"),
        serde_json::from_value(fixture["candidate_offer_request"].clone())
            .expect("candidate tools"),
    )
}
fn correction_result(messages: &[Message]) -> &runifold::model::ToolResult {
    let [ContentPart::ToolCall(call)] = &messages[24].content[messages[24].content.len() - 1..]
    else {
        panic!("rejected call");
    };
    messages
        .iter()
        .flat_map(|m| &m.content)
        .find_map(|p| match p {
            ContentPart::ToolResult(r) if r.call_id == call.id => Some(r),
            _ => None,
        })
        .expect("correction result")
}
fn text(result: &runifold::model::ToolResult) -> &str {
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        panic!("text");
    };
    text
}
fn body(message: &Message) -> Value {
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        panic!("one text");
    };
    serde_json::from_str(text).expect("body")
}
#[test]
fn window15_preserves_actual_v14_input_and_retires_only_consumed_correction_schema() {
    let (messages, request, candidate) = original();
    let original_bytes = serde_json::to_vec(&messages).expect("source");
    let prefix = &messages[..26];
    let (old, manifest) =
        super::super::thin_decision::view(&request, prefix).expect("original v14 view");
    assert_eq!(
        serde_json::to_value(&old).expect("old"),
        serde_json::to_value(&request.messages).expect("recorded")
    );
    assert_eq!(manifest, request.metadata[KEY]);
    let (new, manifest) = history(&messages).expect("new history");
    let (old_history, _) =
        super::super::thin_decision::history(&messages).expect("unmodified v14 history");
    assert_eq!(new.len(), old_history.len());
    for (new_message, old_message) in new.iter().zip(&old_history) {
        if matches!(old_message.content.first(), Some(ContentPart::ToolResult(r)) if r.call_id == correction_result(&messages).call_id)
        {
            continue;
        }
        assert_eq!(
            new_message, old_message,
            "no decision fields, reading findings or source bytes may be retired by this correction rule"
        );
    }
    let old_result = correction_result(&messages);
    let new_result = new
        .iter()
        .flat_map(|m| &m.content)
        .find_map(|p| match p {
            ContentPart::ToolResult(r) if r.call_id == old_result.call_id => Some(r),
            _ => None,
        })
        .expect("historical correction");
    let value: Value = serde_json::from_str(text(new_result)).expect("historical JSON");
    let raw: Value = serde_json::from_str(text(old_result)).expect("original");
    assert_eq!(value["original_status"], raw["status"]);
    assert_eq!(value["executed"], false);
    assert_eq!(value["current_status_verified"], false);
    assert_eq!(value["original_status"]["candidate_revision"], 0);
    assert_eq!(value["original_status"]["candidates"], 1);
    assert!(value.get("expected_tools").is_none());
    assert_eq!(
        manifest["historical_status_corrections"]
            .as_array()
            .expect("refs")
            .len(),
        1
    );
    assert!(
        new.contains(&messages[24]),
        "all original rejected proposal prose and arguments remain"
    );
    let latest = new.last().expect("latest Context");
    assert!(
        matches!(latest.content.first(),Some(ContentPart::ToolResult(r)) if r.name.as_deref()==Some("read_context"))
    );
    let mut next = candidate.clone();
    let (old_next, old_manifest) =
        super::super::thin_decision::view(&candidate, &messages).expect("old next request");
    next.messages = old_next;
    next.metadata.insert(KEY.into(), old_manifest);
    let old_budget = crate::brain::input_budget::request_record(&next);
    let old_bytes = serde_json::to_vec(&next).expect("old request").len();
    let (new_next, new_manifest) = view(&candidate, &messages).expect("new next");
    next.messages = new_next;
    next.metadata.insert(KEY.into(), new_manifest);
    let new_budget = crate::brain::input_budget::request_record(&next);
    println!(
        "window15_original_v14_next_bytes={old_bytes} old_budget={old_budget:?} new_bytes={} new_budget={new_budget:?}",
        serde_json::to_vec(&next).expect("new").len()
    );
    assert!(
        old_budget.is_err(),
        "reconstruct original local capacity refusal"
    );
    assert!(
        new_budget.is_ok(),
        "new correction scope fits unchanged estimate limit"
    );
    assert_eq!(
        serde_json::to_vec(&messages).expect("retained originals"),
        original_bytes
    );
}
#[test]
fn window15_immediate_correction_and_unknown_status_remain_exact() {
    let (messages, _, _) = original();
    let (immediate, manifest) = history(&messages[..26]).expect("immediate correction");
    assert!(immediate.contains(&messages[25]));
    assert_eq!(manifest["historical_status_corrections"], json!([]));
    for change in [
        "unknown_status",
        "unknown_result",
        "wrong_identity",
        "non_error",
    ] {
        let mut modified = messages.clone();
        let [ContentPart::ToolResult(result)] = modified[25].content.as_mut_slice() else {
            panic!("source");
        };
        let mut value: Value = serde_json::from_str(text(result)).expect("original");
        match change {
            "unknown_status" => value["status"]["future_authority"] = json!(true),
            "unknown_result" => value["future_field"] = json!(true),
            "wrong_identity" => result.call_id = "different_call".into(),
            _ => result.is_error = false,
        }
        result.content = vec![ContentPart::text(value.to_string())];
        let (new, manifest) = history(&modified).expect("opaque fallback");
        assert!(new.contains(&modified[25]), "{change}");
        assert_eq!(manifest["historical_status_corrections"], json!([]));
    }
}
#[test]
fn window15_candidate_guidance_comes_from_current_schema_and_is_not_a_candidate() {
    let (messages, request, mut candidate) = original();
    let (offer, manifest) = snapshot(&candidate, &messages).expect("candidate offer");
    let guide = &body(&offer)["candidate_schema_guidance"];
    assert_eq!(guide["arrive_ms_minimum"], 1);
    assert_eq!(guide["execution_authority"], false);
    assert_eq!(guide["candidate_supplied"], false);
    assert!(guide.get("cues").is_none());
    assert_eq!(
        manifest["offer_message_sha256"],
        digest(&offer).expect("hash")
    );
    candidate
        .tools
        .iter_mut()
        .find(|t| t.name == "submit_dance_candidate")
        .expect("candidate")
        .input_schema["properties"]["cues"]["items"]["properties"]["arrive_ms"]["minimum"] =
        json!(7);
    let (other, _) = snapshot(&candidate, &messages).expect("changed actual schema");
    assert_eq!(
        body(&other)["candidate_schema_guidance"]["arrive_ms_minimum"],
        7
    );
    let (read_offer, _) = snapshot(&request, &messages).expect("read context offer");
    assert!(body(&read_offer).get("candidate_schema_guidance").is_none());
}
