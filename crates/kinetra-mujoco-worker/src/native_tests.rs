use std::{num::NonZeroU16, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    CapabilityId, ClockId, ExecutionEventKind, ExecutionId, HealthStatus, InferenceId, IntentId,
    InvocationId, ModelArtifactDigest, ModelBackendId, ModelDescriptor, ModelEligibilityEvidence,
    ModelExecutionTargetId, ModelFallback, ModelHealth, ModelInferenceOutcome,
    ModelLatencyContract, ModelLifecycleState, ModelLifecycleTransition, ModelRevision,
    ModelRuntimeRequirements, ModelValidationEvidence, MotionAction, MotionIntent,
    MotionModelOutput, MotionModelReceipt, OrphanBehavior, PermitUseLimit, PermitValidity,
    PlanarPose, PolicyId, PrincipalId, SessionId, StateSnapshot, StateSourceId, StateVersion,
    VerificationConclusion,
};
use kinetra_runtime::{
    CausalReplay, MotionAdmissionConfig, MotionCycleTiming, MotionExecutionRequest,
    MotionObservationProgress, MotionPolicyDeadline, MotionStepOutcome, MotionVerificationTiming,
    SessionLease,
};

use crate::{
    motion::{
        ActiveMotion, ActiveMotionConfig, DEVICE, MAP, MotionAdvance, MotionInterruption, POLICY,
        new_event_storage,
    },
    motion_support::{ControlSimDevice, orchestrator, prepare_device, simulation_time},
};

const MODEL_BACKEND: ModelBackendId = ModelBackendId::from_u128(20);
const MODEL_TARGET: ModelExecutionTargetId = ModelExecutionTargetId::from_u128(21);
const LEARNED_POLICY: PolicyId = PolicyId::from_u128(22);
const MODEL_SOURCE: StateSourceId = StateSourceId::from_u128(23);

fn clock_id(value: u128) -> ClockId {
    ClockId::new(value).expect("test clock identity is non-zero")
}

fn active_motion(clock: ClockId) -> ActiveMotion {
    let time = simulation_time(clock);
    let prepared = prepare_device(clock).expect("native fixture passes pre-ready validation");
    let start = ActiveMotion::start_prepared(
        ActiveMotionConfig {
            target: PlanarPose::new(MAP, 0.1, 0.0, 0.0).expect("test target is valid"),
            max_duration_nanos: 2_000_000_000,
            invocation_id: InvocationId::from_u128(1),
            execution_id: ExecutionId::from_u128(2),
            session_id: SessionId::from_u128(3),
            simulation_clock_id: clock,
            lease_heartbeat_at: time(25_000_000),
            lease_checked_at: time(25_000_000),
        },
        new_event_storage(),
        prepared,
    )
    .expect("native trusted path evaluates the test invocation");
    match start {
        crate::motion::MotionStart::Active(active) => active,
        crate::motion::MotionStart::Terminated(_) => {
            panic!("native test invocation must be admitted")
        }
    }
}

fn model_descriptor() -> ModelDescriptor {
    ModelDescriptor::new(
        kinetra_core::ModelId::from_u128(24),
        ModelRevision::new(1).expect("model revision is non-zero"),
        ModelArtifactDigest::from_bytes([0x41; 32]),
        MODEL_BACKEND,
        LEARNED_POLICY,
        24,
        12,
        1,
        ModelLatencyContract::new(Duration::from_millis(20)).expect("model latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("model thread count is non-zero"),
            16 * 1024 * 1024,
            MODEL_TARGET,
        )
        .expect("model runtime requirements are valid"),
        ModelFallback::new(POLICY),
    )
    .expect("model descriptor is coherent")
}

fn model_eligibility(
    descriptor: &ModelDescriptor,
    time: impl Fn(u64) -> kinetra_core::Timestamp,
) -> ModelEligibilityEvidence {
    ModelEligibilityEvidence::new(
        *descriptor,
        ModelLifecycleTransition::new(
            1,
            ModelLifecycleState::Validating,
            ModelLifecycleState::Ready,
            time(30_000_000),
        )
        .expect("model ready transition is valid"),
        ModelValidationEvidence::new(descriptor.artifact_digest(), 24, 12, 1, true),
        ModelHealth::new(
            1,
            HealthStatus::Healthy,
            MODEL_SOURCE,
            StateVersion::new(1),
            time(30_000_000),
            time(500_000_000),
        )
        .expect("model health is valid"),
    )
    .expect("model eligibility matches the descriptor")
}

