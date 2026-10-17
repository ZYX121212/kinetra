//! Native trained RGB inference -> public Agent frames -> guarded simulated motion -> sealed replay.
//! Frozen synthetic images and simulated control times are not a physical camera qualification.
use kinetra_agent::*;
use kinetra_core::*;
use kinetra_protocol::{AgentCapabilitySnapshot as PublicSnapshot, *};
use kinetra_runtime::*;
use kinetra_sim::SimMobileBase;
use std::{convert::Infallible, io::Cursor, time::Duration};

const MAP: FrameId = FrameId::from_u128(2);
const BODY: FrameId = FrameId::from_u128(3);
const DEVICE: DeviceId = DeviceId::from_u128(4);
const CAP: CapabilityId = CapabilityId::from_u128(5);
const SKILL: SkillId = SkillId::from_u128(6);
const SESSION: SessionId = SessionId::from_u128(7);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(8);
const INVOCATION: InvocationId = InvocationId::from_u128(9);
const ENTITY: WorldEntityId = WorldEntityId::from_u128(10);
const SOURCE: StateSourceId = StateSourceId::from_u128(11);
const MOVE: ActionId = ActionId::from_u128(12);
const STOP: ActionId = ActionId::from_u128(13);
const FALLBACK: ActionId = ActionId::from_u128(14);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn runtime() -> RuntimeId {
    RuntimeId::new(20).expect("runtime")
}
fn generation() -> RuntimeGenerationId {
    RuntimeGenerationId::new(21).expect("generation")
}
fn pose(x: f64) -> PlanarPose {
    PlanarPose::new(MAP, x, 0.0, 0.0).expect("pose")
}
fn verifier() -> MotionVerifier {
    MotionVerifier::new(MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"))
}
fn frame_round_trip(frame: &AgentFrame, correlation: CorrelationId) -> AgentFrameEnvelope {
    let mut bytes = Vec::new();
    AgentFrameWriter::new(runtime(), generation())
        .write(&mut bytes, correlation, frame)
        .expect("encode bounded frame");
    AgentFrameReader::new(runtime(), generation())
        .read(&mut Cursor::new(bytes))
        .expect("decode bounded frame")
}
use kinetra_onnx::*;
use std::{fs, num::NonZeroU16, path::PathBuf};
const BACKEND: ModelBackendId = ModelBackendId::from_u128(701);
const TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(702);
const CAMERA: FrameId = FrameId::from_u128(703);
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
fn resources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kinetra-onnx/resources/visual_landmark_v1")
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
    reference_at(bytes, kind, version, time(10), time(3_000_000_000))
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
            BulkDataDigest::from_bytes(if kind == BulkDataKind::Image {
                IMAGE_SHA
            } else {
                TENSOR_SHA
            }),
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

const IMAGE_SHA: [u8; 32] = [
    0x5d, 0xc5, 0xc9, 0x7c, 0x90, 0x40, 0xe9, 0x65, 0x65, 0xea, 0x2a, 0xc8, 0x4e, 0x73, 0xbd, 0xe1,
    0x9d, 0x22, 0x8d, 0xd3, 0x7d, 0xd5, 0x05, 0x0f, 0xd8, 0x93, 0x2d, 0x19, 0x30, 0xb7, 0xdd, 0xb8,
];
const TENSOR_SHA: [u8; 32] = [
    0xcd, 0x62, 0x4d, 0xe9, 0x82, 0x8b, 0x41, 0x67, 0xc6, 0xe3, 0x48, 0x52, 0x40, 0xb7, 0x4a, 0x33,
    0x1f, 0x2a, 0x90, 0xca, 0x00, 0x47, 0xfb, 0x75, 0xce, 0xa9, 0x24, 0x40, 0x3a, 0xcb, 0x1f, 0x7c,
];
fn publish_native(
    library: String,
    expiry: u64,
    catalog: &mut WorldEntityCatalog<1>,
) -> (
    BoundedEventRecorder,
    WorldVisualPublication,
    VisualPublicationProfile,
    OnnxVisionRecording,
    OnnxVisionProbabilities,
) {
    let mut backend = loaded(library);
    let data = backend.reader();
    let image = LandmarkImage::new(
        reference(&data.image, BulkDataKind::Image, StateVersion::new(1)),
        geometry(),
    )
    .expect("image");
    let prep = VisionPreparationEvidence::new(
        image,
        reference(&data.tensor, BulkDataKind::Tensor, StateVersion::new(1)),
        time(15),
    )
    .expect("prep");
    let calibration = calibration_at(time(1), time(expiry));
    let request = bind_at(&prep, &calibration, time(20), time(85), MODEL);
    let profile = VisualPublicationProfile {
        model: descriptor(MODEL_SHA, 49152),
        entity: ENTITY,
        producer: SOURCE,
        fields: [IMAGE_FIELD, CALIBRATION_FIELD],
        camera_source: CAMERA_SOURCE,
        preparer_source: PREPARER,
        calibration,
    };
    let native = backend
        .infer_at(&request, time(21))
        .expect("actual native trained RGB segmentation");
    let original_probabilities = native.clone();
    let raw = OnnxVisionRecording::capture(&request, backend.reader_mut(), time(21))
        .expect("raw references verified before control");
    let mut decoder = OnnxVisionLandmarkDecoder::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        ENTITY,
        SOURCE,
        request.payload().roles(),
        calibration,
    )
    .expect("trusted decoder");
    let result = decoder
        .decode(
            BoundModelStateOutput::new(request, native, time(23)).expect("bound native result"),
            time(25),
        )
        .expect("image-to-metric projection");
    let WorldEntityGeometry::Point { pose: projected } = result.output().record().geometry() else {
        panic!("projected point");
    };
    assert!((projected.x_meters() - 0.25).abs() < 1e-12 && projected.y_meters().abs() < 1e-12);
    let mut recorder = BoundedEventRecorder::new(
        EpisodeId::from_u128(75),
        EventBufferCapacity::new(8).expect("capacity"),
    );
    let publication = catalog
        .publish_visual_frame_with_full_recording(
            &result,
            &profile,
            [
                EventId::from_u128(76),
                EventId::from_u128(77),
                EventId::from_u128(78),
            ],
            &mut recorder,
            time(30),
        )
        .expect("visual source frame");
    backend
        .unload()
        .expect("native unloaded before control execution");
    (recorder, publication, profile, raw, original_probabilities)
}
#[derive(Debug)]
struct Evidence;
impl CapabilityEvidenceSource for Evidence {
    type Error = Infallible;
    fn evidence(
        &mut self,
        _: CapabilityId,
        _: Timestamp,
    ) -> Result<CapabilityEvidence, Self::Error> {
        Ok(CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(0)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            None,
            time(3_000_000_000),
        )
        .expect("evidence"))
    }
}
struct Fixture {
    output_recorder: VisualOutputRecorder,
    probabilities: OnnxVisionProbabilities,
    raw: OnnxVisionRecording,
    service: LocalAgentService<Evidence>,
    owner: WorldMotionExecutionOrchestrator,
    catalog: WorldEntityCatalog<1>,
    publication: BoundedEventRecorder,
    origin: WorldVisualPublication,
    visual_profile: VisualPublicationProfile,
    profile: WorldMotionProfile,
}
fn fixture(library: String, expiry: u64, capacity: usize) -> Fixture {
    fixture_with_calibration_capacity(library, expiry, capacity, 64)
}
fn fixture_with_calibration_capacity(
    library: String,
    expiry: u64,
    capacity: usize,
    calibration_capacity: usize,
) -> Fixture {
    let capability = CapabilityDescriptor::new(
        CAP,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        false,
    );
    let descriptor = SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).expect("revision"),
        &[CAP],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let mut caps = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    caps.register(capability).expect("capability");
    let mut skills = SkillRegistry::new(
        RegistryCapacity::new(1).expect("capacity"),
        SkillRequirementLimit::new(1).expect("limit"),
    );
    skills.register(descriptor.clone(), &caps).expect("skill");
    let edge =
        AgentEdge::new(caps, skills, RegistryCapacity::new(1).expect("capacity")).expect("edge");
    let session = AgentSession::new(
        edge,
        PRINCIPAL,
        SessionLease::new(SESSION, time(0), time(2_500_000_000)).expect("lease"),
    );
    let profile =
        WorldMotionProfile::new(MAP, WorldEntityConfidence::new(0.8).expect("confidence"));
    let mut routes = SkillRouteTable::new(1).expect("capacity");
    routes
        .register(SkillRoute::world_motion(SKILL, profile))
        .expect("route");
    let adapter = LocalAgentAdapter::new(session, Evidence, routes);
    let manifest = CapabilityManifestSnapshot::new(&[capability], &[descriptor]).expect("manifest");
    let service =
        LocalAgentService::try_new(adapter, PublicSnapshot::from_manifest(&manifest), SESSION)
            .expect("service");
    let mut catalog = WorldEntityCatalog::<1>::new().expect("catalog");
    let (publication, origin, visual_profile, raw, probabilities) =
        publish_native(library, expiry, &mut catalog);
    let mut output_recorder =
        VisualOutputRecorder::new(&visual_profile, 1).expect("preallocated producer metadata slot");
    output_recorder
        .record(&origin, probabilities.digest())
        .expect("native publication output metadata before control");
    let mut owner = unbound_visual_owner(capacity, profile);
    owner
        .bind_visual_calibration_source(
            VisualCalibrationSource::new(
                StateSourceId::from_u128(720),
                EpisodeId::from_u128(721),
                ExecutionId::from_u128(722),
                EventBufferCapacity::new(calibration_capacity).expect("source capacity"),
            )
            .expect("trusted independent calibration source"),
        )
        .expect("source binding");
    owner
        .accept_visual_calibration(
            CalibrationAcceptance::new(
                StateSourceId::from_u128(720),
                StateVersion::new(1),
                origin.projection().calibration().spec().observed_at,
                CalibrationAcceptanceChange::Accepted(origin.projection().calibration()),
            )
            .expect("original owner acceptance"),
            origin.projection().calibration().spec().observed_at,
        )
        .expect("record before acceptance");
    owner
        .bind_visual_model_publication(origin, &visual_profile)
        .expect("bind accepted model publication");
    reject_retroactive_publication_calibration(&mut owner, origin.published_at());
    Fixture {
        output_recorder,
        probabilities,
        raw,
        service,
        owner,
        catalog,
        publication,
        origin,
        visual_profile,
        profile,
    }
}
fn unbound_visual_owner(
    capacity: usize,
    profile: WorldMotionProfile,
) -> WorldMotionExecutionOrchestrator {
    WorldMotionExecutionOrchestrator::new(
        EpisodeId::from_u128(30),
        EventBufferCapacity::new(capacity).expect("capacity"),
        EventId::from_u128(1),
        MoveToPolicy::new(
            PolicyId::from_u128(31),
            BODY,
            LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear"),
            AngularControllerConfig::new(1.0, 1.0, 0.01).expect("angular"),
        ),
        MotionSafetyRuntime::new(
            SafetyRuleId::from_u128(32),
            WorkspaceLimitRule::new(SafetyRuleId::from_u128(33), MAP, -5.0, 5.0, -5.0, 5.0)
                .expect("workspace"),
            VelocityLimitRule::new(SafetyRuleId::from_u128(34), BODY, 0.25, 0.25, 0.25)
                .expect("velocity"),
        ),
        verifier(),
        profile,
    )
}

