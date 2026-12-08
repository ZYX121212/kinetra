//! Explicit complete-source identity and selected bytes, never a fetched-full-body claim.
use super::{LearningResearchRead, LearningWireError, learning_content_digest};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Adapter provenance for a complete retained source; integrity is not authentication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SourceFields", into = "SourceFields")]
pub struct LearningResearchSource(SourceFields);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceFields {
    query: String,
    source_url: String,
    fetched_at_unix_millis: u64,
    document_bytes: u32,
    content_sha256: String,
}
impl LearningResearchSource {
    /// Retains original complete-source identity without renewing its time.
    /// # Errors
    /// Rejects malformed provenance, empty/excessive source size and invalid digests.
    pub fn new(
        query: &str,
        url: &str,
        at: u64,
        bytes: u32,
        digest: &str,
    ) -> Result<Self, LearningWireError> {
        if query.is_empty()
            || query.len() > 256
            || query.chars().any(char::is_control)
            || !url.starts_with("https://")
            || url.len() > 2048
            || url.chars().any(char::is_whitespace)
            || at == 0
            || !(1..=65536).contains(&bytes)
            || !canonical(digest)
        {
            return Err(LearningWireError);
        }
        Ok(Self(SourceFields {
            query: query.into(),
            source_url: url.into(),
            fetched_at_unix_millis: at,
            document_bytes: bytes,
            content_sha256: digest.into(),
        }))
    }
    fn handle(&self) -> String {
        learning_content_digest(&json!({"version":1,"query":self.0.query,"source_url":self.0.source_url,"fetched_at_unix_millis":self.0.fetched_at_unix_millis,"document_bytes":self.0.document_bytes,"content_sha256":self.0.content_sha256}).to_string())
    }
    /// Original source URL; access policy and complete body verification belong to the adapter.
    #[must_use]
    pub fn source_url(&self) -> &str {
        &self.0.source_url
    }
}
impl TryFrom<SourceFields> for LearningResearchSource {
    type Error = LearningWireError;
    fn try_from(f: SourceFields) -> Result<Self, Self::Error> {
        Self::new(
            &f.query,
            &f.source_url,
            f.fetched_at_unix_millis,
            f.document_bytes,
            &f.content_sha256,
        )
    }
}
impl From<LearningResearchSource> for SourceFields {
    fn from(s: LearningResearchSource) -> Self {
        s.0
    }
}

