//! Host-clock composition qualification, not the default executable scheduler.

use std::{fs, path::PathBuf};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationSupport,
    CapabilityDescriptor, CapabilityEvidence, CapabilityId, ConfigurationRevision,
    EmergencyStopLatch, ExecutionEventKind, ExecutionId, Health, HealthStatus, InferenceId,
    IntentId, InvocationId, LifecycleState, MotionDevice, OperatingMode, OrphanBehavior,
    PermitUseLimit, PermitValidity, PlanarPose, PrincipalId, SafetyRuleId, SessionId, Skill,
    SkillContext, SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision, StateSnapshot,
    StateVersion, Timestamp,
};
use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};
use kinetra_runtime::{
    CapabilityRegistry, CausalReplay, MotionAdmissionConfig, MotionControlCycle, MotionControlLoop,
    MotionControlOperation, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionFallbackTiming, MotionPolicyDeadline, MotionSkillBridge, MotionSkillInvocation,
    MotionStepOutcome, MotionSupervisor, MotionSupervisorCadence, MotionSupervisorTick,
    MotionVerificationTiming, MoveToSkill, RegistryCapacity, SessionLease,
};
use kinetra_sim::ClockedSimMobileBase;

use super::*;
use crate::motion::{BODY, DEVICE, EPISODE, MAP, SOURCE};

const EXECUTION: ExecutionId = ExecutionId::from_u128(701);
const FALLBACK: ActionId = ActionId::from_u128(702);

fn admit(
    snapshot: &StateSnapshot<PlanarPose>,
    at: Timestamp,
    until: Timestamp,
) -> MotionExecutionOrchestrator {
    let capability = CapabilityId::from_u128(704);
    let principal = PrincipalId::from_u128(705);
    let skill = SkillId::from_u128(706);
    let revision = SkillRevision::new(1).expect("revision");
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("bounded registry"));
    registry
        .register(CapabilityDescriptor::new(
            capability,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("capability");
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, snapshot.observed_at()),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        until,
    )
    .expect("capability evidence");
    let availability = registry
        .evaluate(capability, evidence, at)
        .expect("availability");
    let descriptor = SkillDescriptor::new(
        skill,
        revision,
        &[capability],
        SkillRequirementLimit::new(1).expect("one requirement"),
        CancellationSupport::Supported,
    )
    .expect("skill descriptor");
    let context = SkillContext::new(
        InvocationId::from_u128(707),
        EXECUTION,
        IntentId::from_u128(708),
        skill,
        revision,
        principal,
        SessionId::from_u128(709),
        capability,
        at,
        until,
        availability,
    )
    .expect("skill context");
    let proposal = MoveToSkill::new(descriptor)
        .propose(
            &MotionSkillInvocation::move_to(PlanarPose::new(MAP, 1.0, 0.0, 0.0).expect("target")),
            context,
        )
        .expect("typed intent");
    let request = MotionSkillBridge::bridge(proposal, &registry, at).expect("trusted bridge");
    let authority = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(710),
            principal,
            capability,
            DEVICE,
            at,
            until,
        )
        .expect("authority"),
    };
    let validity = PermitValidity::new(at, until, PermitUseLimit::new(4).expect("bounded uses"))
        .expect("permit window");
    let lease = SessionLease::new(SessionId::from_u128(709), at, until).expect("same-clock lease");
    let mut runtime =
        crate::motion_support::orchestrator(64).expect("execution recorder and policy");
    let resource = crate::motion_support::acquire_actuator_lease(
        kinetra_core::ResourceId::from_u128(711),
        EXECUTION,
        at,
        until,
    )
    .expect("single-writer resource");
    assert!(matches!(
        runtime
            .begin_skill(
                request,
                authority,
                snapshot,
                MotionAdmissionConfig::new(at, validity, OrphanBehavior::ControlledStop, lease)
                    .with_resource_lease(resource)
            )
            .expect("admission"),
        MotionStepOutcome::Advanced(())
    ));
    runtime
}

fn tick(at: Timestamp, emergency: bool) -> MotionSupervisorTick {
    MotionSupervisorTick::new(
        at,
        FALLBACK,
        MotionFallbackTiming::new(at, at, at, at).expect("fallback lower bounds"),
        emergency.then(|| EmergencyStopLatch::new(SafetyRuleId::from_u128(712), at)),
    )
}