fn reject_retroactive_publication_calibration(
    owner: &mut WorldMotionExecutionOrchestrator,
    published_at: Timestamp,
) {
    let late = CalibrationAcceptance::new(
        StateSourceId::from_u128(720),
        StateVersion::new(2),
        published_at,
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("retroactive withdrawal");
    assert!(matches!(
        owner.accept_visual_calibration(late, published_at),
        Err(VisualCalibrationAcceptanceError::History(
            CalibrationHistoryError::NonIncreasingTime
        ))
    ));
    let source = owner.visual_calibration_source().expect("bound source");
    assert_eq!(source.events().len(), 1);
    assert_eq!(source.history().len(), 1);
}
fn withdraw_calibration(fixture: &mut Fixture, at: Timestamp) {
    let entry = CalibrationAcceptance::new(
        StateSourceId::from_u128(720),
        StateVersion::new(2),
        at,
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("explicit owner withdrawal");
    fixture
        .owner
        .accept_visual_calibration(entry, at)
        .expect("record before withdrawal");
}
fn original_world_selection(response: &AgentStateResponse) -> WorldEntitySelection {
    let AgentState::WorldScene(scene) = response.state() else {
        panic!("World scene");
    };
    let version = scene
        .entity(ENTITY)
        .expect("original read entity")
        .version();
    response
        .select_world_entity_at(
            SESSION,
            scene.scene_revision(),
            ENTITY,
            version,
            time(20_000_000),
        )
        .expect("original World selection remains fresh at invocation time")
}
fn read_and_invoke(fixture: &mut Fixture, deadline: u64) -> AgentInvocationAccepted {
    assert_eq!(fixture.publication.events().count(), 3);
    let _ = verify_source_frames(fixture);
    assert_eq!(fixture.publication.loss(), None);
    let discovery_correlation = CorrelationId::new(39).expect("discovery correlation");
    let discovery = fixture
        .service
        .handle(frame_round_trip(
            &AgentFrame::CapabilityRequest(AgentCapabilityRequest::new(SESSION).expect("request")),
            discovery_correlation,
        ))
        .expect("discovery")
        .expect("snapshot");
    let AgentFrame::CapabilitySnapshot {
        session_id,
        snapshot,
    } = frame_round_trip(discovery.frame(), discovery_correlation).into_frame()
    else {
        panic!("discovery response");
    };
    assert_eq!(session_id, SESSION);
    let (skill, profile) = snapshot
        .skills()
        .iter()
        .find_map(|skill| match snapshot.arguments_for(skill.skill_id()) {
            Some(AgentSkillArguments::WorldMoveTo(profile)) => Some((skill, profile)),
            _ => None,
        })
        .expect("discoverable World skill");
    assert_eq!(profile.control_frame(), MAP);
    assert_eq!(
        profile.minimum_confidence(),
        kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence")
    );
    let pose_store = RobotStateStore::<PlanarPose, 1>::new().expect("pose store");
    let velocity_store = RobotStateStore::<PlanarVelocity, 1>::new().expect("velocity store");
    let mut source = RuntimeStateSource::new(
        &pose_store,
        StateFieldId::from_u128(40),
        &velocity_store,
        StateFieldId::from_u128(41),
        &fixture.catalog,
    );
    let correlation = CorrelationId::new(42).expect("correlation");
    let envelope = frame_round_trip(
        &AgentFrame::StateRequest(
            AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(10_000_000))
                .expect("read request"),
        ),
        correlation,
    );
    let response = fixture
        .service
        .handle_state(envelope, &mut source)
        .expect("read accepted local catalog")
        .expect("response");
    let AgentFrame::StateResponse(response) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("state response");
    };
    let selection = original_world_selection(&response);
    assert!(selection.record().confidence().get() >= profile.minimum_confidence().get());
    let request = AgentInvocationRequest::new(
        SESSION,
        INVOCATION,
        correlation,
        skill.skill_id(),
        skill.revision(),
        time(20_000_000),
        time(deadline),
        AgentInvocationArguments::WorldMoveTo(selection),
    )
    .expect("invocation");
    let response = fixture
        .service
        .handle(frame_round_trip(
            &AgentFrame::InvokeSkill(request),
            correlation,
        ))
        .expect("semantic admission")
        .expect("acceptance");
    let AgentFrame::InvocationAccepted(accepted) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("acceptance");
    };
    assert_eq!(accepted.execution_id(), ExecutionId::from_u128(1));
    accepted
}
fn admission() -> (
    AuthorityDecision,
    MotionAdmissionConfig,
    StateSnapshot<PlanarPose>,
) {
    (
        AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AuthorityId::from_u128(50),
                PRINCIPAL,
                CAP,
                DEVICE,
                time(50_000_000),
                time(3_000_000_000),
            )
            .expect("authority"),
        },
        MotionAdmissionConfig::new(
            time(100_000_000),
            PermitValidity::new(
                time(125_000_000),
                time(3_000_000_000),
                PermitUseLimit::new(3).expect("movement, arrival Stop, fault Stop"),
            )
            .expect("validity"),
            OrphanBehavior::ControlledStop,
            SessionLease::new(SESSION, time(0), time(2_500_000_000)).expect("lease"),
        ),
        StateSnapshot::with_ttl(
            pose(0.0),
            StateVersion::new(1),
            SOURCE,
            time(0),
            Duration::from_secs(2),
        )
        .expect("state"),
    )
}
fn verify_source_frames(fixture: &Fixture) -> Vec<ExecutionEvent> {
    let mut bytes = Vec::new();
    {
        let mut writer = EpisodeStreamWriter::<_, 8>::new(
            &mut bytes,
            runtime(),
            generation(),
            fixture.publication.episode_id(),
            fixture.origin.input().execution_id(),
        )
        .expect("source stream");
        for (index, event) in fixture.publication.events().enumerate() {
            writer
                .append(event, index as u64 + 1)
                .expect("complete frame entry/commit");
        }
    }
    let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
        .expect("recover source prefix");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Unfinished);
    let replay = CausalReplay::replay_world_catalog::<1, _>(
        recovered.events().iter(),
        fixture.publication.loss(),
    )
    .expect("reconstruct committed source scene");
    CausalReplay::replay_visual_world_source_catalog::<1>(
        recovered.events(),
        None,
        &fixture.visual_profile,
    )
    .expect("trusted visual source replay");
    assert_eq!(
        replay.catalog().scene_revision(),
        fixture.catalog.scene_revision()
    );
    assert_eq!(replay.catalog().get(ENTITY), fixture.catalog.get(ENTITY));
    assert_eq!(replay.events_replayed(), fixture.publication.len());
    assert_eq!(
        replay.frames_committed() + replay.invalidations_applied(),
        usize::try_from(fixture.catalog.scene_revision().get()).expect("small fixture revision")
    );
    recovered.events().to_vec()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    Normal,
    MissingAdmission,
    MissingCommand,
    ChangedFinal,
    ExpiredCommand,
    SceneUpdated,
    SceneAbsent,
    AbsentAdmission,
    SourcePressureCommand,
    SourcePressureFinal,
}

fn native_fixture(scenario: Scenario) -> Option<Fixture> {
    let library = native_library()?;
    let expiry = if scenario == Scenario::ExpiredCommand {
        1_200_000_000
    } else {
        3_000_000_000
    };
    let mut fixture = fixture_with_calibration_capacity(
        library,
        expiry,
        64,
        if matches!(
            scenario,
            Scenario::SourcePressureCommand | Scenario::SourcePressureFinal
        ) {
            1
        } else {
            64
        },
    );
    let accepted = read_and_invoke(&mut fixture, expiry.min(2_400_000_000));
    let (authority, config, initial) = admission();
    if scenario == Scenario::MissingAdmission {
        withdraw_calibration(&mut fixture, time(90_000_000));
    }
    if scenario == Scenario::AbsentAdmission {
        invalidate_scene(&mut fixture, time(100_000_000));
    }
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    let admission = fixture
        .service
        .begin_world_owner(
            INVOCATION,
            &mut fixture.owner,
            authority,
            &initial,
            config,
            current,
        )
        .expect("owner admission");
    if matches!(
        scenario,
        Scenario::MissingAdmission | Scenario::AbsentAdmission
    ) {
        assert!(matches!(admission, MotionStepOutcome::Terminated(_)));
        assert!(!fixture.owner.events().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::PermitIssued { .. } | ExecutionEventPayload::Dispatched { .. }
        )));
    } else {
        assert!(matches!(admission, MotionStepOutcome::Advanced(())));
        execute_flight(&mut fixture, scenario, &initial, current);
    }
    verify_expected_visual_denial(&fixture, scenario);
    let replay = seal_visual_replay(&fixture);
    let success = scenario == Scenario::Normal;
    if success {
        assert_eq!(
            fixture
                .owner
                .completed_receipt()
                .expect("measured arrival")
                .conclusion(),
            VerificationConclusion::Verified
        );
        assert_eq!(replay.phase(), ReplayPhase::Completed);
    } else {
        assert!(fixture.owner.completed_receipt().is_none());
        assert_eq!(
            replay.termination(),
            fixture
                .owner
                .terminal_receipt()
                .map(ExecutionTerminalReceipt::termination)
        );
        if !matches!(
            scenario,
            Scenario::MissingAdmission | Scenario::AbsentAdmission
        ) {
            assert!(fixture.owner.events().any(|e| matches!(
                e.payload(),
                ExecutionEventPayload::FallbackVerified {
                    conclusion: VerificationConclusion::Verified,
                    ..
                }
            )));
        }
    }
    publish_receipt(&mut fixture, accepted, success);
    eprintln!(
        "native_visual_agent scenario={scenario:?} native_rgb=true agent_frames=true sole_sim_device=true source_join=true phase={:?}",
        replay.phase()
    );
    Some(fixture)
}

fn verify_expected_visual_denial(fixture: &Fixture, scenario: Scenario) {
    let denial = match scenario {
        Scenario::MissingAdmission | Scenario::MissingCommand => {
            Some(VisualMotionCheckFailure::MissingCalibration)
        }
        Scenario::ChangedFinal => Some(VisualMotionCheckFailure::CalibrationChanged),
        Scenario::ExpiredCommand => Some(VisualMotionCheckFailure::Expired),
        Scenario::Normal
        | Scenario::SceneUpdated
        | Scenario::SceneAbsent
        | Scenario::AbsentAdmission
        | Scenario::SourcePressureCommand
        | Scenario::SourcePressureFinal => None,
    };
    if let Some(reason) = denial {
        assert!(fixture.owner.events().any(|e| matches!(e.payload(), ExecutionEventPayload::VisualMotionChecked { check, .. } if check.decision() == VisualMotionCheckDecision::Denied(reason))));
    }
}

fn execute_flight(
    fixture: &mut Fixture,
    scenario: Scenario,
    initial: &StateSnapshot<PlanarPose>,
    current: WorldMotionProjection,
) {
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0)).expect("simulation");
    fixture
        .owner
        .dispatch(
            MOVE,
            FALLBACK,
            initial,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(150_000_000),
                time(175_000_000),
                time(190_000_000),
                time(200_000_000),
            )
            .expect("cycle"),
            current,
            &mut device,
        )
        .expect("move");
    let arrival = time(1_200_000_000);
    device
        .advance_to(arrival)
        .expect("actual simulated movement");
    let MotionStepOutcome::Advanced(MotionObservationProgress::Continue(moving)) =
        fixture.owner.observe(&device, arrival).expect("feedback")
    else {
        panic!("moving observation");
    };
    assert!((moving.pose().x_meters() - 0.25).abs() < 1e-12);
    assert!(!moving.velocity().is_stationary());
    let arrived = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        arrival,
        Duration::from_secs(1),
    )
    .expect("arrival state");
    if scenario == Scenario::MissingCommand {
        withdraw_calibration(fixture, arrival);
    }
    if scenario == Scenario::SourcePressureCommand {
        reject_full_calibration_source(fixture, arrival);
    }
    if scenario == Scenario::SceneUpdated {
        update_source_scene(fixture, arrival);
    }
    if scenario == Scenario::SceneAbsent {
        invalidate_scene(fixture, arrival);
    }
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    fixture
        .owner
        .dispatch(
            STOP,
            FALLBACK,
            &arrived,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(arrival, arrival, arrival, arrival).expect("Stop cycle"),
            current,
            &mut device,
        )
        .expect("Stop");
    assert!(
        device
            .observe()
            .expect("Stop feedback")
            .velocity()
            .is_stationary()
    );
    fixture
        .owner
        .observe(&device, arrival)
        .expect("retain Stop feedback");
    verify_flight(fixture, scenario, current, &arrived, &mut device);
}

fn verify_flight(
    fixture: &mut Fixture,
    scenario: Scenario,
    current: WorldMotionProjection,
    arrived: &StateSnapshot<PlanarPose>,
    device: &mut SimMobileBase,
) {
    if scenario == Scenario::ChangedFinal {
        let mut changed = fixture.visual_profile.calibration.spec();
        changed.version = StateVersion::new(2);
        let entry = CalibrationAcceptance::new(
            StateSourceId::from_u128(720),
            StateVersion::new(2),
            time(1_205_000_000),
            CalibrationAcceptanceChange::Accepted(
                PlanarImageCalibration::new(changed).expect("changed calibration"),
            ),
        )
        .expect("changed owner acceptance");
        fixture
            .owner
            .accept_visual_calibration(entry, time(1_205_000_000))
            .expect("record changed acceptance");
    }
    if scenario == Scenario::SourcePressureFinal {
        reject_full_calibration_source(fixture, time(1_205_000_000));
    }
    let at = time(1_210_000_000);
    let result = fixture
        .owner
        .verify(
            current,
            MotionVerificationTiming::new(at, time(1_220_000_000)).expect("assessment"),
            ActionId::from_u128(60),
            arrived,
            MotionFallbackTiming::new(at, at, at, at).expect("fault Stop"),
            device,
        )
        .expect("verification");
    if matches!(
        scenario,
        Scenario::ChangedFinal | Scenario::SourcePressureFinal
    ) {
        assert!(matches!(
            result,
            MotionStepOutcome::Advanced(WorldMotionVerificationProgress::StopDispatched(_))
        ));
        assert!(
            device
                .observe()
                .expect("fault Stop feedback")
                .velocity()
                .is_stationary()
        );
        fixture
            .owner
            .observe(device, at)
            .expect("fault Stop feedback recorded");
        let result = fixture
            .owner
            .verify(
                current,
                MotionVerificationTiming::new(time(1_220_000_000), time(1_220_000_000))
                    .expect("Stop assessment"),
                ActionId::from_u128(61),
                arrived,
                MotionFallbackTiming::new(at, at, at, at).expect("unused fallback"),
                device,
            )
            .expect("settle Stop without restored calibration");
        assert!(matches!(result, MotionStepOutcome::Terminated(_)));
    } else if scenario == Scenario::Normal {
        assert!(matches!(
            result,
            MotionStepOutcome::Advanced(WorldMotionVerificationProgress::Completed)
        ));
    } else {
        assert!(matches!(result, MotionStepOutcome::Terminated(_)));
    }
}

