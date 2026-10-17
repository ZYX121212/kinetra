//! Sealed, bounded Protobuf artifacts for deployment recording and replay.

use kinetra_core::{
    EpisodeId, ModelDeploymentHistory, ModelDeploymentHistoryError, ModelId, RuntimeGenerationId,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

use crate::evidence::{id, parse_id, required};
use crate::model_deployment::{
    decode_model_deployment_receipt, decode_requirement, encode_model_deployment_receipt,
    encode_requirement,
};
use crate::{EvidenceError, deployment_wire as dto};

/// Maximum sealed deployment artifact size, including checksum and metadata.
pub const MAX_DEPLOYMENT_JOURNAL_BYTES: usize = 4 * 1024 * 1024;
/// Maximum receipts in a single deployment recording segment.
pub const MAX_DEPLOYMENT_JOURNAL_RECEIPTS: usize = 4096;
/// Exact independent deployment artifact version.
pub const DEPLOYMENT_JOURNAL_VERSION: u32 = 1;

/// Validated deployment recording scoped to one episode and runtime generation.
///
/// Sealing verifies the complete receipt count reported by the source manager.
/// A truncated ring cannot be relabeled a complete history. Reading verifies
/// checksum, canonical Protobuf, domain receipts, and their causal sequence.
/// Neither a checksum nor recorded success proves authenticity or live health.
#[derive(Debug, Clone)]
pub struct ModelDeploymentJournal<const CAPACITY: usize> {
    episode_id: EpisodeId,
    generation: RuntimeGenerationId,
    history: ModelDeploymentHistory<CAPACITY>,
}

impl<const CAPACITY: usize> ModelDeploymentJournal<CAPACITY> {
    /// Seals a nonempty history against the source's total emitted receipt count.
    ///
    /// # Errors
    ///
    /// Rejects excessive bounds, empty recordings, and evidence lost from a
    /// bounded source ring. Obtain `expected_receipts` from the deployment owner.
    pub fn new(
        episode_id: EpisodeId,
        generation: RuntimeGenerationId,
        history: ModelDeploymentHistory<CAPACITY>,
        expected_receipts: u64,
    ) -> Result<Self, DeploymentJournalError> {
        validate_capacity::<CAPACITY>()?;
        if history.receipts().is_empty() || history.receipts().len() as u64 != expected_receipts {
            return Err(DeploymentJournalError::Incomplete);
        }
        Ok(Self {
            episode_id,
            generation,
            history,
        })
    }

    /// Returns the recording episode identity.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.episode_id
    }
    /// Returns the source runtime generation, not a current runtime authority.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Returns the reconstructed revision selection and ordered receipts.
    #[must_use]
    pub const fn history(&self) -> &ModelDeploymentHistory<CAPACITY> {
        &self.history
    }

    /// Encodes a bounded checksum-sealed artifact outside control execution.
    ///
    /// # Errors
    ///
    /// Rejects artifacts exceeding the byte bound before output allocation.
    pub fn encode(&self) -> Result<Vec<u8>, DeploymentJournalError> {
        let body = dto::Journal {
            version: DEPLOYMENT_JOURNAL_VERSION,
            episode_id: id(self.episode_id.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            model_id: id(self.history.model_id().as_u128()),
            coordinator: Some(encode_requirement(self.history.resource())),
            receipts: self
                .history
                .receipts()
                .iter()
                .map(encode_model_deployment_receipt)
                .collect(),
            receipt_count: self.history.receipts().len() as u64,
        };
        if body.encoded_len() > MAX_DEPLOYMENT_JOURNAL_BYTES - 64 {
            return Err(DeploymentJournalError::Bounds);
        }
        let body = body.encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        let sealed = dto::SealedJournal { body, sha256 };
        Ok(sealed.encode_to_vec())
    }

    /// Decodes a complete artifact; no partial history escapes on any failure.
    ///
    /// # Errors
    ///
    /// Rejects bounds, truncation, checksum changes, unknown/duplicate/noncanonical
    /// Protobuf fields, unsupported version, lost receipts, and invalid history.
    pub fn decode(bytes: &[u8]) -> Result<Self, DeploymentJournalError> {
        validate_capacity::<CAPACITY>()?;
        if bytes.len() > MAX_DEPLOYMENT_JOURNAL_BYTES {
            return Err(DeploymentJournalError::Bounds);
        }
        let sealed =
            dto::SealedJournal::decode(bytes).map_err(|_| DeploymentJournalError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(DeploymentJournalError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(DeploymentJournalError::Checksum);
        }
        validate_receipt_count::<CAPACITY>(&sealed.body)?;
        let body = dto::Journal::decode(sealed.body.as_slice())
            .map_err(|_| DeploymentJournalError::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(DeploymentJournalError::Encoding);
        }
        if body.version != DEPLOYMENT_JOURNAL_VERSION {
            return Err(DeploymentJournalError::Version(body.version));
        }
        if body.receipts.len() > CAPACITY {
            return Err(DeploymentJournalError::Bounds);
        }
        let episode = EpisodeId::from_u128(parse_id(&body.episode_id)?);
        let generation = RuntimeGenerationId::new(parse_id(&body.runtime_generation)?)
            .ok_or(DeploymentJournalError::Incomplete)?;
        let mut history = ModelDeploymentHistory::new(
            ModelId::from_u128(parse_id(&body.model_id)?),
            decode_requirement(&required(body.coordinator, "deployment coordinator")?)?,
        )?;
        for receipt in body.receipts {
            history.push(decode_model_deployment_receipt(receipt)?)?;
        }
        Self::new(episode, generation, history, body.receipt_count)
    }

    /// Writes a sealed artifact and flushes the supplied non-control-plane sink.
    ///
    /// This can block. File owners must call `sync_all` before claiming durable
    /// storage, and should use `create_new` to avoid overwriting earlier evidence.
    /// A partial write remains invalid and is never automatically retried here.
    ///
    /// # Errors
    ///
    /// Returns encoding, size, or sink I/O failure.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), DeploymentJournalError> {
        writer
            .write_all(&self.encode()?)
            .map_err(DeploymentJournalError::Io)?;
        writer.flush().map_err(DeploymentJournalError::Io)
    }

    /// Reads one artifact through EOF with an explicit byte allocation bound.
    ///
    /// This can block and belongs on a recording or inspection worker. The source
    /// must end at this artifact; trailing bytes are rejected, not consumed as a
    /// second valid journal. No callbacks or actuator operations occur.
    ///
    /// # Errors
    ///
    /// Returns bounded read, decoding, integrity, or history validation failure.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, DeploymentJournalError> {
        validate_capacity::<CAPACITY>()?;
        let mut bytes = Vec::with_capacity(MAX_DEPLOYMENT_JOURNAL_BYTES + 1);
        reader
            .take(MAX_DEPLOYMENT_JOURNAL_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(DeploymentJournalError::Io)?;
        Self::decode(&bytes)
    }
}

pub(crate) fn validate_capacity<const CAPACITY: usize>() -> Result<(), DeploymentJournalError> {
    if CAPACITY == 0 || CAPACITY > MAX_DEPLOYMENT_JOURNAL_RECEIPTS {
        Err(DeploymentJournalError::Bounds)
    } else {
        Ok(())
    }
}

// Enforce repeated-message capacity before prost allocates any receipt DTOs.
// Empty nested messages otherwise amplify a small byte input into a huge Vec.
pub(crate) fn validate_receipt_count<const CAPACITY: usize>(
    mut bytes: &[u8],
) -> Result<(), DeploymentJournalError> {
    use prost::encoding::{DecodeContext, WireType, decode_key, skip_field};
    let mut count = 0;
    while !bytes.is_empty() {
        let (tag, kind) = decode_key(&mut bytes).map_err(|_| DeploymentJournalError::Encoding)?;
        if tag == 6 {
            if kind != WireType::LengthDelimited {
                return Err(DeploymentJournalError::Encoding);
            }
            count += 1;
            if count > CAPACITY {
                return Err(DeploymentJournalError::Bounds);
            }
        }
        skip_field(kind, tag, &mut bytes, DecodeContext::default())
            .map_err(|_| DeploymentJournalError::Encoding)?;
    }
    Ok(())
}

/// Failure to seal, persist, or reconstruct a deployment recording.
#[derive(Debug)]
pub enum DeploymentJournalError {
    /// Configured capacity or serialized artifact exceeds the hard bound.
    Bounds,
    /// Empty or missing receipts prevent complete reconstruction.
    Incomplete,
    /// Protobuf is malformed, truncated, noncanonical, or has trailing fields.
    Encoding,
    /// Artifact content no longer matches its corruption-detection checksum.
    Checksum,
    /// Artifact version is unsupported.
    Version(u32),
    /// Receipt fields contradict domain evidence.
    Evidence(EvidenceError),
    /// Receipts do not form a valid history.
    History(ModelDeploymentHistoryError),
    /// Source or sink failed; durability is not claimed.
    Io(io::Error),
}
impl From<EvidenceError> for DeploymentJournalError {
    fn from(error: EvidenceError) -> Self {
        Self::Evidence(error)
    }
}
impl From<ModelDeploymentHistoryError> for DeploymentJournalError {
    fn from(error: ModelDeploymentHistoryError) -> Self {
        Self::History(error)
    }
}
impl fmt::Display for DeploymentJournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deployment journal failed: {self:?}")
    }
}
impl Error for DeploymentJournalError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Evidence(error) => Some(error),
            Self::History(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Bounds
            | Self::Incomplete
            | Self::Encoding
            | Self::Checksum
            | Self::Version(_) => None,
        }
    }
}
