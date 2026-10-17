//! Actual native CPU inference on frozen held-out synthetic images.
//! Simulated timestamps and an observed monotonic worker clock are qualified
//! separately; neither establishes physical camera timing.
use kinetra_core::*;
use kinetra_onnx::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    num::NonZeroU16,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

const BACKEND: ModelBackendId = ModelBackendId::from_u128(701);
const TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(702);
const CAMERA: FrameId = FrameId::from_u128(703);
const MAP: FrameId = FrameId::from_u128(704);
const CAMERA_SOURCE: StateSourceId = StateSourceId::from_u128(705);
const CALIBRATION_SOURCE: StateSourceId = StateSourceId::from_u128(706);
const PREPARER: StateSourceId = StateSourceId::from_u128(707);
const IMAGE_FIELD: StateFieldId = StateFieldId::from_u128(708);
const CALIBRATION_FIELD: StateFieldId = StateFieldId::from_u128(709);
const MODEL: ModelId = ModelId::from_u128(710);
const MODEL_SHA: [u8; 32] = [
    0x84, 0x10, 0xd7, 0xcc, 0x98, 0x5a, 0x95, 0xe8, 0xbe, 0xdb, 0xca, 0xac, 0x41, 0xc9, 0xba, 0x78,
    0x6e, 0x3f, 0x11, 0x66, 0x08, 0x05, 0xf0, 0xd6, 0x87, 0x19, 0x18, 0x13, 0x9a, 0x7e, 0x0a, 0xba,
];
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(701).expect("clock"), n)
}
fn resources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/visual_landmark_v1")
}
fn native_library() -> Option<String> {
    let library = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY").ok();
    if library.is_none() {
        eprintln!("native vision test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
    }
    library
}
fn descriptor(digest: [u8; 32], input_bytes: u64) -> ModelDescriptor {
    ModelDescriptor::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        ModelArtifactDigest::from_bytes(digest),
        BACKEND,
        PolicyId::from_u128(711),
        input_bytes,
        16384,
        1,
        ModelLatencyContract::new(std::time::Duration::from_millis(20)).expect("latency"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("thread"),
            16 * 1024 * 1024,
            TARGET,
        )
        .expect("requirements"),
        ModelFallback::new(PolicyId::from_u128(712)),
    )
    .expect("descriptor")
}
fn known() -> OnnxVisionKnownAnswer {
    let image = fs::read(resources().join("validation_00.rgb"))
        .expect("known image")
        .try_into()
        .expect("fixed image length");
    let bytes =
        fs::read(resources().join("known_probabilities.f32le")).expect("known probabilities");
    assert_eq!(bytes.len(), 16384);
    let values = std::array::from_fn(|i| {
        f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("four bytes"))
    });
    OnnxVisionKnownAnswer::new(
        image,
        OnnxVisionProbabilities::new(values).expect("known probabilities"),
        1e-5,
    )
    .expect("known answer")
}
fn config(library: String, artifact: PathBuf, answer: OnnxVisionKnownAnswer) -> OnnxVisionConfig {
    OnnxVisionConfig::new(
        library,
        artifact,
        BACKEND,
        TARGET,
        StateSourceId::from_u128(713),
        answer,
    )
    .expect("config")
}
#[derive(Debug)]
struct Reader {
    image: Vec<u8>,
    tensor: Vec<u8>,
    reads: usize,
}
impl Reader {
    fn image(index: usize) -> Self {
        let image = fs::read(resources().join(format!("validation_{index:02}.rgb")))
            .expect("held-out image");
        assert_eq!(image.len(), 12288);
        let mut tensor = Vec::with_capacity(49152);
        for channel in 0..3 {
            for pixel in 0..4096 {
                tensor.extend_from_slice(
                    &(f32::from(image[pixel * 3 + channel]) / 255.0).to_le_bytes(),
                );
            }
        }
        Self {
            image,
            tensor,
            reads: 0,
        }
    }
}
impl OnnxVisionReader for Reader {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        self.reads += 1;
        reference
            .validate_at(
                BulkDataNamespace::new(701).expect("namespace"),
                RuntimeGenerationId::new(702).expect("generation"),
                BulkDataPoolGeneration::new(703).expect("pool"),
                time(21),
            )
            .map_err(|_| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?;
        destination.copy_from_slice(if reference.descriptor().kind() == BulkDataKind::Image {
            &self.image
        } else {
            &self.tensor
        });
        Ok(destination.len())
    }
}
fn reference(
    bytes: &[u8],
    kind: BulkDataKind,
    version: StateVersion,
) -> BulkDataTransportReference {
    reference_at(
        bytes,
        kind,
        version,
        time(10),
        if kind == BulkDataKind::Image {
            time(100)
        } else {
            time(80)
        },
    )
}
fn reference_at(
    bytes: &[u8],
    kind: BulkDataKind,
    version: StateVersion,
    observed: Timestamp,
    end: Timestamp,
) -> BulkDataTransportReference {
    let (slot, shape, rank, source) = if kind == BulkDataKind::Image {
        (0, [64, 64, 3, 0], 3, CAMERA_SOURCE)
    } else {
        (1, [1, 3, 64, 64], 4, PREPARER)
    };
    BulkDataTransportReference::new(
        BulkDataNamespace::new(701).expect("namespace"),
        RuntimeGenerationId::new(702).expect("generation"),
        BulkDataPoolGeneration::new(703).expect("pool"),
        BulkDataDescriptor::new(
            BulkDataHandle::new(slot, 1).expect("slot"),
            kind,
            BulkDataSchemaRevision::new(1).expect("schema"),
            u64::try_from(bytes.len()).expect("bounded length"),
            BulkDataShape::new(rank, shape).expect("shape"),
            source,
            observed,
            end,
            version,
            BulkDataDigest::from_bytes(Sha256::digest(bytes).into()),
            Some(CAMERA),
        )
        .expect("descriptor"),
    )
}
fn geometry() -> ImageRectification {
    ImageRectification::IdealPinhole {
        configuration: BulkDataDigest::from_bytes([70; 32]),
    }
}
fn calibration_at(observed: Timestamp, valid_until: Timestamp) -> PlanarImageCalibration {
    PlanarImageCalibration::new(PlanarImageCalibrationSpec {
        id: PlanarCalibrationId::new(714).expect("calibration id"),
        source: CALIBRATION_SOURCE,
        version: StateVersion::new(1),
        observed_at: observed,
        valid_until,
        camera_frame: CAMERA,
        target_frame: MAP,
        width: 64,
        height: 64,
        rectification: geometry(),
        region: CalibratedImageRegion::new(
            ImagePixel::new(1.0, 1.0).expect("min"),
            ImagePixel::new(62.0, 62.0).expect("max"),
        )
        .expect("region"),
        pixel_to_plane: [0.01, 0.0, -0.15, 0.0, 0.01, -0.35, 0.0, 0.0, 1.0],
    })
    .expect("calibration")
}
fn bind_at(
    preparation: &VisionPreparationEvidence,
    calibration: &PlanarImageCalibration,
    requested: Timestamp,
    deadline: Timestamp,
    model: ModelId,
) -> BoundModelStateInput<OnnxVisionPayload, 2> {
    let image = preparation.image().reference().descriptor();
    let spec = calibration.spec();
    let binding = StateViewBinding::new(StateViewLineage::new(
        requested,
        [
            StateFieldLineage::new(
                IMAGE_FIELD,
                CAMERA_SOURCE,
                image.state_version(),
                image.observed_at(),
                image.valid_until(),
            ),
            StateFieldLineage::new(
                CALIBRATION_FIELD,
                CALIBRATION_SOURCE,
                spec.version,
                spec.observed_at,
                spec.valid_until,
            ),
        ],
    ))
    .expect("two-role binding");
    let roles = VisionInputRoles::new(
        IMAGE_FIELD,
        CALIBRATION_FIELD,
        CAMERA_SOURCE,
        CALIBRATION_SOURCE,
        PREPARER,
    )
    .expect("roles");
    let payload =
        OnnxVisionPayload::new(binding, *preparation, *calibration, roles).expect("payload");
    BoundModelStateInput::new(
        ModelStateInput::new(
            model,
            ModelRevision::new(1).expect("revision"),
            InferenceId::from_u128(715),
            ExecutionId::from_u128(716),
            requested,
            deadline,
            binding,
        )
        .expect("envelope"),
        payload,
    )
    .expect("bound input")
}
fn input(
    reader: &Reader,
    version: u64,
    model: ModelId,
) -> BoundModelStateInput<OnnxVisionPayload, 2> {
    let version = StateVersion::new(version);
    let image = LandmarkImage::new(
        reference(&reader.image, BulkDataKind::Image, version),
        geometry(),
    )
    .expect("image");
    let preparation = VisionPreparationEvidence::new(
        image,
        reference(&reader.tensor, BulkDataKind::Tensor, version),
        time(15),
    )
    .expect("preparation");
    bind_at(
        &preparation,
        &calibration_at(time(1), time(90)),
        time(20),
        time(85),
        model,
    )
}
fn loaded(library: String) -> OnnxVisionBackend<Reader> {
    let mut backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), known()),
        Reader::image(0),
        time(0),
        time(1),
    )
    .expect("unloaded");
    backend
        .load(descriptor(MODEL_SHA, 49152))
        .expect("native image load");
    let evidence = backend
        .validate(descriptor(MODEL_SHA, 49152), time(3), time(70))
        .expect("native full known-image validation");
    assert!(evidence.matches_descriptor(descriptor(MODEL_SHA, 49152)));
    backend
}

