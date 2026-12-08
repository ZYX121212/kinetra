//! Original failed-source Worker receipt and explicitly constructed refusal mutations.
use super::*;
const RAW: &str = include_str!("learning_context_actual_refusal.json");
fn original() -> DanceTaskDeclaration {
    crate::learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
        .expect("independent original task")
}
#[test]
fn original_source_unavailable_is_explicit_refusal_with_exact_bytes_and_no_validity_uplift() {
    assert!(learning_context_tool_feedback(RAW, &original()).is_err());
    let text = learning_context_result_feedback(RAW, &original()).expect("original refusal");
    let value = decode(text.as_bytes()).expect("closed projection");
    assert_eq!(value["context_projection"], "learning-context-refusal-v1");
    assert_eq!(value["worker_refusal"], "SourceUnavailable");
    assert_eq!(value["original_reply_utf8"], RAW);
    assert_eq!(
        value["original_wire_sha256"],
        kinetra_protocol::learning_content_digest(RAW)
    );
    for field in [
        "available",
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
        "wall_expiry_independently_verified",
    ] {
        assert_eq!(value[field], false);
    }
    assert_eq!(value["query_ordinal"], 6);
    assert_eq!(value["original_status"]["phase"], "Execute");
}
#[test]
fn refusal_projection_refuses_foreign_scope_positive_claims_extra_fields_and_reset_charges() {
    let source = decode(RAW.as_bytes()).expect("original failed-source data");
    for (path, replacement) in [
        ("/task_id", json!(format!("{:032x}", 9))),
        ("/session_id", json!(format!("{:032x}", 9))),
        ("/clock_id", json!(format!("{:032x}", 9))),
        ("/context_id", json!(format!("{:032x}", 9))),
        ("/clock_kind", json!("monotonic")),
        ("/query_ordinal", json!(0)),
        ("/query_ordinal", json!(7)),
        ("/deadline_nanos", json!(u64::MAX)),
        ("/completed_at_nanos", json!(0)),
        ("/source_contents_verified", json!(true)),
        ("/source_manifest", json!({})),
        ("/context_archive_hex", json!("")),
        ("/execution_authority", json!(true)),
        ("/producer_authenticated", json!(true)),
        ("/result_delivered", json!(true)),
        ("/current_freshness_verified", json!(true)),
        ("/memory_current_repository_verified", json!(true)),
        ("/original_memory_queries", json!(1)),
        ("/status/task_completed", json!(true)),
        ("/status/phase", json!("Completed")),
        ("/status/model_calls", json!(25)),
        ("/status/queries", json!(0)),
        ("/status/motions", json!(u64::MAX)),
        ("/status/candidate_revision", json!(4)),
        ("/health", json!("Pending")),
        ("/reason", json!("x".repeat(257))),
    ] {
        let mut changed = source.clone();
        *changed.pointer_mut(path).expect("original field") = replacement;
        assert!(
            learning_context_result_feedback(&changed.to_string(), &original()).is_err(),
            "{path}"
        );
    }
    let mut changed = source.clone();
    changed["permit"] = json!("forbidden");
    assert!(learning_context_result_feedback(&changed.to_string(), &original()).is_err());
    let duplicate = RAW.replacen('{', "{\"health\":\"Expired\",", 1);
    assert!(learning_context_result_feedback(&duplicate, &original()).is_err());
    let mut changed = source;
    changed["completed_at_nanos"] = changed["deadline_nanos"].clone();
    changed["status"]["simulation_time_nanos"] = changed["completed_at_nanos"].clone();
    assert!(learning_context_result_feedback(&changed.to_string(), &original()).is_err());
}
#[test]
fn explicit_refusals_remain_unavailable_and_prepared_v1_bytes_are_unchanged() {
    let prepared = include_str!("learning_context_actual_passed.json");
    assert_eq!(
        learning_context_result_feedback(prepared, &original()).expect("complete prepared"),
        learning_context_tool_feedback(prepared, &original()).expect("unchanged pure v1")
    );
    for health in ["Expired", "Capacity"] {
        let mut constructed = decode(RAW.as_bytes()).expect("original shape");
        constructed
            .as_object_mut()
            .expect("object")
            .remove("reason");
        constructed["health"] = json!(health);
        let at = constructed[if health == "Expired" {
            "deadline_nanos"
        } else {
            "requested_at_nanos"
        }]
        .clone();
        constructed["completed_at_nanos"] = at.clone();
        constructed["status"]["simulation_time_nanos"] = at;
        let text = learning_context_result_feedback(&constructed.to_string(), &original())
            .expect("explicitly constructed refusal");
        let value = decode(text.as_bytes()).expect("projection");
        assert_eq!(value["available"], false);
        assert_eq!(value["worker_refusal"], health);
        assert_eq!(value["wall_expiry_independently_verified"], false);
    }
}
