//! Fixed, bounded visual provenance conversion; never sensor byte storage.
use crate::evidence::{
    decode_timestamp, decode_world_record, decode_world_selection, encode_world_record,
    encode_world_selection, id, parse_id, required, timestamp,
};
use crate::{
    EvidenceError, decode_model_state_transport_input, encode_model_state_transport_input, wire,
};
use kinetra_core::{
    BulkDataDescriptor, BulkDataDigest, BulkDataHandle, BulkDataKind, BulkDataNamespace,
    BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape, BulkDataTransportReference,
    CalibratedImageRegion, FrameId, ImagePixel, ImageRectification, LandmarkImage,
    LandmarkPixelDetection, ModelArtifactDigest, PlanarCalibrationId, PlanarImageCalibration,
    PlanarImageCalibrationSpec, RuntimeGenerationId, StateFieldId, StateSourceId, StateVersion,
    VisionPreparationEvidence, VisualProjectionEvidence, WorldEntityConfidence,
    WorldVisualPublication,
};

fn invalid<T>(_: T) -> EvidenceError {
    EvidenceError::Invalid("visual evidence")
}
fn digest(bytes: Vec<u8>) -> Result<[u8; 32], EvidenceError> {
    bytes.try_into().map_err(invalid)
}
fn pixel(value: ImagePixel) -> wire::VisionPixel {
    wire::VisionPixel {
        x: value.x(),
        y: value.y(),
    }
}
fn decode_pixel(value: wire::VisionPixel) -> Result<ImagePixel, EvidenceError> {
    ImagePixel::new(value.x, value.y).map_err(invalid)
}
fn rectification(value: ImageRectification) -> wire::VisionRectification {
    let (kind, configuration) = match value {
        ImageRectification::IdealPinhole { configuration } => (1, configuration),
        ImageRectification::Corrected { configuration } => (2, configuration),
        ImageRectification::Uncorrected => (0, BulkDataDigest::from_bytes([0; 32])),
    };
    wire::VisionRectification {
        kind,
        configuration_digest: configuration.as_bytes().to_vec(),
    }
}
fn decode_rectification(
    value: wire::VisionRectification,
) -> Result<ImageRectification, EvidenceError> {
    let configuration = BulkDataDigest::from_bytes(digest(value.configuration_digest)?);
    match value.kind {
        1 => Ok(ImageRectification::IdealPinhole { configuration }),
        2 => Ok(ImageRectification::Corrected { configuration }),
        _ => Err(invalid(())),
    }
}
fn reference(value: BulkDataTransportReference) -> wire::VisionBulkReference {
    let d = value.descriptor();
    wire::VisionBulkReference {
        namespace: id(value.namespace().as_u128()),
        runtime_generation: id(value.runtime_generation().as_u128()),
        pool_generation: value.pool_generation().get(),
        slot_index: d.handle().slot_index(),
        slot_generation: d.handle().generation(),
        kind: match d.kind() {
            BulkDataKind::Image => 1,
            BulkDataKind::Tensor => 2,
            _ => 0,
        },
        schema_revision: d.schema_revision().get(),
        byte_length: d.byte_length(),
        dimensions: d.shape().dimensions()[..usize::from(d.shape().rank())].to_vec(),
        source_id: id(d.source().as_u128()),
        state_version: d.state_version().get(),
        observed_at: Some(timestamp(d.observed_at())),
        valid_until: Some(timestamp(d.valid_until())),
        digest: d.digest().as_bytes().to_vec(),
        frame_id: d.frame_id().map_or_else(Vec::new, |f| id(f.as_u128())),
    }
}
fn decode_reference(
    value: wire::VisionBulkReference,
) -> Result<BulkDataTransportReference, EvidenceError> {
    let kind = match value.kind {
        1 => BulkDataKind::Image,
        2 => BulkDataKind::Tensor,
        _ => return Err(invalid(())),
    };
    if value.dimensions.len() > 4 {
        return Err(invalid(()));
    }
    let rank = u8::try_from(value.dimensions.len()).map_err(invalid)?;
    let mut dimensions = [0; 4];
    dimensions[..value.dimensions.len()].copy_from_slice(&value.dimensions);
    let d = BulkDataDescriptor::new(
        BulkDataHandle::new(value.slot_index, value.slot_generation).map_err(invalid)?,
        kind,
        BulkDataSchemaRevision::new(value.schema_revision).map_err(invalid)?,
        value.byte_length,
        BulkDataShape::new(rank, dimensions).map_err(invalid)?,
        StateSourceId::from_u128(parse_id(&value.source_id)?),
        decode_timestamp(required(value.observed_at, "visual acquisition")?)?,
        decode_timestamp(required(value.valid_until, "visual expiry")?)?,
        StateVersion::new(value.state_version),
        BulkDataDigest::from_bytes(digest(value.digest)?),
        Some(FrameId::from_u128(parse_id(&value.frame_id)?)),
    )
    .map_err(invalid)?;
    Ok(BulkDataTransportReference::new(
        BulkDataNamespace::new(parse_id(&value.namespace)?).ok_or_else(|| invalid(()))?,
        RuntimeGenerationId::new(parse_id(&value.runtime_generation)?)
            .ok_or_else(|| invalid(()))?,
        BulkDataPoolGeneration::new(value.pool_generation).ok_or_else(|| invalid(()))?,
        d,
    ))
}
fn preparation(value: &VisionPreparationEvidence) -> wire::VisionPreparation {
    wire::VisionPreparation {
        image: Some(wire::VisionImage {
            reference: Some(reference(value.image().reference())),
            rectification: Some(rectification(value.image().rectification())),
        }),
        tensor: Some(reference(value.tensor())),
        prepared_at: Some(timestamp(value.prepared_at())),
    }
}
fn decode_preparation(
    value: wire::VisionPreparation,
) -> Result<VisionPreparationEvidence, EvidenceError> {
    let image = required(value.image, "visual image")?;
    let image = LandmarkImage::new(
        decode_reference(required(image.reference, "visual image reference")?)?,
        decode_rectification(required(image.rectification, "visual image correction")?)?,
    )
    .map_err(invalid)?;
    VisionPreparationEvidence::new(
        image,
        decode_reference(required(value.tensor, "visual tensor")?)?,
        decode_timestamp(required(value.prepared_at, "visual preparation time")?)?,
    )
    .map_err(invalid)
}
fn calibration(value: &PlanarImageCalibration) -> wire::PlanarImageCalibration {
    let s = value.spec();
    let (minimum, maximum) = s.region.bounds();
    wire::PlanarImageCalibration {
        calibration_id: id(s.id.as_u128()),
        source_id: id(s.source.as_u128()),
        version: s.version.get(),
        observed_at: Some(timestamp(s.observed_at)),
        valid_until: Some(timestamp(s.valid_until)),
        camera_frame: id(s.camera_frame.as_u128()),
        target_frame: id(s.target_frame.as_u128()),
        width: s.width,
        height: s.height,
        rectification: Some(rectification(s.rectification)),
        region_minimum: Some(pixel(minimum)),
        region_maximum: Some(pixel(maximum)),
        pixel_to_plane: s.pixel_to_plane.to_vec(),
    }
}
fn decode_calibration(
    value: wire::PlanarImageCalibration,
) -> Result<PlanarImageCalibration, EvidenceError> {
    let matrix: [f64; 9] = value.pixel_to_plane.try_into().map_err(invalid)?;
    PlanarImageCalibration::new(PlanarImageCalibrationSpec {
        id: PlanarCalibrationId::new(parse_id(&value.calibration_id)?)
            .ok_or_else(|| invalid(()))?,
        source: StateSourceId::from_u128(parse_id(&value.source_id)?),
        version: StateVersion::new(value.version),
        observed_at: decode_timestamp(required(value.observed_at, "calibration acquisition")?)?,
        valid_until: decode_timestamp(required(value.valid_until, "calibration expiry")?)?,
        camera_frame: FrameId::from_u128(parse_id(&value.camera_frame)?),
        target_frame: FrameId::from_u128(parse_id(&value.target_frame)?),
        width: value.width,
        height: value.height,
        rectification: decode_rectification(required(
            value.rectification,
            "calibration correction",
        )?)?,
        region: CalibratedImageRegion::new(
            decode_pixel(required(value.region_minimum, "calibration minimum")?)?,
            decode_pixel(required(value.region_maximum, "calibration maximum")?)?,
        )
        .map_err(invalid)?,
        pixel_to_plane: matrix,
    })
    .map_err(invalid)
}
fn detection(value: LandmarkPixelDetection) -> wire::VisionDetection {
    wire::VisionDetection {
        bounds: value.bounds().to_vec(),
        area: value.area(),
        centroid: Some(pixel(value.centroid())),
        mean_probability: value.confidence().get(),
    }
}
fn decode_detection(value: wire::VisionDetection) -> Result<LandmarkPixelDetection, EvidenceError> {
    LandmarkPixelDetection::new(
        value.bounds.try_into().map_err(invalid)?,
        value.area,
        decode_pixel(required(value.centroid, "visual centroid")?)?,
        WorldEntityConfidence::new(value.mean_probability).map_err(invalid)?,
    )
    .map_err(invalid)
}
fn projection(value: &VisualProjectionEvidence) -> wire::VisualProjectionEvidence {
    wire::VisualProjectionEvidence {
        preparation: Some(preparation(&value.preparation())),
        calibration: Some(calibration(&value.calibration())),
        detection: Some(detection(value.detection())),
        record: Some(encode_world_record(value.record())),
        processed_at: Some(timestamp(value.processed_at())),
    }
}
fn decode_projection(
    value: wire::VisualProjectionEvidence,
) -> Result<VisualProjectionEvidence, EvidenceError> {
    VisualProjectionEvidence::new(
        decode_preparation(required(value.preparation, "visual preparation")?)?,
        decode_calibration(required(value.calibration, "visual calibration")?)?,
        decode_detection(required(value.detection, "visual detection")?)?,
        decode_world_record(required(value.record, "visual metric record")?)?,
        decode_timestamp(required(value.processed_at, "visual processing time")?)?,
    )
    .map_err(invalid)
}
pub(crate) fn encode_publication(
    value: &WorldVisualPublication,
) -> wire::WorldVisualPublicationBound {
    wire::WorldVisualPublicationBound {
        selection: Some(encode_world_selection(value.selection())),
        input: Some(encode_model_state_transport_input(value.input())),
        projection: Some(projection(&value.projection())),
        artifact_digest: value.artifact().as_bytes().to_vec(),
        image_field: id(value.fields()[0].as_u128()),
        calibration_field: id(value.fields()[1].as_u128()),
        completed_at: Some(timestamp(value.completed_at())),
        published_at: Some(timestamp(value.published_at())),
    }
}
pub(crate) fn decode_publication(
    value: wire::WorldVisualPublicationBound,
) -> Result<WorldVisualPublication, EvidenceError> {
    WorldVisualPublication::new(
        decode_world_selection(required(value.selection, "visual selection")?)?,
        decode_model_state_transport_input(required(value.input, "visual request")?)
            .map_err(invalid)?,
        decode_projection(required(value.projection, "visual projection")?)?,
        ModelArtifactDigest::from_bytes(digest(value.artifact_digest)?),
        [
            StateFieldId::from_u128(parse_id(&value.image_field)?),
            StateFieldId::from_u128(parse_id(&value.calibration_field)?),
        ],
        decode_timestamp(required(value.completed_at, "visual completion")?)?,
        decode_timestamp(required(value.published_at, "visual publication")?)?,
    )
    .map_err(invalid)
}

