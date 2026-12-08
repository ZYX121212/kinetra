//! Separate complete-document retrieval: same reviewed endpoints and HTTP bound,
//! never an implicit promotion into the legacy learning-reference protocol.
use super::document::{MAX_RESEARCH_DOCUMENT_BYTES, ResearchDocument};
use super::observation::{
    ReadmeObservation, ReadmeOutcome, ResearchDiagnostics, ResearchFailureKind as Kind,
    ResearchStage as Stage,
};
use super::observed::{Endpoint, Response, repository_names, response_kind};
use super::{QUERY_LIMIT, ReadOnlyResearch, ResearchError, SystemTime, UNIX_EPOCH};
use std::{error::Error, fmt, future::Future};
/// Separate document-fetch failure with version2 bounded diagnostics. Its complete
/// document limit is 65536; it is not the old 4096-byte reference failure contract.
#[derive(Debug, Clone)]
pub struct ResearchDocumentFetchFailure {
    error: ResearchError,
    diagnostics: ResearchDiagnostics,
}
impl ResearchDocumentFetchFailure {
    /// Broad original transport/query category, without remote body strings.
    #[must_use]
    pub const fn category(&self) -> ResearchError {
        self.error
    }
    /// Version2 client observations, with the separate document byte limit.
    #[must_use]
    pub const fn diagnostics(&self) -> &ResearchDiagnostics {
        &self.diagnostics
    }
}
impl fmt::Display for ResearchDocumentFetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Complete research document unavailable at {:?}: {:?}",
            self.diagnostics.stage, self.diagnostics.kind
        )
    }
}
impl Error for ResearchDocumentFetchFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}
fn fail(
    mut diagnostics: ResearchDiagnostics,
    error: ResearchError,
    kind: Kind,
    stage: Stage,
) -> ResearchDocumentFetchFailure {
    diagnostics.kind = kind;
    diagnostics.stage = stage;
    ResearchDocumentFetchFailure { error, diagnostics }
}
impl ReadOnlyResearch {
    /// Retrieves a complete UTF-8 document through the same fixed public GitHub
    /// search/README endpoints, one page, at most two candidates, no retries,
    /// redirects, arbitrary URLs or credentials. Keeps at most 65536 body bytes.
    /// Returns a non-serializable owner plus metadata/handle-based local slices.
    /// This separate API does not admit it into a 4096-byte learning Reference,
    /// bind a task, reserve budget, verify relevance or grant execution/access.
    /// # Errors
    /// Returns bounded version2 diagnostics on query/page/transport or complete
    /// retention failure. Old research methods/diagnostics remain unchanged.
    pub async fn search_document(
        &self,
        query: &str,
    ) -> Result<ResearchDocument, ResearchDocumentFetchFailure> {
        run(query, |endpoint| self.fetch_observed(endpoint)).await
    }
}
pub(super) async fn run<F, Fut>(
    query: &str,
    mut fetch: F,
) -> Result<ResearchDocument, ResearchDocumentFetchFailure>
where
    F: FnMut(Endpoint) -> Fut,
    Fut: Future<Output = Response>,
{
    let mut diagnostics = ResearchDiagnostics::new();
    diagnostics.version = 2;
    diagnostics.maximum_complete_document_bytes = MAX_RESEARCH_DOCUMENT_BYTES;
    if query.is_empty() || query.len() > QUERY_LIMIT || query.chars().any(char::is_control) {
        return Err(fail(
            diagnostics,
            ResearchError::Query,
            Kind::InvalidQuery,
            Stage::Query,
        ));
    }
    let response = fetch(Endpoint::Repositories(query.into())).await;
    let kind = response_kind(&response);
    diagnostics.repository_page.http = response.http;
    let bytes = response
        .body
        .map_err(|error| fail(diagnostics.clone(), error, kind, Stage::RepositorySearch))?;
    let names = repository_names(&bytes, &mut diagnostics).map_err(|kind| {
        fail(
            diagnostics.clone(),
            ResearchError::Content,
            kind,
            Stage::RepositorySearch,
        )
    })?;
    for (index, name) in names.into_iter().enumerate() {
        let url = format!("https://api.github.com/repos/{name}/readme");
        let response = fetch(Endpoint::Readme(name)).await;
        let mut outcome = if response.body.is_err() {
            Some(match response_kind(&response) {
                Kind::HttpStatus => ReadmeOutcome::HttpStatus,
                Kind::ResponseTooLarge => ReadmeOutcome::ResponseTooLarge,
                _ => ReadmeOutcome::Transport,
            })
        } else {
            None
        };
        if outcome.is_none()
            && let Ok(bytes) = response.body
        {
            let at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| u64::try_from(d.as_millis()).ok());
            if let Some(at) = at {
                match ResearchDocument::from_response(query, url, at, bytes) {
                    Ok(document) => return Ok(document),
                    Err(super::document::ResearchDocumentError::Capacity) => {
                        outcome = Some(ReadmeOutcome::TooLargeForCompleteRetention);
                    }
                    Err(super::document::ResearchDocumentError::InvalidUtf8) => {
                        outcome = Some(ReadmeOutcome::InvalidUtf8);
                    }
                    Err(super::document::ResearchDocumentError::Empty) => {
                        outcome = Some(ReadmeOutcome::Empty);
                    }
                    Err(_) => outcome = Some(ReadmeOutcome::InvalidReference),
                }
            } else {
                outcome = Some(ReadmeOutcome::InvalidReference);
            }
        }
        if let Some(outcome) = outcome {
            diagnostics.readmes.push(ReadmeObservation {
                candidate_index: index,
                outcome,
                http: response.http,
            });
        }
    }
    Err(fail(
        diagnostics,
        ResearchError::Content,
        Kind::NoRetainableReadme,
        Stage::ReadmeRetention,
    ))
}
#[cfg(test)]
#[path = "research_document_fetch_tests.rs"]
mod tests;
