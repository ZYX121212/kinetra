//! Incremental execution evidence inside the existing offline archive boundary.
use super::{
    EpisodeArchive, EpisodeArchiveError as ArchiveError, MAX_EPISODE_ARCHIVE_BYTES,
    MAX_EPISODE_ARCHIVE_EVENTS, MAX_EPISODE_EVENT_BYTES, validate_event_bounds,
    validate_evidence_time, validate_terminal_shape,
};
use crate::evidence::{id, parse_id};
use crate::{decode_execution_event, encode_execution_event, episode_wire as dto, wire};
use kinetra_core::{
    EpisodeId, ExecutionEvent, ExecutionEventKind, ExecutionId, RuntimeGenerationId, RuntimeId,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    fs::File,
    io::{Read, Write},
};

/// Independent incremental execution stream version; not a sealed archive version.
pub const EPISODE_STREAM_VERSION: u32 = 4;
/// Maximum complete envelope size of one length-delimited event frame.
pub const MAX_EPISODE_STREAM_RECORD_BYTES: usize = MAX_EPISODE_EVENT_BYTES + 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
}
impl Identity {
    fn record(
        self,
        count: u64,
        event: Option<&ExecutionEvent>,
    ) -> Result<dto::Archive, ArchiveError> {
        let events = event
            .map(|event| {
                let encoded = encode_execution_event(event)?.encode_to_vec();
                if encoded.len() > MAX_EPISODE_EVENT_BYTES {
                    return Err(ArchiveError::Bounds);
                }
                Ok(encoded)
            })
            .transpose()?
            .into_iter()
            .collect();
        Ok(dto::Archive {
            version: EPISODE_STREAM_VERSION,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            event_count: count,
            events,
            deployment_journal: None,
        })
    }
    fn decode(record: &dto::Archive) -> Result<Self, ArchiveError> {
        if record.deployment_journal.is_some() {
            return Err(ArchiveError::Encoding);
        }
        Ok(Self {
            runtime: RuntimeId::new(parse_id(&record.runtime_id)?).ok_or(ArchiveError::Identity)?,
            generation: RuntimeGenerationId::new(parse_id(&record.runtime_generation)?)
                .ok_or(ArchiveError::Identity)?,
            episode: EpisodeId::from_u128(parse_id(&record.episode_id)?),
            execution: ExecutionId::from_u128(parse_id(&record.execution_id)?),
        })
    }
    fn validate(
        self,
        events: &[ExecutionEvent],
        event: &ExecutionEvent,
        allow_deferred_observation: bool,
    ) -> Result<(), ArchiveError> {
        if event.episode_id() != self.episode || event.execution_id() != self.execution {
            return Err(ArchiveError::Identity);
        }
        if event.sequence().get() != events.len() as u64
            || events
                .iter()
                .any(|prior| prior.event_id_ref() == event.event_id_ref())
        {
            return Err(ArchiveError::Sequence);
        }
        if let Some(prior) = events.last() {
            event
                .recorded_at()
                .checked_duration_since(prior.recorded_at())
                .map_err(|_| ArchiveError::Time)?;
            validate_evidence_time(events, event, allow_deferred_observation)?;
        }
        Ok(())
    }
}

