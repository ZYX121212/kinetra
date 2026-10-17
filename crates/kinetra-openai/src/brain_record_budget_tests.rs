//! Original producer checks; controlled responses are not real provider evidence.
use super::*;
pub(super) async fn two_turns() -> Fixture {
    let mut f = Fixture::new().await;
    for index in 0..2 {
        let mut response = Fixture::response(&format!("response_budget_{index}"));
        let ContentPart::ToolCall(call) = &mut response.content[0] else {
            panic!("call")
        };
        call.id = format!("call_budget_{index}");
        response.usage.input_tokens = 5;
        response.usage.output_tokens = 7;
        crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("original controlled response");
        crate::brain_record_call::tool_result(
            &mut f.conversation,
            &mut f.journal,
            &format!("call_budget_{index}"),
            "{\"observed\":true}",
        )
        .await
        .expect("original continuation");
    }
    f
}
#[test]
fn original_budget_prefix_preserves_actual_checks_reservations_reported_usage_and_legacy_unknown() {
    run(async {
        let f = two_turns().await;
        let root = f.read("root.json");
        let r0 = f.read("attempt-00-request.json");
        let p0 = f.read("attempt-00-response.json");
        let d0 = f.read("attempt-00-decision.json");
        let r1 = f.read("attempt-01-request.json");
        let p1 = f.read("attempt-01-response.json");
        let d1 = f.read("attempt-01-decision.json");
        let turns = [
            BrainBudgetTurn::new(&r0, &p0, &d0),
            BrainBudgetTurn::new(&r1, &p1, &d1),
        ];
        let history = BrainBudgetHistory::verify(&root, &turns).expect("actual original prefix");
        assert_eq!(history.attempts(), 2);
        assert_eq!(history.tool_calls(), 2);
        assert_eq!(history.reported_tokens(), 24);
        assert_eq!(
            Some(history.reserved_tokens()),
            r1.payload()["admission_tokens"].as_u64()
        );
        assert!(r0.checked_nanos().expect("begin") <= r0.recorded_nanos());
        assert!(d0.checked_nanos().expect("decision") >= p0.recorded_nanos());
        assert!(
            f.read("attempt-01-tool-result-decision.json")
                .checked_nanos()
                .is_some()
        );
        let legacy = changed_record(&f, "attempt-00-request.json", |frame| {
            frame.checked_nanos = None;
        });
        assert!(
            legacy.checked_nanos().is_none(),
            "legacy original bytes remain readable without invented check time"
        );
        assert!(
            BrainBudgetHistory::verify(&root, &[BrainBudgetTurn::new(&legacy, &p0, &d0)]).is_err()
        );
        assert_eq!(
            f.journal.attempts(),
            2,
            "no provider, clock renewal or ledger restoration"
        );
    });
}
#[test]
fn original_budget_prefix_refuses_missing_earlier_turn_renewed_limit_reset_counters_and_expiry() {
    run(async {
        let f = two_turns().await;
        let root = f.read("root.json");
        let r0 = f.read("attempt-00-request.json");
        let p0 = f.read("attempt-00-response.json");
        let d0 = f.read("attempt-00-decision.json");
        let r1 = f.read("attempt-01-request.json");
        let p1 = f.read("attempt-01-response.json");
        let d1 = f.read("attempt-01-decision.json");
        assert!(BrainBudgetHistory::verify(&root, &[]).is_err());
        assert!(BrainBudgetHistory::verify(&root, &[BrainBudgetTurn::new(&r1, &p1, &d1)]).is_err());
        for field in [
            "maximum_tokens",
            "admission_turns",
            "admission_tokens",
            "admission_tool_calls",
        ] {
            let changed = changed_record(&f, "attempt-01-request.json", |frame| {
                frame.payload[field] = json!(0);
            });
            assert!(
                BrainBudgetHistory::verify(
                    &root,
                    &[
                        BrainBudgetTurn::new(&r0, &p0, &d0),
                        BrainBudgetTurn::new(&changed, &p1, &d1)
                    ]
                )
                .is_err(),
                "{field}"
            );
        }
        let renewed = changed_record(&f, "attempt-01-request.json", |frame| {
            frame.payload["maximum_tokens"] = json!(MAX_TOTAL_TOKENS * 2);
        });
        assert!(
            BrainBudgetHistory::verify(
                &root,
                &[
                    BrainBudgetTurn::new(&r0, &p0, &d0),
                    BrainBudgetTurn::new(&renewed, &p1, &d1)
                ]
            )
            .is_err()
        );
        let expired = changed_record(&f, "root.json", |frame| {
            frame.payload["deadline_nanos"] = json!(r0.checked_nanos().expect("begin"));
        });
        assert!(
            BrainBudgetHistory::verify(&expired, &[BrainBudgetTurn::new(&r0, &p0, &d0)]).is_err()
        );
        for output in [MAX_OUTPUT_TOKENS + 1, u64::MAX] {
            let excessive = changed_record(&f, "attempt-00-response.json", |frame| {
                frame.payload["usage"]["output_tokens"] = json!(output);
            });
            assert!(
                BrainBudgetHistory::verify(&root, &[BrainBudgetTurn::new(&r0, &excessive, &d0)])
                    .is_err()
            );
        }
        let missing = changed_record(&f, "attempt-00-decision.json", |frame| {
            frame.checked_nanos = None;
        });
        assert!(
            BrainBudgetHistory::verify(&root, &[BrainBudgetTurn::new(&r0, &p0, &missing)]).is_err()
        );
    });
}
#[test]
fn original_messages_require_root_context_and_each_accepted_feedback_without_replacement() {
    run(async {
        let f = two_turns().await;
        let root = f.read("root.json");
        let r0 = f.read("attempt-00-request.json");
        let p0 = f.read("attempt-00-response.json");
        let d0 = f.read("attempt-00-decision.json");
        let f0 = f.read("attempt-00-tool-result.json");
        let fd0 = f.read("attempt-00-tool-result-decision.json");
        let r1 = f.read("attempt-01-request.json");
        let p1 = f.read("attempt-01-response.json");
        let d1 = f.read("attempt-01-decision.json");
        let f1 = f.read("attempt-01-tool-result.json");
        let fd1 = f.read("attempt-01-tool-result-decision.json");
        let first = BrainContinuationTurn::new(&r0, &p0, &d0, Some((&f0, &fd0)));
        let last = BrainContinuationTurn::new(&r1, &p1, &d1, Some((&f1, &fd1)));
        BrainContinuationHistory::verify(&root, &[first, last]).expect("original messages");
        let changed_request = changed_record(&f, "attempt-01-request.json", |frame| {
            let original =
                serde_json::to_string(&frame.payload["request"]).expect("original request");
            assert!(original.contains("observed"));
            frame.payload["request"] =
                serde_json::from_str(&original.replace("observed", "tampered"))
                    .expect("same size substituted request");
        });
        assert!(
            BrainBudgetHistory::verify(
                &root,
                &[
                    BrainBudgetTurn::new(&r0, &p0, &d0),
                    BrainBudgetTurn::new(&changed_request, &p1, &d1)
                ]
            )
            .is_ok(),
            "unchanged reservation alone cannot detect message replacement"
        );
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[
                    first,
                    BrainContinuationTurn::new(&changed_request, &p1, &d1, Some((&f1, &fd1)))
                ]
            )
            .is_err()
        );
        let changed = changed_record(&f, "root.json", |frame| {
            frame.payload["original_context"] = json!("new context");
        });
        assert!(BrainContinuationHistory::verify(&changed, &[first, last]).is_err());
        let changed = changed_record(&f, "attempt-00-tool-result.json", |frame| {
            frame.payload["original_result"] = json!("replacement feedback");
        });
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[
                    BrainContinuationTurn::new(&r0, &p0, &d0, Some((&changed, &fd0))),
                    last
                ]
            )
            .is_err()
        );
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[BrainContinuationTurn::new(&r0, &p0, &d0, None), last]
            )
            .is_err()
        );
        let changed = changed_record(&f, "attempt-00-tool-result-decision.json", |frame| {
            frame.checked_nanos = None;
        });
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[
                    BrainContinuationTurn::new(&r0, &p0, &d0, Some((&f0, &changed))),
                    last
                ]
            )
            .is_err()
        );
        let changed = changed_record(&f, "attempt-00-tool-result.json", |frame| {
            frame.session = "00000000000000000000000000000099".into();
        });
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[
                    BrainContinuationTurn::new(&r0, &p0, &d0, Some((&changed, &fd0))),
                    last
                ]
            )
            .is_err()
        );
    });
}
#[test]
fn original_message_terminal_response_needs_no_feedback_and_rejects_invented_feedback() {
    run(async {
        let mut f = Fixture::new().await;
        let mut response = Fixture::response("terminal_original");
        response.content = vec![ContentPart::text("observations retained")];
        response.finish_reason = runifold::model::FinishReason::Stop;
        crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("original terminal response");
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        let response = f.read("attempt-00-response.json");
        let decision = f.read("attempt-00-decision.json");
        assert_eq!(
            BrainContinuationHistory::verify(
                &root,
                &[BrainContinuationTurn::new(
                    &request, &response, &decision, None
                )]
            )
            .expect("terminal prefix")
            .budget()
            .tool_calls(),
            0
        );
        assert!(
            BrainContinuationHistory::verify(
                &root,
                &[BrainContinuationTurn::new(
                    &request,
                    &response,
                    &decision,
                    Some((&request, &decision))
                )]
            )
            .is_err()
        );
        assert!(BrainContinuationHistory::verify(&root, &[]).is_err());
        let repeated = vec![
            BrainContinuationTurn::new(&request, &response, &decision, None);
            crate::MAX_MODEL_ATTEMPTS + 1
        ];
        assert!(BrainContinuationHistory::verify(&root, &repeated).is_err());
    });
}

