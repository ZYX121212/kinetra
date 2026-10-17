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
        if query.is_empty() || query.len() > 256 || query.chars().any(char::is_control) {
            return Err(ResearchError::Query);
        }
        let response = self
            .http
            .get(format!("https://{HOST}/search/repositories"))
            .query(&[("q", query), ("per_page", "2")])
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
            let raw = std::str::from_utf8(&raw).map_err(|_| ResearchError::Content)?;
            if raw.trim().is_empty() {
                continue;
            }
            let mut end = raw.len().min(1_600);
            while !raw.is_char_boundary(end) {
                end -= 1;
            }
            let content = raw[..end].to_owned();
            let document = FetchedLearningReference {
                digest: learning_content_digest(&content),
                content,
                source_url,
                truncated: end < raw.len(),
                fetched_at_unix_millis: u64::try_from(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| ResearchError::Content)?
                        .as_millis(),
                )
                .map_err(|_| ResearchError::Content)?,
            };
            document.validate().map_err(|_| ResearchError::Content)?;
            return Ok(document);
        }
        Err(ResearchError::Content)
    }
}
fn repositories(bytes: &[u8]) -> Result<Vec<String>, ResearchError> {
    let data: Value = serde_json::from_slice(bytes).map_err(|_| ResearchError::Content)?;
    let items = data["items"]
        .as_array()
        .filter(|items| items.len() <= 2)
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
}
