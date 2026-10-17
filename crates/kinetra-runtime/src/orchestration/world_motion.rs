//! Owner-local, bounded World preconditions for the trusted motion path.
//!
//! This module evaluates already available evidence; it never waits for a
//! perception service and exposes no device or actuator handle.

use std::{error::Error, fmt};

use kinetra_core::{
    FrameId, Timestamp, WorldEntityConfidence, WorldEntityId, WorldEntityRecord, WorldMotionIntent,
    WorldSceneRevision,
};

use crate::{WorldEntityCatalog, WorldEntityCatalogError};

/// Configured frame and confidence limits for point-landmark motion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionProfile {
    control_frame: FrameId,
    minimum_confidence: WorldEntityConfidence,
}

impl WorldMotionProfile {
    /// Creates a profile from validated domain values.
    #[must_use]
    pub const fn new(control_frame: FrameId, minimum_confidence: WorldEntityConfidence) -> Self {
        Self {
            control_frame,
            minimum_confidence,
        }
    }

    /// Returns the configured control frame; no implicit frame conversion occurs.
    #[must_use]
    pub const fn control_frame(self) -> FrameId {
        self.control_frame
    }

    /// Returns the minimum confidence required by trusted World motion checks.
    #[must_use]
    pub const fn minimum_confidence(self) -> WorldEntityConfidence {
        self.minimum_confidence
    }

    /// Checks complete selection identity, time and configured motion limits.
    ///
    /// The projection must be captured by the composition owner from its current
    /// accepted catalog before this decision. Success is evidence only at `at`;
    /// it does not reserve the scene, authenticate a caller, grant authority,
    /// establish collision safety or permit dispatch without command safety.
    ///
    /// # Errors
    ///
    /// Returns an exact-scene, record, clock, freshness, frame or confidence
    /// error. All work is constant in the size of the selected record.
    pub fn evaluate(
        self,
        intent: WorldMotionIntent,
        current: WorldMotionProjection,
        at: Timestamp,
    ) -> Result<(), WorldMotionPreconditionError> {
        let check = self.check(
            intent,
            current,
            kinetra_core::WorldMotionCheckStage::Admission,
            at,
        );
        match check.decision() {
            kinetra_core::WorldMotionCheckDecision::Allowed => Ok(()),
            kinetra_core::WorldMotionCheckDecision::Denied(reason) => {
                Err(self.failure(reason, intent, current))
            }
        }
    }

    /// Computes complete immutable evidence for a trusted decision boundary.
    ///
    /// A denied result is recordable evidence, not an error that may be ignored
    /// to dispatch movement. This performs no recording or actuator operation.
    #[must_use]
    pub fn check(
        self,
        intent: WorldMotionIntent,
        current: WorldMotionProjection,
        stage: kinetra_core::WorldMotionCheckStage,
        at: Timestamp,
    ) -> kinetra_core::WorldMotionCheck {
        kinetra_core::WorldMotionCheck::evaluate(
            intent,
            stage,
            self.control_frame,
            self.minimum_confidence,
            current.scene_revision,
            current.entity,
            at,
        )
    }

    fn failure(
        self,
        reason: kinetra_core::WorldMotionCheckFailure,
        intent: WorldMotionIntent,
        current: WorldMotionProjection,
    ) -> WorldMotionPreconditionError {
        use kinetra_core::WorldMotionCheckFailure as Failure;
        let selected = intent.selection();
        let entity_id = selected.record().entity_id();
        match reason {
            Failure::SceneChanged => WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::SceneRevisionMismatch {
                    selected: selected.scene_revision(),
                    current: current.scene_revision,
                },
            ),
            Failure::AbsentEntity => WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::AbsentEntity(entity_id),
            ),
            Failure::RecordChanged => WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::SelectionMismatch(entity_id),
            ),
            Failure::InvalidTime(error) => {
                WorldMotionPreconditionError::Catalog(WorldEntityCatalogError::InvalidReadTime {
                    entity_id,
                    error,
                })
            }
            Failure::Expired => {
                WorldMotionPreconditionError::Catalog(WorldEntityCatalogError::StaleEntity {
                    entity_id,
                })
            }
            Failure::FrameMismatch => WorldMotionPreconditionError::FrameMismatch {
                expected: self.control_frame,
                actual: intent.target().frame(),
            },
            Failure::InsufficientConfidence => WorldMotionPreconditionError::InsufficientConfidence,
        }
    }

    /// Validates the static profile and selected record freshness at one instant.
    ///
    /// This does not compare current catalog evidence; execution must also use
    /// [`Self::evaluate`] before admission, dispatch and final verification.
    ///
    /// # Errors
    ///
    /// Rejects invalid time, exclusive expiry, foreign frame or low confidence.
    pub fn validate_intent(
        self,
        intent: WorldMotionIntent,
        at: Timestamp,
    ) -> Result<(), WorldMotionPreconditionError> {
        let selected = intent.selection();
        self.evaluate(
            intent,
            WorldMotionProjection {
                scene_revision: selected.scene_revision(),
                entity: Some(selected.record()),
            },
            at,
        )
    }
}

impl crate::WorldMotionSkillRequest {
    /// Records the semantic prefix, original request and owner check atomically.
    ///
    /// Request time is retained before the later check, not refreshed to the
    /// decision time. This batch already contains `Requested`; an execution
    /// integration must not record a duplicate request after the check.
    ///
    /// All five events fit or nothing is appended. A denied check is retained
    /// evidence; callers must reject admission rather than interpret recording
    /// success as execution permission. No catalog or actuator is mutated.
    ///
    /// # Errors
    ///
    /// Rejects invalid decision time, lossy/full history, sequence exhaustion
    /// or incoherent event construction without consuming a sequence.
    pub fn record_admission_check(
        self,
        profile: WorldMotionProfile,
        current: crate::WorldMotionProjection,
        checked_at: Timestamp,
        event_ids: [kinetra_core::EventId; 5],
        recorder: &mut crate::BoundedEventRecorder,
    ) -> Result<kinetra_core::WorldMotionCheck, crate::RecorderError> {
        use kinetra_core::{
            ExecutionEvent, ExecutionEventPayload as Payload, WorldMotionCheckStage,
        };
        checked_at
            .checked_duration_since(self.requested_at())
            .map_err(|error| {
                crate::RecorderError::InvalidEvent(
                    kinetra_core::EventCreationError::InvalidRecordedTime(error),
                )
            })?;
        let proposal = self.proposal();
        let check = profile.check(
            *proposal.intent(),
            current,
            WorldMotionCheckStage::Admission,
            checked_at,
        );
        let payloads = [
            Payload::SkillInvoked {
                invocation_id: proposal.invocation_id(),
                intent_id: proposal.intent_id(),
                skill_id: proposal.skill_id(),
                revision: proposal.revision(),
                principal_id: proposal.principal_id(),
                session_id: proposal.session_id(),
                capability_id: proposal.capability_id(),
                invoked_at: proposal.invoked_at(),
                deadline: proposal.deadline(),
            },
            Payload::CapabilityEvaluated {
                invocation_id: proposal.invocation_id(),
                availability: proposal.availability(),
            },
            Payload::WorldIntentProposed { proposal },
            Payload::Requested {
                intent_id: proposal.intent_id(),
                principal_id: proposal.principal_id(),
                capability_id: proposal.capability_id(),
                device_id: self.device_id(),
                requested_at: self.requested_at(),
            },
            Payload::WorldMotionChecked {
                intent_id: proposal.intent_id(),
                check,
            },
        ];
        let times = [
            proposal.invoked_at(),
            proposal.availability().evaluated_at(),
            proposal.proposed_at(),
            self.requested_at(),
            checked_at,
        ];
        let make_event = |index, sequence| {
            ExecutionEvent::new(
                event_ids[index],
                recorder.episode_id(),
                proposal.execution_id(),
                sequence,
                times[index],
                payloads[index],
            )
            .map_err(crate::RecorderError::InvalidEvent)
        };
        let mut sequence = recorder
            .next_sequence()
            .ok_or(crate::RecorderError::SequenceExhausted)?;
        let first = make_event(0, sequence)?;
        let mut events = [first; 5];
        for (index, event) in events.iter_mut().enumerate() {
            if index != 0 {
                sequence = sequence
                    .checked_next()
                    .map_err(|_| crate::RecorderError::SequenceExhausted)?;
            }
            *event = make_event(index, sequence)?;
        }
        recorder.record_batch(&events)?;
        Ok(check)
    }
}

