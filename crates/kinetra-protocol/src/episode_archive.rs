//! Bounded offline envelope joining physical evidence to optional model history.
#[path = "context_archive.rs"]
mod context_archive;
pub use context_archive::{
    COMPACT_CONTEXT_ARCHIVE_VERSION, CONTEXT_ARCHIVE_VERSION, ContextArchive, ContextArchiveError,
    ContextArchiveFreshness, LEARNING_CONTEXT_ARCHIVE_VERSION, LearningContextArchive,
    MAX_CONTEXT_ARCHIVE_BYTES, MAX_CONTEXT_BODY_BYTES,
};
#[path = "context_query_archive.rs"]
mod context_query_archive;
pub use context_query_archive::{
    CONTEXT_QUERY_ARCHIVE_VERSION, ContextQueryArchive, ContextQueryArchiveError,
    ContextQueryOutcome, MAX_CONTEXT_QUERY_ARCHIVE_BYTES,
};
#[path = "memory_query_archive.rs"]
mod memory_query_archive;
pub use memory_query_archive::{
    MAX_MEMORY_QUERY_ARCHIVE_BYTES, MEMORY_QUERY_ARCHIVE_VERSION, MemoryQueryArchive,
    MemoryQueryArchiveError, MemoryQueryOutcome,
};

#[path = "memory_archive.rs"]
mod memory_archive;
pub use memory_archive::{
    MAX_MEMORY_ARCHIVE_BYTES, MEMORY_ARCHIVE_VERSION, MemoryArchive, MemoryArchiveError,
};

#[path = "task_origin.rs"]
pub(crate) mod task_origin;
pub use task_origin::{
    MAX_TASK_ORIGIN_ARCHIVE_BYTES, TASK_ORIGIN_ARCHIVE_VERSION, TaskOriginArchive, TaskOriginError,
};

#[path = "episode_stream.rs"]
mod stream;
pub use stream::{
    EPISODE_STREAM_VERSION, EpisodeStreamError, EpisodeStreamRecovery, EpisodeStreamStatus,
    EpisodeStreamWriter, HandoffCaptureError, LegacyEpisodeStreamRecovery,
    MAX_EPISODE_STREAM_RECORD_BYTES,
};

