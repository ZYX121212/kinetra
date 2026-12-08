//! Dependency-minimal Kinetra supervisor entrypoint.

use std::{fs::OpenOptions, path::PathBuf, time::Duration};

use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityId, DeviceId, FrameId, LifecycleState,
    OperatingMode, PlanarPose, RuntimeId, SkillDescriptor, SkillId, SkillRequirementLimit,
    SkillRevision, WorldEntityId,
};
use kinetra_platform::process::{
    DiagnosticMode, ExitClass, OsIdentitySource, ProcessConfig, SupervisedInvocationOutcome,
    Supervisor, VisualSimulationLaunch, WorkerArguments,
};
use kinetra_protocol::{
    CapabilityDigest, CapabilityManifest, EpisodeArchive, HandshakeManifest,
    MAX_DEPLOYMENT_JOURNAL_RECEIPTS, MAX_EPISODE_ARCHIVE_EVENTS,
};

mod brain_sim;
mod learning_sim;

const USAGE: &str = "usage: kinetra-supervisor WORKER [WORKER_ROLE] [TARGET_X_METERS] [--archive NEW_EPISODE_FILE] [--model-runtime ABSOLUTE_LIBRARY --model-artifact ABSOLUTE_ONNX --model-recording NEW_ABSOLUTE_STREAM]";

fn main() {
    if let Err(error) = run() {
        eprintln!("kinetra-supervisor: {error}");
        std::process::exit(2);
    }
}

const VISUAL_USAGE: &str = "usage: kinetra-supervisor [--vision-sim | --vision-agent-sim] ABSOLUTE_WORKER ABSOLUTE_TRUST ABSOLUTE_LIBRARY ABSOLUTE_ONNX ABSOLUTE_FROZEN_RGB NEW_ABSOLUTE_RECORDING_DIRECTORY [--entity 32_HEX_DIGITS] [--duration-ms INTEGER]";

#[derive(Debug)]
struct VisualInvocationOptions {
    entity: Option<WorldEntityId>,
    max_duration_nanos: u64,
}

impl VisualInvocationOptions {
    fn parse(
        mut arguments: impl Iterator<Item = std::ffi::OsString>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut entity = None;
        let mut duration = None;
        while let Some(option) = arguments.next() {
            let value = arguments.next().ok_or(VISUAL_USAGE)?;
            let value = value.to_str().ok_or(VISUAL_USAGE)?;
            if option == "--entity" && entity.is_none() {
                if value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err("visual entity must contain exactly 32 hexadecimal digits".into());
                }
                let identity = u128::from_str_radix(value, 16)?;
                if identity == 0 {
                    return Err("visual entity must be nonzero".into());
                }
                entity = Some(WorldEntityId::from_u128(identity));
            } else if option == "--duration-ms" && duration.is_none() {
                if value.is_empty()
                    || value.len() > 4
                    || !value.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err("visual duration must be an integer from 100 to 5000 ms".into());
                }
                let nanos = value.parse::<u64>()? * 1_000_000;
                if !(kinetra_protocol::MIN_WORLD_DURATION_NANOS
                    ..=kinetra_protocol::MAX_WORLD_DURATION_NANOS)
                    .contains(&nanos)
                {
                    return Err("visual duration is outside the World invocation bounds".into());
                }
                duration = Some(nanos);
            } else {
                return Err(VISUAL_USAGE.into());
            }
        }
        Ok(Self {
            entity,
            max_duration_nanos: duration.unwrap_or(4_000_000_000),
        })
    }

    fn request(
        &self,
        default_entity: WorldEntityId,
    ) -> Result<
        kinetra_protocol::WorldMoveToInvocationRequest,
        kinetra_protocol::WorldInvocationError,
    > {
        kinetra_protocol::WorldMoveToInvocationRequest::new(
            self.entity.unwrap_or(default_entity),
            self.max_duration_nanos,
        )
    }
}

fn visual_paths(
    arguments: impl Iterator<Item = std::ffi::OsString>,
) -> Result<[PathBuf; 6], Box<dyn std::error::Error>> {
    let paths: Vec<_> = arguments.take(7).map(PathBuf::from).collect();
    let paths: [PathBuf; 6] = paths.try_into().map_err(|_| VISUAL_USAGE)?;
    if paths
        .iter()
        .any(|path| !path.is_absolute() || path.to_str().is_none())
    {
        return Err(VISUAL_USAGE.into());
    }
    Ok(paths)
}

