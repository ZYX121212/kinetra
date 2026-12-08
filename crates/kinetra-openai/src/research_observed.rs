//! Same bounded endpoints and retention; precise failures without substituting data.
use super::observation::{
    HttpObservation, ReadmeObservation, ReadmeOutcome, ResearchDiagnostics, ResearchFailure,
    ResearchFailureKind as Kind, ResearchStage as Stage,
};
use super::{
    FetchedLearningReference, HOST, RESPONSE_LIMIT, ReadOnlyResearch, ResearchError, Retention,
    SystemTime, UNIX_EPOCH, Value, bounded, repositories, retained_document,
};
use std::future::Future;
pub(super) enum Endpoint {
    Repositories(String),
    Readme(String),
}
pub(super) struct Response {
    pub(super) http: Option<HttpObservation>,
    pub(super) body: Result<Vec<u8>, ResearchError>,
}
impl ReadOnlyResearch {
    /// Searches the same single repository page and at most two README alternatives.
    /// Only a complete UTF-8 document within 4096 bytes is returned; no query rewrite,
    /// extra page, excerpt fallback or additional research reservation is performed.
    /// Failure diagnostics describe this finite attempt, not global absence, source
    /// relevance, producer authentication or physical success. Legacy methods are unchanged.
    /// # Errors
    /// Returns the existing broad error category with bounded stage, page and README
    /// observations. Missing fields remain unknown; remote bodies/messages are excluded.
    pub async fn search_complete_observed(
        &self,
        query: &str,
    ) -> Result<FetchedLearningReference, ResearchFailure> {
        run(query, |endpoint| self.fetch_observed(endpoint)).await
    }
    pub(super) async fn fetch_observed(&self, endpoint: Endpoint) -> Response {
        let request = match endpoint {
            Endpoint::Repositories(query) => self
                .http
                .get(format!("https://{HOST}/search/repositories"))
                .query(&[
                    ("q", query.as_str()),
                    ("per_page", super::CANDIDATE_LIMIT_TEXT),
                ])
                .header("Accept", "application/vnd.github+json"),
            Endpoint::Readme(name) => self
                .http
                .get(format!("https://{HOST}/repos/{name}/readme"))
                .header("Accept", "application/vnd.github.raw+json"),
        }
        .header("X-GitHub-Api-Version", "2022-11-28");
        let Ok(response) = request.send().await else {
            return Response {
                http: None,
                body: Err(ResearchError::Unavailable),
            };
        };
        let mut http = HttpObservation {
            status: response.status().as_u16(),
            declared_bytes: response.content_length(),
            drained_bytes: None,
            utf8_body_sha256: None,
            fully_drained: false,
        };
        let body = bounded(response).await;
        if let Ok(bytes) = &body {
            http.fully_drained = true;
            http.drained_bytes = Some(bytes.len());
            http.utf8_body_sha256 = std::str::from_utf8(bytes)
                .ok()
                .map(kinetra_protocol::learning_content_digest);
        }
        Response {
            http: Some(http),
            body,
        }
    }
}
pub(super) fn response_kind(response: &Response) -> Kind {
    if response
        .http
        .as_ref()
        .is_some_and(|h| !(200..300).contains(&h.status))
    {
        Kind::HttpStatus
    } else if response
        .http
        .as_ref()
        .is_some_and(|h| h.declared_bytes.is_some_and(|n| n > RESPONSE_LIMIT as u64))
        || matches!(response.body, Err(ResearchError::Capacity))
    {
        Kind::ResponseTooLarge
    } else {
        Kind::Transport
    }
}
pub(super) fn repository_names(
    bytes: &[u8],
    diagnostics: &mut ResearchDiagnostics,
) -> Result<Vec<String>, Kind> {
    let page: Value = serde_json::from_slice(bytes).map_err(|_| Kind::MalformedRepositoryPage)?;
    let items = page["items"]
        .as_array()
        .filter(|a| a.len() <= super::CANDIDATE_LIMIT)
        .ok_or(Kind::MalformedRepositoryPage)?;
    diagnostics.repository_page.returned_items = Some(items.len());
    diagnostics.repository_page.reported_total_count = page["total_count"].as_u64();
    diagnostics.repository_page.reported_incomplete_results = page["incomplete_results"].as_bool();
    if let Ok(names) = repositories(bytes) {
        diagnostics.repository_page.eligible_public_candidates = Some(names.len());
        Ok(names)
    } else {
        diagnostics.repository_page.eligible_public_candidates = Some(0);
        Err(Kind::NoEligibleRepository)
    }
}
pub(super) fn readme_outcome(response: &Response) -> Option<ReadmeOutcome> {
    if response.body.is_err() {
        return Some(match response_kind(response) {
            Kind::HttpStatus => ReadmeOutcome::HttpStatus,
            Kind::ResponseTooLarge => ReadmeOutcome::ResponseTooLarge,
            _ => ReadmeOutcome::Transport,
        });
    }
    let bytes = response.body.as_ref().ok()?;
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Some(ReadmeOutcome::InvalidUtf8);
    };
    if text.trim().is_empty() {
        Some(ReadmeOutcome::Empty)
    } else if bytes.len() > super::COMPLETE_CONTENT_LIMIT {
        Some(ReadmeOutcome::TooLargeForCompleteRetention)
    } else {
        None
    }
}
pub(super) async fn run<F, Fut>(
    query: &str,
    mut fetch: F,
) -> Result<FetchedLearningReference, ResearchFailure>
where
    F: FnMut(Endpoint) -> Fut,
    Fut: Future<Output = Response>,
{
    let mut diagnostics = ResearchDiagnostics::new();
    if query.is_empty() || query.len() > super::QUERY_LIMIT || query.chars().any(char::is_control) {
        return Err(diagnostics.fail(ResearchError::Query, Kind::InvalidQuery, Stage::Query));
    }
    let response = fetch(Endpoint::Repositories(query.to_owned())).await;
    if let Err(error) = response.body {
        let kind = response_kind(&response);
        diagnostics.repository_page.http = response.http;
        return Err(diagnostics.fail(error, kind, Stage::RepositorySearch));
    }
    diagnostics.repository_page.http = response.http;
    let bytes = response.body.map_err(|e| {
        diagnostics
            .clone()
            .fail(e, Kind::Transport, Stage::RepositorySearch)
    })?;
    let names = repository_names(&bytes, &mut diagnostics).map_err(|kind| {
        diagnostics
            .clone()
            .fail(ResearchError::Content, kind, Stage::RepositorySearch)
    })?;
    for (index, name) in names.into_iter().enumerate() {
        let source_url = format!("https://{HOST}/repos/{name}/readme");
        let response = fetch(Endpoint::Readme(name)).await;
        let mut skipped = readme_outcome(&response);
        if skipped.is_none()
            && let Ok(raw) = &response.body
        {
            let fetched_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| u64::try_from(d.as_millis()).ok());
            if let Some(at) = fetched_at
                && let Ok(Some(document)) =
                    retained_document(source_url, raw, at, Retention::Complete)
            {
                return Ok(document);
            }
            skipped = Some(ReadmeOutcome::InvalidReference);
        }
        if let Some(outcome) = skipped {
            diagnostics.readmes.push(ReadmeObservation {
                candidate_index: index,
                outcome,
                http: response.http,
            });
        }
    }
    Err(diagnostics.fail(
        ResearchError::Content,
        Kind::NoRetainableReadme,
        Stage::ReadmeRetention,
    ))
}
#[cfg(test)]
#[path = "research_observed_tests.rs"]
mod tests;
