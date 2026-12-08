use super::*;
fn fixture() -> (Vec<Message>, ModelRequest) {
    let f: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window21_messages.json"
    ))
    .expect("actual source");
    (
        serde_json::from_value(f["original_messages"].clone()).expect("messages"),
        serde_json::from_value(f["recorded_v21_request"].clone()).expect("request"),
    )
}
fn frame(messages: &[Message]) -> Value {
    let [ContentPart::Text { text }] = messages[2].content.as_slice() else {
        panic!("frame")
    };
    super::super::exact_evidence_value(text).expect("data")
}
#[test]
fn compact_entries_preserve_exact_text_and_error_state_and_fallback_metadata() {
    for text in [
        "{\"x\":1}",
        "{ \"x\": 1 }",
        "1.234567890123456789",
        "unknown\n原文",
    ] {
        for error in [false, true] {
            let message =
                crate::brain::feedback_message("id", "read_memory", text, error).expect("message");
            let mut value = decision_state::entry::pack(&message).expect("pack");
            value["turn"] = json!(0);
            value["call_id"] = json!("id");
            value["proposed_function"] = json!("read_memory");
            value["proposed_arguments"] = json!({});
            let proof = compact(&mut value).expect("compact");
            assert_eq!(
                value["encoding"],
                "tool-result-v1",
                "value={value} header={}",
                header(&value)
            );
            assert!(value.get("message").is_none());
            assert_eq!(restore(&value).expect("restore"), message);
            assert_eq!(
                proof["projected_message_sha256"],
                json!(super::super::learning_window::digest(&message).expect("digest"))
            );
            for field in ["message", "projected_message_sha256"] {
                let mut hybrid = value.clone();
                hybrid[field] = json!({});
                assert!(restore(&hybrid).is_err());
            }
            let mut nondefault = message.clone();
            nondefault
                .metadata
                .insert("future".into(), json!({"unknown":null}));
            let mut fallback = decision_state::entry::pack(&nondefault).expect("opaque");
            fallback["call_id"] = json!("id");
            fallback["proposed_function"] = json!("read_memory");
            let original = fallback.clone();
            compact(&mut fallback).expect("fallback");
            assert_eq!(fallback, original);
            assert_eq!(restore(&fallback).expect("opaque restore"), nondefault);
        }
    }
}
#[test]
fn compact_projection_rederives_manifest_and_preserves_old_window22() {
    let (messages, mut request) = fixture();
    let (old, old_proof) = decision_state::history(&messages).expect("v22");
    let old_data = frame(&old);
    let (new, proof) = history(&messages).expect("v23");
    assert_eq!(old_proof["profile"]["version"], 22);
    assert_eq!(proof["profile"]["version"], 23);
    let new_data = frame(&new);
    assert_eq!(new_data["slots"], old_data["slots"]);
    assert_eq!(new_data["read_coverage"], old_data["read_coverage"]);
    for (a, b) in new_data["entries"]
        .as_array()
        .expect("new")
        .iter()
        .zip(old_data["entries"].as_array().expect("old"))
    {
        assert_eq!(
            restore(a).expect("new"),
            decision_state::entry::unpack(b).expect("old")
        );
        for key in ["turn", "call_id", "proposed_function", "proposed_arguments"] {
            assert_eq!(a[key], b[key]);
        }
    }
    assert!(
        serde_json::to_vec(&new).expect("new").len() < serde_json::to_vec(&old).expect("old").len()
    );
    assert!(contains(&new, messages.last().expect("last")));
    request.messages = new;
    request.metadata.insert(super::super::KEY.into(), proof);
    decision_state::attach(&mut request, &messages).expect("attach");
    let (expected, manifest) = view(&request, &messages).expect("rederived");
    assert_eq!(expected, request.messages);
    assert_eq!(manifest, request.metadata[super::super::KEY]);
    let mut tamper = manifest.clone();
    tamper["decision_entry_integrity"][0]["projected_message_sha256"] = json!("forged");
    assert_ne!(tamper, manifest);
    assert_eq!(
        decision_state::history(&messages).expect("old unchanged"),
        (old, old_proof)
    );
    crate::brain::input_budget::request_record(&request).expect("original budget");
}
#[test]
fn actual_window22_capacity_rejection_replays_and_compacts_without_reclassifying_candidate() {
    let source: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window22_messages.json"
    ))
    .expect("immutable r19 source");
    let messages: Vec<Message> =
        serde_json::from_value(source["original_messages"].clone()).expect("messages");
    let request: ModelRequest =
        serde_json::from_value(source["recorded_v22_request"].clone()).expect("request");
    let (old, proof) = decision_state::view(&request, &messages).expect("v22 replay");
    assert_eq!(old, request.messages);
    assert_eq!(proof, request.metadata[super::super::KEY]);
    let (output, manifest) = view(&request, &messages).expect("v23");
    let mut new = request.clone();
    new.messages = output;
    new.metadata.insert(super::super::KEY.into(), manifest);
    let old_bytes = serde_json::to_vec(&request.messages).expect("old").len();
    let new_bytes = serde_json::to_vec(&new.messages).expect("new").len();
    assert!(
        new_bytes + 1000 < old_bytes,
        "old={old_bytes} new={new_bytes}"
    );
    let old_frame = frame(&request.messages);
    let last = old_frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["call_id"] == old_frame["slots"]["last"])
        .expect("last projected reply");
    let projected = decision_state::entry::unpack(last).expect("reviewed original read view");
    assert!(contains(&new.messages, &projected));
    assert_eq!(
        frame(&new.messages)["read_coverage"],
        frame(&request.messages)["read_coverage"]
    );
    assert_eq!(source["reported_input_tokens"], 8048);
    assert_eq!(source["original_candidate_accepted"], false);
    let budget = crate::brain::input_budget::request_record(&new).expect("unchanged budget");
    println!(
        "window23 actual_r19 original_candidate_capacity_rejected=true original_reported_input=8048 old_message_bytes={old_bytes} new_message_bytes={new_bytes} budget={budget}"
    );
}
#[test]
fn rederived_original_request_refuses_resealed_frame_proof_and_hybrid_entry() {
    let (messages, mut request) = fixture();
    let (output, manifest) = history(&messages).expect("history");
    request.messages = output;
    request.metadata.insert(super::super::KEY.into(), manifest);
    decision_state::attach(&mut request, &messages).expect("offer");
    for variant in 0..4 {
        let mut changed = request.clone();
        if variant == 0 {
            changed.metadata.get_mut(super::super::KEY).expect("proof")["decision_entry_integrity"]
                [0]["projected_message_sha256"] = json!("forged");
        } else {
            let mut data = frame(&changed.messages);
            match variant {
                1 => data["entries"][0]["is_error"] = json!(true),
                2 => data["entries"][0]["message"] = json!({"role":"tool"}),
                _ => data["decision_state"] = json!("bounded-exact-learning-state-v1"),
            }
            changed.messages[2] = Message::user(serde_json::to_string(&data).expect("reseal data"));
            changed.metadata.get_mut(super::super::KEY).expect("proof")["projected_messages_sha256"] = json!(
                super::super::learning_window::digest(&&changed.messages[..3])
                    .expect("reseal digest")
            );
        }
        let (expected, proof) = view(&changed, &messages).expect("derive from original journal");
        assert!(super::super::compare_request(&changed, &expected, Some(&proof)).is_err());
    }
}
