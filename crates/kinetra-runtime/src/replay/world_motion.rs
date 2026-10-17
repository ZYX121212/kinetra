//! World selection/check/command joins within the existing causal replay machine.

use kinetra_core::{
    ActionId, ExecutionEvent, ExecutionEventPayload as Payload, ExecutionFailureReason,
    ExecutionId, ExecutionStage, ExecutionTermination, IntentProposal, MotionAction,
    MotionObservation, PlanarPose, Timestamp, VerificationConclusion, VerificationEvidence,
    WorldMotionCheck, WorldMotionCheckDecision, WorldMotionCheckStage, WorldMotionIntent,
};

use super::{
    CausalReplay, PendingTermination, ReplayError, ReplayMachine, ReplayPhase, ReplayStreamEnd,
    ReplaySummary,
};
use crate::{EventLoss, MotionVerifier, WorldMotionProfile};

/// Compiled maximum events inspected by a standalone World catalog replay.
pub const MAX_WORLD_CATALOG_REPLAY_EVENTS: usize = 4096;

/// Failure to reconstruct complete atomic World frames from a bounded stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldCatalogReplayError {
    /// Capacity is zero/above the frame bound or the stream exceeds its event horizon.
    Bound,
    /// Empty stream, mixed episode/execution, zero or repeated event identity.
    Identity,
    /// Global sequence is not contiguous from zero.
    Sequence,
    /// Recording/publication clocks or ordering are incoherent.
    Time(kinetra_core::TimeError),
    /// A frame entry or commit does not match its boundary, count or ordinal.
    Frame,
    /// The stream ends without the last frame's commit.
    IncompleteFrame,
    /// This source stream contains an unsupported non-frame event.
    UnexpectedEvent,
    /// Reconstructed entity ownership/version/frame/capacity validation failed.
    Catalog(crate::WorldEntityCatalogError),
}
impl std::fmt::Display for WorldCatalogReplayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invalid World catalog replay: {self:?}")
    }
}
impl std::error::Error for WorldCatalogReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Catalog(error) => Some(error),
            _ => None,
        }
    }
}

/// Reconstructed catalog and counts from complete atomic source publications.
/// This is consistency evidence, not publisher authenticity or physical success.
#[derive(Debug)]
pub struct WorldCatalogReplay<const CAPACITY: usize> {
    catalog: crate::WorldEntityCatalog<CAPACITY>,
    frames_committed: usize,
    invalidations_applied: usize,
    events_replayed: usize,
}
impl<const CAPACITY: usize> WorldCatalogReplay<CAPACITY> {
    /// Returns the bounded reconstructed current catalog with unmodified records.
    #[must_use]
    pub const fn catalog(&self) -> &crate::WorldEntityCatalog<CAPACITY> {
        &self.catalog
    }
    /// Returns the number of fully committed frames.
    #[must_use]
    pub const fn frames_committed(&self) -> usize {
        self.frames_committed
    }
    /// Returns explicit atomic entity invalidations, separate from frame commits.
    #[must_use]
    pub const fn invalidations_applied(&self) -> usize {
        self.invalidations_applied
    }
    fn accept_invalidation(
        &mut self,
        invalidation: &kinetra_core::WorldEntityInvalidation,
        pending: bool,
        last_publication: Option<Timestamp>,
    ) -> Result<(), WorldCatalogReplayError> {
        if pending {
            return Err(WorldCatalogReplayError::Frame);
        }
        if let Some(prior) = last_publication {
            invalidation
                .invalidated_at()
                .checked_duration_since(prior)
                .map_err(WorldCatalogReplayError::Time)?;
        }
        self.catalog
            .replay_invalidation(invalidation)
            .map_err(WorldCatalogReplayError::Catalog)?;
        self.invalidations_applied += 1;
        Ok(())
    }

    /// Returns the exact number of inspected source events.
    #[must_use]
    pub const fn events_replayed(&self) -> usize {
        self.events_replayed
    }
}

