//! Finite non-control IO requests and honest deadline/publication outcomes.
use super::super::{MemoryStoreCommit, MemoryStoreError};
use kinetra_core::{
    MemoryRevision, MemoryScope, MemorySnapshot, MemorySourceReference, TaskIdentity, Timestamp,
};
use std::{
    error::Error,
    fmt,
    path::{Component, PathBuf},
    time::{Duration, Instant},
};

/// Exact preallocated input/output capacity, also the total outstanding limit.
pub const MEMORY_IO_SLOTS: usize = 8;
/// Largest distinct source catalog for 256 records with eight references each.
pub const MEMORY_IO_SOURCE_SLOTS: usize =
    kinetra_core::MAX_MEMORY_RECORDS * kinetra_core::MAX_MEMORY_SOURCES;
/// Maximum caller wait per operation, capped further by the original task deadline.
pub const MEMORY_IO_MAX_WAIT: Duration = Duration::from_millis(100);

/// Original task clock declaration plus an independent local wall-wait deadline.
/// The trusted entry supplies the actual current task time; a model cannot do so.
/// Local monotonic elapsed time never becomes an observation in a simulation clock.
#[derive(Debug, Clone, Copy)]
pub struct MemoryIoBudget {
    task: TaskIdentity,
    requested_at: Timestamp,
    started: Instant,
    expires: Instant,
}
impl MemoryIoBudget {
    /// Reserves at most 100 ms from the original remaining task time, without renewal.
    /// # Errors
    /// Rejects foreign clocks, times before declaration, expiry and overflow.
    pub fn new(task: TaskIdentity, now: Timestamp) -> Result<Self, MemoryIoError> {
        now.checked_duration_since(task.declared_at())
            .map_err(|_| MemoryIoError::Budget)?;
        let remaining = task
            .deadline()
            .checked_duration_since(now)
            .map_err(|_| MemoryIoError::Budget)?;
        if remaining.is_zero() {
            return Err(MemoryIoError::Budget);
        }
        let started = Instant::now();
        let expires = started
            .checked_add(remaining.min(MEMORY_IO_MAX_WAIT))
            .ok_or(MemoryIoError::Budget)?;
        Ok(Self {
            task,
            requested_at: now,
            started,
            expires,
        })
    }
    /// Pins one IO substep to the trusted original query's task-clock and wall deadlines.
    /// Reusing the original deadlines for later substeps cannot renew the query wait.
    /// Trusted composition passes reservation deadlines; these values do not authenticate
    /// the caller or restore a consumed reservation. Agent completion still checks the owner.
    /// # Errors
    /// Rejects foreign clocks, expired query deadlines and deadlines beyond the original task.
    pub fn within_query(
        task: TaskIdentity,
        now: Timestamp,
        query_deadline: Timestamp,
        wall_deadline: Instant,
    ) -> Result<Self, MemoryIoError> {
        let mut budget = Self::new(task, now)?;
        task.deadline()
            .checked_duration_since(query_deadline)
            .map_err(|_| MemoryIoError::Budget)?;
        let remaining = query_deadline
            .checked_duration_since(now)
            .map_err(|_| MemoryIoError::Budget)?;
        if remaining.is_zero() || wall_deadline <= budget.started {
            return Err(MemoryIoError::Budget);
        }
        let task_limit = budget
            .started
            .checked_add(remaining)
            .ok_or(MemoryIoError::Budget)?;
        budget.expires = budget.expires.min(task_limit).min(wall_deadline);
        Ok(budget)
    }
    /// Returns the unchanged original task binding.
    #[must_use]
    pub const fn task(self) -> TaskIdentity {
        self.task
    }
    /// Returns the trusted original task-clock time of this request.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns the local monotonic admission time, not a physical observation time.
    #[must_use]
    pub const fn started_at(self) -> Instant {
        self.started
    }
    /// Returns the original, non-renewable local monotonic deadline.
    #[must_use]
    pub const fn deadline(self) -> Instant {
        self.expires
    }
    /// Indicates expiry independently of file-worker progress.
    #[must_use]
    pub fn is_expired(self) -> bool {
        Instant::now() >= self.expires
    }
}

/// One causal operation identity, unique to this entropy-bound service instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryIoId {
    pub(super) generation: u128,
    pub(super) sequence: u64,
}
impl MemoryIoId {
    /// Returns the equality-only service instance identity.
    #[must_use]
    pub const fn generation(self) -> u128 {
        self.generation
    }
    /// Returns the strictly increasing operation number within that instance.
    #[must_use]
    pub const fn sequence(self) -> u64 {
        self.sequence
    }
}