/// Complete selected-record projection from one owner-local catalog instant.
///
/// Contains no bulk bytes, mutable catalog, device handle or full-scene clone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionProjection {
    scene_revision: WorldSceneRevision,
    entity: Option<WorldEntityRecord>,
}

impl WorldMotionProjection {
    /// Reconstructs retained local evidence for offline consistency checks only.
    pub(crate) const fn from_evidence(
        scene_revision: WorldSceneRevision,
        entity: Option<WorldEntityRecord>,
    ) -> Self {
        Self {
            scene_revision,
            entity,
        }
    }

    /// Captures current scene revision and entity or explicit absence.
    ///
    /// Lookup is bounded by catalog capacity and performs no allocation/wait.
    #[must_use]
    pub fn from_catalog<const CAPACITY: usize>(
        catalog: &WorldEntityCatalog<CAPACITY>,
        entity_id: WorldEntityId,
    ) -> Self {
        Self {
            scene_revision: catalog.scene_revision(),
            entity: catalog.get(entity_id),
        }
    }

    /// Returns the scene revision observed by the local owner.
    #[must_use]
    pub const fn scene_revision(self) -> WorldSceneRevision {
        self.scene_revision
    }

    /// Returns the exact owner-retained record or explicit absence.
    #[must_use]
    pub const fn entity(self) -> Option<WorldEntityRecord> {
        self.entity
    }
}

/// Failure of a World motion precondition; it supplies no automatic retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionPreconditionError {
    /// Current scene, record or time differs from the selected evidence.
    Catalog(WorldEntityCatalogError),
    /// The selected point uses a frame outside the configured profile.
    FrameMismatch {
        /// Registered control frame.
        expected: FrameId,
        /// Frame carried by the selected geometry.
        actual: FrameId,
    },
    /// Retained confidence is below the configured inclusive threshold.
    InsufficientConfidence,
}

impl fmt::Display for WorldMotionPreconditionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(error) => write!(f, "World motion precondition: {error}"),
            Self::FrameMismatch { expected, actual } => {
                write!(f, "World motion frame {actual} differs from {expected}")
            }
            Self::InsufficientConfidence => {
                f.write_str("World motion confidence is below configured minimum")
            }
        }
    }
}

impl Error for WorldMotionPreconditionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Catalog(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        ClockDomain, PlanarPose, StateSourceId, StateVersion, WorldEntityClass,
        WorldEntityGeometry, WorldEntitySelection,
    };

    const FRAME: FrameId = FrameId::from_u128(1);
    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), nanos)
    }
    fn record(frame: FrameId, confidence: f64) -> WorldEntityRecord {
        WorldEntityRecord::new(
            WorldEntityId::from_u128(2),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(PlanarPose::new(frame, 1.0, 2.0, 0.5).expect("finite pose")),
            WorldEntityConfidence::new(confidence).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(3),
            time(10),
            time(20),
        )
        .expect("coherent entity")
    }
    fn profile() -> WorldMotionProfile {
        WorldMotionProfile::new(FRAME, WorldEntityConfidence::new(0.8).expect("confidence"))
    }
    fn setup(record: WorldEntityRecord) -> (WorldMotionIntent, WorldMotionProjection) {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity");
        let revision = catalog.publish(record).expect("publish");
        (
            WorldMotionIntent::new(WorldEntitySelection::new(record, revision))
                .expect("point landmark"),
            WorldMotionProjection::from_catalog(&catalog, record.entity_id()),
        )
    }

    #[test]
    fn evaluates_exact_record_with_exclusive_validity_and_inclusive_confidence() {
        let (intent, current) = setup(record(FRAME, 0.8));
        assert_eq!(profile().evaluate(intent, current, time(10)), Ok(()));
        assert_eq!(profile().evaluate(intent, current, time(19)), Ok(()));
        assert!(matches!(
            profile().evaluate(intent, current, time(20)),
            Err(WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::StaleEntity { .. }
            ))
        ));
        for at in [
            time(9),
            Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 15),
        ] {
            assert!(matches!(
                profile().evaluate(intent, current, at),
                Err(WorldMotionPreconditionError::Catalog(
                    WorldEntityCatalogError::InvalidReadTime { .. }
                ))
            ));
        }
    }

    #[test]
    fn rejects_scene_change_absence_and_complete_record_substitution() {
        let selected = record(FRAME, 0.9);
        let (intent, current) = setup(selected);
        let changed = WorldMotionProjection {
            scene_revision: WorldSceneRevision::new(2),
            ..current
        };
        assert!(matches!(
            profile().evaluate(intent, changed, time(15)),
            Err(WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::SceneRevisionMismatch { .. }
            ))
        ));
        let absent = WorldMotionProjection {
            entity: None,
            ..current
        };
        assert!(matches!(
            profile().evaluate(intent, absent, time(15)),
            Err(WorldMotionPreconditionError::Catalog(
                WorldEntityCatalogError::AbsentEntity(_)
            ))
        ));
        for substitute in [record(FrameId::from_u128(9), 0.9), record(FRAME, 0.8)] {
            let changed = WorldMotionProjection {
                entity: Some(substitute),
                ..current
            };
            assert!(matches!(
                profile().evaluate(intent, changed, time(15)),
                Err(WorldMotionPreconditionError::Catalog(
                    WorldEntityCatalogError::SelectionMismatch(_)
                ))
            ));
        }
        assert_eq!(current.entity(), Some(selected));
        assert_eq!(profile().evaluate(intent, current, time(15)), Ok(()));
    }

    #[test]
    fn rejects_profile_frame_and_low_confidence_without_transforming_target() {
        let (intent, current) = setup(record(FrameId::from_u128(9), 0.9));
        assert!(matches!(
            profile().evaluate(intent, current, time(15)),
            Err(WorldMotionPreconditionError::FrameMismatch { .. })
        ));
        let (intent, current) = setup(record(FRAME, 0.79));
        assert_eq!(
            profile().evaluate(intent, current, time(15)),
            Err(WorldMotionPreconditionError::InsufficientConfidence)
        );
    }
    #[test]
    fn independent_calibration_recording_is_atomic_and_never_evicts() {
        use kinetra_core::{
            CalibrationAcceptance, CalibrationAcceptanceChange, CalibrationInvalidationReason,
            ExecutionId,
        };
        let owner = StateSourceId::from_u128(77);
        let entry = |source, revision, at| {
            CalibrationAcceptance::new(
                source,
                StateVersion::new(revision),
                time(at),
                CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
            )
            .expect("transition")
        };
        let mut source = VisualCalibrationSource::new(
            owner,
            EpisodeId::from_u128(8),
            ExecutionId::from_u128(9),
            crate::EventBufferCapacity::new(2).expect("two slots"),
        )
        .expect("source");
        let first = entry(owner, 1, 10);
        source.history().validate_next(first).expect("preflight");
        assert!(source.history().is_empty());
        source
            .record(&first, time(11))
            .expect("record before apply");
        assert!(matches!(
            source.record(&entry(StateSourceId::from_u128(88), 2, 20), time(21)),
            Err(VisualCalibrationAcceptanceError::History(
                kinetra_core::CalibrationHistoryError::Source
            ))
        ));
        assert!(matches!(
            source.record(&entry(owner, 2, 20), time(9)),
            Err(VisualCalibrationAcceptanceError::Time(_))
        ));
        assert!(matches!(
            source.record(&entry(owner, 2, 20), time(19)),
            Err(VisualCalibrationAcceptanceError::Recording(
                crate::RecorderError::InvalidEvent(_)
            ))
        ));
        assert_eq!(source.events().len(), 1);
        assert_eq!(source.history().len(), 1);
        assert_eq!(
            source.history().at(time(20)).expect("unchanged"),
            Some(&first)
        );
        source
            .record(&entry(owner, 2, 20), time(21))
            .expect("corrected append");
        assert!(matches!(
            source.record(&entry(owner, 3, 30), time(31)),
            Err(VisualCalibrationAcceptanceError::Recording(
                crate::RecorderError::InsufficientCapacity
            ))
        ));
        assert_eq!(source.history().len(), 2);
        assert_eq!(
            source
                .events()
                .map(|e| e.sequence().get())
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_eq!(source.recorder.loss(), None);
        assert_eq!(
            source
                .history()
                .at(time(30))
                .expect("not applied")
                .expect("prior")
                .revision(),
            StateVersion::new(2)
        );
        assert!(matches!(
            VisualCalibrationSource::new(
                owner,
                EpisodeId::from_u128(0),
                ExecutionId::from_u128(9),
                crate::EventBufferCapacity::new(1).expect("capacity")
            ),
            Err(VisualCalibrationAcceptanceError::MissingIdentity)
        ));
        assert!(matches!(
            VisualCalibrationSource::new(
                owner,
                EpisodeId::from_u128(8),
                ExecutionId::from_u128(9),
                crate::EventBufferCapacity::new(65).expect("capacity")
            ),
            Err(VisualCalibrationAcceptanceError::History(
                kinetra_core::CalibrationHistoryError::InvalidCapacity
            ))
        ));
    }
}

