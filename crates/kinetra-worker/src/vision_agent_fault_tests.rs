//! Controlled wire faults between the actual parent monitor and actual Worker.
//! The test root owns/reaps the actuator Worker; the supervised child is a relay.
use super::*;
use kinetra_protocol::{
    FrameContext, HEADER_LEN, Header, ProtocolSequence, agent_wire, decode_body,
};
use std::{io::Write, net::Shutdown, os::unix::fs::PermissionsExt, sync::atomic::AtomicU64};

const FIXTURE: &str = "vision_bootstrap::tests::public_agent_endpoint_tests::supervisor_tests::fault_tests::public_proxy_fixture";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Transparent,
    Session,
    Invocation,
    Execution,
    Outcome,
    Time,
    Clock,
    Count,
    Correlation,
    Generation,
    Sequence,
    InvalidOutcome,
    Truncated,
    Lost,
}
const CASES: [Fault; 14] = [
    Fault::Transparent,
    Fault::Session,
    Fault::Invocation,
    Fault::Execution,
    Fault::Outcome,
    Fault::Time,
    Fault::Clock,
    Fault::Count,
    Fault::Correlation,
    Fault::Generation,
    Fault::Sequence,
    Fault::InvalidOutcome,
    Fault::Truncated,
    Fault::Lost,
];

struct RelayFrame {
    header: Header,
    bytes: [u8; HEADER_LEN],
    body: Vec<u8>,
}
fn read_frame(
    stream: &mut UnixStream,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    sequence: &mut ProtocolSequence,
) -> Option<RelayFrame> {
    let mut bytes = [0; HEADER_LEN];
    // EOF and timeout both close this finite test relay; neither fabricates a receipt.
    if let Err(error) = stream.read_exact(&mut bytes) {
        eprintln!(
            "relay_header_read_ended expected_sequence={} error={error:?}",
            sequence.get()
        );
        return None;
    }
    let header = Header::decode(&bytes, FrameContext::new(runtime, generation, *sequence))
        .expect("original scoped contiguous header before injection");
    let mut body = vec![0; header.body_len()];
    stream
        .read_exact(&mut body)
        .expect("complete original bounded body");
    *sequence = sequence.checked_next().expect("finite relay sequence");
    Some(RelayFrame {
        header,
        bytes,
        body,
    })
}
fn forward(target: &mut UnixStream, frame: &RelayFrame) -> std::io::Result<()> {
    let result = target
        .write_all(&frame.bytes)
        .and_then(|()| target.write_all(&frame.body));
    if let Err(error) = &result {
        eprintln!(
            "relay_frame_write_failed kind={:?} sequence={} error={error:?}",
            frame.header.kind(),
            frame.header.sequence().get()
        );
    }
    result
}
fn mutate(
    frame: &mut RelayFrame,
    fault: Fault,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
) {
    match fault {
        Fault::Correlation => frame.bytes[48..64].copy_from_slice(&3_u128.to_be_bytes()),
        Fault::Generation => {
            frame.bytes[32..48].copy_from_slice(&(generation.as_u128() ^ 1).to_be_bytes());
        }
        Fault::Sequence => {
            frame.bytes[64..72].copy_from_slice(&(frame.header.sequence().get() - 1).to_be_bytes());
        }
        Fault::Truncated => frame.body.truncate(frame.body.len() / 2),
        Fault::Transparent | Fault::Lost => (),
        _ => {
            let mut receipt: agent_wire::InvocationReceipt =
                decode_body(&frame.body).expect("original actual receipt");
            match fault {
                Fault::Session => receipt.session_id = 0xcc01_u128.to_be_bytes().to_vec(),
                Fault::Invocation => receipt.invocation_id = 0xcc02_u128.to_be_bytes().to_vec(),
                Fault::Execution => receipt.execution_id = 0xcc03_u128.to_be_bytes().to_vec(),
                Fault::Outcome => receipt.outcome = agent_wire::InvocationOutcome::Cancelled as i32,
                Fault::Time => receipt.terminal_at.as_mut().expect("original time").nanos += 1,
                Fault::Clock => {
                    receipt
                        .terminal_at
                        .as_mut()
                        .expect("original clock")
                        .clock_id = 0xcc04_u128.to_be_bytes().to_vec();
                }
                Fault::Count => receipt.completed_primary_steps = 0,
                Fault::InvalidOutcome => receipt.outcome = 99,
                _ => unreachable!("body mutation cases"),
            }
            // Encode only the body through the committed codec; preserve the original
            // runtime, generation, correlation, kind and stream sequence on the wire.
            let mut encoded = Vec::new();
            FrameWriter::new(runtime, generation)
                .write(
                    &mut encoded,
                    MessageKind::AgentInvocationReceipt,
                    frame.header.correlation_id(),
                    &receipt,
                )
                .expect("bounded mutated receipt");
            frame.bytes[72..76].copy_from_slice(&encoded[72..76]);
            frame.body = encoded[HEADER_LEN..].to_vec();
        }
    }
}