// Only entrypoint composition: domain preparation, scope checking, execution,
// evidence acknowledgement and child ownership remain in existing contracts.
fn run_visual(
    mut arguments: impl Iterator<Item = std::ffi::OsString>,
    public: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let [worker, trust, library, model, rgb, recording] = visual_paths(arguments.by_ref().take(6))?;
    let options = VisualInvocationOptions::parse(arguments)?;
    let template = kinetra_protocol::read_visual_replay_trust(&mut std::fs::File::open(&trust)?)?;
    let launch = if public {
        VisualSimulationLaunch::new_agent(&trust, &library, &model, &rgb, &recording)?
    } else {
        VisualSimulationLaunch::new(&trust, &library, &model, &rgb, &recording)?
    };
    let request = options.request(template.visual.entity)?;
    let session = Supervisor::spawn_visual(
        ProcessConfig {
            executable: worker,
            working_directory: std::env::current_dir()?,
            runtime_root: std::env::temp_dir(),
            runtime_id: template.runtime,
            manifest: HandshakeManifest::new(
                if public {
                    "visual-agent-sim-worker"
                } else {
                    "visual-sim-stream-worker"
                },
                env!("CARGO_PKG_VERSION"),
                1,
                4096,
                4096,
            )?,
            expected_capability_digest: visual_capability_digest()?,
            handshake_timeout: Duration::from_secs(10),
            shutdown_timeout: Duration::from_secs(5),
            diagnostics: DiagnosticMode::Null,
        },
        &launch,
        &mut OsIdentitySource,
    )?;
    println!(
        "visual_request_entity={:032x} max_duration_nanos={}",
        request.entity().as_u128(),
        request.max_duration_nanos(),
    );
    let execution: Result<_, Box<dyn std::error::Error>> = if public {
        public_world_request(&session, request).and_then(|original| {
            let outcome = session.invoke_agent_world(&original)?;
            Ok((outcome.physical, Some(outcome.receipt)))
        })
    } else {
        session
            .invoke_world_outcome(request)
            .map(|physical| (physical, None))
            .map_err(Into::into)
    };
    // Always drain and reap before propagating an invocation failure. No file or
    // native work is added to the control loop, and original recordings survive.
    let termination = session.shutdown()?;
    let final_ack = termination.event_stream_complete
        && termination.last_event_sequence.is_some()
        && termination.last_event_sequence == termination.last_acknowledged_event_sequence;
    println!(
        "visual_recording={} exit={:?} reaped={} stream_complete={} final_ack={}",
        recording.display(),
        termination.exit_class,
        termination.reaped,
        termination.event_stream_complete,
        final_ack,
    );
    let (execution, public_receipt) = execution?;
    if let Some(receipt) = public_receipt {
        println!(
            "visual_agent_receipt={:?} session={} invocation={} execution={} terminal_nanos={} completed_primary_steps={}",
            receipt.outcome(),
            receipt.session_id(),
            receipt.invocation_id(),
            receipt.execution_id(),
            receipt.terminal_at().as_nanos(),
            receipt.completed_primary_steps()
        );
    }
    finish_visual_execution(execution, &termination, final_ack, public)
}

fn finish_visual_execution(
    execution: SupervisedInvocationOutcome,
    termination: &kinetra_platform::process::WorkerLossReceipt,
    final_ack: bool,
    public: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match execution {
        SupervisedInvocationOutcome::Verified(execution) => {
            println!(
                "visual_execution=Verified generation={} execution={} events={} stationary={}",
                execution.generation_id,
                execution.execution_id,
                execution.events.len(),
                execution.receipt.observation().velocity().is_stationary(),
            );
            if termination.exit_class != ExitClass::Clean
                || !termination.reaped
                || !termination.event_stream_complete
                || !final_ack
            {
                return Err("visual execution verified but worker drain was incomplete".into());
            }
            if public {
                println!(
                    "visual_agent_execution=Verified public_receipt=matched final_ack=true clean_reaped=true"
                );
            }
            Ok(())
        }
        SupervisedInvocationOutcome::Terminated(execution) => {
            println!(
                "visual_execution=Terminated generation={} execution={} events={} terminal={:?}",
                execution.generation_id,
                execution.execution_id,
                execution.events.len(),
                execution.receipt.termination(),
            );
            Err("visual execution terminated without success; original recording preserved".into())
        }
        SupervisedInvocationOutcome::VerifiedGripper(_) => {
            Err("unexpected gripper outcome for World invocation".into())
        }
    }
}

