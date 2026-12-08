//! Optional next-query advice from bounded client observations, never a retry executor.
use super::{COMPLETE_CONTENT_LIMIT, ResearchFailureKind};
use serde::Serialize;
/// A suggested model decision after one finite failed research attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResearchRecoveryStrategy {
    /// Correct the invalid original query before spending another attempt.
    CorrectQuery,
    /// Simplify topic terms or explicitly choose the searched field.
    AdjustTopicOrField,
    /// Optionally narrow repository size after an observed document-size rejection.
    /// This is a heuristic and cannot guarantee the README size or relevance.
    PreferSmallerRepositories,
    /// Inspect the original failure; size is not established as its cause.
    InspectFailureBeforeRetry,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum QueryPolicy {
    PreserveModelQuery,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum RetryPolicy {
    ModelDecisionAndNewChargedAdmission,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum BudgetPolicy {
    OriginalTaskOnly,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum ExecutionAuthority {
    None,
}
/// Versioned advice, separate from source observations and actual task eligibility.
/// It neither contacts a service nor chooses a query, repository, content or candidate.
/// The trusted owner must admit every new attempt under the original task budget.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ResearchRecoveryGuidance {
    version: u8,
    based_on_failure_kind: ResearchFailureKind,
    strategy: ResearchRecoveryStrategy,
    repository_size_qualifier_template: Option<&'static str>,
    qualifier_unit: Option<&'static str>,
    complete_document_limit_bytes: usize,
    readme_size_guaranteed: bool,
    relevance_guaranteed: bool,
    guidance_only: bool,
    query_policy: QueryPolicy,
    retry_policy: RetryPolicy,
    budget_policy: BudgetPolicy,
    execution_authority: ExecutionAuthority,
}
impl ResearchRecoveryGuidance {
    /// Suggested decision only; not an executable retry policy or eligibility verdict.
    #[must_use]
    pub const fn strategy(&self) -> ResearchRecoveryStrategy {
        self.strategy
    }
    /// Optional GitHub repository-size syntax. The model chooses N in repository KB;
    /// this never sets N or appends text to the original query. README bytes remain
    /// independently checked against the original complete-document limit.
    #[must_use]
    pub const fn repository_size_qualifier_template(&self) -> Option<&'static str> {
        self.repository_size_qualifier_template
    }
}
pub(super) fn guidance(
    kind: ResearchFailureKind,
    observed_retention_size_rejection: bool,
) -> ResearchRecoveryGuidance {
    use ResearchFailureKind as Kind;
    let strategy = match kind {
        Kind::InvalidQuery => ResearchRecoveryStrategy::CorrectQuery,
        Kind::NoEligibleRepository => ResearchRecoveryStrategy::AdjustTopicOrField,
        Kind::NoRetainableReadme if observed_retention_size_rejection => {
            ResearchRecoveryStrategy::PreferSmallerRepositories
        }
        _ => ResearchRecoveryStrategy::InspectFailureBeforeRetry,
    };
    let smaller = strategy == ResearchRecoveryStrategy::PreferSmallerRepositories;
    ResearchRecoveryGuidance {
        version: 1,
        based_on_failure_kind: kind,
        strategy,
        repository_size_qualifier_template: smaller.then_some("size:<N"),
        qualifier_unit: smaller
            .then_some("repository kilobytes; N is a model-selected integer, not README bytes"),
        complete_document_limit_bytes: COMPLETE_CONTENT_LIMIT,
        readme_size_guaranteed: false,
        relevance_guaranteed: false,
        guidance_only: true,
        query_policy: QueryPolicy::PreserveModelQuery,
        retry_policy: RetryPolicy::ModelDecisionAndNewChargedAdmission,
        budget_policy: BudgetPolicy::OriginalTaskOnly,
        execution_authority: ExecutionAuthority::None,
    }
}
#[cfg(test)]
#[path = "research_recovery_tests.rs"]
mod tests;