fn connect_relay(
    directory: &Path,
    generation: RuntimeGenerationId,
) -> (UnixStream, UnixStream, VisualSessionSocket) {
    let socket = PathBuf::from(format!("/tmp/kvaf-{}", std::process::id()));
    let listener = UnixListener::bind(&socket).expect("owned relay endpoint");
    let guard = VisualSessionSocket(socket.clone());
    listener.set_nonblocking(true).expect("bounded accept");
    let parent = UnixStream::connect(
        std::env::var("KINETRA_TEST_RELAY_PARENT").expect("original parent socket"),
    )
    .expect("actual parent");
    let mut ready = File::create_new(directory.join("ready")).expect("unique test rendezvous");
    writeln!(ready, "{}\n{:032x}", socket.display(), generation.as_u128())
        .expect("actual socket and generation");
    ready.sync_all().expect("closed durable rendezvous");
    drop(ready);
    let until = Instant::now() + Duration::from_secs(5);
    let worker = loop {
        match listener.accept() {
            Ok((peer, _)) => break peer,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < until, "bounded Worker connection");
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => panic!("actual Worker connect: {e}"),
        }
    };
    for stream in [&parent, &worker] {
        stream
            .set_nonblocking(false)
            .expect("blocking relay only, outside control owner");
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .expect("bounded relay read");
        stream
            .set_write_timeout(Some(Duration::from_secs(1)))
            .expect("bounded relay write");
    }
    (parent, worker, guard)
}

