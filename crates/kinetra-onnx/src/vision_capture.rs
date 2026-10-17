//! One bounded RGB8 acquisition and immutable prepared-tensor ownership.
use super::{OnnxVisionPayload, OnnxVisionPayloadError, OnnxVisionReader, VisionInputRoles};
use kinetra_core::{
    BoundModelStateInput, BulkDataDescriptor, BulkDataDescriptorError, BulkDataDigest,
    BulkDataHandle, BulkDataKind, BulkDataNamespace, BulkDataPoolGeneration,
    BulkDataSchemaRevision, BulkDataShape, BulkDataTransportReference, ExecutionId, InferenceId,
    LandmarkImage, ModelBackendFailure, ModelBackendFailureCode, ModelId, ModelRevision,
    ModelStateInput, ModelStateInputError, PlanarImageCalibration, RuntimeGenerationId,
    StateFieldLineage, StateVersion, StateViewBinding, StateViewLineage, StateViewLineageError,
    TimeError, Timestamp, VisionContractError, VisionPreparationEvidence,
};
use sha2::{Digest, Sha256};
use std::{error::Error, fmt, io::Read, time::Duration};

/// Independently selected local storage identities and explicit source calibration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnnxVisionCaptureSpec {
    /// Local namespace; this adapter creates no shared-memory or network service.
    pub namespace: BulkDataNamespace,
    /// Actual configured runtime generation.
    pub generation: RuntimeGenerationId,
    /// Actual configured local buffer generation.
    pub pool: BulkDataPoolGeneration,
    /// Distinct original-image and prepared-tensor handles.
    pub handles: [BulkDataHandle; 2],
    /// Original frame version, not refreshed by repeated reads.
    pub version: StateVersion,
    /// Independently configured image/calibration roles and producers.
    pub roles: VisionInputRoles,
    /// Explicit calibration for already rectified fixed RGB8 pixels.
    pub calibration: PlanarImageCalibration,
    /// Fixed freshness duration starting at this acquisition, never inference completion.
    pub validity: Duration,
}
/// Failed acquisition, preparation or binding; no inference or device command occurs.
#[derive(Debug)]
pub enum OnnxVisionCaptureError {
    /// Unsupported dimensions, zero version/validity or aliased storage.
    Configuration,
    /// Independently supplied calibration reached its exclusive expiry.
    CalibrationExpired,
    /// Original stream read failed, including a truncated RGB frame.
    Io(std::io::Error),
    /// Bytes follow the exact 12,288-byte RGB8 frame.
    TrailingData,
    /// The supplied clock regressed, differs from calibration or overflows.
    Time(TimeError),
    /// Fixed bulk descriptor failed validation.
    Descriptor(BulkDataDescriptorError),
    /// Image/preparation evidence failed validation.
    Vision(VisionContractError),
    /// Original role binding is invalid or expired.
    Payload(OnnxVisionPayloadError),
    /// Original state fields are invalid or expired.
    State(StateViewLineageError),
    /// Original model request window is invalid.
    Request(ModelStateInputError),
}
impl fmt::Display for OnnxVisionCaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "visual RGB acquisition: {self:?}")
    }
}
impl Error for OnnxVisionCaptureError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Time(e) => Some(e),
            Self::Descriptor(e) => Some(e),
            Self::Vision(e) => Some(e),
            Self::Payload(e) => Some(e),
            Self::State(e) => Some(e),
            Self::Request(e) => Some(e),
            Self::Configuration | Self::CalibrationExpired | Self::TrailingData => None,
        }
    }
}
/// Owns one complete RGB frame and its exact normalized NCHW tensor.
///
/// Construct on a model/acquisition thread or offline. The clock must return actual
/// read times when used live; an offline clock never grants present-time freshness.
/// No native Session, camera, transport or actuator handle is owned here. Bulk
/// references resolve only against this object's immutable bytes and generations.
pub struct OnnxVisionCapturedFrame<C> {
    spec: OnnxVisionCaptureSpec,
    preparation: VisionPreparationEvidence,
    image: Box<[u8]>,
    tensor: Box<[u8]>,
    clock: C,
}
impl<C: FnMut() -> Timestamp> OnnxVisionCapturedFrame<C> {
    /// Reads exactly one RGB8 frame plus an oversize probe, prepares `[1,3,64,64]`,
    /// and samples acquisition/preparation instants after their actual work.
    ///
    /// I/O may block and belongs outside control. File metadata timestamps are
    /// never consulted. Input must already match the explicit rectification;
    /// this operation applies no resize, lens correction or fabricated calibration.
    /// # Errors
    /// Rejects configuration before reading, original I/O, trailing data, clock
    /// errors and expiry during preparation. Partial scratch bytes are not returned.
    pub fn capture(
        reader: &mut impl Read,
        spec: OnnxVisionCaptureSpec,
        mut clock: C,
    ) -> Result<Self, OnnxVisionCaptureError> {
        let calibration = spec.calibration.spec();
        if calibration.width != 64
            || calibration.height != 64
            || spec.validity.is_zero()
            || spec.version.get() == 0
            || spec.handles[0].slot_index() == spec.handles[1].slot_index()
            || spec.roles.calibration_source != calibration.source
        {
            return Err(OnnxVisionCaptureError::Configuration);
        }
        let mut image = vec![0; 12_288].into_boxed_slice();
        reader
            .read_exact(&mut image)
            .map_err(OnnxVisionCaptureError::Io)?;
        let mut probe = [0];
        if reader
            .read(&mut probe)
            .map_err(OnnxVisionCaptureError::Io)?
            != 0
        {
            return Err(OnnxVisionCaptureError::TrailingData);
        }
        let acquired = clock();
        let until = acquired
            .checked_add(spec.validity)
            .map_err(OnnxVisionCaptureError::Time)?;
        acquired
            .checked_duration_since(calibration.observed_at)
            .map_err(OnnxVisionCaptureError::Time)?;
        if acquired.domain() != calibration.valid_until.domain()
            || acquired.as_nanos() >= calibration.valid_until.as_nanos()
        {
            return Err(OnnxVisionCaptureError::CalibrationExpired);
        }
        let mut tensor = vec![0; 49_152].into_boxed_slice();
        for channel in 0..3 {
            for pixel in 0..4096 {
                let bytes = (f32::from(image[pixel * 3 + channel]) / 255.0).to_le_bytes();
                let offset = (channel * 4096 + pixel) * 4;
                tensor[offset..offset + 4].copy_from_slice(&bytes);
            }
        }
        let image_ref = descriptor(&spec, BulkDataKind::Image, acquired, until, &image)?;
        let tensor_ref = descriptor(&spec, BulkDataKind::Tensor, acquired, until, &tensor)?;
        let prepared = clock();
        let image_evidence = LandmarkImage::new(image_ref, calibration.rectification)
            .map_err(OnnxVisionCaptureError::Vision)?;
        let preparation = VisionPreparationEvidence::new(image_evidence, tensor_ref, prepared)
            .map_err(OnnxVisionCaptureError::Vision)?;
        if prepared.domain() != calibration.valid_until.domain()
            || prepared.as_nanos() >= calibration.valid_until.as_nanos()
        {
            return Err(OnnxVisionCaptureError::CalibrationExpired);
        }
        Ok(Self {
            spec,
            preparation,
            image,
            tensor,
            clock,
        })
    }
    /// Returns fixed metadata only, preserving original source times and expiry.
    #[must_use]
    pub const fn preparation(&self) -> VisionPreparationEvidence {
        self.preparation
    }
    /// Binds the immutable frame to explicit causal identities and the original
    /// calibration; it never grants resource, inference or actuator authority.
    /// # Errors
    /// Rejects expired/mismatched state and invalid original request timing.
    #[allow(clippy::too_many_arguments)]
    pub fn bind_request(
        &self,
        model: ModelId,
        revision: ModelRevision,
        inference: InferenceId,
        execution: ExecutionId,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<BoundModelStateInput<OnnxVisionPayload, 2>, OnnxVisionCaptureError> {
        let image = self.preparation.image().reference().descriptor();
        let calibration = self.spec.calibration.spec();
        let binding = StateViewBinding::new(StateViewLineage::new(
            requested_at,
            [
                StateFieldLineage::new(
                    self.spec.roles.image_field,
                    image.source(),
                    image.state_version(),
                    image.observed_at(),
                    image.valid_until(),
                ),
                StateFieldLineage::new(
                    self.spec.roles.calibration_field,
                    calibration.source,
                    calibration.version,
                    calibration.observed_at,
                    calibration.valid_until,
                ),
            ],
        ))
        .map_err(OnnxVisionCaptureError::State)?;
        let input = ModelStateInput::new(
            model,
            revision,
            inference,
            execution,
            requested_at,
            deadline,
            binding,
        )
        .map_err(OnnxVisionCaptureError::Request)?;
        let payload = OnnxVisionPayload::new(
            binding,
            self.preparation,
            self.spec.calibration,
            self.spec.roles,
        )
        .map_err(OnnxVisionCaptureError::Payload)?;
        BoundModelStateInput::new(input, payload).map_err(OnnxVisionCaptureError::Request)
    }
}
impl<C: FnMut() -> Timestamp> OnnxVisionReader for OnnxVisionCapturedFrame<C> {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        let invalid = || ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput);
        reference
            .validate_at(
                self.spec.namespace,
                self.spec.generation,
                self.spec.pool,
                (self.clock)(),
            )
            .map_err(|_| invalid())?;
        let bytes = if reference == self.preparation.image().reference() {
            &self.image
        } else if reference == self.preparation.tensor() {
            &self.tensor
        } else {
            return Err(invalid());
        };
        if destination.len() != bytes.len() {
            return Err(invalid());
        }
        destination.copy_from_slice(bytes);
        Ok(bytes.len())
    }
}
fn descriptor(
    spec: &OnnxVisionCaptureSpec,
    kind: BulkDataKind,
    acquired: Timestamp,
    until: Timestamp,
    bytes: &[u8],
) -> Result<BulkDataTransportReference, OnnxVisionCaptureError> {
    let (handle, source, length, rank, dimensions) = if kind == BulkDataKind::Image {
        (
            spec.handles[0],
            spec.roles.camera_source,
            12_288,
            3,
            [64, 64, 3, 0],
        )
    } else {
        (
            spec.handles[1],
            spec.roles.preparer_source,
            49_152,
            4,
            [1, 3, 64, 64],
        )
    };
    let shape = BulkDataShape::new(rank, dimensions)
        .expect("fixed RGB8/NCHW dimensions are nonzero and fit four slots");
    let descriptor = BulkDataDescriptor::new(
        handle,
        kind,
        BulkDataSchemaRevision::new(1).expect("fixed schema one is nonzero"),
        length,
        shape,
        source,
        acquired,
        until,
        spec.version,
        BulkDataDigest::from_bytes(Sha256::digest(bytes).into()),
        Some(spec.calibration.spec().camera_frame),
    )
    .map_err(OnnxVisionCaptureError::Descriptor)?;
    Ok(BulkDataTransportReference::new(
        spec.namespace,
        spec.generation,
        spec.pool,
        descriptor,
    ))
}
