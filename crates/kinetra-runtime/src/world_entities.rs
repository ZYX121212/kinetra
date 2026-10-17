//! Fixed-capacity semantic world-entity catalog.
//!
//! The catalog is a read model, not a topic cache: each entity has one
//! retained record, explicit provenance, and a bounded freshness contract.
//! Publication and view assembly never wait for perception or a transport.

use std::{error::Error, fmt};

use kinetra_core::{
    BoundModelStateOutput, EventCreationError, EventId, ExecutionEvent, ExecutionEventPayload,
    ExecutionId, ModelStatePayload, StateSourceId, StateVersion, TimeError, Timestamp,
    WorldEntityId, WorldEntityRecord, WorldSceneRevision,
};

use crate::recording::{BoundedEventRecorder, RecordOutcome, RecorderError};

/// Failure to publish or read a bounded world-entity catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldEntityCatalogError {
    /// Complete recorded frame boundary or entry is invalid.
    Frame(kinetra_core::WorldFrameError),
    /// Explicit absence evidence failed domain validation.
    Invalidation(kinetra_core::WorldEntityInvalidationError),
    /// Frame event identifiers are zero, duplicated or already retained.
    FrameEventIdentity,
    /// Complete model publication evidence failed validation before commit.
    Publication(kinetra_core::WorldModelPublicationError),
    /// Complete visual provenance or independently trusted profile differs.
    VisualPublication(kinetra_core::VisionContractError),
    /// The selected scene no longer matches the catalog revision.
    SceneRevisionMismatch {
        /// Revision captured with the selection.
        selected: WorldSceneRevision,
        /// Current catalog revision.
        current: WorldSceneRevision,
    },
    /// A selected entity is absent from the retained scene.
    AbsentEntity(WorldEntityId),
    /// The selected entity's values or provenance differ from retained evidence.
    SelectionMismatch(WorldEntityId),
    /// A zero-capacity catalog cannot retain entities.
    ZeroCapacity,
    /// No slot remains for a newly observed entity.
    CapacityExhausted,
    /// An empty perception frame cannot advance the scene.
    EmptyFrame,
    /// The same entity appears more than once in one perception frame.
    DuplicateFrameEntity(WorldEntityId),
    /// A record differs from the frame or bound input observation instant.
    FrameTimeMismatch {
        /// Observation instant established by the frame or bound model input.
        expected: Timestamp,
        /// Observation instant carried by the conflicting record.
        actual: Timestamp,
    },
    /// A source differs from the retained owner or configured model producer.
    SourceMismatch {
        /// Entity whose ownership was violated.
        entity_id: WorldEntityId,
        /// Source that owns the retained record.
        expected: StateSourceId,
        /// Source carried by the attempted record.
        actual: StateSourceId,
    },
    /// A publication would repeat or regress the entity version.
    VersionRegression {
        /// Entity whose version was rejected.
        entity_id: WorldEntityId,
        /// Retained source-local version.
        retained: StateVersion,
        /// Attempted source-local version.
        attempted: StateVersion,
    },
    /// A publication uses an observation time before the retained record.
    ObservationTimeRegression {
        /// Entity whose observation time was rejected.
        entity_id: WorldEntityId,
        /// Retained observation time.
        retained: Timestamp,
        /// Attempted observation time.
        attempted: Timestamp,
    },
    /// Retained and attempted observations use incomparable clocks.
    InvalidObservationTime(TimeError),
    /// The scene revision cannot advance without wrapping.
    RevisionExhausted,
    /// The requested view time cannot be compared with an entity record.
    InvalidReadTime {
        /// Entity whose clock could not be compared.
        entity_id: WorldEntityId,
        /// Underlying time comparison failure.
        error: TimeError,
    },
    /// One entity was stale at the requested view time.
    StaleEntity {
        /// Entity that failed the freshness requirement.
        entity_id: WorldEntityId,
    },
    /// A perception result extends freshness beyond its input or payload.
    ModelValidityExtended {
        /// Entity with an unsupported validity deadline.
        entity_id: WorldEntityId,
        /// Effective exclusive deadline of the consumed observation and payload.
        input_valid_until: Timestamp,
        /// Deadline claimed by the perception result.
        attempted_valid_until: Timestamp,
    },
    /// The catalog was not committed because Episode recording failed.
    Recording(RecorderError),
}

impl fmt::Display for WorldEntityCatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VisualPublication(error) => {
                write!(formatter, "visual publication rejected: {error}")
            }
            Self::Invalidation(error) => write!(formatter, "World invalidation rejected: {error}"),
            Self::Frame(error) => write!(formatter, "World frame evidence failed: {error}"),
            Self::FrameEventIdentity => {
                formatter.write_str("World frame event identity is invalid or duplicated")
            }
            Self::Publication(error) => {
                write!(formatter, "World publication evidence failed: {error}")
            }
            Self::SceneRevisionMismatch { selected, current } => write!(
                formatter,
                "selected World scene revision {selected:?} differs from current {current:?}"
            ),
            Self::AbsentEntity(entity_id) => {
                write!(formatter, "selected world entity {entity_id} is absent")
            }
            Self::SelectionMismatch(entity_id) => write!(
                formatter,
                "selected world entity {entity_id} differs from retained evidence"
            ),
            Self::ZeroCapacity => {
                formatter.write_str("world entity catalog capacity must be non-zero")
            }
            Self::CapacityExhausted => {
                formatter.write_str("world entity catalog capacity is exhausted")
            }
            Self::EmptyFrame => formatter.write_str("world entity perception frame is empty"),
            Self::DuplicateFrameEntity(entity_id) => {
                write!(
                    formatter,
                    "world entity {entity_id} appears twice in one frame"
                )
            }
            Self::FrameTimeMismatch { expected, actual } => write!(
                formatter,
                "world entity frame time mismatch: expected {expected:?}, got {actual:?}"
            ),
            Self::SourceMismatch {
                entity_id,
                expected,
                actual,
            } => write!(
                formatter,
                "world entity {entity_id} belongs to {expected}, not {actual}"
            ),
            Self::VersionRegression {
                entity_id,
                retained,
                attempted,
            } => write!(
                formatter,
                "world entity {entity_id} version regressed from {} to {}",
                retained.get(),
                attempted.get()
            ),
            Self::ObservationTimeRegression {
                entity_id,
                retained,
                attempted,
            } => write!(
                formatter,
                "world entity {entity_id} observation regressed from {}ns to {}ns",
                retained.as_nanos(),
                attempted.as_nanos()
            ),
            Self::InvalidObservationTime(error) => {
                write!(formatter, "invalid world observation time: {error}")
            }
            Self::RevisionExhausted => formatter.write_str("world scene revision is exhausted"),
            Self::InvalidReadTime { entity_id, error } => {
                write!(
                    formatter,
                    "world entity {entity_id} read time is invalid: {error}"
                )
            }
            Self::StaleEntity { entity_id } => {
                write!(formatter, "world entity {entity_id} is stale")
            }
            Self::ModelValidityExtended {
                entity_id,
                input_valid_until,
                attempted_valid_until,
            } => {
                write!(
                    formatter,
                    "world entity {entity_id} validity {attempted_valid_until:?} exceeds model input validity {input_valid_until:?}"
                )
            }
            Self::Recording(error) => {
                write!(
                    formatter,
                    "world entity publication recording failed: {error}"
                )
            }
        }
    }
}

impl Error for WorldEntityCatalogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::VisualPublication(error) => Some(error),
            Self::Frame(error) => Some(error),
            Self::Invalidation(error) => Some(error),
            Self::Publication(error) => Some(error),
            Self::InvalidObservationTime(error) | Self::InvalidReadTime { error, .. } => {
                Some(error)
            }
            Self::FrameEventIdentity
            | Self::SceneRevisionMismatch { .. }
            | Self::AbsentEntity(_)
            | Self::SelectionMismatch(_)
            | Self::ZeroCapacity
            | Self::CapacityExhausted
            | Self::EmptyFrame
            | Self::DuplicateFrameEntity(_)
            | Self::FrameTimeMismatch { .. }
            | Self::SourceMismatch { .. }
            | Self::VersionRegression { .. }
            | Self::ObservationTimeRegression { .. }
            | Self::RevisionExhausted
            | Self::StaleEntity { .. }
            | Self::ModelValidityExtended { .. } => None,
            Self::Recording(error) => Some(error),
        }
    }
}

/// A fixed-capacity single-writer catalog of semantic world entities.
/// Invalidated identities retain their source/version slot until a newer observation;
/// capacity bounds historical identities as well as currently visible entities.
#[derive(Debug)]
pub struct WorldEntityCatalog<const CAPACITY: usize> {
    scene_revision: WorldSceneRevision,
    slots: Box<[Option<WorldEntityRecord>]>,
    // Absence retains ownership/version history in the same bounded slot.
    invalidated_at: Box<[Option<Timestamp>]>,
}

impl<const CAPACITY: usize> WorldEntityCatalog<CAPACITY> {
    /// Creates an empty preallocated catalog.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityCatalogError::ZeroCapacity`] when `CAPACITY` is
    /// zero.
    pub fn new() -> Result<Self, WorldEntityCatalogError> {
        if CAPACITY == 0 {
            return Err(WorldEntityCatalogError::ZeroCapacity);
        }
        let slots = (0..CAPACITY)
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Ok(Self {
            scene_revision: WorldSceneRevision::FIRST,
            slots,
            invalidated_at: vec![None; CAPACITY].into_boxed_slice(),
        })
    }

    /// Publishes a newer record or inserts a new entity.
    ///
    /// # Errors
    ///
    /// Returns a typed ownership, version, clock, capacity, or revision error.
    /// Rejected publications do not mutate the catalog or scene revision.
    pub fn publish(
        &mut self,
        record: WorldEntityRecord,
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        let revision = self.validate_frame(&[record])?;
        self.commit_frame([record], revision);
        Ok(revision)
    }

