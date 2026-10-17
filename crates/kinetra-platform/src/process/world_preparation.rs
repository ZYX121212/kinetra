//! Independent finite source preparation before consuming physical evidence.
use super::{WorldEvidenceExpectation, WorldEvidenceRejection};
use kinetra_core::{
    CalibrationAcceptance, CalibrationAcceptanceChange, ClockId, ClockKind, DeviceId,
    ExecutionEvent, ExecutionEventPayload as Payload, FrameId, IntentProposal, PermitUseLimit,
    Timestamp, WorldMotionIntent, WorldSceneRevision, WorldVisualPublication,
};
use kinetra_protocol::{CalibrationSourceArchive, VisualReplayTrustData, WorldSourceArchive};

/// Independently verified initial one-entity visual source and calibration prefix.
/// This qualified finite deployment requires exactly one visual frame and one
/// owner acceptance. It does not accept ongoing source updates or derive scope
/// from physical execution events. Authentication, raw/model replay and broader
/// source replay remain separate. No source validity is extended by construction.
#[derive(Debug, Clone, Copy)]
pub struct WorldPreparedEvidence {
    publication: WorldVisualPublication,
    calibration: CalibrationAcceptance,
    calibration_recorded_at: Timestamp,
    trust: VisualReplayTrustData,
    clock: ClockId,
    source_episode: kinetra_core::EpisodeId,
    source_execution: kinetra_core::ExecutionId,
    calibration_episode: kinetra_core::EpisodeId,
    calibration_execution: kinetra_core::ExecutionId,
}
impl WorldPreparedEvidence {
    /// Verifies separately decoded durable prefixes against launch configuration
    /// and the worker control clock established by the checked handshake.
    /// Checks original publication/entry/commit joins, source identity and clocks,
    /// complete initial scene, projection/profile, owner acceptance and recording
    /// availability. No physical event or peer-provided policy is consumed here.
    /// # Errors
    /// Rejects mixed generations, incomplete/substituted frames, late calibration
    /// recording, changed independent profile or identities shared by the sources.
    pub fn new<const S: usize, const C: usize>(
        trust: VisualReplayTrustData,
        clock: ClockId,
        source: &WorldSourceArchive<S>,
        calibration_source: &CalibrationSourceArchive<C>,
    ) -> Result<Self, WorldEvidenceRejection> {
        use WorldEvidenceRejection as E;
        if !source_scope(&trust, source, calibration_source) {
            return Err(E::Configuration);
        }
        let [publication_event, entry_event, commit_event] = source.events() else {
            return Err(E::Shape);
        };
        let [calibration_event] = calibration_source.events() else {
            return Err(E::Shape);
        };
        let Payload::WorldVisualPublicationBound { publication } = publication_event.payload()
        else {
            return Err(E::Shape);
        };
        let Payload::WorldFrameEntity { entry } = entry_event.payload() else {
            return Err(E::Shape);
        };
        let Payload::WorldFrameCommitted { frame } = commit_event.payload() else {
            return Err(E::Shape);
        };
        let Payload::CalibrationAcceptanceRecorded { acceptance } = calibration_event.payload()
        else {
            return Err(E::Shape);
        };
        if [
            publication_event,
            entry_event,
            commit_event,
            calibration_event,
        ]
        .into_iter()
        .any(|event| !source_time(event, clock))
            || publication_event.recorded_at() != publication.published_at()
            || publication.input().execution_id() != source.execution_id()
            || publication
                .projection()
                .preparation()
                .image()
                .reference()
                .runtime_generation()
                != trust.generation
            || publication.validate_profile(&trust.visual).is_err()
            || publication.selection().record().confidence().get() < trust.minimum_confidence.get()
            || publication.projection().calibration().spec().target_frame != trust.control_frame
        {
            return Err(E::Semantic);
        }
        if entry.frame() != frame
            || entry.index() != 0
            || frame.entity_count() != 1
            || frame.previous_revision() != WorldSceneRevision::FIRST
            || frame.revision() != publication.selection().scene_revision()
            || frame.published_at() != publication.published_at()
            || entry.record() != publication.selection().record()
            || frame.commit_id() != commit_event.event_id()
            || entry_event
                .recorded_at()
                .checked_duration_since(publication.published_at())
                .is_err()
            || commit_event
                .recorded_at()
                .checked_duration_since(entry_event.recorded_at())
                .is_err()
        {
            return Err(E::Semantic);
        }
        if acceptance.owner() != trust.owner
            || acceptance.revision().get() != 1
            || acceptance.change()
                != CalibrationAcceptanceChange::Accepted(trust.visual.calibration)
            || acceptance.change()
                != CalibrationAcceptanceChange::Accepted(publication.projection().calibration())
            || calibration_source
                .history()
                .at(publication.published_at())
                .ok()
                .flatten()
                != Some(&acceptance)
            || calibration_event
                .recorded_at()
                .checked_duration_since(acceptance.accepted_at())
                .is_err()
            || publication
                .published_at()
                .checked_duration_since(calibration_event.recorded_at())
                .is_err()
        {
            return Err(E::Admission);
        }
        Ok(Self {
            publication,
            calibration: acceptance,
            calibration_recorded_at: calibration_event.recorded_at(),
            trust,
            clock,
            source_episode: source.episode_id(),
            source_execution: source.execution_id(),
            calibration_episode: calibration_source.episode_id(),
            calibration_execution: calibration_source.execution_id(),
        })
    }
    /// Validates the reviewed simulation launch transformation before trusting
    /// preparation metadata: fresh generation, the same model/geometry/limits,
    /// exactly one calibration revision, checked control clock and 60s validity.
    /// Only the calibration observation instant comes from prepared metadata;
    /// every static field and duration is anchored to the independent template.
    /// # Errors
    /// Rejects template-generation reuse, changed static policy, wrong clock or
    /// rewritten calibration revision/window before checking the source prefixes.
    pub fn from_simulation_launch<const S: usize, const C: usize>(
        template: VisualReplayTrustData,
        prepared: VisualReplayTrustData,
        clock: ClockId,
        generation: kinetra_core::RuntimeGenerationId,
        source: &WorldSourceArchive<S>,
        calibration_source: &CalibrationSourceArchive<C>,
    ) -> Result<Self, WorldEvidenceRejection> {
        use WorldEvidenceRejection as E;
        if generation == template.generation {
            return Err(E::Configuration);
        }
        let actual = prepared.visual.calibration.spec();
        let mut wanted = template.visual.calibration.spec();
        wanted.version = wanted
            .version
            .checked_next()
            .map_err(|_| E::Configuration)?;
        wanted.observed_at = actual.observed_at;
        wanted.valid_until = actual
            .observed_at
            .checked_add(std::time::Duration::from_secs(60))
            .map_err(|_| E::Configuration)?;
        if actual.observed_at.domain().kind() != ClockKind::Monotonic
            || actual.observed_at.domain().id() != clock
            || actual != wanted
        {
            return Err(E::Configuration);
        }
        let mut expected = template;
        expected.generation = generation;
        expected.visual.calibration =
            kinetra_core::PlanarImageCalibration::new(wanted).map_err(|_| E::Configuration)?;
        if expected != prepared {
            return Err(E::Configuration);
        }
        Self::new(expected, clock, source, calibration_source)
    }
    /// Returns the unchanged, independently checked publication selection.
    #[must_use]
    pub const fn publication(&self) -> WorldVisualPublication {
        self.publication
    }