impl CausalReplay {
    /// Reconstructs a bounded catalog from full entries and explicit frame commits.
    ///
    /// Starts at an empty scene; frames are incremental, never implicit deletion.
    /// A partial frame is never committed. Exact metadata/ordinals, same acquisition
    /// instant, source ownership, increasing versions and contiguous scene revisions
    /// are rechecked independently. All source IDs/sequences/recording times must be
    /// coherent. This offline operation preallocates bounded scratch storage and
    /// never opens a device, authenticates a model or claims physical completion.
    ///
    /// # Errors
    /// Rejects lossy, oversized, partial, mixed, reordered or substituted frame history.
    pub fn replay_world_catalog<'a, const CAPACITY: usize, I>(
        events: I,
        loss: Option<EventLoss>,
    ) -> Result<WorldCatalogReplay<CAPACITY>, WorldCatalogReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        use WorldCatalogReplayError as E;
        validate_source_capacity::<CAPACITY>(loss)?;
        let mut result = WorldCatalogReplay {
            catalog: crate::WorldEntityCatalog::new().map_err(E::Catalog)?,
            frames_committed: 0,
            invalidations_applied: 0,
            events_replayed: 0,
        };
        let mut pending = Vec::with_capacity(CAPACITY);
        let mut boundary = None;
        let mut visual_publication: Option<kinetra_core::WorldVisualPublication> = None;
        let mut identity = None;
        let mut last_time = None;
        let mut last_publication = None;
        let mut ids = std::collections::HashSet::with_capacity(MAX_WORLD_CATALOG_REPLAY_EVENTS);
        for event in events {
            if result.events_replayed == MAX_WORLD_CATALOG_REPLAY_EVENTS {
                return Err(E::Bound);
            }
            validate_source_event(
                event,
                result.events_replayed,
                &mut identity,
                &mut last_time,
                &mut ids,
            )?;
            match event.payload() {
                Payload::WorldVisualPublicationBound { publication } => {
                    super::world_projection::validate_visual_witness(
                        boundary.is_some() || visual_publication.is_some(),
                        event,
                        &publication,
                    )?;
                    visual_publication = Some(publication);
                }
                Payload::WorldEntityInvalidated { invalidation } => {
                    result.accept_invalidation(
                        &invalidation,
                        boundary.is_some() || visual_publication.is_some(),
                        last_publication,
                    )?;
                    last_publication = Some(invalidation.invalidated_at());
                }
                Payload::WorldFrameEntity { entry } => {
                    super::world_projection::validate_visual_entry(
                        visual_publication.as_ref(),
                        &entry,
                    )?;
                    let frame = entry.frame();
                    if boundary.is_none() {
                        if let Some(prior) = last_publication {
                            frame
                                .published_at()
                                .checked_duration_since(prior)
                                .map_err(E::Time)?;
                        }

                        if frame.previous_revision() != result.catalog.scene_revision()
                            || entry.index() != 0
                            || frame.entity_count() as usize > CAPACITY
                        {
                            return Err(E::Frame);
                        }
                        boundary = Some(frame);
                    }
                    if boundary != Some(frame) || entry.index() as usize != pending.len() {
                        return Err(E::Frame);
                    }
                    pending.push(entry.record());
                }
                Payload::WorldFrameCommitted { frame } => {
                    if boundary != Some(frame)
                        || pending.len() != frame.entity_count() as usize
                        || frame.commit_id() != event.event_id()
                    {
                        return Err(E::Frame);
                    }
                    let revision = result.catalog.replay_frame(&pending).map_err(E::Catalog)?;
                    if revision != frame.revision() {
                        return Err(E::Frame);
                    }
                    result.frames_committed += 1;
                    last_publication = Some(frame.published_at());
                    pending.clear();
                    boundary = None;
                    visual_publication = None;
                }
                _ => return Err(E::UnexpectedEvent),
            }
            result.events_replayed += 1;
        }
        validate_source_end(
            identity.is_none(),
            boundary.is_some() || visual_publication.is_some(),
        )?;
        Ok(result)
    }
}

/// Bounded immutable source prefix with the producer's actual event count.
/// The count must come from the producer, not a possibly truncated slice.
#[derive(Debug, Clone, Copy)]
pub struct WorldSourceHistory<'a> {
    events: &'a [ExecutionEvent],
}

/// Contradiction between a complete source catalog history and World execution.
#[derive(Debug)]
pub enum WorldHistoryReplayError {
    /// Source or execution exceeds the compiled event horizon or is empty.
    Bound,
    /// Retained source event count differs from the producer's reported count.
    SourceCount,
    /// Source frame history is malformed or incomplete.
    Source(WorldCatalogReplayError),
    /// Ordinary World execution causality or physical outcome is invalid.
    Execution(ReplayError),
    /// A model publication references another source execution.
    SourceIdentity,
    /// Selected entity/scene or publication instant differs from source history.
    Selection,
    /// A World check's claimed current projection differs from the actual source scene.
    Projection,
    /// Relevant execution/source instants use incompatible or regressing clocks.
    Time(kinetra_core::TimeError),
}
impl std::fmt::Display for WorldHistoryReplayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invalid source-linked World replay: {self:?}")
    }
}
impl std::error::Error for WorldHistoryReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(error) => Some(error),
            Self::Execution(error) => Some(error),
            Self::Time(error) => Some(error),
            _ => None,
        }
    }
}
impl<'a> WorldSourceHistory<'a> {
    /// Binds a non-lossy source prefix to its actual producer count.
    ///
    /// Complete frame causality is checked by linked replay. A prefix ending in
    /// complete commits may be used; this does not assert a physical task terminal,
    /// authenticate a source, or certify that the producer reported an honest count.
    ///
    /// # Errors
    /// Rejects empty/oversized/lossy prefixes and a mismatched producer count.
    pub fn new(
        events: &'a [ExecutionEvent],
        source_event_count: u64,
        loss: Option<EventLoss>,
    ) -> Result<Self, WorldHistoryReplayError> {
        if events.is_empty() || events.len() > MAX_WORLD_CATALOG_REPLAY_EVENTS {
            return Err(WorldHistoryReplayError::Bound);
        }
        if source_event_count != events.len() as u64 {
            return Err(WorldHistoryReplayError::SourceCount);
        }
        if loss.is_some() {
            return Err(WorldHistoryReplayError::Source(
                WorldCatalogReplayError::Bound,
            ));
        }
        Ok(Self { events })
    }
}

/// Failure to join independent calibration acceptance to visual motion evidence.
#[derive(Debug)]
pub enum CalibrationHistoryReplayError {
    /// Empty, oversized, lossy or count-mismatched source history.
    Bound,
    /// Zero/repeated event identity or mixed source episode/execution.
    Identity,
    /// Source sequence is not contiguous from zero or contains another payload.
    Sequence,
    /// Source clocks, recording order or decision-time availability are invalid.
    Time(kinetra_core::TimeError),
    /// Trusted owner or acceptance progression violates the domain contract.
    History(kinetra_core::CalibrationHistoryError),
    /// No independently recorded acceptance exists at the required instant.
    MissingAcceptance,
    /// Claimed current calibration or bound publication disagrees with history.
    Projection,
    /// Independent visual interpretation configuration is required.
    MissingProfile,
    /// World source causality or physical motion replay failed.
    World(WorldHistoryReplayError),
}
impl std::fmt::Display for CalibrationHistoryReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid calibration-linked motion replay: {self:?}")
    }
}
impl std::error::Error for CalibrationHistoryReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::History(error) => Some(error),
            Self::World(error) => Some(error),
            _ => None,
        }
    }
}