fn drive_control<D: MotionDevice>(
    mut control: MotionControlLoop<D>,
    available: Option<&MotionModelReceipt>,
    descriptor: &kinetra_core::ModelDescriptor,
    snapshot: &StateSnapshot<PlanarPose>,
    policy_deadline: MotionPolicyDeadline,
    now: impl Fn() -> Timestamp + Copy,
) -> MotionExecutionOrchestrator {
    let select_model = available.is_some();
    let result = match available {
        Some(receipt) => control.cycle_with_observed_model_result(
            tick(now(), false),
            ActionId::from_u128(716),
            policy_deadline,
            descriptor,
            receipt,
            snapshot,
            now,
        ),
        None => control.cycle_observed_without_model_result(
            tick(now(), false),
            ActionId::from_u128(716),
            policy_deadline,
            descriptor,
            snapshot,
            now,
        ),
    }
    .expect("bounded supervised selection without backend wait");
    assert!(matches!(result, MotionStepOutcome::Advanced(_)));
    assert_eq!(
        control.orchestrator().phase(),
        MotionExecutionPhase::AwaitingObservation
    );
    let selected = control
        .orchestrator()
        .events()
        .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected);
    assert_eq!(selected, select_model);
    if select_model {
        assert!(
            control
                .orchestrator()
                .events()
                .any(|event| event.kind() == ExecutionEventKind::CommandClamped)
        );
    }
    control
        .cycle_with_observed_observation(tick(now(), false), snapshot, now)
        .expect("observed moving state");
    assert_eq!(control.orchestrator().phase(), MotionExecutionPhase::Active);
    // Preempt with observed emergency handling; the intentionally inappropriate
    // normal operation cannot replace the mandatory stop.
    control
        .cycle_with_observed_dispatch(
            tick(now(), true),
            ActionId::from_u128(717),
            policy_deadline,
            snapshot,
            now,
        )
        .expect("sampled emergency stop");
    control
        .cycle_with_observed_observation(tick(now(), false), snapshot, now)
        .expect("observed stopped state");
    let at = now();
    let result = control
        .cycle(
            MotionControlCycle::new(
                tick(at, false),
                MotionControlOperation::Verify {
                    timing: MotionVerificationTiming::new(at, at).expect("verification entry"),
                },
            ),
            snapshot,
        )
        .expect("stop verification");
    assert!(matches!(result, MotionStepOutcome::Terminated(_)));
    assert!(
        control
            .orchestrator()
            .events()
            .any(|event| event.kind() == ExecutionEventKind::FallbackVerified)
    );
    let (runtime, _, device) = control.into_parts();
    let final_observation = device.observe().expect("final host observation");
    assert!(final_observation.velocity().is_stationary());
    assert!(
        final_observation.pose().x_meters() > 0.0,
        "motion integrated actual elapsed time"
    );
    assert!(
        runtime
            .events()
            .all(|event| event.recorded_at().domain() == now().domain())
    );
    CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
        .expect("complete causal stop replay");

    runtime
}

pub(super) fn configuration() -> Option<Configuration> {
    let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native host-clock composition skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return None;
    };
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("fixture clock")
        .as_nanos();
    let root = create_fixture_root(&std::env::temp_dir(), nonce).expect("exclusive fixture root");
    Some(Configuration {
        runtime_library: PathBuf::from(library),
        artifact: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../kinetra-onnx/resources/motion_delta_v1.onnx"),
        recording: root.join("model.stream"),
    })
}

fn create_fixture_root(parent: &std::path::Path, nonce: u128) -> std::io::Result<PathBuf> {
    for attempt in 0..32 {
        let root = parent.join(format!(
            "kinetra-live-model-{}-{nonce}-{attempt}",
            std::process::id()
        ));
        match fs::create_dir(&root) {
            Ok(()) => return Ok(root),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "bounded fixture namespace exhausted",
    ))
}

#[test]
fn identical_fixture_nonces_reserve_distinct_directories_without_overwrite() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let parent = create_fixture_root(&std::env::temp_dir(), nonce).expect("isolated parent");
    let first = create_fixture_root(&parent, 7).expect("first exclusive directory");
    let marker = first.join("retained");
    fs::write(&marker, b"original fixture").expect("marker");
    let second = create_fixture_root(&parent, 7).expect("collision retry");
    assert_ne!(first, second);
    assert_eq!(
        fs::read(&marker).expect("original preserved"),
        b"original fixture"
    );
    fs::remove_file(marker).expect("own marker");
    fs::remove_dir(first).expect("own first directory");
    fs::remove_dir(second).expect("own second directory");
    fs::remove_dir(parent).expect("own parent");
}