#[test]
fn native_classifier_matches_all_frozen_held_out_image_masks() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let started = Instant::now();
    for index in 0..32 {
        *backend.reader_mut() = Reader::image(index);
        let request = input(
            backend.reader(),
            u64::try_from(index + 1).expect("version"),
            MODEL,
        );
        let output = if index == 0 {
            backend.infer_state(&request)
        } else {
            backend.infer_at(&request, time(21))
        }
        .expect("actual native image inference");
        let mask = fs::read(resources().join(format!("validation_{index:02}.mask")))
            .expect("held-out ground truth");
        assert_eq!(mask.len(), 4096);
        for (pixel, (probability, label)) in output.values().iter().zip(mask).enumerate() {
            assert_eq!(
                *probability >= 0.8,
                label == 1,
                "image={index} pixel={pixel}"
            );
        }
        assert_eq!(backend.reader().reads, 2);
    }
    eprintln!(
        "native_vision held_out_images=32 pixels=131072 masks_match=true elapsed_us={}",
        started.elapsed().as_micros()
    );
    backend.unload().expect("native unload");
}

fn decoder_for(payload: &OnnxVisionPayload) -> OnnxVisionLandmarkDecoder {
    OnnxVisionLandmarkDecoder::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        WorldEntityId::from_u128(717),
        StateSourceId::from_u128(718),
        payload.roles(),
        payload.calibration(),
    )
    .expect("trusted decoder")
}

