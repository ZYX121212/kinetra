use std::{error::Error, fmt};

use crate::{
    FrameId, PlanarPose, StateSourceId, StateVersion, TimeError, Timestamp, WorldEntityId,
};

/// Monotonic revision of the accepted world scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldSceneRevision(u64);

impl WorldSceneRevision {
    /// First revision assigned by an empty catalog.
    pub const FIRST: Self = Self(0);

    /// Creates a revision from its stable numeric representation.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the stable numeric representation.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Advances without wrapping.
    ///
    /// # Errors
    ///
    /// Returns [`WorldSceneRevisionError::Overflow`] at `u64::MAX`.
    pub const fn checked_next(self) -> Result<Self, WorldSceneRevisionError> {
        match self.0.checked_add(1) {
            Some(next) => Ok(Self(next)),
            None => Err(WorldSceneRevisionError::Overflow),
        }
    }
}

/// Failure to advance the bounded world scene revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSceneRevisionError {
    /// The revision reached its numeric representation limit.
    Overflow,
}

impl fmt::Display for WorldSceneRevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("world scene revision overflowed")
    }
}

impl Error for WorldSceneRevisionError {}

/// A bounded semantic class assigned to one world entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldEntityClass {
    /// A person or other human tracked by perception.
    Human,
    /// A manipulable or task-relevant object.
    Object,
    /// A static or dynamic obstacle relevant to safety.
    Obstacle,
    /// A navigation or semantic landmark.
    Landmark,
    /// A valid entity whose class is not yet specialized.
    Unknown,
}

/// A finite confidence value in the closed interval `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldEntityConfidence(f64);

impl WorldEntityConfidence {
    /// Creates a finite confidence value in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityValueError`] for non-finite or out-of-range input.
    pub fn new(value: f64) -> Result<Self, WorldEntityValueError> {
        if !value.is_finite() {
            return Err(WorldEntityValueError::NonFiniteConfidence);
        }
        if !(0.0..=1.0).contains(&value) {
            return Err(WorldEntityValueError::ConfidenceOutOfRange);
        }
        Ok(Self(if value == 0.0 { 0.0 } else { value }))
    }

    /// Returns the confidence as a normalized floating-point value.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

/// Geometry carried by a bounded world entity record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldEntityGeometry {
    /// A point-like entity represented by a pose.
    Point {
        /// Pose in the entity's reference frame.
        pose: PlanarPose,
    },
    /// A planar box centered at a pose with non-negative half extents.
    Box {
        /// Center pose in the entity's reference frame.
        pose: PlanarPose,
        /// Half extent along the pose frame's X axis, in meters.
        half_extent_x_meters: f64,
        /// Half extent along the pose frame's Y axis, in meters.
        half_extent_y_meters: f64,
    },
}

impl WorldEntityGeometry {
    /// Creates a point geometry.
    #[must_use]
    pub const fn point(pose: PlanarPose) -> Self {
        Self::Point { pose }
    }

    /// Creates a finite planar box geometry.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityValueError`] when an extent is non-finite or
    /// negative.
    #[expect(
        clippy::similar_names,
        reason = "axis-aligned extents are intentionally paired"
    )]
    pub fn planar_box(
        pose: PlanarPose,
        half_extent_x_meters: f64,
        half_extent_y_meters: f64,
    ) -> Result<Self, WorldEntityValueError> {
        validate_extent(half_extent_x_meters)?;
        validate_extent(half_extent_y_meters)?;
        Ok(Self::Box {
            pose,
            half_extent_x_meters: canonicalize_zero(half_extent_x_meters),
            half_extent_y_meters: canonicalize_zero(half_extent_y_meters),
        })
    }

    /// Returns the geometry's reference frame.
    #[must_use]
    pub const fn frame(self) -> FrameId {
        match self {
            Self::Point { pose } | Self::Box { pose, .. } => pose.frame(),
        }
    }

    /// Returns the geometry center pose.
    #[must_use]
    pub const fn pose(self) -> PlanarPose {
        match self {
            Self::Point { pose } | Self::Box { pose, .. } => pose,
        }
    }
}

