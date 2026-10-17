//! Independent metadata/projection verification against external trusted config.
use super::CausalReplay;
use super::world_motion::{WorldCatalogReplay, WorldCatalogReplayError};
use crate::EventLoss;
use kinetra_core::{
    ExecutionEvent, ExecutionEventPayload, VisionContractError, VisualPublicationProfile,
};

/// Visual source history failed trusted projection or complete-frame verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualWorldReplayError {
    /// No complete visual publication is present in the bounded history.
    MissingVisualEvidence,
    /// Witness differs from independently trusted configuration/projection.
    Projection(VisionContractError),
    /// Complete source stream is lossy, malformed or exceeds fixed bounds.
    Source(WorldCatalogReplayError),
}
impl std::fmt::Display for VisualWorldReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "visual World replay rejected: {self:?}")
    }
}
impl std::error::Error for VisualWorldReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Projection(error) => Some(error),
            Self::Source(error) => Some(error),
            Self::MissingVisualEvidence => None,
        }
    }
}
impl CausalReplay {
    /// Reconstructs complete source frames and rechecks visual projection/profile.
    ///
    /// Profile comes from an independent trusted owner, never the log itself.
    /// Work and retained catalog are bounded by existing source replay limits.
    /// This proves causal metadata and numerical projection consistency only:
    /// it does not read original image bytes, rerun a model, authenticate its
    /// publisher or verify a physical execution. Those require separate evidence.
    /// # Errors
    /// Rejects missing visual witnesses, trusted profile mismatch, altered metric
    /// projection, partial/reordered/substituted frames and lossy/oversize streams.
    pub fn replay_visual_world_catalog<const CAPACITY: usize>(
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        profile: &VisualPublicationProfile,
    ) -> Result<WorldCatalogReplay<CAPACITY>, VisualWorldReplayError> {
        let source = Self::replay_world_catalog::<CAPACITY, _>(events.iter(), loss)
            .map_err(VisualWorldReplayError::Source)?;
        let visual_count = validate_visual_publications(events, profile)?;
        if visual_count == 0 || visual_count != source.frames_committed() {
            return Err(VisualWorldReplayError::MissingVisualEvidence);
        }
        Ok(source)
    }

    /// Reconstructs an accepted owner-local source containing visual and explicit
    /// nonvisual World updates, without claiming those updates came from a model.
    ///
    /// Every visual witness is checked against independently trusted configuration;
    /// all updates still require complete, monotonic, single-source frame evidence.
    /// Unlike a pure visual producer log, owner-local source history may include
    /// explicitly recorded scene changes that invalidate an earlier selection.
    /// Missing visual witnesses cannot support visual-origin execution: joined
    /// replay also requires its exact original witness in this accepted history.
    /// This checks consistency, not authentication or omitted delivery history.
    /// # Errors
    /// Rejects absent visual provenance, malformed/lossy source frames and any
    /// visual witness that violates projection or independently supplied limits.
    pub fn replay_visual_world_source_catalog<const CAPACITY: usize>(
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        profile: &VisualPublicationProfile,
    ) -> Result<WorldCatalogReplay<CAPACITY>, VisualWorldReplayError> {
        let source = Self::replay_world_catalog::<CAPACITY, _>(events.iter(), loss)
            .map_err(VisualWorldReplayError::Source)?;
        if validate_visual_publications(events, profile)? == 0 {
            return Err(VisualWorldReplayError::MissingVisualEvidence);
        }
        Ok(source)
    }
}

fn validate_visual_publications(
    events: &[ExecutionEvent],
    profile: &VisualPublicationProfile,
) -> Result<usize, VisualWorldReplayError> {
    let mut visual_count = 0;
    for event in events {
        if let ExecutionEventPayload::WorldVisualPublicationBound { publication } = event.payload()
        {
            let e = publication.projection();
            kinetra_core::VisualProjectionEvidence::new(
                e.preparation(),
                e.calibration(),
                e.detection(),
                e.record(),
                e.processed_at(),
            )
            .map_err(VisualWorldReplayError::Projection)?;
            publication
                .validate_profile(profile)
                .map_err(VisualWorldReplayError::Projection)?;
            visual_count += 1;
        }
    }
    Ok(visual_count)
}