    /// Joins the independently established typed call to the prepared source.
    /// The proposal and device policy must come from trusted call composition,
    /// never unchecked consuming events. The returned expectation is read-only
    /// evidence policy, not permission to move a device.
    /// # Errors
    /// Rejects wrong selection, source execution reuse, expired invocation,
    /// unavailable calibration or inconsistent independently configured limits.
    pub fn bind(
        &self,
        proposal: IntentProposal<WorldMotionIntent>,
        device: DeviceId,
        body_frame: FrameId,
        permit_use_limit: PermitUseLimit,
    ) -> Result<WorldEvidenceExpectation, WorldEvidenceRejection> {
        let expected = WorldEvidenceExpectation {
            proposal,
            publication: self.publication,
            calibration: self.calibration,
            calibration_recorded_at: self.calibration_recorded_at,
            trust: self.trust,
            device,
            body_frame,
            clock: self.clock,
            permit_use_limit,
        };
        if !super::configured(&expected)
            || [self.source_execution, self.calibration_execution]
                .contains(&proposal.execution_id())
            || proposal
                .invoked_at()
                .checked_duration_since(self.publication.published_at())
                .is_err()
            || self
                .publication
                .selection()
                .record()
                .is_stale_at(proposal.invoked_at())
                .ok()
                != Some(false)
        {
            return Err(WorldEvidenceRejection::Configuration);
        }
        Ok(expected)
    }
    /// Rejects a physical Episode that aliases either independent source Episode.
    /// # Errors
    /// Returns an identity rejection without consuming any physical events.
    pub fn validate_consuming_episode(
        &self,
        episode: kinetra_core::EpisodeId,
    ) -> Result<(), WorldEvidenceRejection> {
        if episode.as_u128() == 0
            || [self.source_episode, self.calibration_episode].contains(&episode)
        {
            return Err(WorldEvidenceRejection::Configuration);
        }
        Ok(())
    }
}
fn source_time(event: &ExecutionEvent, clock: ClockId) -> bool {
    [event.recorded_at(), event.evidence_at()]
        .into_iter()
        .all(|at| at.domain().kind() == ClockKind::Monotonic && at.domain().id() == clock)
        && event
            .recorded_at()
            .checked_duration_since(event.evidence_at())
            .is_ok()
}

fn source_scope<const S: usize, const C: usize>(
    trust: &VisualReplayTrustData,
    source: &WorldSourceArchive<S>,
    calibration: &CalibrationSourceArchive<C>,
) -> bool {
    source.runtime_id() == trust.runtime
        && source.generation() == trust.generation
        && calibration.runtime_id() == trust.runtime
        && calibration.generation() == trust.generation
        && source.episode_id() != calibration.episode_id()
        && source.execution_id() != calibration.execution_id()
}

#[path = "world_call.rs"]
mod call;
pub use call::WorldSessionCallExpectation;
