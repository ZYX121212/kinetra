use super::*;
const RAW: &str = include_str!("learning_context_actual_initial.json");
fn original() -> DanceTaskDeclaration {
    crate::learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
        .expect("independent original task")
}
#[test]
fn caller_expiry_preserves_original_scope_hash_charges_but_never_usable_prepared_data() {
    let text =
        learning_context_delivery_refusal_feedback(RAW, &original(), Duration::from_millis(150))
            .expect("caller refusal");
    let value: Value = serde_json::from_str(&text).expect("explicit refusal");
    let source: Value = serde_json::from_str(RAW).expect("original source");
    assert_eq!(value["original_worker_health"], "Prepared");
    assert_eq!(value["caller_refusal"], "OriginalRoundtripExpired");
    assert_eq!(value["original_status"], source["status"]);
    assert_eq!(value["query_ordinal"], source["query_ordinal"]);
    assert_eq!(
        value["original_wire_sha256"],
        kinetra_protocol::learning_content_digest(RAW)
    );
    assert_eq!(value["caller_observed_roundtrip_nanos"], 150_000_000);
    for key in [
        "available",
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "wall_expiry_independently_verified",
        "prepared_sources_usable",
        "observation_refreshed",
    ] {
        assert_eq!(value[key], false);
    }
    for absent in [
        "original_packet",
        "source_materials",
        "source_manifest",
        "original_reply_utf8",
        "context_archive_hex",
    ] {
        assert!(value.get(absent).is_none());
    }
    assert_eq!(
        recorded(RAW, &original(), &text).expect("exact replay"),
        Some((text, 150_000_000))
    );
}
#[test]
fn caller_expiry_cannot_relabel_refused_foreign_invalid_or_not_yet_expired_context() {
    assert!(
        learning_context_delivery_refusal_feedback(
            RAW,
            &original(),
            Duration::from_nanos(99_999_999)
        )
        .is_err()
    );
    assert!(
        learning_context_delivery_refusal_feedback(RAW, &original(), Duration::from_secs(181))
            .is_err()
    );
    assert!(
        learning_context_delivery_refusal_feedback(
            include_str!("learning_context_actual_refusal.json"),
            &original(),
            Duration::from_millis(150)
        )
        .is_err()
    );
    let mut source: Value = serde_json::from_str(RAW).expect("source");
    source["task_id"] = json!(format!("{:032x}", 9));
    assert!(
        learning_context_delivery_refusal_feedback(
            &source.to_string(),
            &original(),
            Duration::from_millis(150)
        )
        .is_err()
    );
}
#[test]
fn caller_refusal_replay_rejects_uplift_extra_fields_or_changed_source_without_changing_legacy() {
    let text =
        learning_context_delivery_refusal_feedback(RAW, &original(), Duration::from_millis(150))
            .expect("refusal");
    let value: Value = serde_json::from_str(&text).expect("projection");
    for (key, replacement) in [
        ("available", json!(true)),
        ("caller_observed_roundtrip_nanos", json!(1)),
        ("prepared_sources_usable", json!(true)),
        ("extra", json!(false)),
        ("original_wire_sha256", json!("0".repeat(64))),
    ] {
        let mut bad = value.clone();
        bad[key] = replacement;
        assert!(recorded(RAW, &original(), &bad.to_string()).is_err());
    }
    let legacy = crate::learning_context_tool_feedback(RAW, &original())
        .expect("legacy exact full projection");
    assert_eq!(
        recorded(RAW, &original(), &legacy).expect("legacy path"),
        None
    );
}