use super::{
    MotionAdmissionConfig, MotionCancellationRequest, MotionCancellationStatus, MotionCycleTiming,
    MotionExecutionError, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionExecutionReceipt, MotionExecutionRequest, MotionFallbackTiming,
    MotionObservationProgress, MotionPolicyDeadline, MotionStepOutcome, MotionVerificationTiming,
};
use kinetra_core::{
    ActionId, AuthorityDecision, DeviceDispatchAck, EpisodeId, EventId, ExecutionEventPayload,
    ExecutionFailureReason, ExecutionStage, ExecutionTerminalReceipt, ExecutionTermination,
    FallbackTrigger, MotionAction, MotionDevice, MotionIntent, PermittedAction, StateSnapshot,
    WorldMotionCheckDecision, WorldMotionCheckStage,
};

// One normal World cycle needs at most nine retained events through observation.
// Ten more slots/identifiers retain a pressure marker and the full verified Stop.
const WORLD_STOP_RESERVE: usize = 10;
const WORLD_CYCLE_RESERVE: usize = 19;

/// Bounded, independently owned calibration journal, separate from motion events.
///
/// Construction preallocates all storage. Updates perform no I/O, allocation,
/// eviction, inference or device call. Persist its events outside control paths.
#[derive(Debug)]
pub struct VisualCalibrationSource {
    history: kinetra_core::CalibrationAcceptanceHistory<64>,
    recorder: crate::BoundedEventRecorder,
    execution: kinetra_core::ExecutionId,
}

/// Failure to configure or record an owner calibration transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VisualCalibrationAcceptanceError {
    /// Source episode/execution must be nonzero.
    MissingIdentity,
    /// Configure exactly one independent source before visual binding.
    SourceBinding,
    /// Owner, revision, time or bounded history rejects the transition.
    History(kinetra_core::CalibrationHistoryError),
    /// The transition cannot be retained in the source journal.
    Recording(crate::RecorderError),
    /// Recording clock/time regressed against the previous source event.
    Time(kinetra_core::TimeError),
}
impl fmt::Display for VisualCalibrationAcceptanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingIdentity => f.write_str("calibration source identity is zero"),
            Self::SourceBinding => {
                f.write_str("calibration source binding is missing or immutable")
            }
            Self::History(error) => write!(f, "calibration history: {error}"),
            Self::Recording(error) => write!(f, "calibration recording: {error}"),
            Self::Time(error) => write!(f, "calibration recording time: {error}"),
        }
    }
}
impl Error for VisualCalibrationAcceptanceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::History(error) => Some(error),
            Self::Recording(error) => Some(error),
            Self::Time(error) => Some(error),
            Self::MissingIdentity | Self::SourceBinding => None,
        }
    }
}
impl VisualCalibrationSource {
    /// Configures an independent trusted owner and source causal identities.
    /// # Errors
    /// Rejects zero identities, an invalid trusted owner or capacity above 64.
    pub fn new(
        owner: kinetra_core::StateSourceId,
        episode: EpisodeId,
        execution: kinetra_core::ExecutionId,
        capacity: crate::EventBufferCapacity,
    ) -> Result<Self, VisualCalibrationAcceptanceError> {
        if episode.as_u128() == 0 || execution.as_u128() == 0 {
            return Err(VisualCalibrationAcceptanceError::MissingIdentity);
        }
        if capacity.get() > kinetra_core::MAX_CALIBRATION_HISTORY {
            return Err(VisualCalibrationAcceptanceError::History(
                kinetra_core::CalibrationHistoryError::InvalidCapacity,
            ));
        }
        Ok(Self {
            history: kinetra_core::CalibrationAcceptanceHistory::new(owner)
                .map_err(VisualCalibrationAcceptanceError::History)?,
            recorder: crate::BoundedEventRecorder::new(episode, capacity),
            execution,
        })
    }