/// A typed world entity with provenance and an exclusive freshness deadline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldEntityRecord {
    class: WorldEntityClass,
    confidence: WorldEntityConfidence,
    entity_id: WorldEntityId,
    geometry: WorldEntityGeometry,
    observed_at: Timestamp,
    source: StateSourceId,
    valid_until: Timestamp,
    version: StateVersion,
}

impl WorldEntityRecord {
    /// Creates a validated world entity record.
    ///
    /// # Errors
    ///
    /// Returns [`WorldEntityValueError::InvalidValidity`] when the validity
    /// interval uses another clock or ends before the observation.
    #[expect(
        clippy::too_many_arguments,
        reason = "record constructor keeps all provenance explicit"
    )]
    pub fn new(
        entity_id: WorldEntityId,
        class: WorldEntityClass,
        geometry: WorldEntityGeometry,
        confidence: WorldEntityConfidence,
        version: StateVersion,
        source: StateSourceId,
        observed_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, WorldEntityValueError> {
        valid_until
            .checked_duration_since(observed_at)
            .map_err(WorldEntityValueError::InvalidValidity)?;
        Ok(Self {
            class,
            confidence,
            entity_id,
            geometry,
            observed_at,
            source,
            valid_until,
            version,
        })
    }

    /// Returns the stable entity identity.
    #[must_use]
    pub const fn entity_id(self) -> WorldEntityId {
        self.entity_id
    }

    /// Returns the semantic class.
    #[must_use]
    pub const fn class(self) -> WorldEntityClass {
        self.class
    }

    /// Returns the entity geometry.
    #[must_use]
    pub const fn geometry(self) -> WorldEntityGeometry {
        self.geometry
    }

    /// Returns the confidence value.
    #[must_use]
    pub const fn confidence(self) -> WorldEntityConfidence {
        self.confidence
    }

    /// Returns the producer source.
    #[must_use]
    pub const fn source(self) -> StateSourceId {
        self.source
    }

    /// Returns the source-local entity version.
    #[must_use]
    pub const fn version(self) -> StateVersion {
        self.version
    }

    /// Returns the observation time.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }

    /// Returns the exclusive freshness deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }

    /// Returns whether the record is stale at `at`.
    ///
    /// # Errors
    ///
    /// Returns [`TimeError`] when `at` uses an incomparable clock or precedes
    /// the observation.
    pub fn is_stale_at(self, at: Timestamp) -> Result<bool, TimeError> {
        at.checked_duration_since(self.observed_at)?;
        Ok(at.as_nanos() >= self.valid_until.as_nanos())
    }
}

/// An immutable complete entity selection associated with its read scene.
///
/// Construction preserves already validated values; it does not authenticate
/// the selection, prove catalog membership, or grant execution authority. The
/// owner must compare the complete record and revision with current evidence
/// at admission, command dispatch and outcome verification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldEntitySelection {
    record: WorldEntityRecord,
    scene_revision: WorldSceneRevision,
}

impl WorldEntitySelection {
    /// Captures the complete record and scene revision without refreshing time.
    #[must_use]
    pub const fn new(record: WorldEntityRecord, scene_revision: WorldSceneRevision) -> Self {
        Self {
            record,
            scene_revision,
        }
    }

    /// Returns all selected geometry, provenance and validity evidence.
    #[must_use]
    pub const fn record(self) -> WorldEntityRecord {
        self.record
    }

    /// Returns the exact scene revision captured with the entity.
    #[must_use]
    pub const fn scene_revision(self) -> WorldSceneRevision {
        self.scene_revision
    }
}

/// Failure to construct a finite and temporally coherent world entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldEntityValueError {
    /// Confidence was NaN or infinite.
    NonFiniteConfidence,
    /// Confidence was outside `[0, 1]`.
    ConfidenceOutOfRange,
    /// An extent was NaN or infinite.
    NonFiniteExtent,
    /// An extent was negative.
    NegativeExtent,
    /// Observation and validity timestamps were incoherent.
    InvalidValidity(TimeError),
}