fn seal_visual_replay(fixture: &Fixture) -> ReplaySummary {
    let events: Vec<_> = fixture.owner.events().copied().collect();
    assert!(
        matches!(events[0].payload(), ExecutionEventPayload::WorldVisualPublicationBound { publication } if publication == fixture.origin)
    );
    let source_events = verify_source_frames(fixture);
    let bundle = WorldEpisodeArchive::<64, 8, 1>::new(
        EpisodeArchive::new(
            runtime(),
            generation(),
            events.clone(),
            events.len() as u64,
            None,
        )
        .expect("complete execution"),
        WorldSourceArchive::new(
            runtime(),
            generation(),
            source_events.clone(),
            source_events.len() as u64,
        )
        .expect("complete visual source"),
    )
    .expect("joint archive");
    let calibration_events: Vec<_> = fixture
        .owner
        .visual_calibration_source()
        .expect("owner source")
        .events()
        .copied()
        .collect();
    let bundle = VisualEpisodeArchive::<64, 8, 64, 1>::new(
        bundle,
        CalibrationSourceArchive::new(
            runtime(),
            generation(),
            StateSourceId::from_u128(720),
            calibration_events.clone(),
            calibration_events.len() as u64,
        )
        .expect("independent calibration member"),
    )
    .expect("same-generation three-stream archive");
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("host time")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-native-visual-{}-{:?}-{unique}.pb",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("owned archive file");
    bundle.write_to(&mut file).expect("save archive");
    file.sync_all().expect("sync archive");
    drop(file);
    let trust_path = path.with_extension("trust.pb");
    let trust = VisualEpisodeTrust::new(independent_trust_data(&fixture.visual_profile))
        .expect("reviewed fixture configuration, not recovered from episode");
    let mut trust_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&trust_path)
        .expect("independent owned configuration file");
    trust
        .write_to(&mut trust_file)
        .expect("save independent configuration");
    trust_file.sync_all().expect("sync configuration");
    drop(trust_file);
    let trust = VisualEpisodeTrust::read_from(
        &mut std::fs::File::open(&trust_path).expect("fresh configuration reader"),
    )
    .expect("validate config before episode reading");
    let visual_reopened = trust
        .reader()
        .read::<64, 8, 64, 1>(&mut std::fs::File::open(&path).expect("fresh file reader"))
        .expect("reopen all three same-generation members");

    let reopened = visual_reopened.world();
    let calibration_archive = visual_reopened.calibration();
    assert_eq!(calibration_archive.events(), calibration_events);
    verify_independent_calibration_decisions(calibration_archive, reopened.execution().events());

    let config = WorldReplayConfig::new(fixture.profile, verifier())
        .with_visual_publication(fixture.visual_profile);
    let replay = trust
        .reader()
        .replay::<1, 64, 8, 64, 1>(&visual_reopened, &trust.profile())
        .expect("SDK source and measured motion replay from independent saved config");
    assert_actual_visual_replay(&path, &trust_path, replay);
    verify_archived_raw_rerun(fixture, &visual_reopened, &path);
    std::fs::remove_file(trust_path).expect("remove owned configuration");
    std::fs::remove_file(path).expect("remove owned temporary archive");
    verify_visual_mutations(fixture, &events, &config);
    replay
}

fn assert_actual_visual_replay(
    path: &std::path::Path,
    trust_path: &std::path::Path,
    replay: ReplaySummary,
) {
    if let Some(example) = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE") {
        let result = std::process::Command::new(example)
            .arg("--visual")
            .arg(path)
            .arg("--trust")
            .arg(trust_path)
            .output()
            .expect("actual offline replay process");
        assert!(
            result.status.success(),
            "offline replay stderr={}",
            String::from_utf8_lossy(&result.stderr)
        );
        let output = String::from_utf8(result.stdout).expect("UTF-8 diagnostic");
        assert!(output.contains(&format!("visual_replay={:?}", replay.phase())));
        assert!(output.contains(&format!("verification={:?}", replay.conclusion())));
        assert!(output.contains(&format!("task_termination={:?}", replay.termination())));
        assert!(output.contains("scope=world-calibration-physical model_deployment=not_evaluated"));
        println!(
            "native_visual_replay_command=true phase={:?}",
            replay.phase()
        );
    }
}

fn verify_independent_calibration_decisions(
    calibration: &CalibrationSourceArchive<64>,
    execution_events: &[ExecutionEvent],
) {
    for event in execution_events {
        if let ExecutionEventPayload::VisualMotionChecked { check, .. } = event.payload() {
            let current = calibration
                .history()
                .at(check.checked_at())
                .expect("original clock query")
                .and_then(|entry| match entry.change() {
                    CalibrationAcceptanceChange::Accepted(calibration) => Some(calibration),
                    CalibrationAcceptanceChange::Invalidated(_) => None,
                });
            assert_eq!(
                check.current(),
                current,
                "actual decision matches independent owner timeline"
            );
        }
    }
}

fn verify_visual_mutations(
    fixture: &Fixture,
    events: &[ExecutionEvent],
    config: &WorldReplayConfig,
) {
    for kind in [
        ExecutionEventKind::VisualMotionChecked,
        ExecutionEventKind::WorldVisualPublicationBound,
    ] {
        let stripped: Vec<_> = events
            .iter()
            .filter(|e| e.kind() != kind)
            .enumerate()
            .map(|(i, e)| {
                ExecutionEvent::new(
                    e.event_id(),
                    e.episode_id(),
                    e.execution_id(),
                    EventSequence::new(i as u64),
                    e.recorded_at(),
                    e.payload(),
                )
                .expect("renumbered missing evidence")
            })
            .collect();
        assert!(
            CausalReplay::replay_world(ExecutionId::from_u128(1), stripped.iter(), None, *config)
                .is_err(),
            "required {kind:?}"
        );
    }
    for omitted in events
        .iter()
        .filter(|e| e.kind() == ExecutionEventKind::VisualMotionChecked)
        .map(|event| event.event_id())
    {
        let stripped: Vec<_> = events
            .iter()
            .filter(|e| e.event_id() != omitted)
            .enumerate()
            .map(|(i, e)| {
                ExecutionEvent::new(
                    e.event_id(),
                    e.episode_id(),
                    e.execution_id(),
                    EventSequence::new(i as u64),
                    e.recorded_at(),
                    e.payload(),
                )
                .expect("single missing check")
            })
            .collect();
        assert!(
            CausalReplay::replay_world(ExecutionId::from_u128(1), stripped.iter(), None, *config)
                .is_err(),
            "every boundary needs its own check"
        );
    }
    let mut changed = fixture.visual_profile;
    changed.preparer_source = StateSourceId::from_u128(900);
    assert!(
        CausalReplay::replay_world(
            ExecutionId::from_u128(1),
            events.iter(),
            None,
            WorldReplayConfig::new(fixture.profile, verifier()).with_visual_publication(changed)
        )
        .is_err()
    );
}

fn publish_receipt(fixture: &mut Fixture, accepted: AgentInvocationAccepted, success: bool) {
    let outcome = if success {
        SkillRunOutcome::Succeeded
    } else {
        SkillRunOutcome::Failed
    };
    let ledger = ChildLedgerEntry::new(
        ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Primary,
            accepted.execution_id(),
            IntentId::from_u128(1),
        ),
        if success {
            ChildStatus::Succeeded
        } else {
            ChildStatus::Failed
        },
    );
    fixture
        .service
        .settle(
            INVOCATION,
            SkillRunReceipt::new(
                accepted.execution_id(),
                INVOCATION,
                outcome,
                time(1_220_000_000),
                PlanStepCount::new(usize::from(success)),
                vec![ledger].into_boxed_slice(),
            ),
        )
        .expect("publish measured receipt");
    let correlation = CorrelationId::new(61).expect("correlation");
    let response = fixture
        .service
        .poll(INVOCATION, correlation)
        .expect("poll")
        .expect("receipt");
    let AgentFrame::InvocationReceipt(receipt) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("receipt frame");
    };
    assert_eq!(receipt.outcome(), outcome);
    assert_eq!(receipt.execution_id(), accepted.execution_id());
}

#[test]
fn native_visual_public_call_control_lease_expires_before_task_and_semantic_lease() {
    let Some(library) = native_library() else {
        return;
    };
    let mut fixture = fixture(library, 3_000_000_000, 64);
    let accepted = read_and_invoke(&mut fixture, 2_400_000_000);
    let (authority, original, initial) = admission();
    let control = SessionLease::new(SESSION, time(100_000_000), time(600_000_000))
        .expect("independent control lease");
    let config = MotionAdmissionConfig::new(
        time(100_000_000),
        original.permit_validity(),
        OrphanBehavior::ControlledStop,
        control,
    );
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    let pending = fixture
        .service
        .pending_world_request(INVOCATION, time(125_000_000))
        .expect("original SDK request");
    assert_eq!(pending.proposal().deadline(), time(2_400_000_000));
    assert_eq!(
        pending.proposal().intent().selection(),
        WorldEntitySelection::new(
            fixture
                .catalog
                .get(ENTITY)
                .expect("original selected source"),
            fixture.catalog.scene_revision()
        )
    );
    assert_eq!(pending.proposal().invoked_at(), time(20_000_000));
    assert!(matches!(
        fixture
            .service
            .begin_world_owner_with_control_lease(
                INVOCATION,
                &mut fixture.owner,
                authority,
                &initial,
                config,
                current
            )
            .expect("trusted one-owner admission"),
        MotionStepOutcome::Advanced(())
    ));
    assert!(fixture.owner.events().any(|event| matches!(event.payload(), ExecutionEventPayload::WorldIntentProposed { proposal } if proposal == pending.proposal())));
    exercise_control_watchdog(&mut fixture, &initial, current, control.valid_until());
    assert!(fixture.owner.completed_receipt().is_none());
    assert!(fixture.owner.terminal_receipt().is_some());
    assert_eq!(seal_visual_replay(&fixture).phase(), ReplayPhase::Terminal);
    publish_receipt(&mut fixture, accepted, false);
    eprintln!(
        "native_visual_public_control_lease=true original_sdk_request=true full_selection=true task_deadline_unchanged=true semantic_lease_unchanged=true moving_prefix=true exclusive_control_expiry=true actual_stationary=true terminal_replay=true public_failure_receipt=true"
    );
}

fn exercise_control_watchdog(
    fixture: &mut Fixture,
    initial: &StateSnapshot<PlanarPose>,
    current: WorldMotionProjection,
    control_until: Timestamp,
) {
    let mut device =
        SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0)).expect("sole simulator");
    fixture
        .owner
        .dispatch(
            MOVE,
            FALLBACK,
            initial,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(150_000_000),
                time(175_000_000),
                time(190_000_000),
                time(200_000_000),
            )
            .expect("cycle"),
            current,
            &mut device,
        )
        .expect("actual move");
    let before = fixture.owner.events().count();
    assert!(matches!(
        fixture
            .owner
            .check_watchdog(
                time(599_999_999),
                FALLBACK,
                initial,
                MotionFallbackTiming::new(time(599_999_999), time(599_999_999), time(599_999_999), time(599_999_999)).expect("unused fallback"),
                &mut device
            )
            .expect("before exclusive boundary"),
        MotionStepOutcome::Advanced(WatchdogStatus::Healthy { valid_until }) if valid_until == control_until
    ));
    assert_eq!(fixture.owner.events().count(), before);
    let at = time(600_000_000);
    device.advance_to(at).expect("actual simulated movement");
    let MotionStepOutcome::Advanced(MotionObservationProgress::Continue(moving)) =
        fixture.owner.observe(&device, at).expect("moving feedback")
    else {
        panic!("moving observation");
    };
    assert!(moving.pose().x_meters() > 0.0);
    assert!(!moving.velocity().is_stationary());
    let state = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        at,
        Duration::from_secs(1),
    )
    .expect("original measured state");
    fixture
        .owner
        .check_watchdog(
            at,
            FALLBACK,
            &state,
            MotionFallbackTiming::new(at, at, at, at)
                .expect("fallback at original watchdog boundary"),
            &mut device,
        )
        .expect("exclusive control expiry Stop");
    assert!(
        device
            .observe()
            .expect("actual Stop feedback")
            .velocity()
            .is_stationary()
    );
    fixture
        .owner
        .observe(&device, at)
        .expect("retain stationary observation");
    verify_control_watchdog_stop(fixture, current, &state, &mut device);
}

fn verify_control_watchdog_stop(
    fixture: &mut Fixture,
    current: WorldMotionProjection,
    state: &StateSnapshot<PlanarPose>,
    device: &mut SimMobileBase,
) {
    let at = time(600_000_000);
    fixture
        .owner
        .verify(
            current,
            MotionVerificationTiming::new(time(610_000_000), time(620_000_000))
                .expect("Stop verification"),
            STOP,
            state,
            MotionFallbackTiming::new(at, at, at, at).expect("unused fallback"),
            device,
        )
        .expect("measured Stop verification");
}

#[test]
fn native_rgb_agent_motion_arrives_stops_saves_reopens_replays_and_returns_success() {
    let _ = native_fixture(Scenario::Normal);
}
#[test]
fn missing_visual_calibration_at_admission_never_issues_a_permit() {
    let _ = native_fixture(Scenario::MissingAdmission);
}
#[test]
fn lost_visual_calibration_after_movement_stops_and_returns_failure() {
    let _ = native_fixture(Scenario::MissingCommand);
}
#[test]
fn calibration_changed_at_final_verification_stops_and_cannot_claim_success() {
    let _ = native_fixture(Scenario::ChangedFinal);
}
#[test]
fn exclusive_visual_calibration_expiry_stops_after_recorded_movement() {
    let _ = native_fixture(Scenario::ExpiredCommand);
}

