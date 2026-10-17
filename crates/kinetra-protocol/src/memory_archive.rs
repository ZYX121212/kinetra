//! Independently versioned, checksum-bound Memory snapshot; no source authentication.
#[path = "memory_archive_dto.rs"]
pub(crate) mod dto;
use kinetra_core::{MemoryContractError, MemorySnapshot};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Independent offline archive version, separate from Agent/Episode wire versions.
pub const MEMORY_ARCHIVE_VERSION: u32 = 1;
/// Maximum complete archive bytes, checked before deserialization or stream growth.
pub const MAX_MEMORY_ARCHIVE_BYTES: usize = 4 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    payload: String,
    sha256: [u8; 32],
}

/// Validated bounded historical snapshot; decoding does not restore authority or freshness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryArchive {
    snapshot: MemorySnapshot,
}
impl MemoryArchive {
    /// Retains already validated domain data outside control.
    #[must_use]
    pub const fn new(snapshot: MemorySnapshot) -> Self {
        Self { snapshot }
    }
    /// Borrows original data with revisions, clocks and tombstones unchanged.
    #[must_use]
    pub const fn snapshot(&self) -> &MemorySnapshot {
        &self.snapshot
    }
    /// Encodes the closed canonical payload and its byte checksum outside control.
    /// # Errors
    /// Rejects total byte capacity or serialization failure; no publication is implied.
    pub fn encode(&self) -> Result<Vec<u8>, MemoryArchiveError> {
        let payload = serde_json::to_string(&dto::Payload::from(&self.snapshot))
            .map_err(MemoryArchiveError::Json)?;
        if payload.len() > MAX_MEMORY_ARCHIVE_BYTES {
            return Err(MemoryArchiveError::Capacity);
        }
        let sha256 = Sha256::digest(payload.as_bytes()).into();
        let bytes = serde_json::to_vec(&Envelope {
            version: MEMORY_ARCHIVE_VERSION,
            payload,
            sha256,
        })
        .map_err(MemoryArchiveError::Json)?;
        if bytes.len() > MAX_MEMORY_ARCHIVE_BYTES {
            return Err(MemoryArchiveError::Capacity);
        }
        Ok(bytes)
    }
    /// Decodes bounded bytes, closed fields and canonical payload into domain contracts.
    /// # Errors
    /// Rejects unsupported versions, checksum mismatch, unknown/duplicate fields,
    /// excess counts, foreign scopes and invalid domain data. Digest is integrity,
    /// not authentication, replay acceptance, newest generation or durable storage.
    pub fn decode(bytes: &[u8]) -> Result<Self, MemoryArchiveError> {
        Self::decode_with_limits(bytes, false)
    }
    /// Query-only decoding narrows the existing v1 snapshot shape before conversion.
    pub(crate) fn decode_query_hits(bytes: &[u8]) -> Result<Self, MemoryArchiveError> {
        if bytes.len() > crate::MAX_BODY_LEN {
            return Err(MemoryArchiveError::Capacity);
        }
        Self::decode_with_limits(bytes, true)
    }
    fn decode_with_limits(bytes: &[u8], query_hits: bool) -> Result<Self, MemoryArchiveError> {
        if bytes.len() > MAX_MEMORY_ARCHIVE_BYTES {
            return Err(MemoryArchiveError::Capacity);
        }
        let envelope: Envelope = serde_json::from_slice(bytes).map_err(MemoryArchiveError::Json)?;
        if envelope.version != MEMORY_ARCHIVE_VERSION {
            return Err(MemoryArchiveError::Version);
        }
        let digest: [u8; 32] = Sha256::digest(envelope.payload.as_bytes()).into();
        if digest != envelope.sha256 {
            return Err(MemoryArchiveError::Checksum);
        }
        let snapshot = if query_hits {
            let payload: dto::QueryPayload =
                serde_json::from_str(&envelope.payload).map_err(MemoryArchiveError::Json)?;
            payload.domain()?
        } else {
            let payload: dto::Payload =
                serde_json::from_str(&envelope.payload).map_err(MemoryArchiveError::Json)?;
            payload.domain()?
        };
        if serde_json::to_string(&dto::Payload::from(&snapshot))
            .map_err(MemoryArchiveError::Json)?
            != envelope.payload
        {
            return Err(MemoryArchiveError::Noncanonical);
        }
        Ok(Self::new(snapshot))
    }
    /// Reads at most the complete cap plus one sentinel byte outside control.
    /// # Errors
    /// Preserves read, codec and bound errors; never converts corruption into empty memory.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, MemoryArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_MEMORY_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(MemoryArchiveError::Io)?;
        Self::decode(&bytes)
    }
    /// Writes and flushes outside control; caller separately owns sync/atomic publication.
    /// # Errors
    /// Preserves encode/write/flush failures. Partial writes are not a commit.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), MemoryArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(MemoryArchiveError::Io)?;
        writer.flush().map_err(MemoryArchiveError::Io)
    }
}
/// Explicit archive failure; none imply a healthy empty repository.
#[derive(Debug)]
pub enum MemoryArchiveError {
    /// Entire bytes exceed four MiB.
    Capacity,
    /// Unsupported independent schema version.
    Version,
    /// Payload byte digest differs.
    Checksum,
    /// Payload is not the closed canonical DTO representation.
    Noncanonical,
    /// Reserved values or invalid task/clock/enum.
    Invalid,
    /// Domain contract rejected persisted data.
    Contract(MemoryContractError),
    /// JSON shape, field/count or syntax failure.
    Json(serde_json::Error),
    /// Stream IO failure, never a commit.
    Io(io::Error),
}
impl From<MemoryContractError> for MemoryArchiveError {
    fn from(e: MemoryContractError) -> Self {
        Self::Contract(e)
    }
}
impl fmt::Display for MemoryArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory archive rejected: {self:?}")
    }
}
impl Error for MemoryArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Json(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
