//! Independently versioned historical query receipt; checksum is not authentication.
use crate::{
    AgentMemoryQueryRejected, AgentMemoryQueryRequest, AgentMemoryQueryResponse,
    AgentMemoryWireError, MAX_AGENT_MEMORY_QUERY_BYTES, decode_agent_memory_rejected,
    decode_agent_memory_response, encode_agent_memory_rejected, encode_agent_memory_response,
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};
/// Independent query-record version; old Memory/Episode artifacts remain unchanged.
pub const MEMORY_QUERY_ARCHIVE_VERSION: u32 = 1;
/// Complete record ceiling includes the closed envelope and bounded query body.
pub const MAX_MEMORY_QUERY_ARCHIVE_BYTES: usize = 49 + MAX_AGENT_MEMORY_QUERY_BYTES;
const MAGIC: &[u8; 8] = b"KMQARCH1";
/// One original historical result or explicit refusal, never restored authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryQueryOutcome {
    /// Bounded historical data or explicit loading unavailability.
    Response(Box<AgentMemoryQueryResponse>),
    /// Admission/completion refusal; any consumed charge remains recorded.
    Rejected(Box<AgentMemoryQueryRejected>),
}
impl MemoryQueryOutcome {
    /// Returns the exact original request/cause, without refreshing expiry.
    #[must_use]
    pub fn request(&self) -> &AgentMemoryQueryRequest {
        match self {
            Self::Response(r) => r.request(),
            Self::Rejected(r) => r.request(),
        }
    }
}
/// Closed original query receipt; files/publication are owned by an external adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryQueryArchive {
    outcome: MemoryQueryOutcome,
}
impl MemoryQueryArchive {
    /// Retains validated historical assertions; does not verify original source bytes.
    #[must_use]
    pub const fn new(outcome: MemoryQueryOutcome) -> Self {
        Self { outcome }
    }
    /// Borrows original result/refusal, including full causal task and data references.
    #[must_use]
    pub const fn outcome(&self) -> &MemoryQueryOutcome {
        &self.outcome
    }
    /// Encodes the exact body and checksum-bound version/kind/length.
    /// # Errors
    /// Rejects bounded body encoding; no file persistence or physical completion is implied.
    pub fn encode(&self) -> Result<Vec<u8>, MemoryQueryArchiveError> {
        let (kind, body) = match &self.outcome {
            MemoryQueryOutcome::Response(r) => (1, encode_agent_memory_response(r)?),
            MemoryQueryOutcome::Rejected(r) => (2, encode_agent_memory_rejected(r)?),
        };
        let size = u32::try_from(body.len()).map_err(|_| MemoryQueryArchiveError::Capacity)?;
        let mut bytes = Vec::with_capacity(49 + body.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&MEMORY_QUERY_ARCHIVE_VERSION.to_le_bytes());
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
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), MemoryQueryArchiveError> {
        if bytes.len() > MAX_MEMORY_QUERY_ARCHIVE_BYTES {
            return Err(MemoryQueryArchiveError::Capacity);
        }
        if bytes.len() < 49 || &bytes[..8] != MAGIC {
            return Err(MemoryQueryArchiveError::Invalid);
        }
        let version = u32::from_le_bytes(
            bytes[8..12]
                .try_into()
                .map_err(|_| MemoryQueryArchiveError::Invalid)?,
        );
        if version != MEMORY_QUERY_ARCHIVE_VERSION {
            return Err(MemoryQueryArchiveError::Version);
        }
        let length = u32::from_le_bytes(
            bytes[13..17]
                .try_into()
                .map_err(|_| MemoryQueryArchiveError::Invalid)?,
        );
        let length = usize::try_from(length).map_err(|_| MemoryQueryArchiveError::Capacity)?;
        if length > MAX_AGENT_MEMORY_QUERY_BYTES || length != bytes.len() - 49 {
            return Err(MemoryQueryArchiveError::Invalid);
        }
        let mut hash = Sha256::new();
        hash.update(&bytes[..17]);
        hash.update(&bytes[49..]);
        if hash.finalize().as_slice() != &bytes[17..49] {
            return Err(MemoryQueryArchiveError::Checksum);
        }
        let outcome = match bytes[12] {
            1 => {
                MemoryQueryOutcome::Response(Box::new(decode_agent_memory_response(&bytes[49..])?))
            }
            2 => {
                MemoryQueryOutcome::Rejected(Box::new(decode_agent_memory_rejected(&bytes[49..])?))
            }
            _ => return Err(MemoryQueryArchiveError::Invalid),
        };
        Ok((Self::new(outcome), Sha256::digest(bytes).into()))
    }
    /// Reads at most the complete ceiling plus one sentinel byte outside control.
    /// # Errors
    /// Preserves original stream and decode failures; does not treat corruption as empty history.
    pub fn read_from(source: &mut impl Read) -> Result<Self, MemoryQueryArchiveError> {
        let mut bytes = Vec::new();
        source
            .take((MAX_MEMORY_QUERY_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(MemoryQueryArchiveError::Io)?;
        Self::decode_with_digest(&bytes).map(|(record, _)| record)
    }
    /// Writes and flushes outside control; caller separately owns atomic/sync publication.
    /// # Errors
    /// Preserves codec/write/flush failures; partial writes are never committed records.
    pub fn write_to(&self, target: &mut impl Write) -> Result<(), MemoryQueryArchiveError> {
        target
            .write_all(&self.encode()?)
            .map_err(MemoryQueryArchiveError::Io)?;
        target.flush().map_err(MemoryQueryArchiveError::Io)
    }
}
/// Closed query-record failure; none imply healthy-empty or a verified physical result.
#[derive(Debug)]
pub enum MemoryQueryArchiveError {
    /// Complete record exceeds its ceiling.
    Capacity,
    /// Unsupported independent archive version.
    Version,
    /// Invalid/truncated envelope, kind or length.
    Invalid,
    /// Checksum over envelope metadata and body differs.
    Checksum,
    /// Original bounded receipt or source assertions are malformed.
    Wire(AgentMemoryWireError),
    /// Stream IO failed; durability is not implied.
    Io(io::Error),
}
impl From<AgentMemoryWireError> for MemoryQueryArchiveError {
    fn from(e: AgentMemoryWireError) -> Self {
        Self::Wire(e)
    }
}
impl fmt::Display for MemoryQueryArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "query archive rejected: {self:?}")
    }
}
impl Error for MemoryQueryArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Wire(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
