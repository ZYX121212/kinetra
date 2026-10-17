//! Actual pinned Runifold codecs with controlled encrypted items; not live API.
use super::*;
use runifold::model::ModelStreamAccumulator;
use runifold_providers::openai::{OpenAiEventDecoder, OpenAiResponsesDialect, encode_request};

fn encrypted(index: u16) -> serde_json::Value {
    json!({"id":format!("rs_fixture_{index}"),"type":"reasoning","summary":[],
        "encrypted_content":format!("controlled-opaque-ciphertext-{index}"),"status":"completed"})
}
fn normalized(index: u16, name: &str, args: &serde_json::Value) -> ModelResponse {
    normalized_item(index, name, args, &encrypted(index))
}
fn normalized_item(
    index: u16,
    name: &str,
    args: &serde_json::Value,
    reasoning: &serde_json::Value,
) -> ModelResponse {
    normalized_usage_item(index, name, args, reasoning, 1)
}
fn normalized_usage_item(
    index: u16,
    name: &str,
    args: &serde_json::Value,
    reasoning: &serde_json::Value,
    input_tokens: u64,
) -> ModelResponse {
    let id = format!("response_native_{index}");
    let call = json!({"id":format!("fc_native_{index}"),"type":"function_call",
        "call_id":format!("call_native_{index}"),"name":name,"arguments":args.to_string(),"status":"completed"});
    let mut started = call.clone();
    started["status"] = json!("in_progress");
    let mut decoder = OpenAiEventDecoder::new().with_dialect(OpenAiResponsesDialect::OpenAi);
    let mut accumulator = ModelStreamAccumulator::new();
    let mut result = None;
    for (sequence,event) in [
        json!({"type":"response.created","response":{"id":id,"model":"fixture-model","status":"in_progress"}}),
        json!({"type":"response.output_item.done","output_index":0,"item":reasoning}),
        json!({"type":"response.output_item.added","output_index":1,"item":started}),
        json!({"type":"response.output_item.done","output_index":1,"item":call}),
        json!({"type":"response.completed","response":{"id":id,"model":"fixture-model","status":"completed","usage":{"input_tokens":input_tokens,"output_tokens":1},"output":[reasoning,call]}}),
    ].into_iter().enumerate() {
        let mut event=event; event["sequence_number"]=json!(sequence);
        for event in decoder.decode(event).expect("actual native decoder") {
            if let Some(response)=accumulator.push(event).expect("actual native accumulator") {result=Some(response);}
        }
    }
    result.expect("complete normalized native response")
}
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("original sources")
}
fn assert_wire(request: &runifold::model::ModelRequest, prior: u16) {
    let wire = encode_request(request).expect("pinned native Responses encoder");
    assert_eq!(wire["store"], false);
    let input = wire["input"].as_array().expect("native input items");
    for i in 0..prior {
        let reasoning = input
            .iter()
            .position(|v| v == &encrypted(i))
            .expect("original opaque item retained");
        let call = input
            .iter()
            .position(|v| {
                v["type"] == "function_call" && v["call_id"] == format!("call_native_{i}")
            })
            .expect("original call");
        let result = input
            .iter()
            .position(|v| {
                v["type"] == "function_call_output" && v["call_id"] == format!("call_native_{i}")
            })
            .expect("original result");
        assert!(
            reasoning < call && call < result,
            "complete native causal order"
        );
    }
}
#[test]
fn openai_encrypted_reasoning_native_decoder_encoder_continuation_preserves_complete_chain() {
    run(async {
        let mut f = Fixture::new().await;
        for index in 0..7 {
            let response = normalized(index, "read_state", &json!({"query":"world_scene"}));
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |request, _| async move {
                    assert_wire(&request, index);
                    Ok(response)
                },
            )
            .await
            .expect("native encrypted continuation admitted");
            crate::brain_record_call::tool_result(
                &mut f.conversation,
                &mut f.journal,
                &format!("call_native_{index}"),
                &format!("original observed feedback {index}"),
            )
            .await
            .expect("original feedback");
        }
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original end");
        let source = history(&f);
        let evidence = source
            .verify()
            .expect("all original native items and messages");
        assert_eq!(evidence.admissions(), 7);
        assert_eq!(evidence.confirmed_feedback(), 7);
        assert_eq!(f.conversation.usage().turns, 7);
        assert_eq!(f.conversation.usage().tool_calls, 7);
        assert_eq!(
            f.read("attempt-00-response.json").payload()["content"][0]["value"],
            encrypted(0)
        );
        let turns = (0..7)
            .map(|attempt| {
                let get = |kind| source.record(attempt, kind).expect("original member");
                BrainContinuationTurn::new(
                    get(BrainRecordKind::Request),
                    get(BrainRecordKind::Response),
                    get(BrainRecordKind::Decision),
                    Some((
                        get(BrainRecordKind::ToolResult),
                        get(BrainRecordKind::ToolResultDecision),
                    )),
                )
            })
            .collect::<Vec<_>>();
        BrainContinuationHistory::verify(&f.read("root.json"), &turns)
            .expect("independent complete original prefix");
    });
}
#[test]
fn openai_encrypted_reasoning_navigation_binding_and_worker_feedback_remain_independent() {
    run(async {
        let mut f = Fixture::with_tools(&[ToolKind::InvokeSkill]).await;
        let args = json!({"context_id":format!("{:032x}",1),"skill_id":format!("{:032x}",2),"entity_id":format!("{:032x}",3),"skill_revision":1,"scene_revision":2,"state_version":3});
        let response = normalized(0, "invoke_skill", &args);
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("proposal");
        f.journal
            .bind_action(&turn, kinetra_core::InvocationId::from_u128(9))
            .await
            .expect("bound action");
        crate::brain_record_call::tool_result(
            &mut f.conversation,
            &mut f.journal,
            "call_native_0",
            "{\"verified\":false}",
        )
        .await
        .expect("feedback");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let action = BrainActionBinding::verify(
            &f.read("root.json"),
            &f.read("attempt-00-request.json"),
            &f.read("attempt-00-response.json"),
            &f.read("attempt-00-decision.json"),
            &f.read("attempt-00-action-binding.json"),
        )
        .expect("original native proposal");
        let (close, records) = worker_history(
            &f,
            action
                .worker_command()
                .expect("original native input")
                .into_bytes(),
            "{\"verified\":false}",
            false,
            false,
        );
        assert_eq!(
            history(&f)
                .verify_worker_feedback(&close, &records)
                .expect("original independent worker bytes"),
            1
        );
        assert!(
            history(&f)
                .verify_worker_observations(&close, &records)
                .is_err(),
            "opaque reasoning supplies no observation or permission"
        );
    });
}
#[test]
fn openai_encrypted_reasoning_refuses_plain_incomplete_foreign_and_unknown_items_before_recording()
{
    run(async {
        for case in 0..11 {
            let mut f = Fixture::new().await;
            let mut response = normalized(0, "read_state", &json!({"query":"world_scene"}));
            let ContentPart::ProviderOpaque(item) = &mut response.content[0] else {
                panic!("native opaque item")
            };
            match case {
                0 => {
                    item.value["summary"] =
                        json!([{"type":"summary_text","text":"private reasoning"}]);
                }
                1 => {
                    item.value["content"] =
                        json!([{"type":"reasoning_text","text":"private reasoning"}]);
                }
                2 => item.value["encrypted_content"] = serde_json::Value::Null,
                3 => item.value["encrypted_content"] = json!(""),
                4 => item.value["status"] = json!("in_progress"),
                5 => item.value["status"] = json!("incomplete"),
                6 => item.provider = "deepseek".into(),
                7 => item.kind = "unreviewed_escape_hatch".into(),
                8 => item.value["unknown_body"] = json!("private reasoning"),
                9 => item.value["id"] = serde_json::Value::Null,
                _ => item.value["encrypted_content"] = json!("x".repeat(MAX_RESPONSE_BYTES + 1)),
            }
            assert!(
                crate::brain_record_call::respond(
                    &mut f.conversation,
                    &mut f.journal,
                    move |_, _| async move { Ok(response) }
                )
                .await
                .is_err(),
                "unsafe reasoning case {case}"
            );
            assert!(
                !f.directory.join("attempt-00-response.json").exists(),
                "unreviewed reasoning is not persisted: {case}"
            );
            assert_eq!(f.journal.attempts(), 1, "original attempt stays charged");
        }
    });
}
#[test]
fn openai_encrypted_reasoning_does_not_enable_other_native_tools_or_provider_payloads() {
    run(async {
        let mut f = Fixture::new().await;
        let mut response = normalized(0, "read_state", &json!({"query":"world_scene"}));
        let ContentPart::ProviderOpaque(item) = &mut response.content[0] else {
            panic!("opaque")
        };
        item.value = json!({"type":"web_search_call","id":"ws_1","status":"completed","action":{"type":"search","query":"unapproved"}});
        let error = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect_err("no native hosted tools");
        assert!(matches!(error, OpenAiError::InvalidResponse));
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["accepted"],
            false
        );
    });
}
#[test]
fn openai_encrypted_reasoning_optional_empty_fields_preserve_native_bytes_and_provider_scope() {
    run(async {
        for case in 0..3 {
            let mut item = encrypted(0);
            match case {
                0 => {
                    item.as_object_mut().expect("item").remove("status");
                }
                1 => {
                    item["content"] = serde_json::Value::Null;
                    item["status"] = serde_json::Value::Null;
                }
                _ => item["content"] = json!([]),
            }
            let mut f = Fixture::new().await;
            let response = normalized_item(0, "read_state", &json!({"query":"world_scene"}), &item);
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move { Ok(response) },
            )
            .await
            .expect("valid optional fields");
            crate::brain_record_call::tool_result(
                &mut f.conversation,
                &mut f.journal,
                "call_native_0",
                "original feedback",
            )
            .await
            .expect("feedback");
            let response = normalized(1, "read_state", &json!({"query":"world_scene"}));
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |request, _| async move {
                    let wire = encode_request(&request).expect("native encoder");
                    assert!(
                        wire["input"].as_array().expect("input").contains(&item),
                        "no invented status or content"
                    );
                    Ok(response)
                },
            )
            .await
            .expect("optional original continuation");
        }
        let mut conversation = BrainConversation::new(
            BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config"),
            "controlled namespace fixture",
            AllowedTools::new(&[ToolKind::ReadState]).expect("tools"),
            Instant::now() + Duration::from_secs(10),
        )
        .expect("conversation");
        let request = conversation.begin().expect("original request");
        let mut response = normalized(0, "read_state", &json!({"query":"world_scene"}));
        response.model = request.model;
        assert!(
            matches!(
                conversation.accept(response),
                Err(OpenAiError::InvalidResponse)
            ),
            "OpenAI escape hatch cannot enter another provider"
        );
    });
}