fn decision_code(value: kinetra_core::VisualMotionCheckDecision) -> u32 {
    use kinetra_core::{VisualMotionCheckDecision as D, VisualMotionCheckFailure as F};
    match value {
        D::Allowed => 1,
        D::Denied(F::MissingCalibration) => 2,
        D::Denied(F::CalibrationChanged) => 3,
        D::Denied(F::Expired) => 4,
        D::Denied(F::InvalidTime(_)) => 5,
    }
}
pub(crate) fn encode_motion_check(
    intent: kinetra_core::IntentId,
    check: &kinetra_core::VisualMotionCheck,
) -> wire::VisualMotionChecked {
    use kinetra_core::WorldMotionCheckStage as S;
    use wire::visual_motion_checked::Stage;
    let stage = match check.stage() {
        S::Admission => Stage::Admission(wire::Empty {}),
        S::Command { action_id } => Stage::CommandActionId(id(action_id.as_u128())),
        S::Verification => Stage::Verification(wire::Empty {}),
    };
    wire::VisualMotionChecked {
        intent_id: id(intent.as_u128()),
        selected: Some(calibration(&check.selected())),
        current: check.current().map(|value| calibration(&value)),
        stage: Some(stage),
        checked_at: Some(timestamp(check.checked_at())),
        decision: decision_code(check.decision()),
    }
}
pub(crate) fn decode_motion_check(
    value: wire::VisualMotionChecked,
) -> Result<(kinetra_core::IntentId, kinetra_core::VisualMotionCheck), EvidenceError> {
    use kinetra_core::WorldMotionCheckStage as S;
    use wire::visual_motion_checked::Stage;
    let stage = match required(value.stage, "visual check stage")? {
        Stage::Admission(_) => S::Admission,
        Stage::CommandActionId(bytes) => S::Command {
            action_id: kinetra_core::ActionId::from_u128(parse_id(&bytes)?),
        },
        Stage::Verification(_) => S::Verification,
    };
    let check = kinetra_core::VisualMotionCheck::evaluate(
        decode_calibration(required(value.selected, "selected calibration")?)?,
        value.current.map(decode_calibration).transpose()?,
        stage,
        decode_timestamp(required(value.checked_at, "visual check time")?)?,
    );
    if value.decision != decision_code(check.decision()) {
        return Err(invalid(()));
    }
    Ok((
        kinetra_core::IntentId::from_u128(parse_id(&value.intent_id)?),
        check,
    ))
}

