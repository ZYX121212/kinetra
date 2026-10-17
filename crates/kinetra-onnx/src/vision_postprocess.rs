//! Fixed-profile component extraction and explicitly calibrated projection.
//! All pixel work runs on the model worker, never the actuator-owning path.
use crate::{OnnxVisionPayload, OnnxVisionProbabilities, VisionInputRoles};
use kinetra_core::{
    BoundModelStateOutput, ImagePixel, LandmarkPixelDetection, ModelId, ModelRevision,
    PlanarImageCalibration, StateSourceId, Timestamp, VisionContractError, WorldEntityClass,
    WorldEntityConfidence, WorldEntityGeometry, WorldEntityId, WorldEntityRecord,
};
use std::{error::Error, fmt};

const PIXELS: usize = 4096;
const SIDE: usize = 64;
/// Frozen foreground classification threshold for red-marker profile V1.
pub const LANDMARK_FOREGROUND_THRESHOLD: f32 = 0.8;
/// Minimum accepted component size for profile V1.
pub const LANDMARK_MINIMUM_AREA: u32 = 9;
/// Maximum accepted component size for profile V1.
pub const LANDMARK_MAXIMUM_AREA: u32 = 1024;
/// Minimum mean foreground probability; not a calibrated accuracy estimate.
pub const LANDMARK_MINIMUM_MEAN: f64 = 0.9;

#[derive(Debug)]
struct Component {
    bounds: [u32; 4],
    area: u32,
    sum_x: u32,
    sum_y: u32,
    sum_probability: f64,
}
impl Component {
    fn new() -> Self {
        Self {
            bounds: [63, 63, 0, 0],
            area: 0,
            sum_x: 0,
            sum_y: 0,
            sum_probability: 0.0,
        }
    }
    fn add(&mut self, index: usize, probability: f32) {
        // invariant: traversal indices are in [0,4095], so both coordinates fit.
        let x = u32::try_from(index % SIDE).expect("bounded horizontal pixel");
        let y = u32::try_from(index / SIDE).expect("bounded vertical pixel");
        self.bounds[0] = self.bounds[0].min(x);
        self.bounds[1] = self.bounds[1].min(y);
        self.bounds[2] = self.bounds[2].max(x);
        self.bounds[3] = self.bounds[3].max(y);
        self.area += 1;
        self.sum_x += x;
        self.sum_y += y;
        self.sum_probability += f64::from(probability);
    }
    fn accept(self) -> Result<LandmarkPixelDetection, OnnxVisionDecodeError> {
        if self.bounds[0] == 0
            || self.bounds[1] == 0
            || self.bounds[2] == 63
            || self.bounds[3] == 63
        {
            return Err(OnnxVisionDecodeError::BorderTruncated);
        }
        if !(LANDMARK_MINIMUM_AREA..=LANDMARK_MAXIMUM_AREA).contains(&self.area) {
            return Err(OnnxVisionDecodeError::Area);
        }
        let mean = self.sum_probability / f64::from(self.area);
        if mean < LANDMARK_MINIMUM_MEAN {
            return Err(OnnxVisionDecodeError::LowConfidence);
        }
        let centroid = ImagePixel::new(
            f64::from(self.sum_x) / f64::from(self.area),
            f64::from(self.sum_y) / f64::from(self.area),
        )
        .map_err(OnnxVisionDecodeError::Contract)?;
        let confidence =
            WorldEntityConfidence::new(mean).map_err(|_| OnnxVisionDecodeError::LowConfidence)?;
        LandmarkPixelDetection::new(self.bounds, self.area, centroid, confidence)
            .map_err(OnnxVisionDecodeError::Contract)
    }
}

