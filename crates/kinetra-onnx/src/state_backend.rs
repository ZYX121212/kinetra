use kinetra_core::{
    BoundModelStateInput, ModelBackendFailure, ModelBackendFailureCode, ModelDescriptor,
    ModelHealth, ModelInferenceBackend, ModelStateInferenceBackend,
};

use crate::{
    OnnxMotionBackend, OnnxMotionConfig, OnnxStateTensorPayload, OnnxStateTensorReadError,
    OnnxTensorElementType, OnnxTensorReader,
};

const INPUT_BYTES: usize = 6 * size_of::<f32>();

/// Fixed typed output of the first ONNX heterogeneous state contract.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnnxStateTensorOutput {
    values: [f32; 3],
}

impl OnnxStateTensorOutput {
    /// Creates a typed output and rejects non-finite values.
    ///
    /// # Errors
    ///
    /// Returns [`ModelBackendFailureCode::InvalidOutput`] when a value is not
    /// finite.
    pub fn new(values: [f32; 3]) -> Result<Self, ModelBackendFailure> {
        if values.iter().any(|value| !value.is_finite()) {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::InvalidOutput,
            ));
        }
        Ok(Self { values })
    }

    /// Returns the exact fixed-size output vector.
    #[must_use]
    pub const fn values(self) -> [f32; 3] {
        self.values
    }
}

