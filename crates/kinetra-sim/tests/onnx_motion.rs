//! Native ONNX-to-simulator proof of the trusted model execution spine.

use std::{num::NonZeroU16, path::PathBuf, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
    DeviceId, EpisodeId, EventId, ExecutionId, FrameId, InferenceId, IntentId, ModelArtifactDigest,
    ModelBackendId, ModelDescriptor, ModelExecutionTargetId, ModelFallback, ModelLatencyContract,
    ModelRevision, ModelRuntimeRequirements, MotionIntent, OrphanBehavior, PermitUseLimit,
    PermitValidity, PlanarPose, PolicyId, PrincipalId, SafetyRuleId, SessionId, StateSnapshot,
    StateSourceId, StateVersion, Timestamp, VerificationConclusion, VerificationEvidence,
};
use kinetra_onnx::{OnnxMotionBackend, OnnxMotionConfig};
use kinetra_runtime::{
    AngularControllerConfig, CausalReplay, EventBufferCapacity, LinearControllerConfig,
    ModelLoadTiming, MotionAdmissionConfig, MotionCycleTiming, MotionExecutionOrchestrator,
    MotionExecutionRequest, MotionInferenceRunner, MotionObservationProgress, MotionPolicyDeadline,
    MotionSafetyRuntime, MotionStepOutcome, MotionVerificationConfig, MotionVerificationTiming,
    MotionVerifier, MoveToPolicy, SessionLease, VelocityLimitRule, WorkspaceLimitRule,
};
use kinetra_sim::SimMobileBase;

const BACKEND: ModelBackendId = ModelBackendId::from_u128(1);
const BODY: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const MAP: FrameId = FrameId::from_u128(4);
const TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(5);
const EXECUTION: ExecutionId = ExecutionId::from_u128(6);
const INTENT: IntentId = IntentId::from_u128(7);
const POLICY: PolicyId = PolicyId::from_u128(8);
const LEARNED_POLICY: PolicyId = PolicyId::from_u128(9);
const SOURCE: StateSourceId = StateSourceId::from_u128(10);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(x_meters: f64) -> PlanarPose {
    PlanarPose::new(MAP, x_meters, 0.0, 0.0).expect("fixture pose is finite")
}

fn descriptor() -> ModelDescriptor {
    ModelDescriptor::new(
        kinetra_core::ModelId::from_u128(11),
        ModelRevision::new(1).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([
            0x12, 0xaa, 0xef, 0xeb, 0x37, 0x3a, 0x15, 0xa2, 0x3d, 0xcb, 0xff, 0x24, 0xf2, 0xdc,
            0xdb, 0xdc, 0x37, 0xbe, 0x0f, 0x3b, 0x65, 0xea, 0xb6, 0x51, 0xb9, 0x05, 0x80, 0x85,
            0xe8, 0x3d, 0x47, 0xb4,
        ]),
        BACKEND,
        LEARNED_POLICY,
        24,
        12,
        1,
        ModelLatencyContract::new(Duration::from_millis(20)).expect("fixture latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            16 * 1024 * 1024,
            TARGET,
        )
        .expect("fixture memory is non-zero"),
        ModelFallback::new(POLICY),
    )
    .expect("fixture descriptor is coherent")
}

fn model_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kinetra-onnx/resources/motion_delta_v1.onnx")
}

fn snapshot(state: PlanarPose, version: u64, observed_at: u64) -> StateSnapshot<PlanarPose> {
    StateSnapshot::with_ttl(
        state,
        StateVersion::new(version),
        SOURCE,
        time(observed_at),
        Duration::from_secs(3),
    )
    .expect("fixture state is coherent")
}

fn orchestrator(initial: &StateSnapshot<PlanarPose>) -> MotionExecutionOrchestrator {
    let linear =
        LinearControllerConfig::new(0.25, 1.0, 0.01).expect("fallback linear policy is valid");
    let angular =
        AngularControllerConfig::new(0.25, 1.0, 0.01).expect("fallback angular policy is valid");
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(12), MAP, -5.0, 5.0, -5.0, 5.0)
        .expect("workspace rule is valid");
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(13), BODY, 0.20, 0.20, 0.20)
        .expect("velocity rule is valid");
    let safety = MotionSafetyRuntime::new(SafetyRuleId::from_u128(14), workspace, velocity);
    let verifier = MotionVerifier::new(
        MotionVerificationConfig::new(0.02, 0.01, 0.01, 0.01)
            .expect("verification config is valid"),
    );
    let mut runtime = MotionExecutionOrchestrator::new(
        EpisodeId::from_u128(15),
        EventBufferCapacity::new(64).expect("event capacity is non-zero"),
        EventId::from_u128(1),
        MoveToPolicy::new(POLICY, BODY, linear, angular),
        safety,
        verifier,
    );
    let principal = PrincipalId::from_u128(16);
    let capability = CapabilityId::from_u128(17);
    let authority = AuthorityEvaluation::new(
        AuthorityId::from_u128(18),
        principal,
        capability,
        DEVICE,
        time(50_000_000),
        time(3_000_000_000),
    )
    .expect("authority interval is coherent");
    let permit = PermitValidity::new(
        time(125_000_000),
        time(3_000_000_000),
        PermitUseLimit::new(3).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let lease = SessionLease::new(
        SessionId::from_u128(19),
        time(25_000_000),
        time(2_500_000_000),
    )
    .expect("session lease is coherent");
    let outcome = runtime
        .begin(
            MotionExecutionRequest::new(
                EXECUTION,
                INTENT,
                principal,
                capability,
                DEVICE,
                time(25_000_000),
                MotionIntent::MoveTo { target: pose(0.25) },
            ),
            AuthorityDecision::Allow {
                evaluation: authority,
            },
            initial,
            MotionAdmissionConfig::new(
                time(100_000_000),
                permit,
                OrphanBehavior::ControlledStop,
                lease,
            ),
        )
        .expect("model execution admits");
    assert!(matches!(outcome, MotionStepOutcome::Advanced(())));
    runtime
}

