//! Bounded image provenance and calibrated planar projection contracts.
//!
//! These values carry metadata only. Declared rectification and calibration
//! are evidence to compare with trusted configuration, not proof of camera
//! accuracy, authenticity, collision freedom or the physical plane assumption.

use std::{error::Error, fmt, num::NonZeroU128};

use crate::{
    BulkDataDigest, BulkDataKind, BulkDataTransportReference, FrameId, PlanarPose, StateSourceId,
    StateVersion, TimeError, Timestamp,
};

/// Width and height of the first supported visual-model image.
pub const LANDMARK_IMAGE_SIDE: u32 = 64;
/// RGB8 byte count; image storage remains behind a bulk handle.
pub const LANDMARK_IMAGE_BYTES: u64 = 64 * 64 * 3;
/// Prepared NCHW float32 byte count for the supported image model.
pub const LANDMARK_TENSOR_BYTES: u64 = LANDMARK_IMAGE_BYTES * 4;

/// Non-zero identity of an independently versioned planar calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanarCalibrationId(NonZeroU128);

impl PlanarCalibrationId {
    /// Creates an identity; zero is reserved for absent calibration.
    #[must_use]
    pub const fn new(value: u128) -> Option<Self> {
        match NonZeroU128::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the stable identity representation.
    #[must_use]
    pub const fn as_u128(self) -> u128 {
        self.0.get()
    }
}

/// Maximum retained owner calibration transitions; never evict causal history.
pub const MAX_CALIBRATION_HISTORY: usize = 64;

/// Explicit reason an owner stopped accepting its current calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationInvalidationReason {
    /// Trusted owner withdrew its approval.
    Withdrawn,
    /// Camera geometry or configuration changed.
    CameraConfigurationChanged,
    /// Independent calibration qualification rejected the configuration.
    QualificationRejected,
}

/// Accepted configuration or explicit absence; neither grants actuator authority.
// Fixed inline metadata keeps the bounded history preallocated without heap pointers.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalibrationAcceptanceChange {
    /// Independently accepted immutable configuration.
    Accepted(PlanarImageCalibration),
    /// Explicitly withdrawn acceptance; distinct from missing history.
    Invalidated(CalibrationInvalidationReason),
}

/// Owner-stamped calibration transition, not proof of authenticity or accuracy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalibrationAcceptance {
    owner: StateSourceId,
    revision: StateVersion,
    accepted_at: Timestamp,
    change: CalibrationAcceptanceChange,
}
impl CalibrationAcceptance {
    /// Creates metadata for a trusted owner's acceptance or invalidation.
    /// # Errors
    /// Rejects missing owner/revision and acceptance outside calibration validity.
    pub fn new(
        owner: StateSourceId,
        revision: StateVersion,
        accepted_at: Timestamp,
        change: CalibrationAcceptanceChange,
    ) -> Result<Self, CalibrationHistoryError> {
        if owner.as_u128() == 0 || revision.get() == 0 {
            return Err(CalibrationHistoryError::MissingIdentity);
        }
        if let CalibrationAcceptanceChange::Accepted(calibration) = change {
            let spec = calibration.spec();
            fresh(spec.observed_at, spec.valid_until, accepted_at)
                .map_err(CalibrationHistoryError::Calibration)?;
        }
        Ok(Self {
            owner,
            revision,
            accepted_at,
            change,
        })
    }
    /// Returns the accepting owner's source, distinct from the calibration producer.
    #[must_use]
    pub const fn owner(self) -> StateSourceId {
        self.owner
    }
    /// Returns the owner's transition revision, including invalidations.
    #[must_use]
    pub const fn revision(self) -> StateVersion {
        self.revision
    }
    /// Returns the original acceptance time in its retained clock.
    #[must_use]
    pub const fn accepted_at(self) -> Timestamp {
        self.accepted_at
    }
    /// Returns the immutable configuration or explicit invalidation reason.
    #[must_use]
    pub const fn change(self) -> CalibrationAcceptanceChange {
        self.change
    }
}

/// Named failures of the bounded calibration acceptance contract.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalibrationHistoryError {
    /// Capacity must be between one and the fixed maximum.
    InvalidCapacity,
    /// Owner and transition revision must be nonzero.
    MissingIdentity,
    /// Owner or a previously seen calibration's producer changed.
    Source,
    /// Owner revision or calibration version failed to increase.
    Revision,
    /// Acceptance time equals the last transition and cannot order a new decision.
    NonIncreasingTime,
    /// Retained history is full; no transition was applied or evicted.
    Capacity,
    /// Acceptance/decision time is incomparable or regresses.
    Time(TimeError),
    /// Accepted calibration is not valid at its original acceptance time.
    Calibration(VisionContractError),
}
impl fmt::Display for CalibrationHistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "calibration history: {self:?}")
    }
}
impl Error for CalibrationHistoryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Calibration(error) => Some(error),
            _ => None,
        }
    }
}

/// Preallocated independent owner acceptance history for decision-time replay.
///
/// This stores metadata only and never reads a device, model, network or clock.
/// An invalidation does not erase producer/version history. Accepting the same
/// calibration identity again requires a newer producer version. A retained
/// accepted configuration still needs freshness checks at the decision time.
#[derive(Debug)]
pub struct CalibrationAcceptanceHistory<const N: usize> {
    owner: StateSourceId,
    entries: [Option<CalibrationAcceptance>; N],
    len: usize,
}
impl<const N: usize> CalibrationAcceptanceHistory<N> {
    /// Creates an empty history bound to one independently trusted owner.
    /// # Errors
    /// Rejects a zero owner or capacity outside the fixed bound.
    pub fn new(owner: StateSourceId) -> Result<Self, CalibrationHistoryError> {
        if N == 0 || N > MAX_CALIBRATION_HISTORY {
            return Err(CalibrationHistoryError::InvalidCapacity);
        }
        if owner.as_u128() == 0 {
            return Err(CalibrationHistoryError::MissingIdentity);
        }
        Ok(Self {
            owner,
            entries: [None; N],
            len: 0,
        })
    }
    /// Returns retained transition count, including invalidations.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }
    /// Returns whether acceptance is still unknown.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Returns retained transitions in original causal order, without allocation.
    #[must_use]
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &CalibrationAcceptance> {
        self.entries[..self.len].iter().flatten()
    }
    /// Atomically retains one transition without evicting previous evidence.
    /// # Errors
    /// Rejects capacity, owner mismatch, stale revisions, producer substitution,
    /// non-increasing/incomparable acceptance or regressing calibration observation time.
    pub fn push(&mut self, entry: CalibrationAcceptance) -> Result<(), CalibrationHistoryError> {
        self.validate_next(entry)?;
        self.entries[self.len] = Some(entry);
        self.len += 1;
        Ok(())
    }
    /// Checks a proposed transition without modifying history or allocating.
    ///
    /// This supports record-before-apply in a sole owner. The owner must not
    /// mutate history between this validation and appending the same entry.
    /// # Errors
    /// Returns the same capacity, identity, revision and time errors as push.
    pub fn validate_next(
        &self,
        entry: CalibrationAcceptance,
    ) -> Result<(), CalibrationHistoryError> {
        if self.len == N {
            return Err(CalibrationHistoryError::Capacity);
        }
        if entry.owner != self.owner {
            return Err(CalibrationHistoryError::Source);
        }
        if let Some(previous) = self.entries().next_back() {
            if entry.revision <= previous.revision {
                return Err(CalibrationHistoryError::Revision);
            }
            let elapsed = entry
                .accepted_at
                .checked_duration_since(previous.accepted_at)
                .map_err(CalibrationHistoryError::Time)?;
            if elapsed.is_zero() {
                return Err(CalibrationHistoryError::NonIncreasingTime);
            }
        }
        if let CalibrationAcceptanceChange::Accepted(current) = entry.change {
            let spec = current.spec();
            for previous in self.entries() {
                if let CalibrationAcceptanceChange::Accepted(old) = previous.change {
                    let old = old.spec();
                    if old.id == spec.id {
                        if old.source != spec.source {
                            return Err(CalibrationHistoryError::Source);
                        }
                        if spec.version <= old.version {
                            return Err(CalibrationHistoryError::Revision);
                        }
                        spec.observed_at
                            .checked_duration_since(old.observed_at)
                            .map_err(CalibrationHistoryError::Time)?;
                    }
                }
            }
        }
        Ok(())
    }
    /// Selects the last transition accepted at or before the decision time.
    ///
    /// Future acceptance never changes an earlier decision; None means unknown,
    /// while an Invalidated entry means explicit absence. This does not renew or
    /// establish freshness of an Accepted calibration.
    /// # Errors
    /// Rejects a decision clock incomparable with the retained acceptance clock.
    pub fn at(
        &self,
        at: Timestamp,
    ) -> Result<Option<&CalibrationAcceptance>, CalibrationHistoryError> {
        let Some(first) = self.entries().next() else {
            return Ok(None);
        };
        match at.checked_duration_since(first.accepted_at) {
            Ok(_) => {}
            Err(TimeError::BeforeStart { .. }) => return Ok(None),
            Err(error) => return Err(CalibrationHistoryError::Time(error)),
        }
        Ok(self
            .entries()
            .rev()
            .find(|entry| entry.accepted_at.as_nanos() <= at.as_nanos()))
    }
}

