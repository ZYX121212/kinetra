//! Real record gates with controlled model responses; no provider/hardware claim.
use super::*;
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("original closed sources")
}
pub(super) fn repair(
    f: &Fixture,
    name: &str,
    change: impl FnOnce(&mut crate::brain_record_store::Frame),
) {
    let replaced = changed_record(f, name, change);
    std::fs::write(
        f.directory.join(name),
        crate::brain_record_store::encode(&replaced.0).expect("canonical replacement"),
    )
    .expect("source replacement");
    let entry = serde_json::to_value(
        crate::brain_record_close::Entry::from_frame(&replaced.0).expect("new digest"),
    )
    .expect("entry");
    let mut close: crate::brain_record_store::Frame = serde_json::from_slice(
        &std::fs::read(f.directory.join("close.json")).expect("original close"),
    )
    .expect("close frame");
    let entries = close.payload["records"].as_array_mut().expect("members");
    let original = entries
        .iter_mut()
        .find(|e| e["kind"] == entry["kind"] && e["attempt"] == entry["attempt"])
        .expect("original member");
    *original = entry;
    std::fs::write(
        f.directory.join("close.json"),
        crate::brain_record_store::encode(&close).expect("recomputed close"),
    )
    .expect("close replacement");
}
#[test]
fn closed_model_reader_reopens_original_scope_and_checks_all_messages_and_budgets_without_writes() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original end");
        let before = std::fs::read(f.directory.join("close.json")).expect("original bytes");
        let source = history(&f);
        let evidence = source.verify().expect("original complete model accounting");
        assert_eq!(
            (
                evidence.admissions(),
                evidence.accepted_decisions(),
                evidence.confirmed_feedback()
            ),
            (2, 2, 2)
        );
        assert_eq!(evidence.reported_tokens(), 24);
        assert!(evidence.original_tools_recorded());
        assert_eq!(evidence.closure().tail(), BrainJournalTail::Ready);
        assert_eq!(source.objects().len(), 11);
        assert_eq!(
            before,
            std::fs::read(f.directory.join("close.json")).expect("read only")
        );
        assert_eq!(f.conversation.usage().turns, 2, "no fresh model admission");
    });
}
#[test]
fn closed_model_history_keeps_rejected_proposal_error_feedback_and_opaque_response_continuation() {
    run(async {
        let mut f = Fixture::new().await;
        for index in 0..2 {
            let mut response = Fixture::response(&format!("correction_{index}"));
            let ContentPart::ToolCall(call) = &mut response.content[0] else {
                panic!("tool")
            };
            call.id = format!("correction_call_{index}");
            if index == 0 {
                call.arguments = json!({"query":"invalid"});
                call.raw_arguments = Some(call.arguments.to_string());
            }
            let turn = crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move { Ok(response) },
            )
            .await
            .expect("original proposal");
            assert_eq!(
                matches!(
                    turn.tool_call().expect("call").arguments(),
                    ToolArguments::RejectedProposal
                ),
                index == 0
            );
            f.conversation
                .submit_tool_result_recorded(
                    &mut f.journal,
                    &format!("correction_call_{index}"),
                    "original correction or observation",
                )
                .await
                .expect("original feedback");
        }
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("end");
        assert_eq!(
            history(&f)
                .verify()
                .expect("original correction preserves is_error")
                .confirmed_feedback(),
            2
        );
        let mut f = Fixture::new().await;
        let mut response = Fixture::response("opaque_history");
        response.content.push(ContentPart::Reasoning(ReasoningPart {
            text: None,
            signature: Some("original-opaque-signature".into()),
            redacted: true,
            provider_data: vec![],
        }));
        crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("opaque original response");
        f.conversation
            .submit_tool_result_recorded(&mut f.journal, "call_fixture", "observed")
            .await
            .expect("feedback");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("end");
        assert_eq!(
            history(&f)
                .verify()
                .expect("opaque parts preserved")
                .accepted_decisions(),
            1
        );
        repair(&f, "attempt-00-response.json", |frame| {
            frame.payload["content"][1]["text"] = json!("");
        });
        assert!(
            history(&f).verify().is_err(),
            "plain reasoning field is forbidden even when empty"
        );
    });
}
#[test]
fn closed_model_reader_requires_each_declared_source_and_independently_selected_root() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("end");
        let root = changed_record(&f, "root.json", |frame| {
            frame.payload["original_context"] = json!("foreign context");
        });
        assert!(
            BrainClosedHistory::read_from(
                &root,
                &f.read("close.json"),
                &f.directory,
                f.scope,
                f.clock
            )
            .is_err()
        );
        std::fs::remove_file(f.directory.join("attempt-00-tool-result.json"))
            .expect("missing member");
        assert!(
            BrainClosedHistory::read_from(
                &f.read("root.json"),
                &f.read("close.json"),
                &f.directory,
                f.scope,
                f.clock
            )
            .is_err()
        );
    });
}
#[test]
fn repaired_close_does_not_hide_changed_messages_reset_budget_or_renewed_tool_snapshot() {
    run(async {
        for field in ["message", "budget", "tools"] {
            let mut f = super::budget_tests::two_turns().await;
            f.journal
                .close(BrainJournalEnd::CallerReturned)
                .await
                .expect("end");
            repair(&f, "attempt-01-request.json", |frame| match field {
                "message" => {
                    frame.payload["request"]["messages"][1]["content"][0]["text"] =
                        json!("different original context");
                }
                "budget" => {
                    frame.payload["admission_tokens"] = json!(0);
                }
                _ => {
                    frame.payload["original_tools"] = json!([]);
                }
            });
            let source = history(&f);
            assert!(
                source.verify().is_err(),
                "original source closure alone cannot establish {field}"
            );
        }
    });
}
#[test]
fn closed_model_failure_and_actual_dropped_invocation_keep_admission_without_invented_response() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        let before = f.conversation.usage().tokens;
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                Err(ModelError::local(
                    ModelErrorKind::Transport,
                    "do not persist",
                ))
            })
            .await
            .is_err()
        );
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("failed end");
        let evidence = history(&f)
            .verify()
            .expect("original failed final admission");
        assert_eq!(
            (evidence.admissions(), evidence.accepted_decisions()),
            (3, 2)
        );
        assert!(evidence.reserved_tokens() > before);
        assert_eq!(evidence.closure().tail(), BrainJournalTail::ProviderFailed);
        let mut f = Fixture::new().await;
        let entered = std::cell::Cell::new(false);
        tokio::select! {
            r=crate::brain_record_call::respond(&mut f.conversation,&mut f.journal,|_,_|{entered.set(true);std::future::pending::<Result<ModelResponse,ModelError>>()})=>panic!("pending: {r:?}"),
            ()=async {while !entered.get(){tokio::task::yield_now().await;}}=>{}
        }
        f.journal
            .close(BrainJournalEnd::Interrupted)
            .await
            .expect("interrupted end");
        let evidence = history(&f).verify().expect("pending original admission");
        assert_eq!(
            (evidence.admissions(), evidence.accepted_decisions()),
            (1, 0)
        );
        assert_eq!(evidence.closure().tail(), BrainJournalTail::PendingProvider);
    });
}
#[test]
fn closed_model_legacy_tool_snapshot_is_unknown_and_missing_original_check_never_verifies() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("end");
        for name in ["attempt-00-request.json", "attempt-01-request.json"] {
            repair(&f, name, |frame| {
                frame
                    .payload
                    .as_object_mut()
                    .expect("payload")
                    .remove("original_tools");
            });
        }
        assert!(
            !history(&f)
                .verify()
                .expect("legacy successful offered tools")
                .original_tools_recorded()
        );
        repair(&f, "attempt-01-request.json", |frame| {
            frame.checked_nanos = None;
        });
        assert!(history(&f).verify().is_err());
    });
}