#[test]
fn native_detections_project_only_single_complete_markers_with_original_lineage() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let mut accepted = 0;
    for index in 0..32 {
        *backend.reader_mut() = Reader::image(index);
        let request = input(
            backend.reader(),
            u64::try_from(index + 1).expect("version"),
            MODEL,
        );
        let probabilities = backend
            .infer_at(&request, time(21))
            .expect("native segmentation");
        let mut decoder = decoder_for(request.payload());
        let result = BoundModelStateOutput::new(request.clone(), probabilities, time(23))
            .expect("bound native result");
        let projection = decoder.decode(result, time(25));
        let expected = match index % 4 {
            0 if index != 0 => Some(OnnxVisionDecodeError::NoCandidate),
            2 => Some(OnnxVisionDecodeError::MultipleCandidates),
            3 => Some(OnnxVisionDecodeError::BorderTruncated),
            _ => None,
        };
        if let Some(error) = expected {
            assert_eq!(projection.expect_err("negative image rejected"), error);
        } else {
            let projection = projection.expect("single complete marker");
            accepted += 1;
            assert_eq!(projection.input(), &request);
            assert_eq!(projection.completed_at(), time(23));
            assert_eq!(projection.output().processed_at(), time(25));
            let record = projection.output().record();
            assert_eq!(
                record.version(),
                StateVersion::new(u64::try_from(index + 1).expect("version"))
            );
            assert_eq!(record.observed_at(), time(10));
            assert_eq!(record.valid_until(), time(80));
            assert_eq!(record.source(), StateSourceId::from_u128(718));
            if index == 0 {
                assert_eq!(
                    projection.output().detection().centroid(),
                    ImagePixel::new(40.0, 35.0).expect("center")
                );
                let WorldEntityGeometry::Point { pose } = record.geometry() else {
                    panic!("point record required")
                };
                assert_eq!(pose.frame(), MAP);
                assert!((pose.x_meters() - 0.25).abs() < 1e-12);
                assert!(pose.y_meters().abs() < 1e-12);
            }
        }
    }
    assert_eq!(accepted, 9);
    backend.unload().expect("unload");
}

#[test]
fn native_decode_rejects_stale_time_and_trusted_interpretation_substitution() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let request = input(backend.reader(), 1, MODEL);
    let probabilities = backend
        .infer_at(&request, time(21))
        .expect("native segmentation");
    let result =
        BoundModelStateOutput::new(request.clone(), probabilities, time(23)).expect("bound");
    let mut decoder = decoder_for(request.payload());
    assert_eq!(
        decoder
            .decode(result.clone(), time(22))
            .expect_err("rewind"),
        OnnxVisionDecodeError::Time
    );
    assert_eq!(
        decoder
            .decode(result.clone(), time(90))
            .expect_err("expired calibration"),
        OnnxVisionDecodeError::InputExpired
    );
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(702).expect("clock"), 25);
    assert_eq!(
        decoder
            .decode(result.clone(), foreign)
            .expect_err("wrong clock"),
        OnnxVisionDecodeError::Time
    );
    let mut changed = request.payload().calibration().spec();
    changed.version = StateVersion::new(2);
    let mut changed_decoder = OnnxVisionLandmarkDecoder::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        WorldEntityId::from_u128(717),
        StateSourceId::from_u128(718),
        request.payload().roles(),
        PlanarImageCalibration::new(changed).expect("changed calibration"),
    )
    .expect("decoder");
    assert_eq!(
        changed_decoder
            .decode(result.clone(), time(25))
            .expect_err("calibration change"),
        OnnxVisionDecodeError::Calibration
    );
    let mut wrong_model = OnnxVisionLandmarkDecoder::new(
        ModelId::from_u128(719),
        ModelRevision::new(1).expect("revision"),
        WorldEntityId::from_u128(717),
        StateSourceId::from_u128(718),
        request.payload().roles(),
        request.payload().calibration(),
    )
    .expect("decoder");
    assert_eq!(
        wrong_model
            .decode(result.clone(), time(25))
            .expect_err("model substitution"),
        OnnxVisionDecodeError::Model
    );
    assert!(decoder.decode(result, time(25)).is_ok());
    backend.unload().expect("unload");
}

