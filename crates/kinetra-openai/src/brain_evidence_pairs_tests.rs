//! Original r59 evidence frontier: exact old inputs and bounded lossless new views.
use super::*;
pub(super) fn actual() -> (BrainConversation, serde_json::Value) {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_evidence_pairs_actual_capacity.json"))
            .expect("original r59");
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(90),
    )
    .expect("conversation");
    assert!(c.rules.history == window::HistoryMode::LearningSearchOutcome);
    for row in f["turns"].as_array().expect("turns") {
        let r: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        c.offered = AllowedTools::new(
            &r.tools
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
        c.rules.history = window::HistoryMode::LearningSearchBalance;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("old40")).expect("JSON"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningEvidencePairs;
        let new = c.normalized_request().expect("new41");
        crate::brain::input_budget::request_record(&new).expect("same8000 guard");
        let response: ModelResponse =
            serde_json::from_value(row["response"].clone()).expect("response");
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
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("feedback");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, raw, false).expect("feedback"),
        );
    }
    c.offered = AllowedTools::new(&[
        ToolKind::SubmitDanceCandidate,
        ToolKind::ReadEvidence,
        ToolKind::CancelTask,
    ])
    .expect("candidate offer");
    (c, f)
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_evidence_pairs_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"))
}
#[test]
fn original_seventeen_inputs_and_refused_frontier_restore_exactly_with_unchanged_allowances() {
    let (mut c, f) = actual();
    c.rules.history = window::HistoryMode::LearningSearchBalance;
    let old = c.normalized_request().expect("old construction");
    assert_eq!(serde_json::to_value(&old).expect("JSON"), f["frontier"]);
    assert!(crate::brain::input_budget::request_record(&old).is_err());
    c.rules.history = window::HistoryMode::LearningEvidencePairs;
    let new = c.normalized_request().expect("new construction");
    let budget = crate::brain::input_budget::request_record(&new).expect("unchanged8000 guard");
    window::verify(&root(&f), &new, &c.messages).expect("cold rederivation");
    assert_eq!(new.tools, old.tools);
    assert_eq!(
        window::evidence_pairs_restore(&new.messages).expect("restore")[..new.messages.len() - 1],
        old.messages[..old.messages.len() - 1]
    );
    let parse_offer = |r: &ModelRequest| {
        let [ContentPart::Text { text }] = r.messages.last().expect("offer").content.as_slice()
        else {
            panic!("text")
        };
        serde_json::from_str::<serde_json::Value>(text).expect("offer JSON")
    };
    assert_eq!(
        parse_offer(&old)["native_reference_read_arguments"]["reads"][0]["arguments"]["offset"],
        0
    );
    assert_eq!(
        parse_offer(&new)["native_reference_read_arguments"]["reads"][0]["arguments"]["offset"],
        512
    );
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_EVIDENCE_PAIRS_EVIDENCE") {
        std::fs::write(path,serde_json::to_vec_pretty(&json!({"original_inputs_exact":17,"old_frontier":f["frontier_sha256"],"new_input_budget":budget,"roundtrip_historical_messages_exact":true,"new_current_request":new,"original_next_read_offset":0,"corrected_next_read_offset":512,"provider_calls":0,"reservations":0,"execution":false})).expect("JSON")).expect("evidence");
    }
}
#[test]
fn changed_pair_table_prefix_and_rehashed_model_view_do_not_substitute_original_evidence() {
    let (c, f) = actual();
    let new = c.normalized_request().expect("new");
    let [ContentPart::Text { text }] = new.messages[2].content.as_slice() else {
        panic!("frame")
    };
    let data: serde_json::Value = serde_json::from_str(text).expect("frame");
    assert!(
        data["field_pairs"]["pairs"]
            .as_array()
            .expect("pairs")
            .len()
            <= 64
    );
    for mutate in 0..7 {
        let mut changed = new.clone();
        let mut value = data.clone();
        match mutate {
            0 => value["field_pairs"]["pairs"][0][1] = json!("forged"),
            1 => value["field_pairs"]["original_frame_sha256"] = json!("0".repeat(64)),
            2 => value["entries"][0]["$p"] = json!([999]),
            3 => value["field_pairs"]["pairs"] = json!(vec![json!(["x", false]); 65]),
            4 => value["field_pairs"]["format"] = json!("forged"),
            5 => {
                fn change(v: &mut serde_json::Value) -> bool {
                    if let Some(o) = v.as_object_mut() {
                        if o.contains_key("$literal_json_prefix") {
                            o.insert("$literal_json_prefix".into(), json!(4097));
                            return true;
                        }
                        for x in o.values_mut() {
                            if change(x) {
                                return true;
                            }
                        }
                    } else if let Some(a) = v.as_array_mut() {
                        for x in a {
                            if change(x) {
                                return true;
                            }
                        }
                    }
                    false
                }
                assert!(change(&mut value));
            }
            _ => value["entries"][0]["$p"] = json!([0, 0]),
        }
        changed.messages[2].content = vec![ContentPart::text(value.to_string())];
        assert!(window::evidence_pairs_restore(&changed.messages).is_err());
        let digest = kinetra_protocol::learning_content_digest(
            &serde_json::to_string(&changed.messages).expect("JSON"),
        );
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("metadata")["projected_messages_sha256"] = json!(digest);
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
    }
    let mut c = c;
    let [ContentPart::ToolResult(result)] = c
        .messages
        .last_mut()
        .expect("latest evidence")
        .content
        .as_mut_slice()
    else {
        panic!("result")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut forged: serde_json::Value = serde_json::from_str(text).expect("evidence JSON");
    forged["worker_reply"]["evidence"]["content_utf8"] = json!("changed original evidence bytes");
    *text = forged.to_string();
    assert!(c.normalized_request().is_err());
}