fn public_world_request(
    session: &kinetra_platform::process::WorkerSession,
    requested: kinetra_protocol::WorldMoveToInvocationRequest,
) -> Result<kinetra_protocol::AgentInvocationRequest, Box<dyn std::error::Error>> {
    let discovery = session
        .visual_agent_discovery()
        .ok_or("missing public discovery")?;
    let state = kinetra_agent::decode_agent_state_response(discovery.world_response().clone())?;
    if state.session_id() != discovery.accepted().session_id()
        || state.at() != discovery.accepted().accepted_at()
    {
        return Err("public World response scope mismatch".into());
    }
    let kinetra_agent::AgentState::WorldScene(scene) = state.state() else {
        return Err("public World response required".into());
    };
    let record = scene
        .entity(requested.entity())
        .ok_or("entity absent from original public scene")?;
    let selection = state.select_world_entity_at(
        discovery.accepted().session_id(),
        scene.scene_revision(),
        requested.entity(),
        record.version(),
        state.at(),
    )?;
    let skill = discovery
        .capabilities()
        .skills()
        .first()
        .ok_or("missing World skill")?;
    if !matches!(
        discovery.capabilities().arguments_for(skill.skill_id()),
        Some(kinetra_protocol::AgentSkillArguments::WorldMoveTo(_))
    ) {
        return Err("missing public World route".into());
    }
    let request = kinetra_protocol::AgentInvocationRequest::new(
        state.session_id(),
        kinetra_core::InvocationId::from_u128(0xfd60),
        kinetra_core::CorrelationId::new(2).ok_or("invalid invocation correlation")?,
        skill.skill_id(),
        skill.revision(),
        state.at(),
        state
            .at()
            .checked_add(Duration::from_nanos(requested.max_duration_nanos()))?,
        kinetra_protocol::AgentInvocationArguments::WorldMoveTo(selection),
    )?;
    println!("visual_agent_discovery=validated world_response=original complete_selection=true");
    Ok(request)
}

fn visual_capability_digest() -> Result<CapabilityDigest, Box<dyn std::error::Error>> {
    let capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(0xfd50),
        DeviceId::from_u128(0xfd01),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        false,
    );
    let skill = SkillDescriptor::new(
        SkillId::from_u128(0xfd51),
        SkillRevision::new(1)?,
        &[capability.capability_id()],
        SkillRequirementLimit::new(1)?,
        CancellationSupport::Supported,
    )?;
    Ok(CapabilityManifest::new(&[capability], &[skill])?.digest())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let worker = arguments.next().ok_or(USAGE)?;
    if worker == "--brain-model-replay" {
        return brain_sim::replay::run_model(arguments);
    }
    if worker == "--brain-sim-replay" {
        return brain_sim::replay::run(arguments);
    }
    if worker == "--brain-sim" {
        return brain_sim::run(arguments);
    }
    if worker == "--learning-memory-model-replay" {
        return learning_sim::replay_memory_model(arguments);
    }
    if worker == "--learning-context-model-replay" {
        return learning_sim::replay_context_model(arguments);
    }
    if worker == "--learning-model-replay" {
        return learning_sim::replay_model(arguments);
    }
    if worker == "--learning-sim" {
        return learning_sim::run(arguments);
    }
    if worker == "--vision-sim" || worker == "--vision-agent-sim" {
        return run_visual(arguments, worker == "--vision-agent-sim");
    }
    run_motion(worker, arguments)
}

