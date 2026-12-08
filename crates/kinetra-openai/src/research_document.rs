//! Complete external text held outside model snapshots and read by bounded byte windows.
use super::{QUERY_LIMIT, RESPONSE_LIMIT};
use serde::Serialize;
use std::{error::Error, fmt};
/// Maximum complete document bytes in the separate document API. The legacy
/// FetchedLearningReference/learning-task bound remains 4096 bytes.
pub const MAX_RESEARCH_DOCUMENT_BYTES: usize = RESPONSE_LIMIT;
/// Maximum bytes returned in one local document window; callers still charge
/// their own task/query budgets and may impose a smaller limit.
pub const MAX_RESEARCH_DOCUMENT_SLICE_BYTES: usize = 4096;
/// Immutable content/provenance identity, not an access token or task binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ResearchDocumentHandle(String);
impl ResearchDocumentHandle {
    /// Canonical SHA-256 of this document's versioned identity metadata.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Debug, Clone, Copy, Serialize)]
enum Retention {
    Complete,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum Evidence {
    HistoricalUntrustedText,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum TaskBinding {
    CallerMustBind,
}
#[derive(Debug, Clone, Copy, Serialize)]
enum Authority {
    None,
}
/// Small serializable provenance. It contains no document body and grants no
/// freshness, source authentication, current access, task scope or execution.
#[derive(Debug, Clone, Serialize)]
pub struct ResearchDocumentMetadata {
    version: u8,
    handle: ResearchDocumentHandle,
    query: String,
    source_url: String,
    fetched_at_unix_millis: u64,
    document_bytes: usize,
    content_sha256: String,
    retention: Retention,
    evidence: Evidence,
    task_binding: TaskBinding,
    execution_authority: Authority,
}
impl ResearchDocumentMetadata {
    /// Exact immutable selection for this in-memory document, not authorization.
    #[must_use]
    pub const fn handle(&self) -> &ResearchDocumentHandle {
        &self.handle
    }
    /// Original model/caller query, unchanged by the adapter.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }
    /// Recorded fixed-host README endpoint. Archive restore does not refetch it.
    #[must_use]
    pub fn source_url(&self) -> &str {
        &self.source_url
    }
    /// Client UTC retrieval time; not a publisher timestamp or freshness lease.
    #[must_use]
    pub const fn fetched_at_unix_millis(&self) -> u64 {
        self.fetched_at_unix_millis
    }
    /// Complete retained UTF-8 byte length, never an excerpt length.
    #[must_use]
    pub const fn document_bytes(&self) -> usize {
        self.document_bytes
    }
    /// SHA-256 of the exact complete UTF-8 bytes.
    #[must_use]
    pub fn content_sha256(&self) -> &str {
        &self.content_sha256
    }
}
/// One complete bounded document. This deliberately has no Serialize or Clone
/// implementation: only metadata and explicitly bounded windows enter callers'
/// models/archives. Owners must separately bind storage, task budgets and access.
pub struct ResearchDocument {
    metadata: ResearchDocumentMetadata,
    text: String,
}
impl fmt::Debug for ResearchDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResearchDocument")
            .field("metadata", &self.metadata)
            .finish_non_exhaustive()
    }
}
/// Exact returned byte window linked to the complete immutable document.
/// Reading a window proves neither model consumption nor physical truth.
#[derive(Debug, Clone, Serialize)]
pub struct ResearchDocumentSlice {
    document_handle: ResearchDocumentHandle,
    content_sha256: String,
    offset: usize,
    next_offset: usize,
    returned_bytes: usize,
    document_bytes: usize,
    reaches_end: bool,
    content_utf8: String,
}
impl ResearchDocumentSlice {
    /// Exact UTF-8 bytes returned, at most `MAX_RESEARCH_DOCUMENT_SLICE_BYTES`.
    #[must_use]
    pub fn content_utf8(&self) -> &str {
        &self.content_utf8
    }
    /// Exclusive next UTF-8 byte boundary, not a character count.
    #[must_use]
    pub const fn next_offset(&self) -> usize {
        self.next_offset
    }
    /// Whether this window reaches the complete retained document end.
    #[must_use]
    pub const fn reaches_end(&self) -> bool {
        self.reaches_end
    }
}
/// Local document construction/selection failures; errors contain no remote body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchDocumentError {
    /// Original query or fixed-host provenance is invalid.
    Provenance,
    /// No non-whitespace document was returned.
    Empty,
    /// Complete source exceeds the separate fixed document bound.
    Capacity,
    /// Complete source is not UTF-8.
    InvalidUtf8,
    /// The supplied selection belongs to a different immutable document.
    HandleMismatch,
    /// Zero/oversized byte window, non-boundary offset or insufficient UTF-8 room.
    InvalidWindow,
    /// Identity metadata could not be encoded.
    Identity,
}
impl fmt::Display for ResearchDocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Research document rejected: {self:?}")
    }
}
impl Error for ResearchDocumentError {}
impl ResearchDocument {
    pub(super) fn from_response(
        query: &str,
        url: String,
        at: u64,
        bytes: Vec<u8>,
    ) -> Result<Self, ResearchDocumentError> {
        let name = url
            .strip_prefix("https://api.github.com/repos/")
            .and_then(|s| s.strip_suffix("/readme"));
        let valid = name.is_some_and(|n| {
            n.len() <= 200
                && n.split('/').count() == 2
                && n.split('/').all(|p| {
                    !p.is_empty()
                        && p != "."
                        && p != ".."
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                })
        });
        if !valid
            || at == 0
            || query.is_empty()
            || query.len() > QUERY_LIMIT
            || query.chars().any(char::is_control)
        {
            return Err(ResearchDocumentError::Provenance);
        }
        if bytes.len() > MAX_RESEARCH_DOCUMENT_BYTES {
            return Err(ResearchDocumentError::Capacity);
        }
        let text = String::from_utf8(bytes).map_err(|_| ResearchDocumentError::InvalidUtf8)?;
        if text.trim().is_empty() {
            return Err(ResearchDocumentError::Empty);
        }
        let digest = kinetra_protocol::learning_content_digest(&text);
        let identity = serde_json::json!({"version":1,"query":query,"source_url":url,"fetched_at_unix_millis":at,"document_bytes":text.len(),"content_sha256":digest});
        let encoded =
            serde_json::to_string(&identity).map_err(|_| ResearchDocumentError::Identity)?;
        let metadata = ResearchDocumentMetadata {
            version: 1,
            handle: ResearchDocumentHandle(kinetra_protocol::learning_content_digest(&encoded)),
            query: query.into(),
            source_url: url,
            fetched_at_unix_millis: at,
            document_bytes: text.len(),
            content_sha256: digest,
            retention: Retention::Complete,
            evidence: Evidence::HistoricalUntrustedText,
            task_binding: TaskBinding::CallerMustBind,
            execution_authority: Authority::None,
        };
        Ok(Self { metadata, text })
    }
    /// Owns a complete legacy fetch as an unactivated document for explicit review.
    /// Does not refetch, renew original retrieval time or assert task/relevance binding.
    /// # Errors
    /// Rejects a truncated/invalid legacy fetch, invalid original query/provenance,
    /// whitespace-only text, or inconsistent complete-source bounds.
    pub fn from_complete_reference(
        query: &str,
        reference: &kinetra_protocol::FetchedLearningReference,
    ) -> Result<Self, ResearchDocumentError> {
        reference
            .validate()
            .map_err(|_| ResearchDocumentError::Provenance)?;
        if reference.truncated {
            return Err(ResearchDocumentError::Provenance);
        }
        Self::from_response(
            query,
            reference.source_url.clone(),
            reference.fetched_at_unix_millis,
            reference.content.as_bytes().to_vec(),
        )
    }
    /// Restores complete bytes from an explicitly selected untrusted archive.
    /// This verifies exact metadata/identity/byte integrity only, NOT original
    /// retrieval, producer, current access, task scope or execution permission.
    /// It performs no I/O, query, budget reservation or historical time renewal.
    /// # Errors
    /// Rejects metadata over 4096 bytes, duplicate/unknown/changed fields, a changed
    /// digest/handle/body, invalid provenance or the fixed complete-document limit.
    pub fn restore_complete(
        metadata_json: &str,
        bytes: Vec<u8>,
    ) -> Result<Self, ResearchDocumentError> {
        if metadata_json.len() > 4096 {
            return Err(ResearchDocumentError::Provenance);
        }
        let value = crate::json::decode(metadata_json.as_bytes())
            .map_err(|_| ResearchDocumentError::Identity)?;
        let query = value["query"]
            .as_str()
            .ok_or(ResearchDocumentError::Provenance)?;
        let url = value["source_url"]
            .as_str()
            .ok_or(ResearchDocumentError::Provenance)?;
        let at = value["fetched_at_unix_millis"]
            .as_u64()
            .ok_or(ResearchDocumentError::Provenance)?;
        let document = Self::from_response(query, url.into(), at, bytes)?;
        if serde_json::to_value(document.metadata()).map_err(|_| ResearchDocumentError::Identity)?
            != value
        {
            return Err(ResearchDocumentError::Identity);
        }
        Ok(document)
    }
    /// Metadata only; document bytes remain owned here until explicitly read.
    #[must_use]
    pub const fn metadata(&self) -> &ResearchDocumentMetadata {
        &self.metadata
    }
    /// Reads one exact local historical byte window without network or task renewal.
    /// # Errors
    /// Rejects a different handle, zero/excess window, invalid UTF-8 offset or a
    /// window too small to return the next complete character. EOF is explicit.
    pub fn read_slice(
        &self,
        handle: &ResearchDocumentHandle,
        offset: usize,
        maximum_bytes: usize,
    ) -> Result<ResearchDocumentSlice, ResearchDocumentError> {
        if *handle != self.metadata.handle {
            return Err(ResearchDocumentError::HandleMismatch);
        }
        if maximum_bytes == 0
            || maximum_bytes > MAX_RESEARCH_DOCUMENT_SLICE_BYTES
            || offset > self.text.len()
            || !self.text.is_char_boundary(offset)
        {
            return Err(ResearchDocumentError::InvalidWindow);
        }
        let mut end = offset
            .checked_add(maximum_bytes)
            .ok_or(ResearchDocumentError::InvalidWindow)?
            .min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        if end == offset && offset < self.text.len() {
            return Err(ResearchDocumentError::InvalidWindow);
        }
        Ok(ResearchDocumentSlice {
            document_handle: handle.clone(),
            content_sha256: self.metadata.content_sha256.clone(),
            offset,
            next_offset: end,
            returned_bytes: end - offset,
            document_bytes: self.text.len(),
            reaches_end: end == self.text.len(),
            content_utf8: self.text[offset..end].into(),
        })
    }
}
#[cfg(test)]
#[path = "research_document_tests.rs"]
mod tests;
