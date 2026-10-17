//! World-specific historical projection, always joined to independently captured source events.
use super::{MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection};
use crate::{
    ChildSettlementKind, WorldChildSettlementAdapter, WorldMotionProfile, WorldReplayConfig,
    WorldSourceHistory,
};
use kinetra_core::{ExecutionEvent, ExecutionEventPayload, ExecutionTermination, MemoryEvidence};

/// Independently commissioned historical body and World frame/confidence verification.
/// Source digest/task/runtime/generation/device/conditions come from the original trusted binding,
/// never a queried record. It carries no device handle, authority, permit or restored task owner.
#[derive(Debug, Clone, Copy)]
pub struct MemoryWorldEpisodeBinding {
    original: MemoryEpisodeBinding,
    profile: WorldMotionProfile,
}
impl MemoryWorldEpisodeBinding {
    /// Pins a previously validated original association and independently configured World profile.
    /// # Errors
    /// Refuses a reserved control frame; does not authenticate input or inspect source bytes.
    pub fn new(
        original: MemoryEpisodeBinding,
        profile: WorldMotionProfile,
    ) -> Result<Self, MemoryEpisodeError> {
        if profile.control_frame().as_u128() == 0 {
            return Err(MemoryEpisodeError::Binding);
        }
        Ok(Self { original, profile })
    }
    /// Returns the independently retained original metadata; not inferred from current bytes.
    #[must_use]
    pub const fn original(self) -> MemoryEpisodeBinding {
        self.original
    }
}
impl MemoryEpisodeProjection {
    /// Projects a complete original World execution with its complete independently captured source.
    /// Ordinary non-control work only. No model/native/visual/joint specialized stream is accepted.
    /// Caller separately validates complete original-byte digest, versions, runtime and generation.
    /// # Errors
    /// Rejects foreign semantic scope/window/device, incomplete or oversized streams, unsupported
    /// sources and independently recomputed World/physical causality or outcome mismatches.
    pub fn from_world_events(
        binding: MemoryWorldEpisodeBinding,
        physical: &[ExecutionEvent],
        source: &[ExecutionEvent],
    ) -> Result<Self, MemoryEpisodeError> {
        let original = binding.original;
        let kinetra_core::MemorySourceKind::Episode { episode, execution } = original.source.kind()
        else {
            return Err(MemoryEpisodeError::Binding);
        };
        if physical.is_empty()
            || physical.len() > 4096
            || source.is_empty()
            || source.len() > 256
            || physical
                .iter()
                .any(|e| e.episode_id() != episode || e.execution_id() != execution)
            || physical.last().map(|e| e.recorded_at()) != Some(original.source.recorded_at())
        {
            return Err(MemoryEpisodeError::Binding);
        }
        if source.iter().any(|e| {
            !matches!(
                e.payload(),
                ExecutionEventPayload::WorldEntityPublished { .. }
                    | ExecutionEventPayload::WorldFrameEntity { .. }
                    | ExecutionEventPayload::WorldFrameCommitted { .. }
                    | ExecutionEventPayload::WorldEntityInvalidated { .. }
            )
        }) {
            return Err(MemoryEpisodeError::SpecializedSource);
        }
        let (skill, device_seen, termination) = original_association(&original, physical)?;
        let history = WorldSourceHistory::new(source, source.len() as u64, None)
            .map_err(|error| MemoryEpisodeError::WorldSource(Box::new(error)))?;
        let outcome = WorldChildSettlementAdapter::world_outcome::<8>(
            execution,
            physical,
            None,
            history,
            WorldReplayConfig::new(binding.profile, original.verifier),
        )
        .map_err(|error| MemoryEpisodeError::WorldReplay(Box::new(error)))?;
        let (evidence, description) = match (outcome.settlement().kind(), termination) {
            (_, Some(ExecutionTermination::Cancelled { .. })) => (
                MemoryEvidence::Cancelled,
                "recorded cancellation; goal success not asserted",
            ),
            (ChildSettlementKind::VerifiedSuccess, None) => (
                MemoryEvidence::VerifiedSuccess,
                "verified World goal success",
            ),
            (
                ChildSettlementKind::VerifiedSafeFailure | ChildSettlementKind::VerifiedFallback,
                _,
            ) => (
                MemoryEvidence::VerifiedFailure,
                "recorded World goal failure; safe stopping is not goal success",
            ),
            _ => (
                MemoryEvidence::UnknownRecording,
                "physical outcome uncertain; success not asserted",
            ),
        };
        if matches!(
            evidence,
            MemoryEvidence::VerifiedSuccess | MemoryEvidence::VerifiedFailure
        ) && !device_seen
        {
            return Err(MemoryEpisodeError::Binding);
        }
        let selection = outcome.intent().selection();
        let body = format!(
            "Historical World execution {:032x}: {description}; skill {:032x} revision {}; entity {:032x}, scene {}. This is not current state or task completion.",
            execution.as_u128(),
            skill.as_u128(),
            original.conditions.skill().get(),
            selection.record().entity_id().as_u128(),
            selection.scene_revision().get()
        );
        Ok(Self {
            source: original.source,
            conditions: original.conditions,
            evidence,
            body,
            world: Some(selection),
            profile: super::ProjectionProfile::Original,
        })
    }
}