impl fmt::Display for WorldEntityValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteConfidence => formatter.write_str("world confidence is not finite"),
            Self::ConfidenceOutOfRange => {
                formatter.write_str("world confidence must be within [0, 1]")
            }
            Self::NonFiniteExtent => formatter.write_str("world extent is not finite"),
            Self::NegativeExtent => formatter.write_str("world extent cannot be negative"),
            Self::InvalidValidity(error) => write!(formatter, "invalid world validity: {error}"),
        }
    }
}

impl Error for WorldEntityValueError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error) => Some(error),
            Self::NonFiniteConfidence
            | Self::ConfidenceOutOfRange
            | Self::NonFiniteExtent
            | Self::NegativeExtent => None,
        }
    }
}

fn validate_extent(value: f64) -> Result<(), WorldEntityValueError> {
    if !value.is_finite() {
        return Err(WorldEntityValueError::NonFiniteExtent);
    }
    if value < 0.0 {
        return Err(WorldEntityValueError::NegativeExtent);
    }
    Ok(())
}

const fn canonicalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

/// Maximum entity updates in one recorded World publication frame.
pub const MAX_WORLD_FRAME_ENTITIES: usize = 64;

/// Complete boundary metadata for one atomic incremental catalog frame.
///
/// Unmentioned entities remain retained; this is not a deletion or scene reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldFrameMetadata {
    commit_id: crate::EventId,
    previous_revision: WorldSceneRevision,
    revision: WorldSceneRevision,
    entity_count: u32,
    published_at: Timestamp,
}

/// Invalid bounded World frame boundary or entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldFrameError {
    /// Frame/entity/source/geometry identity is reserved zero.
    Identity,
    /// Frame is empty, too large or entry index is outside its declared count.
    Count,
    /// Revision must advance its predecessor exactly once without wrapping.
    Revision,
    /// Entry evidence is not fresh at the frame's publication time.
    Freshness,
}
impl fmt::Display for WorldFrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid World frame: {self:?}")
    }
}
impl Error for WorldFrameError {}

impl WorldFrameMetadata {
    /// Validates a non-empty bounded frame advancing its predecessor exactly once.
    ///
    /// # Errors
    /// Rejects zero commit identity, invalid count and skipped/overflowed revision.
    pub fn new(
        commit_id: crate::EventId,
        previous_revision: WorldSceneRevision,
        revision: WorldSceneRevision,
        entity_count: u32,
        published_at: Timestamp,
    ) -> Result<Self, WorldFrameError> {
        if commit_id.as_u128() == 0 {
            return Err(WorldFrameError::Identity);
        }
        if entity_count == 0
            || usize::try_from(entity_count).map_err(|_| WorldFrameError::Count)?
                > MAX_WORLD_FRAME_ENTITIES
        {
            return Err(WorldFrameError::Count);
        }
        if previous_revision.checked_next().ok() != Some(revision) {
            return Err(WorldFrameError::Revision);
        }
        Ok(Self {
            commit_id,
            previous_revision,
            revision,
            entity_count,
            published_at,
        })
    }
    /// Returns the causal identity of the final frame commit event.
    #[must_use]
    pub const fn commit_id(self) -> crate::EventId {
        self.commit_id
    }
    /// Returns the catalog revision before the atomic update.
    #[must_use]
    pub const fn previous_revision(self) -> WorldSceneRevision {
        self.previous_revision
    }
    /// Returns the revision visible only after complete commit.
    #[must_use]
    pub const fn revision(self) -> WorldSceneRevision {
        self.revision
    }
    /// Returns the bounded number of entries required before commit.
    #[must_use]
    pub const fn entity_count(self) -> u32 {
        self.entity_count
    }
    /// Returns the accepted publication instant without freshening observations.
    #[must_use]
    pub const fn published_at(self) -> Timestamp {
        self.published_at
    }
}