/// Explicit image geometry; uncorrected distortion never permits projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageRectification {
    /// An explicitly configured ideal pinhole image, e.g. a simulation source.
    IdealPinhole {
        /// Digest of the retained ideal-camera configuration.
        configuration: BulkDataDigest,
    },
    /// A corrected image with a retained correction-configuration digest.
    Corrected {
        /// Digest binding the lens parameters and correction procedure.
        configuration: BulkDataDigest,
    },
    /// Distortion has not been qualified or corrected.
    Uncorrected,
}

impl ImageRectification {
    fn validate(self) -> Result<(), VisionContractError> {
        match self {
            Self::Uncorrected => Err(VisionContractError::UncorrectedImage),
            Self::IdealPinhole { configuration } | Self::Corrected { configuration }
                if configuration.as_bytes().iter().all(|byte| *byte == 0) =>
            {
                Err(VisionContractError::MissingRectificationConfiguration)
            }
            _ => Ok(()),
        }
    }
}

/// A finite pixel-center location; origin is the top-left pixel center.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImagePixel {
    x: f64,
    y: f64,
}

impl ImagePixel {
    /// Creates a location inside the supported 64-by-64 image.
    ///
    /// # Errors
    /// Rejects non-finite values or coordinates outside `[0, 63]`.
    pub fn new(x: f64, y: f64) -> Result<Self, VisionContractError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(VisionContractError::NonFinite);
        }
        if !(0.0..=63.0).contains(&x) || !(0.0..=63.0).contains(&y) {
            return Err(VisionContractError::PixelOutsideImage);
        }
        Ok(Self { x, y })
    }

    /// Returns horizontal pixel-center coordinate.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns vertical pixel-center coordinate.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y
    }
}

/// Inclusive, non-empty calibrated pixel-center region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalibratedImageRegion {
    minimum: ImagePixel,
    maximum: ImagePixel,
}

/// Finite image-space component summary, independent of metric coordinates.
///
/// Bounds are inclusive integer pixel centers. Confidence is the arithmetic
/// mean of foreground probabilities, not a calibrated accuracy estimate.
/// Structural validation does not prove that retained image bytes produced it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandmarkPixelDetection {
    bounds: [u32; 4],
    area: u32,
    centroid: ImagePixel,
    confidence: crate::WorldEntityConfidence,
}

impl LandmarkPixelDetection {
    /// Validates inclusive `[min_x,min_y,max_x,max_y]`, area and centroid.
    /// # Errors
    /// Rejects reversed/out-of-image bounds, zero/excess area, or a centroid
    /// outside the bounds. Border and task-specific acceptance belong to the
    /// reviewed detection profile, not this representation constructor.
    pub fn new(
        bounds: [u32; 4],
        area: u32,
        centroid: ImagePixel,
        confidence: crate::WorldEntityConfidence,
    ) -> Result<Self, VisionContractError> {
        let [x0, y0, x1, y1] = bounds;
        if x0 > x1 || y0 > y1 || x1 >= LANDMARK_IMAGE_SIDE || y1 >= LANDMARK_IMAGE_SIDE {
            return Err(VisionContractError::InvalidDetection);
        }
        if area == 0
            || area > (x1 - x0 + 1) * (y1 - y0 + 1)
            || centroid.x < f64::from(x0)
            || centroid.x > f64::from(x1)
            || centroid.y < f64::from(y0)
            || centroid.y > f64::from(y1)
        {
            return Err(VisionContractError::InvalidDetection);
        }
        Ok(Self {
            bounds,
            area,
            centroid,
            confidence,
        })
    }

    /// Returns inclusive pixel-center bounds in image coordinates.
    #[must_use]
    pub const fn bounds(self) -> [u32; 4] {
        self.bounds
    }
    /// Returns the number of foreground pixels in this component.
    #[must_use]
    pub const fn area(self) -> u32 {
        self.area
    }
    /// Returns the unweighted foreground pixel-center centroid.
    #[must_use]
    pub const fn centroid(self) -> ImagePixel {
        self.centroid
    }
    /// Returns mean foreground probability, without an accuracy claim.
    #[must_use]
    pub const fn confidence(self) -> crate::WorldEntityConfidence {
        self.confidence
    }
}

impl CalibratedImageRegion {
    /// Creates a region with strictly positive width and height.
    ///
    /// # Errors
    /// Rejects reversed or degenerate bounds.
    pub fn new(minimum: ImagePixel, maximum: ImagePixel) -> Result<Self, VisionContractError> {
        if minimum.x >= maximum.x || minimum.y >= maximum.y {
            return Err(VisionContractError::InvalidRegion);
        }
        Ok(Self { minimum, maximum })
    }

    /// Returns the lower and upper inclusive pixel-center bounds.
    #[must_use]
    pub const fn bounds(self) -> (ImagePixel, ImagePixel) {
        (self.minimum, self.maximum)
    }

    /// Reports whether the location is in the calibrated region.
    #[must_use]
    pub fn contains(self, pixel: ImagePixel) -> bool {
        pixel.x >= self.minimum.x
            && pixel.x <= self.maximum.x
            && pixel.y >= self.minimum.y
            && pixel.y <= self.maximum.y
    }
}

