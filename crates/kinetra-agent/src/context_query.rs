//! Task-bound context reads over trusted captured views; no backend or transport.
#[path = "context_query_wire.rs"]
mod wire;
use super::AgentTaskBinding;
use kinetra_core::{
    ContextId, ContextPacket, FrameId, MemoryConditions, MemoryScope, TaskDeclaration, Timestamp,
    WorldEntityConfidence, WorldMotionIntent, WorldSceneRevision,
};
use kinetra_protocol::{ContextArchive, ContextArchiveError};
use kinetra_runtime::{
    ContextAssembler, TaskContextAssemblyError, TaskContextReadReservation, TaskPlanCoordinator,
};
pub use kinetra_runtime::{
    ContextAssemblyInput as AgentContextViews, ContextMemoryConflict as AgentContextMemoryConflict,
    ContextMemoryInput as AgentContextMemoryInput,
    ContextMemoryReadView as AgentContextMemoryReadView,
};
use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};
pub use wire::{AgentContextReadAdmission, AgentContextWireRead};

/// Independently commissioned body/skill/frame/scene profile, never model arguments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentContextProfile {
    /// Current independently commissioned body/skill applicability, or explicit unknown.
    pub conditions: Option<MemoryConditions>,
    /// Current commissioned control frame; unknown transforms are not inferred.
    pub control_frame: FrameId,
    /// Independently selected confidence threshold.
    pub minimum_confidence: WorldEntityConfidence,
    /// Current commissioned scene revision.
    pub scene_revision: WorldSceneRevision,
}
/// Owned admission, never exposed to models; dropping it does not refund the query.
#[derive(Debug)]
pub struct AgentContextRead {
    reservation: TaskContextReadReservation,
    profile: AgentContextProfile,
}
impl AgentContextRead {
    /// Original causal identity for trusted capture/recording composition.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.reservation.id()
    }
    /// Exclusive original task-clock deadline, never renewed after capture.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.reservation.deadline()
    }
    /// Original local monotonic deadline; IO must respect it independently of simulation time.
    #[must_use]
    pub const fn wall_deadline(&self) -> Instant {
        self.reservation.wall_deadline()
    }
}
/// Complete original-owner assertion and exact bounded canonical historical record.
/// This result is not authority, a current-state guarantee at later delivery, or durability.
#[derive(Debug)]
pub struct AgentContextResult {
    packet: ContextPacket,
    record: Vec<u8>,
    digest: [u8; 32],
    requested_at: Timestamp,
    ordinal: u16,
    wall_elapsed: Duration,
}
impl AgentContextResult {
    /// Borrows original decision data at its assembly instant, without retimestamping sources.
    #[must_use]
    pub const fn packet(&self) -> &ContextPacket {
        &self.packet
    }
    /// Borrows complete canonical `ContextArchive` v1 bytes, including the full envelope.
    #[must_use]
    pub fn record(&self) -> &[u8] {
        &self.record
    }
    /// Whole-record digest for causal references; not source authentication.
    #[must_use]
    pub const fn digest(&self) -> [u8; 32] {
        self.digest
    }
    /// Original read admission instant, distinct from packet assembly completion.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.requested_at
    }
    /// Original measured local wait through final construction/encoding checks.
    #[must_use]
    pub const fn wall_elapsed(&self) -> Duration {
        self.wall_elapsed
    }
    /// Original shared query ordinal charged before capture; completion charges nothing again.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }
}
/// Immutable original-task/scope facade; recreating it cannot reset the live owner's budgets.
#[derive(Debug)]
pub struct AgentContextQueries {
    original: TaskDeclaration,
    scope: MemoryScope,
    assembler: ContextAssembler,
}
impl AgentContextQueries {
    /// Binds operator scope to the already pinned authenticated task declaration.
    /// Validates equality/principal only; authentication remains the trusted entry's duty.
    /// # Errors
    /// Rejects a scope belonging to another principal.
    pub fn new(
        binding: &AgentTaskBinding,
        scope: MemoryScope,
    ) -> Result<Self, AgentContextQueryError> {
        let original = binding.declaration().clone();
        let assembler = ContextAssembler::new(original.clone(), scope)?;
        Ok(Self {
            original,
            scope,
            assembler,
        })
    }
    /// Admits an original causal read before non-control capture/IO; no backend is called.
    /// Trusted composition chooses ID/profile. Models receive neither owner nor admission.
    /// # Errors
    /// Rejects changed full declaration, replay, closure, expiry and shared query exhaustion.
    pub fn begin(
        &self,
        owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
        id: ContextId,
        profile: AgentContextProfile,
        at: Timestamp,
    ) -> Result<AgentContextRead, AgentContextQueryError> {
        Ok(AgentContextRead {
            reservation: self.assembler.begin(owner, id, at)?,
            profile,
        })
    }
    /// Consumes a read using freshly recaptured trusted finite source/store views.
    /// All callbacks must be bounded/non-IO. The original profile must still match.
    /// Strict encoding and complete-record digest finish within the original 100 ms wait.
    /// Does not refresh old observations, load files, invoke models or drive devices.
    /// # Errors
    /// Refuses profile/scope/owner substitution, closure, late completion, invalid sources,
    /// or actual encoded capacity. Failed work keeps its original causal ID/charge burned.
    pub fn finish(
        &self,
        read: AgentContextRead,
        owner: &TaskPlanCoordinator<WorldMotionIntent>,
        views: AgentContextViews<'_>,
        at: Timestamp,
    ) -> Result<AgentContextResult, AgentContextQueryError> {
        if read.profile
            != (AgentContextProfile {
                conditions: views.conditions,
                control_frame: views.control_frame,
                minimum_confidence: views.minimum_confidence,
                scene_revision: views.scene_revision,
            })
            || read.reservation.scope() != self.scope
        {
            return Err(AgentContextQueryError::ProfileChanged);
        }
        if owner.declaration() != &self.original {
            return Err(TaskContextAssemblyError::Binding.into());
        }
        let deadline = read.deadline();
        let wall_deadline = read.wall_deadline();
        let wall_started = read.reservation.wall_started_at();
        let requested_at = read.reservation.requested_at();
        let ordinal = read.reservation.ordinal();
        let packet = self.assembler.finish(read.reservation, owner, views, at)?;
        let archive = ContextArchive::new(packet);
        let record = archive.encode().map_err(AgentContextQueryError::Archive)?;
        // The strict decoder computes the complete original-byte digest and independently
        // verifies the complete domain reconstruction; this is bounded non-control work.
        let (_, digest) =
            ContextArchive::decode_with_digest(&record).map_err(AgentContextQueryError::Archive)?;
        let mut result = AgentContextResult {
            packet: archive.recorded_packet().clone(),
            record,
            digest,
            requested_at,
            ordinal,
            wall_elapsed: Duration::ZERO,
        };
        let completed = Instant::now();
        if at.checked_duration_since(deadline).is_ok() || completed >= wall_deadline {
            return Err(AgentContextQueryError::Assembly(
                TaskContextAssemblyError::Expired,
            ));
        }
        result.wall_elapsed = completed.checked_duration_since(wall_started).ok_or(
            AgentContextQueryError::Assembly(TaskContextAssemblyError::Expired),
        )?;
        Ok(result)
    }
}
/// Read-only refusal, separate from physical outcome and task completion.
#[derive(Debug)]
pub enum AgentContextQueryError {
    /// Current commissioned profile/scope differs from original admission.
    ProfileChanged,
    /// Original live-owner admission, timing or assembly refused.
    Assembly(TaskContextAssemblyError),
    /// Complete bounded canonical record refused; no partial success is returned.
    Archive(ContextArchiveError),
}
impl From<TaskContextAssemblyError> for AgentContextQueryError {
    fn from(error: TaskContextAssemblyError) -> Self {
        Self::Assembly(error)
    }
}
impl fmt::Display for AgentContextQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agent context read rejected: {self:?}")
    }
}
impl Error for AgentContextQueryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Assembly(e) => Some(e),
            Self::Archive(e) => Some(e),
            Self::ProfileChanged => None,
        }
    }
}