#[test]
fn native_device_completes_the_same_trusted_execution_spine() {
    let clock = clock_id(10);
    let mut active = active_motion(clock);
    let admission = active
        .take_pending_events()
        .expect("admission evidence is retained");
    assert_eq!(admission.event_count, 8);

    let outcome = loop {
        let (advance, next) = active
            .advance(None, simulation_time(clock)(150_000_000))
            .expect("native control cycle succeeds");
        match advance {
            MotionAdvance::Running(delta) => {
                assert!(delta.event_count > 0);
                active = next.expect("running motion retains its unique owner");
            }
            MotionAdvance::Completed { outcome, .. } => break outcome,
            MotionAdvance::Terminated { outcome, .. } => {
                panic!("native success path terminated: {:?}", outcome.receipt)
            }
        }
    };

    assert_eq!(
        outcome.receipt.conclusion(),
        VerificationConclusion::Verified
    );
    assert!(outcome.receipt.observation().velocity().is_stationary());
    let kinds: Vec<_> = outcome.events[..outcome.event_count]
        .iter()
        .flatten()
        .map(|event| event.kind())
        .collect();
    for required in [
        ExecutionEventKind::SkillInvoked,
        ExecutionEventKind::AuthorityAllowed,
        ExecutionEventKind::IntentAllowed,
        ExecutionEventKind::PolicyProduced,
        ExecutionEventKind::CommandAllowed,
        ExecutionEventKind::PermitUsed,
        ExecutionEventKind::Dispatched,
        ExecutionEventKind::Acknowledged,
        ExecutionEventKind::Observed,
        ExecutionEventKind::VerificationCompleted,
    ] {
        assert!(
            kinds.contains(&required),
            "missing trusted-path stage {required:?}"
        );
    }
}