/// Validated bounded calibration source, configured against an independent owner.
///
/// Construction and replay are offline bounded work, with no I/O or device access.
/// Producer counts detect inconsistency, not authentication or malicious resealing.
/// Outer archive runtime/generation identity must be joined by the composition layer.
#[derive(Debug)]
pub struct CalibrationSourceHistory<'a> {
    events: &'a [ExecutionEvent],
    history: kinetra_core::CalibrationAcceptanceHistory<64>,
}
impl<'a> CalibrationSourceHistory<'a> {
    /// Validates all source records before making any history available to replay.
    /// # Errors
    /// Rejects loss/count/bounds, identity/sequence/time and owner/domain violations.
    pub fn new(
        events: &'a [ExecutionEvent],
        producer_count: u64,
        loss: Option<EventLoss>,
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, CalibrationHistoryReplayError> {
        use CalibrationHistoryReplayError as E;
        if events.is_empty()
            || events.len() > kinetra_core::MAX_CALIBRATION_HISTORY
            || producer_count != events.len() as u64
            || loss.is_some()
        {
            return Err(E::Bound);
        }
        let mut history =
            kinetra_core::CalibrationAcceptanceHistory::new(owner).map_err(E::History)?;
        let first = &events[0];
        if first.episode_id().as_u128() == 0 || first.execution_id().as_u128() == 0 {
            return Err(E::Identity);
        }
        for (index, event) in events.iter().enumerate() {
            if event.event_id().as_u128() == 0
                || event.episode_id() != first.episode_id()
                || event.execution_id() != first.execution_id()
                || events[..index]
                    .iter()
                    .any(|old| old.event_id_ref() == event.event_id_ref())
            {
                return Err(E::Identity);
            }
            if event.sequence().get() != index as u64 {
                return Err(E::Sequence);
            }
            if index > 0 {
                event
                    .recorded_at()
                    .checked_duration_since(events[index - 1].recorded_at())
                    .map_err(E::Time)?;
            }
            let Payload::CalibrationAcceptanceRecorded { acceptance } = event.payload() else {
                return Err(E::Sequence);
            };
            event
                .recorded_at()
                .checked_duration_since(acceptance.accepted_at())
                .map_err(E::Time)?;
            history.push(acceptance).map_err(E::History)?;
        }
        Ok(Self { events, history })
    }

    fn calibration_at(
        &self,
        at: Timestamp,
    ) -> Result<Option<kinetra_core::PlanarImageCalibration>, CalibrationHistoryReplayError> {
        use CalibrationHistoryReplayError as E;
        let entry = self
            .history
            .at(at)
            .map_err(E::History)?
            .ok_or(E::MissingAcceptance)?;
        let event = self
            .events
            .iter()
            .find(|event| {
                matches!(event.payload(),
            Payload::CalibrationAcceptanceRecorded { acceptance } if acceptance == *entry)
            })
            .ok_or(E::MissingAcceptance)?;
        at.checked_duration_since(event.recorded_at())
            .map_err(E::Time)?;
        Ok(match entry.change() {
            kinetra_core::CalibrationAcceptanceChange::Accepted(calibration) => Some(calibration),
            kinetra_core::CalibrationAcceptanceChange::Invalidated(_) => None,
        })
    }
}

impl CausalReplay {
    /// Joins physical outcome, independent World frames and owner calibration history.
    ///
    /// Every bound visual publication and visual decision must match acceptance
    /// already recorded at its original instant. Explicit withdrawal supports a
    /// denied decision; missing history cannot establish even a claimed absence.
    /// Future transitions never rewrite past decisions. No freshness is renewed.
    /// This is offline replay, not authentication or a physical safety certificate.
    /// # Errors
    /// Rejects missing visual configuration, malformed World/physical causality,
    /// absent/late calibration evidence and substituted current claims.
    pub fn replay_world_with_visual_sources<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        world: WorldSourceHistory<'_>,
        calibration: &CalibrationSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<ReplaySummary, CalibrationHistoryReplayError> {
        use CalibrationHistoryReplayError as E;
        if config.visual_profile.is_none() {
            return Err(E::MissingProfile);
        }
        let summary =
            Self::replay_world_with_source::<CAPACITY>(execution_id, events, loss, world, config)
                .map_err(E::World)?;
        for event in events
            .iter()
            .filter(|event| event.execution_id() == execution_id)
        {
            let (at, claimed) = match event.payload() {
                Payload::WorldVisualPublicationBound { publication } => (
                    publication.published_at(),
                    Some(publication.projection().calibration()),
                ),
                Payload::VisualMotionChecked { check, .. } => (check.checked_at(), check.current()),
                _ => continue,
            };
            if calibration.calibration_at(at)? != claimed {
                return Err(E::Projection);
            }
        }
        Ok(summary)
    }
}

// Only constructed after the entire immutable source slice has passed catalog replay.
// This second bounded pass applies complete commits as their publication instants
// become visible, without cloning/reconstructing a full scene for every World check.
struct WorldSourceCursor<'a, const CAPACITY: usize> {
    events: &'a [ExecutionEvent],
    offset: usize,
    catalog: crate::WorldEntityCatalog<CAPACITY>,
    pending: Vec<kinetra_core::WorldEntityRecord>,
    queried_at: Option<Timestamp>,
    last_commit: Option<kinetra_core::WorldFrameMetadata>,
}
impl<'a, const CAPACITY: usize> WorldSourceCursor<'a, CAPACITY> {
    fn new(events: &'a [ExecutionEvent]) -> Result<Self, WorldHistoryReplayError> {
        Ok(Self {
            events,
            offset: 0,
            catalog: crate::WorldEntityCatalog::new().map_err(|error| {
                WorldHistoryReplayError::Source(WorldCatalogReplayError::Catalog(error))
            })?,
            pending: Vec::with_capacity(CAPACITY),
            queried_at: None,
            last_commit: None,
        })
    }
    fn advance(&mut self, at: Timestamp) -> Result<(), WorldHistoryReplayError> {
        use WorldHistoryReplayError as E;
        if let Some(previous) = self.queried_at {
            at.checked_duration_since(previous).map_err(E::Time)?;
        }
        while let Some(event) = self.events.get(self.offset) {
            match at.checked_duration_since(event.evidence_at()) {
                Ok(_) => {}
                Err(kinetra_core::TimeError::BeforeStart { .. }) => break,
                Err(error) => return Err(E::Time(error)),
            }
            match event.payload() {
                Payload::WorldVisualPublicationBound { .. } => {} // Whole immutable source was already validated.
                Payload::WorldEntityInvalidated { invalidation } => {
                    self.catalog
                        .replay_invalidation(&invalidation)
                        .map_err(|error| E::Source(WorldCatalogReplayError::Catalog(error)))?;
                    self.last_commit = None;
                }
                Payload::WorldFrameEntity { entry } => self.pending.push(entry.record()),
                Payload::WorldFrameCommitted { frame } => {
                    self.catalog
                        .replay_frame(&self.pending)
                        .map_err(|error| E::Source(WorldCatalogReplayError::Catalog(error)))?;
                    self.last_commit = Some(frame);
                    self.pending.clear();
                }
                _ => return Err(E::Source(WorldCatalogReplayError::UnexpectedEvent)),
            }
            self.offset += 1;
        }
        self.queried_at = Some(at);
        Ok(())
    }
    fn selection_matches(&self, selection: kinetra_core::WorldEntitySelection) -> bool {
        self.catalog.scene_revision() == selection.scene_revision()
            && self.catalog.get(selection.record().entity_id()) == Some(selection.record())
    }
}