#[test]
fn recorded_memory_tool_and_exact_feedback_survive_original_continuation_and_cold_close() {
    run(async {
        let mut f = Fixture::with_tools(&[ToolKind::ReadMemory, ToolKind::ReadState]).await;
        let feedback = r#"{"historical_record":true,"execution_authority":false,"fresh_state_required":true,"memory_query":{"health":"Rejected","reason":"Expired"}}"#;
        for index in 0..2 {
            let mut response = Fixture::response(&format!("memory-response-{index}"));
            if let ContentPart::ToolCall(call) = &mut response.content[0] {
                call.id = format!("memory-call-{index}");
                if index == 0 {
                    call.name = "read_memory".into();
                    call.arguments = json!({"query":"历史  轨迹"});
                    call.raw_arguments = Some(call.arguments.to_string());
                }
            }
            f.conversation
                .offer_tools(if index == 0 {
                    &[ToolKind::ReadMemory]
                } else {
                    &[ToolKind::ReadState]
                })
                .expect("bounded offer");
            let turn = crate::brain_record_call::respond(&mut f.conversation,&mut f.journal,move |request,_| async move {
                if index==1 { assert!(request.messages.iter().flat_map(|m|&m.content).any(|part|matches!(part,ContentPart::ToolResult(r) if r.content.iter().any(|p|matches!(p,ContentPart::Text{text} if text==feedback))))); }
                Ok(response)
            }).await.expect("recorded normalized fixture");
            f.conversation
                .submit_tool_result_recorded(
                    &mut f.journal,
                    turn.tool_call().expect("call").call_id(),
                    if index == 0 {
                        feedback
                    } else {
                        "original fresh state fixture"
                    },
                )
                .await
                .expect("recorded feedback");
        }
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        let evidence = history(&f)
            .verify()
            .expect("exact tool/continuation history");
        assert!(evidence.original_tools_recorded());
        assert_eq!(evidence.confirmed_feedback(), 2);
        assert_eq!(
            f.read("attempt-00-tool-result.json").payload()["original_result"],
            feedback
        );
        println!(
            "model_memory_recording normalized_fixture=true exact_terms=true original_feedback=true cold_history_verified=true provider=none"
        );
    });
}

