//! Incremental v2 deployment records using existing length-delimited Protobuf DTOs.

use std::{
    error::Error,
    fmt,
    fs::File,
    io::{Read, Write},
};

use kinetra_core::{
    EpisodeId, ModelDeploymentHistory, ModelDeploymentReceipt, ModelId, ModelResourceRequirement,
    RuntimeGenerationId,
};
use prost::Message;
use sha2::{Digest, Sha256};

use crate::deployment_journal::{
    MAX_DEPLOYMENT_JOURNAL_BYTES, validate_capacity, validate_receipt_count,
};
use crate::evidence::{id, parse_id, required};
use crate::model_deployment::{
    decode_model_deployment_receipt, decode_requirement, encode_model_deployment_receipt,
    encode_requirement,
};
use crate::{
    DeploymentJournalError as JournalError, ModelDeploymentJournal, deployment_wire as dto,
};

/// Version of the incremental stream semantics, distinct from sealed v1 journals.
pub const DEPLOYMENT_STREAM_VERSION: u32 = 2;
/// Maximum encoded envelope bytes in one incremental Protobuf record.
pub const MAX_DEPLOYMENT_STREAM_RECORD_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    episode: EpisodeId,
    generation: RuntimeGenerationId,
    model: ModelId,
    resource: ModelResourceRequirement,
}
impl Identity {
    fn record(self, count: u64, receipt: Option<&ModelDeploymentReceipt>) -> dto::Journal {
        dto::Journal {
            version: DEPLOYMENT_STREAM_VERSION,
            episode_id: id(self.episode.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            model_id: id(self.model.as_u128()),
            coordinator: Some(encode_requirement(self.resource)),
            receipt_count: count,
            receipts: receipt
                .map(encode_model_deployment_receipt)
                .into_iter()
                .collect(),
        }
    }

    fn decode(record: &dto::Journal) -> Result<Self, JournalError> {
        Ok(Self {
            episode: EpisodeId::from_u128(parse_id(&record.episode_id)?),
            generation: RuntimeGenerationId::new(parse_id(&record.runtime_generation)?)
                .ok_or(JournalError::Incomplete)?,
            model: ModelId::from_u128(parse_id(&record.model_id)?),
            resource: decode_requirement(&required(record.coordinator.clone(), "coordinator")?)?,
        })
    }
}

/// Single-owner append writer for non-control recording workers.
///
/// Records grow linearly in size; the retained validation history is preallocated
/// and bounded. Each append checks the cumulative source count and flushes its
/// record. Flush is not durability: file owners use [`Self::sync_all`]. Dropping
/// never invents a footer. Any write/flush/sync failure poisons this writer.
/// Start with a new empty sink, using `create_new(true)` for files; this API does
/// not resume, truncate, or repair an existing artifact.
#[derive(Debug)]
pub struct DeploymentStreamWriter<W, const CAPACITY: usize> {
    sink: W,
    identity: Identity,
    history: ModelDeploymentHistory<CAPACITY>,
    previous: [u8; 32],
    written_bytes: usize,
    written_receipts: u64,
    poisoned: bool,
}

impl<W: Write, const CAPACITY: usize> DeploymentStreamWriter<W, CAPACITY> {
    /// Writes the stream header after validating identity and fixed bounds.
    ///
    /// # Errors
    /// Rejects invalid capacity/identity and sink failure. A failed constructor
    /// may leave a partial header; it never returns a usable writer.
    pub fn new(
        sink: W,
        episode: EpisodeId,
        generation: RuntimeGenerationId,
        model: ModelId,
        resource: ModelResourceRequirement,
    ) -> Result<Self, DeploymentStreamError> {
        validate_capacity::<CAPACITY>()?;
        let identity = Identity {
            episode,
            generation,
            model,
            resource,
        };
        let header = identity.record(0, None);
        Identity::decode(&header)?;
        let history = ModelDeploymentHistory::new(model, resource).map_err(JournalError::from)?;
        let mut writer = Self {
            sink,
            identity,
            history,
            previous: [0; 32],
            written_bytes: 0,
            written_receipts: 0,
            poisoned: false,
        };
        let (bytes, digest) = encode_frame(&header, &writer.previous)?;
        writer.write_frame(&bytes, digest)?;
        Ok(writer)
    }

