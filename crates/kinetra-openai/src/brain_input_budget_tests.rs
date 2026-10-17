//! Versioned full-request estimate, original reservations and cold records; no live provider.
use super::*;
use crate::brain::input_budget;

#[test]
fn input_estimate_refuses_before_actual_invocation_or_budget_reservation() {
    run(async {
        let mut fixture =
            Fixture::with_context(&[ToolKind::ReadState], None, None, &"原始观察".repeat(2500))
                .await;
        let original = fixture.conversation.usage();
        let result = crate::brain_record_call::respond(
            &mut fixture.conversation,
            &mut fixture.journal,
            |_, _| async { panic!("over-window request must never reach provider") },
        )
        .await;
        assert!(matches!(result, Err(OpenAiError::Capacity)));
        assert_eq!(fixture.conversation.usage(), original);
        assert!(!fixture.directory.join("attempt-00-request.json").exists());
        fixture
            .journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("explicit original end");
        let cold = history(&fixture)
            .verify()
            .expect("original empty admission history");
        assert_eq!(cold.admissions(), 0);
        assert!(cold.input_estimates_recorded());
        println!(
            "model_input_estimate_gate actual_file_gate=true complete_utf8_context=true capacity_before_provider=true reservations=0 admissions=0 original_root_retained=true closed_reopened=true provider=none"
        );
    });
}
fn history(fixture: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &fixture.read("root.json"),
        &fixture.read("close.json"),
        &fixture.directory,
        fixture.scope,
        fixture.clock,
    )
    .expect("cold complete original records")
}
#[test]
fn input_estimate_exact_boundary_and_unicode_use_complete_serialized_bytes() {
    let config = BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config");
    let tools = AllowedTools::new(&[ToolKind::ReadState]).expect("tools");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut probe =
        BrainConversation::new(config.clone(), "x", tools.clone(), deadline).expect("probe");
    let request = probe.begin().expect("probe request");
    let baseline = serde_json::to_vec(&request)
        .expect("full normalized request")
        .len()
        - 1;
    for size in [32_000, 32_001] {
        let mut conversation = BrainConversation::new(
            config.clone(),
            &"x".repeat(size - baseline),
            tools.clone(),
            deadline,
        )
        .expect("bounded context");
        let before = conversation.usage();
        let candidate = conversation.begin();
        if size == 32_000 {
            let candidate = candidate.expect("inclusive estimated 8k");
            let recorded = input_budget::request_record(&candidate).expect("independent estimate");
            assert_eq!(recorded["normalized_request_bytes"], size);
            assert_eq!(recorded["estimated_input_tokens"], MAX_INPUT_TOKENS);
            assert_eq!(
                conversation.usage().tokens,
                before.tokens + MAX_INPUT_TOKENS + MAX_OUTPUT_TOKENS
            );
        } else {
            assert!(matches!(candidate, Err(OpenAiError::Capacity)));
            assert_eq!(conversation.usage(), before);
        }
    }
    let mut unicode =
        BrainConversation::new(config, "观察：桌上的杯子", tools, deadline).expect("unicode");
    let request = unicode.begin().expect("complete unicode request");
    let bytes = serde_json::to_vec(&request).expect("original full bytes");
    let record = input_budget::request_record(&request).expect("UTF8 and JSON overhead");
    assert_eq!(record["normalized_request_bytes"], bytes.len());
    assert_eq!(
        record["estimated_input_tokens"],
        bytes.iter().filter(|b| b.is_ascii()).count().div_ceil(4)
            + bytes.iter().filter(|b| !b.is_ascii()).count().div_ceil(3)
    );
}
#[test]
fn input_estimate_records_replay_exact_method_limits_and_original_bytes_without_downgrading_legacy()
{
    run(async {
        let mut fixture = super::budget_tests::two_turns().await;
        fixture
            .journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        assert!(
            history(&fixture)
                .verify()
                .expect("complete current history")
                .input_estimates_recorded()
        );
        let root = fixture.read("root.json");
        let request = fixture.read("attempt-00-request.json");
        let response = fixture.read("attempt-00-response.json");
        let decision = fixture.read("attempt-00-decision.json");
        assert!(
            BrainBudgetHistory::verify(
                &root,
                &[BrainBudgetTurn::new(&request, &response, &decision)]
            )
            .expect("original estimates")
            .input_estimates_recorded()
        );
        for field in ["normalized_request_bytes", "estimated_input_tokens"] {
            let changed = changed_record(&fixture, "attempt-00-request.json", |frame| {
                frame.payload["input_budget"][field] = json!(1);
            });
            assert!(
                BrainBudgetHistory::verify(
                    &root,
                    &[BrainBudgetTurn::new(&changed, &response, &decision)]
                )
                .is_err()
            );
        }
        let missing = changed_record(&fixture, "attempt-00-request.json", |frame| {
            frame
                .payload
                .as_object_mut()
                .expect("object")
                .remove("input_budget");
        });
        assert!(
            BrainBudgetHistory::verify(
                &root,
                &[BrainBudgetTurn::new(&missing, &response, &decision)]
            )
            .is_err()
        );
        let legacy = changed_record(&fixture, "root.json", |frame| {
            frame
                .payload
                .as_object_mut()
                .expect("object")
                .remove("input_budget_profile");
        });
        assert!(
            BrainBudgetHistory::verify(
                &legacy,
                &[BrainBudgetTurn::new(&request, &response, &decision)]
            )
            .is_err()
        );
        assert!(
            !BrainBudgetHistory::verify(
                &legacy,
                &[BrainBudgetTurn::new(&missing, &response, &decision)]
            )
            .expect("explicit legacy estimate unknown")
            .input_estimates_recorded()
        );
        for (field, value) in [
            ("method", json!("replacement-estimator")),
            ("max_estimated_input_tokens", json!(8001)),
            ("max_reported_input_tokens", json!(8001)),
            ("max_output_tokens", json!(2001)),
            ("version", json!(2)),
        ] {
            let changed = changed_record(&fixture, "root.json", |frame| {
                frame.payload["input_budget_profile"][field] = value;
            });
            assert!(
                BrainBudgetHistory::verify(
                    &changed,
                    &[BrainBudgetTurn::new(&request, &response, &decision)]
                )
                .is_err()
            );
        }
        println!(
            "model_input_estimate_replay actual_file_gate=true complete_original_request=true profile_versioned=true method_and_limits_verified=true forged_measurement=refused missing_measurement=refused legacy_estimate=unknown original_reservations_retained=true provider=none"
        );
    });
}