use crate::evidence::{id, parse_id};
use crate::{
    DeploymentJournalError, EvidenceError, ModelDeploymentJournal, decode_execution_event,
    encode_execution_event, episode_wire as dto, wire,
};
use kinetra_core::{
    EpisodeId, ExecutionEvent, ExecutionEventKind, ExecutionId, RuntimeGenerationId, RuntimeId,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Maximum complete archive bytes, including its checksum and optional deployment log.
pub const MAX_EPISODE_ARCHIVE_BYTES: usize = 16 * 1024 * 1024;
/// Maximum physical events per single-execution archive.
pub const MAX_EPISODE_ARCHIVE_EVENTS: usize = 4096;
/// Maximum encoded bytes of one nested physical event.
pub const MAX_EPISODE_EVENT_BYTES: usize = 64 * 1024;
/// Independent offline archive version; not a live control protocol version.
pub const EPISODE_ARCHIVE_VERSION: u32 = 3;

/// One bounded, identity-bound physical execution and optional model journal.
///
/// This checks integrity, typed event decoding, contiguous sequence from zero,
/// event identity/recording-time ordering, terminal presence, and journal identity binding.
/// Version 2 permits deferred device observations, joint evidence and owner results
/// after a task terminal;
/// version 1 retains its original stricter shape when decoding. Version 3 adds
/// typed skill-transformation failure; versions 1/2 cannot carry that new event.
/// No version validates causality.
/// It is NOT proof of causal correctness, authenticity, durability, or successful
/// physical outcome. Run runtime causal replay before presenting a validated
/// execution, and deployment-linked replay when a model journal is present.
/// Only one execution/model history is supported; sensor payloads stay handles.
#[derive(Debug)]
pub struct EpisodeArchive<const EVENTS: usize, const DEPLOYMENTS: usize> {
    version: u32,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
    events: Vec<ExecutionEvent>,
    deployment: Option<ModelDeploymentJournal<DEPLOYMENTS>>,
}
impl<const E: usize, const D: usize> EpisodeArchive<E, D> {
    /// Binds a complete source event stream and optional sealed model history.
    ///
    /// `source_event_count` must come from the recorder, not a truncated retained
    /// slice. Call outside control. This does not run physical causal replay.
    ///
    /// # Errors
    /// Rejects capacity, missing events, sequence/identity/time mismatch, absent
    /// terminal evidence, or deployment episode/generation mismatch.
    pub fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        events: Vec<ExecutionEvent>,
        source_event_count: u64,
        deployment: Option<ModelDeploymentJournal<D>>,
    ) -> Result<Self, EpisodeArchiveError> {
        Self::new_version(
            runtime,
            generation,
            events,
            source_event_count,
            deployment,
            EPISODE_ARCHIVE_VERSION,
        )
    }
    fn new_version(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        events: Vec<ExecutionEvent>,
        source_event_count: u64,
        deployment: Option<ModelDeploymentJournal<D>>,
        version: u32,
    ) -> Result<Self, EpisodeArchiveError> {
        validate_capacity::<E, D>()?;
        if events.len() > E {
            return Err(EpisodeArchiveError::Bounds);
        }
        if events.is_empty() || events.len() as u64 != source_event_count {
            return Err(EpisodeArchiveError::Incomplete);
        }
        let first = &events[0];
        let episode = first.episode_id();
        let execution = first.execution_id();
        let joint = events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::JointIntentProposed);
        // Offline validation retains only bounded prefix facts. In particular, a
        // deferred observation never lowers the non-joint evidence high-water mark.
        let mut seen_ids = BTreeSet::new();
        let mut highest_evidence = first;
        let mut prefix_has_joint = false;
        for (index, event) in events.iter().enumerate() {
            if (version == 1 && event.kind() == ExecutionEventKind::CalibrationAcceptanceRecorded)
                || (version < 3 && event.kind() == ExecutionEventKind::SkillFailed)
            {
                return Err(EpisodeArchiveError::Encoding);
            }
            if event.episode_id() != episode || event.execution_id() != execution {
                return Err(EpisodeArchiveError::Identity);
            }
            if event.sequence().get() != index as u64 {
                return Err(EpisodeArchiveError::Sequence);
            }
            if !seen_ids.insert(*event.event_id_ref()) {
                return Err(EpisodeArchiveError::Sequence);
            }
            if index > 0 {
                let previous = &events[index - 1];
                if event
                    .recorded_at()
                    .checked_duration_since(previous.recorded_at())
                    .is_err()
                {
                    return Err(EpisodeArchiveError::Time);
                }
                if version == 1 {
                    event
                        .evidence_at()
                        .checked_duration_since(previous.evidence_at())
                        .map_err(|_| EpisodeArchiveError::Time)?;
                } else {
                    let reference = if prefix_has_joint {
                        previous
                    } else {
                        highest_evidence
                    };
                    validate_evidence_reference(reference, event, true, prefix_has_joint)?;
                }
            }
            // Iterator::max_by_key chooses the last entry on an equal key.
            if event.evidence_at().as_nanos() >= highest_evidence.evidence_at().as_nanos() {
                highest_evidence = event;
            }
            prefix_has_joint |= event.kind() == ExecutionEventKind::JointIntentProposed;
        }
        validate_terminal_shape(&events, version, joint)?;
        if let Some(journal) = &deployment {
            if journal.episode_id() != episode || journal.generation() != generation {
                return Err(EpisodeArchiveError::Identity);
            }
        }
        Ok(Self {
            version,
            runtime,
            generation,
            episode,
            execution,
            events,
            deployment,
        })
    }
    /// Recorded source runtime identity, not live authority.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime
    }
    /// Recorded process generation; equality is not authentication.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Common episode identity of all physical and deployment evidence.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.episode
    }
    /// Single physical execution represented by this archive.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.execution
    }
    /// Immutable typed physical evidence, not yet causally replayed.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        &self.events
    }
    /// Optional complete model history bound to the same episode and generation.
    #[must_use]
    pub const fn deployment(&self) -> Option<&ModelDeploymentJournal<D>> {
        self.deployment.as_ref()
    }

    /// Encodes canonical, checksum-sealed Protobuf outside control execution.
    ///
    /// # Errors
    /// Returns size, event conversion, or nested deployment encoding failure.
    pub fn encode(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let mut body = dto::Archive {
            version: self.version,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            events: Vec::with_capacity(self.events.len()),
            deployment_journal: self
                .deployment
                .as_ref()
                .map(ModelDeploymentJournal::encode)
                .transpose()?,
            event_count: self.events.len() as u64,
        };
        let mut size = body.encoded_len();
        for event in &self.events {
            let event = encode_execution_event(event)?;
            let len = event.encoded_len();
            if len > MAX_EPISODE_EVENT_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            size += len + 10;
            if size > MAX_EPISODE_ARCHIVE_BYTES - 64 {
                return Err(EpisodeArchiveError::Bounds);
            }
            body.events.push(event.encode_to_vec());
        }
        let body = body.encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        Ok(dto::SealedArchive { body, sha256 }.encode_to_vec())
    }
    /// Decodes bounded evidence; no partial archive escapes on failure.
    ///
    /// # Errors
    /// Rejects excess bytes/events, malformed or noncanonical Protobuf, checksum,
    /// version, typed evidence, ordering, and nested journal identity failures.
    pub fn decode(bytes: &[u8]) -> Result<Self, EpisodeArchiveError> {
        validate_capacity::<E, D>()?;
        if bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        let sealed =
            dto::SealedArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(EpisodeArchiveError::Checksum);
        }
        validate_event_bounds::<E>(&sealed.body)?;
        let body = dto::Archive::decode(sealed.body.as_slice())
            .map_err(|_| EpisodeArchiveError::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(EpisodeArchiveError::Encoding);
        }
        if !matches!(body.version, 1 | 2 | EPISODE_ARCHIVE_VERSION) {
            return Err(EpisodeArchiveError::Version(body.version));
        }
        let runtime =
            RuntimeId::new(parse_id(&body.runtime_id)?).ok_or(EpisodeArchiveError::Identity)?;
        let generation = RuntimeGenerationId::new(parse_id(&body.runtime_generation)?)
            .ok_or(EpisodeArchiveError::Identity)?;
        let episode = EpisodeId::from_u128(parse_id(&body.episode_id)?);
        let execution = ExecutionId::from_u128(parse_id(&body.execution_id)?);
        let mut events = Vec::with_capacity(body.events.len());
        for bytes in body.events {
            let event = wire::ExecutionEvent::decode(bytes.as_slice())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
            if event.encode_to_vec() != bytes {
                return Err(EpisodeArchiveError::Encoding);
            }
            events.push(decode_execution_event(event)?);
        }
        let deployment = body
            .deployment_journal
            .as_deref()
            .map(ModelDeploymentJournal::decode)
            .transpose()?;
        let archive = Self::new_version(
            runtime,
            generation,
            events,
            body.event_count,
            deployment,
            body.version,
        )?;
        if archive.episode != episode || archive.execution != execution {
            return Err(EpisodeArchiveError::Identity);
        }
        Ok(archive)
    }
    /// Decodes original bounded bytes and returns their entire-file SHA-256.
    /// # Errors
    /// Preserves all archive errors. Digest is integrity only; callers separately
    /// bind trusted identities and run causal replay before projecting facts.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), EpisodeArchiveError> {
        let archive = Self::decode(bytes)?;
        Ok((archive, Sha256::digest(bytes).into()))
    }
    /// Returns the preserved original offline schema version.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.version
    }
    /// Writes and flushes outside control; file owners must separately synchronize.
    ///
    /// # Errors
    /// Returns encoding or I/O failure; partial files are not complete archives.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), EpisodeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(EpisodeArchiveError::Io)?;
        writer.flush().map_err(EpisodeArchiveError::Io)
    }
    /// Publishes a new archive through a same-directory staging file on Unix.
    ///
    /// Call outside control, in a trusted directory exclusively managed by the
    /// caller. Both names must be distinct direct children of the same parent.
    /// Creates staging with mode 0600, syncs contents, creates a non-overwriting
    /// hard link at the destination, syncs the directory, removes staging and
    /// syncs the directory again. Success means these filesystem syncs succeeded,
    /// not universal power-loss durability or authenticated/causally valid data.
    ///
    /// # Errors
    /// Retains staging on failure when possible; never removes the destination.
    /// The typed error distinguishes publication and synchronization states.
    #[cfg(unix)]
    pub fn publish_new(
        &self,
        destination: &std::path::Path,
        staging: &std::path::Path,
    ) -> Result<(), ArchivePublishError> {
        self.publish_file(destination, staging, false)
    }

    /// Resumes publication of a caller-validated, existing staging archive on Unix.
    ///
    /// Same ownership requirements as `publish_new`. The staging bytes must equal
    /// this archive's complete canonical encoding. If destination already links
    /// the same inode, resumes directory sync/cleanup; unrelated destinations are
    /// never replaced, even when their bytes match. Validate causal replay before
    /// calling this method. A missing staging name is not inferred to mean success.
    ///
    /// # Errors
    /// Rejects changed/truncated staging, unrelated destination, or filesystem
    /// failure while retaining an explicit publication state.
    #[cfg(unix)]
    pub fn publish_staged(
        &self,
        destination: &std::path::Path,
        staging: &std::path::Path,
    ) -> Result<(), ArchivePublishError> {
        self.publish_file(destination, staging, true)
    }

    #[cfg(unix)]
    fn publish_file(
        &self,
        destination: &std::path::Path,
        staging: &std::path::Path,
        resume: bool,
    ) -> Result<(), ArchivePublishError> {
        use ArchivePublicationState::{Durable, NotPublished, Published};
        use ArchivePublishStage as Stage;
        use std::fs::{File, OpenOptions};
        use std::os::unix::fs::OpenOptionsExt;
        let fail = |stage, state, source| ArchivePublishError {
            stage,
            state,
            source,
        };
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        let stage_parent = staging
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        if destination.file_name().is_none()
            || staging.file_name().is_none()
            || destination.file_name() == staging.file_name()
            || parent != stage_parent
        {
            return Err(fail(
                Stage::Paths,
                NotPublished,
                EpisodeArchiveError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "distinct same-directory archive paths required",
                )),
            ));
        }
        let bytes = self
            .encode()
            .map_err(|error| fail(Stage::Encoding, NotPublished, error))?;
        let directory = File::open(parent)
            .map_err(|error| fail(Stage::Directory, NotPublished, error.into()))?;
        if resume
            && !std::fs::symlink_metadata(staging)
                .map_err(|error| fail(Stage::Staging, NotPublished, error.into()))?
                .is_file()
        {
            return Err(fail(
                Stage::Staging,
                NotPublished,
                EpisodeArchiveError::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "staging must be a regular file",
                )),
            ));
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        if !resume {
            options.create_new(true).mode(0o600);
        }
        let mut file = options
            .open(staging)
            .map_err(|error| fail(Stage::Staging, NotPublished, error.into()))?;
        if resume {
            let mut existing = Vec::with_capacity(bytes.len());
            (&mut file)
                .take(bytes.len() as u64 + 1)
                .read_to_end(&mut existing)
                .map_err(|error| fail(Stage::Staging, NotPublished, error.into()))?;
            if existing != bytes {
                return Err(fail(
                    Stage::Staging,
                    NotPublished,
                    EpisodeArchiveError::Encoding,
                ));
            }
        } else {
            file.write_all(&bytes)
                .map_err(|error| fail(Stage::Staging, NotPublished, error.into()))?;
        }
        file.sync_all()
            .map_err(|error| fail(Stage::StagingSync, NotPublished, error.into()))?;
        directory
            .sync_all()
            .map_err(|error| fail(Stage::StagingDirectorySync, NotPublished, error.into()))?;
        if let Err(error) = std::fs::hard_link(staging, destination) {
            let same_file = resume
                && error.kind() == io::ErrorKind::AlreadyExists
                && destination_is_staging(destination, &file);
            if !same_file {
                return Err(fail(Stage::Destination, NotPublished, error.into()));
            }
        }
        directory
            .sync_all()
            .map_err(|error| fail(Stage::DestinationSync, Published, error.into()))?;
        std::fs::remove_file(staging)
            .map_err(|error| fail(Stage::Cleanup, Durable, error.into()))?;
        directory
            .sync_all()
            .map_err(|error| fail(Stage::CleanupSync, Durable, error.into()))?;
        Ok(())
    }

    /// Reads through EOF with a hard byte bound, outside control execution.
    ///
    /// # Errors
    /// Returns I/O, byte bound, integrity, or evidence validation failure.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, EpisodeArchiveError> {
        validate_capacity::<E, D>()?;
        let mut bytes = Vec::with_capacity(MAX_EPISODE_ARCHIVE_BYTES + 1);
        reader
            .take(MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode(&bytes)
    }
}
#[cfg(unix)]
fn destination_is_staging(destination: &std::path::Path, staging: &std::fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(destination)
        .ok()
        .zip(staging.metadata().ok())
        .is_some_and(|(target, source)| {
            target.is_file() && target.dev() == source.dev() && target.ino() == source.ino()
        })
}

