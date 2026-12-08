//! Closed immutable external-document selection, never a path or reference activation.
use super::LearningWireError;
use serde::{Deserialize, Serialize};
/// One separately charged byte window in a complete task-associated research document.
/// The handle identifies historical metadata; it grants no access or execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct LearningResearchRead {
    handle: String,
    source_attempt: u16,
    candidate_index: u8,
    pin_sha256: String,
    offset: u32,
    maximum_bytes: u16,
}
impl LearningResearchRead {
    /// Constructs a bounded local selection; callers independently bind its task/source.
    /// # Errors
    /// Rejects noncanonical/zero SHA-256 handles, offsets above64KiB and windows outside1..4096.
    pub fn new(
        handle: &str,
        source_attempt: u16,
        candidate_index: u8,
        pin_sha256: &str,
        offset: u32,
        maximum_bytes: u16,
    ) -> Result<Self, LearningWireError> {
        if !(1..=24).contains(&source_attempt)
            || candidate_index >= 2
            || !canonical_digest(pin_sha256)
            || handle.len() != 64
            || handle
                .bytes()
                .any(|b| !b.is_ascii_digit() && !(b'a'..=b'f').contains(&b))
            || handle.bytes().all(|b| b == b'0')
            || offset > 65536
            || !(1..=4096).contains(&maximum_bytes)
        {
            return Err(LearningWireError);
        }
        Ok(Self {
            handle: handle.into(),
            source_attempt,
            candidate_index,
            pin_sha256: pin_sha256.into(),
            offset,
            maximum_bytes,
        })
    }
    /// Original immutable metadata identity, not a path or access token.
    #[must_use]
    pub fn handle(&self) -> &str {
        &self.handle
    }
    /// Original search model-call ordinal, not a new search reservation.
    #[must_use]
    pub const fn source_attempt(&self) -> u16 {
        self.source_attempt
    }
    /// Original candidate position within the bounded search alternatives.
    #[must_use]
    pub const fn candidate_index(&self) -> u8 {
        self.candidate_index
    }
    /// Commitment to the complete original task-associated archive pin.
    #[must_use]
    pub fn pin_sha256(&self) -> &str {
        &self.pin_sha256
    }
    /// Original UTF-8 byte offset; a reader must reject mid-codepoint offsets.
    #[must_use]
    pub const fn offset(&self) -> u32 {
        self.offset
    }
    /// Maximum exact payload bytes; metadata is independently bounded.
    #[must_use]
    pub const fn maximum_bytes(&self) -> u16 {
        self.maximum_bytes
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    document_handle: String,
    source_attempt: u16,
    candidate_index: u8,
    pin_sha256: String,
    offset: u32,
    maximum_bytes: u16,
}
impl TryFrom<Fields> for LearningResearchRead {
    type Error = LearningWireError;
    fn try_from(f: Fields) -> Result<Self, Self::Error> {
        Self::new(
            &f.document_handle,
            f.source_attempt,
            f.candidate_index,
            &f.pin_sha256,
            f.offset,
            f.maximum_bytes,
        )
    }
}
impl From<LearningResearchRead> for Fields {
    fn from(r: LearningResearchRead) -> Self {
        Self {
            document_handle: r.handle,
            source_attempt: r.source_attempt,
            candidate_index: r.candidate_index,
            pin_sha256: r.pin_sha256,
            offset: r.offset,
            maximum_bytes: r.maximum_bytes,
        }
    }
}
fn canonical_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn research_read_is_closed_and_uses_its_own_wire_version() {
        use crate::{LearningSimCommand, decode_learning_sim_command, encode_learning_sim_command};
        let request = LearningResearchRead::new(&"1".repeat(64), 1, 0, &"2".repeat(64), 0, 512)
            .expect("selection");
        let text = encode_learning_sim_command(LearningSimCommand::ResearchRead {
            request: request.clone(),
        })
        .expect("frame");
        let v: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(v["version"], 5);
        let LearningSimCommand::ResearchRead { request: decoded } =
            decode_learning_sim_command(&text).expect("decode")
        else {
            panic!("variant")
        };
        assert_eq!(request, decoded);
        for (field, value) in [
            ("document_handle", serde_json::json!("0".repeat(64))),
            ("source_attempt", serde_json::json!(0)),
            ("candidate_index", serde_json::json!(2)),
            ("pin_sha256", serde_json::json!("0".repeat(64))),
            ("offset", serde_json::json!(65537)),
            ("maximum_bytes", serde_json::json!(0)),
            ("maximum_bytes", serde_json::json!(4097)),
            ("path", serde_json::json!("/tmp/arbitrary")),
        ] {
            let mut bad = v.clone();
            bad["command"]["request"][field] = value;
            assert!(decode_learning_sim_command(&bad.to_string()).is_err());
        }
        let mut bad = v;
        bad["version"] = serde_json::json!(4);
        assert!(decode_learning_sim_command(&bad.to_string()).is_err());
        for h in ["A".repeat(64), "../x".into(), "1".repeat(63)] {
            assert!(LearningResearchRead::new(&h, 1, 0, &"2".repeat(64), 0, 512).is_err());
        }
    }
}