/// Immutable packed RGB8 image metadata for the fixed visual task.
///
/// Shape is `[64,64,3]`, schema revision is 1, and bytes remain external.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LandmarkImage {
    reference: BulkDataTransportReference,
    rectification: ImageRectification,
}

impl LandmarkImage {
    /// Validates the fixed RGB schema and explicit corrected camera geometry.
    ///
    /// # Errors
    /// Rejects shape/length/schema/kind mismatch, zero source/frame/version,
    /// an empty validity window, or absent rectification configuration.
    pub fn new(
        reference: BulkDataTransportReference,
        rectification: ImageRectification,
    ) -> Result<Self, VisionContractError> {
        let d = reference.descriptor();
        if d.kind() != BulkDataKind::Image
            || d.schema_revision().get() != 1
            || d.shape().rank() != 3
            || d.shape().dimensions() != [64, 64, 3, 0]
            || d.byte_length() != LANDMARK_IMAGE_BYTES
        {
            return Err(VisionContractError::ImageSchema);
        }
        if d.source().as_u128() == 0
            || d.state_version().get() == 0
            || d.frame_id().is_none_or(|frame| frame.as_u128() == 0)
        {
            return Err(VisionContractError::MissingIdentity);
        }
        window(d.observed_at(), d.valid_until())?;
        rectification.validate()?;
        Ok(Self {
            reference,
            rectification,
        })
    }

    /// Returns exact namespace/generations/handle/digest and acquisition metadata.
    #[must_use]
    pub const fn reference(self) -> BulkDataTransportReference {
        self.reference
    }

    /// Returns the declared rectification evidence to compare with calibration.
    #[must_use]
    pub const fn rectification(self) -> ImageRectification {
        self.rectification
    }
}

/// Immutable relation between original RGB8 image and normalized model tensor.
///
/// Preprocessing is exactly RGB8 -> NCHW float32 in `[0,1]`, with no resizing,
/// cropping or coordinate transform. Metadata cannot prove the bytes were
/// prepared correctly; the adapter must verify bytes/digests and preprocessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VisionPreparationEvidence {
    image: LandmarkImage,
    tensor: BulkDataTransportReference,
    prepared_at: Timestamp,
}

impl VisionPreparationEvidence {
    /// Binds the fixed tensor to original acquisition/version/frame.
    ///
    /// A distinct tensor producer is allowed and retained verbatim. Preparation
    /// may shorten freshness but cannot renew the camera acquisition deadline.
    /// # Errors
    /// Rejects the wrong tensor schema, aliased image storage, rewritten
    /// acquisition/version/frame, extended expiry, or an invalid preparation time.
    pub fn new(
        image: LandmarkImage,
        tensor: BulkDataTransportReference,
        prepared_at: Timestamp,
    ) -> Result<Self, VisionContractError> {
        let d = tensor.descriptor();
        let original = image.reference.descriptor();
        if d.kind() != BulkDataKind::Tensor
            || d.schema_revision().get() != 1
            || d.shape().rank() != 4
            || d.shape().dimensions() != [1, 3, 64, 64]
            || d.byte_length() != LANDMARK_TENSOR_BYTES
        {
            return Err(VisionContractError::TensorSchema);
        }
        if d.source().as_u128() == 0 {
            return Err(VisionContractError::MissingIdentity);
        }
        if tensor.namespace() == image.reference.namespace()
            && tensor.runtime_generation() == image.reference.runtime_generation()
            && tensor.pool_generation() == image.reference.pool_generation()
            && d.handle() == original.handle()
        {
            return Err(VisionContractError::AliasedPreparation);
        }
        if d.observed_at() != original.observed_at()
            || d.state_version() != original.state_version()
            || d.frame_id() != original.frame_id()
        {
            return Err(VisionContractError::PreparationLineage);
        }
        window(d.observed_at(), d.valid_until())?;
        d.valid_until()
            .checked_duration_since(original.observed_at())
            .map_err(VisionContractError::Time)?;
        if d.valid_until().as_nanos() > original.valid_until().as_nanos() {
            return Err(VisionContractError::ExtendedValidity);
        }
        fresh(d.observed_at(), d.valid_until(), prepared_at)?;
        Ok(Self {
            image,
            tensor,
            prepared_at,
        })
    }

    /// Returns the original image metadata without copying image bytes.
    #[must_use]
    pub const fn image(self) -> LandmarkImage {
        self.image
    }

    /// Returns the prepared tensor reference, including its distinct producer.
    #[must_use]
    pub const fn tensor(self) -> BulkDataTransportReference {
        self.tensor
    }

    /// Returns preprocessing completion time, never substituted for acquisition.
    #[must_use]
    pub const fn prepared_at(self) -> Timestamp {
        self.prepared_at
    }
}

/// Unvalidated configuration snapshot; use [`PlanarImageCalibration::new`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarImageCalibrationSpec {
    /// Stable calibration identity.
    pub id: PlanarCalibrationId,
    /// Source that produced calibration evidence.
    pub source: StateSourceId,
    /// Monotonic non-zero calibration version.
    pub version: StateVersion,
    /// Original calibration observation time.
    pub observed_at: Timestamp,
    /// Exclusive calibration deadline.
    pub valid_until: Timestamp,
    /// Camera image coordinate frame.
    pub camera_frame: FrameId,
    /// Metric plane coordinate frame.
    pub target_frame: FrameId,
    /// Frozen supported image width.
    pub width: u32,
    /// Frozen supported image height.
    pub height: u32,
    /// Rectification configuration applicable to this calibration.
    pub rectification: ImageRectification,
    /// Applicable image-center region.
    pub region: CalibratedImageRegion,
    /// Row-major homogeneous pixel-to-meter plane transform.
    pub pixel_to_plane: [f64; 9],
}

/// Validated immutable calibration for one fixed rectified image plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarImageCalibration {
    spec: PlanarImageCalibrationSpec,
    normalized: [f64; 9],
}

impl PlanarImageCalibration {
    /// Validates identity, image size, geometry, time and invertible transform.
    ///
    /// # Errors
    /// Rejects non-finite or numerically degenerate transforms. The determinant
    /// threshold is `1e-12` after normalization by the largest coefficient;
    /// this conservative numerical acceptance is not a physical accuracy bound.
    pub fn new(spec: PlanarImageCalibrationSpec) -> Result<Self, VisionContractError> {
        if spec.source.as_u128() == 0
            || spec.version.get() == 0
            || spec.camera_frame.as_u128() == 0
            || spec.target_frame.as_u128() == 0
            || spec.camera_frame == spec.target_frame
        {
            return Err(VisionContractError::MissingIdentity);
        }
        if spec.width != LANDMARK_IMAGE_SIDE || spec.height != LANDMARK_IMAGE_SIDE {
            return Err(VisionContractError::ImageSchema);
        }
        window(spec.observed_at, spec.valid_until)?;
        spec.rectification.validate()?;
        if spec.pixel_to_plane.iter().any(|v| !v.is_finite()) {
            return Err(VisionContractError::NonFinite);
        }
        let scale = spec
            .pixel_to_plane
            .iter()
            .fold(0.0_f64, |scale, v| scale.max(v.abs()));
        if scale == 0.0 {
            return Err(VisionContractError::DegenerateCalibration);
        }
        let h = spec.pixel_to_plane.map(|v| v / scale);
        let determinant = h[0] * (h[4] * h[8] - h[5] * h[7]) - h[1] * (h[3] * h[8] - h[5] * h[6])
            + h[2] * (h[3] * h[7] - h[4] * h[6]);
        if determinant.abs() <= 1e-12 {
            return Err(VisionContractError::DegenerateCalibration);
        }
        Ok(Self {
            spec,
            normalized: h,
        })
    }