/// Single-owner incremental writer for a new empty sink, outside actuator control.
///
/// Each append flushes one chained Protobuf event. This allocates and may block;
/// use a bounded handoff to a separate recording worker for control integration.
/// Device observations retain their original acquisition time after delayed arrival;
/// later ordinary evidence must still respect the previous evidence high-water mark.
/// Retained history, frame size and total bytes are bounded. File flush is not
/// durability; use `sync_all`. Dropping never writes an implicit ending marker.
#[derive(Debug)]
pub struct EpisodeStreamWriter<W, const CAPACITY: usize> {
    sink: W,
    identity: Identity,
    events: Vec<ExecutionEvent>,
    previous: [u8; 32],
    written_bytes: usize,
    poisoned: bool,
}
impl<W: Write, const C: usize> EpisodeStreamWriter<W, C> {
    /// Writes a header with fixed source identity after validating capacity.
    /// # Errors
    /// Rejects invalid identities/capacity or sink failure; a partial header may remain.
    pub fn new(
        sink: W,
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        episode: EpisodeId,
        execution: ExecutionId,
    ) -> Result<Self, EpisodeStreamError> {
        capacity::<C>()?;
        let identity = Identity {
            runtime,
            generation,
            episode,
            execution,
        };
        let header = identity.record(0, None)?;
        Identity::decode(&header)?;
        let mut writer = Self {
            sink,
            identity,
            events: Vec::with_capacity(C),
            previous: [0; 32],
            written_bytes: 0,
            poisoned: false,
        };
        writer.write_record(&header)?;
        Ok(writer)
    }
    /// Appends exactly the next event with its cumulative source count.
    /// # Errors
    /// Domain/count/bound errors leave the writer usable. Any write/flush error
    /// poisons it permanently because bytes may have partially reached the sink.
    pub fn append(
        &mut self,
        event: &ExecutionEvent,
        source_count: u64,
    ) -> Result<(), EpisodeStreamError> {
        self.check_open()?;
        if self.events.len() == C {
            return Err(ArchiveError::Bounds.into());
        }
        if source_count != self.events.len() as u64 + 1 {
            return Err(ArchiveError::Incomplete.into());
        }
        self.identity.validate(&self.events, event, true)?;
        // Encoding alone does not reject every unrepresentable domain identifier.
        decode_execution_event(encode_execution_event(event).map_err(ArchiveError::from)?)
            .map_err(ArchiveError::from)?;
        self.write_record(&self.identity.record(source_count, Some(event))?)?;
        self.events.push(*event);
        Ok(())
    }
    /// Explicitly seals a terminal source snapshot and returns its sink.
    /// # Errors
    /// Rejects missing terminal evidence, mismatched source count, poison or I/O.
    /// A returned file still needs synchronization; no source-file repair is attempted.
    pub fn finish(mut self, source_count: u64) -> Result<W, EpisodeStreamError> {
        self.check_open()?;
        if source_count != self.events.len() as u64 {
            return Err(ArchiveError::Incomplete.into());
        }
        let joint = self
            .events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::JointIntentProposed);
        validate_terminal_shape(&self.events, 2, joint)?;
        self.write_record(&self.identity.record(source_count, None)?)?;
        Ok(self.sink)
    }
    fn check_open(&self) -> Result<(), EpisodeStreamError> {
        if self.poisoned {
            Err(EpisodeStreamError::Poisoned)
        } else {
            Ok(())
        }
    }
    fn write_record(&mut self, record: &dto::Archive) -> Result<(), EpisodeStreamError> {
        let (bytes, digest) = encode_frame(record, &self.previous)?;
        if bytes.len() > MAX_EPISODE_ARCHIVE_BYTES.saturating_sub(self.written_bytes) {
            return Err(ArchiveError::Bounds.into());
        }
        self.poisoned = true;
        self.sink.write_all(&bytes).map_err(ArchiveError::from)?;
        self.sink.flush().map_err(ArchiveError::from)?;
        self.previous = digest;
        self.written_bytes += bytes.len();
        self.poisoned = false;
        Ok(())
    }
}
impl<const C: usize> EpisodeStreamWriter<File, C> {
    /// Synchronizes appended records outside control; does not publish the directory.
    /// # Errors
    /// A sync failure poisons the writer and prohibits a successful footer.
    pub fn sync_all(&mut self) -> Result<(), EpisodeStreamError> {
        self.check_open()?;
        self.poisoned = true;
        self.sink.sync_all().map_err(ArchiveError::from)?;
        self.poisoned = false;
        Ok(())
    }
}