#[test]
fn native_projection_rejects_changed_roles_and_partially_uncalibrated_component() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let request = input(backend.reader(), 1, MODEL);
    let probabilities = backend
        .infer_at(&request, time(21))
        .expect("actual native map");
    let result = BoundModelStateOutput::new(request.clone(), probabilities.clone(), time(23))
        .expect("bound");
    let roles = VisionInputRoles::new(
        IMAGE_FIELD,
        CALIBRATION_FIELD,
        CAMERA_SOURCE,
        CALIBRATION_SOURCE,
        StateSourceId::from_u128(720),
    )
    .expect("changed roles");
    let mut changed_roles = OnnxVisionLandmarkDecoder::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        WorldEntityId::from_u128(717),
        StateSourceId::from_u128(718),
        roles,
        request.payload().calibration(),
    )
    .expect("decoder");
    assert_eq!(
        changed_roles
            .decode(result, time(25))
            .expect_err("producer change"),
        OnnxVisionDecodeError::Roles
    );
    let mut spec = request.payload().calibration().spec();
    spec.region = CalibratedImageRegion::new(
        ImagePixel::new(39.0, 34.0).expect("min"),
        ImagePixel::new(41.0, 36.0).expect("max"),
    )
    .expect("restricted region containing centroid");
    let restricted = PlanarImageCalibration::new(spec).expect("calibration");
    let request = bind_at(
        &request.payload().preparation(),
        &restricted,
        time(20),
        time(85),
        MODEL,
    );
    let mut decoder = decoder_for(request.payload());
    let result = BoundModelStateOutput::new(request, probabilities, time(23)).expect("bound");
    assert_eq!(
        decoder
            .decode(result, time(25))
            .expect_err("bounds outside calibrated region"),
        OnnxVisionDecodeError::Contract(VisionContractError::OutsideCalibration)
    );
    for (model, entity, producer) in [
        (
            ModelId::from_u128(0),
            WorldEntityId::from_u128(717),
            StateSourceId::from_u128(718),
        ),
        (
            MODEL,
            WorldEntityId::from_u128(0),
            StateSourceId::from_u128(718),
        ),
        (
            MODEL,
            WorldEntityId::from_u128(717),
            StateSourceId::from_u128(0),
        ),
    ] {
        assert!(matches!(
            OnnxVisionLandmarkDecoder::new(
                model,
                ModelRevision::new(1).expect("revision"),
                entity,
                producer,
                roles,
                restricted
            ),
            Err(OnnxVisionDecodeError::Identity)
        ));
    }
    backend.unload().expect("unload");
}

#[test]
fn native_cancellation_latches_and_old_handle_cannot_cancel_new_load_generation() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let request = input(backend.reader(), 1, MODEL);
    let old = backend.cancellation_handle().expect("native cancellation");
    old.cancel().expect("native terminate");
    assert_eq!(
        backend
            .infer_at(&request, time(21))
            .expect_err("latched cancellation")
            .code(),
        ModelBackendFailureCode::Cancellation
    );
    assert_eq!(backend.reader().reads, 0);
    backend.unload().expect("unload");
    backend.unload().expect("idempotent cleanup");
    assert!(backend.cancellation_handle().is_none());
    backend
        .load(descriptor(MODEL_SHA, 49152))
        .expect("fresh load");
    backend
        .validate(descriptor(MODEL_SHA, 49152), time(4), time(70))
        .expect("fresh validation");
    old.cancel().expect("old native handle termination");
    backend
        .infer_at(&request, time(21))
        .expect("old handle does not cancel new session");
    assert_eq!(backend.health().generation(), 1);
    assert_eq!(backend.health().version(), StateVersion::new(2));
    backend.unload().expect("final unload");
}

#[test]
fn native_rejects_expiry_model_substitution_and_changed_image_before_execution() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let motion_state = StateSnapshot::new(
        PlanarPose::new(MAP, 0.0, 0.0, 0.0).expect("pose"),
        StateVersion::new(1),
        CAMERA_SOURCE,
        time(10),
        time(80),
    )
    .expect("state");
    let motion = MotionModelInput::new(
        InferenceId::from_u128(999),
        descriptor(MODEL_SHA, 49152),
        ExecutionId::from_u128(716),
        IntentId::from_u128(717),
        MotionIntent::Stop,
        &motion_state,
        time(20),
        time(70),
    )
    .expect("typed motion input");
    assert_eq!(
        backend
            .infer(&motion)
            .expect_err("visual model cannot emit motion action")
            .code(),
        ModelBackendFailureCode::SchemaMismatch
    );
    assert_eq!(backend.reader().reads, 0);
    let wrong = input(backend.reader(), 1, ModelId::from_u128(999));
    assert!(backend.infer_at(&wrong, time(21)).is_err());
    assert_eq!(backend.reader().reads, 0);
    let valid = input(backend.reader(), 1, MODEL);
    // Health, input tensor and request deadlines are all exclusive.
    for at in [time(70), time(80), time(85), time(19)] {
        assert!(backend.infer_at(&valid, at).is_err());
        assert_eq!(backend.reader().reads, 0);
    }
    backend.reader_mut().image[0] ^= 1;
    assert!(backend.infer_at(&valid, time(21)).is_err());
    assert_eq!(backend.reader().reads, 1);
    backend.unload().expect("unload");
}

#[test]
fn native_load_rejects_correctly_hashed_wrong_shapes_and_types_and_bad_digest() {
    let Some(library) = native_library() else {
        return;
    };
    for name in ["reject_float64.onnx", "reject_input_shape.onnx"] {
        let path = resources().join(name);
        let digest = Sha256::digest(fs::read(&path).expect("negative schema artifact")).into();
        let mut backend = OnnxVisionBackend::new(
            config(library.clone(), path, known()),
            Reader::image(0),
            time(0),
            time(1),
        )
        .expect("backend");
        assert_eq!(
            backend
                .load(descriptor(digest, 49152))
                .expect_err("wrong actual native schema")
                .code(),
            ModelBackendFailureCode::SchemaMismatch
        );
        assert!(backend.cancellation_handle().is_none());
        assert_eq!(backend.reader().reads, 0);
        backend.unload().expect("cleanup after rejected load");
    }
    let mut backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), known()),
        Reader::image(0),
        time(0),
        time(1),
    )
    .expect("backend");
    let mut altered = MODEL_SHA;
    altered[0] ^= 1;
    assert_eq!(
        backend
            .load(descriptor(altered, 49152))
            .expect_err("digest mismatch")
            .code(),
        ModelBackendFailureCode::ArtifactDigestMismatch
    );
    assert_eq!(
        backend
            .load(descriptor(MODEL_SHA, 49151))
            .expect_err("insufficient input bound")
            .code(),
        ModelBackendFailureCode::SchemaMismatch
    );
    assert!(backend.cancellation_handle().is_none());
    backend.unload().expect("cleanup");
}