/// An explicitly chosen excerpt linked to a complete retained source and original query.
/// This is a distinct v6 reference, not a legacy fetched full document or prefix.
/// The adapter must verify complete original bytes, task pin and paid reservation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct SelectedLearningReference(Fields);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    version: u8,
    selection: LearningResearchRead,
    source: LearningResearchSource,
    content: String,
    next_offset: u32,
    digest: String,
    selection_id: String,
}
impl SelectedLearningReference {
    /// Binds exact excerpt bytes/range to the original immutable document identity.
    /// # Errors
    /// Rejects mismatched handles, empty text, excess payload or out-of-source ranges.
    /// It cannot independently prove that these bytes occurred in the remote source.
    pub fn new(
        selection: LearningResearchRead,
        source: LearningResearchSource,
        content: &str,
    ) -> Result<Self, LearningWireError> {
        let length = u32::try_from(content.len()).map_err(|_| LearningWireError)?;
        let next_offset = selection
            .offset()
            .checked_add(length)
            .ok_or(LearningWireError)?;
        if source.handle() != selection.handle()
            || content.trim().is_empty()
            || length > u32::from(selection.maximum_bytes())
            || next_offset > source.0.document_bytes
        {
            return Err(LearningWireError);
        }
        let identity = json!({"version":1,"selection":selection,"source":source,"content":content,"next_offset":next_offset});
        let selection_id = learning_content_digest(&identity.to_string());
        let digest = learning_content_digest(content);
        Ok(Self(Fields {
            version: 1,
            selection,
            source,
            content: content.into(),
            next_offset,
            digest,
            selection_id,
        }))
    }
    /// Original charged selection; it grants no authority by itself.
    #[must_use]
    pub const fn selection(&self) -> &LearningResearchRead {
        &self.0.selection
    }
    /// Complete-source provenance, distinct from this excerpt's identity.
    #[must_use]
    pub const fn source(&self) -> &LearningResearchSource {
        &self.0.source
    }
    /// Exact selected text, at most4096 bytes, never relabeled a complete source.
    #[must_use]
    pub fn content(&self) -> &str {
        &self.0.content
    }
    /// SHA-256 of the exact selected UTF-8 bytes, used by the domain candidate.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.0.digest
    }
    /// Whether the selected bytes cover the complete retained source, not model reading.
    #[must_use]
    pub fn covers_complete_source(&self) -> bool {
        self.0.selection.offset() == 0 && self.0.next_offset == self.0.source.0.document_bytes
    }
    /// Canonical identity covering complete-source provenance, exact selection and bytes.
    /// Distinct from the content digest and never an execution permission.
    #[must_use]
    pub fn selection_id(&self) -> &str {
        &self.0.selection_id
    }
}
impl TryFrom<Fields> for SelectedLearningReference {
    type Error = LearningWireError;
    fn try_from(f: Fields) -> Result<Self, Self::Error> {
        let value = Self::new(f.selection.clone(), f.source.clone(), &f.content)?;
        if value.0 != f {
            return Err(LearningWireError);
        }
        Ok(value)
    }
}
impl From<SelectedLearningReference> for Fields {
    fn from(s: SelectedLearningReference) -> Self {
        s.0
    }
}
fn canonical(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> SelectedLearningReference {
        let source = LearningResearchSource::new(
            "dance",
            "https://api.github.com/repos/owner/repo/readme",
            42,
            8192,
            &"1".repeat(64),
        )
        .expect("source");
        let selection =
            LearningResearchRead::new(&source.handle(), 1, 0, &"2".repeat(64), 512, 512)
                .expect("selection");
        SelectedLearningReference::new(selection, source, "turn and pause 中文")
            .expect("selected exact bytes are adapter assertions")
    }
    #[test]
    fn selected_reference_is_explicit_v6_and_preserves_interior_range() {
        let reference = fixture();
        assert_eq!(
            reference.digest(),
            learning_content_digest(reference.content())
        );
        let selected = reference.selection();
        let another = LearningResearchRead::new(
            selected.handle(),
            1,
            0,
            &"3".repeat(64),
            selected.offset(),
            selected.maximum_bytes(),
        )
        .expect("different original pin");
        let another = SelectedLearningReference::new(
            another,
            reference.source().clone(),
            reference.content(),
        )
        .expect("another selection identity");
        assert_eq!(reference.digest(), another.digest());
        assert_ne!(reference.selection_id(), another.selection_id());

        let text =
            crate::encode_learning_sim_command(crate::LearningSimCommand::SelectedReference {
                document: reference.clone(),
                query_ordinal: 1,
            })
            .expect("v6 encode");
        let mut value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(value["version"], 6);
        assert_eq!(value["command"]["document"]["selection"]["offset"], 512);
        assert!(matches!(
            crate::decode_learning_sim_command(&text),
            Ok(crate::LearningSimCommand::SelectedReference { .. })
        ));
        value["version"] = json!(1);
        assert!(crate::decode_learning_sim_command(&value.to_string()).is_err());
        assert!(
            serde_json::to_value(reference)
                .expect("wire")
                .get("truncated")
                .is_none()
        );
    }
    #[test]
    fn selected_identity_rejects_rewritten_source_ranges_digest_and_authority() {
        let value = serde_json::to_value(fixture()).expect("wire");
        for (path, replacement) in [
            (vec!["version"], json!(2)),
            (vec!["digest"], json!("0".repeat(64))),
            (vec!["selection_id"], json!("0".repeat(64))),
            (vec!["content"], json!("invented")),
            (vec!["next_offset"], json!(1000)),
            (vec!["source", "query"], json!("another query")),
            (vec!["source", "document_bytes"], json!(65537)),
            (vec!["source", "fetched_at_unix_millis"], json!(43)),
            (vec!["source", "content_sha256"], json!("3".repeat(64))),
            (vec!["selection", "offset"], json!(513)),
            (vec!["selection", "pin_sha256"], json!("4".repeat(64))),
            (vec!["permit"], json!(true)),
        ] {
            let mut changed = value.clone();
            let mut target = &mut changed;
            for key in &path[..path.len() - 1] {
                target = &mut target[*key];
            }
            target[path[path.len() - 1]] = replacement;
            assert!(
                serde_json::from_value::<SelectedLearningReference>(changed).is_err(),
                "{path:?}"
            );
        }
        let r = fixture();
        assert!(
            SelectedLearningReference::new(
                r.selection().clone(),
                r.source().clone(),
                &"x".repeat(513)
            )
            .is_err()
        );
        assert!(
            SelectedLearningReference::new(r.selection().clone(), r.source().clone(), "  ")
                .is_err()
        );
    }
}

