//! Validated selection for an original learning Context source; never a file path.
use super::LearningWireError;
use kinetra_core::{ContextId, MAX_LEARNING_CONTEXT_SOURCES};
use serde::{Deserialize, Serialize};

/// Maximum exact UTF-8 source payload per independently charged read.
pub const MAX_LEARNING_EVIDENCE_SLICE_BYTES: u16 = 4096;

/// A bounded historical source selection. It grants neither access nor execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct LearningEvidenceRequest {
    context: ContextId,
    source_index: u8,
    source_sha256: [u8; 32],
    offset: u32,
    maximum_bytes: u16,
}
impl LearningEvidenceRequest {
    /// Binds one selection to an existing Context and exact complete-source digest.
    /// # Errors
    /// Rejects impossible indices, zero digests and invalid byte windows.
    pub fn new(
        context: ContextId,
        source_index: u8,
        source_sha256: [u8; 32],
        offset: u32,
        maximum_bytes: u16,
    ) -> Result<Self, LearningWireError> {
        if usize::from(source_index) >= MAX_LEARNING_CONTEXT_SOURCES
            || source_sha256 == [0; 32]
            || u64::from(offset) > super::MAX_LEARNING_CONTEXT_REPLY_BYTES as u64
            || !(1..=MAX_LEARNING_EVIDENCE_SLICE_BYTES).contains(&maximum_bytes)
        {
            return Err(LearningWireError);
        }
        Ok(Self {
            context,
            source_index,
            source_sha256,
            offset,
            maximum_bytes,
        })
    }
    /// Original historical Context identity, never a refreshed observation.
    #[must_use]
    pub const fn context(&self) -> ContextId {
        self.context
    }
    /// Original source position in that capture.
    #[must_use]
    pub const fn source_index(&self) -> u8 {
        self.source_index
    }
    /// Digest of the complete original source document.
    #[must_use]
    pub const fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    /// Exact UTF-8 byte start; owners must reject a mid-codepoint start.
    #[must_use]
    pub const fn offset(&self) -> u32 {
        self.offset
    }
    /// Requested maximum payload; metadata is separately bounded.
    #[must_use]
    pub const fn maximum_bytes(&self) -> u16 {
        self.maximum_bytes
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    context_id: String,
    source_index: u8,
    source_sha256: [u8; 32],
    offset: u32,
    maximum_bytes: u16,
}
impl TryFrom<Fields> for LearningEvidenceRequest {
    type Error = LearningWireError;
    fn try_from(f: Fields) -> Result<Self, Self::Error> {
        if f.context_id.len() != 32
            || !f
                .context_id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(LearningWireError);
        }
        let context =
            ContextId::new(u128::from_str_radix(&f.context_id, 16).map_err(|_| LearningWireError)?)
                .map_err(|_| LearningWireError)?;
        Self::new(
            context,
            f.source_index,
            f.source_sha256,
            f.offset,
            f.maximum_bytes,
        )
    }
}
impl From<LearningEvidenceRequest> for Fields {
    fn from(r: LearningEvidenceRequest) -> Self {
        Self {
            context_id: format!("{:032x}", r.context.get()),
            source_index: r.source_index,
            source_sha256: r.source_sha256,
            offset: r.offset,
            maximum_bytes: r.maximum_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_selection_is_closed_validated_and_versioned() {
        use crate::{LearningSimCommand, decode_learning_sim_command, encode_learning_sim_command};
        let request =
            LearningEvidenceRequest::new(ContextId::new(7).expect("id"), 0, [1; 32], 0, 4096)
                .expect("selection");
        let frame = encode_learning_sim_command(LearningSimCommand::Evidence {
            request: request.clone(),
        })
        .expect("frame");
        assert!(frame.contains("\"version\":4"));
        let LearningSimCommand::Evidence { request: decoded } =
            decode_learning_sim_command(&frame).expect("decode")
        else {
            panic!("selection")
        };
        assert_eq!(request, decoded);
        for (field, value) in [
            (
                "context_id",
                serde_json::json!("00000000000000000000000000000000"),
            ),
            ("source_index", serde_json::json!(16)),
            ("offset", serde_json::json!(u32::MAX)),
            ("maximum_bytes", serde_json::json!(0)),
            ("maximum_bytes", serde_json::json!(4097)),
            ("permit", serde_json::json!(true)),
        ] {
            let mut wire: serde_json::Value = serde_json::from_str(&frame).expect("frame");
            wire["command"]["request"][field] = value;
            assert!(
                decode_learning_sim_command(&wire.to_string()).is_err(),
                "{field}"
            );
        }
        assert!(
            decode_learning_sim_command(&frame.replacen("\"version\":4", "\"version\":3", 1))
                .is_err()
        );
    }
}