    /// Returns the exact retained configuration, including the unscaled matrix.
    #[must_use]
    pub const fn spec(self) -> PlanarImageCalibrationSpec {
        self.spec
    }

    /// Projects a pixel center after comparing image geometry and freshness.
    ///
    /// # Errors
    /// Rejects stale/incomparable times, camera/rectification mismatch, pixels
    /// outside the calibrated region, near-zero homogeneous denominator or
    /// non-finite metric results. Heading is zero; no orientation is inferred.
    pub fn project(
        self,
        image: LandmarkImage,
        pixel: ImagePixel,
        at: Timestamp,
    ) -> Result<PlanarPose, VisionContractError> {
        let d = image.reference.descriptor();
        if d.frame_id() != Some(self.spec.camera_frame) {
            return Err(VisionContractError::CameraFrameMismatch);
        }
        if image.rectification != self.spec.rectification {
            return Err(VisionContractError::RectificationMismatch);
        }
        fresh(d.observed_at(), d.valid_until(), at)?;
        fresh(self.spec.observed_at, self.spec.valid_until, at)?;
        if !self.spec.region.contains(pixel) {
            return Err(VisionContractError::OutsideCalibration);
        }
        let h = self.normalized;
        let denominator = h[6] * pixel.x + h[7] * pixel.y + h[8];
        if denominator.abs() <= 1e-12 {
            return Err(VisionContractError::ProjectionHorizon);
        }
        let x = (h[0] * pixel.x + h[1] * pixel.y + h[2]) / denominator;
        let y = (h[3] * pixel.x + h[4] * pixel.y + h[5]) / denominator;
        PlanarPose::new(self.spec.target_frame, x, y, 0.0)
            .map_err(|_| VisionContractError::NonFinite)
    }
}

fn window(start: Timestamp, end: Timestamp) -> Result<(), VisionContractError> {
    if end
        .checked_duration_since(start)
        .map_err(VisionContractError::Time)?
        .is_zero()
    {
        return Err(VisionContractError::EmptyValidity);
    }
    Ok(())
}

/// Small calibrated visual evidence; bulk bytes remain behind original handles.
/// Construction recomputes projection and checks provenance, not inference or
/// physical accuracy. Trusted model/profile comparison is a separate boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualProjectionEvidence {
    preparation: VisionPreparationEvidence,
    calibration: PlanarImageCalibration,
    detection: LandmarkPixelDetection,
    record: crate::WorldEntityRecord,
    processed_at: Timestamp,
}
impl VisualProjectionEvidence {
    /// Checks metric geometry against the retained pixel/calibration evidence.
    /// # Errors
    /// Rejects record substitution, stale data, non-planar or out-of-region
    /// components, changed acquisition/version/confidence and renewed validity.
    pub fn new(
        preparation: VisionPreparationEvidence,
        calibration: PlanarImageCalibration,
        detection: LandmarkPixelDetection,
        record: crate::WorldEntityRecord,
        processed_at: Timestamp,
    ) -> Result<Self, VisionContractError> {
        let image = preparation.image();
        let d = image.reference().descriptor();
        let tensor = preparation.tensor().descriptor();
        fresh(tensor.observed_at(), tensor.valid_until(), processed_at)?;
        processed_at
            .checked_duration_since(preparation.prepared_at())
            .map_err(VisionContractError::Time)?;
        let point = calibration.project(image, detection.centroid(), processed_at)?;
        let [x0, y0, x1, y1] = detection.bounds();
        for (x, y) in [(x0, y0), (x1, y1)] {
            if !calibration
                .spec()
                .region
                .contains(ImagePixel::new(f64::from(x), f64::from(y))?)
            {
                return Err(VisionContractError::OutsideCalibration);
            }
        }
        if record.entity_id().as_u128() == 0 || record.source().as_u128() == 0 {
            return Err(VisionContractError::MissingIdentity);
        }
        if record.class() != crate::WorldEntityClass::Landmark
            || record.geometry() != crate::WorldEntityGeometry::point(point)
            || record.confidence() != detection.confidence()
            || record.observed_at() != d.observed_at()
            || record.version() != d.state_version()
        {
            return Err(VisionContractError::ProjectionRecordMismatch);
        }
        record
            .valid_until()
            .checked_duration_since(record.observed_at())
            .map_err(VisionContractError::Time)?;
        if record.valid_until().as_nanos() > tensor.valid_until().as_nanos()
            || record.valid_until().as_nanos() > calibration.spec().valid_until.as_nanos()
        {
            return Err(VisionContractError::ExtendedValidity);
        }
        fresh(record.observed_at(), record.valid_until(), processed_at)?;
        Ok(Self {
            preparation,
            calibration,
            detection,
            record,
            processed_at,
        })
    }
    /// Returns exact original and prepared bulk reference provenance.
    #[must_use]
    pub const fn preparation(self) -> VisionPreparationEvidence {
        self.preparation
    }
    /// Returns independent immutable planar calibration.
    #[must_use]
    pub const fn calibration(self) -> PlanarImageCalibration {
        self.calibration
    }
    /// Returns accepted image-space component evidence.
    #[must_use]
    pub const fn detection(self) -> LandmarkPixelDetection {
        self.detection
    }
    /// Returns the checked metric point and original acquisition provenance.
    #[must_use]
    pub const fn record(self) -> crate::WorldEntityRecord {
        self.record
    }
    /// Returns processing time, separately from inference completion.
    #[must_use]
    pub const fn processed_at(self) -> Timestamp {
        self.processed_at
    }
}

/// Metadata-only visual payload introspection for the trusted publication owner.
/// No device, native model or bulk reader handle is exposed.
pub trait VisualModelStatePayload: crate::ModelStatePayload<2> {
    /// Returns exact preparation evidence captured for this request.
    fn preparation_evidence(&self) -> VisionPreparationEvidence;
    /// Returns the independently captured calibration.
    fn calibration_evidence(&self) -> PlanarImageCalibration;
    /// Returns distinct original-image/calibration field roles, in that order.
    fn visual_fields(&self) -> [crate::StateFieldId; 2];
}

/// Trusted owner configuration, not configuration recovered from an event log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualPublicationProfile {
    /// Reviewed descriptor binding identity/revision to the frozen artifact.
    pub model: crate::ModelDescriptor,
    /// Trusted task entity; this profile does not implement target tracking.
    pub entity: crate::WorldEntityId,
    /// Configured perception record producer.
    pub producer: StateSourceId,
    /// Image and calibration field identities, in that order.
    pub fields: [crate::StateFieldId; 2],
    /// Original camera producer.
    pub camera_source: StateSourceId,
    /// Reviewed RGB preparation producer.
    pub preparer_source: StateSourceId,
    /// Exact currently reviewed calibration, including source/version/geometry.
    pub calibration: PlanarImageCalibration,
}

