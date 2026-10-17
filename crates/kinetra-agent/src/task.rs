//! Immutable task binding for the SDK. Transport/authentication stay external.
#[path = "memory_query.rs"]
mod memory_query;
pub use memory_query::{
    AgentMemoryAvailability, AgentMemoryQueries, AgentMemoryQueryError, AgentMemoryRead,
    AgentMemoryReadAdmission, AgentMemoryResult, AgentMemorySnapshot, AgentMemoryUnavailable,
    AgentMemoryView, AgentMemoryWireRead,
};
#[path = "memory_source.rs"]
mod memory_source;
pub use memory_source::{
    AgentMemoryEpisodeError, AgentMemoryEpisodeReader, AgentMemoryKnowledgeError,
    AgentMemoryKnowledgeReader, AgentMemoryTaskError, AgentMemoryTaskReader,
    AgentMemoryWorldEpisodeReader, MemoryEpisodeBinding, MemoryEpisodeProjection,
    MemoryKnowledgeError, MemoryKnowledgeProjection, MemoryTaskError, MemoryTaskProjection,
    MemoryWorldEpisodeBinding,
};

#[path = "context_memory_record.rs"]
mod context_memory_record;
#[path = "context_query.rs"]
mod context_query;
pub use context_memory_record::{AgentContextMemoryRecord, AgentContextMemoryRecordError};
pub use context_query::{
    AgentContextMemoryConflict, AgentContextMemoryInput, AgentContextMemoryReadView,
    AgentContextProfile, AgentContextQueries, AgentContextQueryError, AgentContextRead,
    AgentContextReadAdmission, AgentContextResult, AgentContextViews, AgentContextWireRead,
};

use kinetra_core::{TaskContractError, TaskDeclaration, TaskIdentity, TimeError, Timestamp};
use kinetra_protocol::{AgentTaskError, decode_agent_task_declaration};
use std::{error::Error, fmt};

/// Pins one complete original task contract across SDK context revisions.
///
/// Contains no device, socket, credentials, permission, budget-reset or completion
/// API. The trusted adapter supplies the expected identity from its authenticated
/// session and task admission. This component cannot authenticate that input.
#[derive(Debug)]
pub struct AgentTaskBinding {
    declaration: TaskDeclaration,
    last_received_at: Timestamp,
}
impl AgentTaskBinding {
    /// Decodes and pins a complete declaration at its actual reception instant.
    ///
    /// # Errors
    /// Rejects malformed bodies, substituted task/session/principal/original
    /// lifetime, or a reception instant outside the original task window.
    pub fn new(
        expected: TaskIdentity,
        bytes: &[u8],
        received_at: Timestamp,
    ) -> Result<Self, AgentTaskBindingError> {
        let declaration =
            decode_agent_task_declaration(bytes).map_err(AgentTaskBindingError::Body)?;
        if declaration.identity() != expected {
            return Err(AgentTaskBindingError::Substitution);
        }
        expected
            .require_live_at(received_at)
            .map_err(AgentTaskBindingError::Contract)?;
        Ok(Self {
            declaration,
            last_received_at: received_at,
        })
    }
    /// Returns the immutable complete original contract, including disabled budgets.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        &self.declaration
    }

    /// Validates another declaration projection against the full pinned contract.
    ///
    /// Ordinary SDK work, not actuator admission. Neither a context revision nor
    /// later reception can alter original goal, limits or deadline. An invalid
    /// message never advances the accepted reception cursor.
    ///
    /// # Errors
    /// Rejects any field substitution, malformed body, backward/foreign reception
    /// time or original task expiry. This is not a receipt or completion check.
    pub fn accept_declaration(
        &mut self,
        bytes: &[u8],
        received_at: Timestamp,
    ) -> Result<(), AgentTaskBindingError> {
        let declaration =
            decode_agent_task_declaration(bytes).map_err(AgentTaskBindingError::Body)?;
        if declaration != self.declaration {
            return Err(AgentTaskBindingError::Substitution);
        }
        received_at
            .checked_duration_since(self.last_received_at)
            .map_err(AgentTaskBindingError::Time)?;
        self.declaration
            .identity()
            .require_live_at(received_at)
            .map_err(AgentTaskBindingError::Contract)?;
        self.last_received_at = received_at;
        Ok(())
    }
}
/// Original task binding rejection, without implying physical execution failure.
#[derive(Debug)]
pub enum AgentTaskBindingError {
    /// Original canonical body decoding rejection.
    Body(AgentTaskError),
    /// Identity, original lifetime, complete goal or cumulative limits changed.
    Substitution,
    /// Original task lifetime contract rejection.
    Contract(TaskContractError),
    /// Accepted SDK reception time cannot move backward or between clocks.
    Time(TimeError),
}
impl fmt::Display for AgentTaskBindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SDK task binding rejected: {self:?}")
    }
}
impl Error for AgentTaskBindingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Body(e) => Some(e),
            Self::Contract(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Substitution => None,
        }
    }
}