#[test]
fn native_known_answer_and_readiness_gate_are_required_before_bulk_reads() {
    let Some(library) = native_library() else {
        return;
    };
    let wrong = OnnxVisionKnownAnswer::new(
        fs::read(resources().join("validation_00.rgb"))
            .expect("known image")
            .try_into()
            .expect("image length"),
        OnnxVisionProbabilities::new([0.0; 4096]).expect("finite wrong answer"),
        1e-5,
    )
    .expect("answer");
    let mut backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), wrong),
        Reader::image(0),
        time(0),
        time(1),
    )
    .expect("backend");
    backend
        .load(descriptor(MODEL_SHA, 49152))
        .expect("native load");
    let request = input(backend.reader(), 1, MODEL);
    assert!(backend.infer_at(&request, time(21)).is_err());
    assert_eq!(backend.reader().reads, 0);
    assert_eq!(
        backend
            .validate(descriptor(MODEL_SHA, 49152), time(3), time(70))
            .expect_err("wrong full known image output")
            .code(),
        ModelBackendFailureCode::KnownAnswerMismatch
    );
    assert!(backend.infer_at(&request, time(21)).is_err());
    assert_eq!(backend.reader().reads, 0);
    backend.unload().expect("failed validation cleanup");
}

fn observed_now(origin: Instant) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(701).expect("observed clock"),
        u64::try_from(origin.elapsed().as_nanos()).expect("finite test duration"),
    )
}
struct ObservedReader {
    data: Reader,
    origin: Instant,
    reads: Arc<AtomicUsize>,
}
impl OnnxVisionReader for ObservedReader {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        let at = Timestamp::from_nanos(
            ClockDomain::monotonic(701).expect("clock"),
            u64::try_from(self.origin.elapsed().as_nanos()).expect("test duration"),
        );
        reference
            .validate_at(
                BulkDataNamespace::new(701).expect("namespace"),
                RuntimeGenerationId::new(702).expect("generation"),
                BulkDataPoolGeneration::new(703).expect("pool"),
                at,
            )
            .map_err(|_| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?;
        self.reads.fetch_add(1, Ordering::Relaxed);
        destination.copy_from_slice(if reference.descriptor().kind() == BulkDataKind::Image {
            &self.data.image
        } else {
            &self.data.tensor
        });
        Ok(destination.len())
    }
}

#[test]
fn native_managed_runner_uses_observed_entry_completion_and_deadline_before_reads() {
    use kinetra_runtime::{HeterogeneousModelRunError, MotionInferenceRunner};
    use std::time::Duration;
    let Some(library) = native_library() else {
        return;
    };
    let origin = Instant::now();
    let clock = || observed_now(origin);
    let data = Reader::image(0);
    // This is observed loading of frozen synthetic data, not a physical camera.
    let acquired = clock();
    let valid_until = acquired
        .checked_add(Duration::from_secs(10))
        .expect("data validity");
    let image = LandmarkImage::new(
        reference_at(
            &data.image,
            BulkDataKind::Image,
            StateVersion::new(1),
            acquired,
            valid_until,
        ),
        geometry(),
    )
    .expect("image");
    let tensor = reference_at(
        &data.tensor,
        BulkDataKind::Tensor,
        StateVersion::new(1),
        acquired,
        valid_until,
    );
    let preparation =
        VisionPreparationEvidence::new(image, tensor, clock()).expect("observed preparation");
    let calibration = calibration_at(acquired, valid_until);
    let reads = Arc::new(AtomicUsize::new(0));
    let backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), known()),
        ObservedReader {
            data,
            origin,
            reads: Arc::clone(&reads),
        },
        clock(),
        valid_until,
    )
    .expect("backend");
    let mut runner = MotionInferenceRunner::<_, 2>::new(descriptor(MODEL_SHA, 49152), backend)
        .expect("managed runner");
    let loaded = runner
        .load_and_validate_observed(valid_until, clock)
        .expect("observed native load");
    let requested = clock();
    let deadline = requested
        .checked_add(Duration::from_millis(20))
        .expect("configured deadline");
    let request = bind_at(&preparation, &calibration, requested, deadline, MODEL);
    let output = runner
        .run_state_observed(request.clone(), &ModelResourceLeaseSet::default(), clock)
        .expect("actual observed native run");
    assert_eq!(output.input(), &request);
    assert_eq!(reads.load(Ordering::Relaxed), 2);
    assert!(
        output
            .completed_at()
            .checked_duration_since(requested)
            .is_ok()
    );
    assert!(
        clock()
            .checked_duration_since(output.completed_at())
            .is_ok()
    );
    assert!(output.completed_at().as_nanos() < deadline.as_nanos());
    assert!(requested.checked_duration_since(loaded.ready_at()).is_ok());
    verify_observed_projection(&output, clock(), acquired, valid_until);
    let remaining = deadline.checked_duration_since(clock()).unwrap_or_default();
    std::thread::sleep(remaining + Duration::from_millis(1));
    assert!(matches!(
        runner.run_state_observed(request, &ModelResourceLeaseSet::default(), clock),
        Err(HeterogeneousModelRunError::DeadlineMissed)
    ));
    assert_eq!(reads.load(Ordering::Relaxed), 2);
    eprintln!(
        "native_vision observed_clock=true late_request=DeadlineMissed late_bulk_reads=0 completion_ns={}",
        output
            .completed_at()
            .checked_duration_since(requested)
            .expect("observed latency")
            .as_nanos()
    );
    runner
        .unload_observed(clock)
        .expect("observed native unload");
}

