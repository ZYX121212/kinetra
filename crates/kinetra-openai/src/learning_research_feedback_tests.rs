use super::*;
fn fixture() -> (
    DanceTaskDeclaration,
    ResearchDocument,
    LearningResearchRead,
    String,
) {
    let original =
        crate::learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
            .expect("original");
    let text = "Controlled movement discussion 中文, untrusted data.\n".repeat(120);
    let digest = kinetra_protocol::learning_content_digest(&text);
    let identity = json!({"version":1,"query":"movement topic","source_url":"https://api.github.com/repos/owner/source/readme","fetched_at_unix_millis":42,"document_bytes":text.len(),"content_sha256":digest});
    let handle = kinetra_protocol::learning_content_digest(&identity.to_string());
    let mut metadata = identity;
    metadata["handle"] = json!(handle);
    metadata["retention"] = json!("Complete");
    metadata["evidence"] = json!("HistoricalUntrustedText");
    metadata["task_binding"] = json!("CallerMustBind");
    metadata["execution_authority"] = json!("None");
    let document = ResearchDocument::restore_complete(&metadata.to_string(), text.into_bytes())
        .expect("complete");
    let selection =
        LearningResearchRead::new(&handle, 1, 0, &"2".repeat(64), 0, 512).expect("request");
    let task = original.identity();
    let at = task.declared_at().as_nanos();
    let cause = task.session().as_u128() + 2;
    let raw=json!({"research_read_profile":"learning-research-query-reservation-v1","selection":selection,
        "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),"principal_id":format!("{:032x}",task.principal().as_u128()),"clock_id":format!("{:032x}",task.declared_at().domain().id().get()),"clock_kind":"simulation","cause":format!("{cause:032x}"),"query_ordinal":2,"requested_at_nanos":at,"deadline_nanos":at+100_000_000,
        "status":{"phase":"Reference","candidate_revision":0,"candidates":0,"continuation_blocked_by":null,"model_calls":2,"motions":0,"queries":2,"simulation_time_nanos":at,"task_completed":false,"trials":0},
        "reserved":"research_document_query","historical_only":true,"document_read":false,"execution_authority":false,"source_authenticated":false,"reference_activated":false,"observation_refreshed":false}).to_string();
    (original, document, selection, raw)
}
#[test]
fn exact_historical_document_window_keeps_original_identity_charge_and_untrusted_text() {
    let (original, document, selection, raw) = fixture();
    let text = learning_research_document_feedback(
        &raw,
        &original,
        &selection,
        &document,
        Duration::from_millis(1),
    )
    .expect("slice");
    let v: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(v["original_reservation_utf8"], raw);
    assert_eq!(v["query_ordinal"], 2);
    assert_eq!(v["slice"]["offset"], 0);
    assert_eq!(v["slice"]["next_offset"], 512);
    assert_eq!(v["slice"]["reaches_end"], false);
    for flag in [
        "reference_activated",
        "semantic_relevance_verified",
        "execution_authority",
        "observation_refreshed",
        "source_authenticated",
        "model_delivery_verified",
    ] {
        assert_eq!(v[flag], false);
    }
    assert_eq!(v["document_metadata"]["fetched_at_unix_millis"], 42);
    let slice = document
        .read_slice(document.metadata().handle(), 0, 512)
        .expect("original bytes");
    assert_eq!(v["slice"]["content_utf8"], slice.content_utf8());
}
#[test]
fn foreign_or_tampered_reservations_never_create_usable_source_bytes() {
    let (original, document, selection, raw) = fixture();
    let v: Value = serde_json::from_str(&raw).expect("wire");
    for (key, value) in [
        ("task_id", json!("0".repeat(32))),
        ("principal_id", json!("4".repeat(32))),
        ("query_ordinal", json!(0)),
        ("cause", json!("1".repeat(32))),
        ("reference_activated", json!(true)),
        ("permit", json!(true)),
        ("deadline_nanos", json!(200_000_000)),
    ] {
        let mut changed = v.clone();
        changed[key] = value;
        assert!(
            learning_research_document_feedback(
                &changed.to_string(),
                &original,
                &selection,
                &document,
                Duration::ZERO
            )
            .is_err()
        );
    }
    let different = LearningResearchRead::new(&"3".repeat(64), 1, 0, &"2".repeat(64), 0, 512)
        .expect("different");
    assert!(
        learning_research_document_feedback(&raw, &original, &different, &document, Duration::ZERO)
            .is_err()
    );
    assert!(
        learning_research_document_feedback(
            &raw,
            &original,
            &selection,
            &document,
            Duration::from_millis(100)
        )
        .is_err()
    );
}
#[test]
fn charged_refusal_retains_original_selection_without_source_or_new_allowance() {
    let (original, _, selection, raw) = fixture();
    for reason in [
        LearningResearchReadRefusal::SourceUnavailable,
        LearningResearchReadRefusal::SourceChanged,
        LearningResearchReadRefusal::OriginalRoundtripExpired,
    ] {
        let text = learning_research_document_refusal(
            &raw,
            &original,
            &selection,
            reason,
            Duration::from_millis(100),
        )
        .expect("refusal");
        let v: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(v["available"], false);
        assert!(v["slice"].is_null());
        assert!(v["document_metadata"].is_null());
        assert_eq!(v["query_ordinal"], 2);
        assert_eq!(v["original_reservation_utf8"], raw);
    }
    assert!(
        learning_research_document_refusal(
            &raw,
            &original,
            &selection,
            LearningResearchReadRefusal::OriginalRoundtripExpired,
            Duration::from_millis(99)
        )
        .is_err()
    );
}
