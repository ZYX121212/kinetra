//! Bounded historical task origin. Integrity is not authentication or completion.
use crate::{
    AgentTaskError, EvidenceError, decode_agent_task_declaration, encode_agent_task_declaration,
    episode_wire as dto,
    evidence::{decode_observation, decode_timestamp, id, parse_id, required, timestamp},
    wire,
};
use kinetra_core::{
    MotionObservation, RuntimeGenerationId, RuntimeId, StateFreshnessError, StateSnapshot,
    StateSnapshotError, StateSourceId, StateVersion, TaskDeclaration,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Exact offline task origin version, independent of task/live protocol versions.
pub const TASK_ORIGIN_ARCHIVE_VERSION: u32 = 1;
/// Explicit original policy requiring independently recorded owner goal measurements.
pub const OBSERVED_GOAL_TASK_ORIGIN_VERSION: u32 = 2;
/// Immutable originally declared goal-evidence policy; no execution authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskGoalEvidencePolicy {
    /// Original sealed physical feedback must still be fresh at goal evaluation.
    OriginalOutcome,
    /// A new independent owner measurement verifies a settled successful child.
    IndependentObservation,
}
/// Maximum complete envelope, bounded before Protobuf decoding or file reading.
pub const MAX_TASK_ORIGIN_ARCHIVE_BYTES: usize = 4096;