fn verify_observed_projection(
    output: &BoundModelStateOutput<OnnxVisionPayload, OnnxVisionProbabilities, 2>,
    at: Timestamp,
    acquired: Timestamp,
    valid_until: Timestamp,
) {
    let mask = fs::read(resources().join("validation_00.mask")).expect("frozen labels");
    assert!(
        output
            .output()
            .values()
            .iter()
            .zip(mask)
            .all(|(probability, label)| (*probability >= 0.8) == (label == 1))
    );
    let mut decoder = decoder_for(output.input().payload());
    let projection = decoder
        .decode(output.clone(), at)
        .expect("observed worker projection");
    assert_eq!(projection.input(), output.input());
    assert_eq!(projection.completed_at(), output.completed_at());
    assert_eq!(projection.output().record().observed_at(), acquired);
    assert_eq!(projection.output().record().valid_until(), valid_until);
}

fn visual_profile(payload: &OnnxVisionPayload) -> VisualPublicationProfile {
    VisualPublicationProfile {
        model: descriptor(MODEL_SHA, 49152),
        entity: WorldEntityId::from_u128(717),
        producer: StateSourceId::from_u128(718),
        fields: [IMAGE_FIELD, CALIBRATION_FIELD],
        camera_source: CAMERA_SOURCE,
        preparer_source: PREPARER,
        calibration: payload.calibration(),
    }
}

#[test]
fn native_visual_result_publishes_atomic_full_frame_and_replays_trusted_projection() {
    use kinetra_runtime::{
        BoundedEventRecorder, CausalReplay, EventBufferCapacity, WorldEntityCatalog,
    };
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let request = input(backend.reader(), 1, MODEL);
    let profile = visual_profile(request.payload());
    let native = backend
        .infer_at(&request, time(21))
        .expect("actual native segmentation");
    let result = decoder_for(request.payload())
        .decode(
            BoundModelStateOutput::new(request, native, time(23)).expect("bound result"),
            time(25),
        )
        .expect("projection");
    let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
    let mut recorder = BoundedEventRecorder::new(
        EpisodeId::from_u128(721),
        EventBufferCapacity::new(3).expect("capacity"),
    );
    let witness = catalog
        .publish_visual_frame_with_full_recording(
            &result,
            &profile,
            [
                EventId::from_u128(722),
                EventId::from_u128(723),
                EventId::from_u128(724),
            ],
            &mut recorder,
            time(30),
        )
        .expect("atomic visual publication");
    assert_eq!(catalog.get(profile.entity), Some(result.output().record()));
    assert_eq!(
        witness.input().execution_id(),
        result.input().input().execution_id()
    );
    assert_eq!(witness.projection(), *result.output());
    let events: Vec<_> = recorder.events().copied().collect();
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[0].kind(),
        ExecutionEventKind::WorldVisualPublicationBound
    );
    assert_eq!(events[1].kind(), ExecutionEventKind::WorldFrameEntity);
    assert_eq!(events[2].kind(), ExecutionEventKind::WorldFrameCommitted);
    let replay = CausalReplay::replay_visual_world_catalog::<2>(&events, recorder.loss(), &profile)
        .expect("trusted visual replay");
    assert_eq!(
        replay.catalog().get(profile.entity),
        catalog.get(profile.entity)
    );
    assert_eq!(replay.frames_committed(), 1);
    for length in [1, 2] {
        assert!(
            CausalReplay::replay_visual_world_catalog::<2>(&events[..length], None, &profile)
                .is_err()
        );
    }
    let mut changed = profile;
    changed.preparer_source = StateSourceId::from_u128(725);
    assert!(CausalReplay::replay_visual_world_catalog::<2>(&events, None, &changed).is_err());
    assert!(CausalReplay::replay_visual_world_catalog::<2>(&events[1..], None, &profile).is_err());
    verify_missing_visual_witness(&events, &profile);
    backend.unload().expect("unload");
}