// Structural time validation only; runtime replay must join observations to ACKs.
fn validate_evidence_time(
    previous: &[ExecutionEvent],
    event: &ExecutionEvent,
    allow_deferred_observation: bool,
) -> Result<(), EpisodeArchiveError> {
    let joint = previous
        .iter()
        .any(|entry| entry.kind() == ExecutionEventKind::JointIntentProposed);
    let reference = if joint {
        previous.last()
    } else {
        previous
            .iter()
            .max_by_key(|entry| entry.evidence_at().as_nanos())
    };
    let Some(reference) = reference else {
        return Ok(());
    };
    validate_evidence_reference(reference, event, allow_deferred_observation, joint)
}

fn validate_evidence_reference(
    reference: &ExecutionEvent,
    event: &ExecutionEvent,
    allow_deferred_observation: bool,
    joint: bool,
) -> Result<(), EpisodeArchiveError> {
    if let Err(error) = event
        .evidence_at()
        .checked_duration_since(reference.evidence_at())
    {
        let deferred = (allow_deferred_observation && event.kind() == ExecutionEventKind::Observed)
            || (joint && deferred_joint_evidence(event.kind()));
        if !deferred || !matches!(error, kinetra_core::TimeError::BeforeStart { .. }) {
            return Err(EpisodeArchiveError::Time);
        }
    }
    Ok(())
}

fn deferred_joint_evidence(kind: ExecutionEventKind) -> bool {
    matches!(
        kind,
        ExecutionEventKind::JointObserved
            | ExecutionEventKind::JointCommandPrepared
            | ExecutionEventKind::JointStopReserved
            | ExecutionEventKind::AuthorityAllowed
            | ExecutionEventKind::ModelInferenceCompleted
            | ExecutionEventKind::Dispatched
            | ExecutionEventKind::Acknowledged
            | ExecutionEventKind::VerificationCompleted
            | ExecutionEventKind::FallbackVerified
            | ExecutionEventKind::DeadlineExceeded
    )
}
fn validate_terminal_shape(
    events: &[ExecutionEvent],
    version: u32,
    joint: bool,
) -> Result<(), EpisodeArchiveError> {
    let terminal = events
        .iter()
        .rposition(|event| {
            matches!(
                event.kind(),
                ExecutionEventKind::VerificationCompleted | ExecutionEventKind::Terminal
            )
        })
        .ok_or(EpisodeArchiveError::Incomplete)?;
    if terminal + 1 == events.len() {
        return Ok(());
    }
    if events
        .iter()
        .rev()
        .skip(1)
        .any(|event| event.kind() == ExecutionEventKind::JointRecordingHandoffFailed)
    {
        return Err(EpisodeArchiveError::Incomplete);
    }
    if version == 1
        || !joint
        || events[terminal].kind() != ExecutionEventKind::Terminal
        || !events[..terminal].iter().any(|event| {
            matches!(
                event.kind(),
                ExecutionEventKind::JointFaultStopBound
                    | ExecutionEventKind::JointStopAdmissionRejected
                    | ExecutionEventKind::JointArrivalStopAdmissionRejected
            )
        })
        || events[terminal + 1..].iter().any(|event| {
            !matches!(
                event.kind(),
                ExecutionEventKind::JointCompletionReceived
                    | ExecutionEventKind::JointRecordingHandoffFailed
            )
        })
    {
        return Err(EpisodeArchiveError::Incomplete);
    }
    Ok(())
}