#[expect(
    clippy::too_many_lines,
    reason = "qualification keeps endpoint transfer, control exit and native cleanup in one scope"
)]
fn qualify(select_model: bool) {
    let Some(config) = configuration() else {
        return;
    };
    let root = config.recording.parent().expect("fixture directory");
    let origin = Instant::now();
    let clock = ClockId::new(713).expect("clock identity");
    let generation = RuntimeGenerationId::new(714).expect("generation");
    let now = || crate::app::control_timestamp(origin, clock);
    let mut task = ModelTask::start(&config, generation, origin, clock)
        .expect("native task ready before controller");
    let mut client = task.take_client().expect("unique control endpoint");
    assert!(matches!(
        task.take_client(),
        Err(BootstrapError::ClientTransferred)
    ));
    let device = ClockedSimMobileBase::new(
        DEVICE,
        MAP,
        BODY,
        PlanarPose::new(MAP, 0.0, 0.0, 0.0).expect("initial pose"),
        || Ok(now()),
    )
    .expect("host-paced simulator");
    let initial = device.observe().expect("actual initial observation");
    let snapshot = StateSnapshot::with_ttl(
        initial.pose(),
        StateVersion::new(1),
        SOURCE,
        initial.observed_at(),
        Duration::from_secs(5),
    )
    .expect("source state");
    let at = now();
    let until = at
        .checked_add(Duration::from_secs(5))
        .expect("execution deadline");
    let policy_deadline = MotionPolicyDeadline::new(
        at.checked_add(Duration::from_secs(4))
            .expect("reserved stop window"),
    );
    let mut runtime = admit(&snapshot, at, until);
    let descriptor = super::super::descriptor().expect("reviewed model");
    let requested_at = now();
    let input = runtime
        .request_model_inference(
            InferenceId::from_u128(715),
            descriptor,
            &snapshot,
            requested_at,
            requested_at
                .checked_add(Duration::from_secs(1))
                .expect("model deadline"),
        )
        .expect("causally bound model request");
    client.try_submit(&input).expect("bounded submission");

    // Qualification startup only: no control loop exists and no motion has been
    // dispatched. A production scheduler must instead poll once at its tick.
    let available = if select_model {
        let (bound, result) = super::tests::receive(&mut client);
        assert_eq!(bound, input);
        Some(result.expect("native receipt"))
    } else {
        None
    };
    let supervisor = MotionSupervisor::new(
        now(),
        MotionSupervisorCadence::new(Duration::from_secs(2))
            .expect("qualification cadence, not a timing guarantee"),
    )
    .expect("supervisor");
    let control =
        MotionControlLoop::new(runtime, supervisor, device).expect("exclusive actuator owner");
    let runtime = drive_control(
        control,
        available.as_ref(),
        &descriptor,
        &snapshot,
        policy_deadline,
        now,
    );

    // Late response retirement happens after control exit and cannot become a
    // second dispatch or a response for a different request.
    if !select_model {
        let (bound, _) = super::tests::receive(&mut client);
        assert_eq!(bound, input);
    }
    drop(client); // Control endpoint must exit before the non-control join.
    task.finish()
        .expect("native unload and durable deployment seal after control exit");
    let recording = DeploymentStreamRecovery::<4>::read_from(
        &mut fs::File::open(&config.recording).expect("deployment recording"),
    )
    .expect("durable lifecycle history");
    assert_eq!(recording.status(), DeploymentStreamStatus::Complete);
    assert_eq!(recording.generation(), generation);
    assert_eq!(recording.episode_id(), EPISODE);
    assert_eq!(recording.history().receipts().len(), 2);
    let events: Vec<_> = runtime.events().copied().collect();
    let replay = CausalReplay::replay_with_deployment_history(
        EXECUTION,
        &events,
        None,
        EPISODE,
        recording.history(),
        2,
    )
    .expect("execution joins actual deployed native revision");
    assert_eq!(replay.selections_validated(), usize::from(select_model));
    fs::remove_file(&config.recording).expect("remove this fixture recording");
    fs::remove_dir(root).expect("remove this fixture empty root");
}

#[test]
fn host_clock_native_model_reaches_safety_device_verified_stop_and_deployment_replay() {
    qualify(true);
}

#[test]
fn host_clock_control_can_abandon_native_selection_and_retire_late_result_after_stop() {
    qualify(false);
}
