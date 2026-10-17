//! Canonical, bounded task declarations. These values convey no authority.
use super::{AgentProtocolError, decode_timestamp, encode_timestamp, id, parse_id, required};
use crate::agent_wire as dto;
use kinetra_core::{
    MAX_TASK_VISIT_TARGETS, PrincipalId, SessionId, TaskContractError, TaskDeclaration, TaskId,
    TaskIdentity, TaskLimits, VisitAndReturnGoal, WorldEntityId,
};
use prost::Message;
use std::{error::Error, fmt};

/// Exact independent version of the task declaration body.
pub const AGENT_TASK_DECLARATION_VERSION: u32 = 1;
/// Maximum task declaration bytes before any Protobuf allocation or conversion.
pub const MAX_AGENT_TASK_DECLARATION_BYTES: usize = 1024;

/// Encodes the whole original task contract, without executing or authenticating it.
///
/// Target order is preserved as declared; it does not prescribe execution order.
/// No credentials, actuator handles or completion assertions are included.
#[must_use]
pub fn encode_agent_task_declaration(value: &TaskDeclaration) -> Vec<u8> {
    let identity = value.identity();
    let limits = value.limits();
    dto::TaskDeclaration {
        version: AGENT_TASK_DECLARATION_VERSION,
        task_id: id(identity.id().as_u128()),
        session_id: id(identity.session().as_u128()),
        principal_id: id(identity.principal().as_u128()),
        declared_at: Some(encode_timestamp(identity.declared_at())),
        deadline: Some(encode_timestamp(identity.deadline())),
        visit_entity_ids: value
            .goal()
            .targets()
            .iter()
            .map(|v| id(v.as_u128()))
            .collect(),
        home_entity_id: id(value.goal().home().as_u128()),
        limits: Some(dto::TaskLimits {
            motion_attempts: u32::from(limits.motion_attempts()),
            recoveries: u32::from(limits.recoveries()),
            model_calls: u32::from(limits.model_calls()),
            queries: u32::from(limits.queries()),
            searches: u32::from(limits.searches()),
            candidates: u32::from(limits.candidates()),
            trials: u32::from(limits.trials()),
        }),
    }
    .encode_to_vec()
}

/// Decodes a canonical task body with exact version and complete domain checks.
///
/// Use outside control. Historical decoding does not refresh the original clock
/// or deadline. Callers must authenticate the session and recheck lifetime at
/// admission; a decoded declaration is not trusted completion evidence.
///
/// # Errors
/// Rejects oversized, malformed, noncanonical (including unknown/duplicate
/// fields), unsupported-version or invalid domain values. Never truncates goals
/// or budgets to make an invalid task fit.
pub fn decode_agent_task_declaration(bytes: &[u8]) -> Result<TaskDeclaration, AgentTaskError> {
    if bytes.len() > MAX_AGENT_TASK_DECLARATION_BYTES {
        return Err(AgentTaskError::TooLarge(bytes.len()));
    }
    let value = dto::TaskDeclaration::decode(bytes).map_err(AgentTaskError::Decode)?;
    if value.encode_to_vec() != bytes {
        return Err(AgentTaskError::Noncanonical);
    }
    if value.version != AGENT_TASK_DECLARATION_VERSION {
        return Err(AgentTaskError::Version(value.version));
    }
    if value.visit_entity_ids.len() > MAX_TASK_VISIT_TARGETS {
        return Err(AgentTaskError::Contract(TaskContractError::InvalidGoal));
    }
    let identity = TaskIdentity::new(
        TaskId::from_u128(parse_id(&value.task_id, "task_id").map_err(AgentTaskError::Metadata)?),
        SessionId::from_u128(
            parse_id(&value.session_id, "session_id").map_err(AgentTaskError::Metadata)?,
        ),
        PrincipalId::from_u128(
            parse_id(&value.principal_id, "principal_id").map_err(AgentTaskError::Metadata)?,
        ),
        timestamp(value.declared_at, "declared_at")?,
        timestamp(value.deadline, "deadline")?,
    )
    .map_err(AgentTaskError::Contract)?;
    let mut targets = [WorldEntityId::from_u128(0); MAX_TASK_VISIT_TARGETS];
    for (slot, bytes) in targets.iter_mut().zip(&value.visit_entity_ids) {
        *slot = WorldEntityId::from_u128(
            parse_id(bytes, "visit_entity_id").map_err(AgentTaskError::Metadata)?,
        );
    }
    let home = WorldEntityId::from_u128(
        parse_id(&value.home_entity_id, "home_entity_id").map_err(AgentTaskError::Metadata)?,
    );
    let goal = VisitAndReturnGoal::new(&targets[..value.visit_entity_ids.len()], home)
        .map_err(AgentTaskError::Contract)?;
    let limits = required(value.limits, "limits").map_err(AgentTaskError::Metadata)?;
    let narrow = |v| {
        u16::try_from(v).map_err(|_| AgentTaskError::Contract(TaskContractError::InvalidLimits))
    };
    let limits = TaskLimits::new(
        narrow(limits.motion_attempts)?,
        narrow(limits.recoveries)?,
        narrow(limits.model_calls)?,
        narrow(limits.queries)?,
    )
    .and_then(|v| {
        v.with_learning(
            u16::try_from(limits.searches).map_err(|_| TaskContractError::InvalidLimits)?,
            u16::try_from(limits.candidates).map_err(|_| TaskContractError::InvalidLimits)?,
            u16::try_from(limits.trials).map_err(|_| TaskContractError::InvalidLimits)?,
        )
    })
    .map_err(AgentTaskError::Contract)?;
    TaskDeclaration::new(identity, goal, limits).map_err(AgentTaskError::Contract)
}

fn timestamp(
    value: Option<dto::Timestamp>,
    field: &'static str,
) -> Result<kinetra_core::Timestamp, AgentTaskError> {
    decode_timestamp(&required(value, field).map_err(AgentTaskError::Metadata)?)
        .map_err(AgentTaskError::Metadata)
}

/// Invalid task declaration body; original protocol/domain causes are preserved.
#[derive(Debug)]
pub enum AgentTaskError {
    /// Input exceeded the compiled byte ceiling.
    TooLarge(usize),
    /// Original Protobuf decoding failure.
    Decode(prost::DecodeError),
    /// Body did not exactly match canonical Protobuf encoding.
    Noncanonical,
    /// Explicit independent task version was not supported.
    Version(u32),
    /// Original identity, nested field or timestamp failure.
    Metadata(AgentProtocolError),
    /// Original bounded domain contract rejection.
    Contract(TaskContractError),
}
impl fmt::Display for AgentTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task declaration rejected: {self:?}")
    }
}
impl Error for AgentTaskError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Decode(e) => Some(e),
            Self::Metadata(e) => Some(e),
            Self::Contract(e) => Some(e),
            _ => None,
        }
    }
}