/// Resealed hostile fixtures remain internally consistent before independent source checks.
pub(super) fn refresh_unretired_window(frame: &mut crate::brain_record_store::Frame) {
    let mut request: runifold::model::ModelRequest =
        serde_json::from_value(frame.payload["request"].clone()).expect("original request");
    assert!(
        request.metadata["kinetra_state_window"]["retired_states"]
            .as_array()
            .expect("explicit window")
            .is_empty()
    );
    let original_messages = request.messages.clone();
    crate::brain::window::attach(&mut request, &original_messages)
        .expect("internally consistent resealed representation");
    frame.payload["request"] = serde_json::to_value(&request).expect("complete request");
}

/// Hostile fixtures reproject actual original source messages, never already linked references.
pub(super) fn refresh_window_from_journal(
    f: &Fixture,
    frame: &mut crate::brain_record_store::Frame,
) {
    let root = f.read("root.json");
    let mut messages = crate::brain::initial_messages(
        root.payload()["original_context"]
            .as_str()
            .expect("original context"),
    );
    for index in 0..frame.attempt {
        let response: ModelResponse = serde_json::from_value(
            f.read(&format!("attempt-{index:02}-response.json"))
                .payload()
                .clone(),
        )
        .expect("original response");
        let call = response
            .content
            .iter()
            .find_map(|part| match part {
                ContentPart::ToolCall(call) => Some(call.clone()),
                _ => None,
            })
            .expect("original single call");
        messages.push(
            runifold::model::Message::new(runifold::model::Role::Assistant, response.content)
                .expect("original native response"),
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
            .expect("native source feedback"),
        );
    }
    let mut request: runifold::model::ModelRequest =
        serde_json::from_value(frame.payload["request"].clone()).expect("original request");
    crate::brain::window::attach(&mut request, &messages)
        .expect("internally consistent original projection");
    frame.payload["request"] = serde_json::to_value(&request).expect("resealed request");
    frame.payload["input_budget"] = crate::brain::input_budget::request_record(&request)
        .expect("original complete request estimate");
}
