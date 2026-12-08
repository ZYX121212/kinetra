//! Independently versioned local simulation learning DTOs; no actuator authority.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{error::Error, fmt};

/// Local learning command version; does not change the existing Agent schema.
pub const LEARNING_SIM_VERSION: u32 = 1;
/// Maximum complete local input frame, checked before JSON allocation.
pub const MAX_LEARNING_SIM_FRAME_BYTES: usize = 32_768;
/// Complete local v3 Context reply ceiling, including archive and original source materials.
pub const MAX_LEARNING_CONTEXT_REPLY_BYTES: usize = 256 * 1024;

/// One integer-valued body-relative proposal; conversion is performed by the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DanceCueInput {
    /// Body-relative x offset in millimeters.
    pub x_mm: i32,
    /// Body-relative y offset in millimeters.
    pub y_mm: i32,
    /// Body-relative heading in milliradians.
    pub heading_milliradians: i32,
    /// Latest arrival offset from start in milliseconds.
    pub arrive_ms: u32,
    /// Stationary hold after the nominal arrival in milliseconds.
    pub hold_ms: u32,
}
/// Model candidate without device, authority, source-time or execution fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DanceCandidateInput {
    /// Digest of an actually supplied reference document.
    pub reference_id: String,
    /// Proposed targets; starter integration admits at most six cues.
    pub cues: Vec<DanceCueInput>,
}
impl DanceCandidateInput {
    /// Checks fixed starter wire bounds before owner-side semantic validation.
    ///
    /// # Errors
    /// Rejects noncanonical reference IDs, excess cues, offsets and timing bounds.
    pub fn validate(&self) -> Result<(), LearningWireError> {
        if self.reference_id.len() != 64
            || !self
                .reference_id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !(2..=6).contains(&self.cues.len())
            || self.cues.iter().any(|cue| {
                cue.x_mm.unsigned_abs() > 500
                    || cue.y_mm.unsigned_abs() > 500
                    || cue.heading_milliradians.unsigned_abs() > 500
                    || cue.arrive_ms == 0
                    || cue.arrive_ms > 60_000
                    || cue.hold_ms > 10_000
            })
        {
            return Err(LearningWireError);
        }
        Ok(())
    }
}
/// Bounded bytes actually fetched by the non-control read-only source adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FetchedLearningReference {
    /// Actual read-only request URL, not a model-generated retrieval claim.
    pub source_url: String,
    /// Exact retained text; `truncated` distinguishes a prefix from the full fetched body.
    /// Never interpreted as commands or execution authority.
    pub content: String,
    /// Original UTC retrieval timestamp supplied by the adapter.
    pub fetched_at_unix_millis: u64,
    /// Whether the adapter retained only a prefix of the fetched material.
    pub truncated: bool,
    /// SHA-256 identity of these retained bytes.
    pub digest: String,
}
impl FetchedLearningReference {
    /// Checks retained byte identity and fixed provenance shape.
    ///
    /// # Errors
    /// Rejects empty/oversized content, invalid HTTPS URL/time or substituted digest.
    pub fn validate(&self) -> Result<(), LearningWireError> {
        if self.content.is_empty()
            || self.content.len() > 4_096
            || self.source_url.len() > 2_048
            || !self.source_url.starts_with("https://")
            || self.source_url.chars().any(char::is_whitespace)
            || self.fetched_at_unix_millis == 0
            || self.digest != learning_content_digest(&self.content)
        {
            return Err(LearningWireError);
        }
        Ok(())
    }
}
/// Computes the content identity of the exact retained UTF-8 bytes.
#[must_use]
pub fn learning_content_digest(content: &str) -> String {
    Sha256::digest(content.as_bytes())
        .iter()
        .flat_map(|byte| {
            let hex = b"0123456789abcdef";
            [
                char::from(hex[usize::from(byte >> 4)]),
                char::from(hex[usize::from(byte & 15)]),
            ]
        })
        .collect()
}
#[path = "learning_evidence.rs"]
mod evidence;
pub use evidence::{LearningEvidenceRequest, MAX_LEARNING_EVIDENCE_SLICE_BYTES};
#[path = "learning_research_read.rs"]
mod research_read;
pub use research_read::LearningResearchRead;
#[path = "learning_selected_reference.rs"]
mod selected_reference;
pub use selected_reference::{
    LearningReferenceReview, LearningResearchSource, SelectedLearningReference,
};