/// How a bounded execution stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpisodeStreamStatus {
    /// Explicit final source count and EOF verified; causality still requires replay.
    Complete,
    /// EOF after a complete frame without an ending marker.
    Unfinished,
    /// EOF interrupted a delimiter or body after a valid header.
    TornTail,
}
/// Structurally validated execution history, possibly an incomplete diagnostic prefix.
/// Corruption is rejected rather than silently repaired; checksums are not authentication.
#[derive(Debug)]
pub struct EpisodeStreamRecovery<const CAPACITY: usize> {
    identity: Identity,
    events: Vec<ExecutionEvent>,
    status: EpisodeStreamStatus,
    valid_bytes: u64,
}
impl<const C: usize> EpisodeStreamRecovery<C> {
    /// Checks that an offline handoff capture extends this unfinished source.
    ///
    /// Compares all four source identities and every retained event, including
    /// recording times and causal IDs. The persisted prefix may be shorter than
    /// the accepted handoff prefix because queued events can be lost. It must
    /// not include the first rejected/local-only event. This bounded comparison
    /// allocates nothing and never modifies or seals either source.
    ///
    /// Passing proves source consistency only. Independently replay the capture
    /// with trusted domain limits/timing before publication. Equality and hashes
    /// are not authentication or proof of storage durability.
    /// # Errors
    /// Rejects sealed originals, missing final reports, mismatched identities,
    /// persisted evidence beyond the handoff boundary or changed prefix events.
    pub fn validate_handoff_capture<const A: usize, const D: usize>(
        &self,
        capture: &EpisodeArchive<A, D>,
    ) -> Result<(), HandoffCaptureError> {
        if self.status == EpisodeStreamStatus::Complete {
            return Err(HandoffCaptureError::SealedOriginal);
        }
        let kinetra_core::ExecutionEventPayload::JointRecordingHandoffFailed { failure } = capture
            .events()
            .last()
            .ok_or(HandoffCaptureError::MissingReport)?
            .payload()
        else {
            return Err(HandoffCaptureError::MissingReport);
        };
        if self.identity
            != (Identity {
                runtime: capture.runtime_id(),
                generation: capture.generation(),
                episode: capture.episode_id(),
                execution: capture.execution_id(),
            })
        {
            return Err(HandoffCaptureError::Identity);
        }
        if self.events.len() as u64 > failure.first_local_sequence().get() {
            return Err(HandoffCaptureError::PrefixBeyondHandoff);
        }
        for (index, event) in self.events.iter().enumerate() {
            if capture.events().get(index) != Some(event) {
                return Err(HandoffCaptureError::PrefixMismatch {
                    sequence: event.sequence(),
                });
            }
        }
        Ok(())
    }
    /// Reads bounded chained frames without changing the source.
    /// # Errors
    /// Rejects bad/missing header, malformed complete frames, checksum/identity/count
    /// contradictions, limits, trailing data after footer or I/O failure. Only EOF
    /// yields an unfinished or torn diagnostic prefix.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, ArchiveError> {
        Self::read_version_from(reader, EPISODE_STREAM_VERSION, false)
    }

    fn read_version_from(
        reader: &mut impl Read,
        version: u32,
        legacy: bool,
    ) -> Result<Self, ArchiveError> {
        capacity::<C>()?;
        let mut consumed = 0;
        let Frame::Record(header) = read_frame(reader, &mut consumed)? else {
            return Err(ArchiveError::Incomplete);
        };
        let (header, mut previous) = decode_frame(&header, &[0; 32], version)?;
        if !header.events.is_empty() || header.event_count != 0 {
            return Err(ArchiveError::Encoding);
        }
        let identity = Identity::decode(&header)?;
        let mut recovery = Self {
            identity,
            events: Vec::with_capacity(C),
            status: EpisodeStreamStatus::Unfinished,
            valid_bytes: consumed as u64,
        };
        loop {
            let frame = match read_frame(reader, &mut consumed)? {
                Frame::Eof => return Ok(recovery),
                Frame::Torn => {
                    recovery.status = EpisodeStreamStatus::TornTail;
                    return Ok(recovery);
                }
                Frame::Record(frame) => frame,
            };
            let (mut record, digest) = decode_frame(&frame, &previous, version)?;
            if Identity::decode(&record)? != identity {
                return Err(ArchiveError::Identity);
            }
            let count = recovery.events.len() as u64;
            if record.events.is_empty() {
                if count == 0 || record.event_count != count {
                    return Err(ArchiveError::Incomplete);
                }
                let joint = recovery
                    .events
                    .iter()
                    .any(|event| event.kind() == ExecutionEventKind::JointIntentProposed);
                validate_terminal_shape(&recovery.events, 2, joint)?;
                let mut trailing = [0];
                if reader.read(&mut trailing)? != 0 {
                    return Err(ArchiveError::Encoding);
                }
                recovery.status = EpisodeStreamStatus::Complete;
                recovery.valid_bytes = consumed as u64;
                return Ok(recovery);
            }
            if record.event_count != count + 1 {
                return Err(ArchiveError::Incomplete);
            }
            if recovery.events.len() == C {
                return Err(ArchiveError::Bounds);
            }
            let bytes = record.events.pop().ok_or(ArchiveError::Encoding)?;
            let encoded = wire::ExecutionEvent::decode(bytes.as_slice())
                .map_err(|_| ArchiveError::Encoding)?;
            if encoded.encode_to_vec() != bytes {
                return Err(ArchiveError::Encoding);
            }
            let event = decode_execution_event(encoded)?;
            if legacy
                && (matches!(
                    event.kind(),
                    ExecutionEventKind::WorldFrameEntity
                        | ExecutionEventKind::WorldFrameCommitted
                        | ExecutionEventKind::WorldModelPublicationBound
                        | ExecutionEventKind::WorldVisualPublicationBound
                        | ExecutionEventKind::VisualMotionChecked
                        | ExecutionEventKind::WorldEntityInvalidated
                        | ExecutionEventKind::CalibrationAcceptanceRecorded
                        | ExecutionEventKind::WorldIntentProposed
                        | ExecutionEventKind::WorldMotionChecked
                        | ExecutionEventKind::WorldCommandPrepared
                ) || matches!(
                    event.payload_ref(),
                    kinetra_core::ExecutionEventPayload::FallbackStarted {
                        trigger: kinetra_core::FallbackTrigger::WorldPrecondition,
                        ..
                    }
                ) || matches!(event.payload_ref(), kinetra_core::ExecutionEventPayload::Terminal { receipt }
                if matches!(receipt.termination(), kinetra_core::ExecutionTermination::Failed {
                    reason: kinetra_core::ExecutionFailureReason::WorldPreconditionFailed, ..
                })))
            {
                return Err(ArchiveError::Encoding);
            }
            identity.validate(&recovery.events, &event, !legacy)?;
            recovery.events.push(event);
            previous = digest;
            recovery.valid_bytes = consumed as u64;
        }
    }
    /// Returns footer completeness separately from task/physical outcome.
    #[must_use]
    pub const fn status(&self) -> EpisodeStreamStatus {
        self.status
    }
    /// Returns the end offset of the last fully validated frame.
    #[must_use]
    pub const fn valid_bytes(&self) -> u64 {
        self.valid_bytes
    }
    /// Borrows recovered events, which may be only a prefix.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        &self.events
    }
    /// Returns recorded execution identity, never execution authority.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.identity.execution
    }
    /// Converts only a footer-verified stream to the existing archive API.
    /// # Errors
    /// Rejects incomplete streams even when a task terminal appeared before EOF.
    pub fn into_archive(self) -> Result<EpisodeArchive<C, 1>, ArchiveError> {
        if self.status != EpisodeStreamStatus::Complete {
            return Err(ArchiveError::Incomplete);
        }
        let count = self.events.len() as u64;
        EpisodeArchive::new(
            self.identity.runtime,
            self.identity.generation,
            self.events,
            count,
            None,
        )
    }
}