fn original_association(
    original: &MemoryEpisodeBinding,
    physical: &[ExecutionEvent],
) -> Result<(kinetra_core::SkillId, bool, Option<ExecutionTermination>), MemoryEpisodeError> {
    let mut skill = None;
    let mut device_seen = false;
    let mut termination = None;
    for event in physical {
        match event.payload() {
            ExecutionEventPayload::SkillInvoked {
                skill_id,
                revision,
                principal_id,
                session_id,
                invoked_at,
                deadline,
                ..
            } => {
                let task = original.source.task();
                if skill.is_some()
                    || principal_id != task.principal()
                    || session_id != task.session()
                    || revision != original.conditions.skill()
                    || invoked_at
                        .checked_duration_since(task.declared_at())
                        .is_err()
                    || task.deadline().checked_duration_since(deadline).is_err()
                {
                    return Err(MemoryEpisodeError::Binding);
                }
                skill = Some(skill_id);
            }
            ExecutionEventPayload::Requested { device_id, .. } => {
                if device_id != original.device {
                    return Err(MemoryEpisodeError::Binding);
                }
                device_seen = true;
            }
            ExecutionEventPayload::Terminal { receipt } => {
                termination = Some(receipt.termination());
            }
            ExecutionEventPayload::JointIntentProposed { .. }
            | ExecutionEventPayload::GripperObserved { .. }
            | ExecutionEventPayload::ModelPolicySelected { .. }
            | ExecutionEventPayload::WorldModelPublicationBound { .. }
            | ExecutionEventPayload::WorldVisualPublicationBound { .. } => {
                return Err(MemoryEpisodeError::SpecializedSource);
            }
            _ => {}
        }
    }
    let skill = skill.ok_or(MemoryEpisodeError::Binding)?;
    Ok((skill, device_seen, termination))
}

impl MemoryEpisodeProjection {
    /// Derives a revision from two independently replayed World sources, never model prose.
    /// Preserves the original memory identity, category, creation time and retention. The
    /// replacement describes the new execution and retains its original selection/time;
    /// it never relabels the old physical execution as successful. Trusted composition must
    /// recapture both current source files and publish at the original repository generation.
    /// This is pure candidate construction, not persistence, authority or a new execution.
    /// # Errors
    /// Rejects stale revisions, foreign/fabricated old records, reused evidence, different
    /// entities/frames, non-World sources, unchanged geometry and incomparable/backward time.
    pub fn corrected_world_record(
        &self,
        previous: &Self,
        original: &kinetra_core::MemoryRecord,
        expected: kinetra_core::MemoryRevision,
    ) -> Result<kinetra_core::MemoryRecord, MemoryEpisodeError> {
        use kinetra_core::{MemorySource, MemorySourceStatus};
        if original.revision() != expected {
            return Err(MemoryEpisodeError::CorrectionRevision);
        }
        if previous.inspect(&previous.source, original) != MemorySourceStatus::Verified
            || self.source.scope() != previous.source.scope()
        {
            return Err(MemoryEpisodeError::Binding);
        }
        let (old, new) = match (previous.world, self.world) {
            (Some(old), Some(new)) => (old.record(), new.record()),
            _ => return Err(MemoryEpisodeError::SpecializedSource),
        };
        if self.source == previous.source {
            return Err(MemoryEpisodeError::NewEvidenceRequired);
        }
        if old.entity_id() != new.entity_id()
            || old.geometry().frame() != new.geometry().frame()
            || self
                .source
                .recorded_at()
                .checked_duration_since(previous.source.recorded_at())
                .map_or(true, |elapsed| elapsed.is_zero())
            || new
                .observed_at()
                .checked_duration_since(previous.source.recorded_at())
                .is_err()
        {
            return Err(MemoryEpisodeError::Binding);
        }
        if old.geometry() == new.geometry() && old.class() == new.class() {
            return Err(MemoryEpisodeError::NewEvidenceRequired);
        }
        self.record(
            original.id(),
            expected
                .next()
                .map_err(MemoryEpisodeError::CorrectionContract)?,
            original.created_at(),
            original.retention(),
        )
        .map_err(MemoryEpisodeError::CorrectionContract)
    }
}