pub(crate) fn encode_invalidation(
    value: &kinetra_core::WorldEntityInvalidation,
) -> wire::WorldEntityInvalidated {
    wire::WorldEntityInvalidated {
        selection: Some(encode_world_selection(value.selection())),
        revision: value.revision().get(),
        reason: match value.reason() {
            kinetra_core::WorldEntityInvalidationReason::PerceptionLost => 1,
            kinetra_core::WorldEntityInvalidationReason::SourceUnavailable => 2,
            kinetra_core::WorldEntityInvalidationReason::OwnerRevoked => 3,
        },
        invalidated_at: Some(timestamp(value.invalidated_at())),
    }
}

pub(crate) fn decode_invalidation(
    value: wire::WorldEntityInvalidated,
) -> Result<kinetra_core::WorldEntityInvalidation, EvidenceError> {
    let reason = match value.reason {
        1 => kinetra_core::WorldEntityInvalidationReason::PerceptionLost,
        2 => kinetra_core::WorldEntityInvalidationReason::SourceUnavailable,
        3 => kinetra_core::WorldEntityInvalidationReason::OwnerRevoked,
        _ => return Err(invalid(())),
    };
    kinetra_core::WorldEntityInvalidation::new(
        decode_world_selection(required(value.selection, "invalidated World selection")?)?,
        kinetra_core::WorldSceneRevision::new(value.revision),
        reason,
        decode_timestamp(required(value.invalidated_at, "World invalidation time")?)?,
    )
    .map_err(invalid)
}

pub(crate) fn encode_calibration_acceptance(
    value: &kinetra_core::CalibrationAcceptance,
) -> wire::CalibrationAcceptanceRecorded {
    use kinetra_core::{
        CalibrationAcceptanceChange as Change, CalibrationInvalidationReason as Reason,
    };
    use wire::calibration_acceptance_recorded::Change as WireChange;
    let change = match value.change() {
        Change::Accepted(value) => WireChange::Accepted(calibration(&value)),
        Change::Invalidated(reason) => WireChange::InvalidationReason(match reason {
            Reason::Withdrawn => 1,
            Reason::CameraConfigurationChanged => 2,
            Reason::QualificationRejected => 3,
        }),
    };
    wire::CalibrationAcceptanceRecorded {
        owner_source_id: id(value.owner().as_u128()),
        revision: value.revision().get(),
        accepted_at: Some(timestamp(value.accepted_at())),
        change: Some(change),
    }
}
pub(crate) fn decode_calibration_acceptance(
    value: wire::CalibrationAcceptanceRecorded,
) -> Result<kinetra_core::CalibrationAcceptance, EvidenceError> {
    use kinetra_core::{
        CalibrationAcceptanceChange as Change, CalibrationInvalidationReason as Reason,
    };
    use wire::calibration_acceptance_recorded::Change as WireChange;
    let change = match required(value.change, "calibration acceptance change")? {
        WireChange::Accepted(value) => Change::Accepted(decode_calibration(value)?),
        WireChange::InvalidationReason(value) => Change::Invalidated(match value {
            1 => Reason::Withdrawn,
            2 => Reason::CameraConfigurationChanged,
            3 => Reason::QualificationRejected,
            _ => return Err(invalid(())),
        }),
    };
    kinetra_core::CalibrationAcceptance::new(
        StateSourceId::from_u128(parse_id(&value.owner_source_id)?),
        StateVersion::new(value.revision),
        decode_timestamp(required(value.accepted_at, "acceptance time")?)?,
        change,
    )
    .map_err(invalid)
}

