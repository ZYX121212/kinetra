//! Closed independently versioned historical Context record, never restored authority.
#[path = "context_learning_archive.rs"]
mod learning;
pub use learning::{LEARNING_CONTEXT_ARCHIVE_VERSION, LearningContextArchive};
#[path = "context_codec.rs"]
mod codec;
#[path = "context_compact_codec.rs"]
mod compact;
use crate::MemoryArchiveError;
use kinetra_core::{ContextContractError, ContextPacket, MAX_CONTEXT_BYTES, MemoryContractError};
use serde_json::Error as JsonError;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
    sync::OnceLock,
};
/// Independent Context record version; no implicit migration of other artifacts.
pub const CONTEXT_ARCHIVE_VERSION: u32 = 1;
/// Explicit lossless compact encoding; original v1 bytes remain independently readable.
pub const COMPACT_CONTEXT_ARCHIVE_VERSION: u32 = 2;
/// Complete ceiling, including magic/version/length/digest and exact body bytes.
pub const MAX_CONTEXT_ARCHIVE_BYTES: usize = MAX_CONTEXT_BYTES;
/// Maximum closed canonical decision-data body, reserving the complete envelope.
pub const MAX_CONTEXT_BODY_BYTES: usize = MAX_CONTEXT_BYTES - 48;
const MAGIC: &[u8; 8] = b"KCTXAR01";
/// Reopened context is historical; original assessments only describe original assembly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextArchiveFreshness {
    /// No live owner, fresh observation or latest warehouse is restored.
    Historical,
}
/// Complete original assertions for audit/continuation references; no owner or execution grant.
#[derive(Debug, Clone)]
pub struct ContextArchive {
    packet: ContextPacket,
    compact: bool,
    encoded: OnceLock<Box<[u8]>>,
}
// A serialization cache is not part of the historical value or its encoding choice.
impl PartialEq for ContextArchive {
    fn eq(&self, other: &Self) -> bool {
        self.packet == other.packet && self.compact == other.compact
    }
}
impl ContextArchive {
    /// Retains already validated original data outside control.
    #[must_use]
    pub const fn new(packet: ContextPacket) -> Self {
        Self {
            packet,
            compact: false,
            encoded: OnceLock::new(),
        }
    }
    /// Selects the bounded lossless v2 representation outside control.
    /// All original fields and the original uncompressed capacity remain required;
    /// this neither truncates evidence nor restores freshness, charges or authority.
    #[must_use]
    pub const fn compact(packet: ContextPacket) -> Self {
        Self {
            packet,
            compact: true,
            encoded: OnceLock::new(),
        }
    }
    /// Returns historical assertions at their original assembly time, never current state.
    #[must_use]
    pub const fn recorded_packet(&self) -> &ContextPacket {
        &self.packet
    }
    /// Always historical, even when the original assessments said Current.
    #[must_use]
    pub const fn freshness(&self) -> ContextArchiveFreshness {
        ContextArchiveFreshness::Historical
    }
    /// Encodes the complete original context without truncating fields or resetting budgets.
    /// # Errors
    /// Rejects actual complete byte capacity; checksum is integrity, not source authentication.
    pub fn encode(&self) -> Result<Vec<u8>, ContextArchiveError> {
        if let Some(bytes) = self.encoded.get() {
            return Ok(bytes.to_vec());
        }
        let body = if self.compact {
            compact::encode(&self.packet)?
        } else {
            codec::encode(&self.packet)?
        };
        let version = if self.compact {
            COMPACT_CONTEXT_ARCHIVE_VERSION
        } else {
            CONTEXT_ARCHIVE_VERSION
        };
        let mut bytes = Vec::with_capacity(48 + body.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&version.to_le_bytes());
        bytes.extend_from_slice(
            &u32::try_from(body.len())
                .map_err(|_| ContextArchiveError::Capacity)?
                .to_le_bytes(),
        );
        let mut h = Sha256::new();
        h.update(&bytes);
        h.update(&body);
        bytes.extend_from_slice(&h.finalize());
        bytes.extend_from_slice(&body);
        // Only complete canonical immutable data is cached, never freshness/source availability.
        let _ = self.encoded.set(bytes.clone().into_boxed_slice());
        Ok(bytes)
    }
    /// Reopens bounded exact-version historical assertions with complete-byte SHA-256.
    /// Latest repository/source, receipt facts and current authorization remain external checks.
    /// # Errors
    /// Rejects size, envelope, checksum, noncanonical/unknown fields and invalid domain bindings.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), ContextArchiveError> {
        if bytes.len() > MAX_CONTEXT_ARCHIVE_BYTES {
            return Err(ContextArchiveError::Capacity);
        }
        if bytes.len() < 48 || &bytes[..8] != MAGIC {
            return Err(ContextArchiveError::Invalid);
        }
        let version = u32::from_le_bytes(
            bytes[8..12]
                .try_into()
                .map_err(|_| ContextArchiveError::Invalid)?,
        );
        if version != CONTEXT_ARCHIVE_VERSION && version != COMPACT_CONTEXT_ARCHIVE_VERSION {
            return Err(ContextArchiveError::Version);
        }
        let length = usize::try_from(u32::from_le_bytes(
            bytes[12..16]
                .try_into()
                .map_err(|_| ContextArchiveError::Invalid)?,
        ))
        .map_err(|_| ContextArchiveError::Capacity)?;
        if length != bytes.len() - 48 {
            return Err(ContextArchiveError::Invalid);
        }
        let mut h = Sha256::new();
        h.update(&bytes[..16]);
        h.update(&bytes[48..]);
        if h.finalize().as_slice() != &bytes[16..48] {
            return Err(ContextArchiveError::Checksum);
        }
        let record = if version == COMPACT_CONTEXT_ARCHIVE_VERSION {
            Self::compact(compact::decode(&bytes[48..])?)
        } else {
            Self::new(codec::decode(&bytes[48..])?)
        };
        let _ = record.encoded.set(bytes.into());
        Ok((record, Sha256::digest(bytes).into()))
    }
    /// Reads at most the complete ceiling plus one sentinel outside control.
    /// # Errors
    /// Propagates IO/capacity/corruption without constructing healthy empty context.
    pub fn read_from(source: &mut impl Read) -> Result<Self, ContextArchiveError> {
        let mut bytes = Vec::new();
        source
            .take((MAX_CONTEXT_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(ContextArchiveError::Io)?;
        Self::decode_with_digest(&bytes).map(|(record, _)| record)
    }
    /// Writes and flushes outside control; atomic publication and durable sync are separate.
    /// # Errors
    /// Propagates encoding/write/flush failure; partial writes are not commits.
    pub fn write_to(&self, target: &mut impl Write) -> Result<(), ContextArchiveError> {
        target
            .write_all(&self.encode()?)
            .map_err(ContextArchiveError::Io)?;
        target.flush().map_err(ContextArchiveError::Io)
    }
}
/// Explicit failure; none restore freshness, execution authority or a task budget.
#[derive(Debug)]
pub enum ContextArchiveError {
    /// Complete record exceeds the actual 64 KiB ceiling.
    Capacity,
    /// Unsupported independent version.
    Version,
    /// Invalid or inconsistent closed metadata.
    Invalid,
    /// Original checksum differs.
    Checksum,
    /// Noncanonical representation or assessment disagrees with original metadata.
    Noncanonical,
    /// Closed JSON is malformed.
    Json(JsonError),
    /// Original Context contract rejects assertions.
    Contract(ContextContractError),
    /// Historical Memory contract rejects assertions.
    Memory(MemoryContractError),
    /// Nested original memory/source DTO is invalid.
    MemoryArchive(MemoryArchiveError),
    /// Non-control stream IO failed.
    Io(io::Error),
}
impl From<JsonError> for ContextArchiveError {
    fn from(e: JsonError) -> Self {
        Self::Json(e)
    }
}
impl From<ContextContractError> for ContextArchiveError {
    fn from(e: ContextContractError) -> Self {
        Self::Contract(e)
    }
}
impl From<MemoryContractError> for ContextArchiveError {
    fn from(e: MemoryContractError) -> Self {
        Self::Memory(e)
    }
}
impl From<MemoryArchiveError> for ContextArchiveError {
    fn from(e: MemoryArchiveError) -> Self {
        Self::MemoryArchive(e)
    }
}
impl fmt::Display for ContextArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "context archive rejected: {self:?}")
    }
}
impl Error for ContextArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::Contract(e) => Some(e),
            Self::Memory(e) => Some(e),
            Self::MemoryArchive(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