/// Complete double-field model-to-World publication witness.
/// This validates metadata consistency, not publisher authentication or actual
/// inference. Offline verification needs an independently trusted profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldVisualPublication {
    selection: crate::WorldEntitySelection,
    input: crate::ModelStateTransportInput,
    projection: VisualProjectionEvidence,
    artifact: crate::ModelArtifactDigest,
    fields: [crate::StateFieldId; 2],
    completed_at: Timestamp,
    published_at: Timestamp,
}
impl WorldVisualPublication {
    /// Validates exactly two complete role lineages and unchanged acquisition.
    /// # Errors
    /// Rejects missing/substituted identities, roles, timing, projection record,
    /// renewed validity or publication at an exclusive input/record deadline.
    pub fn new(
        selection: crate::WorldEntitySelection,
        input: crate::ModelStateTransportInput,
        projection: VisualProjectionEvidence,
        artifact: crate::ModelArtifactDigest,
        fields: [crate::StateFieldId; 2],
        completed_at: Timestamp,
        published_at: Timestamp,
    ) -> Result<Self, VisionContractError> {
        if input.model_id().as_u128() == 0
            || input.inference_id().as_u128() == 0
            || input.execution_id().as_u128() == 0
            || selection.scene_revision().get() == 0
            || fields.iter().any(|f| f.as_u128() == 0)
            || fields[0] == fields[1]
            || artifact.as_bytes().iter().all(|b| *b == 0)
        {
            return Err(VisionContractError::MissingIdentity);
        }
        if input.state().field_count() != 2 {
            return Err(VisionContractError::PublicationLineage);
        }
        let image = projection.preparation().image().reference().descriptor();
        let calibration = projection.calibration().spec();
        let expected = [
            crate::StateFieldLineage::new(
                fields[0],
                image.source(),
                image.state_version(),
                image.observed_at(),
                image.valid_until(),
            ),
            crate::StateFieldLineage::new(
                fields[1],
                calibration.source,
                calibration.version,
                calibration.observed_at,
                calibration.valid_until,
            ),
        ];
        let actual = input.state().fields();
        if expected.iter().any(|field| !actual.contains(&Some(*field))) {
            return Err(VisionContractError::PublicationLineage);
        }
        if selection.record() != projection.record() {
            return Err(VisionContractError::ProjectionRecordMismatch);
        }
        completed_at
            .checked_duration_since(input.requested_at())
            .map_err(VisionContractError::Time)?;
        fresh(input.requested_at(), input.deadline(), completed_at)?;
        projection
            .processed_at()
            .checked_duration_since(completed_at)
            .map_err(VisionContractError::Time)?;
        published_at
            .checked_duration_since(projection.processed_at())
            .map_err(VisionContractError::Time)?;
        input
            .state()
            .at()
            .checked_duration_since(projection.preparation().prepared_at())
            .map_err(VisionContractError::Time)?;
        for field in expected {
            fresh(field.observed_at(), field.valid_until(), published_at)?;
        }
        let record = projection.record();
        fresh(record.observed_at(), record.valid_until(), published_at)?;
        fresh(
            image.observed_at(),
            projection.preparation().tensor().descriptor().valid_until(),
            published_at,
        )?;
        Ok(Self {
            selection,
            input,
            projection,
            artifact,
            fields,
            completed_at,
            published_at,
        })
    }
    /// Compares the witness to independently trusted owner/profile configuration.
    /// # Errors
    /// Rejects model/artifact/task/source/role/calibration replacement and any
    /// candidate outside the frozen V1 red-marker acceptance profile.
    pub fn validate_profile(
        self,
        profile: &VisualPublicationProfile,
    ) -> Result<(), VisionContractError> {
        let preparation = self.projection.preparation();
        let detection = self.projection.detection();
        let [x0, y0, x1, y1] = detection.bounds();
        if self.input.model_id() != profile.model.model_id()
            || self.input.model_revision() != profile.model.revision()
            || self.artifact != profile.model.artifact_digest()
            || self.selection.record().entity_id() != profile.entity
            || self.selection.record().source() != profile.producer
            || self.fields != profile.fields
            || preparation.image().reference().descriptor().source() != profile.camera_source
            || preparation.tensor().descriptor().source() != profile.preparer_source
            || self.projection.calibration() != profile.calibration
            || x0 == 0
            || y0 == 0
            || x1 == 63
            || y1 == 63
            || !(9..=1024).contains(&detection.area())
            || detection.confidence().get() < 0.9
        {
            return Err(VisionContractError::PublicationProfile);
        }
        Ok(())
    }
    /// Returns the selected entity and committed scene revision.
    #[must_use]
    pub const fn selection(self) -> crate::WorldEntitySelection {
        self.selection
    }
    /// Returns original model request, including its inference execution identity.
    #[must_use]
    pub const fn input(self) -> crate::ModelStateTransportInput {
        self.input
    }
    /// Returns full small projection evidence with external bulk handles.
    #[must_use]
    pub const fn projection(self) -> VisualProjectionEvidence {
        self.projection
    }
    /// Returns the frozen model artifact digest, not artifact bytes.
    #[must_use]
    pub const fn artifact(self) -> crate::ModelArtifactDigest {
        self.artifact
    }
    /// Returns image/calibration field roles in that order.
    #[must_use]
    pub const fn fields(self) -> [crate::StateFieldId; 2] {
        self.fields
    }
    /// Returns unchanged inference completion time.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
    /// Returns catalog publication time without freshness renewal.
    #[must_use]
    pub const fn published_at(self) -> Timestamp {
        self.published_at
    }
}

fn fresh(start: Timestamp, end: Timestamp, at: Timestamp) -> Result<(), VisionContractError> {
    at.checked_duration_since(start)
        .map_err(VisionContractError::Time)?;
    if at.as_nanos() >= end.as_nanos() {
        return Err(VisionContractError::Expired);
    }
    Ok(())
}