/// Trusted interpretation of a reviewed `[x_meters, y_meters, confidence]` model.
///
/// The first two outputs are a planar point in the configured frame; the third
/// must be a confidence in `[0, 1]`. This does not turn a generic numerical model
/// into perception, authenticate its artifact, or transform camera coordinates.
/// The inference owner must bind the configured model/revision to a reviewed
/// artifact with exactly these semantics before choosing this decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnnxPlanarLandmarkDecoder {
    model: kinetra_core::ModelId,
    revision: kinetra_core::ModelRevision,
    entity: kinetra_core::WorldEntityId,
    frame: kinetra_core::FrameId,
    producer: kinetra_core::StateSourceId,
    input_field: kinetra_core::StateFieldId,
    input_source: kinetra_core::StateSourceId,
}
impl OnnxPlanarLandmarkDecoder {
    /// Establishes immutable model, entity, frame, producer and input-stream interpretation.
    ///
    /// # Errors
    /// Rejects zero model, entity, frame, producer or input field/source identities.
    pub fn new(
        model: kinetra_core::ModelId,
        revision: kinetra_core::ModelRevision,
        entity: kinetra_core::WorldEntityId,
        frame: kinetra_core::FrameId,
        producer: kinetra_core::StateSourceId,
        input_field: kinetra_core::StateFieldId,
        input_source: kinetra_core::StateSourceId,
    ) -> Result<Self, OnnxLandmarkDecodeError> {
        if model.as_u128() == 0
            || entity.as_u128() == 0
            || frame.as_u128() == 0
            || producer.as_u128() == 0
            || input_field.as_u128() == 0
            || input_source.as_u128() == 0
        {
            return Err(OnnxLandmarkDecodeError::Identity);
        }
        Ok(Self {
            model,
            revision,
            entity,
            frame,
            producer,
            input_field,
            input_source,
        })
    }
    /// Converts a completed result without reading bulk bytes or running inference.
    ///
    /// Consumes and retains the original bound request, payload handle and captured
    /// payload deadline. Acquisition time and validity come from input lineage;
    /// validity is shortened to the payload deadline. Entity version follows the
    /// configured input field's source-local version. Both field/source identity
    /// and tensor descriptor source must match the immutable stream configuration.
    /// Catalog publication still checks version progression. There is no freshness renewal
    /// at inference completion. Zero confidence is preserved for later Skill safety.
    ///
    /// # Errors
    /// Rejects model/revision, input stream or frame mismatch, zero field version, invalid
    /// confidence, incomparable clocks and data expired at completion.
    pub fn decode(
        self,
        result: kinetra_core::BoundModelStateOutput<
            OnnxStateTensorPayload<1>,
            OnnxStateTensorOutput,
            1,
        >,
    ) -> Result<
        kinetra_core::BoundModelStateOutput<
            OnnxStateTensorPayload<1>,
            [kinetra_core::WorldEntityRecord; 1],
            1,
        >,
        OnnxLandmarkDecodeError,
    > {
        use kinetra_core::{
            PlanarPose, WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry,
            WorldEntityRecord,
        };
        let (input, output, completed_at) = result.into_parts();
        let envelope = input.input();
        if envelope.model_id() != self.model || envelope.model_revision() != self.revision {
            return Err(OnnxLandmarkDecodeError::Model);
        }
        if input.payload().reference().descriptor().frame_id() != Some(self.frame) {
            return Err(OnnxLandmarkDecodeError::Frame);
        }
        let field = envelope.state().lineage().fields()[0];
        if field.field_id() != self.input_field
            || field.source() != self.input_source
            || input.payload().reference().descriptor().source() != self.input_source
        {
            return Err(OnnxLandmarkDecodeError::InputStream);
        }
        if field.version().get() == 0 {
            return Err(OnnxLandmarkDecodeError::Identity);
        }
        let mut valid_until = field.valid_until();
        if let Some(deadline) = input.payload_valid_until() {
            if deadline.domain() != valid_until.domain() {
                return Err(OnnxLandmarkDecodeError::Time);
            }
            if deadline.as_nanos() < valid_until.as_nanos() {
                valid_until = deadline;
            }
        }
        completed_at
            .checked_duration_since(field.observed_at())
            .map_err(|_| OnnxLandmarkDecodeError::Time)?;
        if completed_at.domain() != valid_until.domain() {
            return Err(OnnxLandmarkDecodeError::Time);
        }
        if completed_at.as_nanos() >= valid_until.as_nanos() {
            return Err(OnnxLandmarkDecodeError::Expired);
        }
        let [x, y, confidence] = output.values();
        let confidence = WorldEntityConfidence::new(f64::from(confidence))
            .map_err(|_| OnnxLandmarkDecodeError::Confidence)?;
        let point = PlanarPose::new(self.frame, f64::from(x), f64::from(y), 0.0)
            .map_err(|_| OnnxLandmarkDecodeError::Geometry)?;
        let record = WorldEntityRecord::new(
            self.entity,
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(point),
            confidence,
            field.version(),
            self.producer,
            field.observed_at(),
            valid_until,
        )
        .map_err(|_| OnnxLandmarkDecodeError::Time)?;
        kinetra_core::BoundModelStateOutput::new(input, [record], completed_at)
            .map_err(|_| OnnxLandmarkDecodeError::Time)
    }
}
/// Reviewed planar-landmark model output could not be interpreted safely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxLandmarkDecodeError {
    /// Model/entity/frame/producer/input-stream identity or input version is zero.
    Identity,
    /// Completed input does not match the configured model and revision.
    Model,
    /// Bound field/source or bulk tensor source differs from the configured stream.
    InputStream,
    /// Bulk input coordinates are not explicitly in the configured frame.
    Frame,
    /// Model confidence is outside `[0, 1]`.
    Confidence,
    /// Output point geometry is invalid.
    Geometry,
    /// Input/completion/deadline clocks or ordering disagree.
    Time,
    /// Completion reached the exclusive input or bulk validity deadline.
    Expired,
}
impl std::fmt::Display for OnnxLandmarkDecodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invalid ONNX planar landmark: {self:?}")
    }
}
impl std::error::Error for OnnxLandmarkDecodeError {}

/// ONNX heterogeneous backend for a fixed `[1, 6]` `Float32` state tensor.
///
/// The backend delegates model lifecycle, validation, and native execution to
/// [`OnnxMotionBackend`]. Its reader is the only adapter-specific data-plane
/// dependency: it receives an opaque bulk reference and fills a preallocated
/// 24-byte buffer. No device or actuator handle crosses this boundary.
pub struct OnnxFixedStateBackend<R> {
    motion: OnnxMotionBackend,
    reader: R,
}

impl<R> std::fmt::Debug for OnnxFixedStateBackend<R>
where
    R: std::fmt::Debug,
{
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OnnxFixedStateBackend")
            .field("motion", &self.motion)
            .field("reader", &self.reader)
            .finish()
    }
}

