use super::*;
use crate::ToolKind;
use runifold::model::{ModelUsage, ToolCall as NativeCall};
use serde_json::json;
fn conversation(provider: BrainProvider) -> BrainConversation {
    BrainConversation::new(
        BrainConfig::new(provider, "fixture-model").expect("config"),
        "controlled fixture; not live model evidence",
        AllowedTools::new(&[ToolKind::ReadState]).expect("tools"),
        Instant::now() + Duration::from_secs(5),
    )
    .expect("conversation")
}
fn response(c: &BrainConversation, id: &str) -> ModelResponse {
    ModelResponse {
        id: Some(id.into()),
        model: c.config.reference(),
        content: vec![ContentPart::ToolCall(NativeCall {
            id: "call_fixture".into(),
            name: "read_state".into(),
            arguments: json!({"query":"world_scene"}),
            raw_arguments: Some("{\"query\":\"world_scene\"}".into()),
            metadata: BTreeMap::new(),
        })],
        finish_reason: FinishReason::ToolCalls,
        usage: ModelUsage {
            input_tokens: 10,
            output_tokens: 5,
            ..ModelUsage::default()
        },
        warnings: vec![],
        provider_metadata: BTreeMap::new(),
        provider_events: vec![],
    }
}
#[test]
fn providers_keep_distinct_credentials_and_protocol_continuations() {
    assert_ne!(
        BrainProvider::OpenAi.key_variable(),
        BrainProvider::DeepSeek.key_variable()
    );
    for provider in [BrainProvider::OpenAi, BrainProvider::DeepSeek] {
        let mut c = conversation(provider);
        let request = c.begin().expect("request");
        assert_eq!(request.model.provider, provider.name());
        let output = response(&c, "resp_fixture");
        c.accept(output).expect("proposal");
        assert!(matches!(c.begin(), Err(OpenAiError::PendingTool)));
        assert!(matches!(
            c.submit_tool_result("wrong", "{}"),
            Err(OpenAiError::ToolIdentity)
        ));
        c.submit_tool_result("call_fixture", "actual trusted feedback")
            .expect("result");
        assert!(matches!(
            c.submit_tool_result("call_fixture", "again"),
            Err(OpenAiError::ToolIdentity)
        ));
        let next = c.begin().expect("continuation");
        assert!(matches!(
            &next.messages[2].content[0],
            ContentPart::ToolCall(_)
        ));
        assert!(
            matches!(&next.messages[3].content[0], ContentPart::ToolResult(result) if result.call_id == "call_fixture")
        );
        assert_eq!(c.usage().turns, 2);
    }
}
#[test]
fn parallel_duplicate_incomplete_and_wrong_model_outputs_poison_without_proposal() {
    for case in 0..5 {
        let mut c = conversation(BrainProvider::DeepSeek);
        c.begin().expect("request");
        let mut r = response(&c, "resp_fixture");
        match case {
            0 => r.content.push(r.content[0].clone()),
            1 => r.finish_reason = FinishReason::Length,
            2 => r.model.name = "wrong".into(),
            3 => {
                if let ContentPart::ToolCall(call) = &mut r.content[0] {
                    call.name = "raw_motor".into();
                }
            }
            _ => {
                if let ContentPart::ToolCall(call) = &mut r.content[0] {
                    call.raw_arguments =
                        Some("{\"query\":\"world_scene\",\"query\":\"world_scene\"}".into());
                }
            }
        }
        assert!(c.accept(r).is_err());
        assert!(c.pending.is_none());
        assert!(matches!(c.begin(), Err(OpenAiError::UncertainResponse)));
    }
    let mut c = conversation(BrainProvider::OpenAi);
    c.begin().expect("request");
    let r = response(&c, "resp_fixture");
    c.accept(r).expect("first");
    c.submit_tool_result("call_fixture", "{}").expect("result");
    c.begin().expect("next");
    let r = response(&c, "new_response");
    assert!(matches!(c.accept(r), Err(OpenAiError::ToolIdentity)));
}
#[test]
fn expiry_cancellation_and_attempt_limits_survive_continuation() {
    let mut c = conversation(BrainProvider::OpenAi);
    c.deadline = Instant::now();
    assert!(matches!(c.begin(), Err(OpenAiError::Deadline)));
    assert_eq!(c.usage().turns, 0);
    let mut c = conversation(BrainProvider::DeepSeek);
    let token = c.cancellation();
    token.cancel();
    assert!(matches!(c.begin(), Err(OpenAiError::Cancelled)));
    assert_eq!(c.usage().turns, 0);
    let mut c = conversation(BrainProvider::DeepSeek);
    c.begin().expect("request");
    c.cancellation().cancel();
    let r = response(&c, "resp_cancelled");
    assert!(matches!(c.accept(r), Err(OpenAiError::Cancelled)));
    assert!(c.pending.is_none());
    let mut c = conversation(BrainProvider::DeepSeek);
    c.run = RunContext::root(
        BudgetTracker::new(Budget {
            turns: Some(MAX_MODEL_ATTEMPTS as u64),
            ..Budget::default()
        }),
        CapabilitySet::new(),
    )
    .with_deadline(c.deadline);
    for index in 0..MAX_MODEL_ATTEMPTS {
        c.begin().expect("bounded request");
        let mut r = response(&c, &format!("response_{index}"));
        r.content = vec![ContentPart::text("text is not physical success")];
        r.finish_reason = FinishReason::Stop;
        c.accept(r).expect("complete");
    }
    assert!(matches!(c.begin(), Err(OpenAiError::Capacity)));
    assert_eq!(c.usage().turns, MAX_MODEL_ATTEMPTS as u64);
}
#[test]
fn rejected_result_preserves_pending_and_budget() {
    let mut c = conversation(BrainProvider::DeepSeek);
    c.begin().expect("request");
    let r = response(&c, "resp_fixture");
    c.accept(r).expect("response");
    let before = c.usage();
    assert!(
        c.submit_tool_result("call_fixture", &"x".repeat(MAX_CONTEXT_BYTES))
            .is_err()
    );
    assert!(c.pending.is_some());
    assert_eq!(before, c.usage());
    c.submit_tool_result("call_fixture", "{}")
        .expect("original result remains usable");
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "two native wire fixtures exercise the same complete continuation boundary"
)]
async fn real_loopback_runifold_translates_both_protocols_and_original_results() {
    use runifold_providers::openai::{OpenAiConfig, OpenAiWireProtocol};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    for provider in [BrainProvider::OpenAi, BrainProvider::DeepSeek] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("fixture server");
        let endpoint = format!("http://{}/v1/", listener.local_addr().expect("address"));
        let server = thread::spawn(move || {
            let mut requests = Vec::new();
            for index in 0..2 {
                let (mut socket, _) = listener.accept().expect("fixture request");
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .expect("timeout");
                let mut bytes = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let n = socket.read(&mut chunk).expect("read");
                    assert!(n > 0);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]);
                        let size: usize = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .expect("length")
                            .parse()
                            .expect("size");
                        if bytes.len() >= end + 4 + size {
                            requests.push(
                                serde_json::from_slice::<serde_json::Value>(&bytes[end + 4..])
                                    .expect("json"),
                            );
                            break;
                        }
                    }
                }
                let output = if provider == BrainProvider::DeepSeek {
                    let message = if index == 0 { json!({"role":"assistant","content":null,"tool_calls":[{"id":"call_fixture","type":"function","function":{"name":"read_state","arguments":"{\"query\":\"world_scene\"}"}}]}) }
                        else { json!({"role":"assistant","content":"text is not completion"}) };
                    json!({"id":format!("response_{index}"),"object":"chat.completion","model":"fixture-model","choices":[{"index":0,"message":message,"finish_reason":if index==0 { "tool_calls" } else { "stop" }}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})
                } else {
                    let output = if index == 0 { json!([{"type":"function_call","status":"completed","call_id":"call_fixture","name":"read_state","arguments":"{\"query\":\"world_scene\"}"}]) }
                        else { json!([{"type":"message","status":"completed","role":"assistant","content":[{"type":"output_text","text":"text is not completion","annotations":[]}]}]) };
                    json!({"id":format!("response_{index}"),"model":"fixture-model","status":"completed","output":output,"usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15}})
                }.to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{output}",output.len()).expect("response");
            }
            requests
        });
        let wire = if provider == BrainProvider::OpenAi {
            OpenAiWireProtocol::Responses
        } else {
            OpenAiWireProtocol::ChatCompletions
        };
        let config =
            OpenAiConfig::compatible(provider.name(), "fixture-never-live", &endpoint, wire)
                .expect("fixture config");
        let http = reqwest_native::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .expect("http");
        let mut c = conversation(provider);
        let client = BrainClient {
            strict_client: None,
            client: OpenAiClient::new(config)
                .with_http_client(http)
                .with_capabilities(ModelCapabilities {
                    tools: FeatureSupport::new(SupportLevel::Native),
                    ..ModelCapabilities::default()
                }),
            config: c.config.clone(),
        };
        let turn = client
            .respond(&mut c)
            .await
            .expect("native Runifold response");
        assert_eq!(
            turn.tool_call().expect("proposal").call_id(),
            "call_fixture"
        );
        c.submit_tool_result("call_fixture", "actual trusted fixture result")
            .expect("result");
        assert!(
            client
                .respond(&mut c)
                .await
                .expect("continuation")
                .tool_call()
                .is_none()
        );
        let requests = server.join().expect("server");
        assert!(
            requests[1]
                .to_string()
                .contains("actual trusted fixture result")
        );
        assert_eq!(requests[0]["stream"], false);
    }
}
#[test]
fn per_turn_tool_surface_can_only_narrow_original_task_capabilities() {
    let mut c = conversation(BrainProvider::DeepSeek);
    assert!(c.offer_tools(&[ToolKind::InvokeSkill]).is_err());
    c.offer_tools(&[ToolKind::ReadState]).expect("subset");
    let request = c.begin().expect("request");
    assert_eq!(request.tools.len(), 1);
    assert!(matches!(
        request.tool_choice,
        runifold::model::ToolChoice::Named { .. }
    ));
    assert_eq!(c.usage().turns, 1);
    let r = response(&c, "response_fixture");
    c.accept(r).expect("original tool");
    assert!(matches!(
        c.offer_tools(&[ToolKind::ReadState]),
        Err(OpenAiError::PendingTool)
    ));
    c.submit_tool_result("call_fixture", "{}").expect("result");
    c.offer_tools(&[ToolKind::ReadState]).expect("same subset");
    assert_eq!(c.usage().turns, 1);
}
#[test]
fn known_schema_rejection_has_original_identity_and_no_executable_arguments() {
    let mut c = conversation(BrainProvider::DeepSeek);
    c.begin().expect("request");
    let mut r = response(&c, "response_invalid_arguments");
    if let ContentPart::ToolCall(call) = &mut r.content[0] {
        call.arguments = json!({"query":"invented_query"});
        call.raw_arguments = Some(call.arguments.to_string());
    }
    let turn = c.accept(r).expect("finite rejected proposal");
    let call = turn.tool_call().expect("original identity");
    assert_eq!(call.call_id(), "call_fixture");
    assert_eq!(call.arguments(), &crate::ToolArguments::RejectedProposal);
    assert!(matches!(c.begin(), Err(OpenAiError::PendingTool)));
    c.submit_tool_result("call_fixture", "{\"executed\":false}")
        .expect("trusted rejection");
    assert_eq!(c.usage().turns, 1);
    assert_eq!(c.usage().tool_calls, 1);
    c.begin().expect("same budget and continuation can replan");
    assert_eq!(c.usage().turns, 2);
}
#[test]
fn originally_allowed_but_currently_unoffered_tool_is_non_executable_rejection() {
    let mut c = BrainConversation::new(
        BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config"),
        "fixture",
        AllowedTools::new(&[ToolKind::ReadState, ToolKind::ReadProgress]).expect("tools"),
        Instant::now() + Duration::from_secs(5),
    )
    .expect("conversation");
    c.offer_tools(&[ToolKind::ReadState])
        .expect("narrowed surface");
    c.begin().expect("request");
    let mut r = response(&c, "response_unoffered");
    if let ContentPart::ToolCall(call) = &mut r.content[0] {
        call.name = "read_progress".into();
        call.arguments = json!({});
        call.raw_arguments = Some("{}".into());
    }
    let turn = c.accept(r).expect("non-execution feedback identity");
    assert_eq!(
        turn.tool_call().expect("call").arguments(),
        &crate::ToolArguments::RejectedProposal
    );
}

