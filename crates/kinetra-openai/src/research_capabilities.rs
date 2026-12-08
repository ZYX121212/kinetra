//! Configured research contract, not an availability observation or authority grant.
use super::{
    CANDIDATE_LIMIT, COMPLETE_CONTENT_LIMIT, HOST, QUERY_LIMIT, RESPONSE_LIMIT, ReadOnlyResearch,
};
use serde::Serialize;
/// Source domain exposed by the existing reviewed read-only backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResearchSourceScope {
    /// GitHub repository search followed by bounded public README retrieval.
    GitHubPublicRepositoryReadme,
}
/// Serializable v1 configured capabilities. This does not contact the backend,
/// authenticate a producer, reserve searches, promise results or grant execution.
/// Original task limits remain separately owned and checked by the Worker.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ResearchCapabilities {
    version: u8,
    source_scope: ResearchSourceScope,
    host: &'static str,
    search_endpoint: &'static str,
    default_search_fields: [&'static str; 3],
    readme_content_qualifier: &'static str,
    maximum_query_bytes: usize,
    maximum_repository_pages: usize,
    maximum_candidates: usize,
    maximum_response_bytes: usize,
    maximum_complete_document_bytes: usize,
    arbitrary_url_fetching: bool,
    connectivity_verified: bool,
    execution_authority: bool,
}
impl ResearchCapabilities {
    /// Configured source domain; not a live-access or relevance assertion.
    #[must_use]
    pub const fn source_scope(&self) -> ResearchSourceScope {
        self.source_scope
    }
    /// Existing maximum complete UTF-8 document size, never a permitted excerpt.
    #[must_use]
    pub const fn maximum_complete_document_bytes(&self) -> usize {
        self.maximum_complete_document_bytes
    }
}
impl ReadOnlyResearch {
    /// Returns the versioned contract without DNS, HTTP, credentials or reservations.
    /// Default-field and README-qualifier semantics follow GitHub repository search:
    /// <https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories>.
    #[must_use]
    pub const fn capabilities() -> ResearchCapabilities {
        ResearchCapabilities {
            version: 1,
            source_scope: ResearchSourceScope::GitHubPublicRepositoryReadme,
            host: HOST,
            search_endpoint: "/search/repositories",
            default_search_fields: ["name", "description", "topics"],
            readme_content_qualifier: "in:readme",
            maximum_query_bytes: QUERY_LIMIT,
            maximum_repository_pages: 1,
            maximum_candidates: CANDIDATE_LIMIT,
            maximum_response_bytes: RESPONSE_LIMIT,
            maximum_complete_document_bytes: COMPLETE_CONTENT_LIMIT,
            arbitrary_url_fetching: false,
            connectivity_verified: false,
            execution_authority: false,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn research_capabilities_are_configured_scope_with_original_bounds_not_a_lease() {
        let caps = ReadOnlyResearch::capabilities();
        assert_eq!(
            caps.source_scope(),
            ResearchSourceScope::GitHubPublicRepositoryReadme
        );
        assert_eq!(caps.maximum_complete_document_bytes(), 4096);
        let value = serde_json::to_value(caps).expect("configured metadata");
        assert_eq!(
            value,
            serde_json::json!({"version":1,"source_scope":"GitHubPublicRepositoryReadme",
            "host":"api.github.com","search_endpoint":"/search/repositories","default_search_fields":["name","description","topics"],
            "readme_content_qualifier":"in:readme","maximum_query_bytes":256,"maximum_repository_pages":1,"maximum_candidates":2,
            "maximum_response_bytes":65536,"maximum_complete_document_bytes":4096,"arbitrary_url_fetching":false,
            "connectivity_verified":false,"execution_authority":false})
        );
        assert_eq!(
            super::super::CANDIDATE_LIMIT_TEXT
                .parse::<usize>()
                .expect("wire count"),
            value["maximum_candidates"]
        );
        assert_eq!(
            super::super::repositories(br#"{"items":[{},{},{}]}"#),
            Err(super::super::ResearchError::Content)
        );
    }
}
