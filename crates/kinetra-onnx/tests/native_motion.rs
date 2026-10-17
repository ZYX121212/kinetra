//! Native ONNX Runtime validation for the reproducible motion fixture.

use std::{
    num::NonZeroU16,
    path::PathBuf,
    time::{Duration, Instant},
};

use kinetra_core::{
    BoundModelStateInput, BulkDataDescriptor, BulkDataDigest, BulkDataHandle, BulkDataKind,
    BulkDataNamespace, BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape, ClockDomain,
    ExecutionId, FrameId, InferenceId, IntentId, ModelArtifactDigest, ModelBackendFailure,
    ModelBackendId, ModelDescriptor, ModelExecutionTargetId, ModelFallback, ModelInferenceOutcome,
    ModelLatencyContract, ModelRevision, ModelRuntimeRequirements, ModelStateInput, MotionAction,
    MotionIntent, MotionModelInput, PlanarPose, PolicyId, StateFieldId, StateFieldLineage,
    StateSnapshot, StateSourceId, StateVersion, StateViewBinding, StateViewLineage, Timestamp,
};
use kinetra_onnx::{
    OnnxFixedStateBackend, OnnxMotionBackend, OnnxMotionConfig, OnnxStateTensorPayload,
    OnnxTensorElementType, OnnxTensorReader,
};
use kinetra_runtime::{ModelLoadTiming, MotionInferenceRunner};

const BACKEND: ModelBackendId = ModelBackendId::from_u128(1);
const BODY: FrameId = FrameId::from_u128(2);
const HEALTH_SOURCE: StateSourceId = StateSourceId::from_u128(3);
const MAP: FrameId = FrameId::from_u128(4);
const TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(5);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn artifact_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/motion_delta_v1.onnx")
}

fn descriptor() -> ModelDescriptor {
    ModelDescriptor::new(
        kinetra_core::ModelId::from_u128(6),
        ModelRevision::new(1).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([
            0x12, 0xaa, 0xef, 0xeb, 0x37, 0x3a, 0x15, 0xa2, 0x3d, 0xcb, 0xff, 0x24, 0xf2, 0xdc,
            0xdb, 0xdc, 0x37, 0xbe, 0x0f, 0x3b, 0x65, 0xea, 0xb6, 0x51, 0xb9, 0x05, 0x80, 0x85,
            0xe8, 0x3d, 0x47, 0xb4,
        ]),
        BACKEND,
        PolicyId::from_u128(7),
        24,
        12,
        1,
        ModelLatencyContract::new(Duration::from_millis(5)).expect("fixture latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            16 * 1024 * 1024,
            TARGET,
        )
        .expect("fixture memory is non-zero"),
        ModelFallback::new(PolicyId::from_u128(8)),
    )
    .expect("fixture descriptor is coherent")
}

fn motion_config(runtime_library: String) -> OnnxMotionConfig {
    OnnxMotionConfig::new(
        runtime_library,
        artifact_path(),
        BACKEND,
        TARGET,
        BODY,
        HEALTH_SOURCE,
        "motion_input",
        "motion_output",
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        1.0e-6,
    )
    .expect("fixture adapter configuration is valid")
}

fn loaded_runner(runtime_library: String) -> MotionInferenceRunner<OnnxMotionBackend, 2> {
    let config = motion_config(runtime_library);
    let backend = OnnxMotionBackend::new(config, time(0), time(1))
        .expect("backend construction performs no native load");
    let mut runner = MotionInferenceRunner::<_, 2>::new(descriptor(), backend)
        .expect("receipt capacity is non-zero");
    runner
        .load_and_validate(
            ModelLoadTiming::new(time(1), time(2), time(3), time(4), time(100))
                .expect("load timing is ordered"),
        )
        .expect("native fixture loads and validates");
    runner
}