#[test]
fn independently_reopened_budget_refuses_excess_single_input_without_changing_original_records() {
    run(async {
        let f = two_turns().await;
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        let decision = f.read("attempt-00-decision.json");
        let before =
            std::fs::read(f.directory.join("attempt-00-response.json")).expect("original bytes");
        for input in [MAX_INPUT_TOKENS, MAX_INPUT_TOKENS + 1, u64::MAX] {
            let altered = changed_record(&f, "attempt-00-response.json", |frame| {
                frame.payload["usage"]["input_tokens"] = json!(input);
            });
            let verified = BrainBudgetHistory::verify(
                &root,
                &[BrainBudgetTurn::new(&request, &altered, &decision)],
            );
            if input == MAX_INPUT_TOKENS {
                assert_eq!(
                    verified
                        .expect("inclusive original reported-input bound")
                        .reported_tokens(),
                    input + 7
                );
            } else {
                assert!(verified.is_err());
            }
        }
        assert_eq!(
            std::fs::read(f.directory.join("attempt-00-response.json")).expect("old bytes"),
            before
        );
        println!(
            "model_input_budget independent_record_replay=true input_limit=8000 inclusive_boundary=true excessive_input=refused overflow=refused original_bytes_unchanged=true provider=none"
        );
    });
}

