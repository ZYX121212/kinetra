//! Actual r60 cancellation: preserve old inputs and retain explicit candidate identity.
use super::*;
fn offer(r: &ModelRequest) -> serde_json::Value {
    let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice() else {
        panic!("text")
    };
    serde_json::from_str(text).expect("offer JSON")
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut p: serde_json::Value =
        serde_json::from_str(f["model_files"]["root.json"].as_str().expect("root"))
            .expect("root JSON");
    p["payload"]["message_window_profile"] = window::learning_candidate_reference_profile();
    crate::BrainRecord(serde_json::from_value(p).expect("root"))
}
fn assert_candidate_offer(new: &ModelRequest, i: usize) {
    if i < 10 {
        return;
    }

    let v = offer(new);
    assert_eq!(
        v["candidate_schema_guidance"]["reference_id"],
        "ce05b5c764fbc44f32d21b2a80c9ab18dbe912e92c7dfea6d5f3e5294a4ffde2"
    );
    assert_eq!(
        v["source_stage"]["reference_record_sha256"],
        "153c490b353a2dcfdfd44c9918f4430060b9911fe7b616d3b5a23ed0b03d2639"
    );
    assert_eq!(v["source_stage"]["reference_source_indexes"], json!([2]));
    assert_eq!(v["source_stage"]["reference_in_recorded_context"], true);
    assert_eq!(v["source_stage"]["source_documents_consumed"], false);
    assert_eq!(v["source_stage"]["execution_authority"], false);
    assert_eq!(
        v["source_stage"]["complete_external_document_selected"],
        false
    );
    if i >= 18 {
        assert_eq!(v["source_stage"]["record_ranges_complete"], true);
        assert_eq!(v["source_stage"]["returned_record_bytes"], 3964);
    }
}
fn conversation(f: &serde_json::Value) -> BrainConversation {
    let raw = |name: &str| {
        f["model_files"][name]
            .as_str()
            .expect("original UTF8")
            .to_owned()
    };
    let header: serde_json::Value = serde_json::from_str(&raw("root.json")).expect("root");
    let task = crate::learning_context_declaration(&raw("learning-wires/bootstrap-00.wire.json"))
        .expect("task");
    let c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        header["payload"]["original_context"]
            .as_str()
            .expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(90),
    )
    .expect("conversation");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    c
}
fn replay() -> (BrainConversation, serde_json::Value, ModelRequest) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_complete_delivery_actual_cancel.json"
    ))
    .expect("r60");
    let raw = |name: &str| {
        f["model_files"][name]
            .as_str()
            .expect("original UTF8")
            .to_owned()
    };
    let mut c = conversation(&f);
    let mut estimates = Vec::new();
    let mut views = Vec::new();
    for i in 0..20 {
        let record: serde_json::Value =
            serde_json::from_str(&raw(&format!("attempt-{i:02}-request.json"))).expect("request");
        let old: ModelRequest =
            serde_json::from_value(record["payload"]["request"].clone()).expect("model request");
        c.offered = AllowedTools::new(
            &old.tools
                .iter()
                .map(|t| {
                    *original_tools()
                        .iter()
                        .find(|k| k.name() == t.name)
                        .expect("kind")
                })
                .collect::<Vec<_>>(),
        )
        .expect("offer");
        c.rules.history = window::HistoryMode::LearningEvidencePairs;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("old41")).expect("JSON"),
            record["payload"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningCandidateReference;
        let new = c.normalized_request().expect("new42");
        let budget = crate::brain::input_budget::request_record(&new);
        if budget.is_err()
            && let Some(path) = std::env::var_os("KINETRA_CANDIDATE_REFERENCE_EVIDENCE")
        {
            std::fs::write(
                path,
                json!({"failed_attempt":i,"unadmitted_request":new}).to_string(),
            )
            .expect("capacity diagnostic");
        }
        let budget = budget.expect("unchanged8000 input guard");
        estimates.push(budget["estimated_input_tokens"].clone());
        assert_eq!(new.tools, old.tools);
        window::verify(&root(&f), &new, &c.messages).expect("independent view reconstruction");
        assert_candidate_offer(&new, i);
        views.push(new.clone());
        if i == 19 {
            assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
            if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_REFERENCE_EVIDENCE") {
                std::fs::write(path,json!({"verified":true,"original_inputs_exact":20,"current_views":views,"estimated_input_tokens":estimates,"original_input_limit":8000,"source_record_sha256":"153c490b353a2dcfdfd44c9918f4430060b9911fe7b616d3b5a23ed0b03d2639","candidate_reference_id":"ce05b5c764fbc44f32d21b2a80c9ab18dbe912e92c7dfea6d5f3e5294a4ffde2","returned_record_bytes":3964,"provider_calls":0,"new_reservations":0,"cancelled_task_resumed":false,"candidate_cues_supplied":false}).to_string()).expect("evidence");
            }
            return (c, f, new);
        }
        let response: serde_json::Value =
            serde_json::from_str(&raw(&format!("attempt-{i:02}-response.json"))).expect("response");
        let response: ModelResponse =
            serde_json::from_value(response["payload"].clone()).expect("model response");
        let call = response
            .content
            .iter()
            .find_map(|p| {
                if let ContentPart::ToolCall(c) = p {
                    Some(c.clone())
                } else {
                    None
                }
            })
            .expect("call");
        let feedback: serde_json::Value =
            serde_json::from_str(&raw(&format!("attempt-{i:02}-tool-result.json")))
                .expect("feedback");
        let text = feedback["payload"]["original_result"]
            .as_str()
            .expect("original");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, text, false).expect("feedback"),
        );
    }
    panic!("all20 inputs")
}
#[test]
fn candidate_identity_and_returned_ranges_survive_the_twenty_original_cancelled_inputs() {
    let _ = replay();
}
#[test]
fn resealed_candidate_identity_and_artifact_digest_cannot_replace_original_source() {
    let (mut c, f, new) = replay();
    for key in ["reference_id", "reference_record_sha256"] {
        let mut changed = new.clone();
        let mut v = offer(&changed);
        if key == "reference_id" {
            v["candidate_schema_guidance"][key] = json!("0".repeat(64));
        } else {
            v["source_stage"][key] = json!("0".repeat(64));
        }
        changed.messages.last_mut().expect("offer").content =
            vec![ContentPart::text(v.to_string())];
        let digest = kinetra_protocol::learning_content_digest(
            &serde_json::to_string(changed.messages.last().expect("offer")).expect("JSON"),
        );
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("metadata")["current_request_offer"]["offer_message_sha256"] = json!(digest);
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
    }
    let [ContentPart::ToolResult(result)] = c
        .messages
        .get_mut(21)
        .expect("newest Context")
        .content
        .as_mut_slice()
    else {
        panic!("context result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut v: serde_json::Value = serde_json::from_str(text).expect("full context");
    v["source_materials"][2]["document_json"] = json!("changed source");
    *text = v.to_string();
    if let Ok(r) = c.normalized_request() {
        let v = offer(&r);
        assert!(v["candidate_schema_guidance"].get("reference_id").is_none());
        assert!(v["source_stage"]["reference_in_recorded_context"].is_null());
    }
    let context_feedback: serde_json::Value = serde_json::from_str(
        f["model_files"]["attempt-09-tool-result.json"]
            .as_str()
            .expect("original Context feedback"),
    )
    .expect("feedback");
    let [ContentPart::ToolResult(result)] = c
        .messages
        .get_mut(21)
        .expect("Context")
        .content
        .as_mut_slice()
    else {
        panic!("result")
    };
    result.content = vec![ContentPart::text(
        context_feedback["payload"]["original_result"]
            .as_str()
            .expect("original Context"),
    )];
    let r: serde_json::Value = serde_json::from_str(
        f["model_files"]["attempt-09-response.json"]
            .as_str()
            .expect("Context call"),
    )
    .expect("JSON");
    let response: ModelResponse = serde_json::from_value(r["payload"].clone()).expect("response");
    let mut call = response
        .content
        .iter()
        .find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c.clone())
            } else {
                None
            }
        })
        .expect("call");
    call.id = "newest-refused-context".into();
    c.messages.push(
        Message::new(Role::Assistant, vec![ContentPart::ToolCall(call.clone())])
            .expect("assistant"),
    );
    c.messages.push(crate::brain::feedback_message(&call.id,&call.name,&json!({"available":false,"caller_refusal":"OriginalRoundtripExpired","execution_authority":false}).to_string(),false).expect("refused Context"));
    if let Ok(r) = c.normalized_request() {
        let v = offer(&r);
        assert!(v["candidate_schema_guidance"].get("reference_id").is_none());
        assert!(v["source_stage"]["reference_in_recorded_context"].is_null());
    }
}

#[test]
fn original_r59_first_evidence_frontier_stays_bounded_with_the_new_candidate_identity() {
    let (mut c, _) = super::evidence_pairs::actual();
    c.rules.history = window::HistoryMode::LearningCandidateReference;
    let new = c.normalized_request().expect("new candidate view");
    let budget = crate::brain::input_budget::request_record(&new).expect("original8000 bound");
    assert_eq!(
        offer(&new)["candidate_schema_guidance"]["reference_id"],
        "de996c6d437cab7ff55d7a9dc8a4d4703a1f5e07066202d94045df96f7f67ed2"
    );
    assert_eq!(offer(&new)["source_stage"]["returned_record_bytes"], 512);
    if let Some(path) = std::env::var_os("KINETRA_CANDIDATE_REFERENCE_R59_EVIDENCE") {
        std::fs::write(path,json!({"new_current_request":new,"input_budget":budget,"provider_calls":0,"old_task_resumed":false}).to_string()).expect("evidence");
    }
}