/// A bounded model interpretation linked to a literal source passage, never trusted semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ReviewFields", into = "ReviewFields")]
pub struct LearningReferenceReview(ReviewFields);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewFields {
    selection: LearningResearchRead,
    quoted_text: String,
    movement_idea: String,
    body_adaptation: String,
}
impl LearningReferenceReview {
    /// Records explicit source selection and bounded untrusted interpretation.
    /// # Errors
    /// Rejects blank or oversized quote/idea/adaptation; source membership is checked separately.
    pub fn new(
        selection: LearningResearchRead,
        quote: &str,
        idea: &str,
        adaptation: &str,
    ) -> Result<Self, LearningWireError> {
        if [quote, idea, adaptation]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 512)
        {
            return Err(LearningWireError);
        }
        Ok(Self(ReviewFields {
            selection,
            quoted_text: quote.into(),
            movement_idea: idea.into(),
            body_adaptation: adaptation.into(),
        }))
    }
    /// Original exact charged selection; this grants no access or execution.
    #[must_use]
    pub const fn selection(&self) -> &LearningResearchRead {
        &self.0.selection
    }
    /// Verifies only identity and literal quote membership, never meaning or usefulness.
    /// # Errors
    /// Rejects a different selected source/range or an invented quote.
    pub fn validate_for(
        &self,
        document: &SelectedLearningReference,
    ) -> Result<(), LearningWireError> {
        if self.selection() != document.selection()
            || !document.content().contains(&self.0.quoted_text)
        {
            return Err(LearningWireError);
        }
        Ok(())
    }
}
impl TryFrom<ReviewFields> for LearningReferenceReview {
    type Error = LearningWireError;
    fn try_from(f: ReviewFields) -> Result<Self, Self::Error> {
        Self::new(
            f.selection,
            &f.quoted_text,
            &f.movement_idea,
            &f.body_adaptation,
        )
    }
}
impl From<LearningReferenceReview> for ReviewFields {
    fn from(r: LearningReferenceReview) -> Self {
        r.0
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    #[test]
    fn reviewed_quote_is_literal_bounded_and_explicitly_v7_without_semantic_authority() {
        let source = LearningResearchSource::new(
            "movement",
            "https://api.github.com/repos/owner/repo/readme",
            42,
            9000,
            &"1".repeat(64),
        )
        .expect("source");
        let request = LearningResearchRead::new(&source.handle(), 1, 0, &"2".repeat(64), 512, 512)
            .expect("selection");
        let document =
            SelectedLearningReference::new(request.clone(), source, "Turn gently, pause, return.")
                .expect("excerpt");
        let review = LearningReferenceReview::new(
            request.clone(),
            "pause",
            "bounded direction changes",
            "planar translations and pauses",
        )
        .expect("untrusted model interpretation");
        assert!(review.validate_for(&document).is_ok());
        let fake =
            LearningReferenceReview::new(request.clone(), "invented quote", "idea", "adaptation")
                .expect("shape only");
        assert!(fake.validate_for(&document).is_err());
        for (quote, idea, adaptation) in [
            (" ", "idea", "body"),
            ("quote", "", "body"),
            ("quote", "idea", ""),
        ] {
            assert!(
                LearningReferenceReview::new(request.clone(), quote, idea, adaptation).is_err()
            );
        }
        assert!(LearningReferenceReview::new(request, "quote", &"x".repeat(513), "body").is_err());
        let encoded =
            crate::encode_learning_sim_command(crate::LearningSimCommand::ReviewedReference {
                document,
                review,
                query_ordinal: 1,
            })
            .expect("v7 frame");
        let mut wire: serde_json::Value = serde_json::from_str(&encoded).expect("JSON");
        assert_eq!(wire["version"], 7);
        assert!(crate::decode_learning_sim_command(&encoded).is_ok());
        wire["version"] = json!(6);
        assert!(crate::decode_learning_sim_command(&wire.to_string()).is_err());
        wire["version"] = json!(7);
        wire["command"]["review"]["permit"] = json!(true);
        assert!(crate::decode_learning_sim_command(&wire.to_string()).is_err());
    }
}