#[test]
fn native_device_cancellation_dispatches_and_verifies_a_real_stop() {
    let clock = clock_id(11);
    let mut active = active_motion(clock);
    active
        .take_pending_events()
        .expect("admission evidence is retained");
    let (advance, next) = active
        .advance(None, simulation_time(clock)(150_000_000))
        .expect("first native dispatch succeeds");
    assert!(matches!(advance, MotionAdvance::Running(_)));
    active = next.expect("motion remains active after dispatch");

    let (advance, next) = active
        .advance(
            Some(MotionInterruption::Cancellation(
                CancellationReason::CallerRequested,
            )),
            simulation_time(clock)(150_000_000),
        )
        .expect("native cancellation enters fallback");
    assert!(matches!(advance, MotionAdvance::Running(_)));
    active = next.expect("fallback retains the unique native owner");

    loop {
        let (advance, next) = active
            .advance(None, simulation_time(clock)(150_000_000))
            .expect("native fallback cycle succeeds");
        match advance {
            MotionAdvance::Running(_) => {
                active = next.expect("fallback recovery remains active");
            }
            MotionAdvance::Terminated { outcome, .. } => {
                assert!(
                    matches!(
                        outcome.receipt.termination(),
                        kinetra_core::ExecutionTermination::Cancelled {
                            reason: CancellationReason::CallerRequested,
                            ..
                        }
                    ),
                    "unexpected native cancellation termination: {:?}",
                    outcome.receipt.termination()
                );
                assert_eq!(
                    outcome.events[outcome.event_count - 1]
                        .expect("terminal event is retained")
                        .kind(),
                    ExecutionEventKind::Terminal
                );
                break;
            }
            MotionAdvance::Completed { .. } => panic!("cancelled motion completed as success"),
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn eligible_external_model_receipt_is_rechecked_and_stops_the_native_device() {
    let clock = clock_id(12);
    let time = simulation_time(clock);
    let initial_pose = PlanarPose::new(MAP, 0.0, 0.0, 0.0).expect("initial pose is valid");
    let snapshot = StateSnapshot::with_ttl(
        initial_pose,
        StateVersion::new(1),
        StateSourceId::from_u128(25),
        time(0),
        Duration::from_secs(1),
    )
    .expect("initial state is valid");
    let principal = PrincipalId::from_u128(26);
    let capability = CapabilityId::from_u128(27);
    let execution_id = ExecutionId::from_u128(28);
    let intent_id = IntentId::from_u128(29);
    let session_id = SessionId::from_u128(30);
    let mut runtime = orchestrator(64).expect("native orchestrator is valid");
    let admission = runtime
        .begin(
            MotionExecutionRequest::new(
                execution_id,
                intent_id,
                principal,
                capability,
                DEVICE,
                time(0),
                MotionIntent::MoveTo {
                    target: initial_pose,
                },
            ),
            AuthorityDecision::Allow {
                evaluation: AuthorityEvaluation::new(
                    AuthorityId::from_u128(31),
                    principal,
                    capability,
                    DEVICE,
                    time(10_000_000),
                    time(1_000_000_000),
                )
                .expect("authority interval is valid"),
            },
            &snapshot,
            MotionAdmissionConfig::new(
                time(20_000_000),
                PermitValidity::new(
                    time(20_000_000),
                    time(900_000_000),
                    PermitUseLimit::new(3).expect("permit use limit is non-zero"),
                )
                .expect("permit validity is coherent"),
                OrphanBehavior::ControlledStop,
                SessionLease::new(session_id, time(0), time(800_000_000))
                    .expect("session lease is coherent"),
            ),
        )
        .expect("native model execution admits");
    assert!(matches!(admission, MotionStepOutcome::Advanced(())));

    let descriptor = model_descriptor();
    let input = runtime
        .request_model_inference(
            InferenceId::from_u128(32),
            descriptor,
            &snapshot,
            time(35_000_000),
            time(90_000_000),
        )
        .expect("pre-admission model request binds exact state lineage");
    let output = MotionModelOutput::new(input, MotionAction::Stop, time(40_000_000))
        .expect("external model output meets its deadline");
    let receipt = MotionModelReceipt::new_eligible(
        input,
        ModelInferenceOutcome::Completed(output),
        model_eligibility(&descriptor, &time),
    )
    .expect("external model receipt carries reviewed eligibility");
    let prepared = prepare_device(clock).expect("native fixture passes pre-ready validation");
    let mut device =
        ControlSimDevice::new(prepared, initial_pose, time(0), Duration::from_millis(50))
            .expect("native device is valid");

    runtime
        .dispatch_model(
            descriptor,
            &receipt,
            ActionId::from_u128(33),
            ActionId::from_u128(34),
            &snapshot,
            MotionPolicyDeadline::new(time(700_000_000)),
            MotionCycleTiming::new(
                time(50_000_000),
                time(60_000_000),
                time(70_000_000),
                time(80_000_000),
            )
            .expect("model dispatch timing is ordered"),
            &mut device,
        )
        .expect("eligible model Stop traverses command safety and native dispatch");
    assert!(matches!(
        runtime
            .observe(&device, time(130_000_000))
            .expect("native Stop is observable"),
        MotionStepOutcome::Advanced(MotionObservationProgress::ReadyToVerify(_))
    ));
    let completed = runtime
        .verify(
            MotionVerificationTiming::new(time(140_000_000), time(150_000_000))
                .expect("verification timing is ordered"),
        )
        .expect("native Stop verifies");
    assert!(matches!(
        completed,
        MotionStepOutcome::Advanced(ref receipt)
            if receipt.conclusion() == VerificationConclusion::Verified
    ));

    let kinds: Vec<_> = runtime.events().map(|event| event.kind()).collect();
    for required in [
        ExecutionEventKind::IntentAllowed,
        ExecutionEventKind::ModelInferenceRequested,
        ExecutionEventKind::ModelInferenceCompleted,
        ExecutionEventKind::ModelPolicySelected,
        ExecutionEventKind::PolicyProduced,
        ExecutionEventKind::CommandAllowed,
        ExecutionEventKind::PermitUsed,
        ExecutionEventKind::Dispatched,
        ExecutionEventKind::Observed,
        ExecutionEventKind::VerificationCompleted,
    ] {
        assert!(
            kinds.contains(&required),
            "missing model-path stage {required:?}"
        );
    }
    CausalReplay::replay(execution_id, runtime.events(), runtime.event_loss())
        .expect("model-selected native execution replays causally");
}