fn validate_capacity<const E: usize, const D: usize>() -> Result<(), EpisodeArchiveError> {
    if E == 0 || E > MAX_EPISODE_ARCHIVE_EVENTS {
        return Err(EpisodeArchiveError::Bounds);
    }
    crate::deployment_journal::validate_capacity::<D>()?;
    Ok(())
}
fn validate_event_bounds<const E: usize>(mut bytes: &[u8]) -> Result<(), EpisodeArchiveError> {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    let mut count = 0;
    while !bytes.is_empty() {
        let (tag, kind) = decode_key(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if tag == 6 {
            if kind != WireType::LengthDelimited {
                return Err(EpisodeArchiveError::Encoding);
            }
            count += 1;
            let len = decode_varint(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
            if count > E || len > MAX_EPISODE_EVENT_BYTES as u64 {
                return Err(EpisodeArchiveError::Bounds);
            }
            bytes = bytes
                .get(usize::try_from(len).map_err(|_| EpisodeArchiveError::Bounds)?..)
                .ok_or(EpisodeArchiveError::Encoding)?;
        } else {
            skip_field(kind, tag, &mut bytes, DecodeContext::default())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
        }
    }
    Ok(())
}

/// Independent version of the offline World source/execution join container.
pub const WORLD_EPISODE_ARCHIVE_VERSION: u32 = 1;
/// Maximum sealed World bundle bytes; each member also has its own archive bound.
pub const MAX_WORLD_EPISODE_ARCHIVE_BYTES: usize = 2 * MAX_EPISODE_ARCHIVE_BYTES + 512;

/// Bounded complete-frame source prefix, with no physical task terminal.
///
/// Checks stream structure only. Runtime World catalogue replay must validate
/// frames, ownership, revisions and geometry before using this evidence.
#[derive(Debug)]
pub struct WorldSourceArchive<const EVENTS: usize> {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
    events: Vec<ExecutionEvent>,
}
impl<const E: usize> WorldSourceArchive<E> {
    /// Captures an owner-local catalogue source prefix outside control.
    /// `source_event_count` must be the producer count, not a retained-slice count.
    ///
    /// # Errors
    /// Rejects bounds, missing commit tail, mixed identities, noncontiguous
    /// sequence, repeated event IDs, non-World events or regressing clocks.
    pub fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        events: Vec<ExecutionEvent>,
        source_event_count: u64,
    ) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > MAX_EPISODE_ARCHIVE_EVENTS || events.len() > E {
            return Err(EpisodeArchiveError::Bounds);
        }
        let first = events.first().ok_or(EpisodeArchiveError::Incomplete)?;
        if events.len() as u64 != source_event_count
            || !events.last().is_some_and(|event| {
                matches!(
                    event.kind(),
                    ExecutionEventKind::WorldFrameCommitted
                        | ExecutionEventKind::WorldEntityInvalidated
                )
            })
        {
            return Err(EpisodeArchiveError::Incomplete);
        }
        let episode = first.episode_id();
        let execution = first.execution_id();
        if episode.as_u128() == 0 || execution.as_u128() == 0 {
            return Err(EpisodeArchiveError::Identity);
        }
        for (index, event) in events.iter().enumerate() {
            if event.episode_id() != episode
                || event.execution_id() != execution
                || event.event_id().as_u128() == 0
            {
                return Err(EpisodeArchiveError::Identity);
            }
            if event.sequence().get() != index as u64
                || events[..index]
                    .iter()
                    .any(|previous| previous.event_id_ref() == event.event_id_ref())
            {
                return Err(EpisodeArchiveError::Sequence);
            }
            if !matches!(
                event.kind(),
                ExecutionEventKind::WorldFrameEntity
                    | ExecutionEventKind::WorldFrameCommitted
                    | ExecutionEventKind::WorldVisualPublicationBound
                    | ExecutionEventKind::WorldEntityInvalidated
            ) {
                return Err(EpisodeArchiveError::Encoding);
            }
            if index > 0 {
                let previous = &events[index - 1];
                event
                    .recorded_at()
                    .checked_duration_since(previous.recorded_at())
                    .map_err(|_| EpisodeArchiveError::Time)?;
                event
                    .evidence_at()
                    .checked_duration_since(previous.evidence_at())
                    .map_err(|_| EpisodeArchiveError::Time)?;
            }
        }
        Ok(Self {
            runtime,
            generation,
            episode,
            execution,
            events,
        })
    }
    /// Recorded source runtime; not authenticated authority.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime
    }
    /// Recorded source process generation.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Source Episode, distinct from the consuming physical Episode.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.episode
    }
    /// Source execution referenced by the model publication lineage.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.execution
    }
    /// Immutable, structurally validated source events; not causally replayed.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        &self.events
    }
    /// Encodes a standalone bounded World source prefix with integrity checksum.
    /// This grants no source authority, consumer ACK or physical execution proof.
    /// # Errors
    /// Rejects event conversion or the same bounded archive byte limits.
    pub fn encode(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let body = self.encode_body()?;
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        Ok(bytes)
    }

    /// Writes/flushes a standalone prefix outside control; owner must sync/close.
    /// # Errors
    /// Preserves original write/flush failure and bounded conversion errors.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), EpisodeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(EpisodeArchiveError::Io)?;
        writer.flush().map_err(EpisodeArchiveError::Io)
    }

    /// Reads at most the archive bound plus one rejection probe outside control.
    /// # Errors
    /// Rejects original I/O, invalid capacity and the full standalone decode rules.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > MAX_EPISODE_ARCHIVE_EVENTS {
            return Err(EpisodeArchiveError::Bounds);
        }
        let mut bytes = Vec::new();
        reader
            .take(MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode(&bytes)
    }

    /// Decodes canonical checksum-sealed source metadata without renewing time.
    /// No authentication or physical/source-to-consumer causal join is implied.
    /// # Errors
    /// Rejects bounds, unknown/noncanonical fields, checksum, nested event limits,
    /// identity/sequence/time/count and incomplete frame commits.
    pub fn decode(bytes: &[u8]) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > MAX_EPISODE_ARCHIVE_EVENTS || bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        let sealed =
            dto::SealedArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(EpisodeArchiveError::Checksum);
        }
        Self::decode_body(&sealed.body)
    }

    fn encode_body(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let mut body = dto::WorldSourceArchive {
            version: WORLD_EPISODE_ARCHIVE_VERSION,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            events: Vec::with_capacity(self.events.len()),
            event_count: self.events.len() as u64,
        };
        let mut size = body.encoded_len();
        for event in &self.events {
            let bytes = encode_execution_event(event)?.encode_to_vec();
            if bytes.len() > MAX_EPISODE_EVENT_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            size += bytes.len() + 10;
            if size > MAX_EPISODE_ARCHIVE_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            body.events.push(bytes);
        }
        Ok(body.encode_to_vec())
    }
    fn decode_body(bytes: &[u8]) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > MAX_EPISODE_ARCHIVE_EVENTS || bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        validate_event_bounds::<E>(bytes)?;
        let body =
            dto::WorldSourceArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if body.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if body.version != WORLD_EPISODE_ARCHIVE_VERSION {
            return Err(EpisodeArchiveError::Version(body.version));
        }
        let runtime =
            RuntimeId::new(parse_id(&body.runtime_id)?).ok_or(EpisodeArchiveError::Identity)?;
        let generation = RuntimeGenerationId::new(parse_id(&body.runtime_generation)?)
            .ok_or(EpisodeArchiveError::Identity)?;
        let mut events = Vec::with_capacity(body.events.len());
        for bytes in body.events {
            let event = wire::ExecutionEvent::decode(bytes.as_slice())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
            if event.encode_to_vec() != bytes {
                return Err(EpisodeArchiveError::Encoding);
            }
            events.push(decode_execution_event(event)?);
        }
        let source = Self::new(runtime, generation, events, body.event_count)?;
        if source.episode.as_u128() != parse_id(&body.episode_id)?
            || source.execution.as_u128() != parse_id(&body.execution_id)?
        {
            return Err(EpisodeArchiveError::Identity);
        }
        Ok(source)
    }
}

