//! Original real-provider review frontier, literal restoration and exact evidence selectors.
use super::*;
fn frontier() -> (BrainConversation, serde_json::Value) {
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "learning_evidence_frontier_actual_failure.json"
    ))
    .expect("original r52");
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(60),
    )
    .expect("pure view");
    c.rules.history = window::HistoryMode::LearningStrictTools;
    for row in f["turns"].as_array().expect("turns") {
        let r: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let kinds = r
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("kind")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&kinds).expect("offer");
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original request")).expect("value"),
            row["request"]["request"]
        );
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
            .expect("native proposal");
        let raw = row["tool-result"]["original_result"]
            .as_str()
            .expect("feedback");
        let result: serde_json::Value = serde_json::from_str(raw).expect("result");
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(
                &call.id,
                &call.name,
                raw,
                result["proposal_rejected"] == true,
            )
            .expect("feedback"),
        );
    }
    c.offered = AllowedTools::new(&[
        ToolKind::SubmitDanceCandidate,
        ToolKind::ReadEvidence,
        ToolKind::CancelTask,
    ])
    .expect("real Candidate offer");
    (c, f)
}
#[test]
fn original_review_and_post_review_context_reconstruct_and_candidate_offer_has_exact_native_read() {
    let (c, f) = frontier();
    let request = c
        .normalized_request()
        .expect("Candidate frontier is representable");
    window::verify(&root(&f), &request, &c.messages).expect("source-linked request");
    let budget =
        crate::brain::input_budget::request_record(&request).expect("unchanged input limit");
    assert_eq!(budget["estimated_input_tokens"], 7237);
    let [ContentPart::Text { text }] = request.messages.last().expect("offer").content.as_slice()
    else {
        panic!("text")
    };
    let offer: serde_json::Value = serde_json::from_str(text).expect("offer");
    assert_eq!(
        offer["offered_tools"],
        json!(["submit_dance_candidate", "read_evidence", "cancel_task"])
    );
    let reads = offer["native_reference_read_arguments"]["reads"]
        .as_array()
        .expect("native reads");
    assert_eq!(reads.len(), 1);
    assert!(
        c.parse_offered(
            "read_evidence",
            &reads[0]["arguments"].to_string(),
            "native-source-read"
        )
        .is_ok()
    );
    let decoded = window::literal_source_expanded_messages(&request.messages)
        .expect("original shared-frame representation");
    assert_eq!(request.messages.len(), decoded.len() + 1);
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_EVIDENCE_FRONTIER_EVIDENCE") {
        std::fs::write(path,json!({"original_inputs_exact":16,"new_candidate_request":request,"input_budget":budget,"native_reads":reads,"provider_calls":0,"reservations":0,"old_task_resumed":false,"execution":false}).to_string()).expect("evidence");
    }
}
#[test]
fn frontier_source_and_native_selector_tampering_cannot_be_resealed() {
    let (c, f) = frontier();
    let request = c.normalized_request().expect("Candidate request");
    for kind in [0, 1] {
        let mut changed = request.clone();
        if kind == 0 {
            let [ContentPart::Text { text }] = changed.messages[3].content.as_mut_slice() else {
                panic!("source")
            };
            text.push('x');
            assert!(window::literal_source_expanded_messages(&changed.messages).is_err());
        } else {
            let message = changed.messages.last_mut().expect("offer");
            let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
                panic!("offer")
            };
            let mut offer: serde_json::Value = serde_json::from_str(text).expect("offer");
            offer["native_reference_read_arguments"]["reads"][0]["arguments"]["source_index"] =
                json!(15);
            *text = offer.to_string();
        }
        let offer_digest = kinetra_protocol::learning_content_digest(
            &serde_json::to_string(changed.messages.last().expect("offer")).expect("message"),
        );
        changed
            .metadata
            .get_mut("kinetra_state_window")
            .expect("manifest")["current_request_offer"]["offer_message_sha256"] =
            json!(offer_digest);
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
    }
}