#[test]
fn native_visual_publication_failures_preserve_catalog_journal_and_loss_counters() {
    use kinetra_runtime::{BoundedEventRecorder, EventBufferCapacity, WorldEntityCatalog};
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library);
    let request = input(backend.reader(), 1, MODEL);
    let profile = visual_profile(request.payload());
    let native = backend.infer_at(&request, time(21)).expect("native result");
    let result = decoder_for(request.payload())
        .decode(
            BoundModelStateOutput::new(request, native, time(23)).expect("bound"),
            time(25),
        )
        .expect("projection");
    let ids = [
        EventId::from_u128(726),
        EventId::from_u128(727),
        EventId::from_u128(728),
    ];
    for case in 0..7 {
        let mut catalog = WorldEntityCatalog::<2>::new().expect("catalog");
        let capacity = if case == 0 { 2 } else { 3 };
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(721),
            EventBufferCapacity::new(capacity).expect("capacity"),
        );
        let mut config = profile;
        let mut event_ids = ids;
        let mut published = time(30);
        match case {
            1 => config.producer = StateSourceId::from_u128(729),
            2 => config.preparer_source = StateSourceId::from_u128(729),
            3 => config.fields.swap(0, 1),
            4 => event_ids[1] = event_ids[0],
            5 => published = time(80),
            6 => published = time(24),
            _ => {}
        }
        let sequence = recorder.next_sequence();
        assert!(
            catalog
                .publish_visual_frame_with_full_recording(
                    &result,
                    &config,
                    event_ids,
                    &mut recorder,
                    published
                )
                .is_err()
        );
        assert!(catalog.is_empty());
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(0));
        assert_eq!(recorder.next_sequence(), sequence);
        assert_eq!(recorder.events().count(), 0);
        assert!(recorder.loss().is_none());
    }
    backend.unload().expect("unload");
}

fn verify_missing_visual_witness(events: &[ExecutionEvent], profile: &VisualPublicationProfile) {
    use kinetra_runtime::{CausalReplay, VisualWorldReplayError};
    let frames: Vec<_> = events[1..]
        .iter()
        .enumerate()
        .map(|(index, event)| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                EventSequence::new(u64::try_from(index).expect("sequence")),
                event.recorded_at(),
                event.payload(),
            )
            .expect("structural frame event")
        })
        .collect();
    assert!(CausalReplay::replay_world_catalog::<2, _>(frames.iter(), None).is_ok());
    assert!(matches!(
        CausalReplay::replay_visual_world_catalog::<2>(&frames, None, profile),
        Err(VisualWorldReplayError::MissingVisualEvidence)
    ));
}

#[test]
fn native_raw_files_close_reopen_and_rerun_with_original_metadata() {
    let Some(library) = native_library() else {
        return;
    };
    let mut backend = loaded(library.clone());
    let request = input(backend.reader(), 1, MODEL);
    let expected = backend
        .infer_at(&request, time(21))
        .expect("original native inference");
    let recording = OnnxVisionRecording::capture(&request, backend.reader_mut(), time(21))
        .expect("checked capture");
    let prefix = std::env::temp_dir().join(format!(
        "kinetra-visual-raw-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("file nonce clock")
            .as_nanos()
    ));
    let image_path = prefix.with_extension("rgb");
    let tensor_path = prefix.with_extension("f32");
    let create = |path: &PathBuf| {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("owned new raw file")
    };
    {
        let (mut image, mut tensor) = (create(&image_path), create(&tensor_path));
        recording
            .write_to(&mut image, &mut tensor)
            .expect("raw save");
        image.sync_all().expect("image sync");
        tensor.sync_all().expect("tensor sync");
    }
    backend.unload().expect("original unload");
    drop(backend);
    drop(recording);
    let replay = OnnxVisionRecording::read_from(
        &request,
        time(21),
        &mut fs::File::open(&image_path).expect("reopen image"),
        &mut fs::File::open(&tensor_path).expect("reopen tensor"),
    )
    .expect("verify reopened raw bytes");
    assert_eq!(replay.request(), &request);
    assert_eq!(replay.captured_at(), time(21));
    let replay_request = replay.request().clone();
    let mut replay_backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), known()),
        replay,
        time(0),
        time(1),
    )
    .expect("new offline backend");
    replay_backend
        .load(descriptor(MODEL_SHA, 49152))
        .expect("reload frozen model");
    replay_backend
        .validate(descriptor(MODEL_SHA, 49152), time(3), time(70))
        .expect("independent known-image validation");
    let actual = replay_backend
        .infer_at(&replay_request, time(21))
        .expect("native rerun from reopened files");
    assert_eq!(actual, expected);
    assert_eq!(actual.values().len(), 4096);
    assert!(replay_backend.infer_at(&replay_request, time(90)).is_err());
    replay_backend.unload().expect("offline unload");
    drop(replay_backend);
    let mut changed = fs::read(&image_path).expect("own image bytes");
    changed[0] ^= 1;
    fs::write(&image_path, changed).expect("corrupt own image fixture");
    let rejected = OnnxVisionRecording::read_from(
        &request,
        time(21),
        &mut fs::File::open(&image_path).expect("image"),
        &mut fs::File::open(&tensor_path).expect("tensor"),
    );
    fs::remove_file(&image_path).expect("remove owned image");
    fs::remove_file(&tensor_path).expect("remove owned tensor");
    assert!(matches!(
        rejected,
        Err(OnnxVisionRecordingError::Payload(
            OnnxVisionPayloadError::DigestMismatch
        ))
    ));
    eprintln!(
        "native_visual_raw_files=true saved_closed_reopened=true rerun_pixels=4096 original_metadata=true corruption_rejected=true stale_rejected=true"
    );
}