impl<R> OnnxFixedStateBackend<R> {
    /// Creates an unloaded fixed-shape state backend.
    ///
    /// Construction does not load ONNX Runtime or the model artifact.
    ///
    /// # Errors
    ///
    /// Returns a named model failure when the underlying motion adapter cannot
    /// establish its initial health evidence.
    pub fn new(
        config: OnnxMotionConfig,
        created_at: kinetra_core::Timestamp,
        initial_health_valid_until: kinetra_core::Timestamp,
        reader: R,
    ) -> Result<Self, ModelBackendFailure> {
        Ok(Self {
            motion: OnnxMotionBackend::new(config, created_at, initial_health_valid_until)?,
            reader,
        })
    }

    /// Returns a shared view of the adapter's bulk reader.
    #[must_use]
    pub const fn reader(&self) -> &R {
        &self.reader
    }

    /// Returns a mutable view of the adapter's bulk reader.
    #[must_use]
    pub const fn reader_mut(&mut self) -> &mut R {
        &mut self.reader
    }

    fn decode_input(
        &mut self,
        payload: &OnnxStateTensorPayload<1>,
    ) -> Result<[f32; 6], ModelBackendFailure>
    where
        R: OnnxTensorReader,
    {
        let shape = payload.shape();
        if payload.element_type() != OnnxTensorElementType::Float32
            || shape.rank() != 2
            || shape.dimensions() != [1, 6, 0, 0]
        {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::SchemaMismatch,
            ));
        }
        let mut bytes = [0_u8; INPUT_BYTES];
        payload
            .read_into(&mut self.reader, &mut bytes)
            .map_err(read_error_to_failure)?;
        Ok(std::array::from_fn(|index| {
            let start = index * size_of::<f32>();
            f32::from_le_bytes([
                bytes[start],
                bytes[start + 1],
                bytes[start + 2],
                bytes[start + 3],
            ])
        }))
    }
}

impl<R> ModelInferenceBackend for OnnxFixedStateBackend<R> {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        self.motion.load(descriptor)
    }

    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        validated_at: kinetra_core::Timestamp,
        health_valid_until: kinetra_core::Timestamp,
    ) -> Result<kinetra_core::ModelValidationEvidence, ModelBackendFailure> {
        self.motion
            .validate(descriptor, validated_at, health_valid_until)
    }

    fn infer(
        &mut self,
        input: &kinetra_core::MotionModelInput,
    ) -> Result<kinetra_core::MotionAction, ModelBackendFailure> {
        self.motion.infer(input)
    }

    fn cancel(
        &mut self,
        inference_id: kinetra_core::InferenceId,
    ) -> Result<(), ModelBackendFailure> {
        self.motion.cancel(inference_id)
    }

    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        self.motion.unload()
    }

    fn health(&self) -> ModelHealth {
        self.motion.health()
    }
}

impl<R> ModelStateInferenceBackend<OnnxStateTensorPayload<1>, 1> for OnnxFixedStateBackend<R>
where
    R: OnnxTensorReader,
{
    type Output = OnnxStateTensorOutput;

    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<OnnxStateTensorPayload<1>, 1>,
    ) -> Result<Self::Output, ModelBackendFailure> {
        let values = self.decode_input(input.payload())?;
        OnnxStateTensorOutput::new(self.motion.run_values(values)?)
    }
}