#[test]
fn actual_record_gate_retains_over_window_response_and_refuses_proposal_without_budget_reset() {
    run(async {
        let mut f = Fixture::new().await;
        let response = {
            let mut r = Fixture::response("response_over_input");
            r.usage.input_tokens = MAX_INPUT_TOKENS + 1;
            r
        };
        let result = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await;
        assert!(matches!(result, Err(OpenAiError::Capacity)));
        let original = f.conversation.usage();
        assert_eq!(original.turns, 1);
        assert_eq!(original.tool_calls, 0);
        assert_eq!(
            f.read("attempt-00-response.json").payload()["usage"]["input_tokens"],
            MAX_INPUT_TOKENS + 1
        );
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["accepted"],
            false
        );
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["rejection"],
            "capacity"
        );
        assert!(matches!(
            f.conversation.begin(),
            Err(OpenAiError::UncertainResponse)
        ));
        assert_eq!(f.conversation.usage(), original);
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("original closed rejected history");
        let closed = BrainClosedHistory::read_from(
            &f.read("root.json"),
            &f.read("close.json"),
            &f.directory,
            f.scope,
            f.clock,
        )
        .expect("independent original close");
        assert_eq!(
            closed
                .verify()
                .expect("original accounting")
                .accepted_decisions(),
            0
        );
        println!(
            "model_input_budget_record actual_file_gate=true original_response_retained=true capacity_decision=true proposal_released=false attempts=1 tool_calls=0 original_budget_retained=true closed_reopened=true provider=none"
        );
    });
}