fn capture_spec() -> OnnxVisionCaptureSpec {
    OnnxVisionCaptureSpec {
        namespace: BulkDataNamespace::new(801).expect("namespace"),
        generation: RuntimeGenerationId::new(802).expect("runtime generation"),
        pool: BulkDataPoolGeneration::new(803).expect("buffer generation"),
        handles: [
            BulkDataHandle::new(0, 1).expect("image slot"),
            BulkDataHandle::new(1, 1).expect("tensor slot"),
        ],
        version: StateVersion::new(1),
        roles: VisionInputRoles::new(
            IMAGE_FIELD,
            CALIBRATION_FIELD,
            CAMERA_SOURCE,
            CALIBRATION_SOURCE,
            PREPARER,
        )
        .expect("roles"),
        calibration: calibration_at(time(1), time(100)),
        validity: std::time::Duration::from_nanos(50),
    }
}
#[test]
fn captured_frame_preserves_acquisition_normalization_and_original_expiry() {
    let mut step = 0;
    let mut frame = OnnxVisionCapturedFrame::capture(
        &mut fs::File::open(resources().join("validation_00.rgb")).expect("file"),
        capture_spec(),
        || {
            step += 1;
            time(step * 10)
        },
    )
    .expect("bounded complete acquisition");
    let prep = frame.preparation();
    assert_eq!(
        prep.image().reference().descriptor().observed_at(),
        time(10)
    );
    assert_eq!(prep.prepared_at(), time(20));
    assert_eq!(prep.tensor().descriptor().observed_at(), time(10));
    assert_eq!(prep.tensor().descriptor().valid_until(), time(60));
    let request = frame
        .bind_request(
            MODEL,
            ModelRevision::new(1).expect("revision"),
            InferenceId::from_u128(804),
            ExecutionId::from_u128(805),
            time(25),
            time(45),
        )
        .expect("original binding");
    assert_eq!(request.payload().preparation(), prep);
    let mut image = vec![0; 12288];
    let mut tensor = vec![0; 49152];
    request
        .payload()
        .read_prepared_into(&mut frame, time(25), &mut image, &mut tensor)
        .expect("complete digest and fixed preprocessing");
    assert_eq!(
        image,
        fs::read(resources().join("validation_00.rgb")).expect("original file")
    );
    assert!(
        frame
            .bind_request(
                MODEL,
                ModelRevision::new(1).expect("revision"),
                InferenceId::from_u128(806),
                ExecutionId::from_u128(805),
                time(60),
                time(70)
            )
            .is_err()
    );
}
#[test]
fn captured_frame_rejects_config_before_read_and_preserves_stream_errors() {
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("original acquisition failure"))
        }
    }
    let mut spec = capture_spec();
    spec.handles[1] = spec.handles[0];
    assert!(matches!(
        OnnxVisionCapturedFrame::capture(&mut Broken, spec, || panic!(
            "invalid configuration must precede clock"
        )),
        Err(OnnxVisionCaptureError::Configuration)
    ));
    let error = OnnxVisionCapturedFrame::capture(&mut Broken, capture_spec(), || time(10))
        .err()
        .expect("original IO");
    assert_eq!(
        std::error::Error::source(&error)
            .expect("source")
            .to_string(),
        "original acquisition failure"
    );
    for size in [0, 12287] {
        assert!(matches!(
            OnnxVisionCapturedFrame::capture(&mut vec![0; size].as_slice(), capture_spec(), || {
                time(10)
            }),
            Err(OnnxVisionCaptureError::Io(_))
        ));
    }
    assert!(matches!(
        OnnxVisionCapturedFrame::capture(&mut vec![0; 12289].as_slice(), capture_spec(), || time(
            10
        )),
        Err(OnnxVisionCaptureError::TrailingData)
    ));
}
#[test]
fn captured_frame_rejects_preparation_regression_expiry_and_foreign_handles() {
    for prepared in [5, 60] {
        let mut calls = 0;
        assert!(
            OnnxVisionCapturedFrame::capture(
                &mut vec![0; 12288].as_slice(),
                capture_spec(),
                || {
                    calls += 1;
                    time(if calls == 1 { 10 } else { prepared })
                }
            )
            .is_err()
        );
    }
    let mut frame =
        OnnxVisionCapturedFrame::capture(&mut vec![0; 12288].as_slice(), capture_spec(), || {
            time(10)
        })
        .expect("valid frame");
    let original = frame.preparation().image().reference();
    let foreign = BulkDataTransportReference::new(
        BulkDataNamespace::new(899).expect("foreign namespace"),
        original.runtime_generation(),
        original.pool_generation(),
        original.descriptor(),
    );
    let mut bytes = vec![0xff; 12288];
    assert!(frame.read_into(foreign, &mut bytes).is_err());
    assert!(bytes.iter().all(|b| *b == 0xff));
    assert!(frame.read_into(original, &mut bytes[..12287]).is_err());
}
#[test]
fn captured_frame_reader_never_renews_source_time_or_expiry() {
    let now = std::rc::Rc::new(std::cell::Cell::new(10));
    let sampled = std::rc::Rc::clone(&now);
    let mut expired = capture_spec();
    expired.calibration = calibration_at(time(1), time(10));
    assert!(matches!(
        OnnxVisionCapturedFrame::capture(&mut vec![0; 12288].as_slice(), expired, || time(10)),
        Err(OnnxVisionCaptureError::CalibrationExpired)
    ));
    let mut frame = OnnxVisionCapturedFrame::capture(
        &mut vec![0; 12288].as_slice(),
        capture_spec(),
        move || time(sampled.get()),
    )
    .expect("frame");
    let prep = frame.preparation();
    let mut bytes = vec![0; 12288];
    now.set(59);
    assert_eq!(
        frame.read_into(prep.image().reference(), &mut bytes),
        Ok(12288)
    );
    now.set(60);
    assert!(
        frame
            .read_into(prep.image().reference(), &mut bytes)
            .is_err()
    );
    assert_eq!(frame.preparation(), prep);
}
