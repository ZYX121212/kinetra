//! Actual production parent monitor and supervisor executable, separate from raw test-parent commissioning.
use super::*;

fn supervised_public_session(
    native: &NativeFixture,
    root: &Path,
) -> kinetra_platform::process::WorkerSession {
    use kinetra_platform::process::{
        DiagnosticMode, OsIdentitySource, ProcessConfig, Supervisor, VisualSimulationLaunch,
    };
    let values = visual_file_arguments(native, root, "validation_00.rgb");
    let paths: Vec<_> = values.iter().map(PathBuf::from).collect();
    let launch =
        VisualSimulationLaunch::new_agent(&paths[0], &paths[1], &paths[2], &paths[3], &paths[4])
            .expect("independent public launch");
    let worker = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .join("kinetra-worker");
    Supervisor::spawn_visual(
        ProcessConfig {
            executable: worker,
            working_directory: native.path.clone(),
            runtime_root: std::env::temp_dir(),
            runtime_id: native.profile.runtime,
            manifest: HandshakeManifest::new(
                "visual-agent-sim-worker",
                env!("CARGO_PKG_VERSION"),
                1,
                4096,
                4096,
            )
            .expect("independent role"),
            expected_capability_digest: crate::vision_motion::capability_snapshot()
                .expect("compiled registry")
                .digest(),
            handshake_timeout: Duration::from_secs(10),
            shutdown_timeout: Duration::from_secs(5),
            diagnostics: DiagnosticMode::Null,
        },
        &launch,
        &mut OsIdentitySource,
    )
    .expect("actual independent parent supervision")
}
fn supervised_public_request(
    session: &kinetra_platform::process::WorkerSession,
    entity: kinetra_core::WorldEntityId,
    duration: Duration,
) -> AgentInvocationRequest {
    let discovery = session
        .visual_agent_discovery()
        .expect("public commissioning");
    let response = kinetra_agent::decode_agent_state_response(discovery.world_response().clone())
        .expect("SDK World decoder");
    assert_eq!(response.session_id(), discovery.accepted().session_id());
    assert_eq!(response.at(), discovery.accepted().accepted_at());
    let AgentState::WorldScene(scene) = response.state() else {
        panic!("original World scene");
    };
    let skill = &discovery.capabilities().skills()[0];
    AgentInvocationRequest::new(
        response.session_id(),
        InvocationId::from_u128(0xfd60),
        CorrelationId::new(2).expect("original invocation correlation"),
        skill.skill_id(),
        skill.revision(),
        response.at(),
        response
            .at()
            .checked_add(duration)
            .expect("original deadline"),
        AgentInvocationArguments::WorldMoveTo(
            response
                .select_world_entity_at(
                    discovery.accepted().session_id(),
                    scene.scene_revision(),
                    entity,
                    scene.entity(entity).expect("original record").version(),
                    response.at(),
                )
                .expect("SDK rechecks original scoped selection without renewing its lifetime"),
        ),
    )
    .expect("SDK full selection request")
}
fn verify_supervised_public_archive(
    root: &Path,
    runtime: kinetra_core::RuntimeId,
    generation: RuntimeGenerationId,
    result: &kinetra_platform::process::SupervisedAgentWorldOutcome,
) {
    let mut reader = AgentFrameReader::new(runtime, generation);
    let mut file = File::open(root.join("public-agent-call.frames")).expect("original public call");
    assert_eq!(
        reader.read(&mut file).expect("request").into_frame(),
        AgentFrame::InvokeSkill(result.request)
    );
    assert_eq!(
        reader.read(&mut file).expect("accepted").into_frame(),
        AgentFrame::InvocationAccepted(result.accepted)
    );
    let receipt = AgentFrameReader::new(runtime, generation)
        .read(
            &mut File::open(root.join("public-agent-receipt.frame"))
                .expect("original public receipt"),
        )
        .expect("closed receipt");
    assert_eq!(
        receipt.into_frame(),
        AgentFrame::InvocationReceipt(result.receipt)
    );
    assert_eq!(
        result.accepted.execution_id(),
        result.physical.execution_id()
    );
    assert_eq!(
        result.receipt.execution_id(),
        result.physical.execution_id()
    );
}
#[test]
fn native_visual_public_supervisor_api_retains_joint_success_cancel_shutdown_and_deadline() {
    use kinetra_platform::process::{ExitClass, SupervisedInvocationOutcome};
    for case in 0..4 {
        let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
            return;
        };
        finish(task, client);
        let root = native.path.join("public-supervised-recording");
        let session = supervised_public_session(&native, &root);
        let request = supervised_public_request(
            &session,
            native.profile.visual.entity,
            if case == 3 {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(4)
            },
        );
        assert!(
            session
                .start_world(
                    kinetra_protocol::WorldMoveToInvocationRequest::new(
                        native.profile.visual.entity,
                        4_000_000_000
                    )
                    .expect("legacy request")
                )
                .is_err(),
            "public mode rejects entity-only bypass"
        );
        let pending = session
            .start_agent_world(&request)
            .expect("bounded original SDK request");
        assert!(matches!(
            session.start_agent_world(&request),
            Err(kinetra_platform::process::InvocationError::Busy
                | kinetra_platform::process::InvocationError::BudgetExhausted)
        ));
        if case == 1 {
            thread::sleep(Duration::from_millis(120));
            pending
                .cancellation_handle()
                .cancel()
                .expect("actual caller cancellation");
        }
        let generation = session.generation_id();
        let (result, termination) = if case == 2 {
            let task = thread::spawn(move || {
                thread::sleep(Duration::from_millis(120));
                session.shutdown()
            });
            let result = pending
                .wait_outcome()
                .expect("joint original shutdown result");
            (
                result,
                task.join()
                    .expect("parent reap joined")
                    .expect("bounded worker shutdown"),
            )
        } else {
            let result = pending
                .wait_outcome()
                .expect("joint independently validated result");
            (result, session.shutdown().expect("bounded worker reap"))
        };
        assert_eq!(result.request, request);
        assert!(termination.reaped && termination.event_stream_complete);
        assert_eq!(
            termination.last_event_sequence,
            termination.last_acknowledged_event_sequence
        );
        assert_eq!(termination.exit_class == ExitClass::Clean, case == 0);
        assert_eq!(
            result.receipt.outcome(),
            match case {
                0 => SkillRunOutcome::Succeeded,
                1 | 2 => SkillRunOutcome::Cancelled,
                3 => SkillRunOutcome::DeadlineReached,
                _ => unreachable!(),
            }
        );
        assert_eq!(
            matches!(result.physical, SupervisedInvocationOutcome::Verified(_)),
            case == 0
        );
        verify_supervised_public_archive(&root, native.profile.runtime, generation, &result);
        assert!(!result.physical.events().is_empty());
        let archive = execution_archive(&root, native.profile.owner);
        assert_eq!(
            archive.world().execution().execution_id(),
            result.physical.execution_id()
        );
    }
    eprintln!(
        "native_visual_public_supervisor_api=true actual_worker=true actual_parent_monitor=true sdk_world_decoder=true full_selection=true original_deadline=true joint_physical_public_receipt=true complete_profile_before_ack=true exact_final_ack=true success=true cancel=true shutdown=true task_deadline=true original_public_archives=true legacy_bypass_rejected=true duplicate_slot_rejected=true reaped=true"
    );
}
#[test]
fn native_visual_public_supervisor_executable_completes_and_rejects_terminal_and_overwrite() {
    let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let debug = std::env::current_exe()
        .expect("test binary")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .to_path_buf();
    let binary = debug.join("kinetra-supervisor");
    assert!(
        binary.is_file(),
        "build actual supervisor before qualification"
    );
    for case in 0..3 {
        let root = native.path.join(format!("public-cli-{case}"));
        let mut command = Command::new(&binary);
        command
            .arg("--vision-agent-sim")
            .arg(debug.join("kinetra-worker"))
            .args(visual_file_arguments(&native, &root, "validation_00.rgb"));
        if case == 1 {
            command.args(["--duration-ms", "250"]);
        }
        if case == 2 {
            command.args(["--entity", "00000000000000000000000000000063"]);
        }
        let output = command.output().expect("actual supervisor process");
        let stdout = String::from_utf8(output.stdout).expect("output");
        let stderr = String::from_utf8(output.stderr).expect("errors");
        assert_eq!(
            output.status.success(),
            case == 0,
            "stdout={stdout} stderr={stderr}"
        );
        if case == 0 {
            assert!(stdout.contains(
                "visual_agent_discovery=validated world_response=original complete_selection=true"
            ));
            assert!(stdout.contains("visual_agent_receipt=Succeeded"));
            assert!(stdout.contains("visual_agent_execution=Verified public_receipt=matched final_ack=true clean_reaped=true"));
            assert!(stdout.contains("exit=Clean reaped=true stream_complete=true final_ack=true"));
            let before = std::fs::read(root.join("visual-episode.pb")).expect("original archive");
            let repeated = Command::new(&binary)
                .arg("--vision-agent-sim")
                .arg(debug.join("kinetra-worker"))
                .args(visual_file_arguments(&native, &root, "validation_00.rgb"))
                .output()
                .expect("existing root rejection");
            assert!(!repeated.status.success());
            assert_eq!(
                std::fs::read(root.join("visual-episode.pb")).expect("still original"),
                before
            );
        } else {
            assert!(!stdout.contains("visual_agent_execution=Verified"));
            if case == 1 {
                assert!(stdout.contains("visual_agent_receipt=DeadlineReached"));
                assert!(stdout.contains("visual_execution=Terminated"));
                assert!(stdout.contains("reaped=true stream_complete=true final_ack=true"));
            } else {
                assert!(!root.join("public-agent-receipt.frame").exists());
            }
        }
    }
    eprintln!(
        "native_visual_public_supervisor_entry=true actual_executable=true actual_worker=true public_discovery=true sdk_world_read=true full_selection=true joint_receipt=true actual_verified_stop=true original_archive=true exact_final_ack=true clean_reaped=true task_deadline_non_success=true unknown_entity_non_success=true no_overwrite=true"
    );
}

#[path = "vision_agent_fault_tests.rs"]
mod fault_tests;
