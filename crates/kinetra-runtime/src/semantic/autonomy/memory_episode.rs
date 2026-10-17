//! Historical deterministic fact projection; no source IO, model or device ownership.
#[path = "memory_stopped_episode.rs"]
mod stopped;
#[path = "memory_world_episode.rs"]
mod world;
use crate::{CausalReplay, MotionVerifier, ReplayError, ReplayPhase};
use kinetra_core::{
    DeviceId, ExecutionEvent, ExecutionEventPayload, ExecutionTermination, MemoryConditions,
    MemoryContractError, MemoryEvidence, MemoryId, MemoryKind, MemoryRecord, MemoryRetention,
    MemoryRevision, MemorySource, MemorySourceKind, MemorySourceReference, MemorySourceStatus,
    MotionIntent, RuntimeGenerationId, RuntimeId, Timestamp, VerificationConclusion,
    VerificationEvidence,
};
use std::{error::Error, fmt};
pub use world::MemoryWorldEpisodeBinding;

/// Independent expected source metadata supplied by a trusted non-control entry.
/// Digest/identity assertions must come from the original task association, not
/// the queried `MemoryRecord` or model. Body version is independently commissioned;
/// an Episode without body configuration does not authenticate that assertion.
/// The device identifier is an independently configured reference, never a handle;
/// successful physical evidence must name it on the original request.
/// Verification tolerances must come from the commissioned body profile, never
/// source bytes or a model-supplied claim.
#[derive(Debug, Clone, Copy)]
pub struct MemoryEpisodeBinding {
    source: MemorySourceReference,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    conditions: MemoryConditions,
    device: DeviceId,
    verifier: MotionVerifier,
}
impl MemoryEpisodeBinding {
    /// Binds an Episode reference to independent runtime, generation and body/skill.
    /// # Errors
    /// Refuses a task-only source; does not inspect source bytes or grant authority.
    pub fn new(
        source: MemorySourceReference,
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        conditions: MemoryConditions,
        device: DeviceId,
        verifier: MotionVerifier,
    ) -> Result<Self, MemoryEpisodeError> {
        if !matches!(source.kind(), MemorySourceKind::Episode { .. }) || device.as_u128() == 0 {
            return Err(MemoryEpisodeError::Binding);
        }
        Ok(Self {
            source,
            runtime,
            generation,
            conditions,
            device,
            verifier,
        })
    }
    /// Returns independently expected source metadata.
    #[must_use]
    pub const fn source(self) -> MemorySourceReference {
        self.source
    }
    /// Returns independently expected runtime identity.
    #[must_use]
    pub const fn runtime(self) -> RuntimeId {
        self.runtime
    }
    /// Returns independently expected process generation.
    #[must_use]
    pub const fn generation(self) -> RuntimeGenerationId {
        self.generation
    }
}

#[derive(Debug, Clone, Copy)]
enum ProjectionProfile {
    Original,
    StoppedMotion,
}

