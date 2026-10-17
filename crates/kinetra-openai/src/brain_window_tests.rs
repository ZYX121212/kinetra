//! Actual journal gates with controlled source-linked State observations.
use super::*;
fn state(context: u64, version: u64, time: u64) -> serde_json::Value {
    json!({"context_id":format!("{context:032x}"),"state_version":version,
        "scene_revision":version,"skill_id":format!("{:032x}",7),"skill_revision":1,
        "next_invocation_id":format!("{version:032x}"),
        "observation":{"clock_id":"original-clock","clock_kind":"Monotonic","frame_id":"original-frame",
        "evaluated_at_nanos":time,"robot_state":{"version":version,"source_id":"original-robot-source","observed_at_nanos":time,"valid_until_nanos":time+50}},
        "bulk_reference":"complete original observation retained in original tool result"})
}
fn response(index: usize, kind: &str, args: serde_json::Value) -> ModelResponse {
    let mut response = Fixture::response(&format!("window_response_{index}"));
    let ContentPart::ToolCall(call) = &mut response.content[0] else {
        panic!("call")
    };
    call.id = format!("window_call_{index}");
    call.name = kind.into();
    call.raw_arguments = Some(args.to_string());
    call.arguments = args;
    response
}
fn action() -> serde_json::Value {
    json!({"context_id":format!("{:032x}",1),"state_version":1,"scene_revision":1,
        "skill_id":format!("{:032x}",7),"skill_revision":1,"entity_id":format!("{:032x}",4)})
}
async fn three_turns() -> Fixture {
    let mut f = Fixture::with_tools(&[ToolKind::ReadState, ToolKind::InvokeSkill]).await;
    let turns = [
        (
            "read_state",
            json!({"query":"world_scene"}),
            state(1, 1, 10),
        ),
        (
            "invoke_skill",
            action(),
            json!({"invocation_id":format!("{:032x}",1),"verified":true}),
        ),
        (
            "read_state",
            json!({"query":"world_scene"}),
            state(2, 2, 20),
        ),
        (
            "invoke_skill",
            json!({"context_id":format!("{:032x}",2),"state_version":2,"scene_revision":2,
            "skill_id":format!("{:032x}",7),"skill_revision":1,"entity_id":format!("{:032x}",5)}),
            json!({"invocation_id":format!("{:032x}",2),"verified":true}),
        ),
    ];
    for (index, (kind, args, result)) in turns.into_iter().enumerate() {
        let answer = response(index, kind, args);
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            |request, _| async move {
                if index == 3 {
                    assert_compact_window(&request);
                }
                Ok(answer)
            },
        )
        .await
        .expect("original admission and recorded response");
        if kind == "invoke_skill" {
            f.journal
                .bind_action(
                    &turn,
                    kinetra_core::InvocationId::from_u128((index / 2 + 1) as u128),
                )
                .await
                .expect("original action binding");
        }
        crate::brain_record_call::tool_result(
            &mut f.conversation,
            &mut f.journal,
            &format!("window_call_{index}"),
            &result.to_string(),
        )
        .await
        .expect("committed result");
    }
    f.journal
        .close(BrainJournalEnd::CallerReturned)
        .await
        .expect("close");
    f
}
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("original producer extent")
}
#[test]
fn state_window_actual_file_gate_retains_complete_sources_and_cumulative_budget() {
    run(async {
        let f = three_turns().await;
        let before = std::fs::read(f.directory.join("attempt-00-tool-result.json"))
            .expect("old complete State");
        let proof = history(&f).verify().expect("original source-linked window");
        assert_eq!(proof.admissions(), 4);
        assert_eq!(proof.reserved_tokens(), 40_000);
        assert_eq!(proof.confirmed_feedback(), 4);
        let records: Vec<_> = (0..4)
            .map(|i| {
                (
                    f.read(&format!("attempt-{i:02}-request.json")),
                    f.read(&format!("attempt-{i:02}-response.json")),
                    f.read(&format!("attempt-{i:02}-decision.json")),
                    f.read(&format!("attempt-{i:02}-tool-result.json")),
                    f.read(&format!("attempt-{i:02}-tool-result-decision.json")),
                )
            })
            .collect();
        let turns: Vec<_> = records
            .iter()
            .map(|(r, p, d, f, fd)| BrainContinuationTurn::new(r, p, d, Some((f, fd))))
            .collect();
        assert_eq!(
            BrainContinuationHistory::verify(&f.read("root.json"), &turns)
                .expect("full accepted source prefix")
                .budget()
                .reserved_tokens(),
            40_000
        );

        assert_eq!(
            before,
            std::fs::read(f.directory.join("attempt-00-tool-result.json"))
                .expect("unchanged State")
        );
        println!(
            "model_state_window actual_file_gate=true original_sources_complete=true latest_state_exact=true cumulative_reservation=40000 cold_reopened=true provider=none"
        );
    });
}
#[test]
fn state_window_closed_replay_rejects_resealed_wrong_selection_missing_profile_and_changed_source()
{
    run(async {
        let f = three_turns().await;
        for case in 0..4 {
            let name = if case == 2 {
                "root.json"
            } else {
                "attempt-03-request.json"
            };
            let original = f.read(name).payload().clone();
            super::history_tests::repair(&f, name, |frame| match case {
                0 => {
                    frame.payload["request"]["metadata"]["kinetra_state_window"]["retired_states"]
                        [0]["state_version"] = json!(999);
                }
                1 => {
                    frame.payload["request"]["metadata"]
                        .as_object_mut()
                        .expect("metadata")
                        .remove("kinetra_state_window");
                }
                2 => {
                    frame
                        .payload
                        .as_object_mut()
                        .expect("root")
                        .remove("message_window_profile");
                }
                _ => {
                    frame.payload["request"]["messages"][2]["content"][0]["text"] =
                        json!("changed source checkpoint");
                }
            });
            assert!(history(&f).verify().is_err(), "case {case}");
            super::history_tests::repair(&f, name, |frame| frame.payload = original);
            history(&f).verify().expect("restored original selection");
        }
        println!(
            "model_state_window_replay resealed_extent=true false_selection=refused missing_metadata=refused legacy_mixing=refused changed_checkpoint=refused provider=none"
        );
    });
}
fn original_messages(f: &Fixture) -> Vec<runifold::model::Message> {
    let mut messages = crate::brain::initial_messages(
        f.read("root.json").payload()["original_context"]
            .as_str()
            .expect("context"),
    );
    for index in 0..4 {
        let response: ModelResponse = serde_json::from_value(
            f.read(&format!("attempt-{index:02}-response.json"))
                .payload()
                .clone(),
        )
        .expect("native response");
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
            .expect("single call");
        messages.push(
            runifold::model::Message::new(runifold::model::Role::Assistant, response.content)
                .expect("native assistant"),
        );
        let result = f.read(&format!("attempt-{index:02}-tool-result.json"));
        messages.push(
            crate::brain::feedback_message(
                &call.id,
                &call.name,
                result.payload()["original_result"]
                    .as_str()
                    .expect("original result"),
                false,
            )
            .expect("native feedback"),
        );
    }
    messages
}
fn change_feedback(
    messages: &mut [runifold::model::Message],
    index: usize,
    operation: impl FnOnce(&mut serde_json::Value),
) {
    let ContentPart::ToolResult(result) = &mut messages[index].content[0] else {
        panic!("result")
    };
    let ContentPart::Text { text } = &mut result.content[0] else {
        panic!("text")
    };
    let mut value = serde_json::from_str(text).expect("original JSON");
    operation(&mut value);
    *text = serde_json::to_string(&value).expect("changed data");
}
#[test]
fn state_window_retains_unconsumed_domains_opaque_and_refuses_original_source_substitution() {
    run(async {
        let f = three_turns().await;
        let messages = original_messages(&f);
        let (expected, manifest) =
            crate::brain::window::project(&messages).expect("bounded original");
        assert_eq!(
            manifest["retired_states"]
                .as_array()
                .expect("entries")
                .len(),
            1
        );
        assert_eq!(
            &expected[expected.len() - 4..],
            &messages[messages.len() - 4..]
        );
        for case in 0..9 {
            let mut changed = messages.clone();
            apply_window_fault(&mut changed, case);
            let (projected, selected) =
                crate::brain::window::project(&changed).expect("retained original data");
            assert_eq!(
                serde_json::to_value(projected).expect("projected"),
                serde_json::to_value(&changed).expect("original"),
                "case {case}"
            );
            assert!(
                selected["retired_states"]
                    .as_array()
                    .expect("entries")
                    .is_empty()
            );
        }
        let (pending, selected) =
            crate::brain::window::project(&messages[..6]).expect("no superseding State");
        assert_eq!(pending.len(), 6);
        assert!(
            selected["retired_states"]
                .as_array()
                .expect("entries")
                .is_empty()
        );
        let root = f.read("root.json");
        let request: runifold::model::ModelRequest =
            serde_json::from_value(f.read("attempt-03-request.json").payload()["request"].clone())
                .expect("actual window request");
        let mut altered = messages[..8].to_vec();
        change_feedback(&mut altered, 3, |v| {
            v["bulk_reference"] = json!("changed complete original observation");
        });
        assert!(crate::brain::window::verify(&root, &request, &altered).is_err());
        println!(
            "model_state_window_boundaries pending_state=retained clock_kind_epoch_frame_preserved=true opaque_prefix=retained missing_or_invalid_metadata=retained changed_original_source=refused latest_native_exact=true provider=none"
        );
    });
}
#[test]
fn state_window_legacy_full_messages_are_read_only_and_mixed_new_profile_is_refused() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original end");
        super::history_tests::repair(&f, "root.json", |frame| {
            frame
                .payload
                .as_object_mut()
                .expect("root")
                .remove("message_window_profile");
        });
        for index in 0..2 {
            super::history_tests::repair(
                &f,
                &format!("attempt-{index:02}-request.json"),
                |frame| {
                    let mut request: runifold::model::ModelRequest =
                        serde_json::from_value(frame.payload["request"].clone())
                            .expect("complete original request");
                    request.metadata.remove("kinetra_state_window");
                    frame.payload["request"] =
                        serde_json::to_value(&request).expect("legacy full messages");
                    frame.payload["input_budget"] =
                        crate::brain::input_budget::request_record(&request)
                            .expect("same complete-request estimate rule");
                },
            );
        }
        assert_eq!(
            history(&f)
                .verify()
                .expect("original full-message legacy rule")
                .reserved_tokens(),
            20_000
        );
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] = crate::brain::window::profile();
        });
        assert!(history(&f).verify().is_err());
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"]["version"] = json!(99);
        });
        assert!(history(&f).verify().is_err());
        println!(
            "model_state_window_legacy complete_messages=true controlled_closed_sources=true original_budget=true mixed_profile=refused unknown_profile=refused provider=none"
        );
    });
}
#[test]
fn state_window_v1_original_guide_remains_replayable_without_repricing_sources() {
    run(async {
        let f = three_turns().await;
        let messages = original_messages(&f);
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] =
                json!({"version":1,"method":"consumed-superseded-state-v1"});
        });
        for index in 0..4 {
            super::history_tests::repair(
                &f,
                &format!("attempt-{index:02}-request.json"),
                |frame| {
                    let mut request: runifold::model::ModelRequest =
                        serde_json::from_value(frame.payload["request"].clone())
                            .expect("original request");
                    let (original, manifest) =
                        crate::brain::window::legacy_project(&messages[..2 + 2 * index])
                            .expect("exact legacy guide");
                    request.messages = original;
                    request
                        .metadata
                        .insert("kinetra_state_window".into(), manifest);
                    frame.payload["request"] =
                        serde_json::to_value(&request).expect("full legacy request");
                    frame.payload["input_budget"] =
                        crate::brain::input_budget::request_record(&request)
                            .expect("original complete legacy request estimate");
                },
            );
        }
        assert_eq!(
            history(&f)
                .verify()
                .expect("exact legacy window rule")
                .reserved_tokens(),
            40_000
        );
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] =
                json!({"version":2,"method":"consumed-superseded-state-v2"});
        });
        assert!(history(&f).verify().is_err());
        println!(
            "model_state_window_v1 original_complete_guide=true original_source_prefix=true original_reservation=true mixed_v2=refused provider=none"
        );
    });
}

