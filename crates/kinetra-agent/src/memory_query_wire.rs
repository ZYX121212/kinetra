//! Trusted read admission/completion adapter; no socket/file/auth/model ownership.
use super::{
    AgentMemoryAvailability, AgentMemoryQueries, AgentMemoryQueryError, AgentMemoryRead,
    AgentMemoryUnavailable, AgentMemoryView,
};
use kinetra_core::{MemoryConditions, MemorySnapshot, Timestamp};
use kinetra_protocol::{
    AgentMemoryQueryRejected, AgentMemoryQueryRequest, AgentMemoryQueryResponse,
    AgentMemoryReadCompletion, AgentMemoryReadHealth, AgentMemoryRejectionCode as Code,
    AgentMemoryWireError, MemoryQueryOutcome, encode_agent_memory_response,
};
use kinetra_runtime::{TaskBudgetError, TaskMemoryReadError, TaskPlanCoordinator, TaskPlanError};

/// Owned single-use wire admission; holds original request and original owner reservation.
#[derive(Debug)]
pub struct AgentMemoryWireRead {
    request: AgentMemoryQueryRequest,
    read: AgentMemoryRead,
}
impl AgentMemoryWireRead {
    /// Borrows the exact original cause, declaration, keywords and request time.
    #[must_use]
    pub const fn request(&self) -> &AgentMemoryQueryRequest {
        &self.request
    }
    /// Returns unchanged task-clock IO deadline, never renewed after dispatch.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.read.deadline()
    }
    /// Returns unchanged local wall deadline for trusted non-control composition.
    #[must_use]
    pub const fn wall_deadline(&self) -> std::time::Instant {
        self.read.wall_deadline()
    }
    /// Original local start, for measuring final transport refusal without renewing the read.
    #[must_use]
    pub const fn wall_started_at(&self) -> std::time::Instant {
        self.read.reservation.wall_started_at()
    }
}
/// Explicit original-owner admission result; refusal carries its original request.
#[derive(Debug)]
pub enum AgentMemoryReadAdmission {
    /// One non-clone read was charged; downstream failures never refund it.
    Admitted(Box<AgentMemoryWireRead>),
    /// Refused before delivering a read; charge may be present for a late admission.
    Rejected(Box<AgentMemoryQueryRejected>),
}
impl AgentMemoryQueries {
    /// Admits a decoded request against full original owner and independently supplied current time/profile.
    /// Principal/robot/profile come from this trusted facade, never the request keywords.
    /// # Errors
    /// Cannot manufacture a causal rejection timestamp for an incomparable/backward clock.
    /// All comparable admission refusals remain explicit, with burned charges if applicable.
    pub fn begin_request<I: Copy>(
        &self,
        owner: &mut TaskPlanCoordinator<I>,
        request: AgentMemoryQueryRequest,
        conditions: Option<MemoryConditions>,
        at: Timestamp,
    ) -> Result<AgentMemoryReadAdmission, AgentMemoryWireError> {
        if at.checked_duration_since(request.requested_at()).is_err() {
            return Err(AgentMemoryWireError::Binding);
        }
        if request.declaration() != &self.original {
            return Ok(AgentMemoryReadAdmission::Rejected(Box::new(
                AgentMemoryQueryRejected::new(request, at, Code::Binding, None)?,
            )));
        }
        let read = self.begin_causal(
            owner,
            request.terms(),
            conditions,
            request.requested_at(),
            Some(request.query_id()),
        );
        let read = match read {
            Ok(r) => r,
            Err(e) => {
                return Ok(AgentMemoryReadAdmission::Rejected(Box::new(
                    AgentMemoryQueryRejected::new(request, at, code(&e), None)?,
                )));
            }
        };
        let charge = Some((read.reservation.ordinal(), read.reservation.query_ordinal()));
        if let Err(e) = owner.validate_memory_read(&read.reservation, at) {
            return Ok(AgentMemoryReadAdmission::Rejected(Box::new(refused(
                request,
                at,
                code(&AgentMemoryQueryError::Task(e)),
                charge,
                read.reservation.wall_started_at(),
            )?)));
        }
        Ok(AgentMemoryReadAdmission::Admitted(Box::new(
            AgentMemoryWireRead { request, read },
        )))
    }
    /// Consumes original admission; returns historical response or causal refusal without refund.
    /// Performs no IO/transport/model call, and captures original wall wait at actual validation.
    /// # Errors
    /// Rejects incomparable clocks or receipt encoding/shape that cannot be represented truthfully.
    /// Encoded capacity refusal retains the already-burned original query charge.
    pub fn finish_request<I: Copy>(
        &self,
        read: AgentMemoryWireRead,
        owner: &TaskPlanCoordinator<I>,
        view: AgentMemoryView<'_>,
        at: Timestamp,
    ) -> Result<MemoryQueryOutcome, AgentMemoryWireError> {
        let AgentMemoryWireRead { request, read } = read;
        let wall_deadline = read.wall_deadline();
        let wall_started = read.reservation.wall_started_at();
        let charge = Some((read.reservation.ordinal(), read.reservation.query_ordinal()));
        let result = match self.finish(read, owner, view, at) {
            Ok(r) => r,
            Err(e) => {
                return Ok(MemoryQueryOutcome::Rejected(Box::new(refused(
                    request,
                    at,
                    code(&e),
                    charge,
                    wall_started,
                )?)));
            }
        };
        let health = match result.availability {
            AgentMemoryAvailability::Available => AgentMemoryReadHealth::Available,
            AgentMemoryAvailability::Degraded => AgentMemoryReadHealth::Degraded,
            AgentMemoryAvailability::Unavailable(AgentMemoryUnavailable::Storage) => {
                AgentMemoryReadHealth::StorageUnavailable
            }
            AgentMemoryAvailability::Unavailable(AgentMemoryUnavailable::Source) => {
                AgentMemoryReadHealth::SourceUnavailable
            }
            AgentMemoryAvailability::Unavailable(AgentMemoryUnavailable::Capacity) => {
                AgentMemoryReadHealth::CapacityUnavailable
            }
        };
        let hits = result
            .generation
            .map(|generation| MemorySnapshot::new(result.scope, generation, &result.hits, &[]))
            .transpose()?;
        let response = AgentMemoryQueryResponse::new(
            request.clone(),
            result.scope,
            AgentMemoryReadCompletion {
                ordinal: result.ordinal,
                query_ordinal: result.query_ordinal,
                completed_at: result.completed_at,
                wall_elapsed: result.wall_elapsed,
                conditions: result.conditions,
                retention_now: result.retention_now,
                health,
                hits,
                omitted: result.omitted,
                exclusions: result.exclusions,
            },
        )?;
        if let Err(e) = encode_agent_memory_response(&response) {
            return Ok(MemoryQueryOutcome::Rejected(Box::new(refused(
                request,
                at,
                if matches!(e, AgentMemoryWireError::Capacity) {
                    Code::Capacity
                } else {
                    Code::Invalid
                },
                charge,
                wall_started,
            )?)));
        }
        // Serialization is also bounded work and must not return a late successful receipt.
        if std::time::Instant::now() >= wall_deadline {
            return Ok(MemoryQueryOutcome::Rejected(Box::new(refused(
                request,
                at,
                Code::Expired,
                charge,
                wall_started,
            )?)));
        }
        Ok(MemoryQueryOutcome::Response(Box::new(response)))
    }
}
fn code(e: &AgentMemoryQueryError) -> Code {
    match e {
        AgentMemoryQueryError::Binding
        | AgentMemoryQueryError::Index(_)
        | AgentMemoryQueryError::Task(
            TaskMemoryReadError::Owner | TaskMemoryReadError::QueryIdentity,
        ) => Code::Binding,
        AgentMemoryQueryError::ConditionsChanged => Code::ConditionsChanged,
        AgentMemoryQueryError::Contract(_) => Code::Capacity,
        AgentMemoryQueryError::Task(
            TaskMemoryReadError::Expired
            | TaskMemoryReadError::Task(TaskPlanError::Time(_) | TaskPlanError::Contract(_)),
        ) => Code::Expired,
        AgentMemoryQueryError::Task(
            TaskMemoryReadError::Exhausted
            | TaskMemoryReadError::Task(TaskPlanError::Budget(TaskBudgetError::Exhausted(_))),
        ) => Code::Exhausted,
        AgentMemoryQueryError::Task(TaskMemoryReadError::Task(TaskPlanError::InvalidPhase(_))) => {
            Code::Closed
        }
        AgentMemoryQueryError::Task(_) => Code::Invalid,
    }
}

fn refused(
    request: AgentMemoryQueryRequest,
    at: Timestamp,
    code: Code,
    charge: Option<(u16, u16)>,
    started: std::time::Instant,
) -> Result<AgentMemoryQueryRejected, AgentMemoryWireError> {
    let rejection = AgentMemoryQueryRejected::new(request, at, code, charge)?;
    match std::time::Instant::now().checked_duration_since(started) {
        Some(elapsed) => rejection.with_wall_elapsed(elapsed),
        None => Ok(rejection),
    }
}