/// Maximum independently supplied visual replay configuration bytes.
pub const MAX_VISUAL_REPLAY_TRUST_BYTES: usize = 8192;
/// Independent offline configuration version; no live protocol message is added.
pub const VISUAL_REPLAY_TRUST_VERSION: u32 = 1;

/// Decoded configuration data, not authenticated trust or an execution capability.
///
/// The SDK must validate motion tolerances and cross-profile relationships before
/// processing any archive. Obtain these values from independently reviewed config,
/// never from the archive being checked. No sensor bytes or device handles exist here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualReplayTrustData {
    /// Independently expected runtime.
    pub runtime: kinetra_core::RuntimeId,
    /// Independently expected generation.
    pub generation: RuntimeGenerationId,
    /// Trusted calibration acceptance owner.
    pub owner: StateSourceId,
    /// Reviewed motion coordinate frame.
    pub control_frame: FrameId,
    /// Minimum accepted World confidence.
    pub minimum_confidence: WorldEntityConfidence,
    /// Position, heading, linear speed and yaw speed limits, in that order.
    pub verification_tolerances: [f64; 4],
    /// Complete reviewed visual/model/calibration configuration.
    pub visual: kinetra_core::VisualPublicationProfile,
}

/// Failure of bounded offline configuration reading or domain decoding.
#[derive(Debug)]
pub enum VisualReplayTrustError {
    /// Input or output exceeds the fixed configuration bound.
    Bounds,
    /// Format is malformed, noncanonical, incomplete or unsupported.
    Format,
    /// A nested domain value is invalid.
    Domain(EvidenceError),
    /// The caller-supplied offline reader/writer failed.
    Io(std::io::Error),
}
impl std::fmt::Display for VisualReplayTrustError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bounds => f.write_str("visual replay configuration exceeds its bound"),
            Self::Format => f.write_str("unsupported or incomplete visual replay configuration"),
            Self::Domain(error) => write!(f, "visual replay configuration: {error}"),
            Self::Io(error) => write!(f, "visual replay configuration I/O: {error}"),
        }
    }
}
impl std::error::Error for VisualReplayTrustError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// Encodes complete independent configuration without granting authority.
/// # Errors
/// Rejects an unrepresentable model latency or an oversized encoding.
pub fn encode_visual_replay_trust(
    data: &VisualReplayTrustData,
) -> Result<Vec<u8>, VisualReplayTrustError> {
    use prost::Message;
    let visual = data.visual;
    let [position, heading, linear, yaw] = data.verification_tolerances;
    let dto = crate::episode_wire::VisualReplayTrust {
        version: VISUAL_REPLAY_TRUST_VERSION,
        runtime_id: id(data.runtime.as_u128()),
        runtime_generation: id(data.generation.as_u128()),
        calibration_owner: id(data.owner.as_u128()),
        control_frame: id(data.control_frame.as_u128()),
        minimum_confidence: Some(data.minimum_confidence.get()),
        position_tolerance: Some(position),
        heading_tolerance: Some(heading),
        linear_speed_tolerance: Some(linear),
        yaw_speed_tolerance: Some(yaw),
        model: Some(encode_replay_model(&visual.model)?),
        entity_id: id(visual.entity.as_u128()),
        producer_id: id(visual.producer.as_u128()),
        image_field: id(visual.fields[0].as_u128()),
        calibration_field: id(visual.fields[1].as_u128()),
        camera_source: id(visual.camera_source.as_u128()),
        preparer_source: id(visual.preparer_source.as_u128()),
        calibration: Some(calibration(&visual.calibration)),
    };
    if dto.encoded_len() > MAX_VISUAL_REPLAY_TRUST_BYTES {
        return Err(VisualReplayTrustError::Bounds);
    }
    Ok(dto.encode_to_vec())
}

/// Decodes bounded canonical data; SDK cross-profile validation remains mandatory.
/// # Errors
/// Rejects size before DTO allocation, unknown/duplicate fields, absent limits,
/// unsupported version and invalid nested model/calibration contracts.
pub fn decode_visual_replay_trust(
    bytes: &[u8],
) -> Result<VisualReplayTrustData, VisualReplayTrustError> {
    use prost::Message;
    if bytes.len() > MAX_VISUAL_REPLAY_TRUST_BYTES {
        return Err(VisualReplayTrustError::Bounds);
    }
    let dto = crate::episode_wire::VisualReplayTrust::decode(bytes)
        .map_err(|_| VisualReplayTrustError::Format)?;
    if dto.version != VISUAL_REPLAY_TRUST_VERSION || dto.encode_to_vec() != bytes {
        return Err(VisualReplayTrustError::Format);
    }
    decode_replay_trust_data(dto).map_err(VisualReplayTrustError::Domain)
}