fn apply_window_fault(changed: &mut [runifold::model::Message], case: usize) {
    match case {
        0 => change_feedback(changed, 7, |v| {
            v["observation"]["clock_kind"] = json!("External");
        }),
        1 => change_feedback(changed, 7, |v| {
            v["observation"]["clock_id"] = json!("foreign-clock");
        }),
        2 => change_feedback(changed, 7, |v| {
            v["observation"]["frame_id"] = json!("foreign-frame");
        }),
        3 => change_feedback(changed, 7, |v| {
            v["observation"]["evaluated_at_nanos"] = json!(10);
        }),
        4 => change_feedback(changed, 5, |v| {
            v["invocation_id"] = json!("wrong-invocation");
        }),
        6 => change_feedback(changed, 3, |v| {
            v["observation"]["robot_state"]["valid_until_nanos"] = json!(9);
        }),
        7 => change_feedback(changed, 3, |v| {
            v["observation"]["robot_state"]["version"] = json!(99);
        }),
        8 => change_feedback(changed, 3, |v| {
            v["observation"]["robot_state"]["source_id"] = serde_json::Value::Null;
        }),
        _ => changed[4]
            .content
            .push(ContentPart::Reasoning(ReasoningPart {
                text: None,
                signature: Some("opaque-original".into()),
                redacted: true,
                provider_data: vec![],
            })),
    }
}