/// Canonical historical facts after complete source decoding and causal replay.
/// This is a point-in-time byte inspection: it does not monitor files or prove
/// continued source availability. A trusted entry must recapture/revalidate sources
/// for each query; a retained projection cannot detect later source removal.
/// No free-form model summary is accepted as these facts. Supports the ordinary
/// unclamped planar arrival replay path; independently commissioned joint/World profiles
/// must use their own replay adapters, rather than silently skipping those checks.
#[derive(Debug, Clone)]
pub struct MemoryEpisodeProjection {
    source: MemorySourceReference,
    conditions: MemoryConditions,
    evidence: MemoryEvidence,
    body: String,
    world: Option<kinetra_core::WorldEntitySelection>,
    profile: ProjectionProfile,
}
impl MemoryEpisodeProjection {
    /// Replays independently associated original events after protocol validation.
    /// # Errors
    /// Rejects foreign session/principal/skill/window, missing semantic invocation,
    /// incomplete/invalid causality and unsupported specialized source streams.
    /// The byte adapter separately validates runtime, generation, version and digest.
    pub fn from_events(
        binding: MemoryEpisodeBinding,
        events: &[ExecutionEvent],
    ) -> Result<Self, MemoryEpisodeError> {
        let MemorySourceKind::Episode { episode, execution } = binding.source.kind() else {
            return Err(MemoryEpisodeError::Binding);
        };
        if events.is_empty()
            || events.len() > 4096
            || events
                .iter()
                .any(|e| e.episode_id() != episode || e.execution_id() != execution)
            || events.last().map(|event| event.recorded_at()) != Some(binding.source.recorded_at())
        {
            return Err(MemoryEpisodeError::Binding);
        }
        let mut skill = None;
        let mut device_seen = false;
        for event in events {
            match event.payload() {
                ExecutionEventPayload::Requested { device_id, .. } => {
                    if device_id != binding.device {
                        return Err(MemoryEpisodeError::Binding);
                    }
                    device_seen = true;
                }
                ExecutionEventPayload::SkillInvoked {
                    skill_id,
                    revision,
                    principal_id,
                    session_id,
                    invoked_at,
                    deadline,
                    ..
                } => {
                    let task = binding.source.task();
                    if skill.is_some()
                        || principal_id != task.principal()
                        || session_id != task.session()
                        || revision != binding.conditions.skill()
                        || invoked_at
                            .checked_duration_since(task.declared_at())
                            .is_err()
                        || task.deadline().checked_duration_since(deadline).is_err()
                    {
                        return Err(MemoryEpisodeError::Binding);
                    }
                    skill = Some(skill_id);
                }
                ExecutionEventPayload::JointIntentProposed { .. }
                | ExecutionEventPayload::WorldIntentProposed { .. }
                | ExecutionEventPayload::ModelPolicySelected { .. } => {
                    return Err(MemoryEpisodeError::SpecializedSource);
                }
                _ => {}
            }
        }
        let skill = skill.ok_or(MemoryEpisodeError::Binding)?;
        let replay = CausalReplay::replay(execution, events.iter(), None)
            .map_err(MemoryEpisodeError::Replay)?;
        verify_motion_outcomes(binding.verifier, events)?;
        let (evidence, outcome) = match (replay.phase(), replay.conclusion(), replay.termination())
        {
            (ReplayPhase::Completed, Some(VerificationConclusion::Verified), None) => {
                (MemoryEvidence::VerifiedSuccess, "verified success")
            }
            (ReplayPhase::Completed, Some(VerificationConclusion::OutcomeMismatch), None) => {
                (MemoryEvidence::VerifiedFailure, "verified outcome mismatch")
            }
            (ReplayPhase::Terminal, _, Some(ExecutionTermination::Cancelled { .. })) => (
                MemoryEvidence::Cancelled,
                "recorded cancellation; physical outcome not asserted",
            ),
            (ReplayPhase::Terminal, _, Some(ExecutionTermination::Failed { .. })) => (
                MemoryEvidence::UnknownRecording,
                "recorded failure; physical outcome not asserted",
            ),
            (ReplayPhase::Terminal, _, Some(ExecutionTermination::Interrupted { .. })) => (
                MemoryEvidence::UnknownRecording,
                "recorded interruption; physical outcome not asserted",
            ),
            _ => return Err(MemoryEpisodeError::Incomplete),
        };
        if matches!(
            evidence,
            MemoryEvidence::VerifiedSuccess | MemoryEvidence::VerifiedFailure
        ) && !device_seen
        {
            return Err(MemoryEpisodeError::Binding);
        }
        let body = format!(
            "Historical execution {:032x}: {outcome}; skill {:032x} revision {}. This is not current state or task completion.",
            execution.as_u128(),
            skill.as_u128(),
            binding.conditions.skill().get()
        );
        Ok(Self {
            source: binding.source,
            conditions: binding.conditions,
            evidence,
            body,
            world: None,
            profile: ProjectionProfile::Original,
        })
    }
    fn tags(&self) -> &'static [&'static str] {
        match self.profile {
            ProjectionProfile::Original => &["episode"],
            ProjectionProfile::StoppedMotion => &["episode", "stopped-motion-v1"],
        }
    }
    /// Returns the unchanged independently associated source reference.
    #[must_use]
    pub const fn source(&self) -> MemorySourceReference {
        self.source
    }
    /// Returns the independently bound historical applicability conditions.
    #[must_use]
    pub const fn conditions(&self) -> MemoryConditions {
        self.conditions
    }
    /// Returns the exact classified historical result, never inferred task success.
    #[must_use]
    pub const fn evidence(&self) -> MemoryEvidence {
        self.evidence
    }
    /// Returns deterministic text derived from the recorded execution, not a model summary.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
    /// Builds a source-linked experience; retention and creation remain caller policy.
    /// # Errors
    /// Returns original domain errors; creates no permission or current observation.
    pub fn record(
        &self,
        id: MemoryId,
        revision: MemoryRevision,
        created_at: Timestamp,
        retention: MemoryRetention,
    ) -> Result<MemoryRecord, MemoryContractError> {
        MemoryRecord::new(
            id,
            revision,
            self.source.scope(),
            MemoryKind::Experience,
            created_at,
            retention,
            self.evidence,
            Some(self.conditions),
            &self.body,
            self.tags(),
            &[self.source],
        )
    }
}
impl MemorySource for MemoryEpisodeProjection {
    fn world_selection(
        &self,
        source: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> Option<kinetra_core::WorldEntitySelection> {
        (self.inspect(source, record) == MemorySourceStatus::Verified)
            .then_some(self.world)
            .flatten()
    }
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if source.kind() != self.source.kind() {
            return MemorySourceStatus::Unchecked;
        }
        if *source != self.source
            || record.scope() != self.source.scope()
            || record.kind() != MemoryKind::Experience
            || record.evidence() != self.evidence
            || record.conditions() != Some(self.conditions)
            || record.body() != self.body
            || !record
                .tags()
                .iter()
                .map(AsRef::as_ref)
                .eq(self.tags().iter().copied())
            || record.sources() != [self.source]
        {
            return MemorySourceStatus::Corrupt;
        }
        MemorySourceStatus::Verified
    }
}
/// Historical source rejection, not a live physical result.
#[derive(Debug)]
pub enum MemoryEpisodeError {
    /// Original memory revision differs from the operator's compare-and-set expectation.
    CorrectionRevision,
    /// Reused source or unchanged geometry cannot establish a new correction.
    NewEvidenceRequired,
    /// Original immutable memory metadata or next revision violates the domain contract.
    CorrectionContract(MemoryContractError),
    /// Original source/semantic identities, clocks, skill or full task association differ.
    Binding,
    /// Joint, World or model-linked evidence needs an independently configured adapter.
    SpecializedSource,
    /// Recorded conclusion disagrees with independently recomputed motion outcome,
    /// or lacks coherent motion evidence.
    Outcome,
    /// Source did not replay to a complete result; never synthesized into success.
    Incomplete,
    /// Original physical causality was rejected.
    Replay(ReplayError),
    /// Complete stationary fallback association or settlement was rejected.
    StopReplay(Box<crate::ChildSettlementError>),
    /// Complete World/physical semantic join or source history was rejected.
    WorldReplay(Box<crate::ChildSettlementError>),
    /// Original finite World source prefix was rejected.
    WorldSource(Box<crate::WorldHistoryReplayError>),
}
impl fmt::Display for MemoryEpisodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory Episode source rejected: {self:?}")
    }
}
impl Error for MemoryEpisodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CorrectionContract(e) => Some(e),
            Self::Replay(e) => Some(e),
            Self::WorldReplay(e) | Self::StopReplay(e) => Some(e.as_ref()),
            Self::WorldSource(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// Independently recompute each recorded arrival result after causal replay.
fn verify_motion_outcomes(
    verifier: MotionVerifier,
    events: &[ExecutionEvent],
) -> Result<(), MemoryEpisodeError> {
    let mut target = None;
    let mut acknowledgement = None;
    let mut observation = None;
    for event in events {
        match event.payload() {
            ExecutionEventPayload::IntentProposed { proposal } => {
                if let MotionIntent::MoveTo { target: pose } = proposal.intent() {
                    target = Some(*pose);
                }
            }
            ExecutionEventPayload::IntentClamped { .. }
            | ExecutionEventPayload::GripperObserved { .. } => {
                return Err(MemoryEpisodeError::SpecializedSource);
            }
            ExecutionEventPayload::Acknowledged {
                acknowledgement: ack,
            } => {
                acknowledgement = Some(ack);
                observation = None;
            }
            ExecutionEventPayload::Observed {
                observation: observed,
            } => {
                observation = Some(observed);
            }
            ExecutionEventPayload::VerificationCompleted {
                conclusion,
                verified_at,
            } => {
                let result = verifier
                    .verify(
                        target.ok_or(MemoryEpisodeError::SpecializedSource)?,
                        acknowledgement.ok_or(MemoryEpisodeError::Outcome)?,
                        observation.ok_or(MemoryEpisodeError::Outcome)?,
                        verified_at,
                    )
                    .map_err(|_| MemoryEpisodeError::Outcome)?;
                if result.conclusion() != conclusion {
                    return Err(MemoryEpisodeError::Outcome);
                }
            }
            _ => {}
        }
    }
    Ok(())
}
