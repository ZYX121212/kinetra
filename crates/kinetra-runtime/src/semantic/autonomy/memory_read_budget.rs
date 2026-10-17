//! Live-owner memory sub-ceiling shares the original task query budget/journal.
use super::{TaskPlanCoordinator, TaskPlanError};
use crate::{TaskWorkKind, TaskWorkReservation};
use kinetra_core::{TaskIdentity, Timestamp};
use std::{
    error::Error,
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

/// Memory reads may not exceed this subset of the original total query ceiling.
pub const MAX_TASK_MEMORY_QUERIES: u16 = kinetra_core::MAX_MEMORY_QUERIES_PER_TASK;
/// One owned query admission. Not Clone/Copy, authority, current state or durability.
/// Owner lineage prevents a same-ID replacement coordinator from consuming it.
#[derive(Debug)]
pub struct TaskMemoryReadReservation {
    identity: TaskIdentity,
    query_id: Option<kinetra_core::CorrelationId>,
    work: TaskWorkReservation,
    ordinal: u16,
    until: Timestamp,
    wall_until: Instant,
    wall_started: Instant,
    lineage: Arc<()>,
}
impl TaskMemoryReadReservation {
    /// Returns complete original task/session/principal/window.
    #[must_use]
    pub const fn identity(&self) -> TaskIdentity {
        self.identity
    }
    /// Original causal ID if this was a public wire query; never allocated or renewed here.
    #[must_use]
    pub const fn query_id(&self) -> Option<kinetra_core::CorrelationId> {
        self.query_id
    }
    /// Returns one-based original memory subset usage, without refund/reset.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }
    /// Returns the charged original total query ordinal.
    #[must_use]
    pub const fn query_ordinal(&self) -> u16 {
        self.work.ordinal()
    }
    /// Returns original request time.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.work.reserved_at()
    }
    /// Returns exclusive task-clock substep deadline, at most 100 ms.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.until
    }
    /// Returns original local start for recording measured refusals, never an epoch timestamp.
    #[must_use]
    pub const fn wall_started_at(&self) -> Instant {
        self.wall_started
    }
    /// Returns independent original wall-wait deadline, never renewed by IO.
    #[must_use]
    pub const fn wall_deadline(&self) -> Instant {
        self.wall_until
    }
}
impl<I: Copy> TaskPlanCoordinator<I> {
    /// Returns usage retained by the live original owner across facade/snapshot changes.
    #[must_use]
    pub const fn memory_queries_used(&self) -> u16 {
        self.memory_reads
    }
    /// Burns one original total query plus one of at most 48 memory reads.
    /// Successful reservation remains charged when downstream IO/source checks fail.
    /// # Errors
    /// Refuses subset/general exhaustion, closed task, clocks and original expiry.
    /// The existing journal records the total `StateQuery` charge; this live subset
    /// is not a durable Memory query history or a cold-resumption API.
    pub fn reserve_memory_read(
        &mut self,
        at: Timestamp,
    ) -> Result<TaskMemoryReadReservation, TaskMemoryReadError> {
        self.reserve_memory_read_inner(at, None)
    }
    /// Charges a public causal query only once on the live original owner.
    /// Recreating a facade/snapshot cannot reset the bounded causal-ID history.
    /// # Errors
    /// Rejects reused IDs and every original query/lifetime admission failure.
    pub fn reserve_memory_read_causal(
        &mut self,
        at: Timestamp,
        query_id: kinetra_core::CorrelationId,
    ) -> Result<TaskMemoryReadReservation, TaskMemoryReadError> {
        self.reserve_memory_read_inner(at, Some(query_id))
    }
    fn reserve_memory_read_inner(
        &mut self,
        at: Timestamp,
        query_id: Option<kinetra_core::CorrelationId>,
    ) -> Result<TaskMemoryReadReservation, TaskMemoryReadError> {
        if query_id.is_some()
            && self.memory_query_ids[..usize::from(self.memory_reads)].contains(&query_id)
        {
            return Err(TaskMemoryReadError::QueryIdentity);
        }
        if self.memory_reads == MAX_TASK_MEMORY_QUERIES {
            return Err(TaskMemoryReadError::Exhausted);
        }
        self.require_open().map_err(TaskMemoryReadError::Task)?;
        self.check_time(at).map_err(TaskMemoryReadError::Task)?;
        let identity = self.declaration().identity();
        identity
            .require_live_at(at)
            .map_err(|e| TaskMemoryReadError::Task(TaskPlanError::Contract(e)))?;
        let wait = identity
            .deadline()
            .checked_duration_since(at)
            .map_err(|_| TaskMemoryReadError::Expired)?
            .min(Duration::from_millis(100));
        let until = at
            .checked_add(wait)
            .map_err(|_| TaskMemoryReadError::Expired)?;
        let wall_started = Instant::now();
        let wall_until = wall_started
            .checked_add(wait)
            .ok_or(TaskMemoryReadError::Expired)?;
        let work = self
            .reserve_work(TaskWorkKind::StateQuery, at)
            .map_err(TaskMemoryReadError::Task)?;
        self.memory_query_ids[usize::from(self.memory_reads)] = query_id;
        self.memory_reads += 1;
        Ok(TaskMemoryReadReservation {
            identity,
            query_id,
            work,
            ordinal: self.memory_reads,
            until,
            wall_until,
            wall_started,
            lineage: Arc::clone(&self.memory_lineage),
        })
    }
    /// Validates original live owner and both non-renewable completion deadlines.
    /// # Errors
    /// Rejects replaced coordinators, closure, backward/foreign time and late completion.
    /// Does not consume budget again, make a physical success claim or refund reads.
    pub fn validate_memory_read(
        &self,
        read: &TaskMemoryReadReservation,
        at: Timestamp,
    ) -> Result<(), TaskMemoryReadError> {
        self.validate_memory_read_elapsed(read, at).map(|_| ())
    }
    /// Checks the same completion guards and captures original local wall wait once.
    /// This duration is not a timestamp or clock-domain translation.
    /// # Errors
    /// Refuses wrong owner, closed task, foreign/backward time or either expired deadline.
    pub fn validate_memory_read_elapsed(
        &self,
        read: &TaskMemoryReadReservation,
        at: Timestamp,
    ) -> Result<Duration, TaskMemoryReadError> {
        let wall_now = Instant::now();
        if !Arc::ptr_eq(&self.memory_lineage, &read.lineage)
            || self.declaration().identity() != read.identity
        {
            return Err(TaskMemoryReadError::Owner);
        }
        self.require_open().map_err(TaskMemoryReadError::Task)?;
        self.check_time(at).map_err(TaskMemoryReadError::Task)?;
        if at.checked_duration_since(read.requested_at()).is_err()
            || read.until.checked_duration_since(at).is_err()
            || at == read.until
            || wall_now >= read.wall_until
        {
            return Err(TaskMemoryReadError::Expired);
        }
        self.declaration()
            .identity()
            .require_live_at(at)
            .map_err(|e| TaskMemoryReadError::Task(TaskPlanError::Contract(e)))?;
        wall_now
            .checked_duration_since(read.wall_started)
            .ok_or(TaskMemoryReadError::Expired)
    }
}
/// Query admission/completion rejection, never a physical result.
#[derive(Debug)]
pub enum TaskMemoryReadError {
    /// Causal public query ID was already admitted by this original owner.
    QueryIdentity,
    /// Original owner's 48-read memory subset is exhausted.
    Exhausted,
    /// Substep deadline/clock invalid or expired, even with a paused simulation clock.
    Expired,
    /// Reservation belongs to a different live owner, including equal task IDs.
    Owner,
    /// Original task lifetime/phase/journal/general budget rejected work.
    Task(TaskPlanError),
}
impl fmt::Display for TaskMemoryReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory task read rejected: {self:?}")
    }
}
impl Error for TaskMemoryReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(e) => Some(e),
            _ => None,
        }
    }
}
