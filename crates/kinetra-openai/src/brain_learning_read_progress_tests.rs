//! Exact original v16 read-loop regression; no provider calls or inferred understanding.
use super::*;
fn original() -> (Vec<Message>, runifold::model::ModelRequest) {
    let value: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window16_messages.json"
    ))
    .expect("original actual records");
    (
        serde_json::from_value(value["original_messages"].clone()).expect("messages"),
        serde_json::from_value(value["recorded_v16_request"].clone()).expect("request"),
    )
}
#[test]
fn window17_preserves_exact_v16_input_and_original_latest_slice_with_byte_progress() {
    let (messages, request) = original();
    let prefix = &messages[..48];
    let (old, mut manifest) =
        crate::brain::window::proposal_recovery::view(&request, prefix).expect("original v16 view");
    manifest["profile"] = crate::brain::window::learning_evidence_required_profile();
    assert_eq!(
        serde_json::to_value(&old).expect("old"),
        serde_json::to_value(&request.messages).expect("recorded")
    );
    assert_eq!(manifest, request.metadata["kinetra_state_window"]);
    let before = serde_json::to_vec(&messages).expect("original bytes");
    let (new, manifest) = super::super::progress_view(&request, prefix).expect("new view");
    assert_eq!(manifest["profile"]["version"], 17);
    assert!(new.contains(prefix.last().expect("pending original slice")));
    assert_eq!(
        new.last(),
        old.last(),
        "exact current native offer unchanged"
    );
    let frames = new
        .iter()
        .filter(|m| m.role == runifold::model::Role::User)
        .filter_map(|m| match m.content.as_slice() {
            [super::super::ContentPart::Text { text }] => serde_json::from_str::<Value>(text).ok(),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        frames
            .iter()
            .any(|v| v["reading_progress"] == "recorded-reference-byte-ranges-v1")
    );
    assert!(
        !frames
            .iter()
            .any(|v| v["evidence_history"] == "consumed-evidence-ledger-v1")
    );
    let mut next = request.clone();
    next.messages = new;
    next.metadata
        .insert("kinetra_state_window".into(), manifest);
    println!(
        "window17_original_v16_request_bytes={} new_request_bytes={} new_budget={:?}",
        serde_json::to_vec(&request).expect("old").len(),
        serde_json::to_vec(&next).expect("new").len(),
        crate::brain::input_budget::request_record(&next)
    );
    crate::brain::input_budget::request_record(&next).expect("unchanged estimate bound");
    assert_eq!(
        serde_json::to_vec(&messages).expect("sources retained"),
        before
    );
}
#[test]
fn window17_reference_ranges_cover_unique_bytes_and_preserve_truncation_without_truth_claims() {
    let (messages, _) = original();
    let progress = project(&messages)
        .expect("known outcomes")
        .expect("reference progress");
    let sources = progress["sources"].as_array().expect("sources");
    assert_eq!(sources.len(), 1);
    let source = &sources[0];
    assert_eq!(source["source_bytes"], 1878);
    assert_eq!(source["covered_bytes"], 1878);
    assert_eq!(source["returned_bytes_total"], 8536);
    assert_eq!(source["duplicate_bytes"], 6658);
    assert_eq!(source["ranges"], json!([[0, 1878]]));
    assert_eq!(source["retained_record_ranges_complete"], true);
    assert_eq!(source["original_reference_truncated"], true);
    assert_eq!(source["last_query"], 23);
    for flag in [
        "model_understanding_verified",
        "model_delivery_verified",
        "external_full_fetch_verified",
        "current_access_granted",
        "execution_authority",
        "source_documents_consumed",
    ] {
        assert_eq!(progress[flag], false);
    }
    assert_eq!(project(&messages[..14]).expect("before source reads"), None);
}
#[test]
fn window17_missing_ranges_stay_incomplete_and_repeated_prefix_does_not_add_unique_bytes() {
    let (messages, _) = original();
    let mut gap = messages[..22].to_vec();
    gap.drain(16..18);
    let progress = project(&gap)
        .expect("known remaining slices")
        .expect("partial");
    let source = &progress["sources"][0];
    assert_eq!(source["covered_bytes"], 1366);
    assert_eq!(source["contiguous_prefix_bytes"], 512);
    assert_eq!(source["retained_record_ranges_complete"], false);
    assert_eq!(source["ranges"], json!([[0, 512], [1024, 1878]]));
    let repeated = project(&messages[..24])
        .expect("first cycle plus prefix")
        .expect("known");
    assert_eq!(repeated["sources"][0]["covered_bytes"], 1878);
    assert_eq!(repeated["sources"][0]["duplicate_bytes"], 512);
}
#[test]
fn window17_unknown_or_changed_outcomes_preserve_all_original_messages_without_progress() {
    let (messages, request) = original();
    for change in [
        "unknown", "bytes", "digest", "scope", "cursor", "query", "clock", "deadline",
    ] {
        let mut changed = messages.clone();
        let [super::super::ContentPart::ToolResult(result)] = changed[15].content.as_mut_slice()
        else {
            panic!("first original read");
        };
        let [super::super::ContentPart::Text { text }] = result.content.as_mut_slice() else {
            panic!("body");
        };
        let mut value: Value = serde_json::from_str(text).expect("original outcome");
        match change {
            "unknown" => value["worker_reply"]["evidence"]["future_field"] = json!(true),
            "bytes" => value["worker_reply"]["evidence"]["content_utf8"] = json!("substituted"),
            "digest" => value["worker_reply"]["evidence"]["source_sha256"] = json!(vec![1u8; 32]),
            "scope" => {
                value["worker_reply"]["evidence"]["original_record"]["principal_id"] =
                    json!("foreign");
            }
            "query" => value["worker_reply"]["cause"] = json!("foreign"),
            "clock" => value["worker_reply"]["clock_id"] = json!("foreign"),
            "deadline" => value["worker_reply"]["deadline_nanos"] = json!(u64::MAX),
            _ => value["worker_reply"]["evidence"]["next_offset"] = json!(513),
        }
        *text = value.to_string();
        assert!(project(&changed).is_err(), "{change}");
        let (output, manifest) =
            super::super::progress_project(&changed).expect("opaque original fallback");
        assert_eq!(output, changed, "{change}");
        assert_eq!(manifest["opaque_read_progress"], true);
        let (view, _) =
            super::super::progress_view(&request, &changed).expect("current offer still bounded");
        assert_eq!(&view[..changed.len()], changed.as_slice());
    }
}

#[test]
fn window17_every_original_read_prefix_fits_original_estimate_without_removing_latest_result() {
    let (messages, request) = original();
    for pairs in 7..=23 {
        let prefix = &messages[..2 + 2 * pairs];
        let (output, manifest) =
            super::super::progress_view(&request, prefix).expect("known original prefix");
        assert!(output.contains(prefix.last().expect("latest original")));
        let mut proposed = request.clone();
        proposed.messages = output;
        proposed
            .metadata
            .insert("kinetra_state_window".into(), manifest);
        crate::brain::input_budget::request_record(&proposed)
            .expect("unchanged 8k candidate estimate for each original read prefix");
    }
}
#[test]
fn window17_later_refusal_keeps_historical_coverage_separate_from_current_access() {
    let (mut messages, _) = original();
    let [super::super::ContentPart::ToolResult(result)] = messages[49].content.as_mut_slice()
    else {
        panic!("last read");
    };
    let [super::super::ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("body");
    };
    let mut value: Value = serde_json::from_str(text).expect("original");
    // Controlled refusal-format probe, not a new Worker outcome or provider call.
    value["available"] = json!(false);
    value["worker_reply"]["health"] = json!("Binding");
    value["worker_reply"]["evidence"] = Value::Null;
    *text = value.to_string();
    let progress = project(&messages)
        .expect("recognized refusal")
        .expect("earlier historical bytes");
    assert_eq!(progress["latest_recorded_outcome_health"], "Binding");
    assert_eq!(progress["sources"][0]["covered_bytes"], 1878);
    assert_eq!(
        progress["sources"][0]["retained_record_ranges_complete"],
        true
    );
    assert_eq!(progress["current_access_granted"], false);
    assert_eq!(progress["model_delivery_verified"], false);
    assert_eq!(progress["source_documents_consumed"], false);
}

#[test]
fn window17_keeps_the_exact_retained_reference_for_decisions_only_after_full_byte_coverage() {
    let (messages, _) = original();
    let [super::super::ContentPart::ToolResult(context)] = messages[13].content.as_slice() else {
        panic!("original reference Context");
    };
    let [super::super::ContentPart::Text { text }] = context.content.as_slice() else {
        panic!("context text");
    };
    let context: Value = serde_json::from_str(text).expect("original full result");
    let reference: FetchedLearningReference = serde_json::from_str(
        context["source_materials"][2]["document_json"]
            .as_str()
            .expect("reference document"),
    )
    .expect("original source");
    let partial = project(&messages[..20])
        .expect("three actual slices")
        .expect("partial progress");
    assert_eq!(
        partial["sources"][0]["retained_record_ranges_complete"],
        false
    );
    assert_eq!(partial["sources"][0]["reference_text_included"], false);
    assert_eq!(
        partial["sources"][0]["retained_reference_text"],
        Value::Null
    );
    let complete = project(&messages[..22])
        .expect("four actual slices")
        .expect("covered");
    let source = &complete["sources"][0];
    assert_eq!(source["reference_text_included"], true);
    assert_eq!(source["retained_reference_text"], reference.content);
    assert_eq!(source["reference_id"], reference.digest);
    assert_eq!(
        source["retained_reference_source_url"],
        reference.source_url
    );
    assert_eq!(source["original_reference_truncated"], true);
    assert_eq!(complete["model_understanding_verified"], false);
}

#[test]
fn reviewed_excerpt_is_typed_distinct_from_legacy_and_forged_quote_or_trust_is_refused() {
    let fixture: Value =
        serde_json::from_str(include_str!("learning_evidence_pairs_actual_capacity.json"))
            .expect("original r59");
    let feedback: Value = serde_json::from_str(
        fixture["turns"][15]["tool-result"]["original_result"]
            .as_str()
            .expect("feedback"),
    )
    .expect("JSON");
    let raw = feedback["source_materials"][2]["document_json"]
        .as_str()
        .expect("source");
    assert!(reference(raw, Format::Legacy).is_none());
    let checked = reference(raw, Format::Reviewed).expect("typed selected source and review");
    let value: Value = serde_json::from_str(raw).expect("source JSON");
    assert_eq!(checked.digest, value["document"]["digest"]);
    assert!(checked.truncated);
    for n in 0..5 {
        let mut forged = value.clone();
        match n {
            0 => forged["model_review"]["quoted_text"] = json!("invented unavailable passage"),
            1 => forged["source_authenticated"] = json!(true),
            2 => forged["document"]["content"] = json!("changed bytes"),
            3 => forged["query_ordinal"] = json!(0),
            _ => forged["original_query_deadline_nanos"] = json!(0),
        }
        assert!(reference(&forged.to_string(), Format::Reviewed).is_none());
    }
    if let Some(path) = std::env::var_os("KINETRA_REVIEWED_PROGRESS_EVIDENCE") {
        std::fs::write(path,json!({"typed_selected_reference_and_review_validated":true,"legacy_rejected":true,"forged_quote_trust_and_content_rejected":true,"source_bytes":raw.len(),"source_sha256":kinetra_protocol::learning_content_digest(raw),"reference_id":checked.digest,"truncated":checked.truncated,"provider_calls":0,"execution_authority":false}).to_string()).expect("evidence");
    }
}
