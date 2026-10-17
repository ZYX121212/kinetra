//! Versioned exact Context-linked Memory and text-call State representation tests.
use super::*;
use serde_json::Value;
fn memory_context_messages() -> Vec<runifold::model::Message> {
    use runifold::model::Message;
    let mut messages = vec![
        Message::system("original contract"),
        Message::user("original task"),
    ];
    let record = json!({"id":[1,2,3],"revision":7,"body":"original evidence ".repeat(128),"created_at":10,"source":"original episode"});
    let memory = json!({"memory_query":{"health":"Available","snapshot":{"records":[record.clone()],"generation":7}},"query_archive_digest":"ab".repeat(32),"current_observation":false,"execution_authority":false,"historical_record":true,"fresh_state_required":true});
    append_native(
        &mut messages,
        "read_memory",
        json!({"query":"task-progress-v1"}),
        &memory,
    );
    messages[2].content.insert(
        0,
        ContentPart::text("Original provider explanation retained verbatim."),
    );
    let packet =
        json!({"history":{"query":{"digest":vec![171_u8;32]},"entries":[{"record":record} ]}});
    let context = json!({"context_query":{"health":"Recorded","packet":packet},"current_observation":false,"execution_authority":false,"historical_record":true,"fresh_state_required":true});
    append_native(&mut messages, "read_context", json!({}), &context);
    messages
}
#[test]
fn context_linked_memory_window_retains_query_facts_complete_context_and_original_pairs() {
    let original = memory_context_messages();
    let before = serde_json::to_vec(&original).expect("original native bytes");
    let (projected, manifest) =
        crate::brain::window::project(&original).expect("bounded references");
    assert_eq!(
        before,
        serde_json::to_vec(&original).expect("unchanged original")
    );
    assert_eq!(projected[2], original[2]);
    assert_eq!(&projected[4..], &original[4..]);
    assert_eq!(
        manifest["context_linked_memory"][0]["entry_indices"],
        json!([0])
    );
    let mut expected = original.clone();
    change_feedback(
        &mut expected,
        3,
        |v| v["memory_query"]["snapshot"]["records"] = json!({"representation":"complete-records-in-later-context-v1","reference":manifest["context_linked_memory"][0],"source":"original-context-packet-history-entries","historical_record":true,"execution_authority":false}),
    );
    assert_eq!(projected, expected);
    assert!(
        serde_json::to_vec(&projected)
            .expect("projected bytes")
            .len()
            + 1000
            < before.len()
    );
    let (legacy, old) = crate::brain::window::table_project(&original).expect("v3 original rule");
    assert_eq!(legacy, original);
    assert!(old.get("context_linked_memory").is_none());
    println!(
        "model_memory_window full_context_records=true original_pairs_retained=true query_facts_exact=true assistant_text_exact=true source_digests=true old_v3_unchanged=true authority=false provider=none"
    );
}
#[test]
fn context_linked_memory_window_refuses_changed_records_foreign_queries_and_opaque_pairs() {
    for case in 0..10 {
        let mut changed = memory_context_messages();
        match case {
            0 => change_feedback(&mut changed, 5, |v| {
                v["context_query"]["packet"]["history"]["query"]["digest"] = json!(vec![0_u8; 32]);
            }),
            1 => change_feedback(&mut changed, 5, |v| {
                v["context_query"]["packet"]["history"]["entries"][0]["record"]["revision"] =
                    json!(8);
            }),
            2 => change_feedback(&mut changed, 5, |v| {
                v["context_query"]["packet"]["history"]["entries"] = json!([]);
            }),
            3 => change_feedback(&mut changed, 5, |v| v["execution_authority"] = json!(true)),
            4 => change_feedback(&mut changed, 3, |v| v["current_observation"] = json!(true)),
            5 => change_feedback(&mut changed, 3, |v| {
                v["query_archive_digest"] = json!("AB".repeat(32));
            }),
            6 => change_feedback(&mut changed, 5, |v| {
                v["context_query"]["health"] = json!("Rejected");
            }),
            7 => change_feedback(&mut changed, 5, |v| {
                let record = v["context_query"]["packet"]["history"]["entries"][0].clone();
                v["context_query"]["packet"]["history"]["entries"]
                    .as_array_mut()
                    .expect("entries")
                    .push(record);
            }),
            8 => {
                changed.swap(2, 4);
                changed.swap(3, 5);
            }
            _ => changed[2]
                .content
                .push(ContentPart::Reasoning(ReasoningPart {
                    text: None,
                    signature: Some("opaque-original".into()),
                    redacted: true,
                    provider_data: vec![],
                })),
        }
        let (projected, manifest) =
            crate::brain::window::project(&changed).expect("no unsafe substitution");
        assert_eq!(projected, changed, "case {case}");
        assert_eq!(manifest["context_linked_memory"], json!([]));
    }
    println!(
        "model_memory_window_fault changed_revision=retained foreign_digest=retained missing_record=retained authority=retained opaque=retained future_only=true duplicate_match=retained provider=none"
    );
}
#[test]
fn state_window_v3_closed_history_remains_replayable_and_profile_mixing_is_refused() {
    run(async {
        let f = three_turns().await;
        let messages = original_messages(&f);
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] =
                json!({"version":3,"method":"consumed-superseded-state-v3"});
        });
        for index in 0..4 {
            super::history_tests::repair(
                &f,
                &format!("attempt-{index:02}-request.json"),
                |frame| {
                    let mut request: runifold::model::ModelRequest =
                        serde_json::from_value(frame.payload["request"].clone())
                            .expect("original request");
                    let (projected, manifest) =
                        crate::brain::window::table_project(&messages[..2 + 2 * index])
                            .expect("original v3 representation");
                    request.messages = projected;
                    request
                        .metadata
                        .insert("kinetra_state_window".into(), manifest);
                    frame.payload["request"] =
                        serde_json::to_value(&request).expect("original v3 request");
                    frame.payload["input_budget"] =
                        crate::brain::input_budget::request_record(&request)
                            .expect("unchanged budget");
                },
            );
        }
        assert_eq!(
            history(&f)
                .verify()
                .expect("original closed v3")
                .reserved_tokens(),
            40000
        );
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] = crate::brain::window::profile();
        });
        assert!(history(&f).verify().is_err());
    });
}
#[test]
fn state_window_v4_retires_consumed_text_calls_without_changing_assistant_text() {
    run(async {
        let f = three_turns().await;
        let mut original = original_messages(&f);
        for index in [2, 4, 6] {
            original[index].content.insert(
                0,
                ContentPart::text(format!("Original explanation at {index}")),
            );
        }
        let (projected, manifest) =
            crate::brain::window::project(&original).expect("versioned text-aware state window");
        assert_eq!(
            manifest["retired_states"]
                .as_array()
                .expect("retired state")
                .len(),
            1
        );
        assert!(
            projected
                .iter()
                .any(|m| m.role == runifold::model::Role::Assistant
                    && m.content == vec![ContentPart::text("Original explanation at 2")])
        );
        assert!(projected.windows(2).any(|pair| pair == &original[6..8]));
        let (legacy, manifest) =
            crate::brain::window::table_project(&original).expect("legacy exact matching");
        assert_eq!(legacy, original);
        assert!(
            manifest["retired_states"]
                .as_array()
                .expect("legacy no text-call match")
                .is_empty()
        );
    });
}
#[test]
fn context_linked_memory_closed_history_rejects_resealed_reference_and_source_changes() {
    run(async {
        let source = memory_context_messages();
        let result_at = |i: usize| {
            let ContentPart::ToolResult(result) = &source[i].content[0] else {
                panic!("original result")
            };
            let ContentPart::Text { text } = &result.content[0] else {
                panic!("original text")
            };
            serde_json::from_str::<serde_json::Value>(text).expect("original query")
        };
        let mut f = Fixture::with_tools(&[
            ToolKind::ReadMemory,
            ToolKind::ReadContext,
            ToolKind::ReadState,
        ])
        .await;
        for (i, (kind, args, result)) in [
            (
                "read_memory",
                json!({"query":"task-progress-v1"}),
                result_at(3),
            ),
            ("read_context", json!({}), result_at(5)),
            (
                "read_state",
                json!({"query":"world_scene"}),
                state(1, 1, 10),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let answer = response(i, kind, args);
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                |_, _| async move { Ok(answer) },
            )
            .await
            .expect("record original call");
            crate::brain_record_call::tool_result(
                &mut f.conversation,
                &mut f.journal,
                &format!("window_call_{i}"),
                &result.to_string(),
            )
            .await
            .expect("record original result");
        }
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        assert_eq!(
            history(&f)
                .verify()
                .expect("original complete references")
                .reserved_tokens(),
            30000
        );
        let original = f.read("attempt-02-request.json").payload().clone();
        for case in 0..3 {
            super::history_tests::repair(&f, "attempt-02-request.json", |frame| {
                let mut request: runifold::model::ModelRequest =
                    serde_json::from_value(frame.payload["request"].clone())
                        .expect("original request");
                if case == 0 {
                    request
                        .metadata
                        .get_mut("kinetra_state_window")
                        .expect("original manifest")["context_linked_memory"][0]["entry_indices"] =
                        json!([99]);
                } else {
                    change_feedback(&mut request.messages, 3, |v| {
                        if case == 1 {
                            v["memory_query"]["snapshot"]["records"]["reference"]["query_archive_digest"] =
                                json!("00".repeat(32));
                        } else {
                            v["memory_query"]["snapshot"]["generation"] = json!(99);
                        }
                    });
                }
                frame.payload["request"] =
                    serde_json::to_value(&request).expect("resealed request");
                frame.payload["input_budget"] =
                    crate::brain::input_budget::request_record(&request)
                        .expect("internally valid request estimate");
            });
            assert!(history(&f).verify().is_err(), "case {case}");
            super::history_tests::repair(&f, "attempt-02-request.json", |frame| {
                frame.payload = original.clone();
            });
        }
        println!(
            "model_memory_window_replay closed_original_sources=true original_budget=true resealed_reference=refused changed_query=refused changed_generation=refused provider=none"
        );
    });
}