fn run_motion(
    worker: std::ffi::OsString,
    mut arguments: impl Iterator<Item = std::ffi::OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    let worker_role = arguments
        .next()
        .map(|role| role.into_string().map_err(|_| "worker role is not UTF-8"))
        .transpose()?
        .unwrap_or_else(|| "deterministic-sim-worker".to_owned());
    let target = parse_target(&mut arguments)?;
    let options = RunOptions::parse(arguments)?;
    if options.model_recording.is_some() && worker_role != "deterministic-sim-worker" {
        return Err("native model bootstrap is only qualified for deterministic-sim-worker".into());
    }
    let archive_path = options.archive;
    // Reserve the exact new destination before starting physical work. A failed
    // run leaves an invalid empty file, never overwrites earlier evidence.
    let mut archive_file = archive_path
        .as_ref()
        .map(|path| OpenOptions::new().write(true).create_new(true).open(path))
        .transpose()?;
    let manifest = HandshakeManifest::new(&worker_role, env!("CARGO_PKG_VERSION"), 1, 64, 64)?;
    let mut identities = OsIdentitySource;
    let expected_capability_digest = expected_capability_digest(&worker_role)?;
    let session = Supervisor::spawn_with_arguments(
        ProcessConfig {
            executable: PathBuf::from(worker),
            working_directory: std::env::current_dir()?,
            runtime_root: std::env::temp_dir(),
            runtime_id: RuntimeId::new(1).ok_or("runtime identity must be non-zero")?,
            manifest,
            expected_capability_digest,
            handshake_timeout: Duration::from_secs(if options.model_recording.is_some() {
                10
            } else {
                2
            }),
            shutdown_timeout: Duration::from_secs(if options.model_recording.is_some() {
                5
            } else {
                1
            }),
            diagnostics: DiagnosticMode::Null,
        },
        &options.worker,
        &mut identities,
    )?;
    let capability_digest = session.capabilities().digest().into_bytes();
    let runtime_id = session.runtime_id();
    let generation = session.generation_id();
    let control_clock = session.worker_control_clock_id();
    let execution = session
        .start_move(target, 2_000_000_000)
        .and_then(kinetra_platform::process::PendingMove::wait);
    let termination = session.shutdown();
    let execution = execution?;
    let termination = termination?;
    if let Some(file) = &mut archive_file {
        save_archive(file, runtime_id, generation, &execution)?;
        if let Some(path) = &archive_path {
            println!("episode_archive={}", path.display());
        }
    }
    if let Some(path) = &options.model_recording {
        validate_completed_model_recording(
            path,
            generation,
            control_clock,
            termination.exit_class,
        )?;
        println!("model_deployment_recording={}", path.display());
    }
    let execution = match execution {
        SupervisedInvocationOutcome::Verified(execution) => execution,
        SupervisedInvocationOutcome::Terminated(execution) => {
            println!(
                "generation={} execution={} events={} terminal={:?} exit={:?} reaped={}",
                execution.generation_id,
                execution.execution_id,
                execution.events.len(),
                execution.receipt.termination(),
                termination.exit_class,
                termination.reaped
            );
            return Err("physical execution terminated without success; requested archive retains its terminal evidence".into());
        }
        SupervisedInvocationOutcome::VerifiedGripper(_) => {
            return Err("unexpected gripper outcome for motion invocation".into());
        }
    };
    println!(
        "generation={} capability_digest={capability_digest:02x?} execution={} events={} outcome={:?} target_x_meters={:.6} observed_x_meters={:.6} stationary={} exit={:?} reaped={}",
        execution.generation_id,
        execution.execution_id,
        execution.events.len(),
        execution.receipt.conclusion(),
        execution.receipt.verification().target().x_meters(),
        execution.receipt.observation().pose().x_meters(),
        execution.receipt.observation().velocity().is_stationary(),
        termination.exit_class,
        termination.reaped
    );
    Ok(())
}

fn validate_completed_model_recording(
    path: &std::path::Path,
    generation: kinetra_core::RuntimeGenerationId,
    control_clock: kinetra_core::ClockId,
    exit_class: ExitClass,
) -> Result<(), Box<dyn std::error::Error>> {
    if exit_class != ExitClass::Clean {
        return Err(format!(
            "model worker shutdown was {exit_class:?}; deployment recording may be incomplete"
        )
        .into());
    }
    // Cleanup has completed; bounded file validation cannot stall control.
    validate_model_recording(&mut std::fs::File::open(path)?, generation, control_clock)
}

// This is the fixed bootstrap profile, not native policy/deployment attribution.
// A clean child exit alone cannot establish a sealed, unloaded recording.
fn validate_model_recording(
    reader: &mut impl std::io::Read,
    generation: kinetra_core::RuntimeGenerationId,
    control_clock: kinetra_core::ClockId,
) -> Result<(), Box<dyn std::error::Error>> {
    use kinetra_core::{
        ClockDomain, ClockKind, EpisodeId, ModelDeploymentAction, ModelDeploymentOutcome,
        ModelDeploymentSnapshot, ModelId, ModelResourceRequirement, ModelRevision,
        ResourceCapacity, ResourceGeneration, ResourceId,
    };
    let recovered = kinetra_protocol::DeploymentStreamRecovery::<4>::read_from(reader)?;
    if recovered.generation() != generation {
        return Err("model deployment recording belongs to another worker generation".into());
    }
    // Pin the same qualified profile as worker/model_bootstrap.rs and
    // worker/motion.rs. Internal stream consistency alone does not bind a
    // coherent replacement to this requested bootstrap.
    let expected_resource = ModelResourceRequirement::new(
        ResourceId::from_u128(0xf003),
        ResourceGeneration::new(1).ok_or("bootstrap resource generation must be non-zero")?,
        ResourceCapacity::new(1).ok_or("bootstrap resource capacity must be non-zero")?,
    );
    if recovered.episode_id() != EpisodeId::from_u128(8)
        || recovered.history().model_id() != ModelId::from_u128(0xf000)
        || recovered.history().resource() != expected_resource
    {
        return Err("model deployment recording belongs to another bootstrap profile".into());
    }
    let journal = recovered.into_journal()?;
    let receipts = journal.history().receipts();
    let expected_clock = ClockDomain::new(ClockKind::Monotonic, control_clock);
    if receipts.iter().any(|receipt| {
        receipt.started_at().domain() != expected_clock
            || receipt.completed_at().domain() != expected_clock
    }) {
        return Err("model deployment recording belongs to another worker control clock".into());
    }
    let [load, unload] = receipts else {
        return Err("model bootstrap recording requires one load and one unload".into());
    };
    let ModelDeploymentAction::InitialLoad { target } = load.action() else {
        return Err("model bootstrap recording must begin with an initial load".into());
    };
    if target != ModelRevision::new(1)?
        || load.outcome() != ModelDeploymentOutcome::Committed
        || unload.outcome() != ModelDeploymentOutcome::Committed
        || unload.action() != (ModelDeploymentAction::UnloadActive { target })
        || journal.history().snapshot() != ModelDeploymentSnapshot::default()
    {
        return Err("model bootstrap recording does not prove committed load and cleanup".into());
    }
    Ok(())
}