#[test]
#[allow(clippy::too_many_lines)]
fn test_real_onnx_policy_moves_stops_verifies_and_replays_on_sim_mobile_base() {
    let Ok(runtime_library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let config = OnnxMotionConfig::new(
        runtime_library,
        model_path(),
        BACKEND,
        TARGET,
        BODY,
        StateSourceId::from_u128(20),
        "motion_input",
        "motion_output",
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        1.0e-6,
    )
    .expect("ONNX fixture configuration is valid");
    let backend = OnnxMotionBackend::new(config, time(0), time(1))
        .expect("backend construction performs no native load");
    let mut model = MotionInferenceRunner::<_, 4>::new(descriptor(), backend)
        .expect("receipt capacity is non-zero");
    model
        .load_and_validate(
            ModelLoadTiming::new(time(1), time(2), time(3), time(4), time(3_000_000_000))
                .expect("model load timing is ordered"),
        )
        .expect("real ONNX fixture validates");
    let initial = snapshot(pose(0.0), 1, 0);
    let mut runtime = orchestrator(&initial);
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0))
        .expect("simulated device is valid");
    let input = runtime
        .request_model_inference(
            InferenceId::from_u128(21),
            descriptor(),
            &initial,
            time(130_000_000),
            time(149_000_000),
        )
        .expect("first model request binds");
    let receipt = model.run(&input, time(140_000_000));
    runtime
        .dispatch_model(
            descriptor(),
            &receipt,
            ActionId::from_u128(22),
            ActionId::from_u128(23),
            &initial,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(150_000_000),
                time(175_000_000),
                time(190_000_000),
                time(200_000_000),
            )
            .expect("first dispatch timing is ordered"),
            &mut device,
        )
        .expect("learned action dispatches");
    device
        .advance_to(time(1_450_000_000))
        .expect("simulation advances");
    let observation = match runtime
        .observe(&device, time(1_450_000_000))
        .expect("motion is observed")
    {
        MotionStepOutcome::Advanced(MotionObservationProgress::Continue(observation)) => {
            observation
        }
        other => panic!("first model action must continue: {other:?}"),
    };
    assert!((observation.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert!(runtime.events().any(|event| matches!(
        event.payload(),
        kinetra_core::ExecutionEventPayload::CommandClamped { .. }
    )));
    let arrived = snapshot(observation.pose(), 2, 1_450_000_000);
    let input = runtime
        .request_model_inference(
            InferenceId::from_u128(24),
            descriptor(),
            &arrived,
            time(1_460_000_000),
            time(1_480_000_000),
        )
        .expect("second model request binds");
    let receipt = model.run(&input, time(1_470_000_000));
    runtime
        .dispatch_model(
            descriptor(),
            &receipt,
            ActionId::from_u128(25),
            ActionId::from_u128(26),
            &arrived,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(1_490_000_000),
                time(1_500_000_000),
                time(1_510_000_000),
                time(1_520_000_000),
            )
            .expect("stop dispatch timing is ordered"),
            &mut device,
        )
        .expect("learned stop dispatches");
    device
        .advance_to(time(1_550_000_000))
        .expect("stop settles");
    assert!(matches!(
        runtime
            .observe(&device, time(1_560_000_000))
            .expect("stop is observed"),
        MotionStepOutcome::Advanced(MotionObservationProgress::ReadyToVerify(_))
    ));
    let completed = runtime
        .verify(
            MotionVerificationTiming::new(time(1_570_000_000), time(1_580_000_000))
                .expect("verification timing is ordered"),
        )
        .expect("verified execution completes");
    assert!(
        matches!(
            completed,
        MotionStepOutcome::Advanced(ref receipt)
                if receipt.verification().conclusion() == VerificationConclusion::Verified
        ),
        "unexpected completion: {completed:?}"
    );
    CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("model-selected physical execution replays causally");
}