    /// Records an explicit owner-local absence atomically before changing visibility.
    ///
    /// Selection must exactly match the current visible record/revision. Full old
    /// provenance, reason and time are retained in one bounded journal event. The
    /// slot stays reserved for this identity/source/version; no silent eviction or
    /// reuse is allowed. Reappearance needs a newer version from the same source
    /// acquired at or after absence. No allocation, device call or inference wait
    /// occurs. Detector failure alone does not call this trusted-owner entry point.
    /// # Errors
    /// Rejects stale/substituted selections, invalid IDs/time, duplicate events,
    /// exhausted revisions or insufficient loss-free journal space without mutation.
    pub fn invalidate_with_full_recording(
        &mut self,
        selection: kinetra_core::WorldEntitySelection,
        reason: kinetra_core::WorldEntityInvalidationReason,
        invalidated_at: Timestamp,
        event_id: EventId,
        execution_id: ExecutionId,
        recorder: &mut BoundedEventRecorder,
    ) -> Result<kinetra_core::WorldEntityInvalidation, WorldEntityCatalogError> {
        let revision = self
            .scene_revision
            .checked_next()
            .map_err(|_| WorldEntityCatalogError::RevisionExhausted)?;
        let invalidation =
            kinetra_core::WorldEntityInvalidation::new(selection, revision, reason, invalidated_at)
                .map_err(WorldEntityCatalogError::Invalidation)?;
        let index = self.validate_invalidation(&invalidation)?;
        if event_id.as_u128() == 0
            || execution_id.as_u128() == 0
            || recorder.episode_id().as_u128() == 0
            || recorder.events().any(|event| event.event_id() == event_id)
        {
            return Err(WorldEntityCatalogError::FrameEventIdentity);
        }
        if let Some(last) = recorder.events().last() {
            invalidated_at
                .checked_duration_since(last.recorded_at())
                .map_err(WorldEntityCatalogError::InvalidObservationTime)?;
        }
        let sequence = recorder
            .next_sequence()
            .ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?;
        let event = ExecutionEvent::new(
            event_id,
            recorder.episode_id(),
            execution_id,
            sequence,
            invalidated_at,
            ExecutionEventPayload::WorldEntityInvalidated { invalidation },
        )
        .map_err(|error| WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(error)))?;
        recorder
            .record_batch(&[event])
            .map_err(WorldEntityCatalogError::Recording)?;
        self.invalidated_at[index] = Some(invalidated_at);
        self.scene_revision = revision;
        Ok(invalidation)
    }

    fn validate_invalidation(
        &self,
        invalidation: &kinetra_core::WorldEntityInvalidation,
    ) -> Result<usize, WorldEntityCatalogError> {
        let selection = invalidation.selection();
        if selection.scene_revision() != self.scene_revision {
            return Err(WorldEntityCatalogError::SceneRevisionMismatch {
                selected: selection.scene_revision(),
                current: self.scene_revision,
            });
        }
        let record = self.get(selection.record().entity_id()).ok_or(
            WorldEntityCatalogError::AbsentEntity(selection.record().entity_id()),
        )?;
        if record != selection.record() {
            return Err(WorldEntityCatalogError::SelectionMismatch(
                record.entity_id(),
            ));
        }
        self.slots
            .iter()
            .position(|slot| *slot == Some(record))
            .ok_or(WorldEntityCatalogError::AbsentEntity(record.entity_id()))
    }

    pub(crate) fn replay_invalidation(
        &mut self,
        invalidation: &kinetra_core::WorldEntityInvalidation,
    ) -> Result<(), WorldEntityCatalogError> {
        let index = self.validate_invalidation(invalidation)?;
        self.invalidated_at[index] = Some(invalidation.invalidated_at());
        self.scene_revision = invalidation.revision();
        Ok(())
    }

    /// Publishes one bounded perception frame atomically.
    ///
    /// Every record is validated against the current catalog before any slot
    /// or scene revision is changed. Frames larger than the catalog capacity
    /// are rejected before inspecting records, bounding validation work by
    /// `CAPACITY`. A frame must contain at least one record,
    /// must not repeat an entity, and all records must share the same
    /// observation instant. A successful frame advances the scene revision
    /// exactly once, so readers never observe a partially committed frame.
    ///
    /// # Errors
    ///
    /// Returns a typed validation, ownership, capacity, clock, or revision
    /// error. Failed frames are atomic and leave the catalog unchanged.
    pub fn publish_frame<const COUNT: usize>(
        &mut self,
        records: [WorldEntityRecord; COUNT],
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        let next_revision = self.validate_frame(&records)?;
        self.commit_frame(records, next_revision);
        Ok(next_revision)
    }

    /// Publishes a perception frame and its compact provenance together.
    ///
    /// The recorder must have loss-free history and enough free slots for the
    /// whole frame. No history is overwritten. Validation completes before
    /// either the catalog or recorder changes; success advances the scene
    /// revision once and assigns contiguous event sequences in array order.
    /// Geometry and bulk bytes are not copied into events. This uses fixed-size
    /// temporary storage and does not allocate or wait. Event provenance does
    /// not encode frame boundaries for downstream scene reconstruction.
    ///
    /// # Errors
    ///
    /// Returns frame validation or recording errors. Every rejection preserves
    /// catalog values, revision, retained events, sequence and loss counters.
    pub fn publish_frame_with_recording<const COUNT: usize>(
        &mut self,
        records: [WorldEntityRecord; COUNT],
        event_ids: [EventId; COUNT],
        recorder: &mut BoundedEventRecorder,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        let next_revision = self.validate_frame(&records)?;
        let mut sequence = recorder.next_sequence();
        let make_event = |index: usize, sequence| {
            let record = records[index];
            ExecutionEvent::new(
                event_ids[index],
                recorder.episode_id(),
                execution_id,
                sequence,
                recorded_at,
                ExecutionEventPayload::WorldEntityPublished {
                    entity_id: record.entity_id(),
                    class: record.class(),
                    confidence: record.confidence(),
                    source: record.source(),
                    version: record.version(),
                    observed_at: record.observed_at(),
                    valid_until: record.valid_until(),
                },
            )
            .map_err(|error| WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(error)))
        };
        let first = make_event(
            0,
            sequence.ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?,
        )?;
        let mut events = [first; COUNT];
        for (index, event) in events.iter_mut().enumerate() {
            let current = sequence.ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?;
            *event = make_event(index, current)?;
            sequence = current.checked_next().ok();
        }
        recorder
            .record_batch(&events)
            .map_err(WorldEntityCatalogError::Recording)?;
        self.commit_frame(records, next_revision);
        Ok(next_revision)
    }

    /// Records complete frame entries and their final commit before catalog visibility.
    ///
    /// Frames are incremental: untouched entities remain retained. At most the
    /// compiled World frame bound is accepted. All geometry/provenance stays small;
    /// bulk bytes are absent. Validation and capacity/sequence checks finish before
    /// recorder or catalog mutation. No history overwrite, allocation or wait occurs.
    /// This bounded publication path is not a hard-real-time scheduling claim.
    ///
    /// # Errors
    /// Rejects ordinary frame validation, malformed entries/IDs and insufficient
    /// loss-free journal capacity for the whole frame including its commit event.
    pub fn publish_frame_with_full_recording<const COUNT: usize>(
        &mut self,
        records: [WorldEntityRecord; COUNT],
        event_ids: [EventId; COUNT],
        commit_id: EventId,
        recorder: &mut BoundedEventRecorder,
        execution_id: ExecutionId,
        published_at: Timestamp,
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        if COUNT > kinetra_core::MAX_WORLD_FRAME_ENTITIES {
            return Err(WorldEntityCatalogError::Frame(
                kinetra_core::WorldFrameError::Count,
            ));
        }
        if execution_id.as_u128() == 0 || recorder.episode_id().as_u128() == 0 {
            return Err(WorldEntityCatalogError::FrameEventIdentity);
        }
        if let Some(last) = recorder.events().last() {
            published_at
                .checked_duration_since(last.recorded_at())
                .map_err(|error| {
                    WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(
                        EventCreationError::InvalidRecordedTime(error),
                    ))
                })?;
        }
        let revision = self.validate_frame(&records)?;
        let frame = kinetra_core::WorldFrameMetadata::new(
            commit_id,
            self.scene_revision,
            revision,
            u32::try_from(COUNT).map_err(|_| {
                WorldEntityCatalogError::Frame(kinetra_core::WorldFrameError::Count)
            })?,
            published_at,
        )
        .map_err(WorldEntityCatalogError::Frame)?;
        for (index, event_id) in event_ids.iter().enumerate() {
            if event_id.as_u128() == 0
                || *event_id == commit_id
                || event_ids[..index].contains(event_id)
                || recorder.events().any(|event| event.event_id() == *event_id)
            {
                return Err(WorldEntityCatalogError::FrameEventIdentity);
            }
        }
        if recorder.events().any(|event| event.event_id() == commit_id) {
            return Err(WorldEntityCatalogError::FrameEventIdentity);
        }
        let mut sequence = recorder.next_sequence();
        let make = |index: usize, sequence| {
            let entry = kinetra_core::WorldFrameEntity::new(
                frame,
                u32::try_from(index).map_err(|_| {
                    WorldEntityCatalogError::Frame(kinetra_core::WorldFrameError::Count)
                })?,
                records[index],
            )
            .map_err(WorldEntityCatalogError::Frame)?;
            ExecutionEvent::new(
                event_ids[index],
                recorder.episode_id(),
                execution_id,
                sequence,
                published_at,
                ExecutionEventPayload::WorldFrameEntity { entry },
            )
            .map_err(|e| WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(e)))
        };
        let first_sequence = sequence.ok_or(WorldEntityCatalogError::Recording(
            RecorderError::SequenceExhausted,
        ))?;
        let first = make(0, first_sequence)?;
        let mut events = [first; COUNT];
        for (index, event) in events.iter_mut().enumerate() {
            let current = sequence.ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?;
            *event = make(index, current)?;
            sequence = current.checked_next().ok();
        }
        let commit = ExecutionEvent::new(
            commit_id,
            recorder.episode_id(),
            execution_id,
            sequence.ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?,
            published_at,
            ExecutionEventPayload::WorldFrameCommitted { frame },
        )
        .map_err(|e| WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(e)))?;
        recorder
            .record_batch_with_final(&events, &commit)
            .map_err(WorldEntityCatalogError::Recording)?;
        self.commit_frame(records, revision);
        Ok(revision)
    }

    /// Publishes a model-derived frame tied to one input observation.
    ///
    /// This local adapter path accepts a typed result for exactly one state
    /// field, such as camera-frame metadata with an opaque payload handle. Each
    /// entity must retain that field's acquisition time and may only shorten its
    /// validity, including any earlier adapter payload deadline. The configured
    /// perception producer must match every entity,
    /// including new ones. Recording must follow inference completion and every
    /// entity must still be fresh then. Execution identity comes from the bound
    /// request. Successful publication records the entire frame atomically.
    ///
    /// This validates result provenance; it does not authenticate a model or
    /// prove inference occurred. The trusted inference owner must supply its
    /// validated result and configured producer. Compact entity events do not
    /// serialize the model envelope or input handles.
    ///
    /// # Errors
    ///
    /// Returns source, observation-time, validity, freshness, frame or recording
    /// errors. Rejection preserves the catalog and recorder without mutation.
    pub fn publish_model_frame_with_recording<P, const COUNT: usize>(
        &mut self,
        result: &BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>,
        producer: StateSourceId,
        event_ids: [EventId; COUNT],
        recorder: &mut BoundedEventRecorder,
        recorded_at: Timestamp,
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError>
    where
        P: ModelStatePayload<1>,
    {
        Self::validate_model_result(result, producer, recorded_at)?;
        self.publish_frame_with_recording(
            *result.output(),
            event_ids,
            recorder,
            result.input().input().execution_id(),
            recorded_at,
        )
    }

    /// Publishes a model frame and returns complete fixed-size provenance witnesses.
    ///
    /// Witness validation happens before catalog or recorder mutation. Each witness
    /// retains exact geometry, committed scene revision, model/inference identities,
    /// one-field input lineage and timing. Bulk bytes are never copied. The original
    /// compact publication recorder remains atomic; consumers can bind the complete
    /// witness into their own execution Episode without changing inference identity.
    ///
    /// # Errors
    /// Returns publication validation or ordinary model-frame/recording errors.
    pub fn publish_model_frame_with_evidence<P, const COUNT: usize>(
        &mut self,
        result: &BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>,
        producer: StateSourceId,
        event_ids: [EventId; COUNT],
        recorder: &mut BoundedEventRecorder,
        recorded_at: Timestamp,
    ) -> Result<[kinetra_core::WorldModelPublication; COUNT], WorldEntityCatalogError>
    where
        P: ModelStatePayload<1>,
    {
        let witnesses = self.model_witnesses(result, recorded_at)?;
        self.publish_model_frame_with_recording(
            result,
            producer,
            event_ids,
            recorder,
            recorded_at,
        )?;
        Ok(witnesses)
    }

    /// Records an entire model-derived incremental frame and its commit atomically.
    ///
    /// Returns complete selected-entity model witnesses while the source recorder
    /// retains every frame entry and its explicit visibility boundary. Producer,
    /// lineage, timing and whole-frame checks precede mutation. This synchronous
    /// publication consumes an already available result; it never runs inference.
    ///
    /// # Errors
    /// Rejects provenance, frame, identity, count and loss-free recorder errors,
    /// preserving catalog and source history without a partial frame.
    pub fn publish_model_frame_with_full_recording<P, const COUNT: usize>(
        &mut self,
        result: &BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>,
        producer: StateSourceId,
        event_ids: [EventId; COUNT],
        commit_id: EventId,
        recorder: &mut BoundedEventRecorder,
        published_at: Timestamp,
    ) -> Result<[kinetra_core::WorldModelPublication; COUNT], WorldEntityCatalogError>
    where
        P: ModelStatePayload<1>,
    {
        Self::validate_model_result(result, producer, published_at)?;
        let witnesses = self.model_witnesses(result, published_at)?;
        self.publish_frame_with_full_recording(
            *result.output(),
            event_ids,
            commit_id,
            recorder,
            result.input().input().execution_id(),
            published_at,
        )?;
        Ok(witnesses)
    }

    fn model_witnesses<P, const COUNT: usize>(
        &self,
        result: &BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>,
        recorded_at: Timestamp,
    ) -> Result<[kinetra_core::WorldModelPublication; COUNT], WorldEntityCatalogError>
    where
        P: ModelStatePayload<1>,
    {
        let revision = self.validate_frame(result.output())?;
        let input = kinetra_core::ModelStateTransportInput::from_input(result.input().input())
            .map_err(|_| {
                WorldEntityCatalogError::Publication(
                    kinetra_core::WorldModelPublicationError::InputLineage,
                )
            })?;
        let make = |record| {
            kinetra_core::WorldModelPublication::new(
                kinetra_core::WorldEntitySelection::new(record, revision),
                input,
                result.completed_at(),
                recorded_at,
                result.input().payload_valid_until(),
            )
            .map_err(WorldEntityCatalogError::Publication)
        };
        let first = make(result.output()[0])?;
        let mut witnesses = [first; COUNT];
        for (witness, record) in witnesses.iter_mut().zip(result.output()) {
            *witness = make(*record)?;
        }
        Ok(witnesses)
    }

    /// Atomically records visual witness, full entity entry and frame commit.
    ///
    /// Accepts an already completed, exactly two-role visual result. Trusted
    /// profile, original payload, projection, freshness, monotonic versions,
    /// event identity and loss-free capacity are checked before visibility.
    /// Three small events are retained together; bulk bytes are never read or
    /// copied here, and the owner never waits for a model. Untouched entities
    /// remain retained. A rejected detection is not an implicit deletion.
    /// # Errors
    /// Rejects invalid/substituted/stale results or journal preflight failures
    /// without changing catalog, revision, sequences, events or loss counters.
    pub fn publish_visual_frame_with_full_recording<P>(
        &mut self,
        result: &BoundModelStateOutput<P, kinetra_core::VisualProjectionEvidence, 2>,
        profile: &kinetra_core::VisualPublicationProfile,
        event_ids: [EventId; 3],
        recorder: &mut BoundedEventRecorder,
        published_at: Timestamp,
    ) -> Result<kinetra_core::WorldVisualPublication, WorldEntityCatalogError>
    where
        P: kinetra_core::VisualModelStatePayload,
    {
        use kinetra_core::{
            VisionContractError, WorldFrameEntity, WorldFrameMetadata, WorldVisualPublication,
        };
        let reject = WorldEntityCatalogError::VisualPublication;
        let projection = *result.output();
        let payload = result.input().payload();
        if projection.preparation() != payload.preparation_evidence()
            || projection.calibration() != payload.calibration_evidence()
            || payload.visual_fields() != profile.fields
        {
            return Err(reject(VisionContractError::PublicationLineage));
        }
        if let Some(deadline) = result.input().payload_valid_until() {
            if deadline.domain() != projection.record().valid_until().domain()
                || projection.record().valid_until().as_nanos() > deadline.as_nanos()
            {
                return Err(reject(VisionContractError::ExtendedValidity));
            }
        }
        let record = projection.record();
        let revision = self.validate_frame(&[record])?;
        let input = kinetra_core::ModelStateTransportInput::from_input(result.input().input())
            .map_err(|_| reject(VisionContractError::PublicationLineage))?;
        let witness = WorldVisualPublication::new(
            kinetra_core::WorldEntitySelection::new(record, revision),
            input,
            projection,
            profile.model.artifact_digest(),
            profile.fields,
            result.completed_at(),
            published_at,
        )
        .map_err(reject)?;
        witness.validate_profile(profile).map_err(reject)?;
        if recorder.episode_id().as_u128() == 0 || input.execution_id().as_u128() == 0 {
            return Err(WorldEntityCatalogError::FrameEventIdentity);
        }
        for (index, id) in event_ids.iter().enumerate() {
            if id.as_u128() == 0
                || event_ids[..index].contains(id)
                || recorder.events().any(|event| event.event_id() == *id)
            {
                return Err(WorldEntityCatalogError::FrameEventIdentity);
            }
        }
        if let Some(last) = recorder.events().last() {
            published_at
                .checked_duration_since(last.recorded_at())
                .map_err(WorldEntityCatalogError::InvalidObservationTime)?;
        }
        let frame =
            WorldFrameMetadata::new(event_ids[2], self.scene_revision, revision, 1, published_at)
                .map_err(WorldEntityCatalogError::Frame)?;
        let entry =
            WorldFrameEntity::new(frame, 0, record).map_err(WorldEntityCatalogError::Frame)?;
        let payloads = [
            ExecutionEventPayload::WorldVisualPublicationBound {
                publication: witness,
            },
            ExecutionEventPayload::WorldFrameEntity { entry },
            ExecutionEventPayload::WorldFrameCommitted { frame },
        ];
        let mut sequence = recorder.next_sequence();
        let make = |index, sequence| {
            ExecutionEvent::new(
                event_ids[index],
                recorder.episode_id(),
                input.execution_id(),
                sequence,
                published_at,
                payloads[index],
            )
            .map_err(|e| WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(e)))
        };
        let first = make(
            0,
            sequence.ok_or(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ))?,
        )?;
        let mut events = [first; 3];
        for (index, event) in events.iter_mut().enumerate() {
            *event = make(
                index,
                sequence.ok_or(WorldEntityCatalogError::Recording(
                    RecorderError::SequenceExhausted,
                ))?,
            )?;
            sequence = sequence.and_then(|value| value.checked_next().ok());
        }
        recorder
            .record_batch(&events)
            .map_err(WorldEntityCatalogError::Recording)?;
        self.commit_frame([record], revision);
        Ok(witness)
    }

    fn validate_model_result<P, const COUNT: usize>(
        result: &BoundModelStateOutput<P, [WorldEntityRecord; COUNT], 1>,
        producer: StateSourceId,
        recorded_at: Timestamp,
    ) -> Result<(), WorldEntityCatalogError>
    where
        P: ModelStatePayload<1>,
    {
        Self::validate_frame_capacity::<COUNT>()?;
        recorded_at
            .checked_duration_since(result.completed_at())
            .map_err(|error| {
                WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(
                    EventCreationError::InvalidRecordedTime(error),
                ))
            })?;
        let input = result.input().input();
        let observation = input.state().lineage().fields()[0];
        let mut input_valid_until = observation.valid_until();
        if let Some(payload_valid_until) = result.input().payload_valid_until() {
            payload_valid_until
                .checked_duration_since(observation.observed_at())
                .map_err(WorldEntityCatalogError::InvalidObservationTime)?;
            if payload_valid_until.as_nanos() < input_valid_until.as_nanos() {
                input_valid_until = payload_valid_until;
            }
        }
        for record in result.output() {
            if record.source() != producer {
                return Err(WorldEntityCatalogError::SourceMismatch {
                    entity_id: record.entity_id(),
                    expected: producer,
                    actual: record.source(),
                });
            }
            if record.observed_at() != observation.observed_at() {
                return Err(WorldEntityCatalogError::FrameTimeMismatch {
                    expected: observation.observed_at(),
                    actual: record.observed_at(),
                });
            }
            // Record construction and exact acquisition-time equality establish
            // the shared clock domain before comparing validity instants.
            if record.valid_until().as_nanos() > input_valid_until.as_nanos() {
                return Err(WorldEntityCatalogError::ModelValidityExtended {
                    entity_id: record.entity_id(),
                    input_valid_until,
                    attempted_valid_until: record.valid_until(),
                });
            }
            if record.is_stale_at(recorded_at).map_err(|error| {
                WorldEntityCatalogError::InvalidReadTime {
                    entity_id: record.entity_id(),
                    error,
                }
            })? {
                return Err(WorldEntityCatalogError::StaleEntity {
                    entity_id: record.entity_id(),
                });
            }
        }
        Ok(())
    }

    fn validate_frame(
        &self,
        records: &[WorldEntityRecord],
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        if records.len() > CAPACITY {
            return Err(WorldEntityCatalogError::CapacityExhausted);
        }
        let first = records.first().ok_or(WorldEntityCatalogError::EmptyFrame)?;
        let frame_time = first.observed_at();
        let mut new_entities = 0usize;

        for (index, record) in records.iter().copied().enumerate() {
            if record.observed_at() != frame_time {
                return Err(WorldEntityCatalogError::FrameTimeMismatch {
                    expected: frame_time,
                    actual: record.observed_at(),
                });
            }
            if records[..index]
                .iter()
                .any(|previous| previous.entity_id() == record.entity_id())
            {
                return Err(WorldEntityCatalogError::DuplicateFrameEntity(
                    record.entity_id(),
                ));
            }

            if let Some(retained) = self
                .slots
                .iter()
                .flatten()
                .copied()
                .find(|retained| retained.entity_id() == record.entity_id())
            {
                self.validate_replacement(retained, record)?;
            } else {
                new_entities = new_entities
                    .checked_add(1)
                    .ok_or(WorldEntityCatalogError::CapacityExhausted)?;
            }
        }

        let free_slots = self.slots.iter().filter(|slot| slot.is_none()).count();
        if new_entities > free_slots {
            return Err(WorldEntityCatalogError::CapacityExhausted);
        }
        let next_revision = self
            .scene_revision
            .checked_next()
            .map_err(|_| WorldEntityCatalogError::RevisionExhausted)?;

        Ok(next_revision)
    }

    fn validate_frame_capacity<const COUNT: usize>() -> Result<(), WorldEntityCatalogError> {
        if COUNT > CAPACITY {
            return Err(WorldEntityCatalogError::CapacityExhausted);
        }
        Ok(())
    }

    pub(crate) fn replay_frame(
        &mut self,
        records: &[WorldEntityRecord],
    ) -> Result<WorldSceneRevision, WorldEntityCatalogError> {
        let revision = self.validate_frame(records)?;
        for &record in records {
            self.commit_frame([record], revision);
        }
        Ok(revision)
    }

    fn commit_frame<const COUNT: usize>(
        &mut self,
        records: [WorldEntityRecord; COUNT],
        next_revision: WorldSceneRevision,
    ) {
        for record in records {
            let index = self
                .slots
                .iter()
                .position(|slot| slot.is_some_and(|old| old.entity_id() == record.entity_id()))
                .or_else(|| self.slots.iter().position(Option::is_none));
            if let Some(index) = index {
                self.slots[index] = Some(record);
                self.invalidated_at[index] = None;
            }
        }
        self.scene_revision = next_revision;
    }

    fn validate_replacement(
        &self,
        retained: WorldEntityRecord,
        record: WorldEntityRecord,
    ) -> Result<(), WorldEntityCatalogError> {
        if retained.source() != record.source() {
            return Err(WorldEntityCatalogError::SourceMismatch {
                entity_id: record.entity_id(),
                expected: retained.source(),
                actual: record.source(),
            });
        }
        if record.version() <= retained.version() {
            return Err(WorldEntityCatalogError::VersionRegression {
                entity_id: record.entity_id(),
                retained: retained.version(),
                attempted: record.version(),
            });
        }
        if let Some(at) = self
            .slots
            .iter()
            .position(|slot| *slot == Some(retained))
            .and_then(|index| self.invalidated_at[index])
        {
            record
                .observed_at()
                .checked_duration_since(at)
                .map_err(|error| match error {
                    TimeError::BeforeStart { .. } => {
                        WorldEntityCatalogError::ObservationTimeRegression {
                            entity_id: record.entity_id(),
                            retained: at,
                            attempted: record.observed_at(),
                        }
                    }
                    _ => WorldEntityCatalogError::InvalidObservationTime(error),
                })?;
        }
        match record
            .observed_at()
            .checked_duration_since(retained.observed_at())
        {
            Ok(_) => Ok(()),
            Err(TimeError::BeforeStart { .. }) => {
                Err(WorldEntityCatalogError::ObservationTimeRegression {
                    entity_id: record.entity_id(),
                    retained: retained.observed_at(),
                    attempted: record.observed_at(),
                })
            }
            Err(error) => Err(WorldEntityCatalogError::InvalidObservationTime(error)),
        }
    }

    /// Publishes an entity and appends only its compact provenance to an
    /// Episode recorder. Geometry and bulk perception bytes remain in the
    /// catalog.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityCatalogError`] when publication validation, time
    /// ordering, or Episode recording fails. Rejected calls do not mutate the
    /// catalog.
    pub fn publish_with_recording(
        &mut self,
        record: WorldEntityRecord,
        recorder: &mut BoundedEventRecorder,
        event_id: EventId,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
    ) -> Result<(WorldSceneRevision, RecordOutcome), WorldEntityCatalogError> {
        if recorder.is_sequence_exhausted() {
            return Err(WorldEntityCatalogError::Recording(
                RecorderError::SequenceExhausted,
            ));
        }
        recorded_at
            .checked_duration_since(record.observed_at())
            .map_err(|error| {
                WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(
                    EventCreationError::InvalidRecordedTime(error),
                ))
            })?;
        let payload = ExecutionEventPayload::WorldEntityPublished {
            entity_id: record.entity_id(),
            class: record.class(),
            confidence: record.confidence(),
            source: record.source(),
            version: record.version(),
            observed_at: record.observed_at(),
            valid_until: record.valid_until(),
        };
        let revision = self.publish(record)?;
        let outcome = recorder
            .record(event_id, execution_id, recorded_at, payload)
            .map_err(WorldEntityCatalogError::Recording)?;
        Ok((revision, outcome))
    }

    /// Revalidates a selected entity against the current scene at decision time.
    ///
    /// The captured scene revision and complete typed record must still match.
    /// The entity must also be fresh at `at`, using its original observation
    /// clock. An unrelated scene update invalidates the selection too; callers
    /// must read and select again rather than substitute a newer revision.
    /// This is a bounded, read-only check. It grants no execution authority,
    /// reserves no device, and does not establish collision or workspace safety.
    ///
    /// # Errors
    ///
    /// Returns revision, absence, selection, clock or freshness errors without
    /// mutating the catalog. A successful return is evidence at `at`, not a
    /// lease protecting the selection from later updates.
    pub fn validate_selection(
        &self,
        selected: WorldEntityRecord,
        scene_revision: WorldSceneRevision,
        at: Timestamp,
    ) -> Result<WorldEntityRecord, WorldEntityCatalogError> {
        if scene_revision != self.scene_revision {
            return Err(WorldEntityCatalogError::SceneRevisionMismatch {
                selected: scene_revision,
                current: self.scene_revision,
            });
        }
        let retained = self
            .get(selected.entity_id())
            .ok_or(WorldEntityCatalogError::AbsentEntity(selected.entity_id()))?;
        if retained != selected {
            return Err(WorldEntityCatalogError::SelectionMismatch(
                selected.entity_id(),
            ));
        }
        if retained
            .is_stale_at(at)
            .map_err(|error| WorldEntityCatalogError::InvalidReadTime {
                entity_id: retained.entity_id(),
                error,
            })?
        {
            return Err(WorldEntityCatalogError::StaleEntity {
                entity_id: retained.entity_id(),
            });
        }
        Ok(retained)
    }

    /// Returns the retained record, whether fresh or stale.
    #[must_use]
    pub fn get(&self, entity_id: WorldEntityId) -> Option<WorldEntityRecord> {
        self.visible_records()
            .find(|record| record.entity_id() == entity_id)
    }

    fn visible_records(&self) -> impl Iterator<Item = WorldEntityRecord> + '_ {
        self.slots
            .iter()
            .zip(self.invalidated_at.iter())
            .filter_map(|(record, absent)| if absent.is_none() { *record } else { None })
    }

    /// Returns the current accepted scene revision.
    #[must_use]
    pub const fn scene_revision(&self) -> WorldSceneRevision {
        self.scene_revision
    }

    /// Returns the number of currently visible entities, excluding retained absence.
    #[must_use]
    pub fn len(&self) -> usize {
        self.visible_records().count()
    }

    /// Returns retained identities, including absent records that preserve ownership.
    /// These slots cannot be silently reused for unrelated entities within a catalog.
    #[must_use]
    pub fn retained_identity_count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Returns whether no entity is retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Assembles an immutable view in which every retained entity is fresh.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityCatalogError::StaleEntity`] or
    /// [`WorldEntityCatalogError::InvalidReadTime`] when any retained record
    /// cannot be used at `at`.
    pub fn read_view(
        &self,
        at: Timestamp,
    ) -> Result<WorldEntityView<'_, CAPACITY>, WorldEntityCatalogError> {
        for (record, absent) in self.slots.iter().zip(self.invalidated_at.iter()) {
            if let (Some(record), Some(accepted_at)) = (record, absent) {
                at.checked_duration_since(*accepted_at).map_err(|error| {
                    WorldEntityCatalogError::InvalidReadTime {
                        entity_id: record.entity_id(),
                        error,
                    }
                })?;
            }
        }
        for record in self.visible_records() {
            match record.is_stale_at(at) {
                Ok(true) => {
                    return Err(WorldEntityCatalogError::StaleEntity {
                        entity_id: record.entity_id(),
                    });
                }
                Ok(false) => {}
                Err(error) => {
                    return Err(WorldEntityCatalogError::InvalidReadTime {
                        entity_id: record.entity_id(),
                        error,
                    });
                }
            }
        }
        Ok(WorldEntityView {
            catalog: self,
            at,
            scene_revision: self.scene_revision,
        })
    }
}

/// Immutable, all-fresh semantic world view over a bounded catalog.
#[derive(Debug, Clone, Copy)]
pub struct WorldEntityView<'a, const CAPACITY: usize> {
    catalog: &'a WorldEntityCatalog<CAPACITY>,
    at: Timestamp,
    scene_revision: WorldSceneRevision,
}

impl<const CAPACITY: usize> WorldEntityView<'_, CAPACITY> {
    /// Returns the read instant used for freshness validation.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// Returns the exact scene revision captured by this view.
    #[must_use]
    pub const fn scene_revision(&self) -> WorldSceneRevision {
        self.scene_revision
    }

    /// Returns the number of entities in this view.
    #[must_use]
    pub fn len(&self) -> usize {
        self.catalog.len()
    }

    /// Returns whether this view contains no entities.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.catalog.is_empty()
    }

    /// Returns a fresh entity record by identity.
    #[must_use]
    pub fn get(&self, entity_id: WorldEntityId) -> Option<WorldEntityRecord> {
        self.catalog.get(entity_id)
    }

    /// Iterates fresh records in bounded catalog order.
    #[must_use]
    pub fn iter(&self) -> WorldEntityRecords<'_> {
        WorldEntityRecords {
            inner: self.catalog.slots.iter(),
            absent: self.catalog.invalidated_at.iter(),
        }
    }
}

impl<'a, const CAPACITY: usize> IntoIterator for &'a WorldEntityView<'a, CAPACITY> {
    type Item = WorldEntityRecord;
    type IntoIter = WorldEntityRecords<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Borrowing iterator over currently visible world entities.
#[derive(Debug)]
pub struct WorldEntityRecords<'a> {
    inner: std::slice::Iter<'a, Option<WorldEntityRecord>>,
    absent: std::slice::Iter<'a, Option<Timestamp>>,
}

impl Iterator for WorldEntityRecords<'_> {
    type Item = WorldEntityRecord;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner
            .by_ref()
            .zip(self.absent.by_ref())
            .find_map(|(record, absent)| if absent.is_none() { *record } else { None })
    }
}

#[cfg(test)]
mod tests {
    use kinetra_core::{
        ClockDomain, EventId, ExecutionEventPayload, ExecutionId, FrameId, PlanarPose,
        StateSourceId, StateVersion, WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry,
        WorldEntityId, WorldEntityRecord,
    };

    use super::*;

    const SOURCE: StateSourceId = StateSourceId::from_u128(1);
    const OTHER_SOURCE: StateSourceId = StateSourceId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            nanos,
        )
    }

    fn record(
        entity_id: u128,
        version: u64,
        observed_at: u64,
        source: StateSourceId,
    ) -> WorldEntityRecord {
        let pose = PlanarPose::new(FrameId::from_u128(1), 1.0, 2.0, 0.0).expect("pose is valid");
        WorldEntityRecord::new(
            WorldEntityId::from_u128(entity_id),
            WorldEntityClass::Object,
            WorldEntityGeometry::point(pose),
            WorldEntityConfidence::new(0.9).expect("confidence is valid"),
            StateVersion::new(version),
            source,
            time(observed_at),
            time(observed_at + 100),
        )
        .expect("record is coherent")
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct ObservationPayload(kinetra_core::StateViewBinding<1>);

    impl ModelStatePayload<1> for ObservationPayload {
        fn state_binding(&self) -> kinetra_core::StateViewBinding<1> {
            self.0
        }
    }

    fn model_result<const COUNT: usize>(
        records: [WorldEntityRecord; COUNT],
        valid_until: u64,
    ) -> BoundModelStateOutput<ObservationPayload, [WorldEntityRecord; COUNT], 1> {
        let binding = kinetra_core::StateViewBinding::new(kinetra_core::StateViewLineage::new(
            time(12),
            [kinetra_core::StateFieldLineage::new(
                kinetra_core::StateFieldId::from_u128(40),
                OTHER_SOURCE,
                StateVersion::new(3),
                time(10),
                time(valid_until),
            )],
        ))
        .expect("fresh observation binding");
        let input = kinetra_core::ModelStateInput::new(
            kinetra_core::ModelId::from_u128(7),
            kinetra_core::ModelRevision::new(1).expect("non-zero revision"),
            kinetra_core::InferenceId::from_u128(6),
            ExecutionId::from_u128(5),
            time(12),
            time(200),
            binding,
        )
        .expect("valid model request");
        let bound = kinetra_core::BoundModelStateInput::new(input, ObservationPayload(binding))
            .expect("payload is bound");
        BoundModelStateOutput::new(bound, records, time(15)).expect("in-window completion")
    }

    struct ExpiringObservationPayload {
        binding: kinetra_core::StateViewBinding<1>,
        valid_until: Timestamp,
    }

    impl ModelStatePayload<1> for ExpiringObservationPayload {
        fn state_binding(&self) -> kinetra_core::StateViewBinding<1> {
            self.binding
        }

        fn payload_valid_until(&self) -> Option<Timestamp> {
            Some(self.valid_until)
        }
    }

    #[test]
    fn model_frame_cannot_outlive_bulk_payload_or_use_its_foreign_clock() {
        for valid_until in [
            time(20),
            Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 20),
        ] {
            let (original, records, completed_at) =
                model_result([record(1, 1, 10, SOURCE)], 110).into_parts();
            let bound = kinetra_core::BoundModelStateInput::new(
                original.input(),
                ExpiringObservationPayload {
                    binding: original.input().state(),
                    valid_until,
                },
            )
            .expect("binding remains coherent");
            let result =
                BoundModelStateOutput::new(bound, records, completed_at).expect("in-window result");
            let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
            let mut recorder = episode_recorder(1);
            let error = catalog
                .publish_model_frame_with_recording(
                    &result,
                    SOURCE,
                    [EventId::from_u128(11)],
                    &mut recorder,
                    time(16),
                )
                .expect_err("World validity cannot exceed payload evidence");
            if valid_until.domain() == time(20).domain() {
                assert!(
                    matches!(error, WorldEntityCatalogError::ModelValidityExtended { input_valid_until, .. }
                    if input_valid_until == time(20))
                );
            } else {
                assert!(matches!(
                    error,
                    WorldEntityCatalogError::InvalidObservationTime(_)
                ));
            }
            assert!(catalog.is_empty());
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::FIRST);
            assert!(recorder.is_empty());
            assert_eq!(
                recorder.next_sequence(),
                Some(kinetra_core::EventSequence::FIRST)
            );
        }
    }

    #[test]
    fn model_frame_effective_validity_can_shorten_but_never_extend_state() {
        for (payload_until, entity_until, accepted) in
            [(20, 20, true), (200, 110, true), (200, 111, false)]
        {
            let base = record(1, 1, 10, SOURCE);
            let entity = WorldEntityRecord::new(
                base.entity_id(),
                base.class(),
                base.geometry(),
                base.confidence(),
                base.version(),
                base.source(),
                base.observed_at(),
                time(entity_until),
            )
            .expect("coherent entity");
            let (original, records, completed_at) = model_result([entity], 110).into_parts();
            let bound = kinetra_core::BoundModelStateInput::new(
                original.input(),
                ExpiringObservationPayload {
                    binding: original.input().state(),
                    valid_until: time(payload_until),
                },
            )
            .expect("coherent binding");
            let result = BoundModelStateOutput::new(bound, records, completed_at)
                .expect("in-window completion");
            let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
            let mut recorder = episode_recorder(1);
            let published = catalog.publish_model_frame_with_recording(
                &result,
                SOURCE,
                [EventId::from_u128(11)],
                &mut recorder,
                time(16),
            );
            if accepted {
                assert_eq!(published, Ok(WorldSceneRevision::new(1)));
                assert_eq!(catalog.get(entity.entity_id()), Some(entity));
                assert_eq!(recorder.len(), 1);
            } else {
                assert!(
                    matches!(published, Err(WorldEntityCatalogError::ModelValidityExtended {
                    input_valid_until, ..
                }) if input_valid_until == time(110))
                );
                assert!(catalog.is_empty());
                assert!(recorder.is_empty());
            }
        }
    }

    #[test]
    fn complete_model_publication_preserves_scene_lineage_and_frame_atomicity() {
        let records = [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)];
        let result = model_result(records, 110);
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let mut insufficient = episode_recorder(1);
        assert!(
            catalog
                .publish_model_frame_with_evidence(
                    &result,
                    SOURCE,
                    [EventId::from_u128(11), EventId::from_u128(12)],
                    &mut insufficient,
                    time(16)
                )
                .is_err()
        );
        assert!(catalog.is_empty());
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::FIRST);
        assert_eq!(insufficient.len(), 0);
        assert_eq!(insufficient.loss(), None);
        let mut recorder = episode_recorder(2);
        let witnesses = catalog
            .publish_model_frame_with_evidence(
                &result,
                SOURCE,
                [EventId::from_u128(11), EventId::from_u128(12)],
                &mut recorder,
                time(16),
            )
            .expect("complete frame");
        for (witness, record) in witnesses.iter().zip(records) {
            assert_eq!(witness.selection().record(), record);
            assert_eq!(
                witness.selection().scene_revision(),
                catalog.scene_revision()
            );
            assert_eq!(
                witness.input().execution_id(),
                result.input().input().execution_id()
            );
            assert_eq!(witness.completed_at(), result.completed_at());
            assert_eq!(witness.published_at(), time(16));
            assert_eq!(witness.payload_valid_until(), None);
        }
        assert_eq!(recorder.len(), 2);
        assert!(
            catalog
                .publish_model_frame_with_evidence(
                    &model_result([], 110),
                    SOURCE,
                    [],
                    &mut recorder,
                    time(16)
                )
                .is_err()
        );
        assert_eq!(recorder.len(), 2);
    }

    #[test]
    fn model_frame_keeps_acquisition_time_and_request_execution() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
        let mut recorder = episode_recorder(2);
        let records = [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)];
        let result = model_result(records, 110);
        assert_eq!(
            catalog.publish_model_frame_with_recording(
                &result,
                SOURCE,
                [EventId::from_u128(11), EventId::from_u128(12)],
                &mut recorder,
                time(16),
            ),
            Ok(WorldSceneRevision::new(1))
        );
        let view = catalog
            .read_view(time(16))
            .expect("both entities are fresh");
        assert_eq!(view.iter().collect::<Vec<_>>(), records);
        for event in recorder.events() {
            assert_eq!(event.execution_id(), result.input().input().execution_id());
            assert_eq!(event.evidence_at(), time(10));
            assert_eq!(event.recorded_at(), time(16));
        }
        assert!(matches!(
            catalog.read_view(time(110)),
            Err(WorldEntityCatalogError::StaleEntity { .. })
        ));
    }

    #[test]
    fn model_frame_can_shorten_validity_without_refreshing_it() {
        let base = record(1, 1, 10, SOURCE);
        let shortened = WorldEntityRecord::new(
            base.entity_id(),
            base.class(),
            base.geometry(),
            base.confidence(),
            base.version(),
            base.source(),
            base.observed_at(),
            time(16),
        )
        .expect("shortened validity is coherent");
        let result = model_result([shortened], 110);
        let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
        let mut recorder = episode_recorder(1);
        catalog
            .publish_model_frame_with_recording(
                &result,
                SOURCE,
                [EventId::from_u128(11)],
                &mut recorder,
                time(15),
            )
            .expect("completion is inside the shorter validity window");
        assert_eq!(catalog.get(shortened.entity_id()), Some(shortened));
        assert!(catalog.read_view(time(15)).is_ok());
        assert!(matches!(
            catalog.read_view(time(16)),
            Err(WorldEntityCatalogError::StaleEntity { .. })
        ));
    }

    #[test]
    fn model_frame_rejects_freshened_foreign_and_expired_evidence_atomically() {
        for case in 0..6 {
            let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
            let retained = record(1, 1, 0, SOURCE);
            catalog.publish(retained).expect("initial entity");
            let mut recorder = episode_recorder(2);
            let candidate = match case {
                0 => record(1, 2, 11, SOURCE),
                _ => record(1, 2, 10, SOURCE),
            };
            let result = model_result(
                [
                    record(2, 1, 10, if case == 1 { OTHER_SOURCE } else { SOURCE }),
                    candidate,
                ],
                if case == 2 { 100 } else { 110 },
            );
            let recorded_at = match case {
                3 => time(110),
                4 => time(14),
                5 => Timestamp::from_nanos(ClockDomain::monotonic(2).expect("non-zero clock"), 16),
                _ => time(16),
            };
            let error = catalog
                .publish_model_frame_with_recording(
                    &result,
                    SOURCE,
                    [EventId::from_u128(11), EventId::from_u128(12)],
                    &mut recorder,
                    recorded_at,
                )
                .expect_err("untrusted provenance cannot advance the scene");
            match case {
                0 => assert!(matches!(
                    error,
                    WorldEntityCatalogError::FrameTimeMismatch { .. }
                )),
                1 => assert!(matches!(
                    error,
                    WorldEntityCatalogError::SourceMismatch { .. }
                )),
                2 => assert!(matches!(
                    error,
                    WorldEntityCatalogError::ModelValidityExtended { .. }
                )),
                3 => assert!(matches!(error, WorldEntityCatalogError::StaleEntity { .. })),
                _ => assert!(matches!(
                    error,
                    WorldEntityCatalogError::Recording(RecorderError::InvalidEvent(
                        EventCreationError::InvalidRecordedTime(_)
                    ))
                )),
            }
            assert_eq!(catalog.get(retained.entity_id()), Some(retained));
            assert_eq!(catalog.len(), 1);
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
            assert!(recorder.is_empty());
            assert_eq!(
                recorder.next_sequence(),
                Some(kinetra_core::EventSequence::FIRST)
            );
            assert!(recorder.loss().is_none());
        }
    }

    fn episode_recorder(capacity: usize) -> BoundedEventRecorder {
        BoundedEventRecorder::new(
            kinetra_core::EpisodeId::from_u128(3),
            crate::recording::EventBufferCapacity::new(capacity).expect("non-zero capacity"),
        )
    }

    #[test]
    fn recorded_frame_commits_once_with_contiguous_provenance() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
        let mut recorder = episode_recorder(4);
        for version in 1..=2 {
            let ids = [
                EventId::from_u128(u128::from(version) * 2),
                EventId::from_u128(u128::from(version) * 2 + 1),
            ];
            assert_eq!(
                catalog.publish_frame_with_recording(
                    [
                        record(1, version, version * 10, SOURCE),
                        record(2, version, version * 10, SOURCE)
                    ],
                    ids,
                    &mut recorder,
                    ExecutionId::from_u128(5),
                    time(version * 10 + 2),
                ),
                Ok(WorldSceneRevision::new(version)),
            );
        }
        assert_eq!(catalog.len(), 2);
        assert_eq!(recorder.len(), 4);
        assert!(recorder.loss().is_none());
        for (index, event) in recorder.events().enumerate() {
            assert_eq!(event.sequence().get(), index as u64);
            assert_eq!(event.event_id(), EventId::from_u128(index as u128 + 2));
            assert_eq!(event.execution_id(), ExecutionId::from_u128(5));
            assert!(
                matches!(event.payload(), ExecutionEventPayload::WorldEntityPublished {
                entity_id, version, observed_at, ..
            } if entity_id == WorldEntityId::from_u128((index % 2 + 1) as u128)
                && version == StateVersion::new((index / 2 + 1) as u64)
                && observed_at == time((index / 2 + 1) as u64 * 10))
            );
        }
    }

    #[test]
    fn recorded_frame_rejects_capacity_and_existing_loss_atomically() {
        for lossy in [false, true] {
            let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
            let old = record(1, 1, 10, SOURCE);
            catalog.publish(old).expect("initial entity");
            let mut recorder = episode_recorder(2);
            let repetitions = if lossy { 3 } else { 1 };
            for _ in 0..repetitions {
                recorder
                    .record(
                        EventId::from_u128(9),
                        ExecutionId::from_u128(5),
                        time(10),
                        ExecutionEventPayload::StatePublished {
                            field_id: kinetra_core::StateFieldId::from_u128(1),
                            source: SOURCE,
                            version: StateVersion::new(1),
                            observed_at: time(10),
                            valid_until: time(20),
                        },
                    )
                    .expect("seed recording");
            }
            let events = recorder.events().copied().collect::<Vec<_>>();
            let sequence = recorder.next_sequence();
            let loss = recorder.loss();
            let error = catalog
                .publish_frame_with_recording(
                    [record(1, 2, 20, SOURCE), record(2, 1, 20, SOURCE)],
                    [EventId::from_u128(11), EventId::from_u128(12)],
                    &mut recorder,
                    ExecutionId::from_u128(5),
                    time(22),
                )
                .expect_err("whole frame cannot be recorded");
            assert_eq!(
                error,
                WorldEntityCatalogError::Recording(if lossy {
                    RecorderError::ExistingLoss
                } else {
                    RecorderError::InsufficientCapacity
                })
            );
            assert_eq!(catalog.get(old.entity_id()), Some(old));
            assert_eq!(catalog.len(), 1);
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
            assert_eq!(recorder.events().copied().collect::<Vec<_>>(), events);
            assert_eq!(recorder.next_sequence(), sequence);
            assert_eq!(recorder.loss(), loss);
        }
    }

    #[test]
    fn recorded_frame_rejects_semantic_and_recording_time_failure_atomically() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
        let old = record(1, 1, 10, SOURCE);
        catalog.publish(old).expect("initial entity");
        let mut recorder = episode_recorder(2);
        for (source, recorded_at) in [(OTHER_SOURCE, time(22)), (SOURCE, time(19))] {
            assert!(
                catalog
                    .publish_frame_with_recording(
                        [record(1, 2, 20, source), record(2, 1, 20, SOURCE)],
                        [EventId::from_u128(11), EventId::from_u128(12)],
                        &mut recorder,
                        ExecutionId::from_u128(5),
                        recorded_at,
                    )
                    .is_err()
            );
            assert_eq!(catalog.get(old.entity_id()), Some(old));
            assert_eq!(catalog.len(), 1);
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
            assert!(recorder.is_empty());
            assert_eq!(
                recorder.next_sequence(),
                Some(kinetra_core::EventSequence::FIRST)
            );
            assert!(recorder.loss().is_none());
        }
    }

    #[test]
    fn selection_requires_current_scene_and_complete_record() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("non-zero capacity");
        let selected = record(1, 1, 10, SOURCE);
        let revision = catalog.publish(selected).expect("initial entity");
        assert_eq!(
            catalog.validate_selection(selected, revision, time(20)),
            Ok(selected)
        );
        // Even an unrelated update invalidates the captured scene context.
        catalog
            .publish(record(2, 1, 10, SOURCE))
            .expect("second entity");
        assert!(matches!(
            catalog.validate_selection(selected, revision, time(20)),
            Err(WorldEntityCatalogError::SceneRevisionMismatch { .. })
        ));
        let replacement = record(1, 2, 20, SOURCE);
        let current = catalog.publish(replacement).expect("newer evidence");
        assert_eq!(
            catalog.validate_selection(selected, current, time(25)),
            Err(WorldEntityCatalogError::SelectionMismatch(
                selected.entity_id()
            ))
        );
        assert_eq!(
            catalog.validate_selection(replacement, current, time(25)),
            Ok(replacement)
        );
        assert_eq!(catalog.scene_revision(), current);
        assert_eq!(catalog.get(selected.entity_id()), Some(replacement));
    }

    #[test]
    fn selection_rejects_absence_staleness_and_incomparable_time() {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
        let selected = record(1, 1, 10, SOURCE);
        let revision = catalog.publish(selected).expect("initial entity");
        assert_eq!(
            catalog.validate_selection(record(2, 1, 10, SOURCE), revision, time(20)),
            Err(WorldEntityCatalogError::AbsentEntity(
                WorldEntityId::from_u128(2)
            ))
        );
        assert_eq!(
            catalog.validate_selection(selected, revision, time(110)),
            Err(WorldEntityCatalogError::StaleEntity {
                entity_id: selected.entity_id()
            })
        );
        for at in [
            time(9),
            Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 20),
        ] {
            assert!(matches!(
                catalog.validate_selection(selected, revision, at),
                Err(WorldEntityCatalogError::InvalidReadTime { .. })
            ));
        }
        assert_eq!(catalog.scene_revision(), revision);
        assert_eq!(catalog.get(selected.entity_id()), Some(selected));
    }

    #[test]
    fn selection_cannot_substitute_geometry_with_matching_provenance() {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
        let retained = record(1, 1, 10, SOURCE);
        let revision = catalog.publish(retained).expect("initial entity");
        let substituted = WorldEntityRecord::new(
            retained.entity_id(),
            retained.class(),
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(1), 9.0, 2.0, 0.0)
                    .expect("valid substituted pose"),
            ),
            retained.confidence(),
            retained.version(),
            retained.source(),
            retained.observed_at(),
            retained.valid_until(),
        )
        .expect("coherent but substituted evidence");
        assert_eq!(
            catalog.validate_selection(substituted, revision, time(20)),
            Err(WorldEntityCatalogError::SelectionMismatch(
                retained.entity_id()
            ))
        );
        assert_eq!(catalog.get(retained.entity_id()), Some(retained));
    }

    #[test]
    fn catalog_is_bounded_and_scene_revision_is_monotonic() {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity is non-zero");
        assert_eq!(
            catalog.publish(record(1, 1, 10, SOURCE)),
            Ok(WorldSceneRevision::new(1))
        );
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
        assert!(matches!(
            catalog.publish(record(2, 1, 10, SOURCE)),
            Err(WorldEntityCatalogError::CapacityExhausted)
        ));
        assert_eq!(catalog.len(), 1);
    }

    #[test]
    fn perception_frame_commits_atomically_and_advances_once() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("capacity is non-zero");
        assert_eq!(
            catalog.publish_frame([]),
            Err(WorldEntityCatalogError::EmptyFrame)
        );
        assert_eq!(
            catalog.publish_frame([record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)]),
            Ok(WorldSceneRevision::new(1))
        );
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));

        assert_eq!(
            catalog.publish_frame([record(1, 2, 20, SOURCE), record(2, 2, 20, SOURCE)]),
            Ok(WorldSceneRevision::new(2))
        );
        assert_eq!(
            catalog.get(WorldEntityId::from_u128(1)).unwrap().version(),
            StateVersion::new(2)
        );

        let duplicate = catalog.publish_frame([record(1, 3, 20, SOURCE), record(1, 4, 20, SOURCE)]);
        assert_eq!(
            duplicate,
            Err(WorldEntityCatalogError::DuplicateFrameEntity(
                WorldEntityId::from_u128(1)
            ))
        );
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(2));
        assert_eq!(
            catalog.get(WorldEntityId::from_u128(1)).unwrap().version(),
            StateVersion::new(2)
        );
    }

    #[test]
    fn perception_frame_rejects_time_or_capacity_failure_without_partial_commit() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("capacity is non-zero");
        assert_eq!(
            catalog.publish_frame([record(1, 1, 10, SOURCE), record(2, 1, 11, SOURCE)]),
            Err(WorldEntityCatalogError::FrameTimeMismatch {
                expected: time(10),
                actual: time(11),
            })
        );
        assert!(catalog.is_empty());
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::FIRST);

        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity is non-zero");
        assert_eq!(
            catalog.publish_frame([record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)]),
            Err(WorldEntityCatalogError::CapacityExhausted)
        );
        assert!(catalog.is_empty());
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::FIRST);
    }

    #[test]
    fn oversized_frames_reject_before_record_inspection_and_preserve_evidence() {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("non-zero capacity");
        let retained = record(1, 1, 0, SOURCE);
        let revision = catalog.publish(retained).expect("initial entity");
        let mut recorder = episode_recorder(3);
        let records = [record(1, 2, 10, OTHER_SOURCE); 2];
        // Both records also violate ownership and duplicate an entity. The
        // capacity guard must win before the per-record validation loop.
        assert_eq!(
            catalog.publish_frame(records),
            Err(WorldEntityCatalogError::CapacityExhausted)
        );
        assert_eq!(
            catalog.publish_frame_with_recording(
                records,
                [EventId::from_u128(11); 2],
                &mut recorder,
                ExecutionId::from_u128(5),
                time(15)
            ),
            Err(WorldEntityCatalogError::CapacityExhausted)
        );
        let result = model_result(records, 110);
        assert_eq!(
            catalog.publish_model_frame_with_recording(
                &result,
                SOURCE,
                [EventId::from_u128(11); 2],
                &mut recorder,
                time(14)
            ),
            Err(WorldEntityCatalogError::CapacityExhausted)
        );
        assert_eq!(catalog.get(retained.entity_id()), Some(retained));
        assert_eq!(catalog.scene_revision(), revision);
        assert_eq!(catalog.len(), 1);
        assert!(recorder.is_empty());
        assert_eq!(
            recorder.next_sequence(),
            Some(kinetra_core::EventSequence::FIRST)
        );
        assert!(recorder.loss().is_none());
    }

    #[test]
    fn entity_owner_version_and_time_are_fail_closed() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("capacity is non-zero");
        catalog
            .publish(record(1, 2, 10, SOURCE))
            .expect("first record is accepted");
        assert!(matches!(
            catalog.publish(record(1, 3, 9, SOURCE)),
            Err(WorldEntityCatalogError::ObservationTimeRegression { .. })
        ));
        assert!(matches!(
            catalog.publish(record(1, 3, 11, OTHER_SOURCE)),
            Err(WorldEntityCatalogError::SourceMismatch { .. })
        ));
        assert!(matches!(
            catalog.publish(record(1, 2, 12, SOURCE)),
            Err(WorldEntityCatalogError::VersionRegression { .. })
        ));
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
    }

    #[test]
    fn all_fresh_view_captures_revision_and_rejects_stale_entities() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("capacity is non-zero");
        catalog
            .publish(record(1, 1, 10, SOURCE))
            .expect("first record is accepted");
        catalog
            .publish(record(2, 1, 10, SOURCE))
            .expect("second record is accepted");
        let view = catalog.read_view(time(50)).expect("both records are fresh");
        assert_eq!(view.scene_revision(), WorldSceneRevision::new(2));
        assert_eq!(view.iter().count(), 2);
        assert!(view.get(WorldEntityId::from_u128(1)).is_some());

        assert!(matches!(
            catalog.read_view(time(110)),
            Err(WorldEntityCatalogError::StaleEntity { entity_id })
                if entity_id == WorldEntityId::from_u128(1)
        ));
    }

    #[test]
    fn catalog_rejects_zero_capacity() {
        assert!(matches!(
            WorldEntityCatalog::<0>::new(),
            Err(WorldEntityCatalogError::ZeroCapacity)
        ));
    }

    #[test]
    fn accepted_entity_publication_records_compact_episode_evidence() {
        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity is non-zero");
        let mut recorder = BoundedEventRecorder::new(
            kinetra_core::EpisodeId::from_u128(3),
            crate::recording::EventBufferCapacity::new(2).expect("capacity is non-zero"),
        );
        let (_, outcome) = catalog
            .publish_with_recording(
                record(7, 1, 10, SOURCE),
                &mut recorder,
                EventId::from_u128(4),
                ExecutionId::from_u128(5),
                time(12),
            )
            .expect("entity and evidence are accepted");
        assert_eq!(outcome.sequence().get(), 0);
        assert!(matches!(
            recorder.events().next().map(|event| event.payload()),
            Some(ExecutionEventPayload::WorldEntityPublished {
                entity_id,
                class: WorldEntityClass::Object,
                confidence,
                source,
                version,
                observed_at,
                valid_until,
            }) if entity_id == WorldEntityId::from_u128(7)
                && confidence.get() > 0.8
                && source == SOURCE
                && version == StateVersion::new(1)
                && observed_at == time(10)
                && valid_until == time(110)
        ));
    }
    #[test]
    fn full_frame_records_geometry_and_commit_then_reconstructs_incremental_scene() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let mut recorder = episode_recorder(5);
        let first = [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)];
        catalog
            .publish_frame_with_full_recording(
                first,
                [EventId::from_u128(11), EventId::from_u128(12)],
                EventId::from_u128(13),
                &mut recorder,
                ExecutionId::from_u128(5),
                time(16),
            )
            .expect("full frame");
        let changed = record(1, 2, 20, SOURCE);
        catalog
            .publish_frame_with_full_recording(
                [changed],
                [EventId::from_u128(14)],
                EventId::from_u128(15),
                &mut recorder,
                ExecutionId::from_u128(5),
                time(21),
            )
            .expect("incremental update");
        let replay =
            crate::CausalReplay::replay_world_catalog::<2, _>(recorder.events(), recorder.loss())
                .expect("replay");
        assert_eq!(replay.frames_committed(), 2);
        assert_eq!(replay.events_replayed(), 5);
        assert_eq!(
            replay.catalog().scene_revision(),
            WorldSceneRevision::new(2)
        );
        assert_eq!(
            replay.catalog().get(WorldEntityId::from_u128(1)),
            Some(changed)
        );
        assert_eq!(
            replay.catalog().get(WorldEntityId::from_u128(2)),
            Some(first[1])
        );
    }

    #[test]
    fn full_frame_capacity_identity_time_and_stale_rejections_are_atomic() {
        let records = [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)];
        for (capacity, ids, commit, at) in [
            (2, [11, 12], 13, 16),
            (3, [11, 11], 13, 16),
            (3, [11, 12], 12, 16),
            (3, [0, 12], 13, 16),
            (3, [11, 12], 0, 16),
            (3, [11, 12], 13, 110),
        ] {
            let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
            let mut recorder = episode_recorder(capacity);
            assert!(
                catalog
                    .publish_frame_with_full_recording(
                        records,
                        ids.map(EventId::from_u128),
                        EventId::from_u128(commit),
                        &mut recorder,
                        ExecutionId::from_u128(5),
                        time(at)
                    )
                    .is_err()
            );
            assert!(catalog.is_empty());
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::FIRST);
            assert_eq!(recorder.len(), 0);
            assert_eq!(
                recorder.next_sequence(),
                Some(kinetra_core::EventSequence::FIRST)
            );
            assert_eq!(recorder.loss(), None);
        }
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let mut recorder = episode_recorder(5);
        catalog
            .publish_frame_with_full_recording(
                records,
                [EventId::from_u128(11), EventId::from_u128(12)],
                EventId::from_u128(13),
                &mut recorder,
                ExecutionId::from_u128(5),
                time(16),
            )
            .expect("first");
        for (id, at) in [(11, 21), (14, 15)] {
            assert!(
                catalog
                    .publish_frame_with_full_recording(
                        [record(1, 2, 14, SOURCE)],
                        [EventId::from_u128(id)],
                        EventId::from_u128(15),
                        &mut recorder,
                        ExecutionId::from_u128(5),
                        time(at)
                    )
                    .is_err()
            );
            assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(1));
            assert_eq!(recorder.len(), 3);
        }
    }

    #[test]
    fn world_catalog_replay_rejects_partial_reordered_missing_and_foreign_frames() {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let mut recorder = episode_recorder(3);
        catalog
            .publish_frame_with_full_recording(
                [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)],
                [EventId::from_u128(11), EventId::from_u128(12)],
                EventId::from_u128(13),
                &mut recorder,
                ExecutionId::from_u128(5),
                time(16),
            )
            .expect("frame");
        let events: Vec<_> = recorder.events().copied().collect();
        assert!(matches!(
            crate::CausalReplay::replay_world_catalog::<2, _>(events[..2].iter(), None),
            Err(crate::WorldCatalogReplayError::IncompleteFrame)
        ));
        assert!(crate::CausalReplay::replay_world_catalog::<1, _>(events.iter(), None).is_err());
        assert!(crate::CausalReplay::replay_world_catalog::<0, _>(events.iter(), None).is_err());
        for indexes in [vec![1, 0, 2], vec![0, 2], vec![2], vec![0, 0, 2]] {
            let changed: Vec<_> = indexes
                .iter()
                .enumerate()
                .map(|(position, &index)| {
                    let event = events[index];
                    ExecutionEvent::new(
                        if let ExecutionEventPayload::WorldFrameCommitted { frame } =
                            event.payload()
                        {
                            frame.commit_id()
                        } else {
                            EventId::from_u128(100 + position as u128)
                        },
                        event.episode_id(),
                        event.execution_id(),
                        kinetra_core::EventSequence::new(position as u64),
                        event.recorded_at(),
                        event.payload(),
                    )
                    .expect("event")
                })
                .collect();
            assert!(
                crate::CausalReplay::replay_world_catalog::<2, _>(changed.iter(), None).is_err()
            );
        }
        let mut foreign = events.clone();
        let event = foreign[1];
        foreign[1] = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            ExecutionId::from_u128(99),
            event.sequence(),
            event.recorded_at(),
            event.payload(),
        )
        .expect("foreign event");
        assert!(matches!(
            crate::CausalReplay::replay_world_catalog::<2, _>(foreign.iter(), None),
            Err(crate::WorldCatalogReplayError::Identity)
        ));
    }

    #[test]
    fn model_full_frame_requires_commit_capacity_and_retains_exact_witnesses() {
        let records = [record(1, 1, 10, SOURCE), record(2, 1, 10, SOURCE)];
        let result = model_result(records, 110);
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let mut recorder = episode_recorder(2);
        assert!(
            catalog
                .publish_model_frame_with_full_recording(
                    &result,
                    SOURCE,
                    [EventId::from_u128(11), EventId::from_u128(12)],
                    EventId::from_u128(13),
                    &mut recorder,
                    time(16)
                )
                .is_err()
        );
        assert_eq!(recorder.len(), 0);
        assert!(catalog.is_empty());
        let mut recorder = episode_recorder(3);
        let witnesses = catalog
            .publish_model_frame_with_full_recording(
                &result,
                SOURCE,
                [EventId::from_u128(11), EventId::from_u128(12)],
                EventId::from_u128(13),
                &mut recorder,
                time(16),
            )
            .expect("model frame");
        let replay = crate::CausalReplay::replay_world_catalog::<2, _>(recorder.events(), None)
            .expect("replay");
        for witness in witnesses {
            assert_eq!(
                replay
                    .catalog()
                    .get(witness.selection().record().entity_id()),
                Some(witness.selection().record())
            );
            assert_eq!(
                witness.selection().scene_revision(),
                replay.catalog().scene_revision()
            );
            assert_eq!(
                witness.input().execution_id(),
                result.input().input().execution_id()
            );
        }
    }
    #[test]
    fn world_catalog_replay_has_a_hard_event_horizon_and_never_accepts_a_cut_frame() {
        use kinetra_core::{EventSequence, WorldFrameEntity, WorldFrameMetadata};
        let frame_limit = crate::MAX_WORLD_CATALOG_REPLAY_EVENTS / 2;
        let mut events = Vec::with_capacity(crate::MAX_WORLD_CATALOG_REPLAY_EVENTS + 2);
        for index in 0..=frame_limit {
            let frame = WorldFrameMetadata::new(
                EventId::from_u128((index * 2 + 2) as u128),
                WorldSceneRevision::new(index as u64),
                WorldSceneRevision::new(index as u64 + 1),
                1,
                time(index as u64 + 1),
            )
            .expect("boundary");
            let entry = WorldFrameEntity::new(
                frame,
                0,
                record(1, index as u64 + 1, index as u64 + 1, SOURCE),
            )
            .expect("entry");
            events.push(
                ExecutionEvent::new(
                    EventId::from_u128((index * 2 + 1) as u128),
                    kinetra_core::EpisodeId::from_u128(3),
                    ExecutionId::from_u128(5),
                    EventSequence::new((index * 2) as u64),
                    frame.published_at(),
                    ExecutionEventPayload::WorldFrameEntity { entry },
                )
                .expect("entry event"),
            );
            events.push(
                ExecutionEvent::new(
                    frame.commit_id(),
                    kinetra_core::EpisodeId::from_u128(3),
                    ExecutionId::from_u128(5),
                    EventSequence::new((index * 2 + 1) as u64),
                    frame.published_at(),
                    ExecutionEventPayload::WorldFrameCommitted { frame },
                )
                .expect("commit"),
            );
        }
        let limit = crate::MAX_WORLD_CATALOG_REPLAY_EVENTS;
        assert_eq!(
            crate::CausalReplay::replay_world_catalog::<1, _>(events[..limit].iter(), None)
                .expect("bounded complete history")
                .frames_committed(),
            frame_limit
        );
        assert!(matches!(
            crate::CausalReplay::replay_world_catalog::<1, _>(events[..limit - 1].iter(), None),
            Err(crate::WorldCatalogReplayError::IncompleteFrame)
        ));
        assert!(matches!(
            crate::CausalReplay::replay_world_catalog::<1, _>(events.iter(), None),
            Err(crate::WorldCatalogReplayError::Bound)
        ));
    }
}