/// One complete entity in a bounded atomic World publication frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldFrameEntity {
    frame: WorldFrameMetadata,
    index: u32,
    record: WorldEntityRecord,
}
impl WorldFrameEntity {
    /// Validates entity identities, index and exclusive freshness at publication.
    ///
    /// # Errors
    /// Rejects reserved identities, an out-of-frame index and stale/foreign-clock evidence.
    pub fn new(
        frame: WorldFrameMetadata,
        index: u32,
        record: WorldEntityRecord,
    ) -> Result<Self, WorldFrameError> {
        if index >= frame.entity_count() {
            return Err(WorldFrameError::Count);
        }
        if record.entity_id().as_u128() == 0
            || record.source().as_u128() == 0
            || record.geometry().frame().as_u128() == 0
        {
            return Err(WorldFrameError::Identity);
        }
        if record.is_stale_at(frame.published_at()).ok() != Some(false) {
            return Err(WorldFrameError::Freshness);
        }
        Ok(Self {
            frame,
            index,
            record,
        })
    }
    /// Returns complete atomic frame boundary metadata.
    #[must_use]
    pub const fn frame(self) -> WorldFrameMetadata {
        self.frame
    }
    /// Returns the zero-based ordinal within this frame.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }
    /// Returns the complete accepted record, including geometry and validity.
    #[must_use]
    pub const fn record(self) -> WorldEntityRecord {
        self.record
    }
}

/// Complete small model-to-entity publication evidence retained for execution joins.
///
/// Bulk observation bytes remain adapter-owned. The nested inference execution
/// identity is preserved; it need not equal a later motion execution identity.
/// Construction checks consistency, not publisher authenticity or actual inference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldModelPublication {
    selection: WorldEntitySelection,
    input: crate::ModelStateTransportInput,
    completed_at: Timestamp,
    published_at: Timestamp,
    payload_valid_until: Option<Timestamp>,
}

/// Invalid model-to-World publication evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldModelPublicationError {
    /// Model, inference, entity, frame, scene or input provenance identity is missing.
    Identity,
    /// Exactly one accepted input observation field is required.
    InputLineage,
    /// Completion/publication clocks or ordering are incoherent.
    Time(TimeError),
    /// Inference completion reaches the exclusive request deadline.
    CompletionExpired,
    /// The entity does not retain the input acquisition instant.
    ObservationMismatch,
    /// Entity validity extends input or adapter payload validity.
    ValidityExtended,
    /// The entity is not fresh at publication time.
    EntityExpired,
}

impl fmt::Display for WorldModelPublicationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid World model publication: {self:?}")
    }
}
impl Error for WorldModelPublicationError {}