/// Contradiction between an unfinished external stream and an offline capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffCaptureError {
    /// The original already has an explicit complete footer.
    SealedOriginal,
    /// The capture does not end in an explicit local handoff report.
    MissingReport,
    /// Runtime, generation, episode or execution identities differ.
    Identity,
    /// The original contains an event reported as rejected/local-only.
    PrefixBeyondHandoff,
    /// A persisted source event differs from the same capture sequence.
    PrefixMismatch {
        /// First contradictory source sequence.
        sequence: kinetra_core::EventSequence,
    },
}
impl fmt::Display for HandoffCaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "inconsistent offline handoff capture: {self:?}")
    }
}
impl Error for HandoffCaptureError {}

fn capacity<const C: usize>() -> Result<(), ArchiveError> {
    if C == 0 || C > MAX_EPISODE_ARCHIVE_EVENTS {
        Err(ArchiveError::Bounds)
    } else {
        Ok(())
    }
}
fn encode_frame(
    record: &dto::Archive,
    previous: &[u8; 32],
) -> Result<(Vec<u8>, [u8; 32]), ArchiveError> {
    let body = record.encode_to_vec();
    let digest: [u8; 32] = Sha256::new()
        .chain_update(previous)
        .chain_update(&body)
        .finalize()
        .into();
    let sealed = dto::SealedArchive {
        body,
        sha256: digest.to_vec(),
    };
    if sealed.encoded_len() > MAX_EPISODE_STREAM_RECORD_BYTES {
        return Err(ArchiveError::Bounds);
    }
    Ok((sealed.encode_length_delimited_to_vec(), digest))
}
fn decode_frame(
    bytes: &[u8],
    previous: &[u8; 32],
    expected_version: u32,
) -> Result<(dto::Archive, [u8; 32]), ArchiveError> {
    let sealed = dto::SealedArchive::decode(bytes).map_err(|_| ArchiveError::Encoding)?;
    if sealed.encode_to_vec() != bytes {
        return Err(ArchiveError::Encoding);
    }
    let digest: [u8; 32] = Sha256::new()
        .chain_update(previous)
        .chain_update(&sealed.body)
        .finalize()
        .into();
    if sealed.sha256 != digest {
        return Err(ArchiveError::Checksum);
    }
    validate_event_bounds::<1>(&sealed.body)?;
    let body = dto::Archive::decode(sealed.body.as_slice()).map_err(|_| ArchiveError::Encoding)?;
    if body.encode_to_vec() != sealed.body {
        return Err(ArchiveError::Encoding);
    }
    if body.version != expected_version {
        return Err(ArchiveError::Version(body.version));
    }
    Ok((body, digest))
}
/// Read-only diagnostic recovery of historical version-3 execution streams.
///
/// This distinct type has no writer, resume, upgrade or archive-conversion API.
/// It preserves historical evidence without synthesizing World checks, and
/// rejects new World event tags even if the enclosing version is forged as 3.
/// Completeness describes framing only, never physical success or replay proof.
#[derive(Debug)]
pub struct LegacyEpisodeStreamRecovery<const C: usize> {
    recovered: EpisodeStreamRecovery<C>,
}
impl<const C: usize> LegacyEpisodeStreamRecovery<C> {
    /// Reads only version 3, preserving all existing bounds and checksums.
    ///
    /// # Errors
    ///
    /// Rejects other/mixed versions, World events and malformed or inconsistent
    /// frames. EOF may yield an unfinished or torn diagnostic prefix.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, ArchiveError> {
        Ok(Self {
            recovered: EpisodeStreamRecovery::read_version_from(reader, 3, true)?,
        })
    }
    /// Borrows historical events without converting them to current execution.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        self.recovered.events()
    }
    /// Returns framing completeness separately from outcome verification.
    #[must_use]
    pub const fn status(&self) -> EpisodeStreamStatus {
        self.recovered.status()
    }
    /// Returns the offset of the last validated historical frame.
    #[must_use]
    pub const fn valid_bytes(&self) -> u64 {
        self.recovered.valid_bytes()
    }
    /// Returns recorded identity, never execution authority.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.recovered.execution_id()
    }
}