#[test]
fn learning_budget_is_finite_and_cannot_widen_navigation_or_reset_usage() {
    let config = BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(5);
    assert!(
        BrainConversation::for_learning(
            config.clone(),
            "fixture",
            AllowedTools::new(&[ToolKind::InvokeSkill]).expect("tools"),
            deadline
        )
        .is_err()
    );
    let mut conversation = BrainConversation::for_learning(
        config,
        "offline fixture",
        AllowedTools::new(&[ToolKind::SearchReferences]).expect("tools"),
        deadline,
    )
    .expect("learning");
    assert_eq!(conversation.maximum_tokens, 250_000);
    conversation.begin().expect("first call");
    let usage = conversation.usage();
    assert_eq!(usage.turns, 1);
    assert!(usage.tokens > 0);
    assert!(conversation.begin().is_err());
    assert_eq!(conversation.usage(), usage);
    assert_eq!(
        self::conversation(BrainProvider::DeepSeek).maximum_tokens,
        MAX_TOTAL_TOKENS
    );
}

#[test]
fn memory_tool_offers_remain_originally_scoped_and_require_fresh_state_before_action() {
    for provider in [BrainProvider::OpenAi, BrainProvider::DeepSeek] {
        let mut c = BrainConversation::new(
            BrainConfig::new(provider, "fixture-model").expect("config"),
            "fixture",
            AllowedTools::new(&[
                ToolKind::ReadState,
                ToolKind::ReadMemory,
                ToolKind::InvokeSkill,
            ])
            .expect("tools"),
            Instant::now() + Duration::from_secs(5),
        )
        .expect("conversation");
        c.offer_tools(&[ToolKind::ReadState, ToolKind::ReadMemory])
            .expect("read-only offer");
        c.begin().expect("request");
        let mut r = response(&c, "memory-response");
        if let ContentPart::ToolCall(call) = &mut r.content[0] {
            call.name = "read_memory".into();
            call.arguments = json!({"query":"历史  轨迹"});
            call.raw_arguments = Some(call.arguments.to_string());
        }
        let turn = c.accept(r).expect("read proposal");
        assert!(
            matches!(turn.tool_call().expect("call").arguments(),crate::ToolArguments::ReadMemory(terms) if terms.as_str()=="历史  轨迹")
        );
        c.submit_tool_result(
            turn.tool_call().expect("call").call_id(),
            "historical only; fresh_state_required=true",
        )
        .expect("history");
        c.offer_tools(&[ToolKind::ReadState, ToolKind::ReadMemory])
            .expect("no action offer");
        c.begin().expect("next request");
        let mut r = response(&c, "unoffered-action");
        if let ContentPart::ToolCall(call) = &mut r.content[0] {
            call.name = "invoke_skill".into();
            call.id = "different-call".into();
            call.arguments = json!({});
            call.raw_arguments = Some("{}".into());
        }
        assert_eq!(
            c.accept(r)
                .expect("non-execution feedback")
                .tool_call()
                .expect("call")
                .arguments(),
            &crate::ToolArguments::RejectedProposal
        );
    }
    assert!(
        BrainConversation::for_learning(
            BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config"),
            "fixture",
            AllowedTools::new(&[ToolKind::ReadMemory]).expect("memory"),
            Instant::now() + Duration::from_secs(5)
        )
        .is_err()
    );
}

