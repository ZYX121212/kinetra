//! Bounded observed failures, never remote content, relevance or authenticated provenance.
use super::{Error, ResearchError, SystemTime, UNIX_EPOCH, fmt};
use serde::Serialize;
/// Stage of one original bounded public research attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResearchStage {
    /// Query validation before any request.
    Query,
    /// The single repository search response.
    RepositorySearch,
    /// At most two original README alternatives.
    ReadmeRetention,
}
/// Distinguishable observations; no variant claims a usable retained reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResearchFailureKind {
    /// Original query is invalid; no request was made.
    InvalidQuery,
    /// Search transport or body transfer failed.
    Transport,
    /// Repository search returned a non-success HTTP status.
    HttpStatus,
    /// The fixed response bound was exceeded or declared exceeded.
    ResponseTooLarge,
    /// The returned search page was not the bounded expected JSON shape.
    MalformedRepositoryPage,
    /// No eligible public repository was present in this returned page.
    NoEligibleRepository,
    /// None of the original finite README alternatives was a complete bounded reference.
    NoRetainableReadme,
}
#[derive(Debug, Clone, Serialize)]
pub(super) struct HttpObservation {
    pub(super) status: u16,
    pub(super) declared_bytes: Option<u64>,
    pub(super) drained_bytes: Option<usize>,
    pub(super) utf8_body_sha256: Option<String>,
    pub(super) fully_drained: bool,
}
#[derive(Debug, Clone, Serialize)]
pub(super) struct RepositoryObservation {
    pub(super) http: Option<HttpObservation>,
    pub(super) returned_items: Option<usize>,
    pub(super) eligible_public_candidates: Option<usize>,
    pub(super) reported_total_count: Option<u64>,
    pub(super) reported_incomplete_results: Option<bool>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) enum ReadmeOutcome {
    Transport,
    HttpStatus,
    ResponseTooLarge,
    Empty,
    InvalidUtf8,
    TooLargeForCompleteRetention,
    InvalidReference,
}
#[derive(Debug, Clone, Serialize)]
pub(super) struct ReadmeObservation {
    pub(super) candidate_index: usize,
    pub(super) outcome: ReadmeOutcome,
    pub(super) http: Option<HttpObservation>,
}
/// Serializable bounded observations with at most two README entries and fixed numeric limits.
/// Existing reference search emits v1 (4096 complete bytes); the separate document
/// API emits v2 (65536 complete bytes). Version does not change response/query limits.
/// Optional fields stay unknown when not observed. Body digests exist only for fully
/// drained UTF-8; bodies and remote messages are absent. These are local client
/// observations, not producer authentication, relevance or model-consumption evidence.
#[derive(Debug, Clone, Serialize)]
pub struct ResearchDiagnostics {
    pub(super) version: u8,
    pub(super) kind: ResearchFailureKind,
    pub(super) stage: ResearchStage,
    pub(super) observed_at_unix_millis: Option<u64>,
    pub(super) maximum_candidates: usize,
    pub(super) maximum_response_bytes: usize,
    pub(super) maximum_complete_document_bytes: usize,
    pub(super) repository_page: RepositoryObservation,
    pub(super) readmes: Vec<ReadmeObservation>,
    pub(super) producer_authenticated: bool,
    pub(super) execution_authority: bool,
}
impl ResearchDiagnostics {
    pub(super) fn new() -> Self {
        Self {
            version: 1,
            kind: ResearchFailureKind::InvalidQuery,
            stage: ResearchStage::Query,
            observed_at_unix_millis: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| u64::try_from(d.as_millis()).ok()),
            maximum_candidates: super::CANDIDATE_LIMIT,
            maximum_response_bytes: super::RESPONSE_LIMIT,
            maximum_complete_document_bytes: super::COMPLETE_CONTENT_LIMIT,
            repository_page: RepositoryObservation {
                http: None,
                returned_items: None,
                eligible_public_candidates: None,
                reported_total_count: None,
                reported_incomplete_results: None,
            },
            readmes: Vec::with_capacity(super::CANDIDATE_LIMIT),
            producer_authenticated: false,
            execution_authority: false,
        }
    }
    pub(super) fn fail(
        mut self,
        error: ResearchError,
        kind: ResearchFailureKind,
        stage: ResearchStage,
    ) -> ResearchFailure {
        self.kind = kind;
        self.stage = stage;
        ResearchFailure {
            error,
            diagnostics: self,
        }
    }
}
/// Named failure plus bounded structured observations from one logical attempt.
#[derive(Debug, Clone)]
pub struct ResearchFailure {
    error: ResearchError,
    diagnostics: ResearchDiagnostics,
}
impl ResearchFailure {
    /// Existing broad category, without changing the original API's error enum.
    #[must_use]
    pub const fn category(&self) -> ResearchError {
        self.error
    }
    /// Observed failure classification; absence of candidates concerns this page only.
    #[must_use]
    pub const fn kind(&self) -> ResearchFailureKind {
        self.diagnostics.kind
    }
    /// Pure optional recovery advice derived from this failed attempt. A smaller
    /// repository filter is offered only for an observed README size rejection;
    /// it never guarantees document fit, rewrites a query, retries or grants budget.
    #[must_use]
    pub fn recovery_guidance(&self) -> super::ResearchRecoveryGuidance {
        let size_rejected = self.diagnostics.readmes.iter().any(|readme| {
            matches!(
                readme.outcome,
                ReadmeOutcome::TooLargeForCompleteRetention | ReadmeOutcome::ResponseTooLarge
            )
        });
        super::recovery::guidance(self.kind(), size_rejected)
    }
    /// Bounded serializable observations; no raw bodies or credentials.
    #[must_use]
    pub const fn diagnostics(&self) -> &ResearchDiagnostics {
        &self.diagnostics
    }
}
impl fmt::Display for ResearchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind() {
            ResearchFailureKind::NoEligibleRepository => write!(
                f,
                "Public repository search returned no eligible candidates in this page. Simplify to 1-3 topic keywords; omit task constraints. This is not a claim that no reference exists."
            ),
            ResearchFailureKind::NoRetainableReadme => write!(
                f,
                "No complete UTF-8 README within 4096 bytes among the returned finite candidates. Inspect bounded diagnostics before changing the query; no excerpt was retained."
            ),
            kind => write!(
                f,
                "Public text research failed at {:?}: {kind:?}; inspect bounded diagnostics. No usable reference was retained.",
                self.diagnostics.stage
            ),
        }
    }
}
impl Error for ResearchFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}
