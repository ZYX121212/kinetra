//! Bounded unauthenticated public text research, outside all control paths.
use kinetra_protocol::{FetchedLearningReference, learning_content_digest};
use serde_json::Value;
use std::{
    error::Error,
    fmt,
    net::IpAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const HOST: &str = "api.github.com";
const RESPONSE_LIMIT: usize = 65_536;
const CANDIDATE_LIMIT: usize = 2;
const CANDIDATE_LIMIT_TEXT: &str = "2";
const QUERY_LIMIT: usize = 256;
// Existing reviewed FetchedLearningReference wire bound, also checked by validate().
const COMPLETE_CONTENT_LIMIT: usize = 4_096;
#[derive(Clone, Copy)]
enum Retention {
    Excerpt,
    Complete,
}

/// Public repository/README research. No credentials, arbitrary URLs or redirects.
pub struct ReadOnlyResearch {
    http: reqwest_native::Client,
}
impl ReadOnlyResearch {
    /// Resolves and pins a public GitHub API destination under a three-second bound.
    ///
    /// # Errors
    /// Rejects resolution failure, private destinations or HTTPS client setup.
    pub async fn new() -> Result<Self, ResearchError> {
        let mut addresses =
            tokio::time::timeout(Duration::from_secs(3), tokio::net::lookup_host((HOST, 443)))
                .await
                .map_err(|_| ResearchError::Unavailable)?
                .map_err(|_| ResearchError::Unavailable)?;
        let address = addresses
            .find(|address| public_address(address.ip()))
            .ok_or(ResearchError::Destination)?;
        let http = reqwest_native::Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest_native::redirect::Policy::none())
            .retry(reqwest_native::retry::never())
            .resolve(HOST, address)
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .user_agent("Kinetra-learning-simulation/0.9 (public read-only research)")
            .build()
            .map_err(|_| ResearchError::Unavailable)?;
        Ok(Self { http })
    }
    /// Searches at most two public repositories and reads one bounded README.
    /// Uses one logical research attempt; no recursive links or code execution.
    ///
    /// # Errors
    /// Rejects invalid queries, oversized/error responses and missing text. Failure
    /// never synthesizes material or a successful retrieval claim.
    pub async fn search(&self, query: &str) -> Result<FetchedLearningReference, ResearchError> {
        self.search_retained(query, Retention::Excerpt).await
    }
    /// Searches the same at-most-two public repositories for a complete bounded README.
    /// Only an entire successfully drained UTF-8 document within the existing 4,096-byte
    /// wire bound may be returned; larger candidates are skipped, never truncated or
    /// relabeled complete. The legacy excerpt API and all transport limits are unchanged.
    /// Completeness proves neither relevance, comprehension nor execution authority.
    /// # Errors
    /// Rejects invalid queries, transport failures and the absence of a complete
    /// bounded document among the original finite alternatives. No extra search occurs.
    pub async fn search_complete(
        &self,
        query: &str,
    ) -> Result<FetchedLearningReference, ResearchError> {
        self.search_retained(query, Retention::Complete).await
    }
    async fn search_retained(
        &self,
        query: &str,
        retention: Retention,
    ) -> Result<FetchedLearningReference, ResearchError> {
        if query.is_empty() || query.len() > QUERY_LIMIT || query.chars().any(char::is_control) {
            return Err(ResearchError::Query);
        }
        let response = self
            .http
            .get(format!("https://{HOST}/search/repositories"))
            .query(&[("q", query), ("per_page", CANDIDATE_LIMIT_TEXT)])
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|_| ResearchError::Unavailable)?;
        let bytes = bounded(response).await?;
        let names = repositories(&bytes)?;
        for name in names {
            let source_url = format!("https://{HOST}/repos/{name}/readme");
            let response = self
                .http
                .get(&source_url)
                .header("Accept", "application/vnd.github.raw+json")
                .header("X-GitHub-Api-Version", "2022-11-28")
                .send()
                .await
                .map_err(|_| ResearchError::Unavailable)?;
            if !response.status().is_success() {
                continue;
            }
            let raw = bounded(response).await?;
            let fetched_at = u64::try_from(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| ResearchError::Content)?
                    .as_millis(),
            )
            .map_err(|_| ResearchError::Content)?;
            if let Some(document) = retained_document(source_url, &raw, fetched_at, retention)? {
                return Ok(document);
            }
        }
        Err(ResearchError::Content)
    }
}
fn retained_document(
    source_url: String,
    raw: &[u8],
    fetched_at_unix_millis: u64,
    retention: Retention,
) -> Result<Option<FetchedLearningReference>, ResearchError> {
    let raw = std::str::from_utf8(raw).map_err(|_| ResearchError::Content)?;
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let end = match retention {
        Retention::Complete if raw.len() > COMPLETE_CONTENT_LIMIT => return Ok(None),
        Retention::Complete => raw.len(),
        Retention::Excerpt => {
            let mut end = raw.len().min(1_600);
            while !raw.is_char_boundary(end) {
                end -= 1;
            }
            end
        }
    };
    let content = raw[..end].to_owned();
    let document = FetchedLearningReference {
        digest: learning_content_digest(&content),
        content,
        source_url,
        truncated: end < raw.len(),
        fetched_at_unix_millis,
    };
    document.validate().map_err(|_| ResearchError::Content)?;
    Ok(Some(document))
}
fn repositories(bytes: &[u8]) -> Result<Vec<String>, ResearchError> {
    let data: Value = serde_json::from_slice(bytes).map_err(|_| ResearchError::Content)?;
    let items = data["items"]
        .as_array()
        .filter(|items| items.len() <= CANDIDATE_LIMIT)
        .ok_or(ResearchError::Content)?;
    let names = items
        .iter()
        .filter(|item| item["private"] == false)
        .filter_map(|item| item["full_name"].as_str())
        .filter(|name| {
            name.len() <= 200
                && name.split('/').count() == 2
                && name.split('/').all(|part| {
                    !part.is_empty()
                        && part != "."
                        && part != ".."
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                })
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if names.is_empty() {
        Err(ResearchError::Content)
    } else {
        Ok(names)
    }
}
async fn bounded(mut response: reqwest_native::Response) -> Result<Vec<u8>, ResearchError> {
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|n| n > RESPONSE_LIMIT as u64)
    {
        return Err(ResearchError::Unavailable);
    }
    let mut bytes = Vec::with_capacity(4_096);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ResearchError::Unavailable)?
    {
        if bytes.len() + chunk.len() > RESPONSE_LIMIT {
            return Err(ResearchError::Capacity);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
fn public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_unspecified()
                && !ip.is_broadcast()
                && !ip.is_multicast()
                && !ip.is_documentation()
                && ip.octets()[0] != 0
        }
        IpAddr::V6(ip) => {
            !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_unique_local()
                && !ip.is_unicast_link_local()
                && !ip.is_multicast()
                && ip
                    .to_ipv4_mapped()
                    .is_none_or(|v4| public_address(v4.into()))
        }
    }
}
/// Bounded read-only source failure, without remote bodies or credentials in errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchError {
    /// Invalid original search query.
    Query,
    /// Destination is outside the public allowlist.
    Destination,
    /// Timeout, transport or HTTP failure.
    Unavailable,
    /// Response exceeded the fixed capacity.
    Capacity,
    /// No usable bounded text/provenance.
    Content,
}
impl fmt::Display for ResearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "public text research failed: {self:?}")
    }
}
impl Error for ResearchError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_private_destinations_and_provider_path_injection() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "::1",
            "fc00::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!public_address(address.parse().expect("address")));
        }
        assert!(repositories(br#"{"items":[{"private":false,"full_name":"../secret"}]}"#).is_err());
        assert!(repositories(br#"{"items":[{"private":true,"full_name":"owner/repo"}]}"#).is_err());
        assert_eq!(
            repositories(br#"{"items":[{"private":false,"full_name":"owner/repo"}]}"#)
                .expect("public"),
            vec!["owner/repo"]
        );
    }

    #[test]
    fn complete_reference_preserves_entire_bounded_utf8_and_original_provenance() {
        // Controlled parser cases, not actual HTTP retrieval evidence.
        for raw in [
            "x".repeat(4_096),
            "界".repeat(1_365),
            "Move, turn, hold.\n".to_owned(),
        ] {
            let url = "https://api.github.com/repos/owner/repo/readme".to_owned();
            let doc = retained_document(url.clone(), raw.as_bytes(), 42, Retention::Complete)
                .expect("bounded reference")
                .expect("whole document");
            assert_eq!(doc.content.as_bytes(), raw.as_bytes());
            assert_eq!(doc.digest, learning_content_digest(&raw));
            assert_eq!(doc.source_url, url);
            assert_eq!(doc.fetched_at_unix_millis, 42);
            assert!(!doc.truncated);
            doc.validate().expect("original wire limits");
        }
    }
    #[test]
    fn complete_reference_never_admits_an_oversized_prefix_or_empty_document() {
        for raw in [
            "x".repeat(4_097),
            "界".repeat(1_366),
            String::new(),
            " \n\t".to_owned(),
        ] {
            assert!(
                retained_document(
                    "https://api.github.com/repos/owner/repo/readme".into(),
                    raw.as_bytes(),
                    42,
                    Retention::Complete
                )
                .expect("candidate skipped")
                .is_none()
            );
        }
        assert!(
            retained_document(
                "https://api.github.com/repos/owner/repo/readme".into(),
                &[0xf0, 0x80],
                42,
                Retention::Complete
            )
            .is_err()
        );
        assert!(
            retained_document(
                "file:///private/source".into(),
                b"finite",
                42,
                Retention::Complete
            )
            .is_err()
        );
        assert!(
            retained_document(
                "https://api.github.com/repos/owner/repo/readme".into(),
                b"finite",
                0,
                Retention::Complete
            )
            .is_err()
        );
    }
    #[test]
    fn legacy_reference_excerpt_and_utf8_boundary_remain_unchanged() {
        for raw in ["x".repeat(4_097), "界".repeat(600)] {
            let doc = retained_document(
                "https://api.github.com/repos/owner/repo/readme".into(),
                raw.as_bytes(),
                42,
                Retention::Excerpt,
            )
            .expect("legacy")
            .expect("excerpt");
            assert!(doc.truncated);
            assert!(doc.content.len() <= 1_600);
            assert_eq!(doc.content.as_bytes(), &raw.as_bytes()[..doc.content.len()]);
            assert_eq!(doc.digest, learning_content_digest(&doc.content));
            assert_eq!(
                doc.content.len(),
                if raw.is_ascii() { 1_600 } else { 1_599 }
            );
        }
    }
}

#[path = "research_observation.rs"]
mod observation;
#[path = "research_observed.rs"]
mod observed;
pub use observation::{ResearchDiagnostics, ResearchFailure, ResearchFailureKind, ResearchStage};

#[path = "research_capabilities.rs"]
mod capabilities;
pub use capabilities::{ResearchCapabilities, ResearchSourceScope};

#[path = "research_recovery.rs"]
mod recovery;
pub use recovery::{ResearchRecoveryGuidance, ResearchRecoveryStrategy};

#[path = "research_document.rs"]
mod document;
#[path = "research_document_fetch.rs"]
mod document_fetch;
pub use document::{
    MAX_RESEARCH_DOCUMENT_BYTES, MAX_RESEARCH_DOCUMENT_SLICE_BYTES, ResearchDocument,
    ResearchDocumentError, ResearchDocumentHandle, ResearchDocumentMetadata, ResearchDocumentSlice,
};
pub use document_fetch::ResearchDocumentFetchFailure;

#[path = "research_reference_review.rs"]
mod reference_review;
pub use reference_review::{ResearchReferenceReview, ResearchRejectedDocument};

#[path = "research_reference_selection.rs"]
mod reference_selection;
pub use reference_selection::ResearchReferenceSelection;