#[test]
fn input_estimate_closed_history_refuses_resealed_measurements_and_marks_complete_legacy_unknown() {
    run(async {
        let mut fixture = super::budget_tests::two_turns().await;
        fixture
            .journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        let original_admission =
            fixture.read("attempt-00-request.json").payload()["admission_tokens"].clone();
        super::history_tests::repair(&fixture, "attempt-00-request.json", |frame| {
            frame.payload["input_budget"]["estimated_input_tokens"] = json!(1);
        });
        let resealed = history(&fixture);
        assert_eq!(
            fixture.read("attempt-00-request.json").payload()["admission_tokens"],
            original_admission
        );
        assert!(
            resealed.verify().is_err(),
            "recomputed source and producer checksums cannot authenticate a false estimate"
        );
        let mut legacy = super::budget_tests::two_turns().await;
        legacy
            .journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original historical close");
        super::history_tests::repair(&legacy, "root.json", |frame| {
            frame
                .payload
                .as_object_mut()
                .expect("original root")
                .remove("input_budget_profile");
        });
        for name in ["attempt-00-request.json", "attempt-01-request.json"] {
            super::history_tests::repair(&legacy, name, |frame| {
                frame
                    .payload
                    .as_object_mut()
                    .expect("original request")
                    .remove("input_budget");
            });
        }
        let evidence = history(&legacy)
            .verify()
            .expect("complete legacy reservations and continuity");
        assert_eq!(evidence.admissions(), 2);
        assert_eq!(evidence.accepted_decisions(), 2);
        assert!(!evidence.input_estimates_recorded());
        println!(
            "model_input_estimate_closed actual_file_gate=true resealed_extent_valid=true false_estimate=refused original_admission_retained=true legacy_full_history=readable legacy_estimate=unknown provider=none"
        );
    });
}