/// Original task contract joined to its measured starting snapshot and generation.
///
/// This archive detects malformed/corrupt bytes and inconsistent original metadata.
/// It cannot authenticate the producer, prove physical success or issue permission.
/// A trusted replay caller must independently bind the runtime/generation/source,
/// original declaration and verification configuration before using the anchor.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskOriginArchive {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    declaration: TaskDeclaration,
    home: StateSnapshot<MotionObservation>,
    goal_evidence: TaskGoalEvidencePolicy,
}
impl TaskOriginArchive {
    /// Decodes the entire canonical original envelope and fingerprints those exact bytes.
    /// The digest is integrity metadata, not producer authentication or permission.
    /// # Errors
    /// Returns the original bounded canonical archive rejection without a digest.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), TaskOriginError> {
        let archive = Self::decode(bytes)?;
        Ok((archive, Sha256::digest(bytes).into()))
    }
    /// Freezes complete original task identity and measurement without refreshing it.
    ///
    /// # Errors
    /// Rejects absent/zero source, inconsistent clock/time/frame or snapshot that
    /// was not fresh at original declaration. No current-time freshness is inferred.
    pub fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        declaration: TaskDeclaration,
        home: StateSnapshot<MotionObservation>,
    ) -> Result<Self, TaskOriginError> {
        let observation = home.state();
        if home.version().get() == 0
            || home.source().as_u128() == 0
            || observation.device_id().as_u128() == 0
            || observation.pose().frame().as_u128() == 0
            || observation.velocity().frame().as_u128() == 0
            || home.observed_at() != observation.observed_at()
        {
            return Err(TaskOriginError::Identity);
        }
        home.require_fresh_at(declaration.identity().declared_at())
            .map_err(TaskOriginError::Freshness)?;
        Ok(Self {
            runtime,
            generation,
            declaration,
            home,
            goal_evidence: TaskGoalEvidencePolicy::OriginalOutcome,
        })
    }
    /// Declares the v2 policy before a new task runs; it never changes old bytes.
    /// # Errors
    /// Rejects the same original identity, anchor, clock and validity violations as `new`.
    pub fn new_with_goal_observations(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        declaration: TaskDeclaration,
        home: StateSnapshot<MotionObservation>,
    ) -> Result<Self, TaskOriginError> {
        let mut original = Self::new(runtime, generation, declaration, home)?;
        original.goal_evidence = TaskGoalEvidencePolicy::IndependentObservation;
        Ok(original)
    }
    /// Exact original archive version, including its immutable goal-evidence policy.
    #[must_use]
    pub const fn version(&self) -> u32 {
        match self.goal_evidence {
            TaskGoalEvidencePolicy::OriginalOutcome => TASK_ORIGIN_ARCHIVE_VERSION,
            TaskGoalEvidencePolicy::IndependentObservation => OBSERVED_GOAL_TASK_ORIGIN_VERSION,
        }
    }
    /// Returns the immutable originally declared goal evidence policy.
    #[must_use]
    pub const fn goal_evidence_policy(&self) -> TaskGoalEvidencePolicy {
        self.goal_evidence
    }
    /// Returns the original runtime reference, not authenticated provenance.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime
    }
    /// Returns the original generation reference without renewing it.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Returns the immutable full declared task and all cumulative ceilings.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        &self.declaration
    }
    /// Returns the unchanged historical measured home; not decision-ready feedback.
    #[must_use]
    pub const fn home(&self) -> &StateSnapshot<MotionObservation> {
        &self.home
    }
    /// Encodes a bounded canonical checksum envelope outside control.
    /// # Errors
    /// Rejects bytes beyond the fixed capacity; never truncates original fields.
    pub fn encode(&self) -> Result<Vec<u8>, TaskOriginError> {
        let body = dto::TaskOriginArchive {
            version: match self.goal_evidence {
                TaskGoalEvidencePolicy::OriginalOutcome => TASK_ORIGIN_ARCHIVE_VERSION,
                TaskGoalEvidencePolicy::IndependentObservation => OBSERVED_GOAL_TASK_ORIGIN_VERSION,
            },
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            task_declaration: encode_agent_task_declaration(&self.declaration),
            home: Some(encode_home(*self.home.state())),
            state_version: self.home.version().get(),
            state_source_id: id(self.home.source().as_u128()),
            observed_at: Some(timestamp(self.home.observed_at())),
            valid_until: Some(timestamp(self.home.valid_until())),
        }
        .encode_to_vec();
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_TASK_ORIGIN_ARCHIVE_BYTES {
            return Err(TaskOriginError::Bounds);
        }
        Ok(bytes)
    }
    /// Reopens exact historical values with canonical and checksum validation.
    /// # Errors
    /// Rejects corruption, unsupported version, unknown/duplicate fields, invalid
    /// original contracts or anchor metadata. Does not revive expired permissions.
    pub fn decode(bytes: &[u8]) -> Result<Self, TaskOriginError> {
        if bytes.len() > MAX_TASK_ORIGIN_ARCHIVE_BYTES {
            return Err(TaskOriginError::Bounds);
        }
        let outer = dto::SealedArchive::decode(bytes).map_err(TaskOriginError::Decode)?;
        if outer.encode_to_vec() != bytes {
            return Err(TaskOriginError::Noncanonical);
        }
        if outer.sha256 != Sha256::digest(&outer.body).as_slice() {
            return Err(TaskOriginError::Checksum);
        }
        let body = dto::TaskOriginArchive::decode(outer.body.as_slice())
            .map_err(TaskOriginError::Decode)?;
        if body.encode_to_vec() != outer.body {
            return Err(TaskOriginError::Noncanonical);
        }
        if !matches!(
            body.version,
            TASK_ORIGIN_ARCHIVE_VERSION | OBSERVED_GOAL_TASK_ORIGIN_VERSION
        ) {
            return Err(TaskOriginError::Version(body.version));
        }
        let runtime =
            RuntimeId::new(parse_id(&body.runtime_id).map_err(TaskOriginError::Evidence)?)
                .ok_or(TaskOriginError::Identity)?;
        let generation = RuntimeGenerationId::new(
            parse_id(&body.runtime_generation).map_err(TaskOriginError::Evidence)?,
        )
        .ok_or(TaskOriginError::Identity)?;
        let observation =
            decode_home(required(body.home, "task home").map_err(TaskOriginError::Evidence)?)
                .map_err(TaskOriginError::Evidence)?;
        let observed_at = decode_timestamp(
            required(body.observed_at, "task home observed_at")
                .map_err(TaskOriginError::Evidence)?,
        )
        .map_err(TaskOriginError::Evidence)?;
        let valid_until = decode_timestamp(
            required(body.valid_until, "task home valid_until")
                .map_err(TaskOriginError::Evidence)?,
        )
        .map_err(TaskOriginError::Evidence)?;
        let home = StateSnapshot::new(
            observation,
            StateVersion::new(body.state_version),
            StateSourceId::from_u128(
                parse_id(&body.state_source_id).map_err(TaskOriginError::Evidence)?,
            ),
            observed_at,
            valid_until,
        )
        .map_err(TaskOriginError::Snapshot)?;
        (if body.version == OBSERVED_GOAL_TASK_ORIGIN_VERSION {
            Self::new_with_goal_observations
        } else {
            Self::new
        })(
            runtime,
            generation,
            decode_agent_task_declaration(&body.task_declaration).map_err(TaskOriginError::Task)?,
            home,
        )
    }
    /// Reads at most the compiled bound plus one sentinel byte outside control.
    /// # Errors
    /// Returns original IO or archive rejection; trailing bytes are not ignored.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, TaskOriginError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_TASK_ORIGIN_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|source| TaskOriginError::Io {
                stage: "read",
                source,
            })?;
        Self::decode(&bytes)
    }
    /// Writes and flushes ordinary IO. The file owner must separately synchronize.
    /// # Errors
    /// Returns original encoding or IO failure; partial output is not a valid origin.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), TaskOriginError> {
        writer
            .write_all(&self.encode()?)
            .map_err(|source| TaskOriginError::Io {
                stage: "write",
                source,
            })?;
        writer.flush().map_err(|source| TaskOriginError::Io {
            stage: "flush",
            source,
        })
    }
    /// Creates a new private file, syncs file/directory, closes, reopens and compares.
    ///
    /// Caller exclusively owns a trusted directory. Call before actuator work,
    /// outside control. Success confirms these filesystem operations, not universal
    /// power-loss durability. Failure retains any created file, never overwrites
    /// existing data and grants no replay or resume permission.
    /// # Errors
    /// Original IO stage or archive mismatch is preserved; any failure must close
    /// admission until the trusted owner resolves the incomplete record.
    #[cfg(unix)]
    pub fn publish_new(&self, path: &std::path::Path) -> Result<(), TaskOriginError> {
        use std::{
            fs::{File, OpenOptions},
            os::unix::fs::OpenOptionsExt,
        };
        let fail = |stage, source| TaskOriginError::Io { stage, source };
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        let directory = File::open(parent).map_err(|e| fail("directory open", e))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| fail("create new", e))?;
        self.write_to(&mut file)?;
        file.sync_all().map_err(|e| fail("file sync", e))?;
        directory
            .sync_all()
            .map_err(|e| fail("directory sync", e))?;
        drop(file);
        let reopened = Self::read_from(&mut File::open(path).map_err(|e| fail("reopen", e))?)?;
        if reopened.encode()? != self.encode()? {
            return Err(TaskOriginError::Identity);
        }
        Ok(())
    }
}
pub(crate) fn encode_home(value: MotionObservation) -> dto::TaskHomeObservation {
    let pose = value.pose();
    let velocity = value.velocity();
    dto::TaskHomeObservation {
        device_id: id(value.device_id().as_u128()),
        observed_at: Some(timestamp(value.observed_at())),
        pose_frame_id: id(pose.frame().as_u128()),
        velocity_frame_id: id(velocity.frame().as_u128()),
        x_meters: Some(pose.x_meters()),
        y_meters: Some(pose.y_meters()),
        heading_radians: Some(pose.heading_radians()),
        x_meters_per_second: Some(velocity.x_meters_per_second()),
        y_meters_per_second: Some(velocity.y_meters_per_second()),
        yaw_radians_per_second: Some(velocity.yaw_radians_per_second()),
    }
}
pub(crate) fn decode_home(
    value: dto::TaskHomeObservation,
) -> Result<MotionObservation, EvidenceError> {
    decode_observation(wire::MotionObservation {
        device_id: value.device_id,
        observed_at: value.observed_at,
        pose: Some(wire::PlanarPose {
            frame_id: value.pose_frame_id,
            x_meters: required(value.x_meters, "home x")?,
            y_meters: required(value.y_meters, "home y")?,
            heading_radians: required(value.heading_radians, "home heading")?,
        }),
        velocity: Some(wire::PlanarVelocity {
            frame_id: value.velocity_frame_id,
            x_meters_per_second: required(value.x_meters_per_second, "home velocity x")?,
            y_meters_per_second: required(value.y_meters_per_second, "home velocity y")?,
            yaw_radians_per_second: required(value.yaw_radians_per_second, "home yaw speed")?,
        }),
    })
}
/// Named rejection preserving original decoding/domain/filesystem causes.
#[derive(Debug)]
pub enum TaskOriginError {
    /// Whole envelope exceeds the byte ceiling.
    Bounds,
    /// Original Protobuf decode failure.
    Decode(prost::DecodeError),
    /// Unknown/duplicate/noncanonical bytes cannot become silent state changes.
    Noncanonical,
    /// Body does not match its exact integrity digest.
    Checksum,
    /// Independent archive version is unsupported.
    Version(u32),
    /// Required original source/frame/observation identity was inconsistent.
    Identity,
    /// Original task body rejection.
    Task(AgentTaskError),
    /// Original observation metadata rejection.
    Evidence(EvidenceError),
    /// Original snapshot construction rejection.
    Snapshot(StateSnapshotError),
    /// Snapshot was not fresh at original declaration.
    Freshness(StateFreshnessError),
    /// Filesystem/stream operation failed without implicit rollback or overwrite.
    Io {
        /// Failed operation.
        stage: &'static str,
        /// Original IO cause.
        source: io::Error,
    },
}
impl fmt::Display for TaskOriginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task origin rejected: {self:?}")
    }
}
impl Error for TaskOriginError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Decode(e) => Some(e),
            Self::Task(e) => Some(e),
            Self::Evidence(e) => Some(e),
            Self::Snapshot(e) => Some(e),
            Self::Freshness(e) => Some(e),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
