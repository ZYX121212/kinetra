use super::*;
use crate::research::ResearchError;
use crate::research::observation::{
    ReadmeObservation, ReadmeOutcome, ResearchDiagnostics, ResearchStage,
};
fn failure(kind: ResearchFailureKind, outcomes: &[ReadmeOutcome]) -> crate::ResearchFailure {
    let mut diagnostics = ResearchDiagnostics::new();
    diagnostics.readmes = outcomes
        .iter()
        .enumerate()
        .map(|(candidate_index, outcome)| ReadmeObservation {
            candidate_index,
            outcome: *outcome,
            http: None,
        })
        .collect();
    diagnostics.fail(ResearchError::Content, kind, ResearchStage::ReadmeRetention)
}
#[test]
fn recovery_separates_observed_size_rejection_from_unusable_or_unobserved_readmes() {
    for outcome in [
        ReadmeOutcome::TooLargeForCompleteRetention,
        ReadmeOutcome::ResponseTooLarge,
    ] {
        let f = failure(ResearchFailureKind::NoRetainableReadme, &[outcome]);
        let advice = f.recovery_guidance();
        assert_eq!(
            advice.strategy(),
            ResearchRecoveryStrategy::PreferSmallerRepositories
        );
        assert_eq!(advice.repository_size_qualifier_template(), Some("size:<N"));
    }
    for outcomes in [
        vec![],
        vec![ReadmeOutcome::Transport],
        vec![ReadmeOutcome::InvalidUtf8],
        vec![ReadmeOutcome::Empty],
        vec![ReadmeOutcome::HttpStatus],
        vec![ReadmeOutcome::InvalidReference],
    ] {
        let advice =
            failure(ResearchFailureKind::NoRetainableReadme, &outcomes).recovery_guidance();
        assert_eq!(
            advice.strategy(),
            ResearchRecoveryStrategy::InspectFailureBeforeRetry
        );
        assert_eq!(advice.repository_size_qualifier_template(), None);
    }
}
#[test]
fn recovery_is_scoped_to_original_failure_kind_and_never_performs_retry_or_grants_budget() {
    use ResearchFailureKind as Kind;
    let cases = [
        (Kind::InvalidQuery, ResearchRecoveryStrategy::CorrectQuery),
        (
            Kind::NoEligibleRepository,
            ResearchRecoveryStrategy::AdjustTopicOrField,
        ),
        (
            Kind::Transport,
            ResearchRecoveryStrategy::InspectFailureBeforeRetry,
        ),
        (
            Kind::HttpStatus,
            ResearchRecoveryStrategy::InspectFailureBeforeRetry,
        ),
        (
            Kind::ResponseTooLarge,
            ResearchRecoveryStrategy::InspectFailureBeforeRetry,
        ),
        (
            Kind::MalformedRepositoryPage,
            ResearchRecoveryStrategy::InspectFailureBeforeRetry,
        ),
    ];
    for (kind, strategy) in cases {
        let f = failure(kind, &[ReadmeOutcome::ResponseTooLarge]);
        let before = serde_json::to_value(f.diagnostics()).expect("before");
        let advice = f.recovery_guidance();
        assert_eq!(advice.strategy(), strategy);
        assert_eq!(advice.repository_size_qualifier_template(), None);
        let value = serde_json::to_value(advice).expect("advice");
        assert_eq!(value["version"], 1);
        assert_eq!(value["complete_document_limit_bytes"], 4096);
        assert_eq!(value["query_policy"], "PreserveModelQuery");
        assert_eq!(value["retry_policy"], "ModelDecisionAndNewChargedAdmission");
        assert_eq!(value["budget_policy"], "OriginalTaskOnly");
        assert_eq!(value["execution_authority"], "None");
        for key in ["readme_size_guaranteed", "relevance_guaranteed"] {
            assert_eq!(value[key], false);
        }
        assert_eq!(
            serde_json::to_value(f.diagnostics()).expect("after"),
            before
        );
    }
}
#[test]
fn recovery_serialization_has_no_selected_query_or_source_and_matches_configured_bound() {
    let f = failure(
        ResearchFailureKind::NoRetainableReadme,
        &[ReadmeOutcome::TooLargeForCompleteRetention],
    );
    let advice = f.recovery_guidance();
    let value = serde_json::to_value(advice).expect("guidance");
    assert_eq!(
        value["complete_document_limit_bytes"],
        crate::ReadOnlyResearch::capabilities().maximum_complete_document_bytes()
    );
    assert_eq!(
        value["qualifier_unit"],
        "repository kilobytes; N is a model-selected integer, not README bytes"
    );
    assert!(value.get("query").is_none() && value.get("source_url").is_none());
    assert_eq!(value["guidance_only"], true);
    if let Some(path) = std::env::var_os("KINETRA_RESEARCH_RECOVERY_EVIDENCE") {
        use std::io::Write;
        let cases = [failure(ResearchFailureKind::NoRetainableReadme, &[]), f];
        let value = serde_json::json!({"controlled":true,"actual_provider":false,"actual_http":false,"cases":cases.iter().map(|f|serde_json::json!({"diagnostics":f.diagnostics(),"recovery":f.recovery_guidance()})).collect::<Vec<_>>()});
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("exclusive evidence");
        file.write_all(value.to_string().as_bytes())
            .expect("controlled evidence");
    }
}