#[test]
fn native_sdk_usage_decoder_preserves_input_boundary_and_rejected_original_reasoning() {
    for input in [MAX_INPUT_TOKENS, MAX_INPUT_TOKENS + 1] {
        let mut c = BrainConversation::new(
            BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config"),
            "codec fixture, not live API",
            AllowedTools::new(&[ToolKind::ReadState]).expect("tools"),
            Instant::now() + Duration::from_secs(5),
        )
        .expect("conversation");
        let request = c.begin().expect("original request");
        let wire = encode_request(&request).expect("actual pinned SDK encoder");
        assert_eq!(wire["max_output_tokens"], MAX_OUTPUT_TOKENS);
        let output = normalized_usage_item(
            0,
            "read_state",
            &json!({"query":"world_scene"}),
            &encrypted(0),
            input,
        );
        assert_eq!(output.usage.input_tokens, input);
        let before = c.usage();
        if input == MAX_INPUT_TOKENS {
            c.accept(output).expect("inclusive native input limit");
        } else {
            assert!(matches!(c.accept(output), Err(OpenAiError::Capacity)));
            assert_eq!(c.usage(), before);
            assert!(matches!(c.begin(), Err(OpenAiError::UncertainResponse)));
        }
    }
    println!(
        "model_input_budget_sdk actual_pinned_encoder=true actual_pinned_decoder=true input_limit=8000 inclusive_boundary=true excess_proposal=refused original_reservation_retained=true provider=none"
    );
}