#[test]
fn per_response_input_limit_preserves_original_admission_and_poisoned_continuation() {
    for provider in [BrainProvider::OpenAi, BrainProvider::DeepSeek] {
        for input in [
            crate::MAX_INPUT_TOKENS,
            crate::MAX_INPUT_TOKENS + 1,
            u64::MAX,
        ] {
            let mut c = conversation(provider);
            c.begin().expect("original admitted request");
            let original = c.usage();
            let mut output = response(&c, "response_input_window");
            output.usage.input_tokens = input;
            let accepted = c.accept(output);
            assert_eq!(c.usage().turns, original.turns);
            assert_eq!(c.usage().tokens, original.tokens);
            if input == crate::MAX_INPUT_TOKENS {
                accepted.expect("inclusive input boundary");
                assert_eq!(c.reported_tokens, input + 5);
                assert_eq!(c.usage().tool_calls, original.tool_calls + 1);
            } else {
                assert!(matches!(accepted, Err(OpenAiError::Capacity)));
                assert_eq!(c.usage(), original);
                assert_eq!(c.reported_tokens, 0);
                assert!(c.pending.is_none());
                assert!(matches!(c.begin(), Err(OpenAiError::UncertainResponse)));
                assert_eq!(c.usage(), original);
            }
        }
    }
}