struct RunOptions {
    archive: Option<PathBuf>,
    worker: WorkerArguments,
    model_recording: Option<PathBuf>,
}

fn parse_target(
    arguments: &mut impl Iterator<Item = std::ffi::OsString>,
) -> Result<PlanarPose, Box<dyn std::error::Error>> {
    let x = arguments
        .next()
        .map(|value| {
            value
                .into_string()
                .map_err(|_| "target x is not UTF-8")?
                .parse::<f64>()
                .map_err(|_| "target x is not a number")
        })
        .transpose()?
        .unwrap_or(0.25);
    Ok(PlanarPose::new(FrameId::from_u128(2), x, 0.0, 0.0)?)
}

impl RunOptions {
    fn parse(
        mut arguments: impl Iterator<Item = std::ffi::OsString>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut archive = None;
        let mut model: [Option<String>; 3] = std::array::from_fn(|_| None);
        while let Some(flag) = arguments.next() {
            let value = arguments.next().ok_or(USAGE)?;
            if flag == "--archive" && archive.is_none() {
                archive = Some(PathBuf::from(value));
                continue;
            }
            let index = match flag.to_str() {
                Some("--model-runtime") => 0,
                Some("--model-artifact") => 1,
                Some("--model-recording") => 2,
                _ => return Err(USAGE.into()),
            };
            let text = value.into_string().map_err(|_| "model path is not UTF-8")?;
            if model[index].is_some() || !std::path::Path::new(&text).is_absolute() {
                return Err("model bootstrap requires unique, absolute paths".into());
            }
            model[index] = Some(text);
        }
        let present = model.iter().filter(|value| value.is_some()).count();
        if present != 0 && present != 3 {
            return Err(
                "model bootstrap requires runtime, artifact and recording paths together".into(),
            );
        }
        let flags = ["--model-runtime", "--model-artifact", "--model-recording"];
        let pairs: Vec<_> = flags
            .iter()
            .zip(&model)
            .filter_map(|(flag, value)| value.as_deref().map(|value| (*flag, value)))
            .collect();
        let worker = WorkerArguments::new(&pairs)?;
        let model_recording = model[2].as_ref().map(PathBuf::from);
        if model_recording.is_some() && model_recording == archive {
            return Err(
                "model recording and physical archive require different destinations".into(),
            );
        }
        Ok(Self {
            archive,
            worker,
            model_recording,
        })
    }
}

fn save_archive(
    file: &mut std::fs::File,
    runtime: RuntimeId,
    generation: kinetra_core::RuntimeGenerationId,
    execution: &SupervisedInvocationOutcome,
) -> Result<(), Box<dyn std::error::Error>> {
    if !execution.stream_complete() {
        return Err("cannot archive an incomplete execution stream".into());
    }
    let events = execution
        .events()
        .iter()
        .map(|retained| retained.event)
        .collect();
    let archive =
        EpisodeArchive::<MAX_EPISODE_ARCHIVE_EVENTS, MAX_DEPLOYMENT_JOURNAL_RECEIPTS>::new(
            runtime,
            generation,
            events,
            execution.events().len() as u64,
            None,
        )?;
    // The supervised worker has already shut down. No actuator/control thread
    // can be stalled by this explicitly requested offline archive write.
    archive.write_to(file)?;
    file.sync_all()?;
    Ok(())
}