#[test]
fn visual_journal_pressure_preserves_reserved_measured_stop_and_failure_replay() {
    calibration_or_motion_pressure_stop(false);
}
#[test]
fn independent_calibration_source_pressure_never_applies_withdrawal_and_preserves_verified_stop() {
    calibration_or_motion_pressure_stop(true);
}
fn calibration_or_motion_pressure_stop(calibration_pressure: bool) {
    let Some(library) = native_library() else {
        return;
    };
    let mut fixture = fixture_with_calibration_capacity(
        library,
        3_000_000_000,
        if calibration_pressure { 64 } else { 25 },
        if calibration_pressure { 1 } else { 64 },
    );
    let accepted = read_and_invoke(&mut fixture, 2_400_000_000);
    let (authority, config, initial) = admission();
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    assert!(matches!(
        fixture
            .service
            .begin_world_owner(
                INVOCATION,
                &mut fixture.owner,
                authority,
                &initial,
                config,
                current
            )
            .expect("admission"),
        MotionStepOutcome::Advanced(())
    ));
    if calibration_pressure {
        reject_full_calibration_source(&mut fixture, time(140_000_000));
    } else {
        withdraw_calibration(&mut fixture, time(140_000_000));
    }
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0)).expect("sim");
    fixture
        .owner
        .dispatch(
            MOVE,
            FALLBACK,
            &initial,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(150_000_000),
                time(175_000_000),
                time(190_000_000),
                time(200_000_000),
            )
            .expect("cycle"),
            current,
            &mut device,
        )
        .expect("pressure Stop");
    assert!(
        device
            .observe()
            .expect("Stop feedback")
            .velocity()
            .is_stationary()
    );
    assert!(!fixture.owner.events().any(|e| matches!(e.payload(), ExecutionEventPayload::Dispatched { action_id, .. } if action_id == MOVE)));
    fixture
        .owner
        .observe(&device, time(200_000_000))
        .expect("retain feedback");
    assert!(matches!(
        fixture
            .owner
            .verify(
                current,
                MotionVerificationTiming::new(time(210_000_000), time(220_000_000))
                    .expect("verification"),
                STOP,
                &initial,
                MotionFallbackTiming::new(
                    time(210_000_000),
                    time(210_000_000),
                    time(210_000_000),
                    time(210_000_000)
                )
                .expect("unused fallback"),
                &mut device
            )
            .expect("verify without calibration"),
        MotionStepOutcome::Terminated(_)
    ));
    assert!(fixture.owner.event_loss().is_none());
    assert!(
        fixture
            .owner
            .events()
            .any(|e| matches!(e.payload(), ExecutionEventPayload::RecordingDegraded { .. }))
    );
    assert_eq!(seal_visual_replay(&fixture).phase(), ReplayPhase::Terminal);
    publish_receipt(&mut fixture, accepted, false);
}

fn update_source_scene(fixture: &mut Fixture, at: Timestamp) {
    let old = fixture.catalog.get(ENTITY).expect("retained visual entity");
    let record = WorldEntityRecord::new(
        ENTITY,
        old.class(),
        WorldEntityGeometry::point(pose(0.5)),
        old.confidence(),
        StateVersion::new(2),
        SOURCE,
        at,
        time(3_000_000_000),
    )
    .expect("explicit trusted owner scene update");
    fixture
        .catalog
        .publish_frame_with_full_recording(
            [record],
            [EventId::from_u128(79)],
            EventId::from_u128(80),
            &mut fixture.publication,
            fixture.origin.input().execution_id(),
            at,
        )
        .expect("whole scene update recorded before visibility");
}

#[test]
fn native_visual_selection_changed_after_movement_stops_and_replays_mixed_owner_history() {
    let Some(fixture) = native_fixture(Scenario::SceneUpdated) else {
        return;
    };
    assert_eq!(fixture.catalog.scene_revision(), WorldSceneRevision::new(2));
    assert!(fixture.owner.events().any(|e| matches!(e.payload(), ExecutionEventPayload::WorldMotionChecked { check, .. } if matches!(check.decision(), WorldMotionCheckDecision::Denied(_)))));
    let events: Vec<_> = fixture.publication.events().copied().collect();
    assert!(
        CausalReplay::replay_visual_world_catalog::<1>(&events, None, &fixture.visual_profile)
            .is_err(),
        "pure visual producer history still requires every frame witness"
    );
    assert_eq!(
        CausalReplay::replay_visual_world_source_catalog::<1>(
            &events,
            None,
            &fixture.visual_profile
        )
        .expect("accepted mixed owner source")
        .frames_committed(),
        2
    );
    let missing: Vec<_> = events[1..]
        .iter()
        .enumerate()
        .map(|(index, event)| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                EventSequence::new(index as u64),
                event.recorded_at(),
                event.payload(),
            )
            .expect("renumbered source without visual witness")
        })
        .collect();
    assert!(
        CausalReplay::replay_world_catalog::<1, _>(missing.iter(), None).is_ok(),
        "complete ordinary scene history"
    );
    assert!(
        CausalReplay::replay_visual_world_source_catalog::<1>(
            &missing,
            None,
            &fixture.visual_profile
        )
        .is_err(),
        "mixed owner history still requires original visual provenance"
    );
    for length in [1, 2, 4] {
        assert!(
            CausalReplay::replay_visual_world_source_catalog::<1>(
                &events[..length],
                None,
                &fixture.visual_profile
            )
            .is_err(),
            "partial frame never committed"
        );
    }
}