fn assert_compact_window(request: &runifold::model::ModelRequest) {
    let manifest = &request.metadata["kinetra_state_window"];
    assert_eq!(
        manifest["retired_states"]
            .as_array()
            .expect("selection")
            .len(),
        1
    );
    assert_eq!(request.messages.len(), 7);
    let ContentPart::Text { text } = &request.messages[2].content[0] else {
        panic!("guide")
    };
    let guide: serde_json::Value = serde_json::from_str(text).expect("bounded explicit history");
    assert_eq!(
        guide["state_window"]["original_messages_sha256"],
        manifest["original_messages_sha256"]
    );
    assert!(manifest["retired_states"][0]["native_pair_sha256"].is_string());
    assert!(manifest["retired_states"][0]["invocation_id"].is_string());
    let expanded = expand_table(&guide["state_window"]);
    assert!(expanded[0].get("native_pair_sha256").is_none());
    assert_eq!(expanded[0]["original_observed_at_nanos"], 10);
    assert_eq!(expanded[0]["original_valid_until_nanos"], 60);
    assert_eq!(guide["execution_authority"], false);
}
fn expand_table(view: &serde_json::Value) -> Vec<serde_json::Value> {
    let columns = view["retired_state_columns"]
        .as_array()
        .expect("explicit columns");
    view["retired_states"]
        .as_array()
        .expect("bounded rows")
        .iter()
        .map(|row| {
            let row = row.as_array().expect("exact row");
            assert_eq!(row.len(), columns.len());
            let mut entry: serde_json::Map<String, serde_json::Value> = columns
                .iter()
                .zip(row)
                .map(|(key, value)| (key.as_str().expect("column").to_owned(), value.clone()))
                .collect();
            let clock = entry
                .remove("clock_ref")
                .expect("clock index")
                .as_u64()
                .expect("finite clock");
            let frame = entry
                .remove("frame_ref")
                .expect("frame index")
                .as_u64()
                .expect("finite frame");
            let clock = &view["original_clocks"][usize::try_from(clock).expect("small index")];
            entry.insert("original_clock".into(), clock["clock_id"].clone());
            entry.insert("clock_kind".into(), clock["clock_kind"].clone());
            entry.insert(
                "frame".into(),
                view["original_frames"][usize::try_from(frame).expect("small index")].clone(),
            );
            serde_json::Value::Object(entry)
        })
        .collect()
}
#[test]
fn state_window_table_preserves_all_scalars_and_does_not_alias_clock_kind_or_frame() {
    run(async {
        let f = three_turns().await;
        let mut messages = original_messages(&f)[..2].to_vec();
        for n in 1..=6 {
            let mut observation = state(n, n, n * 10);
            if matches!(n, 3 | 4) {
                observation["observation"]["clock_kind"] = json!("External");
                observation["observation"]["frame_id"] = json!("other-original-frame");
            }
            append_native(
                &mut messages,
                "read_state",
                json!({"query":"world_scene"}),
                &observation,
            );
            if n < 6 {
                let mut args = action();
                for key in ["context_id", "state_version", "scene_revision"] {
                    args[key] = observation[key].clone();
                }
                append_native(
                    &mut messages,
                    "invoke_skill",
                    args,
                    &json!({"invocation_id":format!("{n:032x}"),"verified":n!=3}),
                );
            }
        }
        let (table, full) = crate::brain::window::project(&messages).expect("bounded table");
        let (objects, compact) =
            crate::brain::window::compact_project(&messages).expect("original v2 representation");
        let decode = |m: &runifold::model::Message| {
            let ContentPart::Text { text } = &m.content[0] else {
                panic!("explicit guide")
            };
            serde_json::from_str::<serde_json::Value>(text).expect("complete guide")
        };
        let table_guide = decode(&table[2]);
        let objects_guide = decode(&objects[2]);
        assert_eq!(
            expand_table(&table_guide["state_window"]),
            objects_guide["state_window"]["retired_states"]
                .as_array()
                .expect("v2 scalars")
                .clone()
        );
        assert_eq!(full["retired_states"], compact["retired_states"]);
        assert_eq!(
            full["original_messages_sha256"],
            compact["original_messages_sha256"]
        );
        assert_eq!(
            full["retired_states"].as_array().expect("selected").len(),
            3
        );
        assert_eq!(
            table_guide["state_window"]["original_clocks"]
                .as_array()
                .expect("typed clocks")
                .len(),
            2
        );
        assert_eq!(
            table_guide["state_window"]["original_frames"]
                .as_array()
                .expect("frames")
                .len(),
            2
        );
        assert_eq!(&table[table.len() - 2..], &messages[messages.len() - 2..]);
        assert!(
            serde_json::to_vec(&table_guide).expect("table bytes").len()
                < serde_json::to_vec(&objects_guide)
                    .expect("object bytes")
                    .len()
        );
        assert_eq!(native_actions(&messages[2..]), native_actions(&table[3..]));
        println!(
            "model_state_window_table full_historical_scalars=true clock_kind_frame_exact=true repeated_domains_shared=true full_source_manifest_exact=true latest_state_native=true actions_retained=true provider=none"
        );
    });
}
fn native_actions(messages: &[runifold::model::Message]) -> Vec<&[runifold::model::Message]> {
    messages
        .chunks_exact(2)
        .filter(|pair| {
            pair[0].content.iter().any(
                |part| matches!(part, ContentPart::ToolCall(call) if call.name=="invoke_skill"),
            )
        })
        .collect()
}
fn append_native(
    messages: &mut Vec<runifold::model::Message>,
    kind: &str,
    args: serde_json::Value,
    result: &serde_json::Value,
) {
    let response = response(messages.len(), kind, args);
    let ContentPart::ToolCall(call) = &response.content[0] else {
        panic!("single call")
    };
    let feedback = crate::brain::feedback_message(&call.id, kind, &result.to_string(), false)
        .expect("exact feedback");
    messages.push(
        runifold::model::Message::new(runifold::model::Role::Assistant, response.content)
            .expect("native assistant"),
    );
    messages.push(feedback);
}
#[test]
fn state_window_table_replay_refuses_resealed_columns_domains_rows_and_profile_substitution() {
    run(async {
        let f = three_turns().await;
        let original = f.read("attempt-03-request.json").payload().clone();
        for case in 0..8 {
            super::history_tests::repair(&f, "attempt-03-request.json", |frame| {
                let mut request: runifold::model::ModelRequest =
                    serde_json::from_value(frame.payload["request"].clone())
                        .expect("original request");
                let ContentPart::Text { text } = &mut request.messages[2].content[0] else {
                    panic!("exact guide")
                };
                let mut guide: serde_json::Value = serde_json::from_str(text).expect("table guide");
                change_table(&mut guide["state_window"], case);
                *text = serde_json::to_string(&guide).expect("changed source claim");
                frame.payload["request"] =
                    serde_json::to_value(&request).expect("resealed complete request");
                frame.payload["input_budget"] =
                    crate::brain::input_budget::request_record(&request)
                        .expect("consistent estimate cannot mask window fault");
            });
            let changed = history(&f);
            assert!(changed.verify().is_err(), "case {case}");
            let request = serde_json::from_value(
                f.read("attempt-03-request.json").payload()["request"].clone(),
            )
            .expect("request");
            assert!(
                crate::brain::window::verify(
                    &f.read("root.json"),
                    &request,
                    &original_messages(&f)[..8]
                )
                .is_err()
            );
            super::history_tests::repair(&f, "attempt-03-request.json", |frame| {
                frame.payload = original.clone();
            });
            history(&f).verify().expect("restored exact table");
        }
        println!(
            "model_state_window_table_replay resealed_extent=true estimate_consistent=true changed_columns=refused changed_clock_kind=refused changed_frame=refused extra_rows=refused omitted_expiry=refused mixed_profile=refused provider=none"
        );
    });
}
fn change_table(view: &mut serde_json::Value, case: usize) {
    match case {
        0 => view["retired_states"][0][5] = json!(99),
        1 => view["retired_state_columns"]
            .as_array_mut()
            .expect("columns")
            .swap(5, 6),
        2 => view["original_clocks"][0]["clock_kind"] = json!("External"),
        3 => view["original_frames"][0] = json!("foreign-frame"),
        4 => {
            let row = view["retired_states"][0].clone();
            view["retired_states"]
                .as_array_mut()
                .expect("rows")
                .push(row);
        }
        5 => {
            view["retired_state_columns"]
                .as_array_mut()
                .expect("columns")
                .pop();
            view["retired_states"][0].as_array_mut().expect("row").pop();
        }
        6 => view["retired_states"][0][8] = json!(99),
        _ => view["profile"] = json!({"version":2,"method":"consumed-superseded-state-v2"}),
    }
}
#[test]
fn state_window_v2_original_compact_guide_replays_without_repricing_or_v3_mixing() {
    run(async {
        let f = three_turns().await;
        let messages = original_messages(&f);
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] =
                json!({"version":2,"method":"consumed-superseded-state-v2"});
        });
        for index in 0..4 {
            super::history_tests::repair(
                &f,
                &format!("attempt-{index:02}-request.json"),
                |frame| {
                    let mut request: runifold::model::ModelRequest =
                        serde_json::from_value(frame.payload["request"].clone())
                            .expect("original request");
                    let (original, manifest) =
                        crate::brain::window::compact_project(&messages[..2 + 2 * index])
                            .expect("original v2 guide");
                    request.messages = original;
                    request
                        .metadata
                        .insert("kinetra_state_window".into(), manifest);
                    frame.payload["request"] =
                        serde_json::to_value(&request).expect("full v2 request");
                    frame.payload["input_budget"] =
                        crate::brain::input_budget::request_record(&request)
                            .expect("original v2 input estimate");
                },
            );
        }
        let proof = history(&f).verify().expect("exact original v2 sources");
        assert_eq!(proof.reserved_tokens(), 40_000);
        assert_eq!(proof.confirmed_feedback(), 4);
        super::history_tests::repair(&f, "root.json", |frame| {
            frame.payload["message_window_profile"] = crate::brain::window::profile();
        });
        assert!(history(&f).verify().is_err());
        println!(
            "model_state_window_v2 original_compact_guide=true original_source_prefix=true original_reservation=true mixed_v3=refused provider=none"
        );
    });
}

#[path = "brain_memory_window_tests.rs"]
mod memory_tests;