/// Named failure of the owner-local calibration dependency of visual motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualMotionCheckFailure {
    /// Owner has no currently accepted calibration.
    MissingCalibration,
    /// Exact identity/source/version/geometry differs from the selected snapshot.
    CalibrationChanged,
    /// Calibration reached its exclusive validity deadline.
    Expired,
    /// Decision time uses another clock or precedes calibration acquisition.
    InvalidTime(TimeError),
}
/// Calibration eligibility only; this never grants authority or actuator access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualMotionCheckDecision {
    /// Exact selected calibration remains accepted and fresh at the boundary.
    Allowed,
    /// Movement is ineligible; controlled Stop still remains eligible.
    Denied(VisualMotionCheckFailure),
}
/// Complete small calibration check at an explicit motion decision boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualMotionCheck {
    selected: PlanarImageCalibration,
    current: Option<PlanarImageCalibration>,
    stage: crate::WorldMotionCheckStage,
    checked_at: Timestamp,
    decision: VisualMotionCheckDecision,
}
impl VisualMotionCheck {
    /// Computes a recordable deterministic calibration check without IO.
    /// Owner supplies its currently accepted snapshot, not an Agent-provided
    /// update. Exact equality prevents silent source/version/frame substitution.
    #[must_use]
    pub fn evaluate(
        selected: PlanarImageCalibration,
        current: Option<PlanarImageCalibration>,
        stage: crate::WorldMotionCheckStage,
        checked_at: Timestamp,
    ) -> Self {
        use VisualMotionCheckFailure as F;
        let decision = if current.is_none() {
            VisualMotionCheckDecision::Denied(F::MissingCalibration)
        } else if current != Some(selected) {
            VisualMotionCheckDecision::Denied(F::CalibrationChanged)
        } else {
            let s = selected.spec();
            match fresh(s.observed_at, s.valid_until, checked_at) {
                Ok(()) => VisualMotionCheckDecision::Allowed,
                Err(VisionContractError::Time(error)) => {
                    VisualMotionCheckDecision::Denied(F::InvalidTime(error))
                }
                _ => VisualMotionCheckDecision::Denied(F::Expired),
            }
        };
        Self {
            selected,
            current,
            stage,
            checked_at,
            decision,
        }
    }
    /// Returns unchanged selected calibration.
    #[must_use]
    pub const fn selected(self) -> PlanarImageCalibration {
        self.selected
    }
    /// Returns the owner's current accepted calibration, or explicit absence.
    #[must_use]
    pub const fn current(self) -> Option<PlanarImageCalibration> {
        self.current
    }
    /// Returns the decision boundary, including command causal identity.
    #[must_use]
    pub const fn stage(self) -> crate::WorldMotionCheckStage {
        self.stage
    }
    /// Returns actual owner decision time.
    #[must_use]
    pub const fn checked_at(self) -> Timestamp {
        self.checked_at
    }
    /// Returns computed eligibility without granting execution authority.
    #[must_use]
    pub const fn decision(self) -> VisualMotionCheckDecision {
        self.decision
    }
}

/// Named rejection at image provenance, preparation or calibration boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisionContractError {
    /// A required identity/frame/source/version is missing or inappropriate.
    MissingIdentity,
    /// Image does not use the frozen RGB8 schema.
    ImageSchema,
    /// Prepared tensor does not use the frozen float32 NCHW schema.
    TensorSchema,
    /// Distortion is unqualified.
    UncorrectedImage,
    /// Rectification configuration digest is absent.
    MissingRectificationConfiguration,
    /// A coordinate or matrix is non-finite.
    NonFinite,
    /// Pixel is outside the supported image.
    PixelOutsideImage,
    /// Pixel region bounds are reversed or degenerate.
    InvalidRegion,
    /// Component bounds, area or centroid are structurally inconsistent.
    InvalidDetection,
    /// Pixel projection, confidence or acquisition differs from the metric record.
    ProjectionRecordMismatch,
    /// Visual publication does not retain exactly the two original role fields.
    PublicationLineage,
    /// Publication differs from trusted model/task/source/calibration/profile.
    PublicationProfile,
    /// Original image and prepared tensor alias the same generation-bound slot.
    AliasedPreparation,
    /// Preparation rewrote original acquisition/version/frame.
    PreparationLineage,
    /// Preparation extended input expiry.
    ExtendedValidity,
    /// Validity window is empty.
    EmptyValidity,
    /// An input is expired at the exclusive deadline.
    Expired,
    /// An input timestamp is before acquisition or uses another clock.
    Time(TimeError),
    /// Matrix is singular or numerically outside the supported conditioning.
    DegenerateCalibration,
    /// Image is not in this calibration's camera frame.
    CameraFrameMismatch,
    /// Image and calibration rectification configurations differ.
    RectificationMismatch,
    /// Pixel is outside the calibrated region.
    OutsideCalibration,
    /// Homogeneous denominator is too close to zero.
    ProjectionHorizon,
}

impl fmt::Display for VisionContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "vision contract rejected: {self:?}")
    }
}