/// Preallocated fixed-profile four-connected component extractor.
///
/// Each of 4,096 probabilities is classified once. Each foreground pixel is
/// enqueued/expanded once with at most four neighbor checks. Mask, queue and
/// single component storage are bounded; calls allocate no traversal storage.
/// A diagonal contact is two components. Even a tiny second component rejects
/// the image; the extractor never chooses one candidate from an ambiguous map.
#[derive(Debug)]
pub struct OnnxLandmarkExtractor {
    mask: Box<[u8]>,
    queue: Box<[u16]>,
}
impl Default for OnnxLandmarkExtractor {
    fn default() -> Self {
        Self::new()
    }
}
impl OnnxLandmarkExtractor {
    /// Allocates fixed worker storage before processing any requests.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mask: vec![0; PIXELS].into_boxed_slice(),
            queue: vec![0; PIXELS].into_boxed_slice(),
        }
    }
    /// Extracts the only complete, adequately sized/confident marker.
    /// # Errors
    /// Returns a named rejection for no/multiple components, border contact,
    /// unacceptable area or low mean. Every call discards the previous mask;
    /// failure never reuses a previous detection or renews entity validity.
    pub fn extract(
        &mut self,
        output: &OnnxVisionProbabilities,
    ) -> Result<LandmarkPixelDetection, OnnxVisionDecodeError> {
        for (state, probability) in self.mask.iter_mut().zip(output.values()) {
            *state = u8::from(*probability >= LANDMARK_FOREGROUND_THRESHOLD);
        }
        let mut component = None;
        for index in 0..PIXELS {
            if self.mask[index] != 1 {
                continue;
            }
            if component.is_some() {
                return Err(OnnxVisionDecodeError::MultipleCandidates);
            }
            component = Some(self.traverse(index, output));
        }
        component
            .ok_or(OnnxVisionDecodeError::NoCandidate)?
            .accept()
    }
    fn enqueue(&mut self, index: usize, tail: &mut usize) {
        if self.mask[index] == 1 {
            self.mask[index] = 2;
            self.queue[*tail] = u16::try_from(index).expect("index below 4096");
            *tail += 1;
        }
    }
    fn traverse(&mut self, first: usize, output: &OnnxVisionProbabilities) -> Component {
        let mut tail = 0;
        self.enqueue(first, &mut tail);
        let mut head = 0;
        let mut component = Component::new();
        while head < tail {
            let index = usize::from(self.queue[head]);
            head += 1;
            component.add(index, output.values()[index]);
            let x = index % SIDE;
            let y = index / SIDE;
            if x > 0 {
                self.enqueue(index - 1, &mut tail);
            }
            if x + 1 < SIDE {
                self.enqueue(index + 1, &mut tail);
            }
            if y > 0 {
                self.enqueue(index - SIDE, &mut tail);
            }
            if y + 1 < SIDE {
                self.enqueue(index + SIDE, &mut tail);
            }
        }
        component
    }
}

/// Accepted detection and metric record, retaining postprocessing time.
/// Original image, calibration and causal request remain in the bound input.
pub type OnnxVisionLandmark = kinetra_core::VisualProjectionEvidence;