impl WorldModelPublication {
    /// Validates the complete entity, scene and one-field model envelope join.
    ///
    /// # Errors
    /// Rejects missing identities, inconsistent observation lineage, extended
    /// validity and invalid completion/publication ordering or exclusive expiry.
    pub fn new(
        selection: WorldEntitySelection,
        input: crate::ModelStateTransportInput,
        completed_at: Timestamp,
        published_at: Timestamp,
        payload_valid_until: Option<Timestamp>,
    ) -> Result<Self, WorldModelPublicationError> {
        use WorldModelPublicationError as E;
        let record = selection.record();
        if input.model_id().as_u128() == 0
            || input.inference_id().as_u128() == 0
            || input.execution_id().as_u128() == 0
            || record.entity_id().as_u128() == 0
            || record.source().as_u128() == 0
            || record.geometry().frame().as_u128() == 0
            || selection.scene_revision().get() == 0
        {
            return Err(E::Identity);
        }
        if input.state().field_count() != 1 {
            return Err(E::InputLineage);
        }
        let field = input.state().fields()[0].ok_or(E::InputLineage)?;
        if field.field_id().as_u128() == 0 || field.source().as_u128() == 0 {
            return Err(E::Identity);
        }
        completed_at
            .checked_duration_since(input.requested_at())
            .map_err(E::Time)?;
        let remaining = input
            .deadline()
            .checked_duration_since(completed_at)
            .map_err(E::Time)?;
        if remaining.is_zero() {
            return Err(E::CompletionExpired);
        }
        published_at
            .checked_duration_since(completed_at)
            .map_err(E::Time)?;
        if record.observed_at() != field.observed_at() {
            return Err(E::ObservationMismatch);
        }
        let mut until = field.valid_until();
        if let Some(payload_until) = payload_valid_until {
            payload_until
                .checked_duration_since(field.observed_at())
                .map_err(E::Time)?;
            if payload_until.as_nanos() < until.as_nanos() {
                until = payload_until;
            }
        }
        if record.valid_until().as_nanos() > until.as_nanos() {
            return Err(E::ValidityExtended);
        }
        if record.is_stale_at(published_at).map_err(E::Time)? {
            return Err(E::EntityExpired);
        }
        Ok(Self {
            selection,
            input,
            completed_at,
            published_at,
            payload_valid_until,
        })
    }
    /// Returns the complete accepted entity and publication scene revision.
    #[must_use]
    pub const fn selection(self) -> WorldEntitySelection {
        self.selection
    }
    /// Returns the exact model request metadata and input observation lineage.
    #[must_use]
    pub const fn input(self) -> crate::ModelStateTransportInput {
        self.input
    }
    /// Returns the inference completion instant.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
    /// Returns the catalog publication instant, without refreshing its validity.
    #[must_use]
    pub const fn published_at(self) -> Timestamp {
        self.published_at
    }
    /// Returns any earlier adapter-owned payload validity bound.
    #[must_use]
    pub const fn payload_valid_until(self) -> Option<Timestamp> {
        self.payload_valid_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClockDomain;

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
            nanos,
        )
    }

    fn pose() -> PlanarPose {
        PlanarPose::new(FrameId::from_u128(1), 1.0, 2.0, 0.0).expect("pose is finite")
    }

    #[test]
    fn confidence_and_extent_validation_are_fail_closed() {
        assert_eq!(
            WorldEntityConfidence::new(f64::NAN),
            Err(WorldEntityValueError::NonFiniteConfidence)
        );
        assert_eq!(
            WorldEntityConfidence::new(1.1),
            Err(WorldEntityValueError::ConfidenceOutOfRange)
        );
        assert_eq!(
            WorldEntityGeometry::planar_box(pose(), -1.0, 0.0),
            Err(WorldEntityValueError::NegativeExtent)
        );
    }

    #[test]
    fn record_preserves_geometry_and_provenance() {
        let geometry =
            WorldEntityGeometry::planar_box(pose(), 0.25, 0.5).expect("box extents are valid");
        let record = WorldEntityRecord::new(
            WorldEntityId::from_u128(7),
            WorldEntityClass::Object,
            geometry,
            WorldEntityConfidence::new(0.8).expect("confidence is valid"),
            StateVersion::new(3),
            StateSourceId::from_u128(4),
            time(10),
            time(20),
        )
        .expect("record is coherent");
        let selection = WorldEntitySelection::new(record, WorldSceneRevision::new(9));
        assert_eq!(selection.record(), record);
        assert_eq!(selection.scene_revision(), WorldSceneRevision::new(9));
        assert_ne!(
            selection,
            WorldEntitySelection::new(record, WorldSceneRevision::new(10))
        );
        assert_eq!(record.entity_id(), WorldEntityId::from_u128(7));
        assert_eq!(record.class(), WorldEntityClass::Object);
        assert_eq!(record.geometry().frame(), FrameId::from_u128(1));
        assert!((record.confidence().get() - 0.8).abs() < f64::EPSILON);
        assert!(!record.is_stale_at(time(19)).expect("clock is comparable"));
        assert!(record.is_stale_at(time(20)).expect("clock is comparable"));
    }
    fn publication_fixture() -> (WorldEntitySelection, crate::ModelStateTransportInput) {
        let record = WorldEntityRecord::new(
            WorldEntityId::from_u128(7),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(pose()),
            WorldEntityConfidence::new(0.9).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(4),
            time(0),
            time(100),
        )
        .expect("record");
        let binding = crate::StateViewBinding::new(crate::StateViewLineage::new(
            time(1),
            [crate::StateFieldLineage::new(
                crate::StateFieldId::from_u128(8),
                StateSourceId::from_u128(9),
                StateVersion::new(1),
                time(0),
                time(100),
            )],
        ))
        .expect("binding");
        let input = crate::ModelStateInput::new(
            crate::ModelId::from_u128(10),
            crate::ModelRevision::new(1).expect("revision"),
            crate::InferenceId::from_u128(11),
            crate::ExecutionId::from_u128(12),
            time(1),
            time(10),
            binding,
        )
        .expect("input");
        (
            WorldEntitySelection::new(record, WorldSceneRevision::new(1)),
            crate::ModelStateTransportInput::from_input(input).expect("metadata"),
        )
    }
    #[test]
    fn model_publication_is_complete_without_freshening_or_rewriting_inference() {
        let (selection, input) = publication_fixture();
        let publication =
            WorldModelPublication::new(selection, input, time(5), time(6), Some(time(100)))
                .expect("publication");
        assert_eq!(publication.selection(), selection);
        assert_eq!(publication.input(), input);
        assert_eq!(publication.completed_at(), time(5));
        assert_eq!(publication.published_at(), time(6));
        assert_eq!(publication.payload_valid_until(), Some(time(100)));
    }
    #[test]
    fn model_publication_rejects_invalid_time_identity_observation_and_extended_validity() {
        let (selection, input) = publication_fixture();
        for (completed, published, payload) in [
            (time(0), time(6), None),
            (time(10), time(10), None),
            (time(5), time(4), None),
            (time(5), time(100), None),
            (time(5), time(6), Some(time(99))),
            (
                time(5),
                Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 6),
                None,
            ),
        ] {
            assert!(
                WorldModelPublication::new(selection, input, completed, published, payload)
                    .is_err()
            );
        }
        assert_eq!(
            WorldModelPublication::new(
                WorldEntitySelection::new(selection.record(), WorldSceneRevision::FIRST),
                input,
                time(5),
                time(6),
                None
            ),
            Err(WorldModelPublicationError::Identity)
        );
        let original = selection.record();
        let changed = WorldEntityRecord::new(
            original.entity_id(),
            original.class(),
            original.geometry(),
            original.confidence(),
            original.version(),
            original.source(),
            time(2),
            time(100),
        )
        .expect("different observation");
        assert_eq!(
            WorldModelPublication::new(
                WorldEntitySelection::new(changed, selection.scene_revision()),
                input,
                time(5),
                time(6),
                None
            ),
            Err(WorldModelPublicationError::ObservationMismatch)
        );
    }
    #[test]
    fn frame_metadata_preserves_boundaries_and_validates_counts_and_revision() {
        let id = crate::EventId::from_u128(99);
        let frame = WorldFrameMetadata::new(
            id,
            WorldSceneRevision::FIRST,
            WorldSceneRevision::new(1),
            2,
            time(5),
        )
        .expect("frame");
        assert_eq!(frame.commit_id(), id);
        assert_eq!(frame.previous_revision(), WorldSceneRevision::FIRST);
        assert_eq!(frame.revision(), WorldSceneRevision::new(1));
        assert_eq!(frame.entity_count(), 2);
        assert_eq!(frame.published_at(), time(5));
        for count in [0, 65, u32::MAX] {
            assert!(
                WorldFrameMetadata::new(
                    id,
                    WorldSceneRevision::FIRST,
                    WorldSceneRevision::new(1),
                    count,
                    time(5)
                )
                .is_err()
            );
        }
        assert!(
            WorldFrameMetadata::new(
                crate::EventId::from_u128(0),
                WorldSceneRevision::FIRST,
                WorldSceneRevision::new(1),
                1,
                time(5)
            )
            .is_err()
        );
        assert!(
            WorldFrameMetadata::new(
                id,
                WorldSceneRevision::FIRST,
                WorldSceneRevision::new(2),
                1,
                time(5)
            )
            .is_err()
        );
        assert!(
            WorldFrameMetadata::new(
                id,
                WorldSceneRevision::new(u64::MAX),
                WorldSceneRevision::FIRST,
                1,
                time(5)
            )
            .is_err()
        );
    }
    #[test]
    fn frame_entry_and_commit_require_freshness_valid_ordinal_and_exact_commit_identity() {
        let (selection, _) = publication_fixture();
        let frame = WorldFrameMetadata::new(
            crate::EventId::from_u128(99),
            WorldSceneRevision::FIRST,
            WorldSceneRevision::new(1),
            1,
            time(5),
        )
        .expect("frame");
        let entry = WorldFrameEntity::new(frame, 0, selection.record()).expect("entry");
        assert_eq!(entry.frame(), frame);
        assert_eq!(entry.index(), 0);
        assert_eq!(entry.record(), selection.record());
        assert!(WorldFrameEntity::new(frame, 1, selection.record()).is_err());
        let expired = WorldFrameMetadata::new(
            frame.commit_id(),
            frame.previous_revision(),
            frame.revision(),
            1,
            time(100),
        )
        .expect("boundary");
        assert_eq!(
            WorldFrameEntity::new(expired, 0, selection.record()),
            Err(WorldFrameError::Freshness)
        );
        assert_eq!(
            crate::ExecutionEvent::new(
                crate::EventId::from_u128(98),
                crate::EpisodeId::from_u128(1),
                crate::ExecutionId::from_u128(1),
                crate::EventSequence::FIRST,
                time(5),
                crate::ExecutionEventPayload::WorldFrameCommitted { frame }
            ),
            Err(crate::EventCreationError::InvalidWorldFrameCommit)
        );
    }
}