#[test]
fn future_owner_source_change_cannot_retroactively_invalidate_visual_arrival() {
    let Some(mut fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    update_source_scene(&mut fixture, time(1_300_000_000));
    assert_eq!(seal_visual_replay(&fixture).phase(), ReplayPhase::Completed);
}

#[test]
fn independently_valid_source_update_at_decision_time_rejects_old_visual_checks() {
    let Some(mut fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    update_source_scene(&mut fixture, time(1_200_000_000));
    let events: Vec<_> = fixture.owner.events().copied().collect();
    let source: Vec<_> = fixture.publication.events().copied().collect();
    let config = WorldReplayConfig::new(fixture.profile, verifier())
        .with_visual_publication(fixture.visual_profile);
    assert!(
        CausalReplay::replay_world(ExecutionId::from_u128(1), events.iter(), None, config).is_ok(),
        "old physical trace is independently consistent"
    );
    assert!(
        CausalReplay::replay_world_with_source::<1>(
            ExecutionId::from_u128(1),
            &events,
            None,
            WorldSourceHistory::new(&source, source.len() as u64, None).expect("source"),
            config
        )
        .is_err(),
        "actual accepted scene at command boundary differs"
    );
}

fn invalidate_scene(fixture: &mut Fixture, at: Timestamp) {
    let selection = WorldEntitySelection::new(
        fixture.catalog.get(ENTITY).expect("visible target"),
        fixture.catalog.scene_revision(),
    );
    fixture
        .catalog
        .invalidate_with_full_recording(
            selection,
            WorldEntityInvalidationReason::PerceptionLost,
            at,
            EventId::from_u128(81),
            fixture.origin.input().execution_id(),
            &mut fixture.publication,
        )
        .expect("explicit accepted absence atomically recorded");
    assert!(fixture.catalog.get(ENTITY).is_none());
    assert!(
        fixture
            .catalog
            .read_view(at)
            .expect("fresh empty World view")
            .iter()
            .next()
            .is_none()
    );
}

#[test]
fn accepted_target_disappearance_after_native_visual_movement_stops_and_replays_absence() {
    let Some(fixture) = native_fixture(Scenario::SceneAbsent) else {
        return;
    };
    assert!(fixture.catalog.is_empty());
    assert!(fixture.owner.events().any(|event| matches!(event.payload(), ExecutionEventPayload::WorldMotionChecked { check, .. } if check.current_entity().is_none() && matches!(check.decision(), WorldMotionCheckDecision::Denied(_)))));
    let events: Vec<_> = fixture.publication.events().copied().collect();
    let replay = CausalReplay::replay_visual_world_source_catalog::<1>(
        &events,
        None,
        &fixture.visual_profile,
    )
    .expect("explicit absence replay");
    assert_eq!(replay.frames_committed(), 1);
    assert_eq!(replay.invalidations_applied(), 1);
    assert!(replay.catalog().is_empty());
}

#[test]
fn accepted_visual_target_disappearance_before_admission_never_activates_a_permit() {
    let _ = native_fixture(Scenario::AbsentAdmission);
}
const NEGATIVE_IMAGE_SHA: [u8; 32] = [
    0xa7, 0xdc, 0x5a, 0x91, 0xdb, 0x59, 0xf0, 0xed, 0xb6, 0x0d, 0x46, 0x4b, 0x8a, 0xd0, 0x21, 0xc4,
    0x2b, 0xb7, 0xee, 0x54, 0x4e, 0xca, 0xb3, 0x59, 0xa5, 0x08, 0x82, 0xb9, 0xed, 0xf7, 0xc3, 0xe4,
];
const NEGATIVE_TENSOR_SHA: [u8; 32] = [
    0x21, 0x43, 0xab, 0xa1, 0x52, 0xba, 0xd2, 0xc3, 0x77, 0x69, 0x30, 0x27, 0x64, 0x63, 0xe8, 0x0b,
    0xfb, 0xf3, 0xfa, 0x2d, 0xa2, 0xe6, 0x7e, 0xe9, 0xfb, 0x99, 0x59, 0x85, 0xa5, 0x1d, 0xfa, 0x4f,
];

fn negative_reference(bytes: &[u8], kind: BulkDataKind) -> BulkDataTransportReference {
    let original = reference(bytes, kind, StateVersion::new(2));
    let d = original.descriptor();
    let digest = if kind == BulkDataKind::Image {
        NEGATIVE_IMAGE_SHA
    } else {
        NEGATIVE_TENSOR_SHA
    };
    let descriptor = BulkDataDescriptor::new(
        BulkDataHandle::new(d.handle().slot_index(), 2).expect("new negative payload generation"),
        d.kind(),
        d.schema_revision(),
        d.byte_length(),
        d.shape(),
        d.source(),
        d.observed_at(),
        d.valid_until(),
        d.state_version(),
        BulkDataDigest::from_bytes(digest),
        d.frame_id(),
    )
    .expect("frozen negative image lineage");
    BulkDataTransportReference::new(
        original.namespace(),
        original.runtime_generation(),
        original.pool_generation(),
        descriptor,
    )
}

#[test]
fn actual_native_no_candidate_does_not_renew_or_silently_delete_last_world_target() {
    let Some(library) = native_library() else {
        return;
    };
    let mut fixture = fixture(library.clone(), 3_000_000_000, 64);
    let old = fixture
        .catalog
        .get(ENTITY)
        .expect("accepted positive image target");
    let original_events = fixture.publication.len();
    let mut backend = loaded(library);
    *backend.reader_mut() = Reader::image(4);
    let data = backend.reader();
    let image = LandmarkImage::new(
        negative_reference(&data.image, BulkDataKind::Image),
        geometry(),
    )
    .expect("negative image");
    let preparation = VisionPreparationEvidence::new(
        image,
        negative_reference(&data.tensor, BulkDataKind::Tensor),
        time(15),
    )
    .expect("negative preparation");
    let calibration = fixture.visual_profile.calibration;
    let request = bind_at(&preparation, &calibration, time(20), time(85), MODEL);
    let probabilities = backend
        .infer_at(&request, time(21))
        .expect("actual native no-marker inference");
    assert!(probabilities.values().iter().all(|value| *value < 0.8));
    let mut decoder = OnnxVisionLandmarkDecoder::new(
        MODEL,
        ModelRevision::new(1).expect("revision"),
        ENTITY,
        SOURCE,
        request.payload().roles(),
        calibration,
    )
    .expect("decoder");
    assert!(matches!(
        decoder.decode(
            BoundModelStateOutput::new(request, probabilities, time(23))
                .expect("bound negative native output"),
            time(25)
        ),
        Err(OnnxVisionDecodeError::NoCandidate)
    ));
    backend.unload().expect("unload negative worker");
    assert_eq!(fixture.catalog.get(ENTITY), Some(old));
    assert_eq!(fixture.catalog.scene_revision(), WorldSceneRevision::new(1));
    assert_eq!(fixture.publication.len(), original_events);
    assert!(
        fixture.catalog.read_view(time(3_000_000_000)).is_err(),
        "negative result never renewed original expiry"
    );
    invalidate_scene(&mut fixture, time(1_200_000_000));
    let source = verify_source_frames(&fixture);
    assert!(
        CausalReplay::replay_visual_world_source_catalog::<1>(
            &source,
            None,
            &fixture.visual_profile
        )
        .expect("owner explicitly accepted negative perception as absence")
        .catalog()
        .is_empty()
    );
}

#[test]
fn future_calibration_withdrawal_never_rewrites_prior_actual_visual_decisions() {
    let Some(mut fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let late = CalibrationAcceptance::new(
        StateSourceId::from_u128(720),
        StateVersion::new(2),
        time(1_210_000_000),
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("late same-time claim");
    assert!(matches!(
        fixture
            .owner
            .accept_visual_calibration(late, time(1_300_000_000)),
        Err(VisualCalibrationAcceptanceError::History(
            CalibrationHistoryError::NonIncreasingTime
        ))
    ));
    let earlier = CalibrationAcceptance::new(
        StateSourceId::from_u128(720),
        StateVersion::new(2),
        time(1_200_000_000),
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("late past claim");
    assert!(matches!(
        fixture
            .owner
            .accept_visual_calibration(earlier, time(1_300_000_000)),
        Err(VisualCalibrationAcceptanceError::History(
            CalibrationHistoryError::Time(_)
        ))
    ));
    assert_eq!(
        fixture
            .owner
            .visual_calibration_source()
            .expect("source unchanged")
            .events()
            .len(),
        1
    );
    withdraw_calibration(&mut fixture, time(2_000_000_000));
    assert_eq!(seal_visual_replay(&fixture).phase(), ReplayPhase::Completed);
    let source = fixture.owner.visual_calibration_source().expect("source");
    assert_eq!(source.events().len(), 2);
    assert!(matches!(
        source
            .history()
            .at(time(2_000_000_000))
            .expect("query")
            .expect("withdrawal")
            .change(),
        CalibrationAcceptanceChange::Invalidated(_)
    ));
}

fn reject_full_calibration_source(fixture: &mut Fixture, at: Timestamp) {
    let entry = CalibrationAcceptance::new(
        StateSourceId::from_u128(720),
        StateVersion::new(2),
        at,
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("withdrawal");
    assert!(matches!(
        fixture.owner.accept_visual_calibration(entry, at),
        Err(VisualCalibrationAcceptanceError::Recording(
            RecorderError::InsufficientCapacity
        ))
    ));
    let source = fixture.owner.visual_calibration_source().expect("source");
    assert_eq!(source.events().len(), 1);
    assert_eq!(source.history().len(), 1);
    assert!(matches!(
        source
            .history()
            .at(at)
            .expect("unchanged history")
            .expect("initial")
            .change(),
        CalibrationAcceptanceChange::Accepted(_)
    ));
}
#[test]
fn calibration_source_pressure_after_actual_movement_stops_and_returns_recording_failure() {
    if let Some(fixture) = native_fixture(Scenario::SourcePressureCommand) {
        assert!(matches!(
            fixture
                .owner
                .terminal_receipt()
                .expect("failure")
                .termination(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Recording,
                reason: ExecutionFailureReason::RecordingDegraded,
                ..
            }
        ));
    }
}
#[test]
fn calibration_source_pressure_at_final_assessment_requires_verified_fault_stop() {
    if let Some(fixture) = native_fixture(Scenario::SourcePressureFinal) {
        assert!(matches!(
            fixture
                .owner
                .terminal_receipt()
                .expect("failure")
                .termination(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Recording,
                reason: ExecutionFailureReason::RecordingDegraded,
                ..
            }
        ));
    }
}

#[test]
fn independent_calibration_replay_rejects_substitution_unknown_late_and_wrong_owner_sources() {
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let events: Vec<_> = fixture.owner.events().copied().collect();
    let world_events = verify_source_frames(&fixture);
    let world = WorldSourceHistory::new(&world_events, world_events.len() as u64, None)
        .expect("world source");
    let config = WorldReplayConfig::new(fixture.profile, verifier())
        .with_visual_publication(fixture.visual_profile);
    let source_events: Vec<_> = fixture
        .owner
        .visual_calibration_source()
        .expect("source")
        .events()
        .copied()
        .collect();
    verify_calibration_source_structure(&source_events);
    let original = source_events[0];
    let mut changed = fixture.visual_profile.calibration.spec();
    changed.version = StateVersion::new(2);
    let changed = PlanarImageCalibration::new(changed).expect("valid independent replacement");
    let published = fixture.origin.published_at();
    let after_publication = time(published.as_nanos() + 1);
    for (change, accepted_at, recorded_at, expected) in [
        (
            CalibrationAcceptanceChange::Accepted(changed),
            time(1),
            time(1),
            0,
        ),
        (
            CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
            time(1),
            time(1),
            0,
        ),
        (
            CalibrationAcceptanceChange::Accepted(fixture.visual_profile.calibration),
            after_publication,
            after_publication,
            1,
        ),
        (
            CalibrationAcceptanceChange::Accepted(fixture.visual_profile.calibration),
            time(1),
            after_publication,
            2,
        ),
    ] {
        let acceptance = CalibrationAcceptance::new(
            StateSourceId::from_u128(720),
            StateVersion::new(1),
            accepted_at,
            change,
        )
        .expect("valid source transition");
        let replaced = [ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            recorded_at,
            ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
        )
        .expect("valid source event")];
        let source =
            CalibrationSourceHistory::new(&replaced, 1, None, StateSourceId::from_u128(720))
                .expect("source independently valid");
        let result = CausalReplay::replay_world_with_visual_sources::<1>(
            ExecutionId::from_u128(1),
            &events,
            None,
            world,
            &source,
            config,
        );
        assert!(
            match expected {
                0 => matches!(result, Err(CalibrationHistoryReplayError::Projection)),
                1 => matches!(
                    result,
                    Err(CalibrationHistoryReplayError::MissingAcceptance)
                ),
                _ => matches!(result, Err(CalibrationHistoryReplayError::Time(_))),
            },
            "independent source contradiction: {result:?}"
        );
    }
}

fn verify_calibration_source_structure(source_events: &[ExecutionEvent]) {
    assert!(matches!(
        CalibrationSourceHistory::new(&[], 0, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Bound)
    ));
    assert!(matches!(
        CalibrationSourceHistory::new(source_events, 2, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Bound)
    ));
    assert!(matches!(
        CalibrationSourceHistory::new(source_events, 1, None, StateSourceId::from_u128(721)),
        Err(CalibrationHistoryReplayError::History(
            CalibrationHistoryError::Source
        ))
    ));
    let original = source_events[0];
    let malformed = |id, sequence, payload| {
        ExecutionEvent::new(
            id,
            original.episode_id(),
            original.execution_id(),
            sequence,
            original.recorded_at(),
            payload,
        )
        .expect("typed event")
    };
    let sequence = [malformed(
        original.event_id(),
        EventSequence::new(1),
        original.payload(),
    )];
    assert!(matches!(
        CalibrationSourceHistory::new(&sequence, 1, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Sequence)
    ));
    let duplicate = [
        original,
        malformed(
            original.event_id(),
            EventSequence::new(1),
            original.payload(),
        ),
    ];
    assert!(matches!(
        CalibrationSourceHistory::new(&duplicate, 2, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Identity)
    ));
    let wrong_payload = [malformed(
        original.event_id(),
        original.sequence(),
        ExecutionEventPayload::RecordingDegraded {
            detected_at: original.recorded_at(),
        },
    )];
    assert!(matches!(
        CalibrationSourceHistory::new(&wrong_payload, 1, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Sequence)
    ));
}

#[test]
fn independently_valid_truncated_calibration_history_cannot_explain_actual_withdrawal_stop() {
    let Some(fixture) = native_fixture(Scenario::MissingCommand) else {
        return;
    };
    let events: Vec<_> = fixture.owner.events().copied().collect();
    let world_events = verify_source_frames(&fixture);
    let world =
        WorldSourceHistory::new(&world_events, world_events.len() as u64, None).expect("world");
    let original: Vec<_> = fixture
        .owner
        .visual_calibration_source()
        .expect("source")
        .events()
        .copied()
        .collect();
    assert_eq!(original.len(), 2);
    assert!(matches!(
        CalibrationSourceHistory::new(&original[..1], 2, None, StateSourceId::from_u128(720)),
        Err(CalibrationHistoryReplayError::Bound)
    ));
    let truncated =
        CalibrationSourceHistory::new(&original[..1], 1, None, StateSourceId::from_u128(720))
            .expect("independently valid substituted count");
    let config = WorldReplayConfig::new(fixture.profile, verifier())
        .with_visual_publication(fixture.visual_profile);
    assert!(matches!(
        CausalReplay::replay_world_with_visual_sources::<1>(
            ExecutionId::from_u128(1),
            &events,
            None,
            world,
            &truncated,
            config
        ),
        Err(CalibrationHistoryReplayError::Projection)
    ));
}

#[test]
fn late_calibration_recording_cannot_bind_an_earlier_native_publication() {
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let mut owner = unbound_visual_owner(64, fixture.profile);
    owner
        .bind_visual_calibration_source(
            VisualCalibrationSource::new(
                StateSourceId::from_u128(720),
                EpisodeId::from_u128(721),
                ExecutionId::from_u128(722),
                EventBufferCapacity::new(1).expect("capacity"),
            )
            .expect("source"),
        )
        .expect("bind source");
    let late = time(fixture.origin.published_at().as_nanos() + 1);
    owner
        .accept_visual_calibration(
            CalibrationAcceptance::new(
                StateSourceId::from_u128(720),
                StateVersion::new(1),
                time(1),
                CalibrationAcceptanceChange::Accepted(fixture.visual_profile.calibration),
            )
            .expect("valid original time"),
            late,
        )
        .expect("late source journal");
    assert!(matches!(
        owner.bind_visual_model_publication(fixture.origin, &fixture.visual_profile),
        Err(MotionExecutionError::WorldPublicationMismatch)
    ));
    assert_eq!(owner.phase(), MotionExecutionPhase::Ready);
    assert_eq!(owner.events().len(), 0);
    assert_eq!(
        owner
            .visual_calibration_source()
            .expect("source preserved")
            .events()
            .len(),
        1
    );
}

fn visual_archive_members(
    fixture: &Fixture,
    source_runtime: RuntimeId,
    source_generation: RuntimeGenerationId,
    calibration_episode: EpisodeId,
    omit_binding: bool,
) -> Result<VisualEpisodeArchive<64, 8, 64, 1>, EpisodeArchiveError> {
    let events: Vec<_> = fixture
        .owner
        .events()
        .filter(|event| {
            !omit_binding || event.kind() != ExecutionEventKind::WorldVisualPublicationBound
        })
        .enumerate()
        .map(|(index, event)| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                EventSequence::new(index as u64),
                event.recorded_at(),
                event.payload(),
            )
            .expect("physical event")
        })
        .collect();
    let world_events = verify_source_frames(fixture);
    let world = WorldEpisodeArchive::new(
        EpisodeArchive::new(
            runtime(),
            generation(),
            events.clone(),
            events.len() as u64,
            None,
        )?,
        WorldSourceArchive::new(
            runtime(),
            generation(),
            world_events.clone(),
            world_events.len() as u64,
        )?,
    )?;
    let calibration: Vec<_> = fixture
        .owner
        .visual_calibration_source()
        .expect("source")
        .events()
        .map(|event| {
            ExecutionEvent::new(
                event.event_id(),
                calibration_episode,
                event.execution_id(),
                event.sequence(),
                event.recorded_at(),
                event.payload(),
            )
            .expect("source event")
        })
        .collect();
    VisualEpisodeArchive::new(
        world,
        CalibrationSourceArchive::new(
            source_runtime,
            source_generation,
            StateSourceId::from_u128(720),
            calibration.clone(),
            calibration.len() as u64,
        )?,
    )
}
#[test]
fn visual_bundle_rejects_cross_runtime_generation_episode_collision_and_wrong_decode_owner() {
    struct FailedWrite;
    impl std::io::Write for FailedWrite {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("write failure"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("flush failure"))
        }
    }
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let calibration_episode = EpisodeId::from_u128(721);
    for (source_runtime, source_generation, episode) in [
        (
            RuntimeId::new(999).expect("runtime"),
            generation(),
            calibration_episode,
        ),
        (
            runtime(),
            RuntimeGenerationId::new(999).expect("generation"),
            calibration_episode,
        ),
        (
            runtime(),
            generation(),
            fixture
                .owner
                .events()
                .next()
                .expect("physical")
                .episode_id(),
        ),
        (runtime(), generation(), fixture.publication.episode_id()),
    ] {
        assert!(matches!(
            visual_archive_members(&fixture, source_runtime, source_generation, episode, false),
            Err(EpisodeArchiveError::Identity)
        ));
    }
    assert!(matches!(
        visual_archive_members(&fixture, runtime(), generation(), calibration_episode, true),
        Err(EpisodeArchiveError::Incomplete)
    ));
    let archive = visual_archive_members(
        &fixture,
        runtime(),
        generation(),
        calibration_episode,
        false,
    )
    .expect("same generation");
    assert!(matches!(
        archive.write_to(&mut FailedWrite),
        Err(EpisodeArchiveError::Io(_))
    ));
    assert!(
        VisualEpisodeArchive::<64, 8, 64, 1>::decode(
            &archive.world().encode().expect("legacy two-stream archive"),
            StateSourceId::from_u128(720)
        )
        .is_err()
    );
    let bytes = archive.encode().expect("encode");
    assert!(matches!(
        VisualEpisodeArchive::<64, 8, 64, 1>::decode(&bytes, StateSourceId::from_u128(999)),
        Err(EpisodeArchiveError::Calibration(
            CalibrationHistoryError::Source
        ))
    ));
    let decoded =
        VisualEpisodeArchive::<64, 8, 64, 1>::decode(&bytes, StateSourceId::from_u128(720))
            .expect("trusted owner");
    assert_eq!(
        decoded.calibration().generation(),
        decoded.world().execution().generation()
    );
    assert_eq!(
        decoded.calibration().runtime_id(),
        decoded.world().source().runtime_id()
    );
}

#[test]
fn sdk_visual_reader_rejects_foreign_complete_archive_and_preserves_nested_owner_error() {
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let archive = visual_archive_members(
        &fixture,
        runtime(),
        generation(),
        EpisodeId::from_u128(721),
        false,
    )
    .expect("archive");
    let bytes = archive.encode().expect("bytes");
    assert!(matches!(
        VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(0)),
        Err(VisualEpisodeReadError::MissingOwner)
    ));
    let owner = StateSourceId::from_u128(720);
    let runtime_reader =
        VisualEpisodeReader::new(RuntimeId::new(999).expect("runtime"), generation(), owner)
            .expect("reader");
    assert!(
        matches!(runtime_reader.decode::<64, 8, 64, 1>(&bytes), Err(VisualEpisodeReadError::Runtime { expected, claimed }) if expected.as_u128() == 999 && claimed == runtime())
    );
    let generation_reader = VisualEpisodeReader::new(
        runtime(),
        RuntimeGenerationId::new(999).expect("generation"),
        owner,
    )
    .expect("reader");
    assert!(
        matches!(generation_reader.read::<64, 8, 64, 1>(&mut bytes.as_slice()), Err(VisualEpisodeReadError::Generation { expected, claimed }) if expected.as_u128() == 999 && claimed == generation())
    );
    let wrong_owner =
        VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(999))
            .expect("reader");
    let error = wrong_owner
        .decode::<64, 8, 64, 1>(&bytes)
        .expect_err("wrong trusted owner");
    assert!(matches!(
        error,
        VisualEpisodeReadError::Archive(EpisodeArchiveError::Calibration(
            CalibrationHistoryError::Source
        ))
    ));
    assert!(std::error::Error::source(&error).is_some());
    let reader = VisualEpisodeReader::new(runtime(), generation(), owner).expect("reader");
    assert_eq!(
        reader
            .decode::<64, 8, 64, 1>(&bytes)
            .expect("valid")
            .world()
            .execution()
            .events(),
        archive.world().execution().events()
    );
}