#[test]
fn public_proxy_fixture() {
    let Ok(directory) = std::env::var("KINETRA_TEST_RELAY_ROOT") else {
        return;
    };
    let directory = PathBuf::from(directory);
    let fault = CASES[std::env::var("KINETRA_TEST_RELAY_CASE")
        .expect("case")
        .parse::<usize>()
        .expect("finite case")];
    let runtime = RuntimeId::new(20).expect("independent runtime");
    let generation = RuntimeGenerationId::new(
        u128::from_str_radix(
            &std::env::var("KINETRA_TEST_RELAY_GENERATION").expect("original generation"),
            16,
        )
        .expect("hex"),
    )
    .expect("nonzero generation");
    let (mut parent, mut worker, _guard) = connect_relay(&directory, generation);
    let acknowledged = Arc::new(AtomicU64::new(0));
    let mut from_parent = parent.try_clone().expect("relay input");
    let mut to_worker = worker.try_clone().expect("relay output");
    let ack = acknowledged.clone();
    let input = thread::spawn(move || {
        let mut sequence = ProtocolSequence::FIRST;
        while let Some(frame) = read_frame(&mut from_parent, runtime, generation, &mut sequence) {
            if frame.header.kind() == MessageKind::EvidenceAck {
                let body: wire::EvidenceAck = decode_body(&frame.body).expect("actual ACK");
                // Store only after forwarding the unchanged ACK to the owner.
                if forward(&mut to_worker, &frame).is_err() {
                    break;
                }
                ack.store(body.contiguous_sequence, Ordering::Release);
            } else if forward(&mut to_worker, &frame).is_err() {
                break;
            }
        }
    });
    let mut sequence = ProtocolSequence::FIRST;
    let mut final_sequence = None;
    while let Some(mut frame) = read_frame(&mut worker, runtime, generation, &mut sequence) {
        if frame.header.kind() == MessageKind::ExecutionEventBatch {
            let batch: wire::ExecutionEventBatch =
                decode_body(&frame.body).expect("actual physical batch");
            if batch.terminal_receipt.is_some() || batch.non_success_receipt.is_some() {
                final_sequence = batch.events.last().map(|e| e.sequence);
            }
        }
        if frame.header.kind() == MessageKind::AgentInvocationReceipt {
            let final_sequence =
                final_sequence.expect("actual final physical batch before public receipt");
            let until = Instant::now() + Duration::from_secs(1);
            while acknowledged.load(Ordering::Acquire) != final_sequence {
                assert!(
                    Instant::now() < until,
                    "original exact final ACK before injection"
                );
                thread::yield_now();
            }
            let original = kinetra_protocol::decode_agent_invocation_receipt(
                decode_body(&frame.body).expect("actual public DTO"),
            )
            .expect("original valid receipt");
            assert_eq!(original.outcome(), SkillRunOutcome::Succeeded);
            let mut trace = File::create_new(directory.join("fault.trace"))
                .expect("unique trace outside original archive");
            writeln!(trace, "fault={fault:?} final_sequence={final_sequence} final_ack={final_sequence} original_outcome=Succeeded").expect("actual fault trace");
            trace.sync_all().expect("trace before fault delivery");
            drop(trace);
            mutate(&mut frame, fault, runtime, generation);
            if fault != Fault::Lost {
                let _ = forward(&mut parent, &frame);
            }
            if fault != Fault::Transparent {
                break;
            }
        } else if forward(&mut parent, &frame).is_err() {
            break;
        }
        if frame.header.kind() == MessageKind::AgentInvocationReceipt && fault == Fault::Transparent
        {
            // Transparent control continues forwarding WorkerDraining normally.
            continue;
        }
        if frame.header.kind() == MessageKind::WorkerDraining {
            break;
        }
    }
    let _ = parent.shutdown(Shutdown::Both);
    let _ = worker.shutdown(Shutdown::Both);
    input.join().expect("finite relay joined");
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
fn relayed_session(
    native: &NativeFixture,
    root: &Path,
    directory: &Path,
    case: usize,
) -> (kinetra_platform::process::WorkerSession, VisualSessionChild) {
    use kinetra_platform::process::{
        DiagnosticMode, OsIdentitySource, ProcessConfig, Supervisor, VisualSimulationLaunch,
    };
    std::fs::create_dir(directory).expect("unique relay control directory");
    let executable = directory.join("relay.sh");
    let test_binary = std::env::current_exe().expect("actual test binary");
    std::fs::write(&executable, format!("#!/bin/sh\nexport KINETRA_TEST_RELAY_ROOT={}\nexport KINETRA_TEST_RELAY_CASE={}\nexport KINETRA_TEST_RELAY_PARENT=\"$7\"\nexport KINETRA_TEST_RELAY_GENERATION=\"$8\"\nexec {} --exact {} --nocapture >{} 2>{}\n", quote(directory.to_str().expect("path")), case, quote(test_binary.to_str().expect("path")), quote(FIXTURE), quote(directory.join("relay.stdout").to_str().expect("owned stdout")), quote(directory.join("relay.stderr").to_str().expect("owned stderr")))).expect("private test relay wrapper");
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700))
        .expect("owned executable wrapper");
    let paths: Vec<_> = visual_file_arguments(native, root, "validation_00.rgb")
        .iter()
        .map(PathBuf::from)
        .collect();
    let launch =
        VisualSimulationLaunch::new_agent(&paths[0], &paths[1], &paths[2], &paths[3], &paths[4])
            .expect("independent production preparation");
    let config = ProcessConfig {
        executable,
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
        .expect("original role"),
        expected_capability_digest: crate::vision_motion::capability_snapshot()
            .expect("independent registry")
            .digest(),
        handshake_timeout: Duration::from_secs(10),
        shutdown_timeout: Duration::from_secs(5),
        diagnostics: DiagnosticMode::Null,
    };
    // Do not fail the rendezvous before the independently configured startup
    // handshake expires; native process startup is part of this same window.
    let rendezvous_window = config.handshake_timeout;
    let spawn =
        thread::spawn(move || Supervisor::spawn_visual(config, &launch, &mut OsIdentitySource));
    let until = Instant::now() + rendezvous_window;
    let values = loop {
        if let Ok(value) = std::fs::read_to_string(directory.join("ready")) {
            let values: Vec<_> = value.lines().map(str::to_owned).collect();
            if values.len() == 2 && values[1].len() == 32 {
                break values;
            }
        }
        if spawn.is_finished() {
            match spawn
                .join()
                .expect("startup thread joined before rendezvous")
            {
                Ok(_) => panic!("startup completed without the relay rendezvous"),
                Err(error) => panic!("relay startup failed before rendezvous: {error:#?}"),
            }
        }
        assert!(Instant::now() < until, "bounded test relay rendezvous");
        thread::sleep(Duration::from_millis(2));
    };
    assert!(Path::new(&values[0]).is_absolute());
    let binary = test_binary
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .join("kinetra-worker");
    let child = VisualSessionChild(
        Command::new(binary)
            .arg("--vision-agent-sim")
            .args(&paths)
            .args(&values)
            .stdout(Stdio::null())
            .stderr(Stdio::from(
                File::create_new(directory.join("actuator.stderr"))
                    .expect("exclusive actual Worker diagnostics"),
            ))
            .spawn()
            .expect("root-owned actual actuator Worker"),
    );
    let session = spawn
        .join()
        .expect("actual parent commissioning joined")
        .expect("actual parent with transparent commissioned relay");
    (session, child)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Each controlled wire fault retains independent actual Worker, exact ACK, original archive and parent rejection in one transaction"
)]
fn native_visual_public_supervisor_rejects_delivered_receipt_faults() {
    use kinetra_platform::process::InvocationError;
    for (case, fault) in CASES.iter().copied().enumerate() {
        let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
            return;
        };
        finish(task, client);
        let root = native.path.join("fault-recording");
        let directory = native.path.join("relay");
        let (session, mut child) = relayed_session(&native, &root, &directory, case);
        let generation = session.generation_id();
        let request = source_bounded_fault_request(&session, native.profile.visual.entity);
        let result = session.invoke_agent_world(&request);
        eprintln!(
            "visual_fault_result fault={fault:?} result={:?} fixture={}",
            result
                .as_ref()
                .map(|_| ())
                .map_err(|error| format!("{error:?}")),
            native.path.display()
        );
        let injected = std::fs::read_to_string(directory.join("fault.trace"))
            .unwrap_or_else(|error| panic!("{fault:?}: actual fault injection was not reached: {error}; result={:?}; fixture={}",
                result.as_ref().map(|_| ()).map_err(|error| format!("{error:?}")), native.path.display()));
        assert!(
            injected.contains(&format!("fault={fault:?} "))
                && injected.contains("original_outcome=Succeeded"),
            "original successful receipt required before fault classification"
        );
        if fault == Fault::Transparent {
            let result = result.expect("transparent actual transport control");
            assert_eq!(result.receipt.outcome(), SkillRunOutcome::Succeeded);
            verify_supervised_public_archive(&root, native.profile.runtime, generation, &result);
        } else {
            let error = result.expect_err("wire faults never return joint success");
            match fault {
                Fault::Session
                | Fault::Invocation
                | Fault::Execution
                | Fault::Outcome
                | Fault::Time
                | Fault::Clock
                | Fault::Count
                | Fault::Correlation => assert!(
                    matches!(error, InvocationError::AgentReceiptMismatch),
                    "{fault:?}: {error:?}"
                ),
                Fault::InvalidOutcome => {
                    assert!(
                        matches!(error, InvocationError::AgentProtocol(_)),
                        "{error:?}"
                    );
                    assert!(std::error::Error::source(&error).is_some());
                }
                Fault::Generation | Fault::Sequence | Fault::Truncated | Fault::Lost => assert!(
                    matches!(error, InvocationError::Protocol(_)),
                    "{fault:?}: {error:?}"
                ),
                Fault::Transparent => unreachable!("control handled above"),
            }
        }
        let termination = session
            .shutdown()
            .expect("bounded actual parent relay reap");
        assert!(termination.reaped);
        assert!(termination.last_event_sequence.is_some_and(|v| v > 0));
        assert_eq!(
            termination.last_event_sequence,
            termination.last_acknowledged_event_sequence
        );
        let until = Instant::now() + Duration::from_secs(8);
        loop {
            if child
                .0
                .try_wait()
                .expect("root-owned actual Worker")
                .is_some()
            {
                break;
            }
            assert!(
                Instant::now() < until,
                "bounded actual Worker stop and reap"
            );
            thread::sleep(Duration::from_millis(2));
        }
        let trace = std::fs::read_to_string(directory.join("fault.trace"))
            .expect("closed actual fault trace");
        assert!(trace.contains(&format!(
                "fault={fault:?} final_sequence={} final_ack={} original_outcome=Succeeded",
                termination.last_event_sequence.expect("actual final event"),
                termination
                    .last_acknowledged_event_sequence
                    .expect("actual final ACK")
            )));
        let original = AgentFrameReader::new(native.profile.runtime, generation)
            .read(
                &mut File::open(root.join("public-agent-receipt.frame"))
                    .expect("original closed receipt untouched by relay"),
            )
            .expect("original valid archive")
            .into_frame();
        let AgentFrame::InvocationReceipt(original) = original else {
            panic!("original receipt kind");
        };
        assert_eq!(original.outcome(), SkillRunOutcome::Succeeded);
        assert_eq!(original.session_id(), request.session_id());
        assert_eq!(original.invocation_id(), request.invocation_id());
        assert_eq!(
            original.execution_id(),
            execution_archive(&root, native.profile.owner)
                .world()
                .execution()
                .execution_id()
        );
        let example =
            std::env::var("KINETRA_VISUAL_REPLAY_EXAMPLE").expect("independent SDK verifier");
        let replay = Command::new(example)
            .arg("--visual")
            .arg(root.join("visual-episode.pb"))
            .arg("--trust")
            .arg(root.join("simulation.pb"))
            .output()
            .expect("independent reopen and physical Stop verification");
        assert!(
            replay.status.success(),
            "{}",
            String::from_utf8_lossy(&replay.stderr)
        );
        assert!(
            String::from_utf8(replay.stdout)
                .expect("SDK evidence")
                .contains("visual_replay=Completed")
        );
    }
    eprintln!(
        "native_visual_public_supervisor_wire_faults=true actual_worker=true actual_parent_monitor=true test_relay=true actuator_worker_owned_by_test_root=true transparent_control=true receipt_field_substitutions=7 foreign_correlation=true historical_generation=true replayed_sequence=true invalid_outcome=true truncated_receipt=true lost_receipt=true faults_after_exact_final_ack=true original_completed_archive_unchanged=true independent_sdk_reopen=true no_joint_success=true worker_and_relay_reaped=true"
    );
}

/// Fault injection needs a valid original request, not a renewed source lifetime.
fn source_bounded_fault_request(
    session: &kinetra_platform::process::WorkerSession,
    entity: kinetra_core::WorldEntityId,
) -> AgentInvocationRequest {
    let discovery = session
        .visual_agent_discovery()
        .expect("original discovery");
    let response = kinetra_agent::decode_agent_state_response(discovery.world_response().clone())
        .expect("original scoped World response");
    let AgentState::WorldScene(scene) = response.state() else {
        panic!("original World scene");
    };
    let until = scene.entity(entity).expect("original entity").valid_until();
    let remaining = until
        .checked_duration_since(response.at())
        .expect("comparable original source window");
    let duration = remaining.min(Duration::from_secs(4));
    assert!(!duration.is_zero(), "original source must still be live");
    let request = supervised_public_request(session, entity, duration);
    assert!(request.deadline().as_nanos() <= until.as_nanos());
    eprintln!(
        "visual_fault_original_window request_at={} source_until={} duration={} deadline={} source_renewed=false",
        response.at().as_nanos(),
        until.as_nanos(),
        duration.as_nanos(),
        request.deadline().as_nanos()
    );
    request
}
