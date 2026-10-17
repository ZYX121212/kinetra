//! Session/task-bound read facade. No files, transport, authentication or devices.
#[path = "memory_query_wire.rs"]
mod wire;
use kinetra_core::{
    MemoryConditions, MemoryContractError, MemoryQuery, MemoryRecord, MemoryRevision, MemoryScope,
    MemorySnapshot, MemorySource, TaskDeclaration, TaskIdentity, Timestamp,
};
use kinetra_runtime::{
    MemoryExclusions, MemoryIndex, MemoryIndexError, TaskMemoryReadError,
    TaskMemoryReadReservation, TaskPlanCoordinator,
};
use std::{error::Error, fmt};
pub use wire::{AgentMemoryReadAdmission, AgentMemoryWireRead};

/// Immutable bounded data supplied by trusted loading/composition, not source truth.
#[derive(Debug)]
pub struct AgentMemorySnapshot {
    index: MemoryIndex,
}
impl AgentMemorySnapshot {
    /// Copies an already validated snapshot; never implies persistence or verified sources.
    #[must_use]
    pub fn new(snapshot: &MemorySnapshot) -> Self {
        Self {
            index: MemoryIndex::from_snapshot(snapshot),
        }
    }
}
/// Trusted completion view; already recaptured bounded sources, never filesystem callbacks.
#[derive(Clone, Copy)]
pub enum AgentMemoryView<'a> {
    /// Current bounded index plus independently checked source fact projections.
    Ready {
        /// Historical snapshot from trusted loading.
        snapshot: &'a AgentMemorySnapshot,
        /// Bounded, non-IO source inspections.
        sources: &'a dyn MemorySource,
        /// Current independent body/skill applicability.
        conditions: Option<MemoryConditions>,
        /// Trusted realtime retention anchor.
        retention_now: Option<Timestamp>,
    },
    /// Loading unavailable; not an empty healthy index.
    Unavailable(AgentMemoryUnavailable),
}
/// Explicit reason provided by trusted IO/composition, not by a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMemoryUnavailable {
    /// Store could not be loaded/validated.
    Storage,
    /// Original source capture could not complete.
    Source,
    /// Bounded queue/data capacity prevented completion.
    Capacity,
}
/// Historical result health, independent of task/physical success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMemoryAvailability {
    /// Complete index/source filtering succeeded; zero keyword hits is explicit.
    Available,
    /// Source/retention uncertainty excluded some records; counters preserve why.
    Degraded,
    /// No trusted loaded data were available; never treated as healthy-empty.
    Unavailable(AgentMemoryUnavailable),
}
/// Owned at-most-eight historical facts; no observation freshness or execution permission.
#[derive(Debug)]
pub struct AgentMemoryResult {
    task: TaskIdentity,
    scope: MemoryScope,
    ordinal: u16,
    query_ordinal: u16,
    requested_at: Timestamp,
    completed_at: Timestamp,
    wall_elapsed: std::time::Duration,
    conditions: Option<MemoryConditions>,
    retention_now: Option<Timestamp>,
    generation: Option<MemoryRevision>,
    availability: AgentMemoryAvailability,
    hits: Vec<MemoryRecord>,
    omitted: usize,
    exclusions: MemoryExclusions,
}
impl AgentMemoryResult {
    /// Returns complete original task binding.
    #[must_use]
    pub const fn task(&self) -> TaskIdentity {
        self.task
    }
    /// Returns operator-bound principal/robot; never supplied by the model query.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns original memory subset ordinal, including unavailable attempts.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }
    /// Returns the charged shared original query ordinal.
    #[must_use]
    pub const fn query_ordinal(&self) -> u16 {
        self.query_ordinal
    }
    /// Returns original reservation time.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.requested_at
    }
    /// Returns trusted completion time without retimestamping any historical source.
    #[must_use]
    pub const fn completed_at(&self) -> Timestamp {
        self.completed_at
    }
    /// Returns original locally measured wall wait, not a translated historical clock.
    #[must_use]
    pub const fn wall_elapsed(&self) -> std::time::Duration {
        self.wall_elapsed
    }
    /// Returns independently bound applicability used for this query.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.conditions
    }
    /// Returns independent retention anchor used for this query, if data were loaded.
    #[must_use]
    pub const fn retention_now(&self) -> Option<Timestamp> {
        self.retention_now
    }
    /// Returns loaded generation, or none when loading was unavailable.
    #[must_use]
    pub const fn generation(&self) -> Option<MemoryRevision> {
        self.generation
    }
    /// Returns explicit health, independent of physical/task completion.
    #[must_use]
    pub const fn availability(&self) -> AgentMemoryAvailability {
        self.availability
    }
    /// Borrows at most eight original historical records, with unchanged source/time/version.
    #[must_use]
    pub fn hits(&self) -> &[MemoryRecord] {
        &self.hits
    }
    /// Returns capacity-only omission count.
    #[must_use]
    pub const fn omitted_count(&self) -> usize {
        self.omitted
    }
    /// Returns original filtering/degradation reasons.
    #[must_use]
    pub const fn exclusions(&self) -> MemoryExclusions {
        self.exclusions
    }
}
/// Owned, single-use admission. Models receive neither this nor the task coordinator.
#[derive(Debug)]
pub struct AgentMemoryRead {
    reservation: TaskMemoryReadReservation,
    query: MemoryQuery,
}
impl AgentMemoryRead {
    /// Returns unchanged original task-clock deadline for trusted IO composition.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.reservation.deadline()
    }
    /// Returns unchanged local monotonic deadline, allowing bounded IO composition.
    #[must_use]
    pub const fn wall_deadline(&self) -> std::time::Instant {
        self.reservation.wall_deadline()
    }
}
/// Immutable scope/full declaration facade; recreating it cannot reset owner counters.
#[derive(Debug)]
pub struct AgentMemoryQueries {
    scope: MemoryScope,
    original: TaskDeclaration,
}
impl AgentMemoryQueries {
    /// Binds operator scope to the full authenticated original task declaration.
    /// This validates equality/principal, not caller authentication or file paths.
    /// # Errors
    /// Rejects a different principal. Trusted entry retains the live original owner.
    pub fn new(
        scope: MemoryScope,
        original: TaskDeclaration,
    ) -> Result<Self, AgentMemoryQueryError> {
        if scope.principal() != original.identity().principal() {
            return Err(AgentMemoryQueryError::Binding);
        }
        Ok(Self { scope, original })
    }
    /// Admits bounded keywords before any IO and charges the original live owner once.
    /// Conditions are supplied by the trusted current body profile, not model text.
    /// # Errors
    /// Refuses malformed keywords, substituted declaration, closure/time and exhausted budgets.
    pub fn begin<I: Copy>(
        &self,
        owner: &mut TaskPlanCoordinator<I>,
        text: &str,
        conditions: Option<MemoryConditions>,
        at: Timestamp,
    ) -> Result<AgentMemoryRead, AgentMemoryQueryError> {
        self.begin_causal(owner, text, conditions, at, None)
    }
    fn begin_causal<I: Copy>(
        &self,
        owner: &mut TaskPlanCoordinator<I>,
        text: &str,
        conditions: Option<MemoryConditions>,
        at: Timestamp,
        query_id: Option<kinetra_core::CorrelationId>,
    ) -> Result<AgentMemoryRead, AgentMemoryQueryError> {
        if owner.declaration() != &self.original {
            return Err(AgentMemoryQueryError::Binding);
        }
        let query = MemoryQuery::new(self.scope, self.original.identity(), text, conditions, None)
            .map_err(AgentMemoryQueryError::Contract)?;
        let reservation = match query_id {
            Some(id) => owner.reserve_memory_read_causal(at, id),
            None => owner.reserve_memory_read(at),
        }
        .map_err(AgentMemoryQueryError::Task)?;
        Ok(AgentMemoryRead { reservation, query })
    }
    /// Consumes one admission after trusted IO recapture; all results remain historical.
    /// # Errors
    /// Rejects changed scope/declaration/owner/body, closed/expired tasks and late delivery.
    /// No backend or model is invoked; source implementations must be bounded non-IO views.
    pub fn finish<I: Copy>(
        &self,
        read: AgentMemoryRead,
        owner: &TaskPlanCoordinator<I>,
        view: AgentMemoryView<'_>,
        at: Timestamp,
    ) -> Result<AgentMemoryResult, AgentMemoryQueryError> {
        if owner.declaration() != &self.original
            || read.query.scope() != self.scope
            || read.query.task() != self.original.identity()
        {
            return Err(AgentMemoryQueryError::Binding);
        }
        owner
            .validate_memory_read(&read.reservation, at)
            .map_err(AgentMemoryQueryError::Task)?;
        let mut result = AgentMemoryResult {
            task: self.original.identity(),
            scope: self.scope,
            ordinal: read.reservation.ordinal(),
            query_ordinal: read.reservation.query_ordinal(),
            requested_at: read.reservation.requested_at(),
            completed_at: at,
            wall_elapsed: std::time::Duration::ZERO,
            conditions: read.query.conditions(),
            retention_now: None,
            generation: None,
            availability: AgentMemoryAvailability::Available,
            hits: Vec::new(),
            omitted: 0,
            exclusions: MemoryExclusions::default(),
        };
        match view {
            AgentMemoryView::Unavailable(reason) => {
                result.availability = AgentMemoryAvailability::Unavailable(reason);
            }
            AgentMemoryView::Ready {
                snapshot,
                sources,
                conditions,
                retention_now,
            } => {
                if conditions != read.query.conditions() {
                    return Err(AgentMemoryQueryError::ConditionsChanged);
                }
                let query = MemoryQuery::new(
                    self.scope,
                    self.original.identity(),
                    read.query.text(),
                    conditions,
                    retention_now,
                )
                .map_err(AgentMemoryQueryError::Contract)?;
                let found = snapshot
                    .index
                    .query(&query, sources)
                    .map_err(AgentMemoryQueryError::Index)?;
                result.retention_now = retention_now;
                result.generation = Some(snapshot.index.generation());
                result.hits = found
                    .hits()
                    .iter()
                    .map(|record| (*record).clone())
                    .collect();
                result.omitted = found.omitted_count();
                result.exclusions = found.exclusions();
                let excluded = result.exclusions;
                if excluded.source_missing
                    + excluded.source_corrupt
                    + excluded.source_unchecked
                    + excluded.clock_uncertain
                    > 0
                {
                    result.availability = AgentMemoryAvailability::Degraded;
                }
            }
        }
        // Source inspection is bounded but can consume time; never return an expired result.
        result.wall_elapsed = owner
            .validate_memory_read_elapsed(&read.reservation, at)
            .map_err(AgentMemoryQueryError::Task)?;
        drop(read);
        Ok(result)
    }
}
/// Read-only rejection, not a physical outcome or restored task permission.
#[derive(Debug)]
pub enum AgentMemoryQueryError {
    /// Original operator scope/full task/owner association differs.
    Binding,
    /// Independent body/skill profile changed while the query was pending.
    ConditionsChanged,
    /// Bounded original query contract rejected input.
    Contract(MemoryContractError),
    /// Original owner budgets/time/lifecycle rejected admission/completion.
    Task(TaskMemoryReadError),
    /// Supplied index rejected this scope or data operation.
    Index(MemoryIndexError),
}
impl fmt::Display for AgentMemoryQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agent memory query rejected: {self:?}")
    }
}
impl Error for AgentMemoryQueryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Task(e) => Some(e),
            Self::Index(e) => Some(e),
            _ => None,
        }
    }
}