/// Reads at most the fixed byte bound and one oversize probe outside control.
/// # Errors
/// Preserves I/O failure or bounded configuration decoding failure.
pub fn read_visual_replay_trust(
    reader: &mut impl std::io::Read,
) -> Result<VisualReplayTrustData, VisualReplayTrustError> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(MAX_VISUAL_REPLAY_TRUST_BYTES + 1);
    reader
        .take((MAX_VISUAL_REPLAY_TRUST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(VisualReplayTrustError::Io)?;
    decode_visual_replay_trust(&bytes)
}

/// Writes and flushes independent config; no authentication/atomicity is implied.
/// # Errors
/// Returns encoding or caller-supplied writer failure.
pub fn write_visual_replay_trust(
    data: &VisualReplayTrustData,
    writer: &mut impl std::io::Write,
) -> Result<(), VisualReplayTrustError> {
    let bytes = encode_visual_replay_trust(data)?;
    writer
        .write_all(&bytes)
        .map_err(VisualReplayTrustError::Io)?;
    writer.flush().map_err(VisualReplayTrustError::Io)
}

fn decode_replay_trust_data(
    dto: crate::episode_wire::VisualReplayTrust,
) -> Result<VisualReplayTrustData, EvidenceError> {
    use kinetra_core::{RuntimeId, StateFieldId, VisualPublicationProfile, WorldEntityId};
    Ok(VisualReplayTrustData {
        runtime: RuntimeId::new(parse_id(&dto.runtime_id)?).ok_or_else(|| invalid(()))?,
        generation: RuntimeGenerationId::new(parse_id(&dto.runtime_generation)?)
            .ok_or_else(|| invalid(()))?,
        owner: StateSourceId::from_u128(parse_id(&dto.calibration_owner)?),
        control_frame: FrameId::from_u128(parse_id(&dto.control_frame)?),
        minimum_confidence: WorldEntityConfidence::new(required(
            dto.minimum_confidence,
            "minimum confidence",
        )?)
        .map_err(invalid)?,
        verification_tolerances: [
            required(dto.position_tolerance, "position tolerance")?,
            required(dto.heading_tolerance, "heading tolerance")?,
            required(dto.linear_speed_tolerance, "linear speed tolerance")?,
            required(dto.yaw_speed_tolerance, "yaw speed tolerance")?,
        ],
        visual: VisualPublicationProfile {
            model: decode_replay_model(required(dto.model, "replay model")?)?,
            entity: WorldEntityId::from_u128(parse_id(&dto.entity_id)?),
            producer: StateSourceId::from_u128(parse_id(&dto.producer_id)?),
            fields: [
                StateFieldId::from_u128(parse_id(&dto.image_field)?),
                StateFieldId::from_u128(parse_id(&dto.calibration_field)?),
            ],
            camera_source: StateSourceId::from_u128(parse_id(&dto.camera_source)?),
            preparer_source: StateSourceId::from_u128(parse_id(&dto.preparer_source)?),
            calibration: decode_calibration(required(dto.calibration, "reviewed calibration")?)?,
        },
    })
}

fn encode_replay_resource(
    value: kinetra_core::ModelResourceRequirement,
) -> crate::episode_wire::ReplayModelResource {
    crate::episode_wire::ReplayModelResource {
        resource_id: id(value.resource_id().as_u128()),
        generation: value.generation().get(),
        units: value.units().get(),
    }
}
fn decode_replay_resource(
    value: &crate::episode_wire::ReplayModelResource,
) -> Result<kinetra_core::ModelResourceRequirement, EvidenceError> {
    use kinetra_core::{
        ModelResourceRequirement, ResourceCapacity, ResourceGeneration, ResourceId,
    };
    Ok(ModelResourceRequirement::new(
        ResourceId::from_u128(parse_id(&value.resource_id)?),
        ResourceGeneration::new(value.generation).ok_or_else(|| invalid(()))?,
        ResourceCapacity::new(value.units).ok_or_else(|| invalid(()))?,
    ))
}
fn encode_replay_model(
    m: &kinetra_core::ModelDescriptor,
) -> Result<crate::episode_wire::ReplayModelDescriptor, VisualReplayTrustError> {
    let r = m.requirements();
    Ok(crate::episode_wire::ReplayModelDescriptor {
        model_id: id(m.model_id().as_u128()),
        revision: m.revision().get(),
        artifact_digest: m.artifact_digest().as_bytes().to_vec(),
        backend_id: id(m.backend_id().as_u128()),
        policy_id: id(m.policy_id().as_u128()),
        maximum_input_bytes: m.maximum_input_bytes(),
        maximum_output_bytes: m.maximum_output_bytes(),
        policy_contract_revision: m.policy_contract_revision(),
        maximum_inference_nanos: u64::try_from(m.latency().maximum_inference_duration().as_nanos())
            .map_err(|_| VisualReplayTrustError::Bounds)?,
        cpu_threads: u32::from(r.cpu_threads().get()),
        maximum_memory_bytes: r.maximum_memory_bytes(),
        execution_target: id(r.execution_target_id().as_u128()),
        cpu_resource: r.cpu_resource().map(encode_replay_resource),
        memory_resource: r.memory_resource().map(encode_replay_resource),
        execution_resource: r.execution_resource().map(encode_replay_resource),
        fallback_policy: id(m.fallback().policy_id().as_u128()),
    })
}
fn decode_replay_model(
    m: crate::episode_wire::ReplayModelDescriptor,
) -> Result<kinetra_core::ModelDescriptor, EvidenceError> {
    use kinetra_core::{
        ModelBackendId, ModelDescriptor, ModelExecutionTargetId, ModelFallback, ModelId,
        ModelLatencyContract, ModelRevision, ModelRuntimeRequirements, PolicyId,
    };
    let threads = u16::try_from(m.cpu_threads).map_err(invalid)?;
    let mut r = ModelRuntimeRequirements::new(
        std::num::NonZeroU16::new(threads).ok_or_else(|| invalid(()))?,
        m.maximum_memory_bytes,
        ModelExecutionTargetId::from_u128(parse_id(&m.execution_target)?),
    )
    .map_err(invalid)?;
    if let Some(value) = m.cpu_resource {
        r = r
            .with_cpu_resource(decode_replay_resource(&value)?)
            .map_err(invalid)?;
    }
    if let Some(value) = m.memory_resource {
        r = r
            .with_memory_resource(decode_replay_resource(&value)?)
            .map_err(invalid)?;
    }
    if let Some(value) = m.execution_resource {
        r = r
            .with_execution_resource(decode_replay_resource(&value)?)
            .map_err(invalid)?;
    }
    ModelDescriptor::new(
        ModelId::from_u128(parse_id(&m.model_id)?),
        ModelRevision::new(m.revision).map_err(invalid)?,
        ModelArtifactDigest::from_bytes(digest(m.artifact_digest)?),
        ModelBackendId::from_u128(parse_id(&m.backend_id)?),
        PolicyId::from_u128(parse_id(&m.policy_id)?),
        m.maximum_input_bytes,
        m.maximum_output_bytes,
        m.policy_contract_revision,
        ModelLatencyContract::new(std::time::Duration::from_nanos(m.maximum_inference_nanos))
            .map_err(invalid)?,
        r,
        ModelFallback::new(PolicyId::from_u128(parse_id(&m.fallback_policy)?)),
    )
    .map_err(invalid)
}

/// Maximum sealed offline visual model-output binding bytes; raw bytes stay external.
pub const MAX_VISUAL_MODEL_OUTPUT_BYTES: usize = 8192;
/// Immutable external output digest bound to an exact archived publication.
/// Integrity/identity checks are not authenticity, physical replay or model rerun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualModelOutputArchive {
    runtime: kinetra_core::RuntimeId,
    generation: RuntimeGenerationId,
    episode: kinetra_core::EpisodeId,
    execution: kinetra_core::ExecutionId,
    publication: WorldVisualPublication,
    output: BulkDataDigest,
}
/// Failure of bounded model-output metadata or its exact episode association.
#[derive(Debug)]
pub enum VisualModelOutputArchiveError {
    /// Sealed metadata exceeds the fixed bound.
    Bounds,
    /// Malformed/noncanonical/unsupported metadata or integrity failure.
    Format,
    /// A nested publication or identity value is invalid.
    Domain(EvidenceError),
    /// Runtime/generation/episode/execution differs from the selected archive.
    Identity,
    /// Exact publication is absent from the selected archive's physical events.
    Publication,
    /// Caller-owned reader/writer failure.
    Io(std::io::Error),
}
impl std::fmt::Display for VisualModelOutputArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bounds => f.write_str("visual model output metadata exceeds its bound"),
            Self::Format => f.write_str("invalid visual model output metadata"),
            Self::Domain(e) => write!(f, "visual model output metadata: {e}"),
            Self::Identity => f.write_str("visual model output has a different episode identity"),
            Self::Publication => {
                f.write_str("visual model output publication is absent from episode")
            }
            Self::Io(e) => write!(f, "visual model output metadata I/O: {e}"),
        }
    }
}
impl std::error::Error for VisualModelOutputArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl VisualModelOutputArchive {
    /// Binds a producer's external output digest to an exact publication in an episode.
    /// The digest itself is untrusted metadata until raw bytes/model rerun are checked.
    /// # Errors
    /// Rejects a publication not present in the selected complete physical archive.
    pub fn new<const E: usize, const D: usize>(
        archive: &crate::EpisodeArchive<E, D>,
        publication: &WorldVisualPublication,
        output: BulkDataDigest,
    ) -> Result<Self, VisualModelOutputArchiveError> {
        let value = Self {
            runtime: archive.runtime_id(),
            generation: archive.generation(),
            episode: archive.episode_id(),
            execution: archive.execution_id(),
            publication: *publication,
            output,
        };
        value.validate_episode(archive)?;
        Ok(value)
    }
    /// Validates exact outer identity and original publication against selected evidence.
    /// This does not replace independent profile/source/physical replay or model rerun.
    /// # Errors
    /// Rejects another episode or a substituted original publication.
    pub fn validate_episode<const E: usize, const D: usize>(
        &self,
        archive: &crate::EpisodeArchive<E, D>,
    ) -> Result<(), VisualModelOutputArchiveError> {
        if self.runtime != archive.runtime_id()
            || self.generation != archive.generation()
            || self.episode != archive.episode_id()
            || self.execution != archive.execution_id()
        {
            return Err(VisualModelOutputArchiveError::Identity);
        }
        if !archive.events().iter().any(|event| matches!(event.payload(), kinetra_core::ExecutionEventPayload::WorldVisualPublicationBound { publication } if publication == self.publication)) {
            return Err(VisualModelOutputArchiveError::Publication);
        }
        Ok(())
    }
    /// Borrows the exact original publication, including request and completion time.
    #[must_use]
    pub const fn publication(&self) -> &WorldVisualPublication {
        &self.publication
    }
    /// Returns the original separately retained raw-output digest.
    #[must_use]
    pub const fn output_digest(&self) -> BulkDataDigest {
        self.output
    }
    /// Encodes the existing sealed Protobuf envelope, never raw model output.
    /// # Errors
    /// Rejects an oversized encoded envelope.
    pub fn encode(&self) -> Result<Vec<u8>, VisualModelOutputArchiveError> {
        use prost::Message;
        use sha2::{Digest, Sha256};
        let body = crate::episode_wire::VisualModelOutput {
            version: 1,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            publication: Some(encode_publication(&self.publication)),
            output_sha256: self.output.as_bytes().to_vec(),
        }
        .encode_to_vec();
        let bytes = crate::episode_wire::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_VISUAL_MODEL_OUTPUT_BYTES {
            return Err(VisualModelOutputArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes bounded canonical integrity-checked metadata, without accepting its trust.
    /// The consumer must subsequently call `validate_episode` on selected evidence.
    /// # Errors
    /// Rejects bounds, corrupt/noncanonical/versioned metadata and nested domain failures.
    pub fn decode(bytes: &[u8]) -> Result<Self, VisualModelOutputArchiveError> {
        use prost::Message;
        use sha2::{Digest, Sha256};
        if bytes.len() > MAX_VISUAL_MODEL_OUTPUT_BYTES {
            return Err(VisualModelOutputArchiveError::Bounds);
        }
        let seal = crate::episode_wire::SealedArchive::decode(bytes)
            .map_err(|_| VisualModelOutputArchiveError::Format)?;
        if seal.encode_to_vec() != bytes || Sha256::digest(&seal.body).as_slice() != seal.sha256 {
            return Err(VisualModelOutputArchiveError::Format);
        }
        let data = crate::episode_wire::VisualModelOutput::decode(seal.body.as_slice())
            .map_err(|_| VisualModelOutputArchiveError::Format)?;
        if data.version != 1 || data.encode_to_vec() != seal.body {
            return Err(VisualModelOutputArchiveError::Format);
        }
        let domain = VisualModelOutputArchiveError::Domain;
        let value = Self {
            runtime: kinetra_core::RuntimeId::new(parse_id(&data.runtime_id).map_err(domain)?)
                .ok_or(VisualModelOutputArchiveError::Format)?,
            generation: RuntimeGenerationId::new(
                parse_id(&data.runtime_generation).map_err(domain)?,
            )
            .ok_or(VisualModelOutputArchiveError::Format)?,
            episode: kinetra_core::EpisodeId::from_u128(
                parse_id(&data.episode_id).map_err(domain)?,
            ),
            execution: kinetra_core::ExecutionId::from_u128(
                parse_id(&data.execution_id).map_err(domain)?,
            ),
            publication: decode_publication(
                required(data.publication, "visual output publication").map_err(domain)?,
            )
            .map_err(domain)?,
            output: BulkDataDigest::from_bytes(digest(data.output_sha256).map_err(domain)?),
        };
        if value.episode.as_u128() == 0 || value.execution.as_u128() == 0 {
            return Err(VisualModelOutputArchiveError::Format);
        }
        Ok(value)
    }
    /// Writes/flushes metadata outside control; caller owns sync/atomicity/cleanup.
    /// # Errors
    /// Preserves encoding and original writer/flush failure.
    pub fn write_to(
        &self,
        writer: &mut impl std::io::Write,
    ) -> Result<(), VisualModelOutputArchiveError> {
        writer
            .write_all(&self.encode()?)
            .and_then(|()| writer.flush())
            .map_err(VisualModelOutputArchiveError::Io)
    }
    /// Reads at most 8 KiB plus one oversize byte, then checks canonical integrity.
    /// # Errors
    /// Preserves bounds, format/domain and original reader failure.
    pub fn read_from(
        reader: &mut impl std::io::Read,
    ) -> Result<Self, VisualModelOutputArchiveError> {
        use std::io::Read;
        let mut bytes = Vec::new();
        reader
            .take((MAX_VISUAL_MODEL_OUTPUT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(VisualModelOutputArchiveError::Io)?;
        Self::decode(&bytes)
    }
}

/// Maximum sealed input-capture metadata size; image/tensor bytes stay external.
pub const MAX_VISUAL_INPUT_CAPTURE_BYTES: usize = 512;
/// Historical input retention time bound to the exact canonical visual publication.
/// This is untrusted offline evidence until independently configured joint replay
/// and raw input validation succeed. It is neither capture authenticity nor freshness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisualInputCaptureArchive {
    runtime: kinetra_core::RuntimeId,
    generation: RuntimeGenerationId,
    episode: kinetra_core::EpisodeId,
    execution: kinetra_core::ExecutionId,
    publication: BulkDataDigest,
    captured_at: kinetra_core::Timestamp,
}
/// Failure of input-capture metadata, historical timing or exact episode association.
#[derive(Debug)]
pub enum VisualInputCaptureError {
    /// Sealed metadata exceeds its fixed byte budget.
    Bounds,
    /// Invalid, corrupt, noncanonical or unsupported metadata.
    Format,
    /// Invalid typed timestamp, identifier or digest representation.
    Domain(EvidenceError),
    /// Retention precedes preparation/request or follows native completion.
    Time(kinetra_core::TimeError),
    /// Outer runtime, generation, episode or execution differs.
    Identity,
    /// No exact canonical publication matches the recorded digest.
    Publication,
    /// Caller-owned reader/writer failure.
    Io(std::io::Error),
}
impl std::fmt::Display for VisualInputCaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bounds => f.write_str("visual input capture exceeds its bound"),
            Self::Format => f.write_str("invalid visual input capture metadata"),
            Self::Domain(e) => write!(f, "visual input capture: {e}"),
            Self::Time(e) => write!(f, "visual input capture time: {e}"),
            Self::Identity => f.write_str("visual input capture belongs to another episode"),
            Self::Publication => f.write_str("visual input capture publication differs"),
            Self::Io(e) => write!(f, "visual input capture I/O: {e}"),
        }
    }
}
impl std::error::Error for VisualInputCaptureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl VisualInputCaptureArchive {
    /// Binds the original retention time to a publication in selected physical evidence.
    /// Invoke outside control; canonical publication hashing allocates bounded metadata.
    /// # Errors
    /// Rejects a missing publication or incoherent historical retention time.
    pub fn new<const E: usize, const D: usize>(
        archive: &crate::EpisodeArchive<E, D>,
        publication: &WorldVisualPublication,
        captured_at: kinetra_core::Timestamp,
    ) -> Result<Self, VisualInputCaptureError> {
        let value = Self {
            runtime: archive.runtime_id(),
            generation: archive.generation(),
            episode: archive.episode_id(),
            execution: archive.execution_id(),
            publication: visual_publication_digest(publication),
            captured_at,
        };
        value.validate_episode(archive)?;
        Ok(value)
    }
    /// Returns recorded historical retention time, never a new observation time.
    #[must_use]
    pub const fn captured_at(&self) -> kinetra_core::Timestamp {
        self.captured_at
    }
    /// Returns SHA-256 over the complete canonical publication, including field order.
    #[must_use]
    pub const fn publication_digest(&self) -> BulkDataDigest {
        self.publication
    }
    /// Validates complete selected identity and exact publication before raw-file access.
    /// Independent profile/source/physical replay remains mandatory and separate.
    /// # Errors
    /// Rejects a foreign episode, absent publication or incoherent retention time.
    pub fn validate_episode<const E: usize, const D: usize>(
        &self,
        archive: &crate::EpisodeArchive<E, D>,
    ) -> Result<(), VisualInputCaptureError> {
        if self.runtime != archive.runtime_id()
            || self.generation != archive.generation()
            || self.episode != archive.episode_id()
            || self.execution != archive.execution_id()
        {
            return Err(VisualInputCaptureError::Identity);
        }
        for event in archive.events() {
            if let kinetra_core::ExecutionEventPayload::WorldVisualPublicationBound { publication } =
                event.payload()
                && visual_publication_digest(&publication) == self.publication
            {
                return self.validate_publication(&publication);
            }
        }
        Err(VisualInputCaptureError::Publication)
    }
    /// Checks exact publication then preparation/request/retention/completion order.
    /// # Errors
    /// Rejects substitution, another clock, early retention or retention after completion.
    pub fn validate_publication(
        &self,
        publication: &WorldVisualPublication,
    ) -> Result<(), VisualInputCaptureError> {
        if visual_publication_digest(publication) != self.publication {
            return Err(VisualInputCaptureError::Publication);
        }
        for start in [
            publication.input().requested_at(),
            publication.projection().preparation().prepared_at(),
        ] {
            self.captured_at
                .checked_duration_since(start)
                .map_err(VisualInputCaptureError::Time)?;
        }
        publication
            .completed_at()
            .checked_duration_since(self.captured_at)
            .map_err(VisualInputCaptureError::Time)?;
        Ok(())
    }
    /// Encodes a canonical integrity-checked Protobuf envelope outside control.
    /// # Errors
    /// Rejects metadata exceeding its fixed bound.
    pub fn encode(&self) -> Result<Vec<u8>, VisualInputCaptureError> {
        use prost::Message;
        use sha2::{Digest, Sha256};
        let body = crate::episode_wire::VisualInputCapture {
            version: 1,
            runtime_id: id(self.runtime.as_u128()),
            runtime_generation: id(self.generation.as_u128()),
            episode_id: id(self.episode.as_u128()),
            execution_id: id(self.execution.as_u128()),
            publication_sha256: self.publication.as_bytes().to_vec(),
            captured_at: Some(timestamp(self.captured_at)),
        }
        .encode_to_vec();
        let bytes = crate::episode_wire::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_VISUAL_INPUT_CAPTURE_BYTES {
            return Err(VisualInputCaptureError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes bounded canonical metadata; call `validate_episode` before raw-file access.
    /// # Errors
    /// Rejects version, size, integrity, canonicality, missing fields or invalid identities.
    pub fn decode(bytes: &[u8]) -> Result<Self, VisualInputCaptureError> {
        use prost::Message;
        use sha2::{Digest, Sha256};
        if bytes.len() > MAX_VISUAL_INPUT_CAPTURE_BYTES {
            return Err(VisualInputCaptureError::Bounds);
        }
        let seal = crate::episode_wire::SealedArchive::decode(bytes)
            .map_err(|_| VisualInputCaptureError::Format)?;
        if seal.encode_to_vec() != bytes || Sha256::digest(&seal.body).as_slice() != seal.sha256 {
            return Err(VisualInputCaptureError::Format);
        }
        let data = crate::episode_wire::VisualInputCapture::decode(seal.body.as_slice())
            .map_err(|_| VisualInputCaptureError::Format)?;
        if data.version != 1 || data.encode_to_vec() != seal.body {
            return Err(VisualInputCaptureError::Format);
        }
        let domain = VisualInputCaptureError::Domain;
        let value = Self {
            runtime: kinetra_core::RuntimeId::new(parse_id(&data.runtime_id).map_err(domain)?)
                .ok_or(VisualInputCaptureError::Format)?,
            generation: RuntimeGenerationId::new(
                parse_id(&data.runtime_generation).map_err(domain)?,
            )
            .ok_or(VisualInputCaptureError::Format)?,
            episode: kinetra_core::EpisodeId::from_u128(
                parse_id(&data.episode_id).map_err(domain)?,
            ),
            execution: kinetra_core::ExecutionId::from_u128(
                parse_id(&data.execution_id).map_err(domain)?,
            ),
            publication: BulkDataDigest::from_bytes(
                digest(data.publication_sha256).map_err(domain)?,
            ),
            captured_at: decode_timestamp(
                required(data.captured_at, "visual input capture time").map_err(domain)?,
            )
            .map_err(domain)?,
        };
        if value.episode.as_u128() == 0 || value.execution.as_u128() == 0 {
            return Err(VisualInputCaptureError::Format);
        }
        Ok(value)
    }
    /// Writes/flushes outside control; caller owns sync, atomicity and partial-file cleanup.
    /// # Errors
    /// Preserves encoding and original write/flush failure.
    pub fn write_to(
        &self,
        writer: &mut impl std::io::Write,
    ) -> Result<(), VisualInputCaptureError> {
        writer
            .write_all(&self.encode()?)
            .and_then(|()| writer.flush())
            .map_err(VisualInputCaptureError::Io)
    }
    /// Reads at most 512 bytes plus one oversize byte, preserving original I/O failures.
    /// # Errors
    /// Rejects bounds, format and domain failures; selected evidence is checked separately.
    pub fn read_from(reader: &mut impl std::io::Read) -> Result<Self, VisualInputCaptureError> {
        use std::io::Read;
        let mut bytes = Vec::new();
        reader
            .take((MAX_VISUAL_INPUT_CAPTURE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(VisualInputCaptureError::Io)?;
        Self::decode(&bytes)
    }
}
fn visual_publication_digest(publication: &WorldVisualPublication) -> BulkDataDigest {
    use prost::Message;
    use sha2::{Digest, Sha256};
    BulkDataDigest::from_bytes(
        Sha256::digest(encode_publication(publication).encode_to_vec()).into(),
    )
}

#[path = "visual_attempt.rs"]
mod attempt;
pub use attempt::{
    MAX_VISUAL_ATTEMPT_BYTES, VisualAttemptArchive, VisualAttemptError, VisualAttemptOutcome,
    VisualAttemptRejection, VisualAttemptSpec,
};