    /// Appends the next receipt using the manager's current cumulative count.
    ///
    /// Call after each operation, not after a ring has overwritten earlier
    /// attempts. Domain/count errors leave the writer usable; I/O failure does
    /// not, even when some or all bytes may have reached storage.
    ///
    /// # Errors
    /// Rejects missing/duplicate/out-of-order receipts, capacity, or sink failure.
    pub fn append(
        &mut self,
        receipt: &ModelDeploymentReceipt,
        source_count: u64,
    ) -> Result<(), DeploymentStreamError> {
        self.check_open()?;
        if source_count != self.written_receipts + 1 {
            return Err(JournalError::Incomplete.into());
        }
        let (bytes, digest) = encode_frame(
            &self.identity.record(source_count, Some(receipt)),
            &self.previous,
        )?;
        self.check_size(bytes.len())?;
        self.history.push(*receipt).map_err(JournalError::from)?;
        self.write_frame(&bytes, digest)?;
        self.written_receipts = source_count;
        Ok(())
    }

    /// Seals a nonempty stream with an exact source count and returns its sink.
    ///
    /// A returned file still needs `sync_all` to make the footer durable. This
    /// consumes the writer on success or failure; no later append is possible.
    ///
    /// # Errors
    /// Rejects missing receipts, poison state, bounds, or footer write/flush failure.
    pub fn finish(mut self, source_count: u64) -> Result<W, DeploymentStreamError> {
        self.check_open()?;
        if self.written_receipts == 0 || source_count != self.written_receipts {
            return Err(JournalError::Incomplete.into());
        }
        let (bytes, digest) =
            encode_frame(&self.identity.record(source_count, None), &self.previous)?;
        self.write_frame(&bytes, digest)?;
        Ok(self.sink)
    }

    fn check_open(&self) -> Result<(), DeploymentStreamError> {
        if self.poisoned {
            Err(DeploymentStreamError::Poisoned)
        } else {
            Ok(())
        }
    }

    fn check_size(&self, next: usize) -> Result<(), JournalError> {
        if next > MAX_DEPLOYMENT_JOURNAL_BYTES.saturating_sub(self.written_bytes) {
            Err(JournalError::Bounds)
        } else {
            Ok(())
        }
    }

    fn write_frame(&mut self, bytes: &[u8], digest: [u8; 32]) -> Result<(), DeploymentStreamError> {
        self.check_open()?;
        self.check_size(bytes.len())?;
        self.poisoned = true;
        self.sink.write_all(bytes).map_err(JournalError::Io)?;
        self.sink.flush().map_err(JournalError::Io)?;
        self.previous = digest;
        self.written_bytes += bytes.len();
        self.poisoned = false;
        Ok(())
    }
}

impl<const CAPACITY: usize> DeploymentStreamWriter<File, CAPACITY> {
    /// Synchronizes accepted records to the file's backing storage.
    ///
    /// This blocks, is never called from actuator control, and does not guarantee
    /// crash-safe publication of the parent directory entry on every platform.
    ///
    /// # Errors
    /// Rejects a poisoned writer; a synchronization error poisons further writes.
    pub fn sync_all(&mut self) -> Result<(), DeploymentStreamError> {
        self.check_open()?;
        self.poisoned = true;
        self.sink.sync_all().map_err(JournalError::Io)?;
        self.poisoned = false;
        Ok(())
    }
}

/// Whether incremental evidence includes a valid final source-count seal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploymentStreamStatus {
    /// Footer and EOF were verified, with all declared receipts present.
    Complete,
    /// EOF followed a complete record, but no footer was present.
    Unfinished,
    /// EOF interrupted a length delimiter or record body after the valid header.
    TornTail,
}