/// Independent version of the offline calibration acceptance source container.
pub const CALIBRATION_SOURCE_ARCHIVE_VERSION: u32 = 1;

/// Complete bounded owner acceptance prefix, separate from physical task evidence.
///
/// The independently supplied owner is checked against every transition. Integrity
/// and history ordering are validated, not owner authenticity, physical accuracy,
/// recorder durability or the semantic join to a consuming motion execution.
/// Construct, encode and decode outside control; these methods allocate.
#[derive(Debug)]
pub struct CalibrationSourceArchive<const EVENTS: usize> {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
    events: Vec<ExecutionEvent>,
    history: kinetra_core::CalibrationAcceptanceHistory<EVENTS>,
}
impl<const E: usize> CalibrationSourceArchive<E> {
    /// Retains a complete source prefix against an independently trusted owner.
    /// Producer count must be the recorded count, not a truncated slice length.
    /// # Errors
    /// Rejects capacity, missing records, mixed identity, sequence/clock errors,
    /// non-calibration payloads or invalid owner/revision/calibration history.
    pub fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        owner: kinetra_core::StateSourceId,
        events: Vec<ExecutionEvent>,
        source_event_count: u64,
    ) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > kinetra_core::MAX_CALIBRATION_HISTORY || events.len() > E {
            return Err(EpisodeArchiveError::Bounds);
        }
        let first = events.first().ok_or(EpisodeArchiveError::Incomplete)?;
        if events.len() as u64 != source_event_count {
            return Err(EpisodeArchiveError::Incomplete);
        }
        let episode = first.episode_id();
        let execution = first.execution_id();
        if episode.as_u128() == 0 || execution.as_u128() == 0 {
            return Err(EpisodeArchiveError::Identity);
        }
        let mut history = kinetra_core::CalibrationAcceptanceHistory::<E>::new(owner)
            .map_err(EpisodeArchiveError::Calibration)?;
        for (index, event) in events.iter().enumerate() {
            if event.episode_id() != episode
                || event.execution_id() != execution
                || event.event_id().as_u128() == 0
            {
                return Err(EpisodeArchiveError::Identity);
            }
            if event.sequence().get() != index as u64
                || events[..index]
                    .iter()
                    .any(|old| old.event_id_ref() == event.event_id_ref())
            {
                return Err(EpisodeArchiveError::Sequence);
            }
            if index > 0 {
                event
                    .recorded_at()
                    .checked_duration_since(events[index - 1].recorded_at())
                    .map_err(|_| EpisodeArchiveError::Time)?;
            }
            let kinetra_core::ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance } =
                event.payload_ref()
            else {
                return Err(EpisodeArchiveError::Encoding);
            };
            history
                .push(*acceptance)
                .map_err(EpisodeArchiveError::Calibration)?;
        }
        Ok(Self {
            runtime,
            generation,
            episode,
            execution,
            events,
            history,
        })
    }
    /// Recorded runtime, not authenticated authority.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime
    }
    /// Original source process generation.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Independent source Episode.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.episode
    }
    /// Original source execution.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.execution
    }
    /// Exact retained source events, never reconstructed from consumer snapshots.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        &self.events
    }
    /// Validated source history for decision-time queries; freshness is not renewed.
    #[must_use]
    pub const fn history(&self) -> &kinetra_core::CalibrationAcceptanceHistory<E> {
        &self.history
    }
    /// Encodes the bounded source and a corruption-detection checksum.
    /// # Errors
    /// Rejects event conversion and byte bounds. No I/O or durability is implied.
    pub fn encode(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let mut body = dto::CalibrationSourceArchive {
            version: CALIBRATION_SOURCE_ARCHIVE_VERSION,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            events: Vec::with_capacity(self.events.len()),
            event_count: self.events.len() as u64,
        };
        let mut size = body.encoded_len();
        for event in &self.events {
            let bytes = encode_execution_event(event)?.encode_to_vec();
            if bytes.len() > MAX_EPISODE_EVENT_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            size += bytes.len() + 10;
            if size > MAX_EPISODE_ARCHIVE_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            body.events.push(bytes);
        }
        let body = body.encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Writes and flushes the complete source outside control.
    ///
    /// The file owner must separately synchronize and publish atomically when
    /// required; flushing alone does not establish durable storage.
    /// # Errors
    /// Returns conversion, bounds or sink failures without claiming durability.
    pub fn write_to<W: Write>(&self, writer: &mut W) -> Result<(), EpisodeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(EpisodeArchiveError::Io)?;
        writer.flush().map_err(EpisodeArchiveError::Io)
    }
    /// Reads at most the fixed byte bound plus one rejection probe outside control.
    /// # Errors
    /// Rejects read failures and the same integrity/history failures as decode.
    pub fn read_from<R: Read>(
        reader: &mut R,
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, EpisodeArchiveError> {
        if E == 0 || E > kinetra_core::MAX_CALIBRATION_HISTORY {
            return Err(EpisodeArchiveError::Bounds);
        }
        let mut bytes = Vec::new();
        reader
            .take(MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode(&bytes, owner)
    }
    /// Reopens the source atomically against an independently trusted owner.
    ///
    /// Checks nested lengths before decoding repeated event payloads. A checksum
    /// is not authentication; callers must establish source provenance separately.
    /// # Errors
    /// Rejects bounds, corruption, noncanonical bytes, version, count, identities,
    /// payload substitution and invalid owner acceptance history.
    pub fn decode(
        bytes: &[u8],
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, EpisodeArchiveError> {
        if E == 0
            || E > kinetra_core::MAX_CALIBRATION_HISTORY
            || bytes.len() > MAX_EPISODE_ARCHIVE_BYTES
        {
            return Err(EpisodeArchiveError::Bounds);
        }
        let sealed =
            dto::SealedArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(EpisodeArchiveError::Checksum);
        }
        validate_event_bounds::<E>(&sealed.body)?;
        let body = dto::CalibrationSourceArchive::decode(sealed.body.as_slice())
            .map_err(|_| EpisodeArchiveError::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(EpisodeArchiveError::Encoding);
        }
        if body.version != CALIBRATION_SOURCE_ARCHIVE_VERSION {
            return Err(EpisodeArchiveError::Version(body.version));
        }
        let runtime =
            RuntimeId::new(parse_id(&body.runtime_id)?).ok_or(EpisodeArchiveError::Identity)?;
        let generation = RuntimeGenerationId::new(parse_id(&body.runtime_generation)?)
            .ok_or(EpisodeArchiveError::Identity)?;
        let mut events = Vec::with_capacity(body.events.len());
        for bytes in body.events {
            let event = wire::ExecutionEvent::decode(bytes.as_slice())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
            if event.encode_to_vec() != bytes {
                return Err(EpisodeArchiveError::Encoding);
            }
            events.push(decode_execution_event(event)?);
        }
        let source = Self::new(runtime, generation, owner, events, body.event_count)?;
        if source.episode.as_u128() != parse_id(&body.episode_id)?
            || source.execution.as_u128() != parse_id(&body.execution_id)?
        {
            return Err(EpisodeArchiveError::Identity);
        }
        Ok(source)
    }
}

/// Offline corruption-sealed World source and consuming physical execution.
///
/// Both streams must describe the same runtime generation and distinct Episodes.
/// This verifies structure and integrity, not the semantic join, authentication,
/// physical success or durability. Run `replay_world_with_source` on the decoded
/// members with a trusted profile before presenting a verified outcome. Source
/// events must represent the owner-local catalogue used by decisions; remote
/// producer events without recorded consumption are not interchangeable.
#[derive(Debug)]
pub struct WorldEpisodeArchive<const EVENTS: usize, const SOURCES: usize, const DEPLOYMENTS: usize>
{
    execution: EpisodeArchive<EVENTS, DEPLOYMENTS>,
    source: WorldSourceArchive<SOURCES>,
}
impl<const E: usize, const S: usize, const D: usize> WorldEpisodeArchive<E, S, D> {
    /// Hashes every current byte with fixed scratch storage and a complete-bundle ceiling.
    /// This does not decode or authenticate anything. Only equality with an independently
    /// retained digest of a fully decoded/replayed original can reuse that original projection.
    /// A caller must separately recapture source availability, identity and commissioned profile.
    /// # Errors
    /// Preserves original reader errors and refuses the first byte beyond the finite ceiling.
    pub fn original_bytes_digest(reader: &mut impl Read) -> Result<[u8; 32], EpisodeArchiveError> {
        let mut scratch = [0u8; 8192];
        let mut hash = Sha256::new();
        let mut total = 0usize;
        loop {
            let remaining = MAX_WORLD_EPISODE_ARCHIVE_BYTES + 1 - total;
            let available = remaining.min(scratch.len());
            let read = reader
                .read(&mut scratch[..available])
                .map_err(EpisodeArchiveError::Io)?;
            if read == 0 {
                return Ok(hash.finalize().into());
            }
            total += read;
            if total > MAX_WORLD_EPISODE_ARCHIVE_BYTES {
                return Err(EpisodeArchiveError::Bounds);
            }
            hash.update(&scratch[..read]);
        }
    }
    /// Strictly decodes a complete original bundle and hashes every original byte.
    /// The digest is an integrity reference, never source authentication or replay proof.
    /// # Errors
    /// Preserves structural, canonical, capacity and checksum errors from complete decoding.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), EpisodeArchiveError> {
        let archive = Self::decode(bytes)?;
        Ok((archive, Sha256::digest(bytes).into()))
    }
    /// Reads at most the complete bundle ceiling plus a sentinel, then strictly decodes.
    /// Returns the digest of the original bytes, without reencoding or refreshing source time.
    /// Caller owns non-control IO, deadlines and independently expected source association.
    /// # Errors
    /// Rejects IO, capacity, canonical, checksum, version and member validation failures.
    pub fn read_from_with_digest(
        reader: &mut impl Read,
    ) -> Result<(Self, [u8; 32]), EpisodeArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode_with_digest(&bytes)
    }
    /// Joins separately captured source and consumer streams outside control.
    ///
    /// # Errors
    /// Rejects runtime/generation mismatch, shared Episodes or an execution
    /// without a World proposal. Runtime replay must still validate causality.
    pub fn new(
        execution: EpisodeArchive<E, D>,
        source: WorldSourceArchive<S>,
    ) -> Result<Self, EpisodeArchiveError> {
        if execution.runtime_id() != source.runtime_id()
            || execution.generation() != source.generation()
            || execution.episode_id() == source.episode_id()
        {
            return Err(EpisodeArchiveError::Identity);
        }
        if !execution
            .events()
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::WorldIntentProposed)
        {
            return Err(EpisodeArchiveError::Incomplete);
        }
        Ok(Self { execution, source })
    }
    /// Structurally validated physical member; still requires causal replay.
    #[must_use]
    pub const fn execution(&self) -> &EpisodeArchive<E, D> {
        &self.execution
    }
    /// Complete-frame source prefix; still requires source-linked replay.
    #[must_use]
    pub const fn source(&self) -> &WorldSourceArchive<S> {
        &self.source
    }
    /// Encodes both bounded members and an outer corruption checksum.
    ///
    /// # Errors
    /// Returns member conversion, size or nested deployment failures.
    pub fn encode(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let body = dto::WorldLinkedArchive {
            version: WORLD_EPISODE_ARCHIVE_VERSION,
            execution_archive: self.execution.encode()?,
            source_archive: self.source.encode_body()?,
        }
        .encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_WORLD_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes all members atomically; checks nested lengths before allocation.
    ///
    /// # Errors
    /// Rejects bounds, canonical encoding, checksum, versions or stream shape.
    pub fn decode(bytes: &[u8]) -> Result<Self, EpisodeArchiveError> {
        if bytes.len() > MAX_WORLD_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        let sealed =
            dto::SealedArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(EpisodeArchiveError::Checksum);
        }
        validate_world_member_bounds(&sealed.body)?;
        let body = dto::WorldLinkedArchive::decode(sealed.body.as_slice())
            .map_err(|_| EpisodeArchiveError::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(EpisodeArchiveError::Encoding);
        }
        if body.version != WORLD_EPISODE_ARCHIVE_VERSION {
            return Err(EpisodeArchiveError::Version(body.version));
        }
        Self::new(
            EpisodeArchive::decode(&body.execution_archive)?,
            WorldSourceArchive::decode_body(&body.source_archive)?,
        )
    }
    /// Writes and flushes outside control; caller separately synchronizes files.
    ///
    /// # Errors
    /// Returns encoding or I/O failure; partial writes are not complete bundles.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), EpisodeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(EpisodeArchiveError::Io)?;
        writer.flush().map_err(EpisodeArchiveError::Io)
    }
    /// Reads at most the bundle bound plus one byte outside control.
    ///
    /// # Errors
    /// Rejects oversized, incomplete or malformed members, checksum and I/O errors.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, EpisodeArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode(&bytes)
    }
}
/// Independent version of the three-stream offline visual archive.
pub const VISUAL_EPISODE_ARCHIVE_VERSION: u32 = 1;
/// Maximum complete physical/World/calibration bundle bytes, including seals.
pub const MAX_VISUAL_EPISODE_ARCHIVE_BYTES: usize =
    MAX_WORLD_EPISODE_ARCHIVE_BYTES + MAX_EPISODE_ARCHIVE_BYTES + 512;

