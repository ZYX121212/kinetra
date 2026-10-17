//! Pure original-query projection for trusted context composition; no IO or authority.
use super::AgentTaskBinding;
use crate::{AgentContextMemoryInput, AgentContextMemoryReadView};
use kinetra_core::{
    ContextMemoryCharge, ContextMemoryUnavailable, ContextRecordReference, MemoryQuery,
    MemoryScope, MemorySource,
};
use kinetra_protocol::{
    AgentMemoryQueryResponse, AgentMemoryReadHealth, MEMORY_QUERY_ARCHIVE_VERSION,
    MemoryQueryArchive, MemoryQueryArchiveError, MemoryQueryOutcome,
};
use kinetra_runtime::MemoryIndex;
use std::{error::Error, fmt};

/// Immutable original read metadata; current repository/source views are supplied separately.
/// This is historical evidence only, never authentication, restored budget or an observation.
#[derive(Debug)]
pub struct AgentContextMemoryRecord {
    response: Box<AgentMemoryQueryResponse>,
    query: MemoryQuery,
    reference: ContextRecordReference,
}
/// Typed original-record failure; none is converted into healthy empty history.
#[derive(Debug)]
pub enum AgentContextMemoryRecordError {
    /// Complete canonical query receipt could not be decoded.
    Archive(MemoryQueryArchiveError),
    /// Full original task, operator scope or current repository differs.
    Binding,
    /// Original admission/completion was refused; full refusal and charge retained.
    Rejected(Box<kinetra_protocol::AgentMemoryQueryRejected>),
    /// Validated metadata could not be represented as a context reference/query.
    Contract,
}
impl fmt::Display for AgentContextMemoryRecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Context Memory record rejected: {self:?}")
    }
}
impl Error for AgentContextMemoryRecordError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            _ => None,
        }
    }
}
impl AgentContextMemoryRecord {
    /// Strictly reopens complete original bytes against a pinned full task and operator scope.
    /// Uses the archive's whole-byte digest/version/cause and original retention/conditions;
    /// no field is retimestamped and no hit becomes an execution or current-state assertion.
    /// Source truth/authentication and actual delivery must be checked by trusted composition.
    /// # Errors
    /// Rejects malformed/trailing/foreign records and preserves explicit original refusals.
    pub fn from_archive(
        bytes: &[u8],
        binding: &AgentTaskBinding,
        scope: MemoryScope,
    ) -> Result<Self, AgentContextMemoryRecordError> {
        let (archive, digest) = MemoryQueryArchive::decode_with_digest(bytes)
            .map_err(AgentContextMemoryRecordError::Archive)?;
        if archive.outcome().request().declaration() != binding.declaration()
            || scope.principal() != binding.declaration().identity().principal()
        {
            return Err(AgentContextMemoryRecordError::Binding);
        }
        let response = match archive.outcome() {
            MemoryQueryOutcome::Response(response) => response,
            MemoryQueryOutcome::Rejected(rejected) => {
                return Err(AgentContextMemoryRecordError::Rejected(rejected.clone()));
            }
        };
        if response.scope() != scope {
            return Err(AgentContextMemoryRecordError::Binding);
        }
        let query = MemoryQuery::new(
            scope,
            binding.declaration().identity(),
            response.request().terms(),
            response.conditions(),
            response.retention_now(),
        )
        .map_err(|_| AgentContextMemoryRecordError::Contract)?;
        let reference = ContextRecordReference::new(
            response.request().query_id(),
            MEMORY_QUERY_ARCHIVE_VERSION,
            digest,
        )
        .map_err(|_| AgentContextMemoryRecordError::Contract)?;
        Ok(Self {
            response: response.clone(),
            query,
            reference,
        })
    }
    /// Borrows original historical response/charge/time, never a new read reservation.
    #[must_use]
    pub fn response(&self) -> &AgentMemoryQueryResponse {
        &self.response
    }
    /// Returns complete original-byte integrity reference; not source authentication.
    #[must_use]
    pub const fn reference(&self) -> ContextRecordReference {
        self.reference
    }
    /// Constructs a bounded input using independently captured current views.
    /// `None` means current storage unavailable, not an empty restored snapshot.
    /// The context assembler rechecks current revision, conditions, retention and sources
    /// under its original owner reservation; supplied source views must perform no IO.
    /// Performs no query/admission/file/device/model operation and grants no budget.
    /// # Errors
    /// Rejects a foreign current warehouse; encoding success does not authenticate history.
    pub fn input<'a>(
        &'a self,
        current: Option<&'a MemoryIndex>,
        sources: &'a dyn MemorySource,
    ) -> Result<AgentContextMemoryInput<'a>, AgentContextMemoryRecordError> {
        if current.is_some_and(|current| current.scope() != self.query.scope()) {
            return Err(AgentContextMemoryRecordError::Binding);
        }
        let charge =
            ContextMemoryCharge::new(self.response.ordinal(), self.response.query_ordinal())
                .map_err(|_| AgentContextMemoryRecordError::Contract)?;
        let reason = match self.response.health() {
            AgentMemoryReadHealth::StorageUnavailable => Some(ContextMemoryUnavailable::Storage),
            AgentMemoryReadHealth::SourceUnavailable => Some(ContextMemoryUnavailable::Source),
            AgentMemoryReadHealth::CapacityUnavailable => Some(ContextMemoryUnavailable::Capacity),
            AgentMemoryReadHealth::Available | AgentMemoryReadHealth::Degraded => None,
        };
        if let Some(reason) = reason.or_else(|| {
            current
                .is_none()
                .then_some(ContextMemoryUnavailable::Storage)
        }) {
            return Ok(AgentContextMemoryInput::UnavailableQuery {
                reason,
                query: &self.query,
                charge,
                reference: self.reference,
                queried_at: self.response.completed_at(),
            });
        }
        let current = current.ok_or(AgentContextMemoryRecordError::Contract)?;
        let snapshot = self
            .response
            .hits()
            .ok_or(AgentContextMemoryRecordError::Contract)?;
        Ok(AgentContextMemoryInput::Read(AgentContextMemoryReadView {
            charge,
            query: &self.query,
            reference: self.reference,
            queried_at: self.response.completed_at(),
            loaded_generation: snapshot.generation(),
            hits: snapshot.records(),
            omitted: self.response.omitted_count(),
            exclusions: self.response.exclusions(),
            current,
            sources,
        }))
    }
}
