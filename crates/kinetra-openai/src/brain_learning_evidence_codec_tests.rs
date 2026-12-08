//! Canonical reversible metadata; actual old provider input is preserved as historical data.
use super::*;
#[test]
fn metadata_dictionaries_preserve_original_float_text_and_every_array_byte() {
    let ids = vec![vec![17u8; 16]; 20];
    let raw = json!({"float":0.0,"ids":ids,"quoted":"212.60291625469299 and escaped \\\" tokens"})
        .to_string()
        .replace("\"float\":0.0", "\"float\":212.60291625469299");
    assert_ne!(
        serde_json::to_string(&crate::json::decode(raw.as_bytes()).expect("legacy parse"))
            .expect("legacy text"),
        raw,
        "controlled legacy rounding counterexample"
    );
    let packed = evidence_codec::compact(&raw)
        .expect("bounded dictionary")
        .expect("smaller");
    assert!(packed.len() < raw.len());
    let value = evidence_codec::exact(&packed).expect("exact packed parser");
    let restored = evidence_codec::expand(&value).expect("canonical expansion");
    assert_eq!(
        serde_json::to_string(&restored).expect("original text"),
        raw
    );
    assert!(packed.contains("212.60291625469299"));
    let mut tampered = value;
    tampered["byte_arrays"][0] = json!("00".repeat(16));
    assert!(evidence_codec::expand(&tampered).is_err());
}
#[test]
fn noncanonical_unknown_or_reserved_metadata_is_never_rewritten() {
    for raw in [
        "{\"z\":1,\"a\":2}",
        "{\"float\":1.00}",
        "{\"float\":1e+05}",
        "{\"a\":1,\"a\":2}",
    ] {
        assert!(
            evidence_codec::compact(raw)
                .expect("no unsafe rewrite")
                .is_none()
        );
    }
    assert!(
        evidence_codec::compact(&json!({"$b":0,"ids":vec![vec![1u8;16];20]}).to_string())
            .expect("reserved tag refusal")
            .is_none()
    );
}
#[test]
fn actual_failed_window9_model_messages_shrink_without_changing_original_metadata() {
    let messages: Vec<Message> = serde_json::from_str(include_str!(
        "learning_evidence_actual_window9_messages.json"
    ))
    .expect("original actual failed input");
    let before = serde_json::to_vec(&messages).expect("original messages");
    let (packed, manifest) =
        evidence_dictionary_project(&messages).expect("explicit new projection only");
    let after = serde_json::to_vec(&packed).expect("dictionary messages");
    assert_eq!(manifest["profile"]["version"], 10);
    assert!(after.len() + 1000 < before.len());
    let mut checked_readable = false;
    for part in packed.iter().flat_map(|m| &m.content) {
        if let ContentPart::ToolResult(result) = part {
            for part in &result.content {
                if let ContentPart::Text { text } = part
                    && let Ok(mut value) = evidence_codec::exact(text)
                    && value.get("source_read_references").is_some()
                {
                    value["source_read_references"]["context_id"] = json!("foreign");
                    assert!(evidence_codec::expand(&value).is_err());
                    checked_readable = true;
                }
            }
        }
    }
    assert!(
        checked_readable,
        "keep source selections directly usable and integrity-bound"
    );
    let mut restored = packed;
    // Retired Memory needs its retained journal pair, not a synthesized source body.
    for (index, message) in restored.iter_mut().enumerate() {
        if let Some(ContentPart::ToolResult(result)) = message.content.first()
            && let Some(ContentPart::Text { text }) = result.content.first()
            && let Ok(value) = crate::json::decode(text.as_bytes())
            && value["projection_profile"] == "learning-memory-journal-reference-v1"
        {
            let turn = usize::try_from(value["original_turn"].as_u64().expect("turn"))
                .expect("bounded turn");
            assert_eq!(index, 3 + turn * 2);
            *message = messages[index].clone();
        }
    }
    for message in &mut restored {
        for part in &mut message.content {
            if let ContentPart::ToolResult(result) = part {
                for part in &mut result.content {
                    if let ContentPart::Text { text } = part
                        && let Ok(value) = evidence_codec::exact(text)
                        && value["tool_result_projection"]
                            == "learning-source-metadata-dictionary-v1"
                    {
                        *text = serde_json::to_string(
                            &evidence_codec::expand(&value).expect("original result"),
                        )
                        .expect("text");
                    }
                }
            }
        }
    }
    assert_eq!(
        serde_json::to_vec(&restored).expect("restored original input"),
        before
    );
    println!(
        "window10_actual_old_input original_bytes={} dictionary_bytes={} original_roundtrip_with_retained_journal=true real_provider_rerun=false original_8094_refusal_unchanged=true",
        before.len(),
        after.len()
    );
}

