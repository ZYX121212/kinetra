//! Actual Runifold wire encoding, fail-closed metadata and unchanged local bounds.
use super::*;
use crate::BrainClient;
fn current() -> (BrainConversation, serde_json::Value) {
    let (mut c, _, f) = prepared();
    c.rules = crate::brain_record::profile::Mode::LearningReferenceReview.rules();
    assert!(
        c.rules.history == window::HistoryMode::LearningSearchOutcome,
        "the production default must select strict tools"
    );
    c.rules.history = window::HistoryMode::LearningStrictTools;
    (c, f)
}
fn root(f: &serde_json::Value) -> crate::BrainRecord {
    let mut payload = f["root"].clone();
    payload["message_window_profile"] = window::learning_strict_tools_profile();
    crate::BrainRecord(serde_json::from_value(json!({"version":1,"task":"1","session":"2","clock":"3","at_nanos":0,"attempt":0,"kind":"Root","payload":payload})).expect("root"))
}
#[test]
fn native_wire_strict_is_explicit_and_original_local_constraints_still_reject() {
    let (c, f) = current();
    let r = c.normalized_request().expect("strict request");
    let wire = runifold_providers::openai::encode_chat_request(&r, "deepseek")
        .expect("actual Runifold wire codec");
    for t in wire["tools"].as_array().expect("wire tools") {
        assert_eq!(t["function"]["strict"], true);
        assert_eq!(t["function"]["parameters"]["additionalProperties"], false);
    }
    let tool = wire["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|t| t["function"]["name"] == "review_research_reference")
        .expect("review");
    assert!(
        tool["function"]["parameters"]["properties"]["quoted_text"]
            .get("maxLength")
            .is_none()
    );
    assert_eq!(
        tool["function"]["parameters"]["required"],
        json!([
            "body_adaptation",
            "movement_idea",
            "quoted_text",
            "selection"
        ])
    );
    assert_eq!(
        r.metadata["kinetra_state_window"]["provider_tool_encoding"]["endpoint"],
        window::DEEPSEEK_STRICT_ENDPOINT
    );
    let mut proposal = json!({"selection":native(&f),"quoted_text":"literal source","movement_idea":"pause","body_adaptation":"planar"});
    assert!(
        c.parse_offered(
            "review_research_reference",
            &proposal.to_string(),
            "typed-review"
        )
        .is_ok()
    );
    proposal["movement_idea"] = json!("a".repeat(4097));
    assert!(matches!(
        c.parse_offered(
            "review_research_reference",
            &proposal.to_string(),
            "local-bound"
        ),
        Err(OpenAiError::InvalidTool)
    ));
    proposal["movement_idea"] = json!("pause");
    proposal["offset"] = json!(0);
    assert!(
        c.parse_offered(
            "review_research_reference",
            &proposal.to_string(),
            "extra-field"
        )
        .is_err()
    );
    window::verify(&root(&f), &r, &c.messages).expect("strict surface derived from originals");
    for mode in [0, 1, 2] {
        let mut changed = r.clone();
        match mode {
            0 => changed.tools[0].metadata.clear(),
            1 => changed.tools[0].input_schema["properties"]["query"]["maxLength"] = json!(99999),
            _ => {
                changed
                    .metadata
                    .get_mut("kinetra_state_window")
                    .expect("metadata")["provider_tool_encoding"]["endpoint"] =
                    json!("https://api.deepseek.com/");
            }
        }
        assert!(window::verify(&root(&f), &changed, &c.messages).is_err());
    }
    if let Some(path) = std::env::var_os("KINETRA_STRICT_TOOLS_EVIDENCE") {
        std::fs::write(path,json!({"request":r,"encoded_wire":wire,"local_bounds_preserved":true,"raw_responses_repaired":false,"provider_called":false}).to_string()).expect("evidence");
    }
}
#[test]
fn legacy_endpoint_and_non_strict_encoding_are_preserved_and_missing_strict_client_fails_closed() {
    let (c, _) = current();
    let strict = c.normalized_request().expect("strict request");
    let client =
        BrainClient::new(c.config.clone(), "fixture-never-live").expect("pure client setup");
    assert!(std::ptr::eq(
        client.request_client(&strict).expect("strict client"),
        client.strict_client.as_ref().expect("beta")
    ));
    let mut legacy = c;
    legacy.rules.history = window::HistoryMode::LearningSourceHandles;
    let legacy = legacy.normalized_request().expect("original36 request");
    assert!(std::ptr::eq(
        client.request_client(&legacy).expect("standard"),
        std::ptr::from_ref(&client.client)
    ));
    let wire = runifold_providers::openai::encode_chat_request(&legacy, "deepseek")
        .expect("legacy encoding");
    assert!(
        wire["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .all(|t| t["function"]["strict"] == false)
    );
    let mut no_beta = client;
    no_beta.strict_client = None;
    assert!(no_beta.request_client(&strict).is_err());
}
#[test]
fn provider_subset_lowering_does_not_remove_domain_array_or_query_bounds() {
    let (mut c, _) = current();
    c.offered = AllowedTools::new(&[ToolKind::SearchReferences, ToolKind::SubmitDanceCandidate])
        .expect("tools");
    let r = c.normalized_request().expect("strict schema subset");
    let wire = runifold_providers::openai::encode_chat_request(&r, "deepseek").expect("wire");
    assert!(
        wire["tools"][1]["function"]["parameters"]["properties"]["cues"]
            .get("maxItems")
            .is_none()
    );
    assert!(
        c.parse_offered(
            "search_references",
            &json!({"query":"a".repeat(4097)}).to_string(),
            "long-query"
        )
        .is_err()
    );
    assert!(
        c.parse_offered(
            "submit_dance_candidate",
            &json!({"reference_id":"a".repeat(64),"cues":[]}).to_string(),
            "empty-cues"
        )
        .is_err()
    );
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
}

fn serve(status: u16) -> (String, std::thread::JoinHandle<serde_json::Value>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("local transport fixture");
    let endpoint = format!("http://{}/", listener.local_addr().expect("address"));
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("one request");
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("bounded wait");
        let mut bytes = Vec::new();
        let mut chunk = [0; 4096];
        let (path, body) = loop {
            let n = socket.read(&mut chunk).expect("request");
            assert!(n > 0);
            bytes.extend_from_slice(&chunk[..n]);
            assert!(bytes.len() < MAX_CONTEXT_BYTES * 2);
            if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&bytes[..end]);
                let size: usize = headers
                    .lines()
                    .find_map(|s| s.strip_prefix("content-length: "))
                    .expect("length")
                    .parse()
                    .expect("size");
                if bytes.len() >= end + 4 + size {
                    break (
                        headers.lines().next().expect("path").to_owned(),
                        serde_json::from_slice::<serde_json::Value>(
                            &bytes[end + 4..end + 4 + size],
                        )
                        .expect("wire JSON"),
                    );
                }
            }
        };
        assert_eq!(path, "POST /beta/chat/completions HTTP/1.1");
        assert!(
            body["tools"]
                .as_array()
                .expect("tools")
                .iter()
                .all(|t| t["function"]["strict"] == true)
        );
        let output=if status==200 {json!({"id":"strict-response","object":"chat.completion","model":"deepseek-v4-pro","choices":[{"index":0,"finish_reason":"tool_calls","message":{"role":"assistant","content":null,"tool_calls":[{"id":"strict-call","type":"function","function":{"name":"cancel_task","arguments":"{}"}}]}}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})}else{json!({"error":{"message":"controlled unsupported strict schema","type":"invalid_request_error"}})}.to_string();
        write!(socket,"HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{output}",output.len()).expect("response");
        body
    });
    (endpoint, server)
}
#[tokio::test]
async fn real_loopback_routes_beta_strict_calls_and_provider_rejection_has_no_lax_fallback() {
    for status in [200, 400] {
        let (endpoint, server) = serve(status);
        let (mut c, _) = current();
        let cfg = |path: &str| {
            runifold_providers::openai::OpenAiConfig::from_profile(
                runifold_providers::openai::OpenAiCompatibleProfile::DeepSeek,
                "fixture-never-live",
            )
            .and_then(|c| c.with_base_url(&format!("{endpoint}{path}/")))
            .expect("local test config")
        };
        let http = reqwest_native::Client::builder()
            .no_proxy()
            .retry(reqwest_native::retry::never())
            .timeout(Duration::from_secs(5))
            .build()
            .expect("local transport");
        let adapter = |path: &str| {
            OpenAiClient::new(cfg(path))
                .with_http_client(http.clone())
                .with_capability_catalog(catalog(&c.config))
        };
        let client = BrainClient {
            client: adapter("v1"),
            strict_client: Some(adapter("beta")),
            config: c.config.clone(),
        };
        let request = c.begin().expect("original bounded admission");
        let context = runifold::model::ModelCallContext::for_run(&c.run);
        let response = client
            .request_client(&request)
            .expect("strict route")
            .invoke(request, context)
            .await;
        let wire = server.join().expect("one native HTTP capture");
        if status == 200 {
            assert!(matches!(
                c.accept(response.expect("strict response"))
                    .expect("validated cancellation proposal")
                    .tool_call()
                    .expect("call")
                    .arguments(),
                crate::ToolArguments::Query(ToolKind::CancelTask)
            ));
        } else {
            assert!(response.is_err());
        }
        assert_eq!((c.usage().turns, c.usage().tokens), (1, 10000));
        if let Some(path) = std::env::var_os("KINETRA_STRICT_TRANSPORT_EVIDENCE") {
            std::fs::write(std::path::Path::new(&path).with_extension(format!("{status}.json")),json!({"status":status,"request_target":"/beta/chat/completions","wire":wire,"one_request":true,"lax_fallback":false,"real_provider":false}).to_string()).expect("capture");
        }
    }
}
#[test]
fn all_original_r50_requests_and_malformed_review_remain_original_without_repair() {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("learning_strict_actual_review_failure.json"))
            .expect("original r50");
    let task =
        crate::learning_context_declaration(f["bootstrap_utf8"].as_str().expect("bootstrap"))
            .expect("task");
    let mut c = BrainConversation::for_learning_reference_review_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &task,
        f["root"]["original_context"].as_str().expect("context"),
        AllowedTools::new(&original_tools()).expect("tools"),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("pure view");
    let mut last = None;
    for row in f["turns"].as_array().expect("turns") {
        let original: ModelRequest =
            serde_json::from_value(row["request"]["request"].clone()).expect("request");
        let kinds = original
            .tools
            .iter()
            .map(|t| {
                *original_tools()
                    .iter()
                    .find(|k| k.name() == t.name)
                    .expect("kind")
            })
            .collect::<Vec<_>>();
        c.offered = AllowedTools::new(&kinds).expect("tools");
        c.rules.history = window::HistoryMode::LearningSourceHandles;
        assert_eq!(
            serde_json::to_value(c.normalized_request().expect("original36")).expect("value"),
            row["request"]["request"]
        );
        c.rules.history = window::HistoryMode::LearningStrictTools;
        let current = c.normalized_request().expect("strict encoding view");
        crate::brain::input_budget::request_record(&current).expect("original8000 bound");
        let wire = runifold_providers::openai::encode_chat_request(&current, "deepseek")
            .expect("strict wire");
        assert!(
            wire["tools"]
                .as_array()
                .expect("tools")
                .iter()
                .all(|t| t["function"]["strict"] == true)
        );
        last = Some(current);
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
        let result: serde_json::Value = serde_json::from_str(raw).expect("result");
        if call.name == "review_research_reference" {
            assert!(
                c.parse_offered(&call.name, &call.arguments.to_string(), &call.id)
                    .is_err()
            );
            assert_eq!(result["executed"], false);
        }
        c.messages
            .push(Message::new(Role::Assistant, response.content).expect("assistant"));
        c.messages.push(
            crate::brain::feedback_message(
                &call.id,
                &call.name,
                raw,
                result["proposal_rejected"] == true,
            )
            .expect("original feedback"),
        );
    }
    assert_eq!((c.usage().turns, c.usage().tokens), (0, 0));
    if let Some(path) = std::env::var_os("KINETRA_STRICT_ORIGINAL_EVIDENCE") {
        std::fs::write(path,json!({"original_requests_reconstructed":24,"last_new_view":last,"original_malformed_review_not_repaired":true,"new_provider_calls":0,"new_reservations":0}).to_string()).expect("evidence");
    }
}

#[path = "brain_evidence_frontier_tests.rs"]
mod evidence_frontier;

#[path = "brain_research_choice_tests.rs"]
mod research_choice;

#[path = "brain_review_duplicates_tests.rs"]
mod review_duplicates;

#[path = "brain_candidate_reference_tests.rs"]
mod candidate_reference;
#[path = "brain_evidence_pairs_tests.rs"]
mod evidence_pairs;
#[path = "brain_review_correction_tests.rs"]
mod review_correction;
#[path = "brain_search_balance_tests.rs"]
mod search_balance;

#[path = "brain_candidate_budget_tests.rs"]
mod candidate_budget;

#[path = "brain_candidate_material_tests.rs"]
mod candidate_material;

#[path = "brain_reference_alternatives_tests.rs"]
mod reference_alternatives;

#[path = "brain_reference_role_tests.rs"]
mod reference_role;

#[path = "brain_search_outcome_tests.rs"]
mod search_outcome;
