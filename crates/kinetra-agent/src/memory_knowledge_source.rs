//! Pure complete source decoder. Producer authentication, IO and publication stay external.
use kinetra_core::{MemoryRevision, MemorySourceKind, MemorySourceReference, StateVersion};
use kinetra_protocol::{KNOWLEDGE_ARCHIVE_VERSION, KnowledgeArchiveError, KnowledgeSourceArchive};
pub use kinetra_runtime::{MemoryKnowledgeError, MemoryKnowledgeProjection};
use std::{error::Error, fmt};
/// Independently expected original whole-file source facts, never a device/actuator handle.
#[derive(Debug, Clone, Copy)]
pub struct AgentMemoryKnowledgeReader {
    source: MemorySourceReference,
}
impl AgentMemoryKnowledgeReader {
    /// Retains an external source binding without authenticating its producer.
    #[must_use]
    pub const fn new(source: MemorySourceReference) -> Self {
        Self { source }
    }
    /// Reopens all original assertions and each complete prefix before projection.
    /// An operator assertion remains only an attributed statement; model text stays unverified.
    /// # Errors
    /// Rejects substituted bytes, scope, schema, task, time or malformed complete histories.
    pub fn decode(
        &self,
        bytes: &[u8],
    ) -> Result<MemoryKnowledgeProjection, AgentMemoryKnowledgeError> {
        let (archive, digest) = KnowledgeSourceArchive::decode_with_digest(bytes)
            .map_err(AgentMemoryKnowledgeError::Archive)?;
        let (_, last) = archive
            .statements()
            .last()
            .ok_or(AgentMemoryKnowledgeError::Binding)?;
        if self.source.kind() != MemorySourceKind::Task
            || self.source.scope() != last.scope()
            || self.source.task() != last.task()
            || self.source.recorded_at() != last.recorded_at()
            || self.source.version().get() != u64::from(KNOWLEDGE_ARCHIVE_VERSION)
            || self.source.digest() != digest
        {
            return Err(AgentMemoryKnowledgeError::Binding);
        }
        let mut statements = Vec::with_capacity(archive.statements().len());
        let mut sources = Vec::with_capacity(archive.statements().len());
        for (index, (_, statement)) in archive.statements().enumerate() {
            let revision = MemoryRevision::new(
                u64::try_from(index + 1).map_err(|_| AgentMemoryKnowledgeError::Binding)?,
            )
            .map_err(AgentMemoryKnowledgeError::Contract)?;
            let prefix = archive
                .prefix(revision)
                .map_err(AgentMemoryKnowledgeError::Archive)?
                .encode()
                .map_err(AgentMemoryKnowledgeError::Archive)?;
            let (_, digest) = KnowledgeSourceArchive::decode_with_digest(&prefix)
                .map_err(AgentMemoryKnowledgeError::Archive)?;
            let source = MemorySourceReference::new(
                statement.scope(),
                statement.task(),
                MemorySourceKind::Task,
                digest,
                StateVersion::new(u64::from(KNOWLEDGE_ARCHIVE_VERSION)),
                statement.recorded_at(),
            )
            .map_err(AgentMemoryKnowledgeError::Contract)?;
            statements.push(statement.clone());
            sources.push(source);
        }
        MemoryKnowledgeProjection::from_history(
            archive.id(),
            archive.retention(),
            &statements,
            &sources,
        )
        .map_err(AgentMemoryKnowledgeError::Projection)
    }
}
/// Original source rejection; never an assertion of physical failure or success.
#[derive(Debug)]
pub enum AgentMemoryKnowledgeError {
    /// Complete canonical source failed.
    Archive(KnowledgeArchiveError),
    /// Independent metadata differs.
    Binding,
    /// Original Memory contract failed.
    Contract(kinetra_core::MemoryContractError),
    /// Complete revision projection failed.
    Projection(MemoryKnowledgeError),
}
impl fmt::Display for AgentMemoryKnowledgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agent knowledge source rejected: {self:?}")
    }
}
impl Error for AgentMemoryKnowledgeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            Self::Contract(e) => Some(e),
            Self::Projection(e) => Some(e),
            Self::Binding => None,
        }
    }
}

#[cfg(test)]
#[path = "memory_knowledge_tests.rs"]
mod tests;