#[derive(Debug)]
struct FixtureTensorReader {
    bytes: [u8; 24],
    reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl OnnxTensorReader for FixtureTensorReader {
    fn read_into(
        &mut self,
        _reference: kinetra_core::BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        self.reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        destination.copy_from_slice(&self.bytes);
        Ok(self.bytes.len())
    }
}

fn state_payload() -> OnnxStateTensorPayload<1> {
    state_payload_with_valid_until(100)
}

fn state_payload_with_valid_until(valid_until: u64) -> OnnxStateTensorPayload<1> {
    let binding = StateViewBinding::new(StateViewLineage::new(
        time(10),
        [StateFieldLineage::new(
            StateFieldId::from_u128(20),
            StateSourceId::from_u128(21),
            StateVersion::new(1),
            time(0),
            time(100),
        )],
    ))
    .expect("fixture state binding is valid");
    let descriptor = BulkDataDescriptor::new(
        BulkDataHandle::new(1, 1).expect("fixture handle is valid"),
        BulkDataKind::Tensor,
        BulkDataSchemaRevision::new(1).expect("fixture schema is non-zero"),
        24,
        BulkDataShape::new(2, [1, 6, 0, 0]).expect("fixture tensor shape is valid"),
        StateSourceId::from_u128(21),
        time(10),
        time(valid_until),
        StateVersion::new(1),
        BulkDataDigest::from_bytes([8; 32]),
        Some(FrameId::from_u128(4)),
    )
    .expect("fixture tensor descriptor is valid");
    let reference = kinetra_core::BulkDataTransportReference::new(
        BulkDataNamespace::new(5).expect("fixture namespace is non-zero"),
        kinetra_core::RuntimeGenerationId::new(6).expect("fixture runtime generation is non-zero"),
        BulkDataPoolGeneration::new(7).expect("fixture pool generation is non-zero"),
        descriptor,
    );
    OnnxStateTensorPayload::new(binding, reference, OnnxTensorElementType::Float32)
        .expect("fixture payload is coherent")
}

fn loaded_state_runner(
    runtime_library: String,
) -> MotionInferenceRunner<OnnxFixedStateBackend<FixtureTensorReader>, 2> {
    loaded_state_runner_with_reads(runtime_library, std::sync::Arc::default())
}

fn loaded_state_runner_with_reads(
    runtime_library: String,
    reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> MotionInferenceRunner<OnnxFixedStateBackend<FixtureTensorReader>, 2> {
    let config = OnnxMotionConfig::new(
        runtime_library,
        artifact_path(),
        BACKEND,
        TARGET,
        BODY,
        HEALTH_SOURCE,
        "motion_input",
        "motion_output",
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        1.0e-6,
    )
    .expect("fixture adapter configuration is valid");
    let bytes = [
        0.0_f32.to_le_bytes(),
        0.0_f32.to_le_bytes(),
        0.0_f32.to_le_bytes(),
        1.0_f32.to_le_bytes(),
        0.0_f32.to_le_bytes(),
        0.0_f32.to_le_bytes(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .try_into()
    .expect("fixture tensor is exactly 24 bytes");
    let backend = OnnxFixedStateBackend::new(
        config,
        time(0),
        time(1),
        FixtureTensorReader { bytes, reads },
    )
    .expect("backend construction performs no native load");
    let mut runner = MotionInferenceRunner::<_, 2>::new(descriptor(), backend)
        .expect("receipt capacity is non-zero");
    runner
        .load_and_validate(
            ModelLoadTiming::new(time(1), time(2), time(3), time(4), time(100))
                .expect("load timing is ordered"),
        )
        .expect("native fixture loads and validates");
    runner
}

#[test]
fn test_native_cpu_fixture_produces_typed_motion_delta_when_runtime_is_supplied() {
    let Ok(runtime_library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let origin = Instant::now();
    let now = || time(u64::try_from(origin.elapsed().as_nanos()).expect("test duration fits u64"));
    let health_until = now()
        .checked_add(Duration::from_secs(30))
        .expect("health deadline");
    let backend = OnnxMotionBackend::new(motion_config(runtime_library), now(), health_until)
        .expect("initial health");
    let mut runner = MotionInferenceRunner::<_, 2>::new(descriptor(), backend).expect("runner");
    let loaded = runner
        .load_and_validate_observed(health_until, now)
        .expect("observed native load");
    let requested_at = now();
    let deadline = requested_at
        .checked_add(Duration::from_millis(5))
        .expect("model deadline");
    let state = StateSnapshot::new(
        PlanarPose::new(MAP, 0.0, 0.0, 0.0).expect("fixture pose is finite"),
        StateVersion::new(1),
        StateSourceId::from_u128(9),
        requested_at,
        deadline,
    )
    .expect("fixture state is coherent");
    let input = MotionModelInput::new(
        InferenceId::from_u128(10),
        descriptor(),
        ExecutionId::from_u128(11),
        IntentId::from_u128(12),
        MotionIntent::MoveTo {
            target: PlanarPose::new(MAP, 1.0, 0.0, 0.0).expect("fixture target is finite"),
        },
        &state,
        requested_at,
        deadline,
    )
    .expect("fixture inference input is coherent");

    let receipt = runner
        .run_observed(&input, &kinetra_core::ModelResourceLeaseSet::default(), now)
        .expect("observed inference clock");
    let observed_after = now();
    assert!(
        loaded
            .ready_at()
            .checked_duration_since(loaded.validating_at())
            .is_ok()
    );
    assert!(
        receipt
            .occurred_at()
            .checked_duration_since(requested_at)
            .is_ok()
    );
    assert!(
        observed_after
            .checked_duration_since(receipt.occurred_at())
            .is_ok()
    );

    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(output)
            if matches!(output.action(), MotionAction::ApplyVelocity { velocity }
                if velocity.frame() == BODY
                    && (velocity.x_meters_per_second() - 1.0).abs() < f64::EPSILON)
    ));
    let unloaded = runner
        .unload_observed(now)
        .expect("explicit native cleanup");
    assert!(
        unloaded
            .unloading_at()
            .checked_duration_since(observed_after)
            .is_ok()
    );
    assert_eq!(
        runner.lifecycle(),
        kinetra_core::ModelLifecycleState::Unloaded
    );
}

#[test]
fn test_native_adapter_rejects_pose_outside_fixed_f32_schema() {
    let Ok(runtime_library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let mut runner = loaded_runner(runtime_library);
    let state = StateSnapshot::new(
        PlanarPose::new(MAP, f64::MAX, 0.0, 0.0).expect("fixture pose is finite"),
        StateVersion::new(1),
        StateSourceId::from_u128(9),
        time(0),
        time(100),
    )
    .expect("fixture state is coherent");
    let input = MotionModelInput::new(
        InferenceId::from_u128(13),
        descriptor(),
        ExecutionId::from_u128(11),
        IntentId::from_u128(12),
        MotionIntent::Stop,
        &state,
        time(10),
        time(20),
    )
    .expect("fixture inference input is coherent");

    assert!(matches!(
        runner.run(&input, time(11)).outcome(),
        ModelInferenceOutcome::InvalidOutput { .. }
    ));
}

#[test]
fn test_native_observed_deployment_load_and_unload_record_actual_finalization() {
    use kinetra_core::{
        CorrelationId, ModelDeploymentOutcome, ModelResourceRequirement, ResourceCapacity,
        ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind, ResourceOwnerId,
        ResourceShareMode,
    };
    use kinetra_runtime::{ModelDeploymentManager, ResourceRegistry};
    let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let origin = Instant::now();
    let now = || time(u64::try_from(origin.elapsed().as_nanos()).expect("bounded test duration"));
    let until = now()
        .checked_add(Duration::from_secs(30))
        .expect("deployment deadline");
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(50),
        ResourceGeneration::new(1).expect("generation"),
        ResourceCapacity::new(1).expect("slot"),
    );
    let mut registry = ResourceRegistry::<1>::new().expect("registry");
    registry
        .register(ResourceDescriptor::new(
            requirement.resource_id(),
            ResourceOwnerId::from_u128(51),
            ResourceKind::Compute,
            requirement.units(),
            requirement.generation(),
            ResourceShareMode::Exclusive,
        ))
        .expect("coordinator");
    let mut manager = ModelDeploymentManager::<_, 1, 1>::new(descriptor().model_id(), requirement)
        .expect("manager");
    let backend =
        OnnxMotionBackend::new(motion_config(library), now(), until).expect("native configuration");
    let before = now();
    let receipt = manager
        .load_initial_observed(
            &mut registry,
            CorrelationId::new(52).expect("causal id"),
            ExecutionId::from_u128(53),
            4,
            descriptor(),
            backend,
            until,
            until,
            now,
        )
        .expect("observed native deployment");
    let after = now();
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert!(receipt.started_at().checked_duration_since(before).is_ok());
    assert!(after.checked_duration_since(receipt.completed_at()).is_ok());
    assert!(receipt.completed_at().as_nanos() < until.as_nanos());
    assert!(registry.active_lease(requirement.resource_id()).is_none());
    assert!(
        manager
            .active_runner()
            .expect("selected immutable view")
            .is_ready_at(after)
    );
    assert!(manager.pending_candidate_descriptor().is_none());
    let unload_until = now()
        .checked_add(Duration::from_secs(30))
        .expect("shutdown deadline");
    let shutdown = manager
        .unload_active_observed(
            &mut registry,
            CorrelationId::new(54).expect("shutdown causal id"),
            ExecutionId::from_u128(55),
            4,
            unload_until,
            now,
        )
        .expect("observed native shutdown");
    assert_eq!(shutdown.outcome(), ModelDeploymentOutcome::Committed);
    assert!(shutdown.started_at().checked_duration_since(after).is_ok());
    assert!(
        now()
            .checked_duration_since(shutdown.completed_at())
            .is_ok()
    );
    assert!(manager.active_descriptor().is_none());
    assert!(registry.active_lease(requirement.resource_id()).is_none());
    let mut history =
        kinetra_core::ModelDeploymentHistory::<2>::new(descriptor().model_id(), requirement)
            .expect("native lifecycle history");
    history.push(receipt).expect("native load evidence");
    history.push(shutdown).expect("native unload evidence");
    assert_eq!(
        history.snapshot(),
        manager.snapshot().expect("empty selection")
    );
}

#[test]
fn test_native_state_backend_runs_bulk_bound_tensor_when_runtime_is_supplied() {
    let Ok(runtime_library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native state test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let mut runner = loaded_state_runner(runtime_library);
    let payload = state_payload();
    let input = ModelStateInput::new(
        descriptor().model_id(),
        descriptor().revision(),
        InferenceId::from_u128(30),
        ExecutionId::from_u128(31),
        time(10),
        time(20),
        payload.state_binding(),
    )
    .expect("fixture state input is coherent");
    let bound = BoundModelStateInput::new(input, payload).expect("payload lineage matches");
    let output = runner
        .run_state(bound, time(11))
        .expect("bulk-bound state inference succeeds");
    assert_eq!(
        output.output().values().map(f32::to_bits),
        [1.0_f32.to_bits(), 0.0_f32.to_bits(), 0.0_f32.to_bits()]
    );
    // Numerical native fixture used to exercise the explicit point schema only.
    // Its zero third output becomes zero confidence, never fabricated certainty.
    // This arithmetic artifact is not a camera detector or learned perception.
    let producer = StateSourceId::from_u128(40);
    let entity = kinetra_core::WorldEntityId::from_u128(41);
    let decoded = kinetra_onnx::OnnxPlanarLandmarkDecoder::new(
        descriptor().model_id(),
        descriptor().revision(),
        entity,
        MAP,
        producer,
        StateFieldId::from_u128(20),
        StateSourceId::from_u128(21),
    )
    .expect("explicit fixture interpretation")
    .decode(output)
    .expect("native output and original input retained");
    assert_eq!(
        decoded.output()[0].confidence().get().to_bits(),
        0.0_f64.to_bits()
    );
    let mut catalog = kinetra_runtime::WorldEntityCatalog::<1>::new().expect("catalog");
    let mut recorder = kinetra_runtime::BoundedEventRecorder::new(
        kinetra_core::EpisodeId::from_u128(42),
        kinetra_runtime::EventBufferCapacity::new(2).expect("complete frame storage"),
    );
    let witnesses = catalog
        .publish_model_frame_with_full_recording(
            &decoded,
            producer,
            [kinetra_core::EventId::from_u128(43)],
            kinetra_core::EventId::from_u128(44),
            &mut recorder,
            time(12),
        )
        .expect("complete native numerical output frame");
    assert_eq!(witnesses[0].selection().record(), decoded.output()[0]);
    assert_eq!(
        witnesses[0].input().inference_id(),
        InferenceId::from_u128(30)
    );
    assert_eq!(
        witnesses[0].input().execution_id(),
        ExecutionId::from_u128(31)
    );
    assert_eq!(recorder.len(), 2);
    let reconstructed =
        kinetra_runtime::CausalReplay::replay_world_catalog::<1, _>(recorder.events(), None)
            .expect("native output source frame reconstruction");
    assert_eq!(reconstructed.catalog().get(entity), catalog.get(entity));
}

#[test]
fn native_state_queue_expiry_is_rejected_before_tensor_read() {
    let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native state test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    for entry in [14, 15, 16] {
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut runner = loaded_state_runner_with_reads(library.clone(), reads.clone());
        let payload = state_payload_with_valid_until(15);
        let input = ModelStateInput::new(
            descriptor().model_id(),
            descriptor().revision(),
            InferenceId::from_u128(30),
            ExecutionId::from_u128(31),
            time(10),
            time(20),
            payload.state_binding(),
        )
        .expect("fresh request before tensor expiry");
        let bound = BoundModelStateInput::new(input, payload).expect("bound tensor");
        let result = runner.run_state_observed(
            bound,
            &kinetra_core::ModelResourceLeaseSet::default(),
            || time(entry),
        );
        if entry < 15 {
            assert!(result.is_ok(), "fresh tensor remains eligible");
            assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 1);
        } else {
            assert!(
                matches!(result, Err(kinetra_runtime::HeterogeneousModelRunError::PayloadExpired(deadline))
                if deadline == time(15))
            );
            assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 0);
        }
    }
}
