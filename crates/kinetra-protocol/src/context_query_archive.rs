//! Independently versioned historical query receipt; checksum is not authentication.
use crate::{
    AgentContextQueryRejected, AgentContextQueryRequest, AgentContextQueryResponse,
    AgentContextWireError, MAX_AGENT_CONTEXT_QUERY_BYTES, decode_agent_context_rejected,
    decode_agent_context_response, encode_agent_context_rejected, encode_agent_context_response,
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};
/// Independent query-record version; old Context/Episode artifacts remain unchanged.
pub const CONTEXT_QUERY_ARCHIVE_VERSION: u32 = 1;
/// Complete record ceiling includes the closed envelope and bounded query body.
pub const MAX_CONTEXT_QUERY_ARCHIVE_BYTES: usize = 49 + MAX_AGENT_CONTEXT_QUERY_BYTES;
const MAGIC: &[u8; 8] = b"KCQARCH1";
/// One original historical result or explicit refusal, never restored authority.
#[derive(Debug, Clone, PartialEq)]
pub enum ContextQueryOutcome {
    /// Bounded historical data or explicit loading unavailability.
    Response(Box<AgentContextQueryResponse>),
    /// Admission/completion refusal; any consumed charge remains recorded.
    Rejected(Box<AgentContextQueryRejected>),
}
impl ContextQueryOutcome {
    /// Returns the exact original request/cause, without refreshing expiry.
    #[must_use]
    pub fn request(&self) -> &AgentContextQueryRequest {
        match self {
            Self::Response(r) => r.request(),
            Self::Rejected(r) => r.request(),
        }
    }
}
/// Closed original query receipt; files/publication are owned by an external adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextQueryArchive {
    outcome: ContextQueryOutcome,
}
impl ContextQueryArchive {
    /// Retains validated historical assertions; does not verify original source bytes.
    #[must_use]
    pub const fn new(outcome: ContextQueryOutcome) -> Self {
        Self { outcome }
    }
    /// Borrows original result/refusal, including full causal task and data references.
    #[must_use]
    pub const fn outcome(&self) -> &ContextQueryOutcome {
        &self.outcome
    }
    /// Checks that an explicit delivery expiry retains this prepared request and charge.
    /// This verifies historical assertions only; it never authenticates a producer or
    /// restores query credit, current state, delivery acknowledgement or an owner.
    /// # Errors
    /// Rejects wrong outcome/code, changed request/ordinal, backward completion or
    /// elapsed wait shorter than the original bounded query and prepared duration.
    pub fn verify_delivery_expiry(&self, delivered: &Self) -> Result<(), ContextQueryArchiveError> {
        let (ContextQueryOutcome::Response(prepared), ContextQueryOutcome::Rejected(rejected)) =
            (&self.outcome, &delivered.outcome)
        else {
            return Err(ContextQueryArchiveError::Invalid);
        };
        let wait = prepared
            .request()
            .declaration()
            .identity()
            .deadline()
            .checked_duration_since(prepared.request().requested_at())
            .map_err(|_| ContextQueryArchiveError::Invalid)?
            .min(std::time::Duration::from_millis(100));
        if rejected.request() != prepared.request()
            || rejected.code() != crate::AgentContextRejectionCode::Expired
            || rejected.ordinal() != Some(prepared.ordinal())
            || rejected
                .at()
                .checked_duration_since(prepared.archive().recorded_packet().assembled_at())
                .is_err()
            || !rejected
                .wall_elapsed()
                .is_some_and(|elapsed| elapsed >= wait && elapsed >= prepared.wall_elapsed())
        {
            return Err(ContextQueryArchiveError::Invalid);
        }
        Ok(())
    }
    /// Encodes the exact body and checksum-bound version/kind/length.
    /// # Errors
    /// Rejects bounded body encoding; no file persistence or physical completion is implied.
    pub fn encode(&self) -> Result<Vec<u8>, ContextQueryArchiveError> {
        let (kind, body) = match &self.outcome {
            ContextQueryOutcome::Response(r) => (1, encode_agent_context_response(r)?),
            ContextQueryOutcome::Rejected(r) => (2, encode_agent_context_rejected(r)?),
        };
        let size = u32::try_from(body.len()).map_err(|_| ContextQueryArchiveError::Capacity)?;
        let mut bytes = Vec::with_capacity(49 + body.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&CONTEXT_QUERY_ARCHIVE_VERSION.to_le_bytes());
        bytes.push(kind);
        bytes.extend_from_slice(&size.to_le_bytes());
        let mut hash = Sha256::new();
        hash.update(&bytes);
        hash.update(&body);
        bytes.extend_from_slice(&hash.finalize());
        bytes.extend_from_slice(&body);
        Ok(bytes)
    }
    /// Reopens exact bounded receipt and returns full original-byte SHA-256 for external references.
    /// No source bytes, current observation, owner or authentication are reconstructed.
    /// # Errors
    /// Rejects envelope/version/length/checksum, noncanonical DTOs and domain inconsistency.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), ContextQueryArchiveError> {
        if bytes.len() > MAX_CONTEXT_QUERY_ARCHIVE_BYTES {
            return Err(ContextQueryArchiveError::Capacity);
        }
        if bytes.len() < 49 || &bytes[..8] != MAGIC {
            return Err(ContextQueryArchiveError::Invalid);
        }
        let version = u32::from_le_bytes(
            bytes[8..12]
                .try_into()
                .map_err(|_| ContextQueryArchiveError::Invalid)?,
        );
        if version != CONTEXT_QUERY_ARCHIVE_VERSION {
            return Err(ContextQueryArchiveError::Version);
        }
        let length = u32::from_le_bytes(
            bytes[13..17]
                .try_into()
                .map_err(|_| ContextQueryArchiveError::Invalid)?,
        );
        let length = usize::try_from(length).map_err(|_| ContextQueryArchiveError::Capacity)?;
        if length > MAX_AGENT_CONTEXT_QUERY_BYTES || length != bytes.len() - 49 {
            return Err(ContextQueryArchiveError::Invalid);
        }
        let mut hash = Sha256::new();
        hash.update(&bytes[..17]);
        hash.update(&bytes[49..]);
        if hash.finalize().as_slice() != &bytes[17..49] {
            return Err(ContextQueryArchiveError::Checksum);
        }
        let outcome = match bytes[12] {
            1 => ContextQueryOutcome::Response(Box::new(decode_agent_context_response(
                &bytes[49..],
            )?)),
            2 => ContextQueryOutcome::Rejected(Box::new(decode_agent_context_rejected(
                &bytes[49..],
            )?)),
            _ => return Err(ContextQueryArchiveError::Invalid),
        };
        Ok((Self::new(outcome), Sha256::digest(bytes).into()))
    }
    /// Reads at most the complete ceiling plus one sentinel byte outside control.
    /// # Errors
    /// Preserves original stream and decode failures; does not treat corruption as empty history.
    pub fn read_from(source: &mut impl Read) -> Result<Self, ContextQueryArchiveError> {
        let mut bytes = Vec::new();
        source
            .take((MAX_CONTEXT_QUERY_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(ContextQueryArchiveError::Io)?;
        Self::decode_with_digest(&bytes).map(|(record, _)| record)
    }
    /// Writes and flushes outside control; caller separately owns atomic/sync publication.
    /// # Errors
    /// Preserves codec/write/flush failures; partial writes are never committed records.
    pub fn write_to(&self, target: &mut impl Write) -> Result<(), ContextQueryArchiveError> {
        target
            .write_all(&self.encode()?)
            .map_err(ContextQueryArchiveError::Io)?;
        target.flush().map_err(ContextQueryArchiveError::Io)
    }
}
/// Closed query-record failure; none imply healthy-empty or a verified physical result.
#[derive(Debug)]
pub enum ContextQueryArchiveError {
    /// Complete record exceeds its ceiling.
    Capacity,
    /// Unsupported independent archive version.
    Version,
    /// Invalid/truncated envelope, kind or length.
    Invalid,
    /// Checksum over envelope metadata and body differs.
    Checksum,
    /// Original bounded receipt or source assertions are malformed.
    Wire(AgentContextWireError),
    /// Stream IO failed; durability is not implied.
    Io(io::Error),
}
impl From<AgentContextWireError> for ContextQueryArchiveError {
    fn from(e: AgentContextWireError) -> Self {
        Self::Wire(e)
    }
}
impl fmt::Display for ContextQueryArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "query archive rejected: {self:?}")
    }
}
impl Error for ContextQueryArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Wire(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
