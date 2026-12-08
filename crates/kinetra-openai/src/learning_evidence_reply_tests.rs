//! Original retained actual Worker replies; mutations below are controlled counterexamples.
use super::*;
const ORIGINALS: &str = include_str!("learning_evidence_actual_worker.json");
fn cases() -> Vec<Value> {
    serde_json::from_str(ORIGINALS).expect("retained Worker cases")
}
fn original(case: &Value) -> DanceTaskDeclaration {
    crate::learning_context_declaration(&case["bootstrap_fields"].to_string())
        .expect("original task fields")
}
fn check(case: &Value, raw: &str) -> Result<String> {
    let wire: Value = serde_json::from_str(raw).expect("original reply");
    let selection: LearningEvidenceRequest =
        serde_json::from_value(wire["selection"].clone()).expect("selection");
    learning_context_evidence_result_feedback(
        raw,
        case["context_utf8"].as_str().expect("original Context"),
        &original(case),
        &selection,
    )
}
#[test]
fn actual_worker_evidence_outcomes_bind_exact_original_source_scope_charge_and_utf8() {
    let mut count = 0;
    for case in cases().into_iter().filter(|case| {
        let context: Value =
            serde_json::from_str(case["context_utf8"].as_str().expect("Context")).expect("wire");
        context["memory_configured"] != false || context["original_memory_queries"] == 0
    }) {
        for raw in case["reads_utf8"].as_array().expect("reads") {
            let raw = raw.as_str().expect("wire");
            let wire: Value = serde_json::from_str(raw).expect("original");
            let projected = check(&case, raw).unwrap_or_else(|e| {
                panic!(
                    "actual Worker outcome source={} query={} health={}: {e}",
                    case["source_producer"], wire["query_ordinal"], wire["health"]
                )
            });
            let result: Value = serde_json::from_str(&projected).expect("feedback");
            assert_eq!(result["worker_reply"], wire);
            assert_eq!(result["available"], wire["health"] == "Prepared");
            assert_eq!(
                result["original_read_wire_sha256"],
                kinetra_protocol::learning_content_digest(raw)
            );
            assert!(projected.len() <= crate::MAX_CONTEXT_BYTES);
            for name in [
                "execution_authority",
                "current_freshness_verified",
                "model_delivery_verified",
                "producer_authenticated",
                "physical_truth_authenticated",
                "memory_current_repository_verified",
                "observation_refreshed",
            ] {
                assert_eq!(result[name], false);
            }
            count += 1;
        }
    }
    assert_eq!(count, 21);
}
#[test]
fn owner_evidence_refuses_changed_charge_clock_window_status_and_promoted_authority() {
    let case = &cases()[0];
    let raw = case["reads_utf8"][0].as_str().expect("raw");
    let wire: Value = serde_json::from_str(raw).expect("wire");
    let original = original(case);
    let context = case["context_utf8"].as_str().expect("Context");
    let selection = serde_json::from_value(wire["selection"].clone()).expect("selection");
    for (pointer, value) in [
        ("/query_ordinal", json!(2)),
        ("/cause", json!("00000000000000000000000000000001")),
        ("/requested_at_nanos", json!(0)),
        ("/deadline_nanos", json!(999)),
        ("/completed_at_nanos", wire["deadline_nanos"].clone()),
        ("/clock_kind", json!("realtime")),
        ("/session_id", json!("foreign")),
        ("/status/queries", json!(0)),
        ("/status/model_calls", json!(99)),
        ("/status/task_completed", json!(true)),
        ("/status/phase", json!("Completed")),
        ("/status/candidate_revision", json!(99)),
        ("/status/continuation_blocked_by", json!("unknown")),
        ("/source_pins_checked", json!(false)),
        ("/evidence/content_utf8", json!("changed original bytes")),
        ("/evidence/source_bytes", json!(0)),
        ("/evidence/original_record/version", json!(2)),
        ("/evidence/original_record/recorded_at_nanos", json!(1)),
        ("/evidence/original_manifest_record/cause", json!("foreign")),
        ("/health", json!("Pending")),
    ] {
        let mut bad = wire.clone();
        *bad.pointer_mut(pointer).expect("original field") = value;
        assert!(
            learning_context_evidence_result_feedback(
                &bad.to_string(),
                context,
                &original,
                &selection
            )
            .is_err(),
            "{pointer}"
        );
    }
    for name in [
        "execution_authority",
        "current_freshness_verified",
        "result_delivered",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
        "observation_refreshed",
    ] {
        let mut bad = wire.clone();
        bad[name] = json!(true);
        assert!(
            learning_context_evidence_result_feedback(
                &bad.to_string(),
                context,
                &original,
                &selection
            )
            .is_err(),
            "{name}"
        );
    }
    let mut bad = wire.clone();
    bad["extra"] = json!(0);
    assert!(check(case, &bad.to_string()).is_err());
    let duplicate = raw.replacen('{', "{\"health\":\"Prepared\",", 1);
    assert!(
        learning_context_evidence_result_feedback(&duplicate, context, &original, &selection)
            .is_err()
    );
    let mut bad = wire.clone();
    bad["evidence"]["selected_memory_access"] = json!({});
    assert!(check(case, &bad.to_string()).is_err());
}
#[test]
fn original_memory_access_assertions_never_become_verified_repository_or_source_authority() {
    let case = &cases()[3];
    let raw = case["reads_utf8"][0].as_str().expect("Memory");
    let wire: Value = serde_json::from_str(raw).expect("wire");
    check(case, raw).expect("original current-access assertions");
    let prefix = "/evidence/selected_memory_access/";
    for (name, value) in [
        ("all_original_records_current", json!(false)),
        ("historical_record_count", json!(0)),
        ("current_selected_hit_count", json!(2)),
        ("original_generation", json!(0)),
        ("current_generation", json!(1)),
        ("current_snapshot_sha256", json!(vec![0; 32])),
        ("principal_id", json!("foreign")),
        ("robot_id", json!("foreign")),
        ("retention_checked_at_nanos", json!(0)),
        ("retention_clock_kind", json!("simulation")),
        ("retention_clock_id", json!("foreign")),
        ("execution_authority", json!(true)),
        ("producer_authenticated", json!(true)),
        ("physical_truth_authenticated", json!(true)),
        ("observation_refreshed", json!(true)),
        ("continuing_access_lease", json!(true)),
    ] {
        let mut bad = wire.clone();
        *bad.pointer_mut(&format!("{prefix}{name}"))
            .expect("original field") = value;
        assert!(check(case, &bad.to_string()).is_err(), "{name}");
    }
    let mut bad = wire.clone();
    bad["evidence"]
        .as_object_mut()
        .expect("evidence")
        .remove("selected_memory_access");
    assert!(check(case, &bad.to_string()).is_err());
    // A future store digest is not independently authenticated by this pure adapter.
    let mut other = wire.clone();
    other["evidence"]["selected_memory_access"]["current_snapshot_sha256"] = json!(vec![1; 32]);
    let result: Value =
        serde_json::from_str(&check(case, &other.to_string()).expect("opaque producer assertion"))
            .expect("projection");
    assert_eq!(result["memory_current_repository_verified"], false);
}
#[test]
fn refusal_and_selection_binding_never_release_healthy_data_or_hide_expiration() {
    let cases = cases();
    let case = &cases[3];
    let raw = case["reads_utf8"][1].as_str().expect("refusal");
    let wire: Value = serde_json::from_str(raw).expect("wire");
    let original = original(case);
    let context = case["context_utf8"].as_str().expect("Context");
    let selection: LearningEvidenceRequest =
        serde_json::from_value(wire["selection"].clone()).expect("selection");
    for health in ["Expired", "Capacity", "Binding", "SourceUnavailable"] {
        let mut value = wire.clone();
        value["health"] = json!(health);
        if health == "Expired" {
            value["completed_at_nanos"] = value["deadline_nanos"].clone();
            value["status"]["simulation_time_nanos"] = value["completed_at_nanos"].clone();
        }
        let result: Value = serde_json::from_str(
            &learning_context_evidence_result_feedback(
                &value.to_string(),
                context,
                &original,
                &selection,
            )
            .expect("explicit refusal"),
        )
        .expect("projection");
        assert_eq!(result["available"], false);
        assert!(result["worker_reply"]["evidence"].is_null());
    }
    let mut bad = wire.clone();
    bad["evidence"] = json!({"content_utf8":"leaked"});
    assert!(check(case, &bad.to_string()).is_err());
    let wrong = LearningEvidenceRequest::new(
        selection.context(),
        selection.source_index(),
        selection.source_sha256(),
        selection.offset() + 1,
        selection.maximum_bytes(),
    )
    .expect("different window");
    assert!(learning_context_evidence_result_feedback(raw, context, &original, &wrong).is_err());
    assert!(
        learning_context_evidence_result_feedback(
            raw,
            cases[0]["context_utf8"].as_str().expect("foreign Context"),
            &original,
            &selection
        )
        .is_err()
    );
}

#[test]
fn unconfigured_charged_memory_context_keeps_original_adapter_refusal() {
    let case = &cases()[2];
    let declaration = original(case);
    let context = case["context_utf8"].as_str().expect("original Context");
    let wire: Value = serde_json::from_str(context).expect("original wire");
    assert_eq!(wire["memory_configured"], false);
    assert_eq!(wire["original_memory_queries"], 1);
    assert!(crate::learning_context_tool_feedback(context, &declaration).is_err());
    for raw in case["reads_utf8"].as_array().expect("original reads") {
        assert!(check(case, raw.as_str().expect("raw")).is_err());
    }
}
