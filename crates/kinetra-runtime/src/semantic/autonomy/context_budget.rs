//! Live original owner's bounded context-query causal history.
use super::super::context::{MAX_CONTEXT_ASSEMBLY_DURATION, TaskContextAssemblyError};
use super::{TaskPlanCoordinator, TaskPlanError};
use crate::{TaskWorkKind, TaskWorkReservation};
use kinetra_core::{ContextId, MemoryScope, TaskDeclaration, Timestamp};
use std::{sync::Arc, time::Instant};
impl<I: Copy> TaskPlanCoordinator<I> {
    /// Admits an original context ID once, charging the existing shared `StateQuery` budget.
    /// No downstream failure refunds it. History belongs to this live owner, not a facade/file.
    /// # Errors
    /// Refuses reused IDs, original lifetime/phase/clock or exhausted total query budget.
    pub fn reserve_context_read(
        &mut self,
        id: ContextId,
        at: Timestamp,
    ) -> Result<TaskWorkReservation, TaskPlanError> {
        if self.context_query_ids.contains(&Some(id)) {
            return Err(TaskPlanError::ReplayedIdentity);
        }
        let reservation = self.reserve_work(TaskWorkKind::StateQuery, at)?;
        self.context_query_ids[usize::from(reservation.ordinal()) - 1] = Some(id);
        Ok(reservation)
    }
}

/// Single-use original-owner admission for bounded non-control context capture.
/// Not Clone/Copy, authority, a durable resume token or a source-freshness proof.
#[derive(Debug)]
pub struct TaskContextReadReservation {
    original: TaskDeclaration,
    scope: MemoryScope,
    id: ContextId,
    work: TaskWorkReservation,
    until: Timestamp,
    wall_until: Instant,
    wall_started: Instant,
    lineage: Arc<()>,
}
impl TaskContextReadReservation {
    /// Original causal ID, never allocated or renewed by completion.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.id
    }
    /// Commissioned operator scope; not model-supplied coordinates.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Original charged shared-query ordinal.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.work.ordinal()
    }
    /// Original request instant, distinct from assembly completion.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.work.reserved_at()
    }
    /// Exclusive original task-clock substep deadline, at most 100 ms.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.until
    }
    /// Original locally measured start, not an epoch timestamp.
    #[must_use]
    pub const fn wall_started_at(&self) -> Instant {
        self.wall_started
    }
    /// Original local monotonic deadline; paused simulation clocks cannot extend it.
    #[must_use]
    pub const fn wall_deadline(&self) -> Instant {
        self.wall_until
    }
}
impl<I: Copy> TaskPlanCoordinator<I> {
    pub(in crate::semantic::autonomy) fn begin_context_read(
        &mut self,
        id: ContextId,
        scope: MemoryScope,
        at: Timestamp,
    ) -> Result<TaskContextReadReservation, TaskContextAssemblyError> {
        if scope.principal() != self.declaration().identity().principal() {
            return Err(TaskContextAssemblyError::Binding);
        }
        let wait = self
            .declaration()
            .identity()
            .deadline()
            .checked_duration_since(at)
            .map_err(|_| TaskContextAssemblyError::Expired)?
            .min(MAX_CONTEXT_ASSEMBLY_DURATION);
        let until = at
            .checked_add(wait)
            .map_err(|_| TaskContextAssemblyError::Expired)?;
        let wall_started = Instant::now();
        let wall_until = wall_started
            .checked_add(wait)
            .ok_or(TaskContextAssemblyError::Expired)?;
        let work = self.reserve_context_read(id, at)?;
        Ok(TaskContextReadReservation {
            original: self.declaration().clone(),
            scope,
            id,
            work,
            until,
            wall_until,
            wall_started,
            lineage: Arc::clone(&self.memory_lineage),
        })
    }
    /// Rechecks the live original owner and both non-renewable completion deadlines.
    /// May be called again after encoding without charging another query.
    /// # Errors
    /// Refuses same-ID replacement owners, closure, foreign/backward time, or late results.
    pub fn validate_context_read(
        &self,
        read: &TaskContextReadReservation,
        at: Timestamp,
    ) -> Result<(), TaskContextAssemblyError> {
        if !Arc::ptr_eq(&self.memory_lineage, &read.lineage)
            || self.declaration() != &read.original
            || self.context_query_ids.get(usize::from(read.ordinal()) - 1) != Some(&Some(read.id))
        {
            return Err(TaskContextAssemblyError::Binding);
        }
        self.require_open()?;
        self.check_time(at)?;
        self.declaration()
            .identity()
            .require_live_at(at)
            .map_err(TaskPlanError::Contract)?;
        if at.checked_duration_since(read.requested_at()).is_err()
            || read.until.checked_duration_since(at).is_err()
            || at == read.until
            || Instant::now() >= read.wall_until
        {
            return Err(TaskContextAssemblyError::Expired);
        }
        Ok(())
    }
}