/// Bounded physical, World and independent calibration evidence in one envelope.
///
/// All members must have the same runtime/generation and distinct Episodes.
/// Integrity and structure do not prove causality, authenticity or success. Run
/// runtime `replay_world_with_visual_sources` with independently trusted profiles
/// before presenting any verified outcome. Offline I/O grants no actuator access.
#[derive(Debug)]
pub struct VisualEpisodeArchive<const E: usize, const S: usize, const C: usize, const D: usize> {
    world: WorldEpisodeArchive<E, S, D>,
    calibration: CalibrationSourceArchive<C>,
}
impl<const E: usize, const S: usize, const C: usize, const D: usize>
    VisualEpisodeArchive<E, S, C, D>
{
    /// Joins validated members outside control without fabricating source metadata.
    /// # Errors
    /// Rejects runtime/generation or Episode collision and missing visual binding.
    pub fn new(
        world: WorldEpisodeArchive<E, S, D>,
        calibration: CalibrationSourceArchive<C>,
    ) -> Result<Self, EpisodeArchiveError> {
        let physical = world.execution();
        if physical.runtime_id() != calibration.runtime_id()
            || physical.generation() != calibration.generation()
            || physical.episode_id() == calibration.episode_id()
            || world.source().episode_id() == calibration.episode_id()
        {
            return Err(EpisodeArchiveError::Identity);
        }
        if !physical
            .events()
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::WorldVisualPublicationBound)
        {
            return Err(EpisodeArchiveError::Incomplete);
        }
        Ok(Self { world, calibration })
    }
    /// Borrows physical and World members; still requires semantic joint replay.
    #[must_use]
    pub const fn world(&self) -> &WorldEpisodeArchive<E, S, D> {
        &self.world
    }
    /// Borrows independently validated owner calibration history.
    #[must_use]
    pub const fn calibration(&self) -> &CalibrationSourceArchive<C> {
        &self.calibration
    }
    /// Encodes bounded members and an outer corruption seal outside control.
    /// # Errors
    /// Returns member conversion or size failures, without claiming durability.
    pub fn encode(&self) -> Result<Vec<u8>, EpisodeArchiveError> {
        let body = dto::VisualLinkedArchive {
            version: VISUAL_EPISODE_ARCHIVE_VERSION,
            world_archive: self.world.encode()?,
            calibration_archive: self.calibration.encode()?,
        }
        .encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_VISUAL_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes atomically against independently configured calibration owner.
    /// # Errors
    /// Rejects capacities, byte/member bounds, seals/canonical encoding, versions,
    /// owner substitution and runtime/generation/Episode identity disagreement.
    pub fn decode(
        bytes: &[u8],
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, EpisodeArchiveError> {
        Self::validate_capacities()?;
        if bytes.len() > MAX_VISUAL_EPISODE_ARCHIVE_BYTES {
            return Err(EpisodeArchiveError::Bounds);
        }
        let sealed =
            dto::SealedArchive::decode(bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(EpisodeArchiveError::Encoding);
        }
        if Sha256::digest(&sealed.body).as_slice() != sealed.sha256 {
            return Err(EpisodeArchiveError::Checksum);
        }
        validate_visual_member_bounds(&sealed.body)?;
        let body = dto::VisualLinkedArchive::decode(sealed.body.as_slice())
            .map_err(|_| EpisodeArchiveError::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(EpisodeArchiveError::Encoding);
        }
        if body.version != VISUAL_EPISODE_ARCHIVE_VERSION {
            return Err(EpisodeArchiveError::Version(body.version));
        }
        Self::new(
            WorldEpisodeArchive::decode(&body.world_archive)?,
            CalibrationSourceArchive::decode(&body.calibration_archive, owner)?,
        )
    }
    /// Writes and flushes offline; caller separately syncs and publishes files.
    /// # Errors
    /// Returns encoding or I/O failure; a partial write is not a complete bundle.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), EpisodeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(EpisodeArchiveError::Io)?;
        writer.flush().map_err(EpisodeArchiveError::Io)
    }
    /// Reads at most the bundle byte bound plus one overflow probe, outside control.
    /// # Errors
    /// Rejects invalid capacity before I/O and returns bounded decode/I/O failures.
    pub fn read_from(
        reader: &mut impl Read,
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, EpisodeArchiveError> {
        Self::validate_capacities()?;
        let mut bytes = Vec::new();
        reader
            .take(MAX_VISUAL_EPISODE_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(EpisodeArchiveError::Io)?;
        Self::decode(&bytes, owner)
    }
    fn validate_capacities() -> Result<(), EpisodeArchiveError> {
        if E == 0
            || E > MAX_EPISODE_ARCHIVE_EVENTS
            || S == 0
            || S > MAX_EPISODE_ARCHIVE_EVENTS
            || C == 0
            || C > kinetra_core::MAX_CALIBRATION_HISTORY
        {
            return Err(EpisodeArchiveError::Bounds);
        }
        Ok(())
    }
}
fn validate_visual_member_bounds(mut bytes: &[u8]) -> Result<(), EpisodeArchiveError> {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    while !bytes.is_empty() {
        let (tag, kind) = decode_key(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if matches!(tag, 2 | 3) {
            if kind != WireType::LengthDelimited {
                return Err(EpisodeArchiveError::Encoding);
            }
            let len = decode_varint(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
            let limit = if tag == 2 {
                MAX_WORLD_EPISODE_ARCHIVE_BYTES
            } else {
                MAX_EPISODE_ARCHIVE_BYTES
            };
            if len > limit as u64 {
                return Err(EpisodeArchiveError::Bounds);
            }
            bytes = bytes
                .get(usize::try_from(len).map_err(|_| EpisodeArchiveError::Bounds)?..)
                .ok_or(EpisodeArchiveError::Encoding)?;
        } else {
            skip_field(kind, tag, &mut bytes, DecodeContext::default())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
        }
    }
    Ok(())
}

fn validate_world_member_bounds(mut bytes: &[u8]) -> Result<(), EpisodeArchiveError> {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    while !bytes.is_empty() {
        let (tag, kind) = decode_key(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
        if matches!(tag, 2 | 3) {
            if kind != WireType::LengthDelimited {
                return Err(EpisodeArchiveError::Encoding);
            }
            let len = decode_varint(&mut bytes).map_err(|_| EpisodeArchiveError::Encoding)?;
            if len > MAX_EPISODE_ARCHIVE_BYTES as u64 {
                return Err(EpisodeArchiveError::Bounds);
            }
            bytes = bytes
                .get(usize::try_from(len).map_err(|_| EpisodeArchiveError::Bounds)?..)
                .ok_or(EpisodeArchiveError::Encoding)?;
        } else {
            skip_field(kind, tag, &mut bytes, DecodeContext::default())
                .map_err(|_| EpisodeArchiveError::Encoding)?;
        }
    }
    Ok(())
}

/// Offline archive integrity, shape, or identity validation failed.
#[derive(Debug)]
pub enum EpisodeArchiveError {
    /// Configured, serialized, or nested-event capacity exceeded.
    Bounds,
    /// Source event count is incomplete or no terminal event is present.
    Incomplete,
    /// Runtime, episode, generation, or execution identities disagree.
    Identity,
    /// Event sequences are not contiguous from zero or an event ID repeats.
    Sequence,
    /// Recorded or authoritative event times regress or mix clocks.
    Time,
    /// Protobuf is malformed, truncated, or noncanonical.
    Encoding,
    /// Bytes no longer match their corruption-detection checksum.
    Checksum,
    /// An unsupported independent archive version was supplied.
    Version(u32),
    /// An event field cannot be reconstructed into a domain value.
    Evidence(EvidenceError),
    /// Independent calibration owner/revision/time history failed validation.
    Calibration(kinetra_core::CalibrationHistoryError),
    /// Embedded model history failed validation.
    Deployment(DeploymentJournalError),
    /// Source or sink failed; no durability is claimed.
    Io(io::Error),
}
impl From<EvidenceError> for EpisodeArchiveError {
    fn from(error: EvidenceError) -> Self {
        Self::Evidence(error)
    }
}
impl From<DeploymentJournalError> for EpisodeArchiveError {
    fn from(error: DeploymentJournalError) -> Self {
        Self::Deployment(error)
    }
}
impl fmt::Display for EpisodeArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "episode archive failed: {self:?}")
    }
}
impl Error for EpisodeArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Evidence(error) => Some(error),
            Self::Calibration(error) => Some(error),
            Self::Deployment(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// Publication state known when an archive filesystem operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchivePublicationState {
    /// This call has not confirmed publication of the destination.
    NotPublished,
    /// The destination exists, but its directory sync has not succeeded.
    Published,
    /// File and destination directory syncs succeeded; cleanup may be incomplete.
    Durable,
}
/// Filesystem step that rejected archive publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchivePublishStage {
    /// Path names are invalid or have different parents.
    Paths,
    /// Canonical archive encoding failed before opening staging.
    Encoding,
    /// Parent directory could not be opened.
    Directory,
    /// Staging creation, readback comparison or write failed.
    Staging,
    /// Staging content synchronization failed.
    StagingSync,
    /// Directory synchronization of the staged file failed before publication.
    StagingDirectorySync,
    /// Non-overwriting destination publication failed.
    Destination,
    /// Destination directory synchronization failed after linking.
    DestinationSync,
    /// Published staging name could not be removed.
    Cleanup,
    /// Directory synchronization after cleanup failed.
    CleanupSync,
}
/// Publication failure retaining the step and last confirmed publication state.
#[derive(Debug)]
pub struct ArchivePublishError {
    stage: ArchivePublishStage,
    state: ArchivePublicationState,
    source: EpisodeArchiveError,
}
impl ArchivePublishError {
    /// Returns the failed filesystem or encoding step.
    #[must_use]
    pub const fn stage(&self) -> ArchivePublishStage {
        self.stage
    }
    /// Returns the last publication state confirmed by this call.
    /// `NotPublished` does not assert that a previous attempt left no destination.
    #[must_use]
    pub const fn state(&self) -> ArchivePublicationState {
        self.state
    }
}
impl fmt::Display for ArchivePublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "archive publication {:?} ({:?}): {}",
            self.stage, self.state, self.source
        )
    }
}
impl Error for ArchivePublishError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}
impl From<io::Error> for EpisodeArchiveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[path = "knowledge_archive.rs"]
mod knowledge_archive;
pub use knowledge_archive::{
    KNOWLEDGE_ARCHIVE_MAGIC, KNOWLEDGE_ARCHIVE_VERSION, KnowledgeArchiveError,
    KnowledgeSourceArchive, MAX_KNOWLEDGE_ARCHIVE_BYTES,
};

pub use task_origin::{OBSERVED_GOAL_TASK_ORIGIN_VERSION, TaskGoalEvidencePolicy};