/// Semantic local simulation commands; coordinates occur only in new candidates.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum LearningSimCommand {
    /// Read current independent body limits and goal.
    Body,
    /// Burn an original model attempt before network IO.
    Model,
    /// Burn a read-only research attempt before network IO.
    Search,
    /// Retain an actually fetched, digest-checked document.
    Reference {
        /// Retained document.
        document: FetchedLearningReference,
    },
    /// Retain an explicitly selected excerpt under its original paid query; local v6.
    SelectedReference {
        /// Complete-source-linked exact excerpt; never a full-fetch claim.
        document: SelectedLearningReference,
        /// Original Worker research query ordinal, never a fresh allowance.
        query_ordinal: u16,
    },
    /// Explicit v7 reviewed source selection; the interpretation remains untrusted data.
    ReviewedReference {
        /// Exact source-linked excerpt.
        document: SelectedLearningReference,
        /// Literal quote and bounded model interpretation, without semantic authority.
        review: LearningReferenceReview,
        /// Original paid Worker query ordinal.
        query_ordinal: u16,
    },
    /// Submit a bounded reference-linked candidate.
    Candidate {
        /// Model proposal, never executable code.
        proposal: DanceCandidateInput,
    },
    /// Burn a schema-rejected candidate attempt without device work.
    RejectedCandidate,
    /// Run an isolated trial under the original immutable revision.
    Trial {
        /// Original candidate revision.
        revision: u64,
    },
    /// Execute a currently trial-verified candidate on the persistent formal owner.
    Execute {
        /// Original candidate revision.
        revision: u64,
    },
    /// Read historical memory under the original learning task query budget.
    /// This extension uses local frame version 2; it grants no execution authority.
    Memory {
        /// Bounded literal search terms, never a path, URL or command.
        query: String,
    },
    /// Capture original learning context through bounded ordinary source IO.
    /// This read-only extension uses local frame version 3 and the original query ledger.
    Context,
    /// Recheck and read an original Context source under the same query ledger.
    /// Local version 4; never grants authority or refreshes the original observation.
    Evidence {
        /// Validated original selection; the owner independently checks availability.
        request: LearningEvidenceRequest,
    },
    /// Charge an external-document read to the original query ledger. Local version5.
    /// The owner does not read files, authenticate sources or grant execution.
    ResearchRead {
        /// Closed historical document selection, never a file path.
        request: LearningResearchRead,
    },
    /// Independent cancellation; no model or query quota needed.
    Stop,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    command: LearningSimCommand,
}
/// Encodes a bounded versioned local frame; callers append one newline.
///
/// # Errors
/// Rejects serialization failure or oversized output.
pub fn encode_learning_sim_command(
    command: LearningSimCommand,
) -> Result<String, LearningWireError> {
    if let LearningSimCommand::Memory { query } = &command {
        kinetra_core::MemorySearchTerms::new(query).map_err(|_| LearningWireError)?;
    }
    let text = serde_json::to_string(&Envelope {
        version: match command {
            LearningSimCommand::Memory { .. } => 2,
            LearningSimCommand::Context => 3,
            LearningSimCommand::Evidence { .. } => 4,
            LearningSimCommand::ResearchRead { .. } => 5,
            LearningSimCommand::SelectedReference { .. } => 6,
            LearningSimCommand::ReviewedReference { .. } => 7,
            _ => LEARNING_SIM_VERSION,
        },
        command,
    })
    .map_err(|_| LearningWireError)?;
    if text.len() > MAX_LEARNING_SIM_FRAME_BYTES {
        return Err(LearningWireError);
    }
    Ok(text)
}
/// Decodes only the explicit local protocol version within its byte capacity.
///
/// # Errors
/// Rejects unknown fields, versions, malformed JSON and oversized frames.
pub fn decode_learning_sim_command(text: &str) -> Result<LearningSimCommand, LearningWireError> {
    if text.len() > MAX_LEARNING_SIM_FRAME_BYTES {
        return Err(LearningWireError);
    }
    let envelope: Envelope = serde_json::from_str(text).map_err(|_| LearningWireError)?;
    // Internally tagged unit variants otherwise discard extra map fields despite
    // deny_unknown_fields. Require semantic roundtrip before accepting any command.
    let supplied: serde_json::Value = serde_json::from_str(text).map_err(|_| LearningWireError)?;
    let retained = serde_json::to_value(&envelope).map_err(|_| LearningWireError)?;
    if supplied != retained {
        return Err(LearningWireError);
    }

    let expected = match &envelope.command {
        LearningSimCommand::Memory { query } => {
            kinetra_core::MemorySearchTerms::new(query).map_err(|_| LearningWireError)?;
            2
        }
        LearningSimCommand::Context => 3,
        LearningSimCommand::Evidence { .. } => 4,
        LearningSimCommand::ResearchRead { .. } => 5,
        LearningSimCommand::SelectedReference { .. } => 6,
        LearningSimCommand::ReviewedReference { .. } => 7,
        _ => LEARNING_SIM_VERSION,
    };
    if envelope.version != expected {
        return Err(LearningWireError);
    }
    Ok(envelope.command)
}
/// Malformed or out-of-bound local learning frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningWireError;
impl fmt::Display for LearningWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid bounded learning frame")
    }
}
impl Error for LearningWireError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_closed_schema_reject_ambiguous_authority() {
        for text in [
            r#"{"version":2,"command":{"type":"stop"}}"#,
            r#"{"version":1,"version":1,"command":{"type":"stop"}}"#,
            r#"{"version":1,"command":{"type":"execute","revision":1,"permit":true}}"#,
            r#"{"version":1,"command":{"type":"trial","revision":1,"revision":2}}"#,
        ] {
            assert!(decode_learning_sim_command(text).is_err(), "{text}");
        }
        let text = encode_learning_sim_command(LearningSimCommand::Stop).expect("encode");
        assert!(matches!(
            decode_learning_sim_command(&text),
            Ok(LearningSimCommand::Stop)
        ));
        assert!(
            decode_learning_sim_command(&" ".repeat(MAX_LEARNING_SIM_FRAME_BYTES + 1)).is_err()
        );
    }
    #[test]
    fn learning_memory_uses_explicit_v2_without_reinterpreting_v1_or_authority() {
        let text = encode_learning_sim_command(LearningSimCommand::Memory {
            query: "stopped-motion-v1".into(),
        })
        .expect("bounded read");
        assert!(text.contains("\"version\":2"));
        assert!(
            matches!(decode_learning_sim_command(&text), Ok(LearningSimCommand::Memory { query }) if query == "stopped-motion-v1")
        );
        for text in [
            r#"{"version":1,"command":{"type":"memory","query":"history"}}"#,
            r#"{"version":2,"command":{"type":"memory","query":"history","robot":77}}"#,
            r#"{"version":2,"command":{"type":"memory","query":"history","query":"other"}}"#,
            r#"{"version":2,"command":{"type":"body"}}"#,
        ] {
            assert!(decode_learning_sim_command(text).is_err());
        }
        for query in ["x".repeat(257), "bad\nquery".into()] {
            assert!(encode_learning_sim_command(LearningSimCommand::Memory { query }).is_err());
        }
    }
    #[test]
    fn learning_context_uses_only_explicit_v3_and_never_accepts_caller_scope_or_authority() {
        let text = encode_learning_sim_command(LearningSimCommand::Context).expect("context frame");
        assert_eq!(text, r#"{"version":3,"command":{"type":"context"}}"#);
        assert!(matches!(
            decode_learning_sim_command(&text),
            Ok(LearningSimCommand::Context)
        ));
        for raw in [
            r#"{"version":1,"command":{"type":"context"}}"#,
            r#"{"version":2,"command":{"type":"context"}}"#,
            r#"{"version":3,"command":{"type":"body"}}"#,
            r#"{"version":3,"command":{"type":"memory","query":"history"}}"#,
            r#"{"version":3,"command":{"type":"context","task":"other"}}"#,
            r#"{"version":3,"command":{"type":"context","permit":true}}"#,
            r#"{"version":1,"command":{"type":"body","task":"other"}}"#,
            r#"{"version":1,"command":{"type":"model","permit":true}}"#,
            r#"{"version":1,"command":{"type":"search","url":"https://example.org/"}}"#,
            r#"{"version":1,"command":{"type":"stop","permit":true}}"#,
        ] {
            assert!(decode_learning_sim_command(raw).is_err(), "{raw}");
        }
    }
    #[test]
    fn retained_bytes_must_match_digest_and_original_time() {
        let mut document = FetchedLearningReference {
            source_url: "https://example.org/fixture".into(),
            content: "untrusted fixture".into(),
            fetched_at_unix_millis: 1,
            truncated: false,
            digest: learning_content_digest("untrusted fixture"),
        };
        assert!(document.validate().is_ok());
        document.content.push('!');
        assert!(document.validate().is_err());
        document.digest = learning_content_digest(&document.content);
        document.fetched_at_unix_millis = 0;
        assert!(document.validate().is_err());
    }
    #[test]
    fn integer_proposals_reject_extremes_and_excess_capacity() {
        let cue = DanceCueInput {
            x_mm: 100,
            y_mm: 0,
            heading_milliradians: 0,
            arrive_ms: 2000,
            hold_ms: 200,
        };
        let mut candidate = DanceCandidateInput {
            reference_id: learning_content_digest("fixture"),
            cues: vec![cue.clone(), cue],
        };
        assert!(candidate.validate().is_ok());
        candidate.cues[0].x_mm = i32::MIN;
        assert!(candidate.validate().is_err());
        candidate.cues[0].x_mm = 100;
        candidate.cues = vec![candidate.cues[0].clone(); 7];
        assert!(candidate.validate().is_err());
    }
}