/// Validated complete stream or explicitly incomplete prefix for diagnostics.
///
/// Recovery never executes model operations or changes the source file. A prefix
/// cannot be converted to a sealed journal by [`Self::into_journal`]. Checksums
/// detect corruption, not malicious replacement; even a valid footer proves only
/// the recorded source count, not the absence of later unrecorded operations.
#[derive(Debug)]
pub struct DeploymentStreamRecovery<const CAPACITY: usize> {
    identity: Identity,
    history: ModelDeploymentHistory<CAPACITY>,
    status: DeploymentStreamStatus,
    valid_bytes: u64,
}

impl<const CAPACITY: usize> DeploymentStreamRecovery<CAPACITY> {
    /// Reads a bounded stream, retaining only fully validated receipt frames.
    ///
    /// # Errors
    /// Invalid/missing header, complete but corrupt records, chain/identity/count
    /// contradictions, unsupported version, limits, trailing data after footer,
    /// and read failures reject the artifact without returning a partial history.
    /// Only actual EOF at an unfinished boundary yields a diagnostic prefix.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, JournalError> {
        validate_capacity::<CAPACITY>()?;
        let mut consumed = 0;
        let Frame::Record(header) = read_frame(reader, &mut consumed)? else {
            return Err(JournalError::Incomplete);
        };
        let (header, mut previous) = decode_frame(&header, &[0; 32])?;
        if !header.receipts.is_empty() || header.receipt_count != 0 {
            return Err(JournalError::Encoding);
        }
        let identity = Identity::decode(&header)?;
        let history = ModelDeploymentHistory::new(identity.model, identity.resource)?;
        let mut recovery = Self {
            identity,
            history,
            status: DeploymentStreamStatus::Unfinished,
            valid_bytes: consumed as u64,
        };
        loop {
            let frame = match read_frame(reader, &mut consumed)? {
                Frame::Eof => return Ok(recovery),
                Frame::Torn => {
                    recovery.status = DeploymentStreamStatus::TornTail;
                    return Ok(recovery);
                }
                Frame::Record(frame) => frame,
            };
            let (mut record, digest) = decode_frame(&frame, &previous)?;
            if Identity::decode(&record)? != identity {
                return Err(JournalError::Encoding);
            }
            let count = recovery.history.receipts().len() as u64;
            if record.receipts.is_empty() {
                if count == 0 || record.receipt_count != count {
                    return Err(JournalError::Incomplete);
                }
                let mut trailing = [0];
                if reader.read(&mut trailing).map_err(JournalError::Io)? != 0 {
                    return Err(JournalError::Encoding);
                }
                recovery.status = DeploymentStreamStatus::Complete;
                recovery.valid_bytes = consumed as u64;
                return Ok(recovery);
            }
            if record.receipt_count != count + 1 {
                return Err(JournalError::Incomplete);
            }
            let receipt = record.receipts.pop().ok_or(JournalError::Encoding)?;
            recovery
                .history
                .push(decode_model_deployment_receipt(receipt)?)?;
            previous = digest;
            recovery.valid_bytes = consumed as u64;
        }
    }

    /// Returns whether a footer was verified or how EOF interrupted recording.
    #[must_use]
    pub const fn status(&self) -> DeploymentStreamStatus {
        self.status
    }
    /// Returns the exact end byte offset of the last fully validated record.
    #[must_use]
    pub const fn valid_bytes(&self) -> u64 {
        self.valid_bytes
    }
    /// Returns the validated prefix, which is not necessarily complete history.
    #[must_use]
    pub const fn history(&self) -> &ModelDeploymentHistory<CAPACITY> {
        &self.history
    }
    /// Returns the recorded episode identity.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.identity.episode
    }
    /// Returns source runtime provenance, not live execution authority.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.identity.generation
    }

    /// Converts only a footer-verified stream into the existing sealed-journal API.
    ///
    /// # Errors
    /// Incomplete prefixes can never pass this conversion.
    pub fn into_journal(self) -> Result<ModelDeploymentJournal<CAPACITY>, JournalError> {
        if self.status != DeploymentStreamStatus::Complete {
            return Err(JournalError::Incomplete);
        }
        let count = self.history.receipts().len() as u64;
        ModelDeploymentJournal::new(
            self.identity.episode,
            self.identity.generation,
            self.history,
            count,
        )
    }
}