impl Error for VisionContractError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BulkDataDescriptor, BulkDataHandle, BulkDataNamespace, BulkDataPoolGeneration,
        BulkDataSchemaRevision, BulkDataShape, ClockDomain, RuntimeGenerationId,
    };

    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("test clock"), n)
    }
    fn geometry() -> ImageRectification {
        ImageRectification::IdealPinhole {
            configuration: BulkDataDigest::from_bytes([5; 32]),
        }
    }
    fn reference(
        kind: BulkDataKind,
        version: u64,
        start: u64,
        end: u64,
        source: u128,
        frame: u128,
        handle: u32,
    ) -> BulkDataTransportReference {
        let (bytes, rank, dimensions) = match kind {
            BulkDataKind::Image => (LANDMARK_IMAGE_BYTES, 3, [64, 64, 3, 0]),
            _ => (LANDMARK_TENSOR_BYTES, 4, [1, 3, 64, 64]),
        };
        BulkDataTransportReference::new(
            BulkDataNamespace::new(1).expect("namespace"),
            RuntimeGenerationId::new(2).expect("runtime generation"),
            BulkDataPoolGeneration::new(3).expect("pool generation"),
            BulkDataDescriptor::new(
                BulkDataHandle::new(handle, 1).expect("handle"),
                kind,
                BulkDataSchemaRevision::new(1).expect("schema"),
                bytes,
                BulkDataShape::new(rank, dimensions).expect("shape"),
                StateSourceId::from_u128(source),
                time(start),
                time(end),
                StateVersion::new(version),
                BulkDataDigest::from_bytes([6; 32]),
                Some(FrameId::from_u128(frame)),
            )
            .expect("descriptor"),
        )
    }
    fn image() -> LandmarkImage {
        LandmarkImage::new(
            reference(BulkDataKind::Image, 1, 10, 100, 7, 8, 0),
            geometry(),
        )
        .expect("image")
    }
    fn spec() -> PlanarImageCalibrationSpec {
        PlanarImageCalibrationSpec {
            id: PlanarCalibrationId::new(9).expect("calibration identity"),
            source: StateSourceId::from_u128(10),
            version: StateVersion::new(1),
            observed_at: time(5),
            valid_until: time(90),
            camera_frame: FrameId::from_u128(8),
            target_frame: FrameId::from_u128(11),
            width: 64,
            height: 64,
            rectification: geometry(),
            region: CalibratedImageRegion::new(
                ImagePixel::new(1.0, 1.0).expect("lower"),
                ImagePixel::new(62.0, 62.0).expect("upper"),
            )
            .expect("region"),
            pixel_to_plane: [0.01, 0.0, -0.3, 0.0, 0.02, -0.5, 0.0, 0.0, 1.0],
        }
    }
    #[test]
    fn metric_projection_preserves_frame_and_is_invariant_under_matrix_scaling() {
        let pixel = ImagePixel::new(40.0, 35.0).expect("pixel");
        let calibration = PlanarImageCalibration::new(spec()).expect("calibration");
        let pose = calibration
            .project(image(), pixel, time(20))
            .expect("project");
        assert!((pose.x_meters() - 0.1).abs() < 1e-12);
        assert!((pose.y_meters() - 0.2).abs() < 1e-12);
        assert_eq!(pose.frame(), spec().target_frame);
        assert_eq!(pose.heading_radians().to_bits(), 0.0_f64.to_bits());
        for scale in [1e-200, -1e200] {
            let mut altered = spec();
            altered.pixel_to_plane = altered.pixel_to_plane.map(|v| v * scale);
            let projected = PlanarImageCalibration::new(altered)
                .expect("scaled")
                .project(image(), pixel, time(20))
                .expect("project");
            assert!((projected.x_meters() - pose.x_meters()).abs() < 1e-12);
            assert!((projected.y_meters() - pose.y_meters()).abs() < 1e-12);
        }
        assert_eq!(calibration.spec(), spec());
    }
    #[test]
    fn pixel_and_region_reject_non_finite_outside_and_degenerate_coordinates() {
        assert_eq!(
            ImagePixel::new(f64::NAN, 0.0),
            Err(VisionContractError::NonFinite)
        );
        assert_eq!(
            ImagePixel::new(0.0, f64::INFINITY),
            Err(VisionContractError::NonFinite)
        );
        for x in [-0.001, 63.001] {
            assert_eq!(
                ImagePixel::new(x, 1.0),
                Err(VisionContractError::PixelOutsideImage)
            );
        }
        let p = ImagePixel::new(5.0, 5.0).expect("pixel");
        assert_eq!(
            CalibratedImageRegion::new(p, p),
            Err(VisionContractError::InvalidRegion)
        );
        let c = PlanarImageCalibration::new(spec()).expect("calibration");
        assert_eq!(
            c.project(image(), ImagePixel::new(0.0, 0.0).expect("edge"), time(20)),
            Err(VisionContractError::OutsideCalibration)
        );
    }
    #[test]
    fn projection_observes_both_exclusive_expiry_windows_and_clock_domains() {
        let c = PlanarImageCalibration::new(spec()).expect("calibration");
        let p = ImagePixel::new(5.0, 5.0).expect("pixel");
        assert!(c.project(image(), p, time(89)).is_ok());
        assert_eq!(
            c.project(image(), p, time(90)),
            Err(VisionContractError::Expired)
        );
        assert!(matches!(
            c.project(image(), p, time(9)),
            Err(VisionContractError::Time(_))
        ));
        let other = Timestamp::from_nanos(ClockDomain::simulation(2).expect("other clock"), 20);
        assert!(matches!(
            c.project(image(), p, other),
            Err(VisionContractError::Time(_))
        ));
        let mut later = spec();
        later.valid_until = time(200);
        let c = PlanarImageCalibration::new(later).expect("longer calibration");
        assert_eq!(
            c.project(image(), p, time(100)),
            Err(VisionContractError::Expired)
        );
    }
    #[test]
    fn projection_rejects_frame_and_rectification_configuration_substitution() {
        let p = ImagePixel::new(5.0, 5.0).expect("pixel");
        let mut altered = spec();
        altered.camera_frame = FrameId::from_u128(12);
        assert_eq!(
            PlanarImageCalibration::new(altered)
                .expect("valid config")
                .project(image(), p, time(20)),
            Err(VisionContractError::CameraFrameMismatch)
        );
        let mut altered = spec();
        altered.rectification = ImageRectification::Corrected {
            configuration: BulkDataDigest::from_bytes([5; 32]),
        };
        assert_eq!(
            PlanarImageCalibration::new(altered)
                .expect("valid config")
                .project(image(), p, time(20)),
            Err(VisionContractError::RectificationMismatch)
        );
    }
    #[test]
    fn calibration_rejects_singular_non_finite_wrong_size_identity_and_empty_windows() {
        for matrix in [
            [0.0; 9],
            [1.0; 9],
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1e-13],
        ] {
            let mut altered = spec();
            altered.pixel_to_plane = matrix;
            assert_eq!(
                PlanarImageCalibration::new(altered),
                Err(VisionContractError::DegenerateCalibration)
            );
        }
        let mut s = spec();
        s.pixel_to_plane[0] = f64::INFINITY;
        assert_eq!(
            PlanarImageCalibration::new(s),
            Err(VisionContractError::NonFinite)
        );
        let mut s = spec();
        s.width = 65;
        assert_eq!(
            PlanarImageCalibration::new(s),
            Err(VisionContractError::ImageSchema)
        );
        let mut s = spec();
        s.source = StateSourceId::from_u128(0);
        assert_eq!(
            PlanarImageCalibration::new(s),
            Err(VisionContractError::MissingIdentity)
        );
        let mut s = spec();
        s.valid_until = s.observed_at;
        assert_eq!(
            PlanarImageCalibration::new(s),
            Err(VisionContractError::EmptyValidity)
        );
        assert!(PlanarCalibrationId::new(0).is_none());
    }
    #[test]
    fn projection_rejects_homogeneous_horizon_even_for_invertible_calibration() {
        let mut s = spec();
        s.pixel_to_plane = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -5.0];
        let c = PlanarImageCalibration::new(s).expect("invertible");
        assert_eq!(
            c.project(image(), ImagePixel::new(5.0, 5.0).expect("pixel"), time(20)),
            Err(VisionContractError::ProjectionHorizon)
        );
    }
    #[test]
    fn preparation_retains_distinct_producer_and_original_acquisition_deadline() {
        let tensor = reference(BulkDataKind::Tensor, 1, 10, 80, 99, 8, 1);
        let e = VisionPreparationEvidence::new(image(), tensor, time(20)).expect("prepared");
        assert_eq!(e.image(), image());
        assert_eq!(e.tensor(), tensor);
        assert_eq!(e.prepared_at(), time(20));
        assert_ne!(
            e.tensor().descriptor().source(),
            e.image().reference().descriptor().source()
        );
        assert_eq!(e.tensor().descriptor().observed_at(), time(10));
        assert_eq!(e.tensor().descriptor().valid_until(), time(80));
    }
    #[test]
    fn preparation_rejects_renewal_lineage_rewrite_alias_and_expiry() {
        assert_eq!(
            VisionPreparationEvidence::new(
                image(),
                reference(BulkDataKind::Tensor, 1, 10, 101, 99, 8, 1),
                time(20)
            ),
            Err(VisionContractError::ExtendedValidity)
        );
        for tensor in [
            reference(BulkDataKind::Tensor, 2, 10, 80, 99, 8, 1),
            reference(BulkDataKind::Tensor, 1, 11, 80, 99, 8, 1),
            reference(BulkDataKind::Tensor, 1, 10, 80, 99, 12, 1),
        ] {
            assert_eq!(
                VisionPreparationEvidence::new(image(), tensor, time(20)),
                Err(VisionContractError::PreparationLineage)
            );
        }
        assert_eq!(
            VisionPreparationEvidence::new(
                image(),
                reference(BulkDataKind::Tensor, 1, 10, 80, 99, 8, 0),
                time(20)
            ),
            Err(VisionContractError::AliasedPreparation)
        );
        assert_eq!(
            VisionPreparationEvidence::new(
                image(),
                reference(BulkDataKind::Tensor, 1, 10, 80, 99, 8, 1),
                time(80)
            ),
            Err(VisionContractError::Expired)
        );
        assert_eq!(
            VisionPreparationEvidence::new(image(), image().reference(), time(20)),
            Err(VisionContractError::TensorSchema)
        );
    }
    #[test]
    fn image_rejects_wrong_schema_missing_identity_and_unqualified_geometry() {
        assert_eq!(
            LandmarkImage::new(
                reference(BulkDataKind::Tensor, 1, 10, 100, 7, 8, 0),
                geometry()
            ),
            Err(VisionContractError::ImageSchema)
        );
        for (version, source, frame) in [(0, 7, 8), (1, 0, 8), (1, 7, 0)] {
            assert_eq!(
                LandmarkImage::new(
                    reference(BulkDataKind::Image, version, 10, 100, source, frame, 0),
                    geometry()
                ),
                Err(VisionContractError::MissingIdentity)
            );
        }
        let r = image().reference();
        assert_eq!(
            LandmarkImage::new(r, ImageRectification::Uncorrected),
            Err(VisionContractError::UncorrectedImage)
        );
        assert_eq!(
            LandmarkImage::new(
                r,
                ImageRectification::Corrected {
                    configuration: BulkDataDigest::from_bytes([0; 32])
                }
            ),
            Err(VisionContractError::MissingRectificationConfiguration)
        );
        assert_eq!(
            LandmarkImage::new(
                reference(BulkDataKind::Image, 1, 10, 10, 7, 8, 0),
                geometry()
            ),
            Err(VisionContractError::EmptyValidity)
        );
    }
    fn accepted(
        revision: u64,
        at: u64,
        calibration: &PlanarImageCalibrationSpec,
    ) -> CalibrationAcceptance {
        CalibrationAcceptance::new(
            StateSourceId::from_u128(77),
            StateVersion::new(revision),
            time(at),
            CalibrationAcceptanceChange::Accepted(
                PlanarImageCalibration::new(*calibration).expect("calibration"),
            ),
        )
        .expect("qualified owner acceptance")
    }

    #[test]
    fn calibration_history_distinguishes_unknown_withdrawal_and_future_reacceptance() {
        let mut history =
            CalibrationAcceptanceHistory::<4>::new(StateSourceId::from_u128(77)).expect("history");
        assert!(history.is_empty());
        assert!(history.at(time(20)).expect("unknown").is_none());
        let first = accepted(1, 20, &spec());
        history.push(first).expect("first acceptance");
        let withdrawal = CalibrationAcceptance::new(
            first.owner(),
            StateVersion::new(2),
            time(30),
            CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
        )
        .expect("withdrawal");
        history.push(withdrawal).expect("explicit absence");
        let mut newer = spec();
        newer.version = StateVersion::new(2);
        newer.observed_at = time(35);
        let recovery = accepted(3, 40, &newer);
        history.push(recovery).expect("new qualification");
        assert!(history.at(time(19)).expect("before acceptance").is_none());
        for at in [20, 25, 29] {
            assert_eq!(history.at(time(at)).expect("past"), Some(&first));
        }
        for at in [30, 35, 39] {
            assert_eq!(history.at(time(at)).expect("withdrawn"), Some(&withdrawal));
        }
        assert_eq!(history.at(time(40)).expect("recovered"), Some(&recovery));
        assert_eq!(
            history.entries().copied().collect::<Vec<_>>(),
            vec![first, withdrawal, recovery]
        );
        assert_eq!(history.len(), 3);
        assert!(matches!(
            history.at(Timestamp::from_nanos(
                crate::ClockDomain::monotonic(99).expect("clock"),
                50
            )),
            Err(CalibrationHistoryError::Time(_))
        ));
    }

    #[test]
    fn calibration_history_rejects_atomic_rollback_source_substitution_and_eviction() {
        let owner = StateSourceId::from_u128(77);
        let first = accepted(1, 20, &spec());
        let mut history = CalibrationAcceptanceHistory::<4>::new(owner).expect("history");
        history.push(first).expect("first");
        let mut newer = spec();
        newer.version = StateVersion::new(2);
        let source = CalibrationAcceptance::new(
            StateSourceId::from_u128(99),
            StateVersion::new(2),
            time(40),
            CalibrationAcceptanceChange::Invalidated(
                CalibrationInvalidationReason::QualificationRejected,
            ),
        )
        .expect("other owner");
        let mut replaced = newer;
        replaced.source = StateSourceId::from_u128(99);
        let mut older_observation = newer;
        older_observation.observed_at = time(1);
        for invalid in [
            source,
            accepted(1, 40, &newer),
            accepted(2, 15, &newer),
            accepted(2, 20, &newer),
            accepted(2, 40, &spec()),
            accepted(2, 40, &replaced),
            accepted(2, 40, &older_observation),
        ] {
            assert!(history.push(invalid).is_err());
            assert_eq!(history.entries().copied().collect::<Vec<_>>(), vec![first]);
        }
        let withdrawal = CalibrationAcceptance::new(
            owner,
            StateVersion::new(2),
            time(30),
            CalibrationAcceptanceChange::Invalidated(
                CalibrationInvalidationReason::CameraConfigurationChanged,
            ),
        )
        .expect("withdrawal");
        history.push(withdrawal).expect("withdraw");
        assert_eq!(
            history.push(accepted(3, 40, &spec())),
            Err(CalibrationHistoryError::Revision)
        );
        assert_eq!(
            history.at(time(40)).expect("still absent"),
            Some(&withdrawal)
        );
        let mut full = CalibrationAcceptanceHistory::<1>::new(owner).expect("one slot");
        full.push(first).expect("fill");
        assert_eq!(
            full.push(withdrawal),
            Err(CalibrationHistoryError::Capacity)
        );
        assert_eq!(full.entries().copied().collect::<Vec<_>>(), vec![first]);
    }

    #[test]
    fn calibration_acceptance_enforces_original_exclusive_validity_and_capacity_bounds() {
        let owner = StateSourceId::from_u128(77);
        let calibration = PlanarImageCalibration::new(spec()).expect("calibration");
        for at in [
            calibration.spec().observed_at.as_nanos() - 1,
            calibration.spec().valid_until.as_nanos(),
        ] {
            let error = CalibrationAcceptance::new(
                owner,
                StateVersion::new(1),
                time(at),
                CalibrationAcceptanceChange::Accepted(calibration),
            )
            .expect_err("outside original validity");
            assert!(matches!(error, CalibrationHistoryError::Calibration(_)));
            assert!(error.source().is_some());
        }
        assert!(matches!(
            CalibrationAcceptanceHistory::<0>::new(owner),
            Err(CalibrationHistoryError::InvalidCapacity)
        ));
        assert!(matches!(
            CalibrationAcceptanceHistory::<65>::new(owner),
            Err(CalibrationHistoryError::InvalidCapacity)
        ));
        assert!(matches!(
            CalibrationAcceptanceHistory::<1>::new(StateSourceId::from_u128(0)),
            Err(CalibrationHistoryError::MissingIdentity)
        ));
        assert!(matches!(
            CalibrationAcceptance::new(
                owner,
                StateVersion::new(0),
                time(20),
                CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn)
            ),
            Err(CalibrationHistoryError::MissingIdentity)
        ));
    }
}