/// Trusted fixed model, task entity, producer, roles and calibration snapshot.
/// Reconfiguration creates a new decoder; it does not silently accept a changed
/// calibration supplied by a model. Artifact validation remains the runner's duty.
#[derive(Debug)]
pub struct OnnxVisionLandmarkDecoder {
    model: ModelId,
    revision: ModelRevision,
    entity: WorldEntityId,
    producer: StateSourceId,
    roles: VisionInputRoles,
    calibration: PlanarImageCalibration,
    extractor: OnnxLandmarkExtractor,
}
impl OnnxVisionLandmarkDecoder {
    /// Freezes task interpretation and allocates bounded extraction storage.
    /// # Errors
    /// Rejects missing model, entity or producer identities.
    pub fn new(
        model: ModelId,
        revision: ModelRevision,
        entity: WorldEntityId,
        producer: StateSourceId,
        roles: VisionInputRoles,
        calibration: PlanarImageCalibration,
    ) -> Result<Self, OnnxVisionDecodeError> {
        if model.as_u128() == 0 || entity.as_u128() == 0 || producer.as_u128() == 0 {
            return Err(OnnxVisionDecodeError::Identity);
        }
        Ok(Self {
            model,
            revision,
            entity,
            producer,
            roles,
            calibration,
            extractor: OnnxLandmarkExtractor::new(),
        })
    }
    /// Decodes on the model worker using its actual current clock.
    /// Retains the exact bound request and inference completion. Acquisition
    /// version/time come from the image; entity expiry is the shortest input
    /// deadline. Processing cannot renew acquisition freshness. This creates
    /// evidence for later checked World publication, not permission to actuate.
    /// # Errors
    /// Rejects task/model/role/calibration substitution, stale or incomparable
    /// processing time, failed candidate acceptance or invalid metric projection.
    pub fn decode(
        &mut self,
        result: BoundModelStateOutput<OnnxVisionPayload, OnnxVisionProbabilities, 2>,
        at: Timestamp,
    ) -> Result<
        BoundModelStateOutput<OnnxVisionPayload, OnnxVisionLandmark, 2>,
        OnnxVisionDecodeError,
    > {
        let (input, probabilities, completed_at) = result.into_parts();
        if input.input().model_id() != self.model || input.input().model_revision() != self.revision
        {
            return Err(OnnxVisionDecodeError::Model);
        }
        let payload = *input.payload();
        if payload.roles() != self.roles {
            return Err(OnnxVisionDecodeError::Roles);
        }
        if payload.calibration() != self.calibration {
            return Err(OnnxVisionDecodeError::Calibration);
        }
        at.checked_duration_since(completed_at)
            .map_err(|_| OnnxVisionDecodeError::Time)?;
        payload
            .validate_at(at)
            .map_err(|_| OnnxVisionDecodeError::InputExpired)?;
        let detection = self.extractor.extract(&probabilities)?;
        let image = payload.preparation().image();
        let point = self
            .calibration
            .project(image, detection.centroid(), at)
            .map_err(OnnxVisionDecodeError::Contract)?;
        // The entire observed component, not only its centroid, must lie in
        // the reviewed planar calibration's applicable image region.
        let [x0, y0, x1, y1] = detection.bounds();
        let region = self.calibration.spec().region;
        for (x, y) in [(x0, y0), (x1, y1)] {
            let corner = ImagePixel::new(f64::from(x), f64::from(y))
                .map_err(OnnxVisionDecodeError::Contract)?;
            if !region.contains(corner) {
                return Err(OnnxVisionDecodeError::Contract(
                    VisionContractError::OutsideCalibration,
                ));
            }
        }
        let descriptor = image.reference().descriptor();
        let valid_until = input
            .payload_valid_until()
            .ok_or(OnnxVisionDecodeError::InputExpired)?;
        let record = WorldEntityRecord::new(
            self.entity,
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(point),
            detection.confidence(),
            descriptor.state_version(),
            self.producer,
            descriptor.observed_at(),
            valid_until,
        )
        .map_err(|_| OnnxVisionDecodeError::Time)?;
        BoundModelStateOutput::new(
            input,
            OnnxVisionLandmark::new(
                payload.preparation(),
                self.calibration,
                detection,
                record,
                at,
            )
            .map_err(OnnxVisionDecodeError::Contract)?,
            completed_at,
        )
        .map_err(|_| OnnxVisionDecodeError::Time)
    }
}

/// Named rejection at component acceptance or calibrated interpretation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxVisionDecodeError {
    /// Required trusted task identity is absent.
    Identity,
    /// Bound model or revision differs from trusted interpretation.
    Model,
    /// Input field/producer role configuration changed.
    Roles,
    /// Calibration differs from the exact trusted snapshot.
    Calibration,
    /// Processing clock is incomparable or precedes model completion.
    Time,
    /// Original inputs are no longer fresh at processing time.
    InputExpired,
    /// No pixel meets the foreground threshold.
    NoCandidate,
    /// More than one four-connected component exists.
    MultipleCandidates,
    /// Foreground touches any image edge.
    BorderTruncated,
    /// Foreground area is outside the frozen task range.
    Area,
    /// Mean probability is below the frozen task threshold.
    LowConfidence,
    /// Detection or calibration domain contract rejected the result.
    Contract(VisionContractError),
}
impl fmt::Display for OnnxVisionDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "visual landmark rejected: {self:?}")
    }
}
impl Error for OnnxVisionDecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(error) => Some(error),
            _ => None,
        }
    }
}