fn encode_frame(
    record: &dto::Journal,
    previous: &[u8; 32],
) -> Result<(Vec<u8>, [u8; 32]), JournalError> {
    let body = record.encode_to_vec();
    let digest: [u8; 32] = Sha256::new()
        .chain_update(previous)
        .chain_update(&body)
        .finalize()
        .into();
    let sealed = dto::SealedJournal {
        body,
        sha256: digest.to_vec(),
    };
    if sealed.encoded_len() > MAX_DEPLOYMENT_STREAM_RECORD_BYTES {
        return Err(JournalError::Bounds);
    }
    Ok((sealed.encode_length_delimited_to_vec(), digest))
}

fn decode_frame(
    bytes: &[u8],
    previous: &[u8; 32],
) -> Result<(dto::Journal, [u8; 32]), JournalError> {
    let sealed = dto::SealedJournal::decode(bytes).map_err(|_| JournalError::Encoding)?;
    if sealed.encode_to_vec() != bytes {
        return Err(JournalError::Encoding);
    }
    let digest: [u8; 32] = Sha256::new()
        .chain_update(previous)
        .chain_update(&sealed.body)
        .finalize()
        .into();
    if sealed.sha256 != digest {
        return Err(JournalError::Checksum);
    }
    validate_receipt_count::<1>(&sealed.body)?;
    let body = dto::Journal::decode(sealed.body.as_slice()).map_err(|_| JournalError::Encoding)?;
    if body.encode_to_vec() != sealed.body {
        return Err(JournalError::Encoding);
    }
    if body.version != DEPLOYMENT_STREAM_VERSION {
        return Err(JournalError::Version(body.version));
    }
    Ok((body, digest))
}

enum Frame {
    Record(Vec<u8>),
    Eof,
    Torn,
}

// Standard Protobuf varint length delimiter, checked before body allocation.
fn read_frame(reader: &mut impl Read, consumed: &mut usize) -> Result<Frame, JournalError> {
    let mut prefix = [0_u8; 10];
    for index in 0..prefix.len() {
        if reader
            .read(&mut prefix[index..=index])
            .map_err(JournalError::Io)?
            == 0
        {
            return Ok(if index == 0 { Frame::Eof } else { Frame::Torn });
        }
        *consumed += 1;
        if *consumed > MAX_DEPLOYMENT_JOURNAL_BYTES {
            return Err(JournalError::Bounds);
        }
        if prefix[index] & 0x80 != 0 {
            continue;
        }
        let prefix = &prefix[..=index];
        let len = prost::decode_length_delimiter(prefix).map_err(|_| JournalError::Encoding)?;
        if prost::length_delimiter_len(len) != prefix.len() {
            return Err(JournalError::Encoding);
        }
        if len > MAX_DEPLOYMENT_STREAM_RECORD_BYTES
            || len > MAX_DEPLOYMENT_JOURNAL_BYTES - *consumed
        {
            return Err(JournalError::Bounds);
        }
        let mut body = vec![0; len];
        let mut filled = 0;
        while filled < len {
            let read = reader.read(&mut body[filled..]).map_err(JournalError::Io)?;
            if read == 0 {
                return Ok(Frame::Torn);
            }
            filled += read;
            *consumed += read;
        }
        return Ok(Frame::Record(body));
    }
    Err(JournalError::Encoding)
}

/// Failure to append or finalize an incremental deployment recording.
#[derive(Debug)]
pub enum DeploymentStreamError {
    /// Receipt, stream, bound, or I/O failure.
    Journal(JournalError),
    /// A prior I/O failure prohibits further writes or a successful seal.
    Poisoned,
}
impl From<JournalError> for DeploymentStreamError {
    fn from(error: JournalError) -> Self {
        Self::Journal(error)
    }
}
impl fmt::Display for DeploymentStreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deployment stream failed: {self:?}")
    }
}
impl Error for DeploymentStreamError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Journal(error) => Some(error),
            Self::Poisoned => None,
        }
    }
}