fn expected_capability_digest(role: &str) -> Result<CapabilityDigest, Box<dyn std::error::Error>> {
    let capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(4),
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let skill = SkillDescriptor::new(
        SkillId::from_u128(5),
        SkillRevision::new(1)?,
        &[capability.capability_id()],
        SkillRequirementLimit::new(1)?,
        CancellationSupport::Supported,
    )?;
    if role == "deterministic-sim-worker" {
        let gripper = CapabilityDescriptor::new(
            CapabilityId::from_u128(13),
            DeviceId::from_u128(12),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        );
        let gripper_skill = SkillDescriptor::new(
            SkillId::from_u128(14),
            SkillRevision::new(1)?,
            &[gripper.capability_id()],
            SkillRequirementLimit::new(1)?,
            CancellationSupport::Supported,
        )?;
        Ok(CapabilityManifest::new(&[capability, gripper], &[skill, gripper_skill])?.digest())
    } else {
        // Native motion-only profiles still pin their smaller manifest; no
        // wildcard discovery digest or capability trust downgrade is allowed.
        Ok(CapabilityManifest::new(&[capability], &[skill])?.digest())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_request_defaults_preserve_template_entity_and_four_second_budget() {
        let options = VisualInvocationOptions::parse(std::iter::empty()).expect("default options");
        let entity = WorldEntityId::from_u128(0xfd42);
        let request = options.request(entity).expect("default World request");
        assert_eq!(request.entity(), entity);
        assert_eq!(request.max_duration_nanos(), 4_000_000_000);
    }

    #[test]
    fn visual_request_preserves_explicit_selector_and_protocol_budget_boundaries() {
        for millis in ["100", "5000"] {
            for args in [
                [
                    "--entity",
                    "0123456789abcdefABCDEF9876543210",
                    "--duration-ms",
                    millis,
                ],
                [
                    "--duration-ms",
                    millis,
                    "--entity",
                    "0123456789abcdefABCDEF9876543210",
                ],
            ] {
                let options = VisualInvocationOptions::parse(args.into_iter().map(Into::into))
                    .expect("bounded explicit options");
                let request = options
                    .request(WorldEntityId::from_u128(1))
                    .expect("World request");
                assert_eq!(
                    request.entity().as_u128(),
                    0x0123_4567_89ab_cdef_abcd_ef98_7654_3210
                );
                assert_eq!(
                    request.max_duration_nanos(),
                    millis.parse::<u64>().expect("literal") * 1_000_000
                );
                assert_eq!(
                    kinetra_protocol::decode_world_invocation(
                        &kinetra_protocol::encode_world_invocation(request)
                    ),
                    Ok(request),
                );
            }
        }
    }

    #[test]
    fn visual_request_rejects_invalid_duplicate_and_foreign_options_before_spawn() {
        for args in [
            vec!["--entity"],
            vec!["--entity", "00000000000000000000000000000000"],
            vec!["--entity", "1"],
            vec!["--entity", "0x000000000000000000000000000001"],
            vec!["--entity", "gggggggggggggggggggggggggggggggg"],
            vec![
                "--entity",
                "00000000000000000000000000000001",
                "--entity",
                "00000000000000000000000000000002",
            ],
            vec!["--duration-ms"],
            vec!["--duration-ms", "0"],
            vec!["--duration-ms", "99"],
            vec!["--duration-ms", "5001"],
            vec!["--duration-ms", "18446744073709551615"],
            vec!["--duration-ms", "-100"],
            vec!["--duration-ms", "+100"],
            vec!["--duration-ms", "100.0"],
            vec!["--duration-ms", "1e3"],
            vec!["--duration-ms", "100", "--duration-ms", "200"],
            vec!["--archive", "/archive"],
            vec!["--target-x", "0.25"],
            vec!["--model-runtime", "/library"],
        ] {
            assert!(VisualInvocationOptions::parse(args.into_iter().map(Into::into)).is_err());
        }
    }

    #[test]
    fn visual_entry_requires_exact_absolute_paths_and_rejects_mixed_modes() {
        for args in [
            vec![],
            vec!["/missing"; 5],
            vec!["/missing"; 7],
            vec!["relative"; 6],
            vec!["/worker", "/trust", "/lib", "/model", "/rgb", "--archive"],
        ] {
            assert!(visual_paths(args.into_iter().map(std::ffi::OsString::from)).is_err());
        }
        let paths = [
            "/worker",
            "/trust",
            "/library",
            "/model",
            "/rgb",
            "/new-root",
        ];
        assert_eq!(
            visual_paths(paths.into_iter().map(std::ffi::OsString::from)).expect("literal paths"),
            paths.map(PathBuf::from),
        );
    }

    #[test]
    fn optional_bootstrap_requires_three_absolute_unique_paths() {
        let model = [
            "--model-runtime",
            "/tmp/runtime",
            "--model-artifact",
            "/tmp/model",
            "--model-recording",
            "/tmp/recording",
        ];
        let parsed = RunOptions::parse(model.into_iter().map(std::ffi::OsString::from))
            .expect("complete model options");
        assert_eq!(
            parsed.model_recording,
            Some(PathBuf::from("/tmp/recording"))
        );
        for invalid in [
            vec!["--model-runtime", "/tmp/runtime"],
            vec!["--model-runtime", "relative"],
            vec!["--archive", "a", "--archive", "b"],
            // Host execution is not exposed until its parent replay boundary
            // is approved and qualified; reject it before spawning any worker.
            model
                .into_iter()
                .chain(["--motion-clock", "host"])
                .collect(),
            model
                .into_iter()
                .chain(["--model-runtime", "/tmp/other"])
                .collect(),
            model
                .into_iter()
                .chain(["--archive", "/tmp/recording"])
                .collect(),
        ] {
            assert!(RunOptions::parse(invalid.into_iter().map(std::ffi::OsString::from)).is_err());
        }
    }

    #[test]
    fn archive_only_and_rule_only_options_remain_supported() {
        let empty = RunOptions::parse(std::iter::empty()).expect("rule-only default");
        assert!(empty.archive.is_none());
        assert!(empty.model_recording.is_none());
        let archive = RunOptions::parse(
            ["--archive", "episode"]
                .into_iter()
                .map(std::ffi::OsString::from),
        )
        .expect("archive only");
        assert_eq!(archive.archive, Some(PathBuf::from("episode")));
        assert!(archive.model_recording.is_none());
    }

    #[test]
    fn deterministic_profile_includes_the_gripper_without_weakening_native_motion_pin() {
        assert_ne!(
            expected_capability_digest("deterministic-sim-worker").unwrap(),
            expected_capability_digest("mujoco-worker").unwrap()
        );
    }

    fn bootstrap_recording(unload: bool, committed: bool) -> Vec<u8> {
        use kinetra_core::*;
        bootstrap_recording_with_identity(
            unload,
            committed,
            EpisodeId::from_u128(8),
            ModelId::from_u128(0xf000),
            ModelResourceRequirement::new(
                ResourceId::from_u128(0xf003),
                ResourceGeneration::new(1).unwrap(),
                ResourceCapacity::new(1).unwrap(),
            ),
            ModelRevision::new(1).unwrap(),
            ClockDomain::monotonic(1).unwrap(),
        )
    }

    fn bootstrap_recording_with_identity(
        unload: bool,
        committed: bool,
        episode: kinetra_core::EpisodeId,
        model: kinetra_core::ModelId,
        resource: kinetra_core::ModelResourceRequirement,
        revision: kinetra_core::ModelRevision,
        clock: kinetra_core::ClockDomain,
    ) -> Vec<u8> {
        use kinetra_core::*;
        let time = |n| Timestamp::from_nanos(clock, n);
        let empty = ModelDeploymentSnapshot::default();
        let active = ModelDeploymentSnapshot::new(Some(revision), None).unwrap();
        let mut writer = kinetra_protocol::DeploymentStreamWriter::<_, 4>::new(
            Vec::new(),
            episode,
            RuntimeGenerationId::new(3).unwrap(),
            model,
            resource,
        )
        .unwrap();
        for index in 1..=if unload { 2 } else { 1 } {
            let owner = ExecutionId::from_u128(index);
            let start = time(u64::try_from(index).unwrap() * 10);
            let end = start.checked_add(Duration::from_nanos(1)).unwrap();
            let lease = committed.then(|| {
                let lease = ResourceLease::from_request(
                    ResourceRequest::new(
                        resource.resource_id(),
                        resource.generation(),
                        owner,
                        resource.units(),
                        4,
                        start,
                        start.checked_add(Duration::from_nanos(5)).unwrap(),
                    )
                    .unwrap(),
                    start,
                );
                ModelDeploymentLeaseEvidence::new(resource, owner, start, end, lease).unwrap()
            });
            let (action, before, after) = if index == 1 {
                (
                    ModelDeploymentAction::InitialLoad { target: revision },
                    empty,
                    active,
                )
            } else {
                (
                    ModelDeploymentAction::UnloadActive { target: revision },
                    active,
                    empty,
                )
            };
            let receipt = ModelDeploymentReceipt::new(
                CorrelationId::new(index).unwrap(),
                owner,
                model,
                action,
                before,
                if committed { after } else { before },
                start,
                end,
                lease,
                if committed {
                    ModelDeploymentOutcome::Committed
                } else {
                    ModelDeploymentOutcome::Rejected(
                        ModelDeploymentFailureReason::ResourceUnavailable,
                    )
                },
            )
            .unwrap();
            writer
                .append(&receipt, u64::try_from(index).unwrap())
                .unwrap();
        }
        writer.finish(if unload { 2 } else { 1 }).unwrap()
    }

    #[test]
    fn model_recording_rejects_coherent_foreign_bootstrap_identity() {
        use kinetra_core::*;
        let episode = EpisodeId::from_u128(8);
        let model = ModelId::from_u128(0xf000);
        let resource = |id, generation, units| {
            ModelResourceRequirement::new(
                ResourceId::from_u128(id),
                ResourceGeneration::new(generation).unwrap(),
                ResourceCapacity::new(units).unwrap(),
            )
        };
        let expected_resource = resource(0xf003, 1, 1);
        let revision = ModelRevision::new(1).unwrap();
        for (episode, model, resource, revision) in [
            (EpisodeId::from_u128(9), model, expected_resource, revision),
            (
                episode,
                ModelId::from_u128(0xf099),
                expected_resource,
                revision,
            ),
            (episode, model, resource(0xf099, 1, 1), revision),
            (episode, model, resource(0xf003, 2, 1), revision),
            (episode, model, resource(0xf003, 1, 2), revision),
            (
                episode,
                model,
                expected_resource,
                ModelRevision::new(2).unwrap(),
            ),
        ] {
            let stream = bootstrap_recording_with_identity(
                true,
                true,
                episode,
                model,
                resource,
                revision,
                ClockDomain::monotonic(1).unwrap(),
            );
            // Each replacement is fully sealed and internally consistent; it
            // is foreign to the parent's qualified bootstrap profile.
            let recovered =
                kinetra_protocol::DeploymentStreamRecovery::<4>::read_from(&mut stream.as_slice())
                    .unwrap();
            recovered.into_journal().unwrap();
            assert!(
                validate_model_recording(
                    &mut stream.as_slice(),
                    RuntimeGenerationId::new(3).unwrap(),
                    ClockId::new(1).unwrap(),
                )
                .is_err(),
                "foreign episode/model/resource/revision accepted"
            );
        }
    }

    #[test]
    fn model_recording_rejects_coherent_foreign_control_clocks() {
        use kinetra_core::*;
        for clock in [
            ClockDomain::simulation(1).unwrap(),
            ClockDomain::monotonic(2).unwrap(),
        ] {
            let stream = bootstrap_recording_with_identity(
                true,
                true,
                EpisodeId::from_u128(8),
                ModelId::from_u128(0xf000),
                ModelResourceRequirement::new(
                    ResourceId::from_u128(0xf003),
                    ResourceGeneration::new(1).unwrap(),
                    ResourceCapacity::new(1).unwrap(),
                ),
                ModelRevision::new(1).unwrap(),
                clock,
            );
            kinetra_protocol::DeploymentStreamRecovery::<4>::read_from(&mut stream.as_slice())
                .unwrap()
                .into_journal()
                .unwrap();
            assert!(
                validate_model_recording(
                    &mut stream.as_slice(),
                    RuntimeGenerationId::new(3).unwrap(),
                    ClockId::new(1).unwrap()
                )
                .is_err(),
                "native bootstrap accepted a coherent foreign-clock deployment stream"
            );
        }
    }

    #[test]
    fn model_recording_requires_sealed_matching_generation_and_completed_cleanup() {
        let generation = kinetra_core::RuntimeGenerationId::new(3).unwrap();
        let valid = bootstrap_recording(true, true);
        validate_model_recording(
            &mut valid.as_slice(),
            generation,
            kinetra_core::ClockId::new(1).unwrap(),
        )
        .unwrap();
        assert!(
            validate_model_recording(
                &mut valid.as_slice(),
                kinetra_core::RuntimeGenerationId::new(5).unwrap(),
                kinetra_core::ClockId::new(1).unwrap(),
            )
            .is_err()
        );
        for invalid in [
            bootstrap_recording(false, true),
            bootstrap_recording(false, false),
        ] {
            assert!(
                validate_model_recording(
                    &mut invalid.as_slice(),
                    generation,
                    kinetra_core::ClockId::new(1).unwrap()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn model_recording_rejects_missing_torn_and_corrupt_artifacts() {
        let generation = kinetra_core::RuntimeGenerationId::new(3).unwrap();
        let valid = bootstrap_recording(true, true);
        let clock = kinetra_core::ClockId::new(1).unwrap();
        assert!(validate_model_recording(&mut &[][..], generation, clock).is_err());
        for end in 0..valid.len() {
            assert!(validate_model_recording(&mut &valid[..end], generation, clock).is_err());
        }
        let mut corrupt = valid;
        let last = corrupt.len() - 1;
        corrupt[last] ^= 1;
        assert!(validate_model_recording(&mut corrupt.as_slice(), generation, clock).is_err());
    }
}
