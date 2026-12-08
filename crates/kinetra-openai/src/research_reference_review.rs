//! Bounded rejected-source owners for relevance inspection, never reference promotion.
use super::document::ResearchDocument;
use super::observation::{
    ReadmeObservation, ReadmeOutcome, ResearchDiagnostics, ResearchFailure,
    ResearchFailureKind as Kind, ResearchStage as Stage,
};
use super::observed::{Endpoint, Response, readme_outcome, repository_names, response_kind};
use super::{
    FetchedLearningReference, ReadOnlyResearch, ResearchError, Retention, SystemTime, UNIX_EPOCH,
    retained_document,
};
use std::future::Future;
/// One bounded reference attempt plus complete oversized UTF-8 candidates.
/// The candidate owners are NOT learning References or assertions of relevance.
/// This intentionally has no Serialize/Clone implementation; callers may persist
/// the owners outside snapshots and expose explicitly bounded, untrusted previews.
#[derive(Debug)]
pub struct ResearchReferenceReview {
    outcome: Result<FetchedLearningReference, ResearchFailure>,
    rejected_documents: Vec<ResearchRejectedDocument>,
    accepted_candidate_index: Option<usize>,
}
/// Complete oversized source with its original eligible-candidate ordinal.
/// It is untrusted inspection data, never an activated learning reference.
#[derive(Debug)]
pub struct ResearchRejectedDocument {
    candidate_index: usize,
    document: ResearchDocument,
}
impl ResearchRejectedDocument {
    /// Returns the original candidate ordinal (0 or 1) and its complete owner.
    #[must_use]
    pub fn into_parts(self) -> (usize, ResearchDocument) {
        (self.candidate_index, self.document)
    }
}
impl ResearchReferenceReview {
    /// Original repository ordinal of the successfully fetched complete legacy document.
    /// Absent on failure; skipped invalid candidates are still counted. This does
    /// not judge relevance or grant reference activation.
    #[must_use]
    pub const fn accepted_candidate_index(&self) -> Option<usize> {
        self.accepted_candidate_index
    }
    /// Consumes the attempt. At most two document owners, all previously rejected
    /// by the original 4096-byte reference limit, may accompany the original result.
    /// Their presence grants no task binding, eligibility or execution authority.
    pub fn into_parts(
        self,
    ) -> (
        Result<FetchedLearningReference, ResearchFailure>,
        Vec<ResearchRejectedDocument>,
    ) {
        (self.outcome, self.rejected_documents)
    }
}
impl ReadOnlyResearch {
    /// Searches the same one page/two original alternatives for a complete legacy
    /// reference. Fully drained UTF-8 documents rejected only for reference size
    /// may be returned as separate owners for bounded preview/recording. This adds
    /// no request, retry, rewritten query, excerpt Reference or larger admission.
    /// Invalid/failed attempts are represented by the original named failure in
    /// `ResearchReferenceReview::into_parts`, with unchanged v1 diagnostics.
    pub async fn search_reference_review(&self, query: &str) -> ResearchReferenceReview {
        run(query, |endpoint| self.fetch_observed(endpoint)).await
    }
}
pub(super) async fn run<F, Fut>(query: &str, mut fetch: F) -> ResearchReferenceReview
where
    F: FnMut(Endpoint) -> Fut,
    Fut: Future<Output = Response>,
{
    let mut diagnostics = ResearchDiagnostics::new();
    let mut rejected_documents = Vec::with_capacity(super::CANDIDATE_LIMIT);
    if query.is_empty() || query.len() > super::QUERY_LIMIT || query.chars().any(char::is_control) {
        return ResearchReferenceReview {
            outcome: Err(diagnostics.fail(ResearchError::Query, Kind::InvalidQuery, Stage::Query)),
            rejected_documents,
            accepted_candidate_index: None,
        };
    }
    let response = fetch(Endpoint::Repositories(query.into())).await;
    let kind = response_kind(&response);
    diagnostics.repository_page.http = response.http;
    let bytes = match response.body {
        Ok(bytes) => bytes,
        Err(error) => {
            return ResearchReferenceReview {
                outcome: Err(diagnostics.fail(error, kind, Stage::RepositorySearch)),
                rejected_documents,
                accepted_candidate_index: None,
            };
        }
    };
    let names = match repository_names(&bytes, &mut diagnostics) {
        Ok(names) => names,
        Err(kind) => {
            return ResearchReferenceReview {
                outcome: Err(diagnostics.fail(
                    ResearchError::Content,
                    kind,
                    Stage::RepositorySearch,
                )),
                rejected_documents,
                accepted_candidate_index: None,
            };
        }
    };
    for (index, name) in names.into_iter().enumerate() {
        let url = format!("https://api.github.com/repos/{name}/readme");
        let response = fetch(Endpoint::Readme(name)).await;
        let mut skipped = readme_outcome(&response);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| u64::try_from(d.as_millis()).ok());
        if skipped.is_none()
            && let Ok(raw) = &response.body
        {
            if let Some(at) = at
                && let Ok(Some(document)) =
                    retained_document(url.clone(), raw, at, Retention::Complete)
            {
                return ResearchReferenceReview {
                    outcome: Ok(document),
                    rejected_documents,
                    accepted_candidate_index: Some(index),
                };
            }
            skipped = Some(ReadmeOutcome::InvalidReference);
        }
        if matches!(skipped, Some(ReadmeOutcome::TooLargeForCompleteRetention))
            && let (Some(at), Ok(raw)) = (at, response.body)
            && let Ok(document) = ResearchDocument::from_response(query, url, at, raw)
        {
            rejected_documents.push(ResearchRejectedDocument {
                candidate_index: index,
                document,
            });
        }
        if let Some(outcome) = skipped {
            diagnostics.readmes.push(ReadmeObservation {
                candidate_index: index,
                outcome,
                http: response.http,
            });
        }
    }
    ResearchReferenceReview {
        outcome: Err(diagnostics.fail(
            ResearchError::Content,
            Kind::NoRetainableReadme,
            Stage::ReadmeRetention,
        )),
        rejected_documents,
        accepted_candidate_index: None,
    }
}
#[cfg(test)]
#[path = "research_reference_review_tests.rs"]
mod tests;
