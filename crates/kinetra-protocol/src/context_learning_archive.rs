//! Independently versioned historical learning context; no live owner is restored.
use super::{ContextArchiveError as Error, ContextArchiveFreshness, MAX_CONTEXT_ARCHIVE_BYTES};
use kinetra_core::LearningContextPacket;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
#[path = "context_learning_codec.rs"]
mod codec;
/// Independent learning-context record version, without reinterpreting navigation records.
pub const LEARNING_CONTEXT_ARCHIVE_VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"KLCTX001";
/// Complete original learning assertions. Bytes, sources and current state must still
/// be independently checked at composition; a checksum never authenticates a producer.
#[derive(Debug, Clone, PartialEq)]
pub struct LearningContextArchive {
    packet: LearningContextPacket,
}
impl LearningContextArchive {
    /// Retains domain-validated data outside control, without reserving any task work.
    #[must_use]
    pub const fn new(packet: LearningContextPacket) -> Self {
        Self { packet }
    }
    /// Original packet and original assembly assessment, never renewed freshness.
    #[must_use]
    pub const fn packet(&self) -> &LearningContextPacket {
        &self.packet
    }
    /// Reopened assertions are always historical; no live owner or permit is restored.
    #[must_use]
    pub const fn freshness(&self) -> ContextArchiveFreshness {
        ContextArchiveFreshness::Historical
    }
    /// Encodes canonical bounded data and a checksum covering version, extent and body.
    /// # Errors
    /// Rejects actual encoded capacity, invalid scalar representation or closed JSON errors.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        Self::envelope(&codec::encode(&self.packet)?)
    }
    fn envelope(body: &[u8]) -> Result<Vec<u8>, Error> {
        if body.len() > MAX_CONTEXT_ARCHIVE_BYTES - 48 {
            return Err(Error::Capacity);
        }
        let mut prefix = Vec::with_capacity(16);
        prefix.extend_from_slice(MAGIC);
        prefix.extend_from_slice(&LEARNING_CONTEXT_ARCHIVE_VERSION.to_le_bytes());
        prefix.extend_from_slice(
            &u32::try_from(body.len())
                .map_err(|_| Error::Capacity)?
                .to_le_bytes(),
        );
        let mut hash = Sha256::new();
        hash.update(&prefix);
        hash.update(body);
        let mut encoded = Vec::with_capacity(body.len() + 48);
        encoded.extend_from_slice(&prefix);
        encoded.extend_from_slice(&hash.finalize());
        encoded.extend_from_slice(body);
        Ok(encoded)
    }
    /// Reopens a complete exact-version record and returns its whole original SHA.
    /// Source content, original receipt facts and current validity remain external checks.
    /// # Errors
    /// Rejects oversized/truncated/wrong-version data, checksum, ambiguity, noncanonical
    /// representation and invalid original task/usage/source/observation bindings.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), Error> {
        if bytes.len() > MAX_CONTEXT_ARCHIVE_BYTES {
            return Err(Error::Capacity);
        }
        if bytes.len() < 48 || &bytes[..8] != MAGIC {
            return Err(Error::Invalid);
        }
        let version = u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| Error::Invalid)?);
        if version != LEARNING_CONTEXT_ARCHIVE_VERSION {
            return Err(Error::Version);
        }
        let length = usize::try_from(u32::from_le_bytes(
            bytes[12..16].try_into().map_err(|_| Error::Invalid)?,
        ))
        .map_err(|_| Error::Capacity)?;
        if length != bytes.len() - 48 {
            return Err(Error::Invalid);
        }
        let mut hash = Sha256::new();
        hash.update(&bytes[..16]);
        hash.update(&bytes[48..]);
        if hash.finalize().as_slice() != &bytes[16..48] {
            return Err(Error::Checksum);
        }
        Ok((
            Self::new(codec::decode(&bytes[48..])?),
            Sha256::digest(bytes).into(),
        ))
    }
    /// Reopens a historical canonical body against the complete original archive SHA.
    /// This reconstructs the existing exact-version envelope without changing its bytes.
    /// A matching checksum does not authenticate a producer, renew observations or grant
    /// source access/authority. Callers must independently bind the original declaration.
    /// # Errors
    /// Rejects oversized bodies, a different original SHA, noncanonical or malformed data,
    /// and invalid task/usage/source/observation bindings under the existing codec.
    pub fn decode_body_with_digest(body: &[u8], original_digest: [u8; 32]) -> Result<Self, Error> {
        let bytes = Self::envelope(body)?;
        if <Sha256 as Digest>::digest(&bytes).as_slice() != original_digest {
            return Err(Error::Checksum);
        }
        Self::decode_with_digest(&bytes).map(|(archive, _)| archive)
    }
    /// Reads no more than the complete ceiling plus a sentinel outside control.
    /// # Errors
    /// Propagates bounded IO, corruption and capacity errors without healthy empties.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        reader
            .take(u64::try_from(MAX_CONTEXT_ARCHIVE_BYTES + 1).map_err(|_| Error::Capacity)?)
            .read_to_end(&mut bytes)
            .map_err(Error::Io)?;
        Self::decode_with_digest(&bytes).map(|(record, _)| record)
    }
    /// Writes and flushes outside control; persistence/atomic publication are separate.
    /// # Errors
    /// Encoding, write or flush failures never count as a committed complete record.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), Error> {
        writer.write_all(&self.encode()?).map_err(Error::Io)?;
        writer.flush().map_err(Error::Io)
    }
}
#[cfg(test)]
#[path = "context_learning_archive_tests.rs"]
mod tests;
