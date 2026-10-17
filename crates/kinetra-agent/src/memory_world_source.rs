//! Full original World source byte adapter; no transport, file or actuator ownership.
use super::{AgentMemoryEpisodeError, MemoryEpisodeProjection, MemoryWorldEpisodeBinding};
use kinetra_protocol::{WORLD_EPISODE_ARCHIVE_VERSION, WorldEpisodeArchive};
/// World-specific original-byte reader, separately commissioned from plain motion sources.
#[derive(Debug, Clone, Copy)]
pub struct AgentMemoryWorldEpisodeReader {
    binding: MemoryWorldEpisodeBinding,
}
impl AgentMemoryWorldEpisodeReader {
    /// Retains independently commissioned original source metadata/profile, never queried arguments.
    #[must_use]
    pub const fn new(binding: MemoryWorldEpisodeBinding) -> Self {
        Self { binding }
    }
    /// Strictly decodes both streams, compares the complete original-file digest and original
    /// runtime/generation/schema/Episode/execution, then independently replays World and physics.
    /// Does not turn this historical inspection into current source availability or authority.
    /// Run only on an ordinary non-control worker; caller owns query deadlines and current IO.
    /// # Errors
    /// Rejects malformed, foreign, changed, incomplete, misassociated or unsupported streams.
    pub fn decode<const EVENTS: usize, const SOURCES: usize, const DEPLOYMENTS: usize>(
        &self,
        bytes: &[u8],
    ) -> Result<MemoryEpisodeProjection, AgentMemoryEpisodeError> {
        let (archive, digest) =
            WorldEpisodeArchive::<EVENTS, SOURCES, DEPLOYMENTS>::decode_with_digest(bytes)
                .map_err(AgentMemoryEpisodeError::Archive)?;
        let original = self.binding.original();
        let source = original.source();
        let kinetra_core::MemorySourceKind::Episode { episode, execution } = source.kind() else {
            return Err(AgentMemoryEpisodeError::Binding);
        };
        if digest != source.digest()
            || archive.execution().runtime_id() != original.runtime()
            || archive.execution().generation() != original.generation()
            || archive.execution().episode_id() != episode
            || archive.execution().execution_id() != execution
            || source.version().get() != u64::from(WORLD_EPISODE_ARCHIVE_VERSION)
        {
            return Err(AgentMemoryEpisodeError::Binding);
        }
        MemoryEpisodeProjection::from_world_events(
            self.binding,
            archive.execution().events(),
            archive.source().events(),
        )
        .map_err(AgentMemoryEpisodeError::Projection)
    }
}
