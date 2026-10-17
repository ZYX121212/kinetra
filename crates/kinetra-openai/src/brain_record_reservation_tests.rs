//! Actual admission/file gates with controlled responses, not provider evidence.
use super::*;
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("independently reopened complete originals")
}
#[test]
fn token_limit_reservations_keep_complete_large_requests_and_refuse_eleventh_before_invocation() {
    run(async {
        let context = "original_context ".repeat(750);
        let mut f = Fixture::with_context(&[ToolKind::ReadState], None, None, &context).await;
        for index in 0..10 {
            let call_id = format!("call_token_limit_{index}");
            let mut response = Fixture::response(&format!("response_token_limit_{index}"));
            let ContentPart::ToolCall(call) = &mut response.content[0] else {
                panic!("call")
            };
            call.id.clone_from(&call_id);
            response.usage.input_tokens = 8000;
            response.usage.output_tokens = 2000;
            let original_context = context.clone();
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |request, _| async move {
                    assert!(serde_json::to_vec(&request).expect("complete bytes").len() > 12_000);
                    assert!(request.messages.iter().any(|m| {
                        m.content.iter().any(
                            |c| matches!(c, ContentPart::Text{text} if text==&original_context),
                        )
                    }));
                    Ok(response)
                },
            )
            .await
            .expect("within unchanged original total");
            crate::brain_record_call::tool_result(
                &mut f.conversation,
                &mut f.journal,
                &call_id,
                "{\"original_feedback\":true}",
            )
            .await
            .expect("original feedback");
            assert_eq!(f.conversation.usage().tokens, (index + 1) * 10_000);
        }
        let before = f.conversation.usage();
        let result =
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("eleventh invocation must not reach provider")
            })
            .await;
        assert!(matches!(result, Err(OpenAiError::Capacity)));
        assert_eq!(f.conversation.usage(), before);
        assert!(!f.directory.join("attempt-10-request.json").exists());
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("original explicit failure");
        let evidence = history(&f).verify().expect("complete original history");
        assert_eq!(evidence.admissions(), 10);
        assert_eq!(evidence.reserved_tokens(), 100_000);
        assert_eq!(evidence.reported_tokens(), 100_000);
        assert_eq!(evidence.confirmed_feedback(), 10);
        println!(
            "model_token_reservation actual_file_gate=true full_large_requests=true original_total=100000 admissions=10 reported_boundary=100000 eleventh_before_provider=refused counter_unchanged=true closed_reopened=true provider=none"
        );
    });
}
#[test]
fn token_reservation_profile_and_request_counter_are_recomputed_after_resealing_full_history() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        assert_eq!(
            history(&f).verify().expect("original").reserved_tokens(),
            20_000
        );
        for (field, value) in [
            ("version", json!(2)),
            ("method", json!("estimate-based")),
            ("max_reported_input_tokens", json!(8001)),
            ("max_output_tokens", json!(2001)),
            ("reserved_tokens_per_admission", json!(9999)),
        ] {
            let original = f.read("root.json").payload()["reservation_profile"].clone();
            super::history_tests::repair(&f, "root.json", |frame| {
                frame.payload["reservation_profile"][field] = value;
            });
            assert!(history(&f).verify().is_err());
            super::history_tests::repair(&f, "root.json", |frame| {
                frame.payload["reservation_profile"] = original;
            });
        }
        for field in ["reservation", "admission_tokens"] {
            let original = f.read("attempt-01-request.json").payload()[field].clone();
            super::history_tests::repair(&f, "attempt-01-request.json", |frame| {
                frame
                    .payload
                    .as_object_mut()
                    .expect("request")
                    .remove(field);
            });
            assert!(history(&f).verify().is_err());
            super::history_tests::repair(&f, "attempt-01-request.json", |frame| {
                frame.payload[field] = original;
            });
        }
        super::history_tests::repair(&f, "attempt-01-request.json", |frame| {
            frame.payload["reservation"]["tokens"] = json!(1);
            frame.payload["admission_tokens"] = json!(10_001);
        });
        assert!(
            history(&f).verify().is_err(),
            "resealed extent does not prove false counters"
        );
        println!(
            "model_token_reservation_replay full_closed_sources=true resealed_extent_valid=true changed_profile=refused missing_metadata=refused false_counter=refused no_restored_ledger=true provider=none"
        );
    });
}
#[test]
fn historical_byte_reservations_remain_original_and_cannot_mix_new_request_profile() {
    run(async {
        let mut f = super::budget_tests::two_turns().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        super::history_tests::repair(&f, "root.json", |frame| {
            frame
                .payload
                .as_object_mut()
                .expect("root")
                .remove("reservation_profile");
        });
        assert!(
            history(&f).verify().is_err(),
            "missing root cannot silently reprice new requests"
        );
        let mut total = 0_u64;
        for name in ["attempt-00-request.json", "attempt-01-request.json"] {
            let request: runifold::model::ModelRequest =
                serde_json::from_value(f.read(name).payload()["request"].clone())
                    .expect("original complete request");
            total += u64::try_from(serde_json::to_vec(&request).expect("original bytes").len())
                .expect("finite size")
                + 2000;
            super::history_tests::repair(&f, name, |frame| {
                frame
                    .payload
                    .as_object_mut()
                    .expect("request")
                    .remove("reservation");
                frame.payload["admission_tokens"] = json!(total);
            });
        }
        let evidence = history(&f)
            .verify()
            .expect("historical byte accounting without repricing");
        assert_eq!(evidence.reserved_tokens(), total);
        assert_ne!(total, 20_000);
        assert_eq!(evidence.confirmed_feedback(), 2);
        let r = f.read("attempt-00-request.json");
        let p = f.read("attempt-00-response.json");
        let d = f.read("attempt-00-decision.json");
        let prefix =
            BrainBudgetHistory::verify(&f.read("root.json"), &[BrainBudgetTurn::new(&r, &p, &d)])
                .expect("same legacy accepted prefix rule");
        assert_eq!(
            prefix.reserved_tokens(),
            r.payload()["admission_tokens"]
                .as_u64()
                .expect("legacy counter")
        );
        println!(
            "model_token_reservation_legacy original_byte_rule=true controlled_closed_history=true complete_message_continuity=true mixed_profile=refused original_checks_retained=true provider=none"
        );
    });
}