enum Frame {
    Record(Vec<u8>),
    Eof,
    Torn,
}
fn read_frame(reader: &mut impl Read, consumed: &mut usize) -> Result<Frame, ArchiveError> {
    let mut prefix = [0_u8; 10];
    for index in 0..prefix.len() {
        if reader.read(&mut prefix[index..=index])? == 0 {
            return Ok(if index == 0 { Frame::Eof } else { Frame::Torn });
        }
        *consumed += 1;
        if *consumed > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(ArchiveError::Bounds);
        }
        if prefix[index] & 0x80 != 0 {
            continue;
        }
        let prefix = &prefix[..=index];
        let len = prost::decode_length_delimiter(prefix).map_err(|_| ArchiveError::Encoding)?;
        if prost::length_delimiter_len(len) != prefix.len() {
            return Err(ArchiveError::Encoding);
        }
        if len > MAX_EPISODE_STREAM_RECORD_BYTES || len > MAX_EPISODE_ARCHIVE_BYTES - *consumed {
            return Err(ArchiveError::Bounds);
        }
        let mut body = vec![0; len];
        let mut filled = 0;
        while filled < len {
            let read = reader.read(&mut body[filled..])?;
            if read == 0 {
                return Ok(Frame::Torn);
            }
            filled += read;
            *consumed += read;
        }
        return Ok(Frame::Record(body));
    }
    Err(ArchiveError::Encoding)
}
/// Incremental execution stream failure.
#[derive(Debug)]
pub enum EpisodeStreamError {
    /// Invalid archive evidence, bounds or I/O failure.
    Archive(ArchiveError),
    /// Prior I/O failure makes a successful continuation or seal unsafe.
    Poisoned,
}
impl From<ArchiveError> for EpisodeStreamError {
    fn from(error: ArchiveError) -> Self {
        Self::Archive(error)
    }
}
impl fmt::Display for EpisodeStreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "episode stream failed: {self:?}")
    }
}
impl Error for EpisodeStreamError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            Self::Poisoned => None,
        }
    }
}
