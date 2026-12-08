//! Original v17 failure regression: preserve source content and scope while compacting duplicates.
use super::*;
fn original() -> (Vec<Message>, runifold::model::ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window17_messages.json"
    ))
    .expect("original v17 records");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("messages"),
        serde_json::from_value(fixture["recorded_v17_request"].clone()).expect("request"),
    )
}
fn progress(messages: &[Message]) -> Value {
    messages
        .iter()
        .filter_map(|m| match m.content.as_slice() {
            [ContentPart::Text { text }] if m.role == runifold::model::Role::User => {
                serde_json::from_str::<Value>(text).ok()
            }
            _ => None,
        })
        .find(|v| v["reading_progress"] == "recorded-reference-byte-ranges-v1")
        .expect("recorded byte progress")
}
#[test]
fn window18_reproduces_old_capacity_and_keeps_full_reference_when_next_request_fits() {
    let (messages, request) = original();
    let prefix = &messages[..46];
    let (old, manifest) = progress_view(&request, prefix).expect("original v17 view");
    assert_eq!(
        serde_json::to_value(old).expect("old"),
        serde_json::to_value(&request.messages).expect("actual request")
    );
    assert_eq!(manifest, request.metadata[crate::brain::window::KEY]);
    let (old_next, old_meta) =
        progress_view(&request, &messages).expect("unpublished original next");
    let mut next = request.clone();
    next.messages = old_next;
    next.metadata
        .insert(crate::brain::window::KEY.into(), old_meta);
    let old_budget = crate::brain::input_budget::request_record(&next);
    let old_bytes = serde_json::to_vec(&next).expect("old serialized").len();
    assert!(
        old_budget.is_err(),
        "reproduce original unpublished Capacity"
    );
    let (new, new_meta) = compact_progress_view(&request, &messages).expect("compact view");
    let data = progress(&new);
    let source = &data["sources"][0];
    assert_eq!(source["source_bytes"], 4039);
    assert_eq!(source["covered_bytes"], 4039);
    assert_eq!(source["reference_text_included"], true);
    assert_eq!(source["original_reference_truncated"], false);
    assert_eq!(
        source["retained_reference_text"]
            .as_str()
            .expect("entire retained text")
            .len(),
        3701
    );
    assert_eq!(source["next_uncovered_offset"], Value::Null);
    next.messages = new;
    next.metadata
        .insert(crate::brain::window::KEY.into(), new_meta);
    let new_budget = crate::brain::input_budget::request_record(&next);
    println!(
        "window18_original_next_bytes={old_bytes} original_budget={old_budget:?} new_bytes={} new_budget={new_budget:?}",
        serde_json::to_vec(&next).expect("new").len()
    );
    new_budget.expect("same original 8k estimate limit with full source retained");
}
#[test]
fn window18_keeps_exact_last_slice_original_query_scope_time_status_and_digests() {
    let (messages, request) = original();
    let original_bytes = serde_json::to_vec(&messages).expect("source bytes");
    let [ContentPart::ToolResult(raw)] = messages.last().expect("last reply").content.as_slice()
    else {
        panic!("reply");
    };
    let [ContentPart::Text { text }] = raw.content.as_slice() else {
        panic!("original body");
    };
    let full: Value = serde_json::from_str(text).expect("full outcome");
    let wire = &full["worker_reply"];
    let compact = crate::learning_context_feedback::project_recorded_reference_read(text)
        .expect("known source");
    let value: Value = serde_json::from_str(&compact).expect("view");
    assert_eq!(value["content_utf8"], wire["evidence"]["content_utf8"]);
    assert_eq!(value["selection"], wire["selection"]);
    assert_eq!(value["original_status"], wire["status"]);
    assert_eq!(
        value["original_result_sha256"],
        kinetra_protocol::learning_content_digest(text)
    );
    assert_eq!(
        value["original_read_wire_sha256"],
        full["original_read_wire_sha256"]
    );
    for field in ["task_id", "session_id", "clock_id", "clock_kind"] {
        assert_eq!(value["scope"][field], wire[field]);
    }
    for field in [
        "cause",
        "requested_at_nanos",
        "deadline_nanos",
        "completed_at_nanos",
    ] {
        assert_eq!(value["query"][field], wire[field]);
    }
    assert_eq!(value["query"]["ordinal"], wire["query_ordinal"]);
    for field in [
        "offset",
        "next_offset",
        "returned_bytes",
        "reaches_end",
        "complete_document_included",
    ] {
        assert_eq!(value["returned"][field], wire["evidence"][field]);
    }
    for flag in [
        "execution_authority",
        "current_access_granted",
        "current_freshness_verified",
        "model_delivery_verified",
        "observation_refreshed",
        "memory_current_repository_verified",
        "physical_truth_authenticated",
        "producer_authenticated",
    ] {
        assert_eq!(value[flag], false);
    }
    assert!(compact.len() < text.len());
    let (output, _) = compact_progress_view(&request, &messages).expect("complete next input");
    assert!(output.iter().any(|m| match m.content.as_slice() {
        [ContentPart::ToolResult(r)] =>
            r.call_id == raw.call_id
                && matches!(r.content.as_slice(),[ContentPart::Text{text}] if text==&compact),
        _ => false,
    }));
    assert_eq!(
        serde_json::to_vec(&messages).expect("unchanged history"),
        original_bytes
    );
}
#[test]
fn window18_points_to_first_uncovered_byte_instead_of_restarting_from_last_duplicate() {
    let (messages, request) = original();
    for pairs in [15, 16, 17, 18] {
        let (output, _) =
            compact_progress_view(&request, &messages[..2 + 2 * pairs]).expect("actual prefix");
        let value = progress(&output);
        let source = &value["sources"][0];
        assert_eq!(source["next_uncovered_offset"], 3836);
        assert_eq!(source["contiguous_prefix_bytes"], 3836);
        assert_eq!(source["reference_text_included"], false);
        assert_eq!(source["retained_reference_text"], Value::Null);
    }
}
#[test]
fn window18_unknown_nested_status_or_metadata_preserves_opaque_originals() {
    let (messages, _) = original();
    for change in ["status", "manifest", "bytes"] {
        let mut modified = messages.clone();
        let [ContentPart::ToolResult(r)] = modified[17].content.as_mut_slice() else {
            panic!("first original read");
        };
        let [ContentPart::Text { text }] = r.content.as_mut_slice() else {
            panic!("reply");
        };
        let mut value: Value = serde_json::from_str(text).expect("source");
        match change {
            "status" => value["worker_reply"]["status"]["unknown_future"] = json!(true),
            "manifest" => {
                value["worker_reply"]["evidence"]["original_manifest_record"]["future"] =
                    json!(true);
            }
            _ => value["worker_reply"]["evidence"]["content_utf8"] = json!("changed"),
        }
        *text = value.to_string();
        let (output, manifest) = compact_progress_project(&modified).expect("opaque fallback");
        assert_eq!(output, modified);
        assert_eq!(manifest["opaque_read_progress"], true);
    }
}