    /// Borrows exact independently recorded transitions, without copying.
    #[must_use]
    pub fn events(&self) -> crate::RecordedEvents<'_> {
        self.recorder.events()
    }

    /// Borrows the validated timeline, including explicit absence and past queries.
    #[must_use]
    pub const fn history(&self) -> &kinetra_core::CalibrationAcceptanceHistory<64> {
        &self.history
    }

    fn record(
        &mut self,
        entry: &kinetra_core::CalibrationAcceptance,
        at: Timestamp,
    ) -> Result<(), VisualCalibrationAcceptanceError> {
        self.history
            .validate_next(*entry)
            .map_err(VisualCalibrationAcceptanceError::History)?;
        if let Some(previous) = self.recorder.events().last() {
            at.checked_duration_since(previous.recorded_at())
                .map_err(VisualCalibrationAcceptanceError::Time)?;
        }
        let sequence =
            self.recorder
                .next_sequence()
                .ok_or(VisualCalibrationAcceptanceError::Recording(
                    crate::RecorderError::SequenceExhausted,
                ))?;
        let event = kinetra_core::ExecutionEvent::new(
            EventId::from_u128(u128::from(sequence.get()) + 1),
            self.recorder.episode_id(),
            self.execution,
            sequence,
            at,
            ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance: *entry },
        )
        .map_err(|error| {
            VisualCalibrationAcceptanceError::Recording(crate::RecorderError::InvalidEvent(error))
        })?;
        self.recorder
            .record_batch(&[event])
            .map_err(VisualCalibrationAcceptanceError::Recording)?;
        // Invariant: the same entry was validated above and exclusive ownership
        // prevents history mutation while its source event is appended.
        self.history
            .push(*entry)
            .expect("validated sole-owner calibration transition");
        Ok(())
    }

    fn calibration_at(&self, at: Timestamp) -> Option<kinetra_core::PlanarImageCalibration> {
        let entry = self.history.at(at).ok().flatten()?;
        let event = self.recorder.events().find(|event| matches!(event.payload(),
            ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance } if acceptance == *entry))?;
        at.checked_duration_since(event.recorded_at()).ok()?;
        match entry.change() {
            kinetra_core::CalibrationAcceptanceChange::Accepted(calibration) => Some(calibration),
            kinetra_core::CalibrationAcceptanceChange::Invalidated(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct WorldExecutionContext {
    request: crate::WorldMotionSkillRequest,
    profile: WorldMotionProfile,
    current: Option<WorldMotionProjection>,
    visual_selected: Option<kinetra_core::PlanarImageCalibration>,
    visual_current: Option<kinetra_core::PlanarImageCalibration>,
    checked_at: Option<Timestamp>,
    invalidated: bool,
    pub(super) final_checked_at: Option<Timestamp>,
}

/// Outcome of a World final assessment, including a required new Stop flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionVerificationProgress {
    /// Observed arrival was assessed against a still-current World selection.
    Completed,
    /// Selection invalidation dispatched Stop; observe and verify that flight next.
    StopDispatched(DeviceDispatchAck),
}

/// Trusted owner for point-landmark motion with no coordinate-request escape.
///
/// The selected record stays bound through the existing authority, intent safety,
/// policy, command safety, finite permit, sole device and measured verification
/// path. Projection values come from the composition owner's accepted catalog;
/// no perception/AI/network service is queried or awaited. Storage is allocated
/// by the ordinary recorder at construction. This is a synchronous bounded
/// software contract, not a claim of certified or hard-real-time safety.
#[derive(Debug)]
pub struct WorldMotionExecutionOrchestrator {
    inner: MotionExecutionOrchestrator,
    profile: WorldMotionProfile,
    publication: Option<kinetra_core::WorldModelPublication>,
    visual_publication: Option<kinetra_core::WorldVisualPublication>,
    calibration_recording_failed: bool,
}

impl WorldMotionExecutionOrchestrator {
    /// Creates an owner with immutable policy, safety, verification and World limits.
    #[must_use]
    pub fn new(
        episode_id: EpisodeId,
        event_capacity: crate::EventBufferCapacity,
        first_event_id: EventId,
        policy: crate::MoveToPolicy,
        safety: crate::MotionSafetyRuntime,
        verifier: crate::MotionVerifier,
        profile: WorldMotionProfile,
    ) -> Self {
        Self {
            inner: MotionExecutionOrchestrator::new(
                episode_id,
                event_capacity,
                first_event_id,
                policy,
                safety,
                verifier,
            ),
            profile,
            publication: None,
            visual_publication: None,
            calibration_recording_failed: false,
        }
    }

    /// Binds one complete trusted publication witness before owner admission.
    ///
    /// The witness grants no authority and is not recorded until a matching World
    /// selection is admitted. Its original inference identity/times are preserved.
    /// The composition owner must obtain it from its accepted model publication.
    /// Binding is immutable for this execution and uses preallocated storage.
    ///
    /// # Errors
    /// Rejects non-ready owners or a second binding without changing history.
    pub fn bind_model_publication(
        &mut self,
        publication: kinetra_core::WorldModelPublication,
    ) -> Result<(), MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Ready)?;
        if self.publication.is_some() || self.visual_publication.is_some() {
            return Err(MotionExecutionError::WorldPublicationMismatch);
        }
        self.publication = Some(publication);
        Ok(())
    }
    /// Binds a complete visual publication against independently trusted limits.
    ///
    /// The owner supplies this profile; Agents cannot set it or calibration state.
    /// Binding preserves the original capture, calibration and inference identity.
    /// # Errors
    /// Rejects duplicate/non-ready bindings, profile/frame mismatch or absence of
    /// independently recorded acceptance matching the original publication time.
    pub fn bind_visual_model_publication(
        &mut self,
        publication: kinetra_core::WorldVisualPublication,
        profile: &kinetra_core::VisualPublicationProfile,
    ) -> Result<(), MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Ready)?;
        if self.publication.is_some()
            || self.visual_publication.is_some()
            || publication.validate_profile(profile).is_err()
            || publication.projection().calibration().spec().target_frame
                != self.profile.control_frame()
            || self.calibration_recording_failed
            || self
                .inner
                .calibration_source
                .as_ref()
                .and_then(|source| source.calibration_at(publication.published_at()))
                != Some(publication.projection().calibration())
        {
            return Err(MotionExecutionError::WorldPublicationMismatch);
        }
        self.visual_publication = Some(publication);
        Ok(())
    }

    /// Binds one independent source before visual publication or motion admission.
    ///
    /// Storage allocation occurs here during setup, outside control paths.
    /// # Errors
    /// Rejects rebinding, visual publication already bound, or a non-ready owner.
    pub fn bind_visual_calibration_source(
        &mut self,
        source: VisualCalibrationSource,
    ) -> Result<(), VisualCalibrationAcceptanceError> {
        if self.phase() != MotionExecutionPhase::Ready
            || self.inner.calibration_source.is_some()
            || self.visual_publication.is_some()
        {
            return Err(VisualCalibrationAcceptanceError::SourceBinding);
        }
        self.inner.calibration_source = Some(Box::new(source));
        Ok(())
    }

    /// Borrows the independent source for offline persistence and replay.
    #[must_use]
    pub fn visual_calibration_source(&self) -> Option<&VisualCalibrationSource> {
        self.inner.calibration_source.as_deref()
    }

    /// Records a trusted owner's acceptance or explicit invalidation before use.
    ///
    /// This bounded metadata update grants no authority and never renews a selected
    /// record. Each motion boundary selects the recorded timeline at decision time.
    /// Source exhaustion is latched and forces recording-degraded Stop; rejected
    /// updates never change history. Motion Stop storage remains independent.
    /// This method is not an Agent route and performs no device or external call.
    /// # Errors
    /// Rejects missing binding, owner/revision/time mismatch, updates at or before
    /// an already bound publication or recorded visual decision, and full storage.
    pub fn accept_visual_calibration(
        &mut self,
        entry: kinetra_core::CalibrationAcceptance,
        recorded_at: Timestamp,
    ) -> Result<(), VisualCalibrationAcceptanceError> {
        let previous = self.inner.last_visual_checked_at.or_else(|| {
            self.visual_publication
                .map(kinetra_core::WorldVisualPublication::published_at)
        });
        if let Some(previous) = previous {
            let elapsed = entry
                .accepted_at()
                .checked_duration_since(previous)
                .map_err(|error| {
                    VisualCalibrationAcceptanceError::History(
                        kinetra_core::CalibrationHistoryError::Time(error),
                    )
                })?;
            if elapsed.is_zero() {
                return Err(VisualCalibrationAcceptanceError::History(
                    kinetra_core::CalibrationHistoryError::NonIncreasingTime,
                ));
            }
        }
        let source = self
            .inner
            .calibration_source
            .as_mut()
            .ok_or(VisualCalibrationAcceptanceError::SourceBinding)?;
        let result = source.record(&entry, recorded_at);
        if matches!(
            result,
            Err(VisualCalibrationAcceptanceError::Recording(
                crate::RecorderError::InsufficientCapacity
            ) | VisualCalibrationAcceptanceError::History(
                kinetra_core::CalibrationHistoryError::Capacity
            ))
        ) {
            self.calibration_recording_failed = true;
        }
        result
    }

    fn validate_publication_selection(
        &self,
        proposal: &kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>,
    ) -> Result<(), MotionExecutionError> {
        if let Some(publication) = self.publication {
            if publication.selection() != proposal.intent().selection()
                || proposal
                    .invoked_at()
                    .checked_duration_since(publication.published_at())
                    .is_err()
            {
                return Err(MotionExecutionError::WorldPublicationMismatch);
            }
        }
        if let Some(publication) = self.visual_publication {
            if publication.selection() != proposal.intent().selection()
                || proposal
                    .invoked_at()
                    .checked_duration_since(publication.published_at())
                    .is_err()
            {
                return Err(MotionExecutionError::WorldPublicationMismatch);
            }
        }
        Ok(())
    }

    fn record_publication(
        &mut self,
        proposal: &kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>,
    ) -> Result<(), MotionExecutionError> {
        if let Some(publication) = self.publication {
            self.inner.record(
                proposal.execution_id(),
                proposal.invoked_at(),
                &ExecutionEventPayload::WorldModelPublicationBound { publication },
            )?;
        }
        if let Some(publication) = self.visual_publication {
            self.inner.record(
                proposal.execution_id(),
                proposal.invoked_at(),
                &ExecutionEventPayload::WorldVisualPublicationBound { publication },
            )?;
        }
        Ok(())
    }

    fn visual_reserve(&self) -> usize {
        if self.visual_publication.is_some() {
            2
        } else {
            0
        }
    }
    /// Returns the actual execution phase; an observed prefix is not completion.
    #[must_use]
    pub const fn phase(&self) -> MotionExecutionPhase {
        self.inner.phase()
    }
    /// Returns retained complete World and ordinary causal events.
    #[must_use]
    pub fn events(&self) -> crate::RecordedEvents<'_> {
        self.inner.events()
    }
    /// Returns any local data-loss evidence.
    #[must_use]
    pub fn event_loss(&self) -> Option<crate::EventLoss> {
        self.inner.event_loss()
    }
    /// Borrows the complete measured arrival receipt after successful assessment.
    #[must_use]
    pub fn completed_receipt(&self) -> Option<&MotionExecutionReceipt> {
        self.inner.completed_receipt.as_ref()
    }
    /// Returns the recorded terminal failure/cancellation, if any.
    #[must_use]
    pub const fn terminal_receipt(&self) -> Option<ExecutionTerminalReceipt> {
        self.inner.terminal_receipt()
    }

    /// Starts the exact retained World request of a pending session invocation.
    ///
    /// This trusted-owner entry checks the handle and current session state at
    /// permit activation time. It does not reconstruct a proposal from public
    /// coordinates, return a device handle, or query an external service. Once
    /// admission is recorded the request is claimed, preventing a second owner
    /// start; preflight errors with no recorded events leave it available.
    /// # Errors
    /// Rejects unknown/foreign/nonpending/non-World invocations, revoked/expired
    /// sessions and deadlines outside the current lease before recording anything;
    /// then applies the ordinary World admission contracts.
    pub fn begin_agent(
        &mut self,
        session: &mut crate::AgentSession,
        handle: crate::AgentInvocationHandle,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        config: MotionAdmissionConfig,
        current: WorldMotionProjection,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Ready)?;
        if config.lease() != session.lease() {
            return Err(MotionExecutionError::AgentLeaseMismatch);
        }
        self.begin_retained_agent(session, handle, authority, snapshot, &config, current)
    }

    /// Admits the retained request with an independently tighter control watchdog.
    ///
    /// The semantic session still validates the original request deadline and
    /// owns its one-time claim. The commissioned control lease in `config` must
    /// name that same session, begin no earlier than its semantic heartbeat and
    /// expire no later than its semantic lease, using the same clock. It may
    /// expire before the task deadline: expiry dispatches the existing trusted
    /// Stop, never extends the task or source/grant/permit validity. This entry
    /// is for trusted composition, not peer-supplied lease configuration.
    /// Ordinary [`Self::begin_agent`] retains its exact-lease requirement.
    /// # Errors
    /// Rejects a foreign, earlier, longer or cross-clock control lease before
    /// recording; then applies all original session, World and safety checks.
    pub fn begin_agent_with_control_lease(
        &mut self,
        session: &mut crate::AgentSession,
        handle: crate::AgentInvocationHandle,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        config: MotionAdmissionConfig,
        current: WorldMotionProjection,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Ready)?;
        let control = config.lease();
        let semantic = session.lease();
        if control.session_id() != semantic.session_id()
            || control
                .heartbeat_at()
                .checked_duration_since(semantic.heartbeat_at())
                .is_err()
            || semantic
                .valid_until()
                .checked_duration_since(control.valid_until())
                .is_err()
        {
            return Err(MotionExecutionError::AgentControlLeaseMismatch);
        }
        self.begin_retained_agent(session, handle, authority, snapshot, &config, current)
    }

    fn begin_retained_agent(
        &mut self,
        session: &mut crate::AgentSession,
        handle: crate::AgentInvocationHandle,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        config: &MotionAdmissionConfig,
        current: WorldMotionProjection,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        let request = session
            .world_request_for_owner(handle, config.permit_validity().issued_at())
            .map_err(MotionExecutionError::AgentAdmission)?;
        let result = self.begin(request, authority, snapshot, *config, current);
        if !self.inner.recorder.is_empty() {
            session
                .claim_world_request_for_owner(handle, config.permit_validity().issued_at())
                .map_err(MotionExecutionError::AgentAdmission)?;
        }
        result
    }

    /// Admits a bridge-derived World request without exposing an unbound request.
    ///
    /// The current selection is checked before permit activation. World targets
    /// cannot be changed by workspace clamping: such intent safety results reject.
    /// The original session, scope and request timestamp are retained.
    /// # Errors
    /// Rejects phase/session/profile/timing errors and insufficient bounded journal
    /// reserve before admission; recorded authority/safety/World denials terminate.
    pub fn begin(
        &mut self,
        request: crate::WorldMotionSkillRequest,
        authority: AuthorityDecision,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        config: MotionAdmissionConfig,
        current: WorldMotionProjection,
    ) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Ready)?;
        let proposal = request.proposal();
        if self.calibration_recording_failed {
            return Err(MotionExecutionError::Recording(
                crate::RecorderError::InsufficientCapacity,
            ));
        }
        if config.lease().session_id() != proposal.session_id() {
            return Err(super::SessionLeaseError::SessionMismatch {
                expected: proposal.session_id(),
                actual: config.lease().session_id(),
            }
            .into());
        }
        self.profile
            .validate_intent(*proposal.intent(), request.requested_at())
            .map_err(MotionExecutionError::WorldPrecondition)?;
        self.validate_publication_selection(&proposal)?;
        self.inner.require_world_journal_space(
            WORLD_CYCLE_RESERVE
                + self.visual_reserve()
                + usize::from(self.publication.is_some() || self.visual_publication.is_some()),
        )?;
        // This private materialization feeds existing trusted rules only. There
        // is no public conversion or access to the coordinate orchestrator.
        let bound = MotionExecutionRequest::new(
            proposal.execution_id(),
            proposal.intent_id(),
            proposal.principal_id(),
            proposal.capability_id(),
            request.device_id(),
            request.requested_at(),
            MotionIntent::MoveTo {
                target: proposal.intent().target(),
            },
        );
        super::validate_authority_context(bound, super::authority_evaluation(authority))?;
        if config.orphan_behavior() != kinetra_core::OrphanBehavior::ControlledStop {
            return Err(MotionExecutionError::UnsupportedOrphanBehavior {
                requested: config.orphan_behavior(),
            });
        }
        super::check_time(
            super::authority_evaluation(authority).evaluated_at(),
            request.requested_at(),
            super::MotionTimingRelation::AuthorityAfterRequest,
        )?;
        super::check_time(
            config.intent_evaluated_at(),
            super::authority_evaluation(authority).evaluated_at(),
            super::MotionTimingRelation::IntentSafetyAfterAuthority,
        )?;
        self.record_publication(&proposal)?;
        self.inner.world = Some(WorldExecutionContext {
            request,
            profile: self.profile,
            current: Some(current),
            visual_selected: self
                .visual_publication
                .map(|p| p.projection().calibration()),
            visual_current: self
                .inner
                .calibration_source
                .as_ref()
                .and_then(|source| source.calibration_at(config.intent_evaluated_at())),
            checked_at: None,
            invalidated: false,
            final_checked_at: None,
        });
        self.inner.record(
            proposal.execution_id(),
            proposal.invoked_at(),
            &ExecutionEventPayload::SkillInvoked {
                invocation_id: proposal.invocation_id(),
                intent_id: proposal.intent_id(),
                skill_id: proposal.skill_id(),
                revision: proposal.revision(),
                principal_id: proposal.principal_id(),
                session_id: proposal.session_id(),
                capability_id: proposal.capability_id(),
                invoked_at: proposal.invoked_at(),
                deadline: proposal.deadline(),
            },
        )?;
        self.inner.record(
            proposal.execution_id(),
            proposal.availability().evaluated_at(),
            &ExecutionEventPayload::CapabilityEvaluated {
                invocation_id: proposal.invocation_id(),
                availability: proposal.availability(),
            },
        )?;
        self.inner.record(
            proposal.execution_id(),
            proposal.proposed_at(),
            &ExecutionEventPayload::WorldIntentProposed { proposal },
        )?;
        let result = self.inner.begin(bound, authority, snapshot, config);
        if let Some(world) = self.inner.world.as_mut() {
            world.current = None;
        }
        result
    }

    /// Dispatches one owner cycle with a newly captured accepted World projection.
    ///
    /// Invalid or expired selection triggers controlled Stop. Journal pressure
    /// uses reserved events for a verified Stop before movement can erase history.
    /// # Errors
    /// Rejects illegal phases/times, insufficient emergency reserve or ordinary
    /// execution errors. All movement checks precede the actual device call.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        deadline: MotionPolicyDeadline,
        timing: MotionCycleTiming,
        current: WorldMotionProjection,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.inner.require_phase(MotionExecutionPhase::Active)?;
        if self.calibration_recording_failed
            || self
                .inner
                .require_world_journal_space(WORLD_CYCLE_RESERVE + self.visual_reserve())
                .is_err()
        {
            self.inner.require_world_journal_space(WORLD_STOP_RESERVE)?;
            return self.inner.trigger_recording_degraded(
                timing.policy_produced_at(),
                fallback_action_id,
                snapshot,
                world_fallback_timing(timing)?,
                device,
            );
        }
        let visual_current = self
            .inner
            .calibration_source
            .as_ref()
            .and_then(|source| source.calibration_at(timing.command_evaluated_at()));
        let world = self
            .inner
            .world
            .as_mut()
            .ok_or(MotionExecutionError::WorldProjectionRequired)?;
        world.current = Some(current);
        world.visual_current = visual_current;
        world.checked_at = None;
        world.final_checked_at = None;
        let result = self.inner.dispatch(
            action_id,
            fallback_action_id,
            snapshot,
            deadline,
            timing,
            device,
        );
        if let Some(world) = self.inner.world.as_mut() {
            world.current = None;
        }
        result
    }

    /// Acquires actual device feedback without querying or refreshing World data.
    /// # Errors
    /// Returns ordinary observation/recording errors; device failures terminate.
    pub fn observe<D: MotionDevice>(
        &mut self,
        device: &D,
        recorded_at: Timestamp,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        self.inner.observe(device, recorded_at)
    }

    /// Assesses arrival against the current selection or dispatches a fault Stop.
    ///
    /// A selection change racing arrival cannot turn into successful World motion.
    /// Already-active fallbacks verify their physical Stop without fresh World.
    /// # Errors
    /// Rejects phase, timing, journal or ordinary physical verification errors.
    pub fn verify<D: MotionDevice>(
        &mut self,
        current: WorldMotionProjection,
        timing: MotionVerificationTiming,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        fallback_timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<WorldMotionVerificationProgress>, MotionExecutionError> {
        self.inner
            .require_phase(MotionExecutionPhase::AwaitingVerification)?;
        if !self.inner.fallback_active() {
            if self.calibration_recording_failed {
                return self
                    .calibration_recording_stop(
                        timing.verified_at(),
                        fallback_action_id,
                        snapshot,
                        fallback_timing,
                        device,
                    )
                    .map(world_verification_progress);
            }
            self.refresh_visual_calibration(timing.verified_at());
            super::check_time(
                timing.verified_at(),
                self.inner.pending_verification()?.observation_recorded_at,
                super::MotionTimingRelation::VerificationAfterObservationRecord,
            )?;
            self.inner
                .require_world_journal_space(WORLD_STOP_RESERVE + self.visual_reserve())?;
            let world = self
                .inner
                .world
                .ok_or(MotionExecutionError::WorldProjectionRequired)?;
            if world.invalidated {
                return Err(MotionExecutionError::WorldInvalidated);
            }
            let check = world.profile.check(
                *world.request.proposal().intent(),
                current,
                WorldMotionCheckStage::Verification,
                timing.verified_at(),
            );
            let task_expired = !world
                .request
                .proposal()
                .deadline()
                .checked_duration_since(timing.verified_at())
                .is_ok_and(|d| !d.is_zero());
            if check.decision() != WorldMotionCheckDecision::Allowed
                || !visual_allowed(
                    &world,
                    WorldMotionCheckStage::Verification,
                    timing.verified_at(),
                )
                || task_expired
            {
                super::check_time(
                    fallback_timing.started_at(),
                    timing.verified_at(),
                    super::MotionTimingRelation::FallbackStartAfterTrigger,
                )?;
            }
            self.inner.record(
                world.request.proposal().execution_id(),
                timing.verified_at(),
                &ExecutionEventPayload::WorldMotionChecked {
                    intent_id: world.request.proposal().intent_id(),
                    check,
                },
            )?;
            let visual_allowed = self
                .inner
                .record_visual_check(WorldMotionCheckStage::Verification, timing.verified_at())?;
            if check.decision() != WorldMotionCheckDecision::Allowed || !visual_allowed {
                if let Some(world) = self.inner.world.as_mut() {
                    world.invalidated = true;
                }
                let termination = world_failure(ExecutionStage::Verification, timing.verified_at());
                let outcome = self.inner.execute_fallback(
                    fallback_action_id,
                    FallbackTrigger::WorldPrecondition,
                    termination,
                    snapshot,
                    fallback_timing,
                    device,
                )?;
                return Ok(world_verification_progress(outcome));
            }
            if task_expired {
                let outcome = self.inner.world_deadline_stop(
                    fallback_action_id,
                    snapshot,
                    timing.verified_at(),
                    device,
                )?;
                return Ok(world_verification_progress(outcome));
            }
            if let Some(world) = self.inner.world.as_mut() {
                world.final_checked_at = Some(timing.verified_at());
            }
        }
        Ok(match self.inner.verify(timing)? {
            MotionStepOutcome::Advanced(_) => {
                MotionStepOutcome::Advanced(WorldMotionVerificationProgress::Completed)
            }
            MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
        })
    }

    fn refresh_visual_calibration(&mut self, at: Timestamp) {
        let current = self
            .inner
            .calibration_source
            .as_ref()
            .and_then(|source| source.calibration_at(at));
        if let Some(world) = self.inner.world.as_mut() {
            world.visual_current = current;
        }
    }

    fn calibration_recording_stop<D: MotionDevice>(
        &mut self,
        detected_at: Timestamp,
        action: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        self.inner.require_world_journal_space(WORLD_STOP_RESERVE)?;
        self.inner
            .trigger_recording_degraded(detected_at, action, snapshot, timing, device)
    }

    /// Renews the owning session lease without renewing a World selection or permit.
    /// Called with already validated local heartbeat metadata; no service is read.
    /// # Errors
    /// Rejects inactive phases, foreign/late/nonextending leases and bounded journal
    /// pressure. The reserved Stop settlement is never spent on heartbeats.
    pub fn heartbeat(
        &mut self,
        session_id: kinetra_core::SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.heartbeat_observed(session_id, received_at, valid_until, received_at)
    }

    /// Records source-clock heartbeat time separately from execution application.
    /// No ordering/offset between distinct clock domains is fabricated.
    /// # Errors
    /// Returns phase, lease, clock or journal errors without partially renewing it.
    pub fn heartbeat_observed(
        &mut self,
        session_id: kinetra_core::SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
        applied_at: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        self.inner.require_fallback_capable_phase()?;
        self.inner
            .require_world_journal_space(WORLD_STOP_RESERVE + 1)?;
        self.inner
            .heartbeat_observed(session_id, received_at, valid_until, applied_at)
    }

    /// Checks the exclusive session deadline and uses the trusted Stop path on expiry.
    /// A healthy check dispatches nothing and consumes no journal or permit use.
    /// Expiry preserves World witnesses and does not require a current perception result.
    /// # Errors
    /// Returns phase, clock, timing, bounded journal or physical fallback errors.
    pub fn check_watchdog<D: MotionDevice>(
        &mut self,
        checked_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<crate::WatchdogStatus>, MotionExecutionError> {
        self.check_watchdog_observed(
            checked_at,
            checked_at,
            fallback_action_id,
            snapshot,
            timing,
            device,
        )
    }

    /// Checks a source-clock lease, recording actual handling on the execution clock.
    /// Original heartbeat/expiry timestamps remain intact; fallback is a scoped Stop,
    /// never a normal World command or renewed entity selection.
    /// # Errors
    /// Rejects incoherent clocks, phase, timing, journal capacity or device failures.
    pub fn check_watchdog_observed<D: MotionDevice>(
        &mut self,
        checked_at: Timestamp,
        handled_at: Timestamp,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        timing: MotionFallbackTiming,
        device: &mut D,
    ) -> Result<MotionStepOutcome<crate::WatchdogStatus>, MotionExecutionError> {
        self.inner.require_fallback_capable_phase()?;
        if self.inner.active()?.lease.is_expired_at(checked_at)? {
            self.inner.require_world_journal_space(WORLD_STOP_RESERVE)?;
        }
        self.inner.check_watchdog_observed(
            checked_at,
            handled_at,
            fallback_action_id,
            snapshot,
            timing,
            device,
        )
    }

    /// Cancels through the existing controlled/adopted Stop path, independent of World.
    /// # Errors
    /// Returns ordinary cancellation, phase, clock, journal or device errors.
    pub fn cancel<D: MotionDevice>(
        &mut self,
        request: MotionCancellationRequest,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        device: &mut D,
    ) -> Result<MotionStepOutcome<MotionCancellationStatus>, MotionExecutionError> {
        // Repeated cancellation must not consume the remaining Stop settlement.
        self.inner.require_world_journal_space(WORLD_STOP_RESERVE)?;
        self.inner.cancel(request, snapshot, device)
    }
}

fn world_verification_progress(
    outcome: MotionStepOutcome<DeviceDispatchAck>,
) -> MotionStepOutcome<WorldMotionVerificationProgress> {
    match outcome {
        MotionStepOutcome::Advanced(ack) => {
            MotionStepOutcome::Advanced(WorldMotionVerificationProgress::StopDispatched(ack))
        }
        MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
    }
}

fn visual_allowed(
    world: &WorldExecutionContext,
    stage: WorldMotionCheckStage,
    at: Timestamp,
) -> bool {
    world.visual_selected.is_none_or(|selected| {
        kinetra_core::VisualMotionCheck::evaluate(selected, world.visual_current, stage, at)
            .decision()
            == kinetra_core::VisualMotionCheckDecision::Allowed
    })
}

fn world_failure(stage: ExecutionStage, occurred_at: Timestamp) -> ExecutionTermination {
    ExecutionTermination::Failed {
        stage,
        reason: ExecutionFailureReason::WorldPreconditionFailed,
        occurred_at,
    }
}
fn world_fallback_timing(
    timing: MotionCycleTiming,
) -> Result<MotionFallbackTiming, MotionExecutionError> {
    MotionFallbackTiming::new(
        timing.policy_produced_at(),
        timing.command_evaluated_at(),
        timing.permit_used_at(),
        timing.dispatched_at(),
    )
    .map_err(Into::into)
}

impl MotionExecutionOrchestrator {
    fn record_visual_check(
        &mut self,
        stage: WorldMotionCheckStage,
        at: Timestamp,
    ) -> Result<bool, MotionExecutionError> {
        let Some(world) = self.world else {
            return Ok(true);
        };
        let Some(selected) = world.visual_selected else {
            return Ok(true);
        };
        let current = self
            .calibration_source
            .as_ref()
            .and_then(|source| source.calibration_at(at));
        let check = kinetra_core::VisualMotionCheck::evaluate(selected, current, stage, at);
        self.record(
            world.request.proposal().execution_id(),
            at,
            &ExecutionEventPayload::VisualMotionChecked {
                intent_id: world.request.proposal().intent_id(),
                check,
            },
        )?;
        self.last_visual_checked_at = Some(at);
        Ok(check.decision() == kinetra_core::VisualMotionCheckDecision::Allowed)
    }

    fn require_world_journal_space(&self, required: usize) -> Result<(), MotionExecutionError> {
        if self.recorder.loss().is_some() {
            return Err(MotionExecutionError::Recording(
                crate::RecorderError::ExistingLoss,
            ));
        }
        if self.recorder.capacity() - self.recorder.len() < required
            || self
                .next_event_id
                .checked_add(required as u128 - 1)
                .is_none()
            || self
                .recorder
                .next_sequence()
                .is_none_or(|seq| seq.get().checked_add(required as u64 - 1).is_none())
        {
            return Err(MotionExecutionError::Recording(
                crate::RecorderError::InsufficientCapacity,
            ));
        }
        Ok(())
    }

    pub(super) fn guard_world_activation(
        &mut self,
        request: MotionExecutionRequest,
        at: Timestamp,
    ) -> Result<Option<ExecutionTerminalReceipt>, MotionExecutionError> {
        let Some(world) = self.world else {
            return Ok(None);
        };
        let check = world.profile.check(
            *world.request.proposal().intent(),
            world
                .current
                .ok_or(MotionExecutionError::WorldProjectionRequired)?,
            WorldMotionCheckStage::Admission,
            at,
        );
        self.record(
            request.execution_id(),
            at,
            &ExecutionEventPayload::WorldMotionChecked {
                intent_id: request.intent_id(),
                check,
            },
        )?;
        let visual_allowed = self.record_visual_check(check.stage(), at)?;
        if check.decision() != WorldMotionCheckDecision::Allowed || !visual_allowed {
            if let Some(world) = self.world.as_mut() {
                world.invalidated = true;
            }
            return self
                .terminate(
                    request.execution_id(),
                    request.intent_id(),
                    world_failure(ExecutionStage::IntentSafety, at),
                )
                .map(Some);
        }
        let deadline = world.request.proposal().deadline();
        if !deadline
            .checked_duration_since(at)
            .is_ok_and(|d| !d.is_zero())
        {
            self.record(
                request.execution_id(),
                at,
                &ExecutionEventPayload::DeadlineExceeded {
                    stage: ExecutionStage::Permit,
                    deadline_at: deadline,
                    detected_at: at,
                },
            )?;
            return self
                .fail(
                    request.execution_id(),
                    request.intent_id(),
                    ExecutionStage::Permit,
                    ExecutionFailureReason::DeadlineExceeded,
                    at,
                )
                .map(Some);
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn guard_world_selection<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        timing: MotionCycleTiming,
        device: &mut D,
    ) -> Result<Option<MotionStepOutcome<DeviceDispatchAck>>, MotionExecutionError> {
        let Some(world) = self.world else {
            return Ok(None);
        };
        if world.invalidated {
            return Err(MotionExecutionError::WorldInvalidated);
        }
        let at = timing.policy_produced_at();
        let check = world.profile.check(
            *world.request.proposal().intent(),
            world
                .current
                .ok_or(MotionExecutionError::WorldProjectionRequired)?,
            WorldMotionCheckStage::Command { action_id },
            at,
        );
        self.record(
            world.request.proposal().execution_id(),
            at,
            &ExecutionEventPayload::WorldMotionChecked {
                intent_id: world.request.proposal().intent_id(),
                check,
            },
        )?;
        if let Some(world) = self.world.as_mut() {
            world.checked_at = Some(at);
        }
        let visual_allowed = self.record_visual_check(check.stage(), at)?;
        if check.decision() == WorldMotionCheckDecision::Allowed && visual_allowed {
            if world
                .request
                .proposal()
                .deadline()
                .checked_duration_since(at)
                .is_ok_and(|d| !d.is_zero())
            {
                return Ok(None);
            }
            return self
                .world_deadline_stop(fallback_action_id, snapshot, at, device)
                .map(Some);
        }
        if let Some(world) = self.world.as_mut() {
            world.invalidated = true;
        }
        self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::WorldPrecondition,
            world_failure(ExecutionStage::CommandSafety, at),
            snapshot,
            world_fallback_timing(timing)?,
            device,
        )
        .map(Some)
    }

    pub(super) fn guard_world_handoff<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        fallback_action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        at: Timestamp,
        device: &mut D,
    ) -> Result<Option<MotionStepOutcome<DeviceDispatchAck>>, MotionExecutionError> {
        let Some(world) = self.world else {
            return Ok(None);
        };
        if world.checked_at == Some(at) {
            return Ok(None);
        }
        let check = world.profile.check(
            *world.request.proposal().intent(),
            world
                .current
                .ok_or(MotionExecutionError::WorldProjectionRequired)?,
            WorldMotionCheckStage::Command { action_id },
            at,
        );
        self.record(
            world.request.proposal().execution_id(),
            at,
            &ExecutionEventPayload::WorldMotionChecked {
                intent_id: world.request.proposal().intent_id(),
                check,
            },
        )?;
        let visual_allowed = self.record_visual_check(check.stage(), at)?;
        if check.decision() == WorldMotionCheckDecision::Allowed && visual_allowed {
            if world
                .request
                .proposal()
                .deadline()
                .checked_duration_since(at)
                .is_ok_and(|d| !d.is_zero())
            {
                return Ok(None);
            }
            return self
                .world_deadline_stop(fallback_action_id, snapshot, at, device)
                .map(Some);
        }
        if let Some(world) = self.world.as_mut() {
            world.invalidated = true;
        }
        self.execute_fallback(
            fallback_action_id,
            FallbackTrigger::WorldPrecondition,
            world_failure(ExecutionStage::CommandSafety, at),
            snapshot,
            MotionFallbackTiming::new(at, at, at, at)?,
            device,
        )
        .map(Some)
    }

    fn world_deadline_stop<D: MotionDevice>(
        &mut self,
        action_id: ActionId,
        snapshot: &StateSnapshot<kinetra_core::PlanarPose>,
        at: Timestamp,
        device: &mut D,
    ) -> Result<MotionStepOutcome<DeviceDispatchAck>, MotionExecutionError> {
        let deadline = self
            .world
            .ok_or(MotionExecutionError::WorldProjectionRequired)?
            .request
            .proposal()
            .deadline();
        self.trigger_deadline_fallback_timed(
            super::MotionDeadlineTrigger::new(ExecutionStage::Supervisor, deadline, at),
            action_id,
            snapshot,
            MotionFallbackTiming::new(at, at, at, at)?,
            device,
            &mut super::CycleClock::Fixed,
        )
    }

    pub(super) fn record_world_command(
        &mut self,
        permitted: &PermittedAction<MotionAction>,
        at: Timestamp,
    ) -> Result<(), MotionExecutionError> {
        let Some(world) = self.world else {
            return Ok(());
        };
        let proposal = world.request.proposal();
        self.record(
            proposal.execution_id(),
            at,
            &ExecutionEventPayload::WorldCommandPrepared {
                intent_id: proposal.intent_id(),
                action_id: permitted.action_id(),
                target: proposal.intent().target(),
                action: *permitted.action(),
                prepared_at: at,
            },
        )
    }
}
