//! Non-control original-byte adapter; it owns no file, socket, backend or device.
#[path = "memory_task_source.rs"]
mod task;
pub use task::{
    AgentMemoryTaskError, AgentMemoryTaskReader, MemoryTaskError, MemoryTaskProjection,
};
#[path = "memory_world_source.rs"]
mod world;
use kinetra_protocol::{EpisodeArchive, EpisodeArchiveError};
use kinetra_runtime::MemoryEpisodeError;
pub use kinetra_runtime::{
    MemoryEpisodeBinding, MemoryEpisodeProjection, MemoryWorldEpisodeBinding,
};
use std::{error::Error, fmt};
pub use world::AgentMemoryWorldEpisodeReader;

/// Binds bytes supplied by a trusted entry to independent original source metadata.
/// The entry owns IO, source availability, task association and commissioned body.
/// This reader does not infer those bindings from a queried record or archive.
#[derive(Debug, Clone, Copy)]
pub struct AgentMemoryEpisodeReader {
    binding: MemoryEpisodeBinding,
}
impl AgentMemoryEpisodeReader {
    /// Pins an independently associated historical source; creates no permission.
    #[must_use]
    pub const fn new(binding: MemoryEpisodeBinding) -> Self {
        Self { binding }
    }
    /// Decodes, checks original byte digest/metadata, then runs causal fact projection.
    /// # Errors
    /// Refuses malformed, foreign, changed, incomplete or specialized source records.
    /// A complete execution is not a complete task or a current observation.
    /// Run synchronous decoding/replay on an ordinary non-control worker.
    pub fn decode<const EVENTS: usize, const DEPLOYMENTS: usize>(
        &self,
        bytes: &[u8],
    ) -> Result<MemoryEpisodeProjection, AgentMemoryEpisodeError> {
        let archive = self.checked_archive::<EVENTS, DEPLOYMENTS>(bytes)?;
        MemoryEpisodeProjection::from_events(self.binding, archive.events())
            .map_err(AgentMemoryEpisodeError::Projection)
    }
    /// Decodes an explicitly selected stopped-motion experience profile.
    /// Original failure/interruption, stop ACK, stationary observation and fallback
    /// verification must all agree. This is historical failure, never task success.
    /// The trusted caller still owns independent source/body metadata and fresh IO.
    /// Run on an ordinary non-control worker, never synchronously in control.
    /// # Errors
    /// Rejects ordinary success, cancellation, unknown physical outcomes, wrong
    /// bindings, malformed archives and stop outcomes unsupported by actual evidence.
    pub fn decode_stopped_motion<const EVENTS: usize, const DEPLOYMENTS: usize>(
        &self,
        bytes: &[u8],
    ) -> Result<MemoryEpisodeProjection, AgentMemoryEpisodeError> {
        let archive = self.checked_archive::<EVENTS, DEPLOYMENTS>(bytes)?;
        MemoryEpisodeProjection::from_stopped_motion_events(self.binding, archive.events())
            .map_err(AgentMemoryEpisodeError::Projection)
    }
    fn checked_archive<const EVENTS: usize, const DEPLOYMENTS: usize>(
        &self,
        bytes: &[u8],
    ) -> Result<EpisodeArchive<EVENTS, DEPLOYMENTS>, AgentMemoryEpisodeError> {
        let (archive, digest) = EpisodeArchive::<EVENTS, DEPLOYMENTS>::decode_with_digest(bytes)
            .map_err(AgentMemoryEpisodeError::Archive)?;
        let source = self.binding.source();
        let kinetra_core::MemorySourceKind::Episode { episode, execution } = source.kind() else {
            return Err(AgentMemoryEpisodeError::Binding);
        };
        if digest != source.digest()
            || archive.runtime_id() != self.binding.runtime()
            || archive.generation() != self.binding.generation()
            || archive.episode_id() != episode
            || archive.execution_id() != execution
            || u64::from(archive.schema_version()) != source.version().get()
        {
            return Err(AgentMemoryEpisodeError::Binding);
        }
        Ok(archive)
    }
}
/// Original bytes or independent source association were rejected.
#[derive(Debug)]
pub enum AgentMemoryEpisodeError {
    /// Closed bounded archive decoding failed, never a healthy empty source.
    Archive(EpisodeArchiveError),
    /// Independent digest, runtime, generation, schema or causal identities differ.
    Binding,
    /// Original causal replay or deterministic projection failed.
    Projection(MemoryEpisodeError),
}
impl fmt::Display for AgentMemoryEpisodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agent Memory source rejected: {self:?}")
    }
}
impl Error for AgentMemoryEpisodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            Self::Projection(e) => Some(e),
            Self::Binding => None,
        }
    }
}

#[path = "memory_knowledge_source.rs"]
mod knowledge;
pub use knowledge::{
    AgentMemoryKnowledgeError, AgentMemoryKnowledgeReader, MemoryKnowledgeError,
    MemoryKnowledgeProjection,
};