#[test]
fn native_learning_tool_guidance_preserves_exact_offers_schemas_and_budget_bounds() {
    for provider in [BrainProvider::OpenAi, BrainProvider::DeepSeek] {
        for kind in [
            ToolKind::ReadContext,
            ToolKind::DiscoverCapabilities,
            ToolKind::SearchReferences,
            ToolKind::SubmitDanceCandidate,
            ToolKind::TrialDanceCandidate,
            ToolKind::ExecuteDanceCandidate,
        ] {
            let tools = AllowedTools::new(&[kind]).expect("independent one-tool allowlist");
            let original_schema = tools.schemas()[0]["parameters"].clone();
            let mut conversation = BrainConversation::new(
                BrainConfig::new(provider, "fixture-model").expect("config"),
                "Controlled native request inspection; no actual provider or execution.",
                tools,
                Instant::now() + Duration::from_secs(5),
            )
            .expect("bounded conversation");
            let request = conversation.begin().expect("native request");
            assert_eq!(request.tools.len(), 1);
            let tool = &request.tools[0];
            assert_eq!(tool.name, kind.name());
            assert_eq!(tool.input_schema, original_schema);
            assert_eq!(
                request.tool_choice,
                runifold::model::ToolChoice::Named {
                    name: kind.name().into(),
                }
            );
            assert!(tool.description.is_ascii() && tool.description.len() < 1024);
            assert!(tool.metadata.is_empty());
            assert_eq!(request.generation.max_output_tokens, Some(2000));
            if kind == ToolKind::SubmitDanceCandidate {
                assert!(
                    tool.description.contains("RELATIVE") || tool.description.contains("relative")
                );
                assert!(tool.description.contains("BOTH linear and angular"));
                assert!(tool.description.contains("settling/verification"));
                assert!(
                    tool.description
                        .contains("Rejection consumes original budget")
                );
                assert!(tool.input_schema["properties"].get("duration_ms").is_none());
                assert_eq!(
                    tool.input_schema["properties"]["cues"]["items"]["properties"]["heading_milliradians"]
                        ["maximum"],
                    500
                );
            }
            if kind == ToolKind::ReadContext {
                assert!(
                    tool.description
                        .contains("not a fresh observation or permission")
                );
            }
            if kind == ToolKind::ExecuteDanceCandidate {
                assert!(tool.description.contains("verified formal result"));
            }
            assert!(input_budget::request_record(&request).is_ok());
            assert_eq!(conversation.usage().turns, 1);
            assert!(conversation.begin().is_err());
            assert_eq!(conversation.usage().turns, 1);
        }
    }
}