fn read_error_to_failure(error: OnnxStateTensorReadError) -> ModelBackendFailure {
    match error {
        OnnxStateTensorReadError::Reader(failure) => failure,
        OnnxStateTensorReadError::LengthOverflow
        | OnnxStateTensorReadError::LengthExceedsBound { .. }
        | OnnxStateTensorReadError::DestinationTooSmall { .. }
        | OnnxStateTensorReadError::ReportedLengthMismatch { .. } => {
            ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        BulkDataDescriptor, BulkDataDigest, BulkDataHandle, BulkDataKind, BulkDataNamespace,
        BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape, ClockDomain, ExecutionId,
        FrameId, InferenceId, ModelBackendId, ModelId, ModelRevision, ModelStateInput,
        StateFieldId, StateFieldLineage, StateSourceId, StateVersion, StateViewBinding,
        StateViewLineage, Timestamp,
    };
    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(61).expect("clock is non-zero"),
            nanos,
        )
    }

    fn binding() -> StateViewBinding<1> {
        StateViewBinding::new(StateViewLineage::new(
            time(10),
            [StateFieldLineage::new(
                StateFieldId::from_u128(1),
                StateSourceId::from_u128(2),
                StateVersion::new(1),
                time(0),
                time(50),
            )],
        ))
        .expect("state binding is coherent")
    }

    fn reference(shape: BulkDataShape, bytes: u64) -> kinetra_core::BulkDataTransportReference {
        let descriptor = BulkDataDescriptor::new(
            BulkDataHandle::new(1, 1).expect("handle is valid"),
            BulkDataKind::Tensor,
            BulkDataSchemaRevision::new(1).expect("schema is non-zero"),
            bytes,
            shape,
            StateSourceId::from_u128(2),
            time(10),
            time(40),
            StateVersion::new(1),
            BulkDataDigest::from_bytes([7; 32]),
            Some(FrameId::from_u128(3)),
        )
        .expect("descriptor is coherent");
        kinetra_core::BulkDataTransportReference::new(
            BulkDataNamespace::new(4).expect("namespace is non-zero"),
            kinetra_core::RuntimeGenerationId::new(5).expect("runtime generation is non-zero"),
            BulkDataPoolGeneration::new(6).expect("pool generation is non-zero"),
            descriptor,
        )
    }

    #[derive(Debug)]
    struct Reader {
        failure: Option<ModelBackendFailure>,
    }

    impl OnnxTensorReader for Reader {
        fn read_into(
            &mut self,
            _reference: kinetra_core::BulkDataTransportReference,
            _destination: &mut [u8],
        ) -> Result<usize, ModelBackendFailure> {
            Err(self
                .failure
                .unwrap_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::Inference)))
        }
    }

    fn config() -> OnnxMotionConfig {
        OnnxMotionConfig::new(
            "runtime.dylib",
            "state.onnx",
            ModelBackendId::from_u128(10),
            kinetra_core::ModelExecutionTargetId::from_u128(11),
            FrameId::from_u128(12),
            StateSourceId::from_u128(13),
            "input",
            "output",
            [0.0; 6],
            [0.0; 3],
            0.0,
        )
        .expect("config is coherent")
    }

    fn input(
        payload: &OnnxStateTensorPayload<1>,
    ) -> BoundModelStateInput<OnnxStateTensorPayload<1>, 1> {
        let model_input = ModelStateInput::new(
            ModelId::from_u128(14),
            ModelRevision::new(1).expect("revision is non-zero"),
            InferenceId::from_u128(15),
            ExecutionId::from_u128(16),
            time(10),
            time(30),
            binding(),
        )
        .expect("model input is coherent");
        BoundModelStateInput::new(model_input, *payload).expect("payload is bound")
    }

    fn landmark_decoder(frame: FrameId) -> OnnxPlanarLandmarkDecoder {
        OnnxPlanarLandmarkDecoder::new(
            ModelId::from_u128(14),
            ModelRevision::new(1).expect("revision"),
            kinetra_core::WorldEntityId::from_u128(17),
            frame,
            StateSourceId::from_u128(13),
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
        )
        .expect("decoder")
    }
    fn landmark_output(
        values: [f32; 3],
    ) -> kinetra_core::BoundModelStateOutput<OnnxStateTensorPayload<1>, OnnxStateTensorOutput, 1>
    {
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(BulkDataShape::new(2, [1, 6, 0, 0]).expect("shape"), 24),
            OnnxTensorElementType::Float32,
        )
        .expect("payload");
        kinetra_core::BoundModelStateOutput::new(
            input(&payload),
            OnnxStateTensorOutput::new(values).expect("finite result"),
            time(11),
        )
        .expect("completed input")
    }
    #[test]
    fn landmark_decoder_preserves_geometry_original_input_and_shorter_bulk_deadline() {
        let result = landmark_output([0.25, -0.5, 0.9]);
        let original = result.input().clone();
        let decoded = landmark_decoder(FrameId::from_u128(3))
            .decode(result)
            .expect("landmark");
        assert_eq!(decoded.input(), &original);
        assert_eq!(decoded.completed_at(), time(11));
        let record = decoded.output()[0];
        assert_eq!(
            record.entity_id(),
            kinetra_core::WorldEntityId::from_u128(17)
        );
        assert_eq!(record.source(), StateSourceId::from_u128(13));
        assert_eq!(record.observed_at(), time(0));
        assert_eq!(record.valid_until(), time(40));
        assert_eq!(record.version(), StateVersion::new(1));
        assert_eq!(
            record.geometry(),
            kinetra_core::WorldEntityGeometry::point(
                kinetra_core::PlanarPose::new(FrameId::from_u128(3), 0.25, -0.5, 0.0)
                    .expect("point")
            )
        );
    }
    #[test]
    fn landmark_decoder_rejects_wrong_frame_model_revision_and_confidence() {
        assert_eq!(
            landmark_decoder(FrameId::from_u128(99)).decode(landmark_output([0.25, 0.0, 0.9])),
            Err(OnnxLandmarkDecodeError::Frame)
        );
        assert_eq!(
            OnnxPlanarLandmarkDecoder::new(
                ModelId::from_u128(0),
                ModelRevision::new(1).expect("revision"),
                kinetra_core::WorldEntityId::from_u128(17),
                FrameId::from_u128(3),
                StateSourceId::from_u128(13),
                StateFieldId::from_u128(1),
                StateSourceId::from_u128(2)
            ),
            Err(OnnxLandmarkDecodeError::Identity)
        );
        let mut other_model = landmark_decoder(FrameId::from_u128(3));
        other_model.model = ModelId::from_u128(99);
        assert_eq!(
            other_model.decode(landmark_output([0.25, 0.0, 0.9])),
            Err(OnnxLandmarkDecodeError::Model)
        );
        let mut decoder = landmark_decoder(FrameId::from_u128(3));
        decoder.revision = ModelRevision::new(2).expect("revision");
        assert_eq!(
            decoder.decode(landmark_output([0.25, 0.0, 0.9])),
            Err(OnnxLandmarkDecodeError::Model)
        );
        for confidence in [-0.01, 1.01] {
            assert_eq!(
                landmark_decoder(FrameId::from_u128(3))
                    .decode(landmark_output([0.25, 0.0, confidence])),
                Err(OnnxLandmarkDecodeError::Confidence)
            );
        }
        for confidence in [0.0, 1.0] {
            assert!(
                landmark_decoder(FrameId::from_u128(3))
                    .decode(landmark_output([0.25, 0.0, confidence]))
                    .is_ok()
            );
        }
    }

    #[test]
    fn landmark_decoder_refuses_other_valid_input_streams_and_mismatched_tensor_source() {
        let make = |field, source, tensor_source| {
            let binding = StateViewBinding::new(StateViewLineage::new(
                time(10),
                [StateFieldLineage::new(
                    StateFieldId::from_u128(field),
                    StateSourceId::from_u128(source),
                    StateVersion::new(2),
                    time(0),
                    time(50),
                )],
            ))
            .expect("independently valid lineage");
            let descriptor = BulkDataDescriptor::new(
                BulkDataHandle::new(1, 1).expect("handle"),
                BulkDataKind::Tensor,
                BulkDataSchemaRevision::new(1).expect("schema"),
                24,
                BulkDataShape::new(2, [1, 6, 0, 0]).expect("shape"),
                StateSourceId::from_u128(tensor_source),
                time(10),
                time(40),
                StateVersion::new(2),
                BulkDataDigest::from_bytes([7; 32]),
                Some(FrameId::from_u128(3)),
            )
            .expect("independently valid descriptor");
            let reference = kinetra_core::BulkDataTransportReference::new(
                BulkDataNamespace::new(4).expect("namespace"),
                kinetra_core::RuntimeGenerationId::new(5).expect("generation"),
                BulkDataPoolGeneration::new(6).expect("pool"),
                descriptor,
            );
            let payload =
                OnnxStateTensorPayload::new(binding, reference, OnnxTensorElementType::Float32)
                    .expect("payload");
            let request = ModelStateInput::new(
                ModelId::from_u128(14),
                ModelRevision::new(1).expect("revision"),
                InferenceId::from_u128(15),
                ExecutionId::from_u128(16),
                time(10),
                time(30),
                binding,
            )
            .expect("request");
            kinetra_core::BoundModelStateOutput::new(
                BoundModelStateInput::new(request, payload).expect("bound"),
                OnnxStateTensorOutput::new([0.25, 0.0, 0.9]).expect("output"),
                time(11),
            )
            .expect("result")
        };
        let decoder = landmark_decoder(FrameId::from_u128(3));
        for (field, source, tensor_source) in [(99, 2, 2), (1, 99, 99), (1, 2, 99)] {
            assert_eq!(
                decoder.decode(make(field, source, tensor_source)),
                Err(OnnxLandmarkDecodeError::InputStream)
            );
        }
        let accepted = decoder
            .decode(make(1, 2, 2))
            .expect("same configured stream may advance");
        assert_eq!(accepted.output()[0].version(), StateVersion::new(2));
        for (field, source) in [(0, 2), (1, 0)] {
            assert_eq!(
                OnnxPlanarLandmarkDecoder::new(
                    ModelId::from_u128(14),
                    ModelRevision::new(1).expect("revision"),
                    kinetra_core::WorldEntityId::from_u128(17),
                    FrameId::from_u128(3),
                    StateSourceId::from_u128(13),
                    StateFieldId::from_u128(field),
                    StateSourceId::from_u128(source)
                ),
                Err(OnnxLandmarkDecodeError::Identity)
            );
        }
    }

    #[test]
    fn landmark_decoder_cannot_renew_expired_bulk_data_at_completion() {
        for completed in [39, 40, 41] {
            let payload = OnnxStateTensorPayload::new(
                binding(),
                reference(BulkDataShape::new(2, [1, 6, 0, 0]).expect("shape"), 24),
                OnnxTensorElementType::Float32,
            )
            .expect("payload");
            let request = ModelStateInput::new(
                ModelId::from_u128(14),
                ModelRevision::new(1).expect("revision"),
                InferenceId::from_u128(15),
                ExecutionId::from_u128(16),
                time(10),
                time(45),
                binding(),
            )
            .expect("request");
            let bound =
                BoundModelStateInput::new(request, payload).expect("captured original deadline");
            let result = kinetra_core::BoundModelStateOutput::new(
                bound,
                OnnxStateTensorOutput::new([0.25, 0.0, 0.9]).expect("output"),
                time(completed),
            )
            .expect("inside model deadline");
            let decoded = landmark_decoder(FrameId::from_u128(3)).decode(result);
            if completed < 40 {
                assert_eq!(decoded.expect("fresh").output()[0].valid_until(), time(40));
            } else {
                assert_eq!(decoded, Err(OnnxLandmarkDecodeError::Expired));
            }
        }
    }

    #[test]
    fn output_rejects_non_finite_values() {
        assert!(matches!(
            OnnxStateTensorOutput::new([f32::NAN, 0.0, 0.0]),
            Err(failure) if failure.code() == ModelBackendFailureCode::InvalidOutput
        ));
        assert_eq!(
            OnnxStateTensorOutput::new([1.0, 2.0, 3.0])
                .expect("finite output")
                .values()
                .map(f32::to_bits),
            [1.0_f32.to_bits(), 2.0_f32.to_bits(), 3.0_f32.to_bits()]
        );
    }

    #[test]
    fn state_backend_rejects_shape_before_reading_or_native_execution() {
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(
                BulkDataShape::new(2, [1, 2, 0, 0]).expect("shape is valid"),
                8,
            ),
            OnnxTensorElementType::Float32,
        )
        .expect("payload metadata is coherent");
        let mut backend =
            OnnxFixedStateBackend::new(config(), time(0), time(1), Reader { failure: None })
                .expect("backend construction does not load native runtime");
        assert_eq!(
            backend.infer_state(&input(&payload)),
            Err(ModelBackendFailure::new(
                ModelBackendFailureCode::SchemaMismatch
            ))
        );
    }

    #[test]
    fn state_backend_preserves_reader_failure_as_named_backend_error() {
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(
                BulkDataShape::new(2, [1, 6, 0, 0]).expect("shape is valid"),
                24,
            ),
            OnnxTensorElementType::Float32,
        )
        .expect("payload metadata is coherent");
        let expected =
            ModelBackendFailure::new(ModelBackendFailureCode::ExecutionTargetUnavailable);
        let mut backend = OnnxFixedStateBackend::new(
            config(),
            time(0),
            time(1),
            Reader {
                failure: Some(expected),
            },
        )
        .expect("backend construction does not load native runtime");
        assert_eq!(backend.infer_state(&input(&payload)), Err(expected));
    }
}