/// Operator-selected opening mode; missing archives never silently become empty.
#[derive(Debug)]
pub enum MemoryIoOpen {
    /// Validate and open an existing repository.
    Existing,
    /// Explicitly create a new archive; refuses an existing one.
    Create(MemorySnapshot),
}
/// Independent original reference and operator-only source location.
/// Construction performs lexical checks only; all filesystem checks run on the worker.
#[derive(Debug)]
pub struct MemoryIoSource {
    pub(super) reference: MemorySourceReference,
    pub(super) directory: PathBuf,
    pub(super) name: PathBuf,
    pub(super) format: SourceFormat,
}
#[derive(Debug, Clone, Copy)]
pub(super) enum SourceFormat {
    Episode,
    World,
}
impl SourceFormat {
    pub(super) const fn maximum_bytes(self) -> usize {
        match self {
            Self::Episode => kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES,
            Self::World => kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES,
        }
    }
}
impl MemoryIoSource {
    /// Registers one closed original association, never a model-supplied path.
    /// # Errors
    /// Refuses non-absolute/oversized directories and traversing/oversized names.
    pub fn new(
        reference: MemorySourceReference,
        directory: PathBuf,
        name: PathBuf,
    ) -> Result<Self, MemoryIoError> {
        let mut components = name.components();
        if !directory.is_absolute()
            || directory.as_os_str().len() > 4096
            || name.as_os_str().len() > 255
            || !matches!(components.next(), Some(Component::Normal(_)))
            || components.next().is_some()
        {
            return Err(MemoryIoError::Configuration);
        }
        Ok(Self {
            reference,
            directory,
            name,
            format: SourceFormat::Episode,
        })
    }
    /// Registers complete World source+physical bytes with their own finite archive bound.
    /// The reference and format come from the trusted original recorder, never model input.
    /// This registers IO only: the Agent World reader still verifies both streams and facts.
    /// # Errors
    /// Rejects non-Episode associations, unknown World versions and unsafe lexical paths.
    pub fn world(
        reference: MemorySourceReference,
        directory: PathBuf,
        name: PathBuf,
    ) -> Result<Self, MemoryIoError> {
        if !matches!(
            reference.kind(),
            kinetra_core::MemorySourceKind::Episode { .. }
        ) || reference.version().get()
            != u64::from(kinetra_protocol::WORLD_EPISODE_ARCHIVE_VERSION)
        {
            return Err(MemoryIoError::Configuration);
        }
        let mut source = Self::new(reference, directory, name)?;
        source.format = SourceFormat::World;
        Ok(source)
    }
}
/// Explicit operator configuration for one scope and a finite original-source catalog.
/// Service creation moves this into one ordinary worker; Agent/model never owns it.
#[derive(Debug)]
pub struct MemoryIoConfig {
    pub(super) directory: PathBuf,
    pub(super) scope: MemoryScope,
    pub(super) open: MemoryIoOpen,
    pub(super) sources: Vec<MemoryIoSource>,
}
impl MemoryIoConfig {
    /// Configures no more than 2,048 original sources; never creates a default path.
    /// # Errors
    /// Rejects duplicate/foreign references, oversized paths and foreign snapshots.
    pub fn new(
        directory: PathBuf,
        scope: MemoryScope,
        open: MemoryIoOpen,
        sources: Vec<MemoryIoSource>,
    ) -> Result<Self, MemoryIoError> {
        if !directory.is_absolute()
            || directory.as_os_str().len() > 4096
            || sources.len() > MEMORY_IO_SOURCE_SLOTS
            || sources.iter().any(|s| s.reference.scope() != scope)
            || sources
                .iter()
                .enumerate()
                .any(|(i, s)| sources[..i].iter().any(|old| old.reference == s.reference))
            || matches!(&open, MemoryIoOpen::Create(snapshot) if snapshot.scope() != scope)
        {
            return Err(MemoryIoError::Configuration);
        }
        Ok(Self {
            directory,
            scope,
            open,
            sources,
        })
    }
}
/// Operator-only request; source paths and scope are fixed in the service configuration.
#[derive(Debug)]
pub enum MemoryIoOperation {
    /// Reload the exact published archive; source facts are not verified here.
    Load,
    /// Publish a trusted newer snapshot using the original expected generation.
    Publish {
        /// Original compare-and-set generation.
        expected: MemoryRevision,
        /// Complete bounded snapshot.
        snapshot: MemorySnapshot,
    },
    /// Recapture one independently registered source, with no cached availability.
    Source(MemorySourceReference),
    /// Add an independently associated source from the trusted recorder entry.
    /// Refuses duplicates/capacity; performs no fact verification or implicit lookup.
    RegisterSource(MemoryIoSource),
    /// Remove only an operator association; never deletes the original physical file.
    ForgetSource(MemorySourceReference),
}
impl MemoryIoOperation {
    pub(super) const fn is_write(&self) -> bool {
        matches!(
            self,
            Self::Publish { .. } | Self::RegisterSource(_) | Self::ForgetSource(_)
        )
    }
}
/// Complete bounded storage data; source bytes still require Agent/runtime projection.
#[derive(Debug)]
pub enum MemoryIoValue {
    /// Validated archive and its original publication digest/generation.
    Loaded {
        /// Historical snapshot, never current observations or permissions.
        snapshot: MemorySnapshot,
        /// Complete original publication.
        commit: MemoryStoreCommit,
    },
    /// Durable publication, including when it finished after the request budget.
    Committed(MemoryStoreCommit),
    /// Original operator association registered; not verified source contents.
    Registered(MemorySourceReference),
    /// Operator association removed; the source file and original facts are untouched.
    Forgotten(MemorySourceReference),
    /// Independently pinned bytes captured now; not continued source availability.
    Source {
        /// Original trusted reference, unchanged.
        reference: MemorySourceReference,
        /// Complete bytes within the independently registered Episode or World archive bound.
        bytes: Vec<u8>,
    },
}
/// One actual worker completion, with original causal/time association.
#[derive(Debug)]
pub struct MemoryIoReceipt {
    pub(super) id: MemoryIoId,
    pub(super) budget: MemoryIoBudget,
    pub(super) completed: Instant,
    pub(super) delivered: Instant,
    pub(super) result: Result<MemoryIoValue, MemoryIoError>,
}
impl MemoryIoReceipt {
    /// Returns the unchanged operation identity.
    #[must_use]
    pub const fn id(&self) -> MemoryIoId {
        self.id
    }
    /// Returns original task/time/deadline metadata without extending it.
    #[must_use]
    pub const fn budget(&self) -> MemoryIoBudget {
        self.budget
    }
    /// Returns actual local worker completion time; never a simulated observation.
    #[must_use]
    pub const fn completed_at(&self) -> Instant {
        self.completed
    }
    /// Returns actual local delivery time.
    #[must_use]
    pub const fn delivered_at(&self) -> Instant {
        self.delivered
    }
    /// Indicates that both worker completion and caller delivery fit the original budget.
    #[must_use]
    pub fn within_budget(&self) -> bool {
        self.completed < self.budget.expires && self.delivered < self.budget.expires
    }
    /// Takes the actual result. Late commits are storage facts, not task authority.
    /// # Errors
    /// Returns the original operation failure, including late-read expiry or storage uncertainty.
    pub fn into_result(self) -> Result<MemoryIoValue, MemoryIoError> {
        self.result
    }
}
/// Nonblocking poll; an expired active operation keeps its slot until actual completion.
#[derive(Debug)]
pub enum MemoryIoPoll {
    /// Worker has not completed, budget still valid.
    Pending,
    /// No read data can be delivered; outstanding IO still occupies its original slot.
    ReadExpired,
    /// Publication or trusted catalog mutation may still finish; do not retry, release credit or claim Uncommitted.
    MutationPending,
    /// Actual worker completion; late read data are suppressed, late commits are explicit.
    Complete(Box<MemoryIoReceipt>),
}
/// Typed unavailable/failure; never interpreted as an empty repository.
#[derive(Debug)]
pub enum MemoryIoError {
    /// Invalid operator configuration or source association.
    Configuration,
    /// Invalid original task clock/time/remaining budget.
    Budget,
    /// All eight original operation slots remain occupied.
    Capacity,
    /// Bound task principal or requested snapshot/source scope differs.
    Scope,
    /// Deadline expired before publication, or read data cannot be delivered in time.
    Expired,
    /// Explicit shutdown prevented publication or read delivery.
    Cancelled,
    /// Original source was not registered or is no longer present.
    SourceMissing,
    /// Source bytes differ from the independently pinned digest.
    SourceChanged,
    /// Source exceeded the closed archive byte bound.
    SourceTooLarge,
    /// Startup failed; later requests cannot silently reopen or create another writer.
    NotReady,
    /// Worker disappeared; a read is unavailable.
    Closed,
    /// Worker disappeared before confirming publication/catalog mutation; outcome must be reconciled.
    MutationUnknown,
    /// Identity cannot be obtained, thread cannot start, or worker panicked.
    Worker,
    /// Foreign/consumed operation ID, or exhausted sequence.
    Identity,
    /// Exact underlying storage failure, including durability uncertainty.
    Store(MemoryStoreError),
}
impl fmt::Display for MemoryIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory IO unavailable: {self:?}")
    }
}
impl Error for MemoryIoError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            _ => None,
        }
    }
}