#[test]
fn sdk_visual_replay_requires_independent_profile_and_rechecks_foreign_decoded_identity() {
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let archive = visual_archive_members(
        &fixture,
        runtime(),
        generation(),
        EpisodeId::from_u128(721),
        false,
    )
    .expect("archive");
    let profile =
        VisualEpisodeReplayProfile::new(fixture.profile, verifier(), fixture.visual_profile);
    let reader = VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(720))
        .expect("identity");
    assert_eq!(
        reader
            .replay::<1, 64, 8, 64, 1>(&archive, &profile)
            .expect("trusted joint replay")
            .phase(),
        ReplayPhase::Completed
    );
    let foreign = VisualEpisodeReader::new(
        runtime(),
        RuntimeGenerationId::new(999).expect("generation"),
        StateSourceId::from_u128(720),
    )
    .expect("identity");
    assert!(matches!(
        foreign.replay::<1, 64, 8, 64, 1>(&archive, &profile),
        Err(VisualEpisodeReadError::Generation { .. })
    ));
    let owner = VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(999))
        .expect("identity");
    assert!(matches!(
        owner.replay::<1, 64, 8, 64, 1>(&archive, &profile),
        Err(VisualEpisodeReadError::Replay(
            CalibrationHistoryReplayError::History(CalibrationHistoryError::Source)
        ))
    ));
    let mut changed = fixture.visual_profile;
    let mut calibration = changed.calibration.spec();
    calibration.version = StateVersion::new(2);
    changed.calibration =
        PlanarImageCalibration::new(calibration).expect("valid independent calibration");
    let profile = VisualEpisodeReplayProfile::new(fixture.profile, verifier(), changed);
    let error = reader
        .replay::<1, 64, 8, 64, 1>(&archive, &profile)
        .expect_err("profile substitution");
    assert!(matches!(error, VisualEpisodeReadError::Replay(_)));
    assert!(std::error::Error::source(&error).is_some());
}

fn independent_trust_data(visual: &VisualPublicationProfile) -> VisualReplayTrustData {
    VisualReplayTrustData {
        runtime: runtime(),
        generation: generation(),
        owner: StateSourceId::from_u128(720),
        control_frame: MAP,
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("confidence"),
        verification_tolerances: [0.01; 4],
        visual: *visual,
    }
}

#[test]
fn sdk_independent_trust_configuration_rejects_invalid_profiles_before_archive_io() {
    let visual = VisualPublicationProfile {
        model: descriptor(MODEL_SHA, 49152),
        entity: ENTITY,
        producer: SOURCE,
        fields: [IMAGE_FIELD, CALIBRATION_FIELD],
        camera_source: CAMERA_SOURCE,
        preparer_source: PREPARER,
        calibration: calibration_at(time(1), time(100)),
    };
    let data = independent_trust_data(&visual);
    let bytes = encode_visual_replay_trust(&data).expect("configuration");
    VisualEpisodeTrust::decode(&bytes).expect("valid independent data");
    let mut zero = data;
    zero.verification_tolerances = [0.0; 4];
    VisualEpisodeTrust::new(zero).expect("explicit inclusive zero tolerances are valid");
    for index in 0..4 {
        for value in [-0.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut invalid = data;
            invalid.verification_tolerances[index] = value;
            let error = VisualEpisodeTrust::decode(
                &encode_visual_replay_trust(&invalid).expect("encode data"),
            )
            .expect_err("invalid numeric bound");
            assert!(matches!(error, VisualEpisodeTrustError::Verification(_)));
            assert!(std::error::Error::source(&error).is_some());
        }
    }
    let mut invalid = data;
    invalid.owner = StateSourceId::from_u128(0);
    assert!(matches!(
        VisualEpisodeTrust::new(invalid),
        Err(VisualEpisodeTrustError::MissingIdentity)
    ));
    let mut invalid = data;
    invalid.visual.fields[1] = invalid.visual.fields[0];
    assert!(matches!(
        VisualEpisodeTrust::new(invalid),
        Err(VisualEpisodeTrustError::DuplicateFields)
    ));
    let mut invalid = data;
    invalid.control_frame = BODY;
    assert!(matches!(
        VisualEpisodeTrust::new(invalid),
        Err(VisualEpisodeTrustError::FrameMismatch)
    ));
    let mut invalid = data;
    invalid.visual.preparer_source = StateSourceId::from_u128(0);
    assert!(matches!(
        VisualEpisodeTrust::new(invalid),
        Err(VisualEpisodeTrustError::MissingIdentity)
    ));
    let error = VisualEpisodeTrust::decode(&vec![0; MAX_VISUAL_REPLAY_TRUST_BYTES + 1])
        .expect_err("bound before allocation");
    assert!(matches!(
        error,
        VisualEpisodeTrustError::Codec(VisualReplayTrustError::Bounds)
    ));
}

#[test]
fn sdk_saved_independent_configuration_rejects_wrong_owner_generation_and_visual_profile() {
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let archive = visual_archive_members(
        &fixture,
        runtime(),
        generation(),
        EpisodeId::from_u128(721),
        false,
    )
    .expect("native complete artifact");
    let original = independent_trust_data(&fixture.visual_profile);
    let configured = |data: VisualReplayTrustData| {
        VisualEpisodeTrust::decode(
            &encode_visual_replay_trust(&data).expect("independent configuration bytes"),
        )
        .expect("independently valid configuration")
    };
    let trust = configured(original);
    assert_eq!(
        trust
            .reader()
            .replay::<1, 64, 8, 64, 1>(&archive, &trust.profile())
            .expect("verified replay")
            .phase(),
        ReplayPhase::Completed
    );
    let mut changed = original;
    changed.generation = RuntimeGenerationId::new(999).expect("foreign generation");
    let trust = configured(changed);
    assert!(matches!(
        trust
            .reader()
            .replay::<1, 64, 8, 64, 1>(&archive, &trust.profile()),
        Err(VisualEpisodeReadError::Generation { .. })
    ));
    let mut changed = original;
    changed.owner = StateSourceId::from_u128(999);
    let trust = configured(changed);
    assert!(matches!(
        trust
            .reader()
            .replay::<1, 64, 8, 64, 1>(&archive, &trust.profile()),
        Err(VisualEpisodeReadError::Replay(_))
    ));
    let mut changed = original;
    let mut spec = changed.visual.calibration.spec();
    spec.version = StateVersion::new(2);
    changed.visual.calibration =
        PlanarImageCalibration::new(spec).expect("valid alternative config");
    let trust = configured(changed);
    assert!(matches!(
        trust
            .reader()
            .replay::<1, 64, 8, 64, 1>(&archive, &trust.profile()),
        Err(VisualEpisodeReadError::Replay(_))
    ));
}

#[test]
fn actual_visual_replay_entry_rejects_bad_arguments_config_identity_and_archive() {
    let Some(example) = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE") else {
        return;
    };
    let Some(fixture) = native_fixture(Scenario::Normal) else {
        return;
    };
    let archive = visual_archive_members(
        &fixture,
        runtime(),
        generation(),
        EpisodeId::from_u128(721),
        false,
    )
    .expect("actual native artifact");
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("host clock")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-visual-command-{}-{:?}-{unique}.pb",
        std::process::id(),
        std::thread::current().id()
    ));
    let config_path = path.with_extension("trust.pb");
    let missing = path.with_extension("absent.pb");
    let bytes = archive.encode().expect("sealed native bytes");
    let data = independent_trust_data(&fixture.visual_profile);
    save_new_visual_file(&path, &bytes);
    save_new_visual_file(
        &config_path,
        &encode_visual_replay_trust(&data).expect("reviewed config"),
    );
    let run = |archive: &std::path::Path| {
        std::process::Command::new(&example)
            .arg("--visual")
            .arg(archive)
            .arg("--trust")
            .arg(&config_path)
            .output()
            .expect("actual replay entry")
    };
    let success = run(&path);
    assert!(success.status.success());
    assert!(String::from_utf8_lossy(&success.stdout).contains("visual_replay=Completed"));
    assert_visual_entry_arguments(&example);
    fs::write(&config_path, [0_u8]).expect("owned malformed config");
    assert_visual_entry_rejection(&run(&missing), "configuration validation");
    assert_visual_config_mismatches(&run, &path, &config_path, &data);
    fs::write(
        &config_path,
        encode_visual_replay_trust(&data).expect("original config"),
    )
    .expect("owned config");
    let updated = native_fixture(Scenario::SceneUpdated).expect("required native update fixture");
    let updated_archive = visual_archive_members(
        &updated,
        runtime(),
        generation(),
        EpisodeId::from_u128(721),
        false,
    )
    .expect("actual recorded source update and Stop");
    let truncated = truncated_visual_source_archive(&updated_archive);
    fs::write(
        &path,
        truncated
            .encode()
            .expect("resealed structurally valid truncation"),
    )
    .expect("owned incomplete source");
    assert_visual_entry_rejection(&run(&path), "joint visual replay");
    let mut corrupted = bytes.clone();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 1;
    fs::write(&path, corrupted).expect("owned corrupted archive");
    assert_visual_entry_rejection(&run(&path), "episode reading");
    fs::remove_file(path).expect("remove owned episode");
    fs::remove_file(config_path).expect("remove owned config");
    println!(
        "native_visual_replay_rejections=true arguments=true config_first=true identity=true profile=true truncation=true corruption=true"
    );
}

fn assert_visual_entry_arguments(example: &std::ffi::OsStr) {
    for args in [
        vec!["--visual"],
        vec!["--visual", "missing", "--config", "missing"],
        vec!["--visual", "missing", "--trust", "missing", "extra"],
        vec!["--visual", "missing", "--trust", "missing", "--output"],
        vec![
            "--visual",
            "missing",
            "--trust",
            "missing",
            "--outputs",
            "missing",
        ],
        vec![
            "--visual", "missing", "--trust", "missing", "--output", "missing", "extra",
        ],
    ] {
        assert_visual_entry_rejection(
            &std::process::Command::new(example)
                .args(args)
                .output()
                .expect("argument check"),
            "usage:",
        );
    }
}