pub(super) fn validate_visual_entry(
    publication: Option<&kinetra_core::WorldVisualPublication>,
    entry: &kinetra_core::WorldFrameEntity,
) -> Result<(), WorldCatalogReplayError> {
    if let Some(publication) = publication {
        if entry.index() != 0
            || entry.frame().entity_count() != 1
            || entry.record() != publication.selection().record()
            || entry.frame().revision() != publication.selection().scene_revision()
            || entry.frame().published_at() != publication.published_at()
        {
            return Err(WorldCatalogReplayError::Frame);
        }
    }
    Ok(())
}

pub(super) fn validate_visual_witness(
    pending: bool,
    event: &ExecutionEvent,
    publication: &kinetra_core::WorldVisualPublication,
) -> Result<(), WorldCatalogReplayError> {
    if pending
        || publication.input().execution_id() != event.execution_id()
        || publication.published_at() != event.recorded_at()
    {
        return Err(WorldCatalogReplayError::Frame);
    }
    Ok(())
}

// Visual motion replay uses the same World/permit machine and independently
// configured profile; no image, model or actuator handle is read during replay.
use super::world_motion::WorldReplayViolation;
use super::{PendingTermination, ReplayError, ReplayMachine, ReplayPhase};
use kinetra_core::{ExecutionStage, WorldMotionCheck, WorldMotionCheckStage};
fn violation(reason: WorldReplayViolation) -> ReplayError {
    ReplayError::WorldEvidence(reason)
}
impl ReplayMachine {
    pub(super) fn accept_visual_publication(
        &mut self,
        publication: &kinetra_core::WorldVisualPublication,
    ) -> Result<(), ReplayError> {
        let profile = self
            .world_config
            .and_then(|c| c.visual_profile)
            .ok_or_else(|| violation(WorldReplayViolation::MissingConfiguration))?;
        if self.phase != ReplayPhase::Start
            || self.world_publication.is_some()
            || self.world_visual_publication.is_some()
            || publication.validate_profile(&profile).is_err()
        {
            return Err(violation(WorldReplayViolation::PublicationContract));
        }
        self.world_visual_publication = Some(*publication);
        Ok(())
    }

    pub(super) fn require_visual_check(
        &self,
        visual: Option<&kinetra_core::VisualMotionCheck>,
        world: &WorldMotionCheck,
    ) -> Result<(), ReplayError> {
        if self.world_visual_publication.is_some()
            && visual.is_none_or(|v| {
                v.stage() != world.stage()
                    || v.checked_at() != world.checked_at()
                    || v.decision() != kinetra_core::VisualMotionCheckDecision::Allowed
            })
        {
            return Err(violation(WorldReplayViolation::MissingOrDuplicateCheck));
        }
        Ok(())
    }

    pub(super) fn accept_visual_check(
        &mut self,
        intent_id: kinetra_core::IntentId,
        check: &kinetra_core::VisualMotionCheck,
    ) -> Result<(), ReplayError> {
        let publication = self
            .world_visual_publication
            .ok_or_else(|| violation(WorldReplayViolation::PublicationContract))?;
        let pair = self
            .pending_visual_pair
            .ok_or_else(|| violation(WorldReplayViolation::MissingOrDuplicateCheck))?;
        let world = self
            .world
            .as_mut()
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        if intent_id != world.proposal.intent_id()
            || check.stage() != pair.stage()
            || check.checked_at() != pair.checked_at()
            || check.selected() != publication.projection().calibration()
            || *check
                != kinetra_core::VisualMotionCheck::evaluate(
                    check.selected(),
                    check.current(),
                    check.stage(),
                    check.checked_at(),
                )
        {
            return Err(violation(WorldReplayViolation::CheckContract));
        }
        let stage = match check.stage() {
            WorldMotionCheckStage::Admission => {
                world.visual_admission = Some(*check);
                ExecutionStage::IntentSafety
            }
            WorldMotionCheckStage::Command { .. } => {
                world.visual_command = Some(*check);
                ExecutionStage::CommandSafety
            }
            WorldMotionCheckStage::Verification => {
                world.visual_verification = Some(*check);
                ExecutionStage::Verification
            }
        };
        self.pending_visual_pair = None;
        if matches!(
            check.decision(),
            kinetra_core::VisualMotionCheckDecision::Denied(_)
        ) {
            world.invalidated = true;
            self.pending = Some(PendingTermination::WorldPrecondition(stage));
            self.pending_occurred_at = Some(check.checked_at());
            self.phase = ReplayPhase::TerminationPending;
        }
        Ok(())
    }
}
