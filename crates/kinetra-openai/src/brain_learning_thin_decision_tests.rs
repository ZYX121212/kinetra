//! Actual v13 request regressions; selected facts do not become full-context consumption.
use super::*;
fn original() -> (Vec<Message>, ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window13_messages.json"
    ))
    .expect("original actual input");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("history"),
        serde_json::from_value(fixture["recorded_v13_request"].clone()).expect("request"),
    )
}
fn latest_context(messages: &[Message]) -> String {
    messages
        .iter()
        .rev()
        .find_map(|m| {
            let [ContentPart::ToolResult(r)] = m.content.as_slice() else {
                return None;
            };
            if r.name.as_deref() != Some("read_context") {
                return None;
            }
            let [ContentPart::Text { text }] = r.content.as_slice() else {
                return None;
            };
            Some(text.clone())
        })
        .expect("latest context")
}
fn original_decision(messages: &[Message]) -> String {
    crate::learning_context_feedback::project_recorded_decision(&latest_context(messages))
        .expect("original complete decision")
}
#[test]
fn window14_preserves_original_actual_v13_input_and_reduces_context_metadata() {
    let (messages, request) = original();
    let before = serde_json::to_vec(&messages).expect("source");
    let (old, manifest) =
        super::super::current_offer::view(&request, &messages).expect("old exact view");
    assert_eq!(old.len(), request.messages.len());
    for (i, (a, b)) in old.iter().zip(&request.messages).enumerate() {
        assert!(
            serde_json::to_value(a).expect("a") == serde_json::to_value(b).expect("b"),
            "actual v13 mismatch {i}"
        );
    }
    assert_eq!(manifest, request.metadata[super::super::KEY]);
    let (new, manifest) = view(&request, &messages).expect("new view");
    assert_eq!(manifest["profile"]["version"], 14);
    assert_eq!(
        manifest["selected_decision_views"]
            .as_array()
            .expect("selected")
            .len(),
        1
    );
    let old_context = latest_context(&old);
    let new_context = latest_context(&new);
    assert!(new_context.len() + 1500 < old_context.len());
    assert_eq!(new.last(), old.last(), "current offer is unchanged");
    let old_read=old.iter().find(|m|matches!(m.content.first(),Some(ContentPart::ToolResult(r)) if r.name.as_deref()==Some("read_evidence"))).expect("original pending read");
    assert!(
        new.contains(old_read),
        "latest pending source slice stays exact"
    );
    assert_eq!(
        serde_json::to_vec(&messages).expect("journal source unchanged"),
        before
    );
    println!(
        "window14_actual_v13_context_bytes={} selected_context_bytes={} original_v13_exact=true latest_evidence_and_current_offer_unchanged=true provider_token_reduction_not_measured=true",
        old_context.len(),
        new_context.len()
    );
}
#[test]
fn window14_keeps_original_state_lineage_current_revision_usage_and_exact_selections() {
    let (messages, _) = original();
    let full: Value = serde_json::from_str(&original_decision(&messages)).expect("full decision");
    let selected: Value = serde_json::from_str(
        &crate::learning_context_feedback::project_thin_decision(&original_decision(&messages))
            .expect("thin"),
    )
    .expect("view");
    for flag in [
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
        "observation_refreshed",
        "complete_original_packet_included",
        "complete_source_metadata_included",
        "complete_observation_included",
        "source_documents_included",
    ] {
        assert_eq!(selected[flag], false);
    }
    assert_eq!(selected["original_packet_and_metadata_in_journal"], true);
    assert!(selected.get("original_packet").is_none());
    assert!(selected.get("source_manifest").is_none());
    for field in ["assembled", "temporal", "usage", "current"] {
        assert_eq!(selected[field], full["original_packet"][field]);
    }
    for field in ["observed", "source", "until", "version"] {
        assert_eq!(
            selected["observation_metadata"][field],
            full["original_packet"]["observation"][field]
        );
    }
    assert!(selected["observation_metadata"].get("value").is_none());
    for field in [
        "phase",
        "memory",
        "assessment_at_original_assembly",
        "pose",
        "velocity",
    ] {
        assert_eq!(
            selected["decision_view"][field],
            full["decision_view"][field]
        );
    }
    assert_eq!(
        selected["decision_view"]["complete_observation"],
        "original_context_journal:/original_packet/observation"
    );
    let refs = selected["source_read_references"]["sources"]
        .as_array()
        .expect("refs");
    assert_eq!(
        refs.len(),
        full["source_references"].as_array().expect("sources").len()
    );
    for (i, source) in refs.iter().enumerate() {
        assert_eq!(source["source_index"], i);
        assert_eq!(
            source["source_sha256"],
            full["source_references"][i]["sha256"]
        );
        assert_eq!(
            source["source_bytes"],
            full["source_references"][i]["bytes"]
        );
        assert_eq!(
            source["recorded_at_nanos"],
            full["source_manifest"]["sources"][i]["recorded_at_nanos"]
        );
        assert_eq!(
            source["revision"],
            full["source_manifest"]["sources"][i]["revision"]
        );
        assert_eq!(
            source["schema"],
            full["original_packet"]["sources"][i]["schema"]
        );
        assert_eq!(source["document_included"], false);
    }
}
#[test]
fn window14_copies_original_numeric_spellings_without_rounding_or_claiming_new_observations() {
    let (messages, _) = original();
    let original = original_decision(&messages);
    assert!(original.contains("\"x_meters\":0.0"));
    // Controlled serialization probe, not an observed position or physical fact.
    let changed = original.replace("\"x_meters\":0.0", "\"x_meters\":212.60291625469299");
    let thin = crate::learning_context_feedback::project_thin_decision(&changed)
        .expect("raw numeric projection");
    assert!(thin.contains("\"x_meters\":212.60291625469299"));
    assert!(!thin.contains("212.602916254693"));
    let value: Value = serde_json::from_str(&thin).expect("view");
    assert_eq!(value["observation_refreshed"], false);
    assert_eq!(value["execution_authority"], false);
}
#[test]
fn window14_unknown_packet_fields_and_foreign_source_clocks_are_not_silently_omitted() {
    let (messages, _) = original();
    let decision = original_decision(&messages);
    let mut value: Value = serde_json::from_str(&decision).expect("source");
    value["original_packet"]["unknown_new_decision_fact"] = json!(1);
    assert!(crate::learning_context_feedback::project_thin_decision(&value.to_string()).is_err());
    let mut value: Value = serde_json::from_str(&decision).expect("source");
    value["original_packet"]["sources"][0]["recorded"]["epoch"] = json!(vec![1u8; 16]);
    assert!(crate::learning_context_feedback::project_thin_decision(&value.to_string()).is_err());
    let mut messages = messages;
    let i=messages.iter().rposition(|m|matches!(m.content.first(),Some(ContentPart::ToolResult(r)) if r.name.as_deref()==Some("read_context"))).expect("last source");
    let [ContentPart::ToolResult(r)] = messages[i].content.as_mut_slice() else {
        panic!("result")
    };
    let [ContentPart::Text { text }] = r.content.as_mut_slice() else {
        panic!("text")
    };
    let mut source: Value = serde_json::from_str(text).expect("complete");
    source["unknown_new_decision_fact"] = json!(1);
    *text = source.to_string();
    let unknown = messages[i].clone();
    let (new, manifest) = history(&messages).expect("opaque fallback");
    assert!(new.contains(&unknown));
    let [ContentPart::ToolResult(source)] = unknown.content.as_slice() else {
        panic!("source")
    };
    assert!(
        !manifest["selected_decision_views"]
            .as_array()
            .expect("known views")
            .iter()
            .any(|v| v["call_id"] == source.call_id),
        "the unknown newest Context stays opaque; older known historical views may still project"
    );
}
