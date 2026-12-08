//! Complete progress-source bytes. Structural integrity is not task or producer proof.
use crate::{
    EpisodeArchiveError, MAX_TASK_GOAL_OBSERVATION_BYTES, MAX_TASK_TRANSITION_ARCHIVE_BYTES,
    MAX_WORLD_EPISODE_ARCHIVE_BYTES, TaskGoalEvidencePolicy, TaskGoalObservationArchive,
    TaskTransitionArchive, TaskTransitionArchiveError, WorldEpisodeArchive,
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Distinguishes this offline source from a declaration-only `TaskOriginArchive`.
pub const TASK_PROGRESS_ARCHIVE_MAGIC: &[u8; 8] = b"KTPROG1\0";
/// Independent offline progress-source format, not a live Agent schema revision.
pub const TASK_PROGRESS_ARCHIVE_VERSION: u32 = 1;
/// Absolute complete-source byte ceiling, including envelope and all child bytes.
pub const MAX_TASK_PROGRESS_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
/// Original domain maximum; the original declaration may require a smaller count.
pub const MAX_TASK_PROGRESS_CHILDREN: usize = 32;
const HEADER: usize = 48;

/// Original task prefix (including its origin) and every supplied complete World child bundle.
/// Children are in strictly increasing execution-ID order; original member bytes are retained.
/// This pins all physical/source bytes in one whole-file digest, not a mutable external catalog.
/// A trusted adapter must still check original root/configuration, decode every task record,
/// replay all World/physical children, and consume each exactly once in Task replay. Counts here
/// cannot establish semantic completeness. No model, execution permission or device is stored.
#[derive(Debug)]
pub struct TaskProgressArchive<const EVENTS: usize, const SOURCES: usize, const DEPLOYMENTS: usize>
{
    task: TaskTransitionArchive,
    children: Vec<Vec<u8>>,
    observations: Vec<TaskGoalObservationArchive>,
}
impl<const E: usize, const S: usize, const D: usize> TaskProgressArchive<E, S, D> {
    /// Validates complete canonical member bytes before retaining them outside control.
    /// # Errors
    /// Rejects bounds, malformed members, foreign runtime/generation, repeated episodes or
    /// executions, and noncanonical execution order. Does not certify physical/task success.
    pub fn new(
        task: TaskTransitionArchive,
        children: Vec<Vec<u8>>,
    ) -> Result<Self, TaskProgressArchiveError> {
        let prefix = task
            .encode()
            .map_err(|e| TaskProgressArchiveError::Prefix(Box::new(e)))?;
        validate_extent(&task, prefix.len(), &children)?;
        let mut seen_episodes = Vec::with_capacity(children.len());
        let mut previous = None;
        for bytes in &children {
            let child = WorldEpisodeArchive::<E, S, D>::decode(bytes)
                .map_err(|e| TaskProgressArchiveError::Child(Box::new(e)))?;
            let execution = child.execution();
            if execution.runtime_id() != task.origin().runtime_id()
                || execution.generation() != task.origin().generation()
                || previous.is_some_and(|id| id >= execution.execution_id())
                || seen_episodes.contains(&execution.episode_id())
            {
                return Err(TaskProgressArchiveError::Identity);
            }
            previous = Some(execution.execution_id());
            seen_episodes.push(execution.episode_id());
        }
        if task.origin().goal_evidence_policy() != TaskGoalEvidencePolicy::OriginalOutcome {
            return Err(TaskProgressArchiveError::Identity);
        }
        Ok(Self {
            task,
            children,
            observations: Vec::new(),
        })
    }
    /// Retains independently captured goal measurements with an explicit v2 root.
    /// # Errors
    /// Rejects foreign roots, duplicated or unsorted child/measurement identities and bounds.
    pub fn new_with_goal_observations(
        task: TaskTransitionArchive,
        children: Vec<Vec<u8>>,
        observations: Vec<TaskGoalObservationArchive>,
    ) -> Result<Self, TaskProgressArchiveError> {
        if task.origin().goal_evidence_policy() != TaskGoalEvidencePolicy::IndependentObservation
            || observations.len() > MAX_TASK_PROGRESS_CHILDREN
            || observations.len()
                > usize::from(task.origin().declaration().limits().motion_attempts())
        {
            return Err(TaskProgressArchiveError::Identity);
        }
        let prefix = task
            .encode()
            .map_err(|e| TaskProgressArchiveError::Prefix(Box::new(e)))?;
        validate_extent(&task, prefix.len(), &children)?;
        let mut previous = None;
        let mut episodes = Vec::with_capacity(children.len());
        for bytes in &children {
            let child = WorldEpisodeArchive::<E, S, D>::decode(bytes)
                .map_err(|e| TaskProgressArchiveError::Child(Box::new(e)))?;
            let execution = child.execution();
            if execution.runtime_id() != task.origin().runtime_id()
                || execution.generation() != task.origin().generation()
                || previous.is_some_and(|id| id >= execution.execution_id())
                || episodes.contains(&execution.episode_id())
            {
                return Err(TaskProgressArchiveError::Identity);
            }
            previous = Some(execution.execution_id());
            episodes.push(execution.episode_id());
        }
        for (index, archive) in observations.iter().enumerate() {
            let observation = archive.observation();
            if archive.runtime_id() != task.origin().runtime_id()
                || archive.generation() != task.origin().generation()
                || observation.task() != task.origin().declaration().identity()
                || observations[..index].iter().any(|old| {
                    old.observation().id() == observation.id()
                        || old.observation().execution_id() >= observation.execution_id()
                })
            {
                return Err(TaskProgressArchiveError::Identity);
            }
        }
        Ok(Self {
            task,
            children,
            observations,
        })
    }
    /// Complete independently supplied owner observations, still requiring causal replay.
    #[must_use]
    pub fn goal_observations(&self) -> impl ExactSizeIterator<Item = &TaskGoalObservationArchive> {
        self.observations.iter()
    }
    /// Exact original source format; old sources retain version one.
    #[must_use]
    pub fn version(&self) -> u32 {
        match self.task.origin().goal_evidence_policy() {
            TaskGoalEvidencePolicy::OriginalOutcome => 1,
            TaskGoalEvidencePolicy::IndependentObservation => 2,
        }
    }
    /// Borrows original task/origin assertions; not a current task or resume handle.
    #[must_use]
    pub const fn task(&self) -> &TaskTransitionArchive {
        &self.task
    }
    /// Iterates exact complete canonical child bytes, still requiring causal replay.
    pub fn children(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.children.iter().map(Vec::as_slice)
    }
    /// Encodes a bounded versioned envelope covering all original component bytes.
    /// # Errors
    /// Returns original prefix encoding or complete byte-capacity failure.
    pub fn encode(&self) -> Result<Vec<u8>, TaskProgressArchiveError> {
        let prefix = self
            .task
            .encode()
            .map_err(|e| TaskProgressArchiveError::Prefix(Box::new(e)))?;
        let observation_bytes = self
            .observations
            .iter()
            .map(|o| o.encode().map_err(|_| TaskProgressArchiveError::Encoding))
            .collect::<Result<Vec<_>, _>>()?;
        let mut total = validate_extent(&self.task, prefix.len(), &self.children)?;
        if self.version() == 2 {
            total += 2 + observation_bytes.iter().map(|b| 4 + b.len()).sum::<usize>();
        }
        if total > MAX_TASK_PROGRESS_ARCHIVE_BYTES {
            return Err(TaskProgressArchiveError::Bounds);
        }
        let mut bytes = Vec::with_capacity(total);
        bytes.extend_from_slice(TASK_PROGRESS_ARCHIVE_MAGIC);
        bytes.extend_from_slice(&self.version().to_le_bytes());
        bytes.extend_from_slice(
            &u32::try_from(total - HEADER)
                .map_err(|_| TaskProgressArchiveError::Bounds)?
                .to_le_bytes(),
        );
        bytes.extend_from_slice(&[0; 32]);
        append_part(&mut bytes, &prefix)?;
        bytes.extend_from_slice(
            &u16::try_from(self.children.len())
                .map_err(|_| TaskProgressArchiveError::Bounds)?
                .to_le_bytes(),
        );
        for child in &self.children {
            append_part(&mut bytes, child)?;
        }
        if self.version() == 2 {
            bytes.extend_from_slice(
                &u16::try_from(self.observations.len())
                    .map_err(|_| TaskProgressArchiveError::Bounds)?
                    .to_le_bytes(),
            );
            for observation in &observation_bytes {
                append_part(&mut bytes, observation)?;
            }
        }
        let checksum = checksum(&bytes);
        bytes[16..HEADER].copy_from_slice(&checksum);
        Ok(bytes)
    }
    /// Strictly decodes all complete original bytes; checksum is not authentication.
    /// # Errors
    /// Rejects unsupported versions, corrupt lengths/checksums, missing/trailing bytes,
    /// malformed/cross-root members, duplicates/order, and complete/component capacity.
    pub fn decode(bytes: &[u8]) -> Result<Self, TaskProgressArchiveError> {
        if bytes.len() > MAX_TASK_PROGRESS_ARCHIVE_BYTES {
            return Err(TaskProgressArchiveError::Bounds);
        }
        if bytes.len() < HEADER || &bytes[..8] != TASK_PROGRESS_ARCHIVE_MAGIC {
            return Err(TaskProgressArchiveError::Encoding);
        }
        let mut header = Fields::new(&bytes[8..16]);
        let version = header.u32()?;
        if !matches!(version, 1 | 2) {
            return Err(TaskProgressArchiveError::Version(version));
        }
        if header.u32()? as usize != bytes.len() - HEADER {
            return Err(TaskProgressArchiveError::Encoding);
        }
        if bytes[16..HEADER] != checksum(bytes) {
            return Err(TaskProgressArchiveError::Checksum);
        }
        let mut fields = Fields::new(&bytes[HEADER..]);
        let task = TaskTransitionArchive::decode(fields.part(MAX_TASK_TRANSITION_ARCHIVE_BYTES)?)
            .map_err(|e| TaskProgressArchiveError::Prefix(Box::new(e)))?;
        let count = usize::from(u16::from_le_bytes(
            fields
                .take(2)?
                .try_into()
                .map_err(|_| TaskProgressArchiveError::Encoding)?,
        ));
        if count > MAX_TASK_PROGRESS_CHILDREN
            || count > usize::from(task.origin().declaration().limits().motion_attempts())
        {
            return Err(TaskProgressArchiveError::Bounds);
        }
        let mut children = Vec::with_capacity(count);
        for _ in 0..count {
            children.push(fields.part(MAX_WORLD_EPISODE_ARCHIVE_BYTES)?.to_vec());
        }
        let mut observations = Vec::new();
        if version == 2 {
            let count = usize::from(u16::from_le_bytes(
                fields
                    .take(2)?
                    .try_into()
                    .map_err(|_| TaskProgressArchiveError::Encoding)?,
            ));
            if count > MAX_TASK_PROGRESS_CHILDREN
                || count > usize::from(task.origin().declaration().limits().motion_attempts())
            {
                return Err(TaskProgressArchiveError::Bounds);
            }
            observations.reserve(count);
            for _ in 0..count {
                observations.push(
                    TaskGoalObservationArchive::decode(
                        fields.part(MAX_TASK_GOAL_OBSERVATION_BYTES)?,
                    )
                    .map_err(|_| TaskProgressArchiveError::Encoding)?,
                );
            }
        }
        if fields.offset != fields.bytes.len() {
            return Err(TaskProgressArchiveError::Encoding);
        }
        if version == 1 {
            Self::new(task, children)
        } else {
            Self::new_with_goal_observations(task, children, observations)
        }
    }
    /// Hashes complete current source bytes with fixed scratch storage and the source ceiling.
    /// This does not decode/authenticate bytes; only a previously validated pinned digest can
    /// reuse historical facts. Callers separately check file identity, availability and deadline.
    /// # Errors
    /// Preserves reader errors and refuses the first byte beyond the complete source ceiling.
    pub fn original_bytes_digest(
        reader: &mut impl Read,
    ) -> Result<[u8; 32], TaskProgressArchiveError> {
        let mut hash = Sha256::new();
        let mut scratch = [0; 8192];
        let mut total = 0;
        loop {
            let available = (MAX_TASK_PROGRESS_ARCHIVE_BYTES + 1 - total).min(scratch.len());
            let read = reader
                .read(&mut scratch[..available])
                .map_err(TaskProgressArchiveError::Io)?;
            if read == 0 {
                return Ok(hash.finalize().into());
            }
            total += read;
            if total > MAX_TASK_PROGRESS_ARCHIVE_BYTES {
                return Err(TaskProgressArchiveError::Bounds);
            }
            hash.update(&scratch[..read]);
        }
    }
    /// Returns an independently comparable SHA-256 of the entire original envelope.
    /// # Errors
    /// Returns the original strict member/envelope rejection without a digest.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), TaskProgressArchiveError> {
        Ok((Self::decode(bytes)?, Sha256::digest(bytes).into()))
    }
    /// Reads only the absolute ceiling plus one sentinel byte on an ordinary IO thread.
    /// Caller owns deadlines, private-file checks and original producer/root authentication.
    /// # Errors
    /// Preserves IO failures, capacity and complete canonical decode rejection.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, TaskProgressArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_TASK_PROGRESS_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(TaskProgressArchiveError::Io)?;
        Self::decode(&bytes)
    }
    /// Writes and flushes complete encoded bytes outside control; does not claim durability.
    /// Caller must create exclusively, synchronize file/directory and verify cold bytes.
    /// # Errors
    /// Preserves bounded encoding, partial write or flush failure.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), TaskProgressArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(TaskProgressArchiveError::Io)?;
        writer.flush().map_err(TaskProgressArchiveError::Io)
    }
}
fn validate_extent(
    task: &TaskTransitionArchive,
    prefix: usize,
    children: &[Vec<u8>],
) -> Result<usize, TaskProgressArchiveError> {
    if children.len() > MAX_TASK_PROGRESS_CHILDREN
        || children.len() > usize::from(task.origin().declaration().limits().motion_attempts())
    {
        return Err(TaskProgressArchiveError::Bounds);
    }
    let mut total = HEADER + 4 + prefix + 2;
    for bytes in children {
        if bytes.is_empty() || bytes.len() > MAX_WORLD_EPISODE_ARCHIVE_BYTES {
            return Err(TaskProgressArchiveError::Bounds);
        }
        total = total
            .checked_add(4)
            .and_then(|n| n.checked_add(bytes.len()))
            .ok_or(TaskProgressArchiveError::Bounds)?;
        if total > MAX_TASK_PROGRESS_ARCHIVE_BYTES {
            return Err(TaskProgressArchiveError::Bounds);
        }
    }
    Ok(total)
}
fn checksum(bytes: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(&bytes[..16]);
    hash.update(&bytes[HEADER..]);
    hash.finalize().into()
}
fn append_part(bytes: &mut Vec<u8>, part: &[u8]) -> Result<(), TaskProgressArchiveError> {
    bytes.extend_from_slice(
        &u32::try_from(part.len())
            .map_err(|_| TaskProgressArchiveError::Bounds)?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(part);
    Ok(())
}
struct Fields<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Fields<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    fn take(&mut self, len: usize) -> Result<&'a [u8], TaskProgressArchiveError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(TaskProgressArchiveError::Bounds)?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or(TaskProgressArchiveError::Encoding)?;
        self.offset = end;
        Ok(bytes)
    }
    fn u32(&mut self) -> Result<u32, TaskProgressArchiveError> {
        Ok(u32::from_le_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| TaskProgressArchiveError::Encoding)?,
        ))
    }
    fn part(&mut self, max: usize) -> Result<&'a [u8], TaskProgressArchiveError> {
        let len = self.u32()? as usize;
        if len == 0 || len > max {
            return Err(TaskProgressArchiveError::Bounds);
        }
        self.take(len)
    }
}
/// Complete progress-source structural rejection; never an execution/task result.
#[derive(Debug)]
pub enum TaskProgressArchiveError {
    /// Absolute, component or original declared count ceiling exceeded.
    Bounds,
    /// Magic, fixed extent or complete part framing differs.
    Encoding,
    /// Outer checksum differs; original bytes remain untrusted.
    Checksum,
    /// Unsupported independent source format version.
    Version(u32),
    /// Runtime/generation, execution order or physical episode identity differs.
    Identity,
    /// Original canonical task/origin envelope failed.
    Prefix(Box<TaskTransitionArchiveError>),
    /// Original canonical World/physical bundle failed.
    Child(Box<EpisodeArchiveError>),
    /// Reader/writer/flush failed; does not imply durable delivery.
    Io(io::Error),
}
impl fmt::Display for TaskProgressArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Task progress archive rejected: {self:?}")
    }
}
impl Error for TaskProgressArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Prefix(e) => Some(e.as_ref()),
            Self::Child(e) => Some(e.as_ref()),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
