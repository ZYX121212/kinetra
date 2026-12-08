//! Explicit excerpt identity linked to a complete immutable source, without activation.
use super::document::{
    ResearchDocument, ResearchDocumentError, ResearchDocumentMetadata, ResearchDocumentSlice,
};
use serde::Serialize;
use serde_json::json;

/// One explicit nonempty UTF-8 selection from a separately retained complete source.
///
/// This is inspection evidence, not a `FetchedLearningReference`, relevance verdict,
/// task binding, read receipt, or permission. Creating/restoring it performs no IO,
/// charges no budget, and does not prove model consumption. A caller must separately
/// check task ownership, reserve work, retain the complete source and validate any
/// later candidate. The legacy 4096-byte reference admission is unchanged.
#[derive(Debug, Serialize)]
pub struct ResearchReferenceSelection {
    version: u8,
    source: ResearchDocumentMetadata,
    excerpt: ResearchDocumentSlice,
    selection_id: String,
}
impl ResearchReferenceSelection {
    /// SHA-256 of the canonical version, complete-source metadata and exact excerpt.
    /// It identifies this selection only; it is not an activated reference ID.
    #[must_use]
    pub fn selection_id(&self) -> &str {
        &self.selection_id
    }

    /// Complete-source provenance, including the unchanged original body digest/time.
    #[must_use]
    pub const fn source(&self) -> &ResearchDocumentMetadata {
        &self.source
    }

    /// Exact byte range and content; an interior excerpt is never relabeled a prefix.
    #[must_use]
    pub const fn excerpt(&self) -> &ResearchDocumentSlice {
        &self.excerpt
    }
}
impl ResearchDocument {
    /// Selects at most 4096 exact bytes from this complete source for explicit review.
    /// UTF-8 boundaries follow `read_slice`; no source time or content is rewritten.
    ///
    /// # Errors
    /// Rejects a foreign handle, invalid/beyond-boundary window, EOF, or whitespace-only
    /// excerpt. Selection does not activate a reference or assert movement relevance.
    pub fn select_reference_excerpt(
        &self,
        handle: &super::document::ResearchDocumentHandle,
        offset: usize,
        maximum_bytes: usize,
    ) -> Result<ResearchReferenceSelection, ResearchDocumentError> {
        let excerpt = self.read_slice(handle, offset, maximum_bytes)?;
        if excerpt.content_utf8().trim().is_empty() {
            return Err(ResearchDocumentError::Empty);
        }
        let source = self.metadata().clone();
        let identity = json!({"version":1,"source":source,"excerpt":excerpt});
        let selection_id = kinetra_protocol::learning_content_digest(&identity.to_string());
        Ok(ResearchReferenceSelection {
            version: 1,
            source,
            excerpt,
            selection_id,
        })
    }

    /// Builds an explicit v6 reference from exact bytes of this complete source.
    /// The caller must first bind the task pin and reserve the original query.
    /// This performs no IO and asserts neither relevance nor model understanding.
    /// # Errors
    /// Rejects a foreign source handle, invalid/empty window or inconsistent identity.
    pub fn selected_learning_reference(
        &self,
        request: &kinetra_protocol::LearningResearchRead,
    ) -> Result<kinetra_protocol::SelectedLearningReference, ResearchDocumentError> {
        if request.handle() != self.metadata().handle().as_str() {
            return Err(ResearchDocumentError::HandleMismatch);
        }
        let selected = self.select_reference_excerpt(
            self.metadata().handle(),
            request.offset() as usize,
            usize::from(request.maximum_bytes()),
        )?;
        let m = self.metadata();
        let source = kinetra_protocol::LearningResearchSource::new(
            m.query(),
            m.source_url(),
            m.fetched_at_unix_millis(),
            u32::try_from(m.document_bytes()).map_err(|_| ResearchDocumentError::Capacity)?,
            m.content_sha256(),
        )
        .map_err(|_| ResearchDocumentError::Identity)?;
        kinetra_protocol::SelectedLearningReference::new(
            request.clone(),
            source,
            selected.excerpt().content_utf8(),
        )
        .map_err(|_| ResearchDocumentError::Identity)
    }

    /// Rechecks an archived selection against this separately restored complete source.
    /// No caller-supplied excerpt, digest, offset, time, or unknown field is trusted.
    /// Whitespace/key ordering in JSON does not affect identity. No files are opened.
    ///
    /// # Errors
    /// Rejects more than 32768 encoded bytes, duplicate/unknown fields, mismatched
    /// source metadata, substituted excerpt bytes/ranges/digest, or an invalid window.
    pub fn restore_reference_selection(
        &self,
        selection_json: &str,
    ) -> Result<ResearchReferenceSelection, ResearchDocumentError> {
        if selection_json.len() > kinetra_protocol::MAX_LEARNING_SIM_FRAME_BYTES {
            return Err(ResearchDocumentError::Capacity);
        }
        let original = crate::json::decode(selection_json.as_bytes())
            .map_err(|_| ResearchDocumentError::Identity)?;
        let integer = |key| {
            original["excerpt"][key]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(ResearchDocumentError::InvalidWindow)
        };
        let selection = self.select_reference_excerpt(
            self.metadata().handle(),
            integer("offset")?,
            integer("returned_bytes")?,
        )?;
        if serde_json::to_value(&selection).map_err(|_| ResearchDocumentError::Identity)?
            != original
        {
            return Err(ResearchDocumentError::Identity);
        }
        Ok(selection)
    }
}

#[cfg(test)]
#[path = "research_reference_selection_tests.rs"]
mod tests;
