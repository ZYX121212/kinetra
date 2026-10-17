//! Trusted original-context request adaptation; no transport/file/model/device ownership.
use super::{
    AgentContextProfile, AgentContextQueries, AgentContextQueryError, AgentContextRead,
    AgentContextViews,
};
use kinetra_core::{Timestamp, WorldMotionIntent};
use kinetra_protocol::{
    AgentContextQueryRejected, AgentContextQueryRequest, AgentContextQueryResponse,
    AgentContextRejectionCode as Code, AgentContextWireError, ContextArchive, ContextArchiveError,
    ContextQueryOutcome, encode_agent_context_response,
};
use kinetra_runtime::{
    TaskBudgetError, TaskContextAssemblyError as Assembly, TaskPlanCoordinator, TaskPlanError,
};
use std::time::Instant;
/// Non-clone admission with exact original request and original live-owner reservation.
#[derive(Debug)]
pub struct AgentContextWireRead {
    request: AgentContextQueryRequest,
    read: AgentContextRead,
}
impl AgentContextWireRead {
    /// Original request/cause/declaration/time; no model may change it after admission.
    #[must_use]
    pub const fn request(&self) -> &AgentContextQueryRequest {
        &self.request
    }
    /// Original exclusive task-clock substep deadline.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.read.deadline()
    }
    /// Original local monotonic deadline for non-control capture/IO.
    #[must_use]
    pub const fn wall_deadline(&self) -> Instant {
        self.read.wall_deadline()
    }
}
/// Explicit original-cause admission or refusal; never a physical outcome.
#[derive(Debug)]
pub enum AgentContextReadAdmission {
    /// One single-use read was charged before any capture/IO.
    Admitted(Box<AgentContextWireRead>),
    /// Read refused; retains a charge if admission succeeded before late reception validation.
    Rejected(Box<AgentContextQueryRejected>),
}
impl AgentContextQueries {
    /// Admits an original request against independent owner/profile and actual reception time.
    /// Request time sets the original deadline; transport cannot refresh it to reception time.
    /// # Errors
    /// Rejects incomparable/backward reception clocks that cannot truthfully form a refusal.
    /// Other refusals preserve cause/full original declaration and burned charges if any.
    pub fn begin_request(
        &self,
        owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
        request: AgentContextQueryRequest,
        profile: AgentContextProfile,
        at: Timestamp,
    ) -> Result<AgentContextReadAdmission, AgentContextWireError> {
        if at.checked_duration_since(request.requested_at()).is_err() {
            return Err(AgentContextWireError::Binding);
        }
        if request.declaration() != &self.original {
            return Ok(AgentContextReadAdmission::Rejected(Box::new(
                AgentContextQueryRejected::new(request, at, Code::Binding, None, None)?,
            )));
        }
        let read = match self.begin(owner, request.context_id(), profile, request.requested_at()) {
            Ok(read) => read,
            Err(error) => {
                return Ok(AgentContextReadAdmission::Rejected(Box::new(
                    AgentContextQueryRejected::new(request, at, code(&error), None, None)?,
                )));
            }
        };
        if let Err(error) = owner.validate_context_read(&read.reservation, at) {
            return Ok(AgentContextReadAdmission::Rejected(Box::new(refused(
                request,
                at,
                code(&error.into()),
                read.reservation.ordinal(),
                read.reservation.wall_started_at(),
            )?)));
        }
        Ok(AgentContextReadAdmission::Admitted(Box::new(
            AgentContextWireRead { request, read },
        )))
    }
    /// Consumes original admission, returning complete bounded response or causal refusal.
    /// Profile/source/store capture is trusted finite non-IO data; no backend is invoked here.
    /// Final whole-response encoding must fit and finish within the same original deadline.
    /// # Errors
    /// Rejects incomparable clocks or a truthful refusal that cannot be represented.
    /// Source/encoding/late failures preserve the original shared query charge.
    pub fn finish_request(
        &self,
        read: AgentContextWireRead,
        owner: &TaskPlanCoordinator<WorldMotionIntent>,
        views: AgentContextViews<'_>,
        at: Timestamp,
    ) -> Result<ContextQueryOutcome, AgentContextWireError> {
        let AgentContextWireRead { request, read } = read;
        let ordinal = read.reservation.ordinal();
        let started = read.reservation.wall_started_at();
        let until = read.wall_deadline();
        let result = match self.finish(read, owner, views, at) {
            Ok(result) => result,
            Err(error) => {
                return Ok(ContextQueryOutcome::Rejected(Box::new(refused(
                    request,
                    at,
                    code(&error),
                    ordinal,
                    started,
                )?)));
            }
        };
        let Ok(response) = AgentContextQueryResponse::new(
            request.clone(),
            result.ordinal(),
            result.wall_elapsed(),
            ContextArchive::new(result.packet().clone()),
        ) else {
            return Ok(ContextQueryOutcome::Rejected(Box::new(refused(
                request,
                at,
                Code::Invalid,
                ordinal,
                started,
            )?)));
        };
        if let Err(error) = encode_agent_context_response(&response) {
            return Ok(ContextQueryOutcome::Rejected(Box::new(refused(
                request,
                at,
                if matches!(error, AgentContextWireError::Capacity) {
                    Code::Capacity
                } else {
                    Code::Invalid
                },
                ordinal,
                started,
            )?)));
        }
        if Instant::now() >= until {
            return Ok(ContextQueryOutcome::Rejected(Box::new(refused(
                request,
                at,
                Code::Expired,
                ordinal,
                started,
            )?)));
        }
        Ok(ContextQueryOutcome::Response(Box::new(response)))
    }
}
fn refused(
    request: AgentContextQueryRequest,
    at: Timestamp,
    code: Code,
    ordinal: u16,
    started: Instant,
) -> Result<AgentContextQueryRejected, AgentContextWireError> {
    AgentContextQueryRejected::new(
        request,
        at,
        code,
        Some(ordinal),
        Instant::now().checked_duration_since(started),
    )
}
fn code(error: &AgentContextQueryError) -> Code {
    match error {
        AgentContextQueryError::ProfileChanged => Code::ProfileChanged,
        AgentContextQueryError::Assembly(
            Assembly::Binding | Assembly::Task(TaskPlanError::ReplayedIdentity),
        ) => Code::Binding,
        AgentContextQueryError::Assembly(
            Assembly::Expired | Assembly::Task(TaskPlanError::Time(_) | TaskPlanError::Contract(_)),
        ) => Code::Expired,
        AgentContextQueryError::Assembly(Assembly::Task(TaskPlanError::InvalidPhase(_))) => {
            Code::Closed
        }
        AgentContextQueryError::Assembly(Assembly::Task(TaskPlanError::Budget(
            TaskBudgetError::Exhausted(_),
        ))) => Code::Exhausted,
        AgentContextQueryError::Assembly(Assembly::Capacity)
        | AgentContextQueryError::Archive(ContextArchiveError::Capacity) => Code::Capacity,
        _ => Code::Invalid,
    }
}