fn save_new_visual_file(path: &std::path::Path, bytes: &[u8]) {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .expect("owned fresh file");
    file.write_all(bytes).expect("save");
    file.sync_all().expect("sync");
}
fn assert_visual_entry_rejection(result: &std::process::Output, stage: &str) {
    assert!(!result.status.success(), "invalid request must fail");
    assert!(
        result.stdout.is_empty(),
        "invalid input cannot print verified outcome"
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains(stage),
        "stderr={}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn truncated_visual_source_archive(
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
) -> VisualEpisodeArchive<64, 8, 64, 1> {
    let physical = archive.world().execution();
    let source = archive.world().source();
    let first_commit = source
        .events()
        .iter()
        .position(|event| event.kind() == ExecutionEventKind::WorldFrameCommitted)
        .expect("complete first frame");
    assert!(
        first_commit + 1 < source.events().len(),
        "actual later frame must exist"
    );
    let events = source.events()[..=first_commit].to_vec();
    let world = WorldEpisodeArchive::new(
        EpisodeArchive::new(
            runtime(),
            generation(),
            physical.events().to_vec(),
            physical.events().len() as u64,
            None,
        )
        .expect("unchanged physical history"),
        WorldSourceArchive::new(runtime(), generation(), events.clone(), events.len() as u64)
            .expect("structurally valid truncated source with substituted count"),
    )
    .expect("same identity world bundle");
    let calibration = archive.calibration();
    VisualEpisodeArchive::new(
        world,
        CalibrationSourceArchive::new(
            runtime(),
            generation(),
            StateSourceId::from_u128(720),
            calibration.events().to_vec(),
            calibration.events().len() as u64,
        )
        .expect("unchanged calibration"),
    )
    .expect("sealed three-stream artifact")
}

fn assert_visual_config_mismatches(
    run: &impl Fn(&std::path::Path) -> std::process::Output,
    path: &std::path::Path,
    config_path: &std::path::Path,
    data: &VisualReplayTrustData,
) {
    for changed in [
        {
            let mut value = *data;
            value.generation = RuntimeGenerationId::new(999).expect("foreign");
            value
        },
        {
            let mut value = *data;
            value.owner = StateSourceId::from_u128(999);
            value
        },
        {
            let mut value = *data;
            let mut spec = value.visual.calibration.spec();
            spec.version = StateVersion::new(2);
            value.visual.calibration =
                PlanarImageCalibration::new(spec).expect("alternative calibration");
            value
        },
    ] {
        fs::write(
            config_path,
            encode_visual_replay_trust(&changed).expect("valid independent config"),
        )
        .expect("owned configured input");
        let stage = if changed.visual.calibration == data.visual.calibration {
            "episode reading"
        } else {
            "joint visual replay"
        };
        assert_visual_entry_rejection(&run(path), stage);
    }
}

fn verify_archived_raw_rerun(
    fixture: &Fixture,
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
    path: &std::path::Path,
) {
    let Some(library) = native_library() else {
        panic!("native qualifier lost its configured library");
    };
    let ExecutionEventPayload::WorldVisualPublicationBound { publication } =
        archive.world().execution().events()[0].payload()
    else {
        panic!("archive must retain its original publication");
    };
    let directory = path.with_extension("raw");
    std::fs::create_dir(&directory).expect("owned new temporary raw directory");
    fixture
        .raw
        .write_files_in(&directory)
        .expect("save/sync/close digest-named raw files");
    let captured_at = reopen_input_capture(fixture, archive, &publication, path);
    let recording = OnnxVisionRecording::read_publication_files(
        &publication,
        &fixture.visual_profile,
        captured_at,
        &directory,
    )
    .expect("resolve archived references to reopened exact raw files");
    assert_eq!(recording.request(), fixture.raw.request());
    let mut backend = OnnxVisionBackend::new(
        config(library, resources().join("landmark_rgb_v1.onnx"), known()),
        recording,
        time(0),
        time(1),
    )
    .expect("offline retained backend");
    let expected = fixture
        .output_recorder
        .seal(archive.world().execution())
        .expect("original output episode association");
    let expected = expected.iter().next().expect("original output metadata");
    assert_eq!(expected.output_digest(), fixture.probabilities.digest());
    assert_replay_preflight(&mut backend, fixture, &publication);
    backend
        .load(descriptor(MODEL_SHA, 49152))
        .expect("frozen model reload");
    assert!(matches!(
        backend.replay_recorded(
            &publication,
            &fixture.visual_profile,
            &fixture.probabilities
        ),
        Err(OnnxVisionReplayError::Inference(_))
    ));
    backend
        .validate(descriptor(MODEL_SHA, 49152), time(3), time(70))
        .expect("independent known-image gate");
    let replay = backend
        .replay_recorded(
            &publication,
            &fixture.visual_profile,
            &fixture.probabilities,
        )
        .expect("public adapter exact native output and interpreted replay");
    assert_eq!(replay.publication(), &publication);
    assert_eq!(replay.captured_at(), captured_at);
    verify_archived_model_output(fixture, archive, path, replay.probabilities());
    assert_replay_mismatch(&mut backend, fixture, &publication);
    assert_replay_interpretation(&mut backend, fixture, &publication);
    println!(
        "native_visual_replay_adapter=true exact_request=true known_answer_required=true all_output_bits=true complete_projection=true named_rejections=true"
    );
    backend.unload().expect("offline model unload");
    drop(backend);
    let files: Vec<_> = std::fs::read_dir(&directory)
        .expect("owned directory")
        .map(|entry| entry.expect("owned entry").path())
        .collect();
    assert_eq!(files.len(), 2);
    for file in files {
        std::fs::remove_file(file).expect("remove owned digest-named raw file");
    }
    std::fs::remove_dir(directory).expect("remove owned empty temporary raw directory");
    eprintln!(
        "native_visual_archive_raw_join=true saved_closed_reopened=true original_request=true projection_matches=true"
    );
}

fn assert_replay_preflight(
    backend: &mut OnnxVisionBackend<OnnxVisionRecording>,
    fixture: &Fixture,
    publication: &WorldVisualPublication,
) {
    let mut profile = fixture.visual_profile;
    profile.preparer_source = StateSourceId::from_u128(999);
    let error = backend
        .replay_recorded(publication, &profile, &fixture.probabilities)
        .expect_err("independent profile before unloaded/native state");
    assert!(matches!(error, OnnxVisionReplayError::Profile(_)));
    assert!(std::error::Error::source(&error).is_some());
    assert!(matches!(
        backend.replay_recorded(publication, &fixture.visual_profile, &fixture.probabilities),
        Err(OnnxVisionReplayError::RequestMismatch)
    ));
}
fn assert_replay_mismatch(
    backend: &mut OnnxVisionBackend<OnnxVisionRecording>,
    fixture: &Fixture,
    publication: &WorldVisualPublication,
) {
    let reordered = reverse_publication_fields(publication);
    assert!(matches!(
        backend.replay_recorded(&reordered, &fixture.visual_profile, &fixture.probabilities),
        Err(OnnxVisionReplayError::RequestMismatch)
    ));
    let mut values = *fixture.probabilities.values();
    values[0] = if values[0] == 0.0 { 0.5 } else { 0.0 };
    let changed = OnnxVisionProbabilities::new(values).expect("coherent one-pixel substitution");
    let error = backend
        .replay_recorded(publication, &fixture.visual_profile, &changed)
        .expect_err("complete output must match, not only a coordinate");
    assert!(matches!(
        error,
        OnnxVisionReplayError::Output(OnnxVisionOutputError::RerunMismatch)
    ));
    assert!(std::error::Error::source(&error).is_some());
}

fn assert_replay_interpretation(
    backend: &mut OnnxVisionBackend<OnnxVisionRecording>,
    fixture: &Fixture,
    original: &WorldVisualPublication,
) {
    let rebuild = |projection, completed_at| {
        WorldVisualPublication::new(
            original.selection(),
            original.input(),
            projection,
            original.artifact(),
            original.fields(),
            completed_at,
            original.published_at(),
        )
        .expect("coherent alternative publication")
    };
    let early = rebuild(original.projection(), original.input().requested_at());
    let error = backend
        .replay_recorded(&early, &fixture.visual_profile, &fixture.probabilities)
        .expect_err("retention after substituted completion");
    assert!(matches!(error, OnnxVisionReplayError::Time(_)));
    assert!(std::error::Error::source(&error).is_some());
    let projection = original.projection();
    let detection = projection.detection();
    let detection = LandmarkPixelDetection::new(
        detection.bounds(),
        detection.area() - 1,
        detection.centroid(),
        detection.confidence(),
    )
    .expect("coherent changed component area");
    let projection = VisualProjectionEvidence::new(
        projection.preparation(),
        projection.calibration(),
        detection,
        projection.record(),
        projection.processed_at(),
    )
    .expect("same point and valid domain evidence");
    let changed = rebuild(projection, original.completed_at());
    assert!(matches!(
        backend.replay_recorded(&changed, &fixture.visual_profile, &fixture.probabilities),
        Err(OnnxVisionReplayError::ProjectionMismatch)
    ));
}

fn reopen_input_capture(
    fixture: &Fixture,
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
    publication: &WorldVisualPublication,
    path: &std::path::Path,
) -> Timestamp {
    let physical = archive.world().execution();
    let capture = VisualInputCaptureArchive::new(physical, publication, fixture.raw.captured_at())
        .expect("original input retention joined to exact episode");
    let capture_path = path.with_extension("input-capture.pb");
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&capture_path)
            .expect("new owned capture metadata");
        capture.write_to(&mut file).expect("save capture time");
        file.sync_all().expect("capture time sync");
    }
    let reopened = VisualInputCaptureArchive::read_from(
        &mut fs::File::open(&capture_path).expect("fresh capture reader"),
    )
    .expect("reopen original capture time");
    reopened
        .validate_episode(physical)
        .expect("exact episode before raw I/O");
    assert_eq!(reopened, capture);
    let foreign = EpisodeArchive::<64, 1>::new(
        RuntimeId::new(999).expect("foreign runtime"),
        generation(),
        physical.events().to_vec(),
        physical.events().len() as u64,
        None,
    )
    .expect("structural foreign physical archive");
    assert!(matches!(
        reopened.validate_episode(&foreign),
        Err(VisualInputCaptureError::Identity)
    ));
    assert!(matches!(
        reopened.validate_publication(&reverse_publication_fields(publication)),
        Err(VisualInputCaptureError::Publication)
    ));
    for at in [
        time(19),
        time(33),
        Timestamp::from_nanos(ClockDomain::monotonic(999).expect("clock"), 21),
    ] {
        assert!(matches!(
            VisualInputCaptureArchive::new(physical, publication, at),
            Err(VisualInputCaptureError::Time(_))
        ));
    }
    fs::remove_file(capture_path).expect("remove owned capture metadata");
    println!(
        "native_visual_input_capture=true saved_closed_reopened=true historical_time_preserved=true identity_publication_time_rejected=true"
    );
    reopened.captured_at()
}

#[test]
fn raw_episode_reconstruction_preserves_field_order_and_rejects_profile_or_file_substitution() {
    let Some(library) = native_library() else {
        return;
    };
    let fixture = fixture(library, 2_400_000_000, 128);
    let reordered = reverse_publication_fields(&fixture.origin);
    let restored =
        OnnxVisionRecording::request_from_publication(&reordered, &fixture.visual_profile)
            .expect("restore unchanged order");
    assert_eq!(
        ModelStateTransportInput::from_input(restored.input()).expect("original transport"),
        reordered.input()
    );
    assert_eq!(
        restored.payload().preparation(),
        fixture.raw.request().payload().preparation()
    );
    assert_raw_profile_rejections(&fixture);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("nonce")
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("kinetra-raw-join-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&directory).expect("owned new raw directory");
    fixture
        .raw
        .write_files_in(&directory)
        .expect("fixed digest-named files");
    assert!(
        matches!(fixture.raw.write_files_in(&directory), Err(OnnxVisionRecordingError::Io { kind: BulkDataKind::Image, source }) if source.kind() == std::io::ErrorKind::AlreadyExists)
    );
    let recording = OnnxVisionRecording::read_publication_files(
        &reordered,
        &fixture.visual_profile,
        time(21),
        &directory,
    )
    .expect("existing files were not overwritten");
    assert_eq!(recording.request(), &restored);
    assert!(matches!(
        OnnxVisionRecording::read_publication_files(
            &fixture.origin,
            &fixture.visual_profile,
            time(85),
            std::path::Path::new("/kinetra-deliberately-missing-raw-directory")
        ),
        Err(OnnxVisionRecordingError::Deadline)
    ));
    let files: Vec<_> = std::fs::read_dir(&directory)
        .expect("own files")
        .map(|entry| entry.expect("entry").path())
        .collect();
    assert_eq!(files.len(), 2);
    let image = files
        .iter()
        .find(|p| p.extension().is_some_and(|e| e == "rgb"))
        .expect("digest-named image");
    let mut bytes = std::fs::read(image).expect("own bytes");
    bytes[0] ^= 1;
    std::fs::write(image, bytes).expect("corrupt own fixture");
    let rejected = OnnxVisionRecording::read_publication_files(
        &fixture.origin,
        &fixture.visual_profile,
        time(21),
        &directory,
    );
    for file in files {
        std::fs::remove_file(file).expect("own file cleanup");
    }
    std::fs::remove_dir(directory).expect("owned empty directory cleanup");
    assert!(matches!(
        rejected,
        Err(OnnxVisionRecordingError::Payload(
            OnnxVisionPayloadError::DigestMismatch
        ))
    ));
    eprintln!(
        "native_visual_archive_raw_rejections=true original_field_order=true profile_before_io=true no_overwrite=true wrong_bytes=true"
    );
}

fn assert_raw_profile_rejections(fixture: &Fixture) {
    for change in 0..4 {
        let mut profile = fixture.visual_profile;
        match change {
            0 => profile.model = descriptor([9; 32], 49152),
            1 => profile.camera_source = StateSourceId::from_u128(999),
            2 => profile.fields.swap(0, 1),
            _ => profile.preparer_source = StateSourceId::from_u128(999),
        }
        let (mut image, mut tensor) = (Cursor::new(vec![0; 12288]), Cursor::new(vec![0; 49152]));
        let error = OnnxVisionRecording::read_publication_from(
            &fixture.origin,
            &profile,
            time(21),
            &mut image,
            &mut tensor,
        )
        .expect_err("independent profile substitution");
        assert!(std::error::Error::source(&error).is_some());
        assert!(matches!(error, OnnxVisionRecordingError::Publication(_)));
        assert_eq!((image.position(), tensor.position()), (0, 0));
        assert!(matches!(
            OnnxVisionRecording::read_publication_files(
                &fixture.origin,
                &profile,
                time(21),
                std::path::Path::new("/kinetra-deliberately-missing-raw-directory")
            ),
            Err(OnnxVisionRecordingError::Publication(_))
        ));
    }
}

fn reverse_publication_fields(origin: &WorldVisualPublication) -> WorldVisualPublication {
    let original = origin.input();
    let mut fields = original.state().fields();
    fields.swap(0, 1);
    let state = ModelStateTransportLineage::new(original.state().at(), 2, fields)
        .expect("same fields, original reversed order");
    let input = ModelStateTransportInput::new(
        original.model_id(),
        original.model_revision(),
        original.inference_id(),
        original.execution_id(),
        original.requested_at(),
        original.deadline(),
        state,
    )
    .expect("original envelope");
    WorldVisualPublication::new(
        origin.selection(),
        input,
        origin.projection(),
        origin.artifact(),
        origin.fields(),
        origin.completed_at(),
        origin.published_at(),
    )
    .expect("role identities are independent of table order")
}

fn verify_archived_model_output(
    fixture: &Fixture,
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
    path: &std::path::Path,
    rerun: &OnnxVisionProbabilities,
) {
    let physical = archive.world().execution();
    let outputs = fixture
        .output_recorder
        .seal(physical)
        .expect("complete producer metadata joins physical episode");
    assert_eq!(outputs.len(), 1);
    let metadata = *outputs.iter().next().expect("original model output record");
    let metadata_path = path.with_extension("output.pb");
    let output_path = path.with_extension("output.f32le");
    {
        let create = |path: &std::path::Path| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .expect("owned new output file")
        };
        let (mut file, mut data) = (create(&metadata_path), create(&output_path));
        metadata
            .write_to(&mut file)
            .expect("bound output metadata save");
        fixture
            .probabilities
            .write_to(&mut data)
            .expect("complete native probability tensor save");
        file.sync_all().expect("metadata sync");
        data.sync_all().expect("raw output sync");
    }
    let profile =
        VisualEpisodeReplayProfile::new(fixture.profile, verifier(), fixture.visual_profile);
    let binding = VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(720))
        .expect("independent reader identity")
        .read_output::<1, 64, 8, 64, 1>(
            archive,
            &profile,
            &mut std::fs::File::open(&metadata_path).expect("fresh metadata file"),
        )
        .expect("SDK joint replay then exact output binding");
    let reopened = *binding.metadata();
    assert!(matches!(
        binding.replay().phase(),
        ReplayPhase::Completed | ReplayPhase::Terminal
    ));
    let probabilities = OnnxVisionProbabilities::read_from(
        &mut std::fs::File::open(&output_path).expect("fresh raw output file"),
        reopened.output_digest(),
    )
    .expect("reopened exact output hash and complete values");
    probabilities
        .verify_exact(rerun)
        .expect("every original output bit matches actual native rerun");
    assert_eq!(reopened, metadata);
    assert_eq!(reopened.publication(), &fixture.origin);
    assert_output_metadata_rejections(&metadata, physical);
    assert_sdk_output_rejections(
        fixture,
        archive,
        &metadata.encode().expect("output metadata"),
    );
    assert_output_recorder_boundaries(fixture, physical);
    assert_actual_visual_output_entry(fixture, archive, path, &metadata_path, &metadata);

    std::fs::remove_file(metadata_path).expect("remove owned output metadata");
    std::fs::remove_file(output_path).expect("remove owned probability file");
    eprintln!(
        "native_visual_complete_output=true saved_closed_reopened=true episode_bound=true rerun_bit_exact_pixels=4096"
    );
}

