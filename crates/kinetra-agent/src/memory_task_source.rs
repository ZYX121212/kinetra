//! Complete Task origin byte adapter. IO, authentication and live authority remain external.
use kinetra_core::{MemorySourceKind, MemorySourceReference};
use kinetra_protocol::{TASK_ORIGIN_ARCHIVE_VERSION, TaskOriginArchive, TaskOriginError};
pub use kinetra_runtime::{MemoryTaskError, MemoryTaskProjection};
use std::{error::Error, fmt};

/// Pins the original whole-file digest and complete task binding supplied by a trusted entry.
/// A checksum does not authenticate a producer; no source filename or model input is accepted.
#[derive(Debug, Clone, Copy)]
pub struct AgentMemoryTaskReader {
    source: MemorySourceReference,
}
impl AgentMemoryTaskReader {
    /// Retains independent historical source assertions without issuing a live permission.
    #[must_use]
    pub const fn new(source: MemorySourceReference) -> Self {
        Self { source }
    }
    /// Validates bounded canonical original bytes, digest, version, full task and timestamp.
    /// This ordinary non-control operation only projects the original task declaration.
    /// # Errors
    /// Rejects corruption, foreign/retimed sources, unsupported schemas or substituted bytes.
    pub fn decode(&self, bytes: &[u8]) -> Result<MemoryTaskProjection, AgentMemoryTaskError> {
        let (origin, digest) =
            TaskOriginArchive::decode_with_digest(bytes).map_err(AgentMemoryTaskError::Archive)?;
        if self.source.kind() != MemorySourceKind::Task
            || self.source.digest() != digest
            || self.source.version().get() != u64::from(TASK_ORIGIN_ARCHIVE_VERSION)
            || self.source.task() != origin.declaration().identity()
            || self.source.recorded_at() != origin.declaration().identity().declared_at()
        {
            return Err(AgentMemoryTaskError::Binding);
        }
        MemoryTaskProjection::from_declaration(self.source, origin.declaration())
            .map_err(AgentMemoryTaskError::Projection)
    }
}
/// Typed historical Task source rejection, never a physical result.
#[derive(Debug)]
pub enum AgentMemoryTaskError {
    /// Complete original Task origin failed bounded canonical validation.
    Archive(TaskOriginError),
    /// Independently expected whole-file digest, version, task or timestamp differs.
    Binding,
    /// Original declaration projection failed.
    Projection(MemoryTaskError),
}
impl fmt::Display for AgentMemoryTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agent Task source rejected: {self:?}")
    }
}
impl Error for AgentMemoryTaskError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            Self::Projection(e) => Some(e),
            Self::Binding => None,
        }
    }
}