impl CausalReplay {
    /// Joins every World selection and check with independently recorded source frames.
    ///
    /// This verifies World history only. Independent owner calibration requires
    /// [`Self::replay_world_with_visual_sources`]; visual snapshots alone do not
    /// establish that acceptance history.
    ///
    /// The source must be the accepted owner-local catalog history used for these
    /// projections. An upstream producer stream with unrecorded delivery/consumption
    /// delay is insufficient. Full bounded histories are validated first. A second
    /// source pass applies commits published at or before each decision instant;
    /// equality is inclusive, with no cross-stream event order inferred at equal
    /// timestamps. This conservative convention does not reconstruct unrecorded
    /// ordering between independent actors at one identical instant. Future frames
    /// cannot influence an earlier check, and partial
    /// frames never become visible. Model publication preserves its original source
    /// execution identity and exact source commit/publication instant. Proposal
    /// selection is checked at invocation time; later
    /// invalidation is checked against the actual scene at each admission, command
    /// and final-verification boundary, including exact absence and geometry.
    ///
    /// This offline join uses bounded preallocated scratch state, performs no AI,
    /// device or transport call, and proves consistency rather than authenticity,
    /// unrecorded completeness, certified safety or native perception.
    ///
    /// # Errors
    /// Rejects malformed/lossy/bounded-out histories, unrelated source identities,
    /// source-substituted selections/projections and invalid physical causality.
    pub fn replay_world_with_source<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        source: WorldSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<ReplaySummary, WorldHistoryReplayError> {
        use WorldHistoryReplayError as E;
        if events.is_empty() || events.len() > MAX_WORLD_CATALOG_REPLAY_EVENTS {
            return Err(E::Bound);
        }
        if let Some(profile) = config.visual_profile {
            Self::replay_visual_world_source_catalog::<CAPACITY>(source.events, None, &profile)
                .map_err(|error| match error {
                    super::world_projection::VisualWorldReplayError::Source(error) => {
                        E::Source(error)
                    }
                    _ => E::Projection,
                })?;
        } else {
            Self::replay_world_catalog::<CAPACITY, _>(source.events.iter(), None)
                .map_err(E::Source)?;
        }
        let summary =
            Self::replay_world(execution_id, events.iter(), loss, config).map_err(E::Execution)?;
        let mut cursor = WorldSourceCursor::<CAPACITY>::new(source.events)?;
        for event in events
            .iter()
            .filter(|event| event.execution_id() == execution_id)
        {
            match event.payload() {
                Payload::WorldModelPublicationBound { publication } => {
                    if publication.input().execution_id() != source.events[0].execution_id() {
                        return Err(E::SourceIdentity);
                    }
                    cursor.advance(publication.published_at())?;
                    if !cursor.selection_matches(publication.selection())
                        || cursor
                            .last_commit
                            .is_none_or(|frame| frame.published_at() != publication.published_at())
                    {
                        return Err(E::Selection);
                    }
                }
                Payload::WorldVisualPublicationBound { publication } => {
                    if publication.input().execution_id() != source.events[0].execution_id()
                        || !source.events.iter().any(|e| matches!(e.payload(), Payload::WorldVisualPublicationBound { publication: original } if original == publication)) {
                        return Err(E::SourceIdentity);
                    }
                    cursor.advance(publication.published_at())?;
                    if !cursor.selection_matches(publication.selection())
                        || cursor
                            .last_commit
                            .is_none_or(|f| f.published_at() != publication.published_at())
                    {
                        return Err(E::Selection);
                    }
                }
                Payload::WorldIntentProposed { proposal } => {
                    cursor.advance(proposal.invoked_at())?;
                    if !cursor.selection_matches(proposal.intent().selection()) {
                        return Err(E::Selection);
                    }
                }
                Payload::WorldMotionChecked { check, .. } => {
                    cursor.advance(check.checked_at())?;
                    let actual = crate::WorldMotionProjection::from_catalog(
                        &cursor.catalog,
                        check.intent().selection().record().entity_id(),
                    );
                    if check.current_revision() != actual.scene_revision()
                        || check.current_entity() != actual.entity()
                    {
                        return Err(E::Projection);
                    }
                }
                _ => {}
            }
        }
        Ok(summary)
    }
}

