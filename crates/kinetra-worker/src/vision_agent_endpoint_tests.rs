//! Actual public worker process, commissioned socket and independently bound evidence.
use super::*;
use kinetra_agent::{
    AgentFrame, AgentFrameReader, AgentFrameWriter, AgentState, AgentStateQuery, AgentStateRequest,
};
use kinetra_core::{CorrelationId, InvocationId, SessionId, SkillRunOutcome};
use kinetra_platform::process::{
    WorldPreparedEvidence, WorldSessionCallExpectation, WorldSessionOutcomeEvidenceReceiver,
    WorldSessionStopPolicy,
};
use kinetra_protocol::{
    AgentCapabilityRequest, AgentInvocationAccepted, AgentInvocationArguments,
    AgentInvocationRequest, AgentSessionAccepted, FrameReader, FrameWriter, HandshakeManifest,
    MessageKind, WorldSessionPreparation, decode_discovery_snapshot, wire,
};
use std::{
    io::Read,
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct PublicChild {
    native: NativeFixture,
    child: VisualSessionChild,
    root: PathBuf,
    peer: UnixStream,
    reader: FrameReader,
    writer: FrameWriter,
    ready: AgentSessionAccepted,
    prepared: WorldPreparedEvidence,
    generation: RuntimeGenerationId,
}
fn start(case: u128) -> Option<PublicChild> {
    let (native, task, client) = NativeFixture::start(0, false, false, None)?;
    finish(task, client);
    let binary = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .join("kinetra-worker");
    assert!(binary.is_file(), "build actual worker before qualification");
    let root = native.path.join("public-session-recording");
    let socket = PathBuf::from(format!("/tmp/kvpa-{}-{case}", std::process::id()));
    let listener = UnixListener::bind(&socket).expect("owned private endpoint");
    let _socket_guard = VisualSessionSocket(socket.clone());
    listener.set_nonblocking(true).expect("bounded accept");
    let generation = RuntimeGenerationId::new(0xbb00 + case).expect("new independent generation");
    let mut arguments = visual_file_arguments(&native, &root, "validation_00.rgb");
    arguments.extend([
        socket.to_string_lossy().into_owned(),
        format!("{:032x}", generation.as_u128()),
    ]);
    let child = VisualSessionChild(
        Command::new(binary)
            .arg("--vision-agent-sim")
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("actual public worker"),
    );
    let until = Instant::now() + Duration::from_secs(4);
    let mut peer = loop {
        match listener.accept() {
            Ok((peer, _)) => break peer,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < until, "bounded actual accept");
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => panic!("private accept: {e}"),
        }
    };
    peer.set_nonblocking(false)
        .expect("commissioned bounded blocking I/O");
    peer.set_read_timeout(Some(Duration::from_secs(8)))
        .expect("bounded read");
    peer.set_write_timeout(Some(Duration::from_secs(1)))
        .expect("bounded write");
    let (reader, writer, ready, prepared) = commission(&native, &root, &mut peer, generation);
    Some(PublicChild {
        native,
        child,
        root,
        peer,
        reader,
        writer,
        ready,
        prepared,
        generation,
    })
}
fn commission(
    native: &NativeFixture,
    root: &Path,
    mut peer: &mut UnixStream,
    generation: RuntimeGenerationId,
) -> (
    FrameReader,
    FrameWriter,
    AgentSessionAccepted,
    WorldPreparedEvidence,
) {
    let correlation = correlation();
    let manifest = HandshakeManifest::new(
        "visual-agent-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        4096,
        4096,
    )
    .expect("independent manifest");
    let mut writer = FrameWriter::new(native.profile.runtime, generation);
    let mut reader = FrameReader::new(native.profile.runtime, generation);
    writer
        .write(
            &mut peer,
            MessageKind::Hello,
            correlation,
            &wire::Hello {
                challenge: vec![7; 32],
                role: manifest.role().into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("real Hello");
    let hello = reader
        .read::<wire::HelloAccepted>(&mut peer, MessageKind::HelloAccepted)
        .expect("real challenge response")
        .body;
    assert_eq!(hello.challenge, vec![7; 32]);
    assert_eq!(hello.role, manifest.role());
    writer
        .write(
            &mut peer,
            MessageKind::DiscoveryRequest,
            correlation,
            &wire::DiscoveryRequest {},
        )
        .expect("manifest barrier");
    let discovery = reader
        .read::<wire::DiscoverySnapshot>(&mut peer, MessageKind::DiscoverySnapshot)
        .expect("ready after native retirement");
    let snapshot = decode_discovery_snapshot(&discovery.body).expect("typed manifest");
    assert_eq!(
        snapshot.digest().into_bytes().as_slice(),
        hello.capability_digest
    );
    let mut reader = AgentFrameReader::from_protocol_reader(reader);
    let ready = reader.read(&mut peer).expect("commissioned public session");
    assert_eq!(ready.correlation_id(), correlation);
    let AgentFrame::SessionAccepted(ready) = ready.into_frame() else {
        panic!("public session acceptance");
    };
    assert_eq!(
        ready.session_id().as_u128().to_be_bytes().as_slice(),
        hello.session_id
    );
    assert_eq!(ready.capability_digest(), snapshot.digest());
    let clock = kinetra_core::ClockId::new(u128::from_be_bytes(
        hello.clock_ids[0]
            .as_slice()
            .try_into()
            .expect("clock bytes"),
    ))
    .expect("handshake clock");
    let trust = super::super::read_profile(
        &mut File::open(root.join("simulation.pb")).expect("independent prepared config"),
    )
    .expect("trust");
    let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(root.join("world-source.pb")).expect("closed World source"),
    )
    .expect("source");
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(root.join("calibration-source.pb")).expect("closed calibration"),
        native.profile.owner,
    )
    .expect("calibration");
    let prepared = WorldPreparedEvidence::from_simulation_launch(
        native.profile,
        trust,
        clock,
        generation,
        &source,
        &calibration,
    )
    .expect("independent launch binding");
    assert!(root.join("attempts/deployment.stream").is_file());
    (reader.into_protocol_reader(), writer, ready, prepared)
}
fn correlation() -> CorrelationId {
    CorrelationId::new(3).expect("original correlation")
}
fn discover_and_read(child: &mut PublicChild, case: u128) -> AgentInvocationRequest {
    let runtime = child.native.profile.runtime;
    let placeholder_reader = FrameReader::new(runtime, child.generation);
    let placeholder_writer = FrameWriter::new(runtime, child.generation);
    let mut reader = AgentFrameReader::from_protocol_reader(std::mem::replace(
        &mut child.reader,
        placeholder_reader,
    ));
    let mut writer = AgentFrameWriter::from_protocol_writer(std::mem::replace(
        &mut child.writer,
        placeholder_writer,
    ));
    writer
        .write(
            &mut child.peer,
            correlation(),
            &AgentFrame::CapabilityRequest(
                AgentCapabilityRequest::new(child.ready.session_id()).expect("request"),
            ),
        )
        .expect("public discovery");
    let discovered = reader
        .read(&mut child.peer)
        .expect("actual public snapshot");
    assert_eq!(discovered.correlation_id(), correlation());
    let AgentFrame::CapabilitySnapshot {
        session_id,
        snapshot,
    } = discovered.into_frame()
    else {
        panic!("public snapshot");
    };
    assert_eq!(session_id, child.ready.session_id());
    assert_eq!(snapshot.skills().len(), 1);
    let skill = &snapshot.skills()[0];
    assert_eq!(skill.skill_id(), kinetra_core::SkillId::from_u128(0xfd51));
    assert!(
        matches!(snapshot.arguments_for(skill.skill_id()), Some(kinetra_protocol::AgentSkillArguments::WorldMoveTo(profile)) if profile.control_frame()==child.native.profile.control_frame && profile.minimum_confidence()==child.native.profile.minimum_confidence)
    );
    let read = AgentStateRequest::new(
        session_id,
        AgentStateQuery::WorldScene,
        child.ready.accepted_at(),
    )
    .expect("World read");
    writer
        .write(
            &mut child.peer,
            correlation(),
            &AgentFrame::StateRequest(read),
        )
        .expect("public state request");
    let response = reader.read(&mut child.peer).expect("actual World response");
    assert_eq!(response.correlation_id(), correlation());
    let AgentFrame::StateResponse(response) = response.into_frame() else {
        panic!("state response");
    };
    let AgentState::WorldScene(scene) = response.state() else {
        panic!("World scene");
    };
    let selection = kinetra_core::WorldEntitySelection::new(
        scene
            .entity(child.native.profile.visual.entity)
            .expect("selected entity"),
        scene.scene_revision(),
    );
    assert_eq!(selection, child.prepared.publication().selection());
    let request = public_request(child, case, session_id, skill, selection, scene.at());
    writer
        .write(
            &mut child.peer,
            correlation(),
            &AgentFrame::InvokeSkill(request),
        )
        .expect("actual public invocation");
    child.reader = reader.into_protocol_reader();
    child.writer = writer.into_protocol_writer();
    request
}
fn public_request(
    child: &PublicChild,
    case: u128,
    session_id: SessionId,
    skill: &kinetra_core::SkillDescriptor,
    selection: kinetra_core::WorldEntitySelection,
    scene_at: Timestamp,
) -> AgentInvocationRequest {
    let duration = if case == 3 || case == 9 {
        Duration::from_millis(250)
    } else {
        Duration::from_secs(4)
    };
    let mut session = session_id;
    let mut revision = skill.revision();
    let mut arguments = AgentInvocationArguments::WorldMoveTo(selection);
    if case == 5 {
        session = SessionId::from_u128(99);
    }
    if case == 6 {
        revision = kinetra_core::SkillRevision::new(2).expect("foreign revision");
    }
    if case == 7 {
        let old = selection.record();
        let record = kinetra_core::WorldEntityRecord::new(
            old.entity_id(),
            old.class(),
            old.geometry(),
            old.confidence(),
            old.version(),
            kinetra_core::StateSourceId::from_u128(99),
            old.observed_at(),
            old.valid_until(),
        )
        .expect("same entity and coordinates, foreign source");
        arguments = AgentInvocationArguments::WorldMoveTo(kinetra_core::WorldEntitySelection::new(
            record,
            selection.scene_revision(),
        ));
    }
    if case == 8 {
        arguments = AgentInvocationArguments::MotionMoveTo(
            kinetra_core::PlanarPose::new(child.native.profile.control_frame, 0.25, 0.0, 0.0)
                .expect("coordinate downgrade"),
        );
    }
    let at = if case == 9 {
        child
            .ready
            .accepted_at()
            .checked_add(Duration::from_secs(1))
            .expect("future declaration")
    } else {
        scene_at
    };
    AgentInvocationRequest::new(
        session,
        InvocationId::from_u128(0xfd60),
        correlation(),
        skill.skill_id(),
        revision,
        at,
        at.checked_add(duration).expect("original deadline"),
        arguments,
    )
    .expect("well-formed public call")
}
fn receive_acceptance(
    child: &mut PublicChild,
    request: &AgentInvocationRequest,
) -> Result<AgentInvocationAccepted, kinetra_agent::AgentFrameError> {
    let reader = std::mem::replace(
        &mut child.reader,
        FrameReader::new(child.native.profile.runtime, child.generation),
    );
    let mut reader = AgentFrameReader::from_protocol_reader(reader);
    let response = reader.read(&mut child.peer);
    child.reader = reader.into_protocol_reader();
    let response = response?;
    assert_eq!(response.correlation_id(), correlation());
    let AgentFrame::InvocationAccepted(accepted) = response.into_frame() else {
        panic!("public acceptance");
    };
    assert_eq!(accepted.invocation_id(), request.invocation_id());
    assert_eq!(accepted.session_id(), request.session_id());
    assert_eq!(accepted.accepted_at(), request.requested_at());
    assert_eq!(
        accepted.execution_id(),
        kinetra_core::ExecutionId::from_u128(0xfd61)
    );
    Ok(accepted)
}
fn bind(
    child: &PublicChild,
    request: &AgentInvocationRequest,
    accepted: AgentInvocationAccepted,
) -> kinetra_platform::process::WorldSessionEvidenceExpectation {
    let duration = request
        .deadline()
        .checked_duration_since(request.requested_at())
        .expect("original finite duration");
    let call = WorldSessionCallExpectation {
        request: kinetra_protocol::WorldMoveToInvocationRequest::new(
            child.native.profile.visual.entity,
            u64::try_from(duration.as_nanos()).expect("bounded duration"),
        )
        .expect("independent original budget"),
        correlation: correlation(),
        invocation: InvocationId::from_u128(0xfd60),
        execution: kinetra_core::ExecutionId::from_u128(0xfd61),
        intent: kinetra_core::IntentId::from_u128(0xfd62),
        principal: kinetra_core::PrincipalId::from_u128(0xfd63),
        session: child.ready.session_id(),
        skill: kinetra_core::SkillId::from_u128(0xfd51),
        revision: kinetra_core::SkillRevision::new(1).expect("original revision"),
        capability: kinetra_core::CapabilityId::from_u128(0xfd50),
        authority: kinetra_core::AuthorityId::from_u128(0xfd66),
        device: kinetra_core::DeviceId::from_u128(0xfd01),
        body_frame: crate::motion::BODY,
        heartbeat_window: Duration::from_secs(1),
        permit_use_limit: kinetra_core::PermitUseLimit::new(402).expect("original permit budget"),
    };
    let preparation = WorldSessionPreparation::read_from(
        &mut File::open(child.root.join("world-session-preparation.pb"))
            .expect("durable pre-admission scope"),
    )
    .expect("preparation");
    child
        .prepared
        .bind_agent_session(&preparation, &call, request, accepted)
        .expect("complete selection and original public call binding")
}
fn finish_child(child: &mut PublicChild, success: bool) {
    let until = Instant::now() + Duration::from_secs(8);
    let status = loop {
        if let Some(status) = child.child.0.try_wait().expect("owned child status") {
            break status;
        }
        assert!(Instant::now() < until, "bounded child reap");
        thread::sleep(Duration::from_millis(5));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .child
        .0
        .stdout
        .take()
        .expect("stdout")
        .take(65536)
        .read_to_string(&mut stdout)
        .expect("bounded output");
    child
        .child
        .0
        .stderr
        .take()
        .expect("stderr")
        .take(65536)
        .read_to_string(&mut stderr)
        .expect("bounded errors");
    assert_eq!(status.success(), success, "stdout={stdout} stderr={stderr}");
    if success {
        assert!(stdout.contains("public_receipt=confirmed"));
    } else {
        assert!(!stdout.contains("visual_agent_session=verified"));
    }
}
fn retain_outcome(
    child: &mut PublicChild,
    case: u128,
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
) -> Option<kinetra_platform::process::WorldSessionOutcomeReceipt> {
    let mut receiver = WorldSessionOutcomeEvidenceReceiver::new(
        *expected,
        correlation(),
        if case == 1 {
            WorldSessionStopPolicy::CallerCancellation
        } else if case == 4 {
            WorldSessionStopPolicy::Shutdown
        } else {
            WorldSessionStopPolicy::WatchdogOnly
        },
    )
    .expect("independent allowed policy");
    let first = first_outcome_batch(child, case);
    let mut batch = first;
    loop {
        let retained = receiver
            .retain_frame(batch)
            .expect("atomic independent profile before any final ACK");
        child
            .prepared
            .validate_consuming_episode(retained.episode_id)
            .expect("separate physical Episode");
        if retained.receipt.is_some() && case == 10 {
            child
                .peer
                .shutdown(std::net::Shutdown::Both)
                .expect("withhold exact final ACK");
            return None;
        }
        child
            .writer
            .write(
                &mut child.peer,
                MessageKind::EvidenceAck,
                correlation(),
                &wire::EvidenceAck {
                    episode_id: retained.episode_id.as_u128().to_be_bytes().to_vec(),
                    contiguous_sequence: retained.contiguous_sequence.get(),
                },
            )
            .expect("exact original ACK");
        if let Some(receipt) = retained.receipt {
            return Some(receipt);
        }
        batch = child
            .reader
            .read::<wire::ExecutionEventBatch>(&mut child.peer, MessageKind::ExecutionEventBatch)
            .expect("next original batch");
    }
}
fn first_outcome_batch(
    child: &mut PublicChild,
    case: u128,
) -> kinetra_protocol::ReceivedFrame<wire::ExecutionEventBatch> {
    if case == 0 || case == 10 {
        let writer = std::mem::replace(
            &mut child.writer,
            FrameWriter::new(child.native.profile.runtime, child.generation),
        );
        let mut stream = child.peer.try_clone().expect("single writer ownership");
        let session = child.ready.session_id();
        let done = Arc::new(AtomicBool::new(false));
        let sender_done = Arc::clone(&done);
        let sender = thread::spawn(move || {
            let mut writer = writer;
            while !sender_done.load(Ordering::Acquire) {
                if writer
                    .write(
                        &mut stream,
                        MessageKind::SessionHeartbeat,
                        correlation(),
                        &wire::SessionHeartbeat {
                            session_id: session.as_u128().to_be_bytes().to_vec(),
                        },
                    )
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            writer
        });
        let first = child
            .reader
            .read::<wire::ExecutionEventBatch>(&mut child.peer, MessageKind::ExecutionEventBatch);
        done.store(true, Ordering::Release);
        child.writer = sender
            .join()
            .expect("heartbeat writer reaped and transferred");
        first.expect("first original physical batch")
    } else {
        if case == 1 {
            thread::sleep(Duration::from_millis(120));
            child
                .writer
                .write(
                    &mut child.peer,
                    MessageKind::CancellationRequest,
                    correlation(),
                    &wire::CancellationRequest {
                        invocation_id: 0xfd60_u128.to_be_bytes().to_vec(),
                    },
                )
                .expect("actual cancellation");
        }
        if case == 4 {
            thread::sleep(Duration::from_millis(120));
            child
                .writer
                .write(
                    &mut child.peer,
                    MessageKind::GracefulShutdown,
                    correlation(),
                    &wire::GracefulShutdown {},
                )
                .expect("actual shutdown");
        }
        child
            .reader
            .read::<wire::ExecutionEventBatch>(&mut child.peer, MessageKind::ExecutionEventBatch)
            .expect("original stopped outcome")
    }
}
fn verify_public_receipt(
    child: &mut PublicChild,
    case: u128,
    physical: kinetra_platform::process::WorldSessionOutcomeReceipt,
    request: &AgentInvocationRequest,
) {
    let reader = std::mem::replace(
        &mut child.reader,
        FrameReader::new(child.native.profile.runtime, child.generation),
    );
    let mut reader = AgentFrameReader::from_protocol_reader(reader);
    let response = reader
        .read(&mut child.peer)
        .expect("public receipt only after final exact ACK");
    assert_eq!(response.correlation_id(), request.correlation_id());
    let AgentFrame::InvocationReceipt(receipt) = response.into_frame() else {
        panic!("public final receipt");
    };
    let (outcome, at) = match physical {
        kinetra_platform::process::WorldSessionOutcomeReceipt::Verified(receipt) => {
            (SkillRunOutcome::Succeeded, receipt.recorded_at())
        }
        kinetra_platform::process::WorldSessionOutcomeReceipt::Terminated(receipt) => (
            if case == 2 {
                SkillRunOutcome::LeaseExpired
            } else if case == 3 {
                SkillRunOutcome::DeadlineReached
            } else {
                SkillRunOutcome::Cancelled
            },
            receipt.recorded_at(),
        ),
    };
    assert_eq!(receipt.session_id(), request.session_id());
    assert_eq!(receipt.invocation_id(), request.invocation_id());
    assert_eq!(
        receipt.execution_id(),
        kinetra_core::ExecutionId::from_u128(0xfd61)
    );
    assert_eq!(receipt.terminal_at(), at);
    assert_eq!(receipt.outcome(), outcome);
    child.reader = reader.into_protocol_reader();
    child
        .reader
        .read::<wire::WorkerDraining>(&mut child.peer, MessageKind::WorkerDraining)
        .expect("stopped final drain after public receipt");
    let mut stored = AgentFrameReader::new(child.native.profile.runtime, child.generation);
    let archive = stored
        .read(
            &mut File::open(child.root.join("public-agent-receipt.frame"))
                .expect("closed canonical receipt"),
        )
        .expect("original public receipt archive");
    assert_eq!(archive.into_frame(), AgentFrame::InvocationReceipt(receipt));
}
fn verify_original_call(
    child: &PublicChild,
    request: &AgentInvocationRequest,
    accepted: AgentInvocationAccepted,
) {
    let mut file =
        File::open(child.root.join("public-agent-call.frames")).expect("closed canonical call");
    let mut reader = AgentFrameReader::new(child.native.profile.runtime, child.generation);
    assert_eq!(
        reader.read(&mut file).expect("request").into_frame(),
        AgentFrame::InvokeSkill(*request)
    );
    assert_eq!(
        reader.read(&mut file).expect("acceptance").into_frame(),
        AgentFrame::InvocationAccepted(accepted)
    );
}
#[test]
fn native_visual_public_worker_uses_sdk_full_selection_exact_ack_and_truthful_receipt() {
    for case in 0..11 {
        let Some(mut child) = start(case) else {
            return;
        };
        let request = discover_and_read(&mut child, case);
        let accepted = receive_acceptance(&mut child, &request);
        if (5..10).contains(&case) {
            assert!(
                accepted.is_err(),
                "invalid public call cannot be accepted by physical owner: {case}"
            );
            finish_child(&mut child, false);
            assert!(!child.root.join("public-agent-receipt.frame").exists());
            assert!(!child.root.join("visual-episode.pb").exists());
            continue;
        }
        let accepted = accepted.expect("real SDK owner acceptance");
        verify_original_call(&child, &request, accepted);
        let expected = bind(&child, &request, accepted);
        let physical = retain_outcome(&mut child, case, &expected);
        if case == 10 {
            assert!(physical.is_none());
            finish_child(&mut child, false);
            assert!(!child.root.join("public-agent-receipt.frame").exists());
        } else {
            verify_public_receipt(
                &mut child,
                case,
                physical.expect("complete physical outcome"),
                &request,
            );
            finish_child(&mut child, case == 0);
        }
        let archive = execution_archive(&child.root, child.native.profile.owner);
        assert_eq!(
            archive.world().execution().execution_id(),
            kinetra_core::ExecutionId::from_u128(0xfd61)
        );
        assert!(archive.world().execution().events().iter().any(|e| matches!(e.payload(),ExecutionEventPayload::WorldIntentProposed { proposal } if proposal.intent().selection()==child.prepared.publication().selection() && proposal.invoked_at()==request.requested_at() && proposal.deadline()==request.deadline())));
        let example = PathBuf::from(
            std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE")
                .expect("qualified independent SDK executable"),
        );
        let result = Command::new(example)
            .arg("--visual")
            .arg(child.root.join("visual-episode.pb"))
            .arg("--trust")
            .arg(child.root.join("simulation.pb"))
            .output()
            .expect("independent SDK replay");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let replay = String::from_utf8(result.stdout).expect("SDK output");
        assert!(replay.contains(if case == 0 || case == 10 {
            "visual_replay=Completed"
        } else {
            "visual_replay=Terminal"
        }));
    }
    eprintln!(
        "native_visual_public_worker=true actual_executable=true original_sdk_selection=true public_discovery=true public_world_read=true independent_preparation=true sdk_owner_claim=true actual_motion_stop=true complete_profile_before_ack=true exact_final_ack=true public_receipt_bound=true cancel=true shutdown=true watchdog=true task_deadline=true invalid_calls=5 missing_final_ack_no_public_receipt=true original_call_reopened=true original_receipt_reopened=true three_stream_replay=true supervisor_public_mode=not_evaluated"
    );
}

#[path = "vision_agent_supervisor_tests.rs"]
mod supervisor_tests;