fn context_with_fresh_state() -> Vec<runifold::model::Message> {
    let mut messages = memory_context_messages();
    change_feedback(&mut messages, 5, |v| {
        let body = v["context_query"]["packet"].clone();
        v["context_projection"] = json!("complete-typed-v3");
        v["query_archive_digest"] = json!("cd".repeat(32));
        v["context_query"]["assembled_at"] =
            json!({"clock_id":"original-clock","clock_kind":"Monotonic","nanos":5});
        v["context_query"]["decision_view"] = json!({"goal":{"targets":[format!("{:032x}",4),format!("{:032x}",5)],"home":format!("{:032x}",6)},"original_limits":{"model_calls":24},"usage":{"model_calls":3}});
        v["context_query"]["packet"] =
            json!({"encoding":"kinetra-context-json-v2","clocks":[],"body":body});
        v["context_query"]["packet"]["body"]["control_frame"] = json!(vec![17_u8; 16]);
    });
    let mut fresh = state(1, 1, 10);
    fresh["observation"]["frame_id"] = json!("11".repeat(16));
    fresh["entities"] = json!([
        format!("{:032x}", 4),
        format!("{:032x}", 5),
        format!("{:032x}", 6)
    ]);
    append_native(
        &mut messages,
        "read_state",
        json!({"query":"world_scene"}),
        &fresh,
    );
    messages
}
#[test]
fn delivered_context_window_retains_complete_memory_guide_and_exact_journal_references() {
    let original = context_with_fresh_state();
    let (projected, manifest) =
        crate::brain::window::project(&original).expect("original fresh State follows Context");
    assert_eq!(
        manifest["retired_contexts"]
            .as_array()
            .expect("exact reference")
            .len(),
        1
    );
    let old = context_json(&original[5]);
    let new = context_json(&projected[5]);
    assert_eq!(
        new["context_query"]["decision_view"],
        old["context_query"]["decision_view"]
    );
    assert_eq!(
        new["context_query"]["packet"]["retained_memory"]["history"],
        old["context_query"]["packet"]["body"]["history"]
    );
    assert_eq!(
        new["context_query"]["packet"]["retained_memory"]["clocks"],
        old["context_query"]["packet"]["clocks"]
    );
    assert_eq!(new["context_projection"], "journal-window-v1");
    assert!(
        crate::original_context_packet(&new["context_query"]["packet"]).is_err(),
        "a reference must never pretend to be a complete packet"
    );
    assert_eq!(&projected[6..8], &original[6..8]);
    assert_eq!(projected[4], original[4]);
    let (legacy, manifest) = crate::brain::window::linked_project(&original).expect("old v4");
    let old_v4 = context_json(&legacy[5]);
    assert_eq!(old_v4, old);
    assert!(manifest.get("retired_contexts").is_none());
    println!(
        "model_context_window original_full_packet_retained=true complete_memory_offered=true guide_exact=true fresh_state_exact=true source_digests=true old_v4_unchanged=true reference_not_packet=true provider=none"
    );
}
#[test]
fn delivered_context_window_keeps_full_packet_on_wrong_domain_frame_time_scope_or_opaque_pair() {
    for case in 0..10 {
        let mut changed = context_with_fresh_state();
        match case {
            0 => change_feedback(&mut changed, 7, |v| {
                v["observation"]["clock_id"] = json!("foreign");
            }),
            1 => change_feedback(&mut changed, 7, |v| {
                v["observation"]["frame_id"] = json!("foreign");
            }),
            2 => change_feedback(&mut changed, 7, |v| {
                v["observation"]["evaluated_at_nanos"] = json!(5);
            }),
            3 => change_feedback(&mut changed, 7, |v| {
                v["observation"]["robot_state"]["valid_until_nanos"] = json!(9);
            }),
            4 => change_feedback(&mut changed, 7, |v| v["entities"] = json!([])),
            5 => change_feedback(&mut changed, 5, |v| v["execution_authority"] = json!(true)),
            6 => change_feedback(&mut changed, 5, |v| v["query_archive_digest"] = Value::Null),
            7 => change_feedback(&mut changed, 5, |v| {
                v["context_query"]["packet"] = Value::Null;
            }),
            8 => changed[4]
                .content
                .push(ContentPart::Reasoning(ReasoningPart {
                    text: None,
                    signature: Some("opaque".into()),
                    redacted: true,
                    provider_data: vec![],
                })),
            _ => {
                let pair = changed[2..4].to_vec();
                changed.splice(6..6, pair);
            }
        }
        let (projected, manifest) =
            crate::brain::window::project(&changed).expect("retain original Context");
        assert_eq!(manifest["retired_contexts"], json!([]), "case {case}");
        assert_eq!(&projected[4..6], &changed[4..6], "case {case}");
    }
    println!(
        "model_context_window_fault foreign_clock=retained wrong_frame=retained stale_state=retained missing_goal=retained authority=retained missing_digest=retained opaque=retained nonadjacent=retained provider=none"
    );
}
#[test]
fn state_window_v4_closed_history_remains_exact_and_cannot_mix_with_context_references() {
    run(async {
        let f = three_turns().await;
        let messages = original_messages(&f);
        super::super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] =
                json!({"version":4,"method":"consumed-state-context-linked-memory-v4"});
        });
        for index in 0..4 {
            super::super::history_tests::repair(
                &f,
                &format!("attempt-{index:02}-request.json"),
                |frame| {
                    let mut request: runifold::model::ModelRequest =
                        serde_json::from_value(frame.payload["request"].clone())
                            .expect("original request");
                    let (messages, manifest) =
                        crate::brain::window::linked_project(&messages[..2 + 2 * index])
                            .expect("old v4 rule");
                    request.messages = messages;
                    request
                        .metadata
                        .insert("kinetra_state_window".into(), manifest);
                    frame.payload["request"] =
                        serde_json::to_value(&request).expect("original request");
                    frame.payload["input_budget"] =
                        crate::brain::input_budget::request_record(&request)
                            .expect("old original estimate");
                },
            );
        }
        assert_eq!(
            history(&f)
                .verify()
                .expect("old closed v4")
                .reserved_tokens(),
            40000
        );
        super::super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] = crate::brain::window::profile();
        });
        assert!(history(&f).verify().is_err());
    });
}

fn context_json(message: &runifold::model::Message) -> Value {
    let ContentPart::ToolResult(result) = &message.content[0] else {
        panic!("original result")
    };
    let ContentPart::Text { text } = &result.content[0] else {
        panic!("original text")
    };
    serde_json::from_str(text).expect("original JSON")
}