/// Independently supplied trusted World profile and measured outcome limits.
///
/// Never construct this from the profile or verification flags in an untrusted
/// Episode: replay compares their evidence against these configured limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldReplayConfig {
    profile: WorldMotionProfile,
    verifier: MotionVerifier,
    require_publication: bool,
    pub(super) visual_profile: Option<kinetra_core::VisualPublicationProfile>,
}

impl WorldReplayConfig {
    pub(crate) const fn requires_visual_calibration(self) -> bool {
        self.visual_profile.is_some()
    }

    /// Requires complete model publication provenance before the selected proposal.
    /// The requirement comes from trusted replay configuration, never the archive.
    #[must_use]
    pub const fn with_model_publication(mut self) -> Self {
        self.require_publication = true;
        self
    }
    /// Requires visual provenance and calibration checks against trusted limits.
    /// The profile must come from trusted configuration outside the archive.
    #[must_use]
    pub const fn with_visual_publication(
        mut self,
        profile: kinetra_core::VisualPublicationProfile,
    ) -> Self {
        self.require_publication = true;
        self.visual_profile = Some(profile);
        self
    }
    /// Creates a World replay contract without granting execution authority.
    #[must_use]
    pub const fn new(profile: WorldMotionProfile, verifier: MotionVerifier) -> Self {
        Self {
            profile,
            verifier,
            require_publication: false,
            visual_profile: None,
        }
    }
}

/// World-specific contradiction in an Episode's execution evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldReplayViolation {
    /// World replay was attempted without independently trusted limits.
    MissingConfiguration,
    /// Required publication is absent, duplicated, late or differs from selection.
    PublicationContract,
    /// A configured World stream has no World proposal or mixes intent domains.
    MissingProposal,
    /// Proposal extended entity/capability validity or violated its selected profile.
    ProposalContract,
    /// A check substituted the selected intent or configured frame/threshold.
    CheckContract,
    /// A boundary lacks an allowed check or has a duplicate/unconsumed check.
    MissingOrDuplicateCheck,
    /// A prepared target/action does not join selection and consumed permit.
    CommandContract,
    /// A command's World selection expired before preparation or dispatch.
    SelectionExpired,
    /// Previously invalidated motion attempted to move or claim task success.
    Invalidated,
    /// Measured feedback, stop settlement or verification contradicts the outcome.
    OutcomeContract,
    /// World evidence appeared at an unsupported causal phase.
    PhaseContract,
}