fn assert_actual_visual_output_entry(
    fixture: &Fixture,
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
    path: &std::path::Path,
    metadata_path: &std::path::Path,
    metadata: &VisualModelOutputArchive,
) {
    let Some(example) = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE") else {
        return;
    };
    let trust_path = path.with_extension("trust.pb");
    let missing = path.with_extension("absent-output.pb");
    let run = |trust: &std::path::Path, output: &std::path::Path| {
        std::process::Command::new(&example)
            .arg("--visual")
            .arg(path)
            .arg("--trust")
            .arg(trust)
            .arg("--output")
            .arg(output)
            .output()
            .expect("actual output binding entry")
    };
    let success = run(&trust_path, metadata_path);
    assert!(
        success.status.success(),
        "{}",
        String::from_utf8_lossy(&success.stderr)
    );
    let text = String::from_utf8_lossy(&success.stdout);
    assert!(text.contains("output_episode_binding=verified"));
    let mut digest = String::with_capacity(64);
    for byte in metadata.output_digest().as_bytes() {
        use std::fmt::Write;
        write!(&mut digest, "{byte:02x}").expect("hex digest");
    }
    assert!(text.contains(&format!("output_sha256={digest}")));
    assert!(text.contains("raw_output=not_evaluated native_rerun=not_evaluated"));
    assert_visual_entry_rejection(&run(&trust_path, &missing), "output metadata open");
    let bytes = metadata.encode().expect("original metadata");
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    fs::write(metadata_path, corrupt).expect("owned corrupt metadata");
    assert_visual_entry_rejection(&run(&trust_path, metadata_path), "output metadata binding");
    let physical = archive.world().execution();
    let foreign = EpisodeArchive::<64, 1>::new(
        RuntimeId::new(999).expect("foreign runtime"),
        generation(),
        physical.events().to_vec(),
        physical.events().len() as u64,
        None,
    )
    .expect("structural foreign envelope");
    let foreign =
        VisualModelOutputArchive::new(&foreign, metadata.publication(), metadata.output_digest())
            .expect("internally valid foreign metadata");
    fs::write(metadata_path, foreign.encode().expect("foreign encoding"))
        .expect("owned foreign metadata");
    assert_visual_entry_rejection(&run(&trust_path, metadata_path), "output metadata binding");
    fs::write(metadata_path, bytes).expect("restore original owned metadata");
    let changed_path = path.with_extension("output-wrong-trust.pb");
    let mut changed = independent_trust_data(&fixture.visual_profile);
    changed.runtime = RuntimeId::new(999).expect("foreign trust runtime");
    save_new_visual_file(
        &changed_path,
        &encode_visual_replay_trust(&changed).expect("foreign trust"),
    );
    assert_visual_entry_rejection(&run(&changed_path, &missing), "episode reading");
    changed = independent_trust_data(&fixture.visual_profile);
    changed.visual.preparer_source = StateSourceId::from_u128(999);
    fs::write(
        &changed_path,
        encode_visual_replay_trust(&changed).expect("wrong profile"),
    )
    .expect("owned changed profile");
    assert_visual_entry_rejection(&run(&changed_path, &missing), "joint visual replay");
    fs::write(&changed_path, [0_u8]).expect("owned malformed trust");
    assert_visual_entry_rejection(&run(&changed_path, &missing), "configuration validation");
    fs::remove_file(changed_path).expect("remove owned foreign trust");
    println!(
        "native_visual_output_command=true bound=true corruption_rejected=true foreign_episode_rejected=true trust_before_output_open=true"
    );
}

fn assert_output_metadata_rejections(
    metadata: &VisualModelOutputArchive,
    physical: &EpisodeArchive<64, 1>,
) {
    for (runtime, generation) in [
        (RuntimeId::new(999).expect("runtime"), physical.generation()),
        (
            physical.runtime_id(),
            RuntimeGenerationId::new(999).expect("generation"),
        ),
    ] {
        let foreign = EpisodeArchive::<64, 1>::new(
            runtime,
            generation,
            physical.events().to_vec(),
            physical.events().len() as u64,
            None,
        )
        .expect("structural foreign envelope");
        assert!(matches!(
            metadata.validate_episode(&foreign),
            Err(VisualModelOutputArchiveError::Identity)
        ));
    }
    let changed = reverse_publication_fields(metadata.publication());
    assert!(matches!(
        VisualModelOutputArchive::new(physical, &changed, metadata.output_digest()),
        Err(VisualModelOutputArchiveError::Publication)
    ));
    let mut encoded = metadata.encode().expect("metadata encoding");
    let last = encoded.len() - 1;
    encoded[last] ^= 1;
    assert!(matches!(
        VisualModelOutputArchive::decode(&encoded),
        Err(VisualModelOutputArchiveError::Format)
    ));
}

fn assert_sdk_output_rejections(
    fixture: &Fixture,
    archive: &VisualEpisodeArchive<64, 8, 64, 1>,
    bytes: &[u8],
) {
    struct FailedOutputReader;
    impl std::io::Read for FailedOutputReader {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("output reader unavailable"))
        }
    }
    let profile =
        VisualEpisodeReplayProfile::new(fixture.profile, verifier(), fixture.visual_profile);
    for reader in [
        VisualEpisodeReader::new(
            RuntimeId::new(999).expect("foreign runtime"),
            generation(),
            StateSourceId::from_u128(720),
        )
        .expect("reader"),
        VisualEpisodeReader::new(
            runtime(),
            RuntimeGenerationId::new(999).expect("foreign generation"),
            StateSourceId::from_u128(720),
        )
        .expect("reader"),
        VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(999))
            .expect("foreign owner reader"),
    ] {
        let mut input = Cursor::new(bytes);
        assert!(
            reader
                .read_output::<1, 64, 8, 64, 1>(archive, &profile, &mut input)
                .is_err()
        );
        assert_eq!(input.position(), 0);
    }
    let reader = VisualEpisodeReader::new(runtime(), generation(), StateSourceId::from_u128(720))
        .expect("expected identity");
    let mut changed = fixture.visual_profile;
    changed.preparer_source = StateSourceId::from_u128(999);
    let profile = VisualEpisodeReplayProfile::new(fixture.profile, verifier(), changed);
    let mut input = Cursor::new(bytes);
    assert!(matches!(
        reader.read_output::<1, 64, 8, 64, 1>(archive, &profile, &mut input),
        Err(VisualEpisodeReadError::Replay(_))
    ));
    assert_eq!(input.position(), 0);
    let profile =
        VisualEpisodeReplayProfile::new(fixture.profile, verifier(), fixture.visual_profile);
    let physical = archive.world().execution();
    let foreign = EpisodeArchive::<64, 1>::new(
        RuntimeId::new(999).expect("foreign envelope"),
        physical.generation(),
        physical.events().to_vec(),
        physical.events().len() as u64,
        None,
    )
    .expect("structural foreign episode");
    let metadata =
        VisualModelOutputArchive::new(&foreign, &fixture.origin, fixture.probabilities.digest())
            .expect("foreign bound output");
    let foreign_bytes = metadata
        .encode()
        .expect("independently valid foreign metadata");
    assert!(matches!(
        reader.read_output::<1, 64, 8, 64, 1>(archive, &profile, &mut foreign_bytes.as_slice()),
        Err(VisualEpisodeReadError::Output(
            VisualModelOutputArchiveError::Identity
        ))
    ));
    let error = reader
        .read_output::<1, 64, 8, 64, 1>(archive, &profile, &mut FailedOutputReader)
        .expect_err("output I/O failure after joint replay");
    let nested = std::error::Error::source(&error).expect("metadata error source");
    assert!(
        nested
            .source()
            .expect("original I/O source")
            .to_string()
            .contains("output reader unavailable")
    );
    let mut broken = bytes.to_vec();
    let last = broken.len() - 1;
    broken[last] ^= 1;
    let error = reader
        .read_output::<1, 64, 8, 64, 1>(archive, &profile, &mut broken.as_slice())
        .expect_err("corrupt output");
    assert!(matches!(error, VisualEpisodeReadError::Output(_)));
    assert!(std::error::Error::source(&error).is_some());
    eprintln!(
        "native_sdk_output_binding=true identity_profile_before_io=true nested_output_error=true"
    );
}
fn assert_output_recorder_boundaries(fixture: &Fixture, physical: &EpisodeArchive<64, 1>) {
    let new = || VisualOutputRecorder::new(&fixture.visual_profile, 1).expect("one bounded slot");
    for capacity in [0, MAX_VISUAL_OUTPUT_RECORDS + 1] {
        assert!(matches!(
            VisualOutputRecorder::new(&fixture.visual_profile, capacity),
            Err(VisualOutputRecordingError::Capacity)
        ));
    }
    let mut recorder = new();
    assert!(recorder.is_empty());
    assert!(matches!(
        recorder.seal(physical),
        Err(VisualOutputRecordingError::Incomplete)
    ));
    let digest = fixture.probabilities.digest();
    recorder
        .record(&fixture.origin, digest)
        .expect("first publication");
    recorder
        .record(&fixture.origin, digest)
        .expect("identical repeat is idempotent");
    assert_eq!(recorder.len(), 1);
    assert_eq!(recorder.seal(physical).expect("complete").len(), 1);
    let substituted = WorldVisualPublication::new(
        fixture.origin.selection(),
        fixture.origin.input(),
        fixture.origin.projection(),
        ModelArtifactDigest::from_bytes([9; 32]),
        fixture.origin.fields(),
        fixture.origin.completed_at(),
        fixture.origin.published_at(),
    )
    .expect("different structurally valid artifact");
    assert!(matches!(
        recorder.record(&substituted, digest),
        Err(VisualOutputRecordingError::Profile(_))
    ));
    assert_eq!(recorder.len(), 1);
    assert_eq!(
        recorder
            .seal(physical)
            .expect("profile failure preserved original valid recording")
            .len(),
        1
    );
    assert!(matches!(
        recorder.record(&fixture.origin, BulkDataDigest::from_bytes([9; 32])),
        Err(VisualOutputRecordingError::Conflict)
    ));
    assert!(matches!(
        recorder.seal(physical),
        Err(VisualOutputRecordingError::Incomplete)
    ));
    let different = different_publication_inference(&fixture.origin);
    let mut full = new();
    full.record(&fixture.origin, digest).expect("full slot");
    assert!(matches!(
        full.record(&different, digest),
        Err(VisualOutputRecordingError::Full)
    ));
    assert_eq!(full.len(), 1);
    assert!(matches!(
        full.seal(physical),
        Err(VisualOutputRecordingError::Incomplete)
    ));
    let mut maximum = VisualOutputRecorder::new(&fixture.visual_profile, MAX_VISUAL_OUTPUT_RECORDS)
        .expect("inclusive maximum capacity");
    maximum
        .record(&fixture.origin, digest)
        .expect("maximum recorder");
    let outputs = maximum
        .seal(physical)
        .expect("maximum recorder seals exact subset of allocated slots");
    assert!(!outputs.is_empty());
    let mut extra =
        VisualOutputRecorder::new(&fixture.visual_profile, 2).expect("two bounded slots");
    extra
        .record(&fixture.origin, digest)
        .expect("original publication");
    extra
        .record(&different, digest)
        .expect("extra valid publication");
    assert!(matches!(
        extra.seal(physical),
        Err(VisualOutputRecordingError::Archive(
            VisualModelOutputArchiveError::Publication
        ))
    ));
    let mut wrong = new();
    wrong
        .record(&different, digest)
        .expect("other valid inference");
    assert!(matches!(
        wrong.seal(physical),
        Err(VisualOutputRecordingError::MissingOutput)
    ));
    eprintln!(
        "native_output_recorder=true bounded=true duplicate_idempotent=true conflict_capacity_latch_loss=true missing_output_rejected=true"
    );
}

fn different_publication_inference(publication: &WorldVisualPublication) -> WorldVisualPublication {
    let original = publication.input();
    let input = ModelStateTransportInput::new(
        original.model_id(),
        original.model_revision(),
        InferenceId::from_u128(999),
        original.execution_id(),
        original.requested_at(),
        original.deadline(),
        original.state(),
    )
    .expect("different original inference");
    WorldVisualPublication::new(
        publication.selection(),
        input,
        publication.projection(),
        publication.artifact(),
        publication.fields(),
        publication.completed_at(),
        publication.published_at(),
    )
    .expect("independently valid different inference")
}