fn evidence_conversation(kinds: &[ToolKind]) -> BrainConversation {
    let original =
        crate::learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
            .expect("original typed task");
    BrainConversation::for_learning_evidence_task(
        BrainConfig::new(BrainProvider::DeepSeek, "deepseek-v4-pro").expect("config"),
        &original,
        "Controlled original task; no provider invocation or execution.",
        AllowedTools::new(kinds).expect("tools"),
        Instant::now() + Duration::from_secs(5),
    )
    .expect("explicit learning conversation")
}
#[test]
fn window16_requests_a_native_tool_and_retains_exact_single_tool_choice() {
    let kinds = [
        ToolKind::SubmitDanceCandidate,
        ToolKind::ReadEvidence,
        ToolKind::ReadMemory,
    ];
    let mut current = evidence_conversation(&kinds);
    let request = current.begin().expect("new request");
    assert_eq!(request.tool_choice, runifold::model::ToolChoice::Required);
    assert_eq!(
        request.provider_options["deepseek"]["thinking"]["type"],
        "disabled"
    );
    let [ContentPart::Text { text }] = request
        .messages
        .last()
        .expect("current offer")
        .content
        .as_slice()
    else {
        panic!("current offer text");
    };
    let offer: serde_json::Value = serde_json::from_str(text).expect("frame");
    assert_eq!(offer["tool_choice"], json!({"type":"required"}));
    assert_eq!(
        request.metadata["kinetra_state_window"]["profile"]["version"],
        25
    );
    let mut legacy = evidence_conversation(&kinds);
    legacy.rules.history = window::HistoryMode::LearningEvidenceRecovery;
    assert_eq!(
        legacy.begin().expect("legacy request").tool_choice,
        runifold::model::ToolChoice::Auto
    );
    let mut single = evidence_conversation(&[ToolKind::ReadContext]);
    assert_eq!(
        single.begin().expect("single request").tool_choice,
        runifold::model::ToolChoice::Named {
            name: "read_context".into()
        }
    );
}
#[test]
fn window16_original_v15_text_and_broken_markup_cannot_become_tool_or_completion() {
    let original: ModelResponse = serde_json::from_str(include_str!(
        "learning_evidence_actual_window15_response.json"
    ))
    .expect("original text-only native response");
    assert_eq!(original.finish_reason, FinishReason::Stop);
    assert_eq!(original.usage.output_tokens, 285);
    let kinds = [
        ToolKind::SubmitDanceCandidate,
        ToolKind::ReadEvidence,
        ToolKind::ReadMemory,
    ];
    let mut old = evidence_conversation(&kinds);
    old.rules.history = window::HistoryMode::LearningEvidenceRecovery;
    old.begin().expect("original v15 request");
    assert!(
        old.accept(original.clone()).is_ok(),
        "original v15 acceptance remains unchanged; Supervisor still refuses completion"
    );
    let mut current = evidence_conversation(&kinds);
    current.begin().expect("required request");
    let before = current.messages.clone();
    assert!(matches!(
        current.accept(original),
        Err(OpenAiError::InvalidResponse)
    ));
    assert_eq!(current.messages, before);
    assert!(current.pending.is_none());
    assert!(current.seen.is_empty());
    assert_eq!(current.usage().turns, 1);
    assert_eq!(current.usage().tokens, 10_000);
    assert_eq!(current.usage().tool_calls, 0);
    assert!(matches!(
        current.begin(),
        Err(OpenAiError::UncertainResponse)
    ));
}

#[path = "brain_research_capacity_tests.rs"]
mod research_capacity;

#[path = "brain_native_selector_tests.rs"]
mod native_selectors;