impl CausalReplay {
    /// Validates World evidence with the ordinary authority/safety/permit machine.
    ///
    /// Complete checks retain exact entity geometry, revision and provenance;
    /// each movement consumes its own matching check before a recorded dispatch.
    /// Outcomes are recomputed from actual ACK and measured motion. Stop remains
    /// independent of World freshness. A denied check is sticky and requires
    /// explicit failure settlement rather than subsequent task success.
    ///
    /// Like [`Self::replay`], a valid prefix returns its actual phase; only
    /// `Completed` or `Terminal` represents recorded outcome evidence. This does
    /// not authenticate the publisher or establish unrecorded scene history.
    ///
    /// # Errors
    /// Rejects missing trusted configuration/proposal, substituted or stale
    /// selection/command evidence, false outcomes and ordinary causal violations.
    pub fn replay_world<'a, I>(
        execution_id: ExecutionId,
        events: I,
        loss: Option<EventLoss>,
        config: WorldReplayConfig,
    ) -> Result<ReplaySummary, ReplayError>
    where
        I: IntoIterator<Item = &'a ExecutionEvent>,
    {
        Self::replay_with_stream_end(
            execution_id,
            events,
            loss,
            ReplayStreamEnd::Complete,
            None,
            None,
            Some(&config),
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct WorldReplayState {
    pub(super) proposal: IntentProposal<WorldMotionIntent>,
    admission: Option<WorldMotionCheck>,
    command_check: Option<WorldMotionCheck>,
    verification_check: Option<WorldMotionCheck>,
    pub(super) visual_admission: Option<kinetra_core::VisualMotionCheck>,
    pub(super) visual_command: Option<kinetra_core::VisualMotionCheck>,
    pub(super) visual_verification: Option<kinetra_core::VisualMotionCheck>,
    prepared: Option<(ActionId, MotionAction, Timestamp)>,
    observation: Option<MotionObservation>,
    dispatched: bool,
    pub(super) invalidated: bool,
}

fn violation(reason: WorldReplayViolation) -> ReplayError {
    ReplayError::WorldEvidence(reason)
}

fn before_expiry(at: Timestamp, until: Timestamp) -> Result<(), ReplayError> {
    if !until
        .checked_duration_since(at)
        .is_ok_and(|remaining| !remaining.is_zero())
    {
        return Err(violation(WorldReplayViolation::SelectionExpired));
    }
    Ok(())
}

impl WorldReplayState {
    fn require_fresh(self, at: Timestamp) -> Result<(), ReplayError> {
        at.checked_duration_since(self.proposal.proposed_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        before_expiry(at, self.proposal.deadline())?;
        before_expiry(
            at,
            self.proposal.intent().selection().record().valid_until(),
        )
    }
}

impl ReplayMachine {
    pub(super) fn apply_world_admission_deadline(
        &mut self,
        stage: ExecutionStage,
        deadline: Timestamp,
        detected: Timestamp,
    ) -> Result<bool, ReplayError> {
        if stage != ExecutionStage::Permit
            || self.phase != ReplayPhase::IntentPermitted
            || self.permit.is_some()
            || self.world_task_deadline() != Some(deadline)
        {
            return Ok(false);
        }
        detected
            .checked_duration_since(deadline)
            .map_err(ReplayError::InvalidEvidenceTime)?;
        self.pending = Some(PendingTermination::DeadlineExceeded(stage));
        self.pending_occurred_at = Some(detected);
        self.phase = ReplayPhase::TerminationPending;
        Ok(true)
    }
    pub(super) fn world_task_deadline(&self) -> Option<Timestamp> {
        self.world.map(|world| world.proposal.deadline())
    }

    pub(super) fn apply_world_evidence(&mut self, payload: &Payload) -> Result<bool, ReplayError> {
        if self.pending_visual_pair.is_some()
            && !matches!(payload, Payload::VisualMotionChecked { .. })
        {
            return Err(violation(WorldReplayViolation::MissingOrDuplicateCheck));
        }
        match payload {
            Payload::WorldModelPublicationBound { publication } => {
                if self.world_config.is_none()
                    || self.phase != ReplayPhase::Start
                    || self.world_publication.is_some()
                    || self.world_visual_publication.is_some()
                    || self
                        .world_config
                        .is_some_and(|c| c.visual_profile.is_some())
                {
                    return Err(violation(WorldReplayViolation::PublicationContract));
                }
                self.world_publication = Some(*publication);
                return Ok(true);
            }
            Payload::WorldVisualPublicationBound { publication } => {
                self.accept_visual_publication(publication)?;
                return Ok(true);
            }
            Payload::VisualMotionChecked { intent_id, check } => {
                self.accept_visual_check(*intent_id, check)?;
                return Ok(true);
            }
            Payload::WorldIntentProposed { proposal } => {
                self.accept_world_proposal(proposal)?;
                return Ok(true);
            }
            Payload::WorldMotionChecked { intent_id, check } => {
                self.accept_world_check(*intent_id, check)?;
                if self.world_visual_publication.is_some() {
                    self.pending_visual_pair = Some(*check);
                }
                return Ok(true);
            }
            Payload::WorldCommandPrepared {
                intent_id,
                action_id,
                target,
                action,
                prepared_at,
            } => {
                self.accept_world_command(*intent_id, *action_id, *target, *action, *prepared_at)?;
                return Ok(true);
            }
            Payload::FallbackStarted {
                trigger: kinetra_core::FallbackTrigger::WorldPrecondition,
                ..
            } if self.world.is_none() => {
                return Err(violation(WorldReplayViolation::MissingProposal));
            }
            Payload::Terminal { receipt }
                if self.world.is_none()
                    && matches!(
                        receipt.termination(),
                        ExecutionTermination::Failed {
                            reason: ExecutionFailureReason::WorldPreconditionFailed,
                            ..
                        }
                    ) =>
            {
                return Err(violation(WorldReplayViolation::MissingProposal));
            }
            _ => {}
        }
        self.validate_world_boundary(payload)?;
        self.validate_world_outcome_event(payload)?;
        Ok(false)
    }

    fn validate_world_boundary(&mut self, payload: &Payload) -> Result<(), ReplayError> {
        let Some(world) = self.world else {
            return Ok(());
        };
        match payload {
            Payload::Requested { requested_at, .. } => {
                if world.invalidated {
                    return Err(violation(WorldReplayViolation::Invalidated));
                }
                world.require_fresh(*requested_at)?;
            }
            Payload::PermitIssued { validity, .. } => {
                let check = world
                    .admission
                    .ok_or_else(|| violation(WorldReplayViolation::MissingOrDuplicateCheck))?;
                if check.decision() != WorldMotionCheckDecision::Allowed {
                    return Err(violation(WorldReplayViolation::CheckContract));
                }
                self.require_visual_check(world.visual_admission.as_ref(), &check)?;
                validity
                    .issued_at()
                    .checked_duration_since(check.checked_at())
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                world.require_fresh(validity.issued_at())?;
                if world.invalidated {
                    return Err(violation(WorldReplayViolation::Invalidated));
                }
                // The finite permit can retain a later Stop reserve. Movement
                // remains bounded by the original World/task deadline instead.
            }
            Payload::PermitUsed { .. } => {
                let state = self
                    .world
                    .as_mut()
                    .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
                state.prepared = None;
                state.observation = None;
                state.dispatched = false;
                state.verification_check = None;
                state.visual_verification = None;
            }
            Payload::Dispatched {
                action_id,
                dispatched_at,
                ..
            } => {
                let (prepared_id, action, prepared_at) = world
                    .prepared
                    .ok_or_else(|| violation(WorldReplayViolation::CommandContract))?;
                if self.phase != ReplayPhase::PermitUsed
                    || world.dispatched
                    || prepared_id != *action_id
                {
                    return Err(violation(WorldReplayViolation::CommandContract));
                }
                dispatched_at
                    .checked_duration_since(prepared_at)
                    .map_err(ReplayError::InvalidEvidenceTime)?;
                if action != MotionAction::Stop {
                    if world.invalidated {
                        return Err(violation(WorldReplayViolation::Invalidated));
                    }
                    world.require_fresh(*dispatched_at)?;
                }
                self.world
                    .as_mut()
                    .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?
                    .dispatched = true;
            }
            Payload::Observed { observation } => {
                if self.phase != ReplayPhase::Acknowledged || !world.dispatched {
                    return Err(violation(WorldReplayViolation::OutcomeContract));
                }
                self.world
                    .as_mut()
                    .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?
                    .observation = Some(*observation);
            }
            Payload::GripperObserved { .. }
            | Payload::JointObserved { .. }
            | Payload::JointObservationChecked { .. } => {
                return Err(violation(WorldReplayViolation::OutcomeContract));
            }
            _ => {}
        }
        Ok(())
    }

    fn validate_world_outcome_event(&self, payload: &Payload) -> Result<(), ReplayError> {
        let Some(world) = self.world else {
            return Ok(());
        };
        match payload {
            Payload::VerificationCompleted {
                conclusion,
                verified_at,
            } => {
                if world.invalidated {
                    return Err(violation(WorldReplayViolation::Invalidated));
                }
                let check = world
                    .verification_check
                    .ok_or_else(|| violation(WorldReplayViolation::MissingOrDuplicateCheck))?;
                if check.checked_at() != *verified_at
                    || check.decision() != WorldMotionCheckDecision::Allowed
                {
                    return Err(violation(WorldReplayViolation::CheckContract));
                }
                self.require_visual_check(world.visual_verification.as_ref(), &check)?;
                world.require_fresh(*verified_at)?;
                self.validate_world_outcome(*conclusion, *verified_at, false)?;
            }
            Payload::FallbackVerified {
                conclusion,
                verified_at,
                ..
            } => {
                self.validate_world_outcome(*conclusion, *verified_at, true)?;
            }
            Payload::Terminal { receipt }
                if matches!(
                    receipt.termination(),
                    ExecutionTermination::Failed {
                        reason: ExecutionFailureReason::WorldPreconditionFailed,
                        ..
                    }
                ) && self.permit.is_some()
                    && (!self.fallback_active
                        || self.conclusion != Some(VerificationConclusion::Verified)) =>
            {
                return Err(violation(WorldReplayViolation::OutcomeContract));
            }
            _ => {}
        }
        Ok(())
    }

    fn accept_world_proposal(
        &mut self,
        proposal: &IntentProposal<WorldMotionIntent>,
    ) -> Result<(), ReplayError> {
        let config = self
            .world_config
            .ok_or_else(|| violation(WorldReplayViolation::MissingConfiguration))?;
        if self.phase != ReplayPhase::CapabilityEvaluated || self.world.is_some() {
            return Err(violation(WorldReplayViolation::PhaseContract));
        }
        if config.require_publication
            && self.world_publication.is_none()
            && self.world_visual_publication.is_none()
        {
            return Err(violation(WorldReplayViolation::PublicationContract));
        }
        if let Some(publication) = self.world_publication {
            if publication.selection() != proposal.intent().selection()
                || proposal
                    .invoked_at()
                    .checked_duration_since(publication.published_at())
                    .is_err()
            {
                return Err(violation(WorldReplayViolation::PublicationContract));
            }
        }
        if let Some(publication) = self.world_visual_publication {
            if publication.selection() != proposal.intent().selection()
                || proposal
                    .invoked_at()
                    .checked_duration_since(publication.published_at())
                    .is_err()
            {
                return Err(violation(WorldReplayViolation::PublicationContract));
            }
        }
        self.validate_proposal(proposal)?;
        let selected = proposal.intent().selection().record();
        if proposal.execution_id() != self.execution_id
            || proposal
                .deadline()
                .checked_duration_since(proposal.proposed_at())
                .is_err()
            || selected
                .valid_until()
                .checked_duration_since(proposal.deadline())
                .is_err()
            || proposal
                .availability()
                .evidence()
                .ok_or_else(|| violation(WorldReplayViolation::ProposalContract))?
                .valid_until()
                .checked_duration_since(proposal.deadline())
                .is_err()
            || config
                .profile
                .validate_intent(*proposal.intent(), proposal.proposed_at())
                .is_err()
        {
            return Err(violation(WorldReplayViolation::ProposalContract));
        }
        before_expiry(proposal.proposed_at(), proposal.deadline())?;
        self.world = Some(WorldReplayState {
            proposal: *proposal,
            admission: None,
            command_check: None,
            verification_check: None,
            visual_admission: None,
            visual_command: None,
            visual_verification: None,
            prepared: None,
            observation: None,
            dispatched: false,
            invalidated: false,
        });
        self.phase = ReplayPhase::IntentProposed;
        Ok(())
    }

    fn accept_world_check(
        &mut self,
        intent_id: kinetra_core::IntentId,
        check: &WorldMotionCheck,
    ) -> Result<(), ReplayError> {
        let config = self
            .world_config
            .ok_or_else(|| violation(WorldReplayViolation::MissingConfiguration))?;
        let world = self
            .world
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        let expected = config.profile.check(
            *world.proposal.intent(),
            crate::WorldMotionProjection::from_evidence(
                check.current_revision(),
                check.current_entity(),
            ),
            check.stage(),
            check.checked_at(),
        );
        if intent_id != world.proposal.intent_id()
            || *check != expected
            || self.fallback_active
            || world.invalidated
        {
            return Err(violation(WorldReplayViolation::CheckContract));
        }
        check
            .checked_at()
            .checked_duration_since(world.proposal.proposed_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        let failure_stage = match check.stage() {
            WorldMotionCheckStage::Admission
                if matches!(
                    self.phase,
                    ReplayPhase::IntentProposed
                        | ReplayPhase::Requested
                        | ReplayPhase::AuthorityAllowed
                        | ReplayPhase::IntentPermitted
                ) && world.admission.is_none() =>
            {
                ExecutionStage::IntentSafety
            }
            WorldMotionCheckStage::Command { .. }
                if matches!(
                    self.phase,
                    ReplayPhase::PermitIssued
                        | ReplayPhase::CandidateProduced
                        | ReplayPhase::CommandApproved
                        | ReplayPhase::PermitUsed
                        | ReplayPhase::Observed
                ) && (world.command_check.is_none()
                    || (self.phase == ReplayPhase::PermitUsed
                        && world.command_check.is_some_and(|old| {
                            old.stage() == check.stage()
                                && check
                                    .checked_at()
                                    .checked_duration_since(old.checked_at())
                                    .is_ok_and(|d| !d.is_zero())
                        }))) =>
            {
                ExecutionStage::CommandSafety
            }
            WorldMotionCheckStage::Verification
                if self.phase == ReplayPhase::Observed && world.verification_check.is_none() =>
            {
                ExecutionStage::Verification
            }
            _ => return Err(violation(WorldReplayViolation::PhaseContract)),
        };
        let state = self
            .world
            .as_mut()
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        match check.stage() {
            WorldMotionCheckStage::Admission => state.admission = Some(*check),
            WorldMotionCheckStage::Command { .. } => state.command_check = Some(*check),
            WorldMotionCheckStage::Verification => state.verification_check = Some(*check),
        }
        if matches!(check.decision(), WorldMotionCheckDecision::Denied(_)) {
            state.invalidated = true;
            self.pending = Some(PendingTermination::WorldPrecondition(failure_stage));
            self.pending_occurred_at = Some(check.checked_at());
            self.phase = ReplayPhase::TerminationPending;
        }
        Ok(())
    }

    fn accept_world_command(
        &mut self,
        intent_id: kinetra_core::IntentId,
        action_id: ActionId,
        target: PlanarPose,
        action: MotionAction,
        prepared_at: Timestamp,
    ) -> Result<(), ReplayError> {
        let world = self
            .world
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        let permit = self
            .permitted_action
            .ok_or_else(|| violation(WorldReplayViolation::CommandContract))?;
        if self.phase != ReplayPhase::PermitUsed
            || world.prepared.is_some()
            || world.proposal.intent_id() != intent_id
            || target != world.proposal.intent().target()
            || permit.action_id() != action_id
        {
            return Err(violation(WorldReplayViolation::CommandContract));
        }
        prepared_at
            .checked_duration_since(permit.used_at())
            .map_err(ReplayError::InvalidEvidenceTime)?;
        if action != MotionAction::Stop {
            if world.invalidated || self.fallback_active {
                return Err(violation(WorldReplayViolation::Invalidated));
            }
            let check = world
                .command_check
                .ok_or_else(|| violation(WorldReplayViolation::MissingOrDuplicateCheck))?;
            if check.stage() != (WorldMotionCheckStage::Command { action_id })
                || check.decision() != WorldMotionCheckDecision::Allowed
            {
                return Err(violation(WorldReplayViolation::CheckContract));
            }
            self.require_visual_check(world.visual_command.as_ref(), &check)?;
            prepared_at
                .checked_duration_since(check.checked_at())
                .map_err(ReplayError::InvalidEvidenceTime)?;
            world.require_fresh(prepared_at)?;
        }
        let state = self
            .world
            .as_mut()
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        state.prepared = Some((action_id, action, prepared_at));
        state.command_check = None;
        state.visual_command = None;
        Ok(())
    }

    fn validate_world_outcome(
        &self,
        conclusion: VerificationConclusion,
        at: Timestamp,
        fallback: bool,
    ) -> Result<(), ReplayError> {
        let config = self
            .world_config
            .ok_or_else(|| violation(WorldReplayViolation::MissingConfiguration))?;
        let world = self
            .world
            .ok_or_else(|| violation(WorldReplayViolation::MissingProposal))?;
        let observation = world
            .observation
            .ok_or_else(|| violation(WorldReplayViolation::OutcomeContract))?;
        let ack = self
            .joint_ack
            .ok_or_else(|| violation(WorldReplayViolation::OutcomeContract))?;
        let (_, action, _) = world
            .prepared
            .ok_or_else(|| violation(WorldReplayViolation::CommandContract))?;
        if self.phase != ReplayPhase::Observed
            || !world.dispatched
            || (fallback && action != MotionAction::Stop)
            || observation.pose().frame() != world.proposal.intent().target().frame()
        {
            return Err(violation(WorldReplayViolation::OutcomeContract));
        }
        // A fallback verifies settled motion, not arrival at the invalidated target.
        let target = if fallback {
            observation.pose()
        } else {
            world.proposal.intent().target()
        };
        let measured = config
            .verifier
            .verify(target, ack, observation, at)
            .map_err(|_| violation(WorldReplayViolation::OutcomeContract))?;
        if measured.conclusion() != conclusion {
            return Err(violation(WorldReplayViolation::OutcomeContract));
        }
        Ok(())
    }
}

fn validate_source_capacity<const CAPACITY: usize>(
    loss: Option<EventLoss>,
) -> Result<(), WorldCatalogReplayError> {
    if CAPACITY == 0 || CAPACITY > kinetra_core::MAX_WORLD_FRAME_ENTITIES || loss.is_some() {
        return Err(WorldCatalogReplayError::Bound);
    }
    Ok(())
}

fn validate_source_end(empty: bool, pending: bool) -> Result<(), WorldCatalogReplayError> {
    if empty {
        return Err(WorldCatalogReplayError::Identity);
    }
    if pending {
        return Err(WorldCatalogReplayError::IncompleteFrame);
    }
    Ok(())
}

fn validate_source_event(
    event: &ExecutionEvent,
    expected: usize,
    identity: &mut Option<(kinetra_core::EpisodeId, ExecutionId)>,
    last_time: &mut Option<Timestamp>,
    ids: &mut std::collections::HashSet<kinetra_core::EventId>,
) -> Result<(), WorldCatalogReplayError> {
    use WorldCatalogReplayError as E;
    if event.sequence().get() != expected as u64 {
        return Err(E::Sequence);
    }
    let current_identity = (event.episode_id(), event.execution_id());
    if event.episode_id().as_u128() == 0
        || event.execution_id().as_u128() == 0
        || event.event_id().as_u128() == 0
        || identity.is_some_and(|prior| prior != current_identity)
        || !ids.insert(event.event_id())
    {
        return Err(E::Identity);
    }
    *identity = Some(current_identity);
    if let Some(prior) = *last_time {
        event
            .recorded_at()
            .checked_duration_since(prior)
            .map_err(E::Time)?;
    }
    *last_time = Some(event.recorded_at());
    Ok(())
}