fn original_window10_messages() -> (Vec<Message>, runifold::model::ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window10_messages.json"
    ))
    .expect("original actual failed model input");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("original history"),
        serde_json::from_value(fixture["recorded_v10_request"].clone()).expect("original request"),
    )
}
#[test]
fn window11_preserves_original_failed_v10_projection_and_keeps_unconsumed_slice() {
    let (messages, actual) = original_window10_messages();
    let before = serde_json::to_vec(&messages).expect("source bytes");
    let (old, old_manifest) = evidence_dictionary_project(&messages).expect("old v10 algorithm");
    assert_eq!(old.len(), actual.messages.len());
    for (index, (a, b)) in old.iter().zip(&actual.messages).enumerate() {
        assert!(
            serde_json::to_value(a).expect("a") == serde_json::to_value(b).expect("b"),
            "original reconstruction mismatch at message {index}"
        );
    }
    assert_eq!(old_manifest, actual.metadata["kinetra_state_window"]);
    let (stream, manifest) = evidence_stream_project(&messages).expect("v11 view");
    assert_eq!(manifest["profile"]["version"], 11);
    assert_eq!(manifest["consumed_evidence_pairs"], json!([]));
    assert_eq!(
        manifest["evidence_linked_references"]
            .as_array()
            .expect("links")
            .len(),
        1
    );
    assert!(
        manifest["journal_assistant_text"]
            .as_array()
            .expect("text records")
            .len()
            >= 2
    );
    assert_eq!(
        stream.last().expect("latest pending slice"),
        old.last().expect("same v10 slice")
    );
    assert_eq!(
        serde_json::to_vec(&messages).expect("original retained"),
        before
    );
    let old_bytes = serde_json::to_vec(&old).expect("old bytes").len();
    let new_bytes = serde_json::to_vec(&stream).expect("new bytes").len();
    assert!(
        new_bytes + 1500 < old_bytes,
        "must reduce the actual over-budget input"
    );
    println!(
        "window11_original_v10_bytes={old_bytes} stream_bytes={new_bytes} original_v10_replay_exact=true latest_slice_retained=true actual_provider_tokens_not_measured=true"
    );
}
#[test]
fn window11_retires_only_followed_read_pairs_and_preserves_exact_read_ledger() {
    let (mut messages, _) = original_window10_messages();
    let original = messages.clone();
    // Controlled accepted callback continuation, not a continuation of the failed vendor task.
    messages.extend_from_slice(&original[4..6]);
    let (stream, manifest) = evidence_stream_project(&messages).expect("bounded ledger");
    let entries = manifest["consumed_evidence_pairs"]
        .as_array()
        .expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["original_turn"], 7);
    assert_eq!(entries[0]["consuming_response_turn"], 8);
    let [ContentPart::Text { text }] = stream[2].content.as_slice() else {
        panic!("ledger")
    };
    let ledger: Value = serde_json::from_str(text).expect("ledger");
    assert_eq!(
        ledger["reads"][0],
        json!([7, 0, 0, 512, 512, 6, "Prepared"])
    );
    assert_eq!(ledger["execution_authority"], false);
    assert_eq!(ledger["complete_source_consumption_verified"], false);
    assert_eq!(ledger["current_access_granted"], false);
    let source = &ledger["sources"][0];
    assert_eq!(source["source_index"], 2);
    assert!(
        source["source_sha256"]
            .as_array()
            .is_some_and(|v| v.len() == 32)
    );
    // Original exact source bytes remain in the original history, absent only from this new view.
    let old_id = match &original[16].content.last().expect("read call") {
        ContentPart::ToolCall(c) => &c.id,
        _ => panic!("call"),
    };
    assert!(
        !stream
            .iter()
            .flat_map(|m| &m.content)
            .any(|p| matches!(p,ContentPart::ToolCall(c) if &c.id==old_id))
    );
    let mut notes = original[16].clone();
    notes
        .content
        .retain(|p| matches!(p, ContentPart::Text { .. }));
    assert!(!notes.content.is_empty());
    assert!(
        stream.contains(&notes),
        "retain the model's evidence-reading notes exactly; do not discard learned context"
    );
    assert_eq!(messages[..original.len()], original);
}
#[test]
fn window11_does_not_retire_unmatched_or_unknown_reference_sources() {
    let (mut messages, _) = original_window10_messages();
    let [ContentPart::ToolResult(result)] = messages[13].content.as_mut_slice() else {
        panic!("search result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: Value = serde_json::from_str(text).expect("reference");
    value["reference"]["content"] = json!("changed independently of the retained Context source");
    *text = value.to_string();
    let (stream, manifest) = evidence_stream_project(&messages).expect("conservative projection");
    assert_eq!(manifest["evidence_linked_references"], json!([]));
    assert_eq!(
        stream[13], messages[13],
        "unmatched original result remains opaque"
    );
}