/// Trusted owner's explicit reason for removing an entity from accepted visibility.
/// A negative detector result does not automatically create this decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldEntityInvalidationReason {
    /// Accepted perception indicates the selected target is no longer available.
    PerceptionLost,
    /// The owning observation source is unavailable.
    SourceUnavailable,
    /// Trusted task composition explicitly revoked this entity.
    OwnerRevoked,
}

/// Complete atomic accepted-scene invalidation; it retains the last record.
/// This never grants authority, renews freshness or erases prior physical effects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldEntityInvalidation {
    selection: WorldEntitySelection,
    revision: WorldSceneRevision,
    reason: WorldEntityInvalidationReason,
    invalidated_at: Timestamp,
}

/// Invalid explicit World absence evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldEntityInvalidationError {
    /// Selected entity, source or accepted scene identity is reserved zero.
    Identity,
    /// Invalidation must advance the selected scene exactly once.
    Revision,
    /// Invalidation predates acquisition or uses a different clock.
    Time(crate::TimeError),
}
impl fmt::Display for WorldEntityInvalidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid World entity invalidation: {self:?}")
    }
}
impl Error for WorldEntityInvalidationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Identity | Self::Revision => None,
        }
    }
}
impl WorldEntityInvalidation {
    /// Validates exact previous record/revision and explicit absence time.
    /// Expired entities may be invalidated; disappearance does not renew validity.
    /// # Errors
    /// Rejects reserved identities, skipped/overflowed revisions or invalid clocks.
    pub fn new(
        selection: WorldEntitySelection,
        revision: WorldSceneRevision,
        reason: WorldEntityInvalidationReason,
        invalidated_at: Timestamp,
    ) -> Result<Self, WorldEntityInvalidationError> {
        if selection.record().entity_id().as_u128() == 0
            || selection.record().source().as_u128() == 0
            || selection.scene_revision().get() == 0
        {
            return Err(WorldEntityInvalidationError::Identity);
        }
        if selection.scene_revision().checked_next().ok() != Some(revision) {
            return Err(WorldEntityInvalidationError::Revision);
        }
        invalidated_at
            .checked_duration_since(selection.record().observed_at())
            .map_err(WorldEntityInvalidationError::Time)?;
        Ok(Self {
            selection,
            revision,
            reason,
            invalidated_at,
        })
    }
    /// Returns the complete accepted record and scene before removal.
    #[must_use]
    pub const fn selection(self) -> WorldEntitySelection {
        self.selection
    }
    /// Returns the scene visible after this atomic absence decision.
    #[must_use]
    pub const fn revision(self) -> WorldSceneRevision {
        self.revision
    }
    /// Returns the trusted owner's reason; not a detector authenticity claim.
    #[must_use]
    pub const fn reason(self) -> WorldEntityInvalidationReason {
        self.reason
    }
    /// Returns the actual acceptance time of absence.
    #[must_use]
    pub const fn invalidated_at(self) -> Timestamp {
        self.invalidated_at
    }
}
