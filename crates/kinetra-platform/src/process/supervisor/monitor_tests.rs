use super::*;
use crate::process::ProcessConfigError;
use kinetra_core::RuntimeId;
use kinetra_protocol::HandshakeManifest;

struct MonitorFixture {
    bundle: MonitorBundle,
    peer: UnixStream,
    reports: Receiver<WorkerLossReceipt>,
    root: std::path::PathBuf,
}

fn monitor_fixture(label: &str, command: MonitorCommand) -> MonitorFixture {
    let root = std::path::PathBuf::from("/tmp").join(format!(
        "kinetra-v040-monitor-{label}-{}",
        std::process::id()
    ));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove prior explicit monitor root");
    }
    fs::create_dir(&root).expect("create monitor root");
    let directory = root.join("generation");
    fs::create_dir(&directory).expect("create private generation directory");
    let socket = SocketPath::new(directory.join("w.sock")).expect("bounded socket path");
    let listener = UnixListener::bind(socket.as_path()).expect("bind private test socket");
    let endpoint = PrivateEndpoint {
        directory,
        socket,
        listener,
        cleanup: CleanupDiagnostics::default(),
    };
    let (stream, peer) = UnixStream::pair().expect("private stream pair");
    let runtime_id = RuntimeId::new(1).expect("non-zero runtime");
    let generation_id = RuntimeGenerationId::new(2).expect("non-zero generation");
    let child = Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn inert child");
    let (commands, receiver) = mpsc::sync_channel(1);
    let (report_sender, reports) = mpsc::sync_channel(1);
    let inbound = ParentReader::start(
        stream.try_clone().expect("clone reader stream"),
        FrameReader::new(runtime_id, generation_id),
    )
    .expect("start parent reader");
    commands.send(command).expect("queue monitor test command");
    MonitorFixture {
        bundle: MonitorBundle {
            child,
            stream,
            inbound,
            writer: FrameWriter::new(runtime_id, generation_id),
            commands: receiver,
            reports: report_sender,
            diagnostics: DiagnosticDrains {
                stdout: None,
                stderr: None,
            },
            endpoint,
            identity: FreshProcessIdentity {
                runtime_id,
                generation_id,
                parent_clock_id: ClockId::new(3).expect("non-zero parent clock"),
                challenge: [7; 32],
            },
            worker_control_clock_id: ClockId::new(4).expect("non-zero control clock"),
            worker_simulation_clock_id: ClockId::new(5).expect("non-zero simulation clock"),
            worker_session_id: SessionId::from_u128(6),
            visual: None,
            shutdown_timeout: Duration::from_millis(50),
            invocation_slot: Arc::new(InvocationSlot::new()),
            shutdown_poll_signal: None,
        },
        peer,
        reports,
        root,
    }
}

fn assert_cleaned(receipt: &WorkerLossReceipt, root: &std::path::Path) {
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
    assert_eq!(receipt.active_execution_id, None);
    assert_eq!(
        receipt.cleanup,
        CleanupStatus::Complete(CleanupDiagnostics::default())
    );
    assert_eq!(fs::read_dir(root).expect("monitor root").count(), 0);
    fs::remove_dir(root).expect("remove explicit monitor root");
}

fn endpoint_config(runtime_root: std::path::PathBuf) -> ProcessConfig {
    ProcessConfig {
        executable: std::path::PathBuf::from("/bin/true"),
        working_directory: std::path::PathBuf::from("/tmp"),
        runtime_root,
        runtime_id: RuntimeId::new(1).expect("runtime id"),
        manifest: HandshakeManifest::new("fixture", "0.4.0", 1, 64, 64).expect("fixture manifest"),
        expected_capability_digest: kinetra_protocol::CapabilityDigest::from_bytes([7; 32]),
        handshake_timeout: Duration::from_secs(1),
        shutdown_timeout: Duration::from_secs(1),
        diagnostics: DiagnosticMode::Null,
    }
}

#[test]
fn diagnostic_drain_does_not_allocate_from_the_configured_byte_limit() {
    let input = std::io::Cursor::new([7_u8; 128]);
    let drain = spawn_drain("kinetra-diagnostic-limit-test", input, usize::MAX)
        .expect("diagnostic drain thread starts");

    let output = drain.join().expect("diagnostic drain remains healthy");
    assert_eq!(output.truncated, 0);
    assert_eq!(output.tail, vec![7; 128]);
    assert_eq!(output.read_error, None);
}

#[test]
fn cleanup_failure_is_bounded_diagnostic_and_preserves_process_outcome() {
    let MonitorFixture {
        mut bundle,
        peer,
        root,
        ..
    } = monitor_fixture("cleanup-failure", MonitorCommand::InjectPanic);
    let socket_path = bundle.endpoint.socket.as_path().to_path_buf();
    bundle.endpoint.unlink_socket();
    fs::create_dir(&socket_path).expect("replace socket path with cleanup blocker");
    fs::write(socket_path.join("blocker"), b"bounded test blocker")
        .expect("make generation directory non-empty");

    let receipt = monitor_guard(bundle);
    drop(peer);

    assert_eq!(receipt.exit_class, ExitClass::ForcedTermination);
    assert!(receipt.reaped);
    let CleanupStatus::Complete(cleanup) = receipt.cleanup else {
        panic!("final receipt must contain cleanup diagnostics")
    };
    assert!(cleanup.socket_remove_failed);
    assert!(cleanup.runtime_directory_remove_failed);
    fs::remove_dir_all(&root).expect("remove explicit failed-cleanup test root");
}

#[test]
fn overlong_socket_path_removes_only_newly_created_generation_directory() {
    let root = std::path::PathBuf::from("/tmp")
        .join(format!("kinetra-v040-long-path-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove prior long-path root");
    }
    let runtime_root = root.join("p".repeat(60));
    fs::create_dir_all(&runtime_root).expect("create long runtime root");
    let config = endpoint_config(runtime_root.clone());

    let error =
        PrivateEndpoint::create(&config, RuntimeGenerationId::new(2).expect("generation id"))
            .expect_err("overlong socket path fails before bind");

    assert!(matches!(
        error,
        SpawnError::Config(ProcessConfigError::SocketPathTooLong(_))
    ));
    assert_eq!(
        fs::read_dir(&runtime_root)
            .expect("long runtime root")
            .count(),
        0
    );
    fs::remove_dir_all(root).expect("remove explicit long-path root");
}

#[test]
fn generation_directory_collision_is_typed_and_never_reused_or_deleted() {
    let root = std::path::PathBuf::from("/tmp")
        .join(format!("kinetra-v040-collision-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove prior collision root");
    }
    fs::create_dir(&root).expect("create collision root");
    let generation = RuntimeGenerationId::new(2).expect("generation id");
    let generation_directory = root.join(format!("ktr-{:032x}", generation.as_u128()));
    fs::create_dir(&generation_directory).expect("precreate colliding generation");
    fs::write(generation_directory.join("owner-marker"), b"foreign")
        .expect("write collision ownership marker");
    let config = endpoint_config(root.clone());

    let error = PrivateEndpoint::create(&config, generation)
        .expect_err("existing generation directory is a collision");

    assert!(matches!(error, SpawnError::RuntimeDirectory(_)));
    assert_eq!(
        fs::read(generation_directory.join("owner-marker")).expect("foreign marker remains"),
        b"foreign"
    );
    fs::remove_dir_all(root).expect("remove explicit collision root");
}

#[test]
fn outer_guard_reaps_child_after_monitor_logic_panics() {
    let MonitorFixture {
        bundle, peer, root, ..
    } = monitor_fixture("panic", MonitorCommand::InjectPanic);
    let receipt = monitor_guard(bundle);
    drop(peer);

    assert_eq!(receipt.exit_class, ExitClass::ForcedTermination);
    assert_cleaned(&receipt, &root);
}

#[test]
fn indeterminate_report_precedes_final_reap_without_releasing_child_ownership() {
    let MonitorFixture {
        bundle,
        peer,
        reports,
        root,
    } = monitor_fixture("indeterminate", MonitorCommand::InjectIndeterminate);
    let monitor = thread::spawn(move || monitor_guard(bundle));
    let interim = reports
        .recv_timeout(Duration::from_secs(1))
        .expect("monitor reports indeterminate supervision before continuing reaping");

    assert_eq!(interim.exit_class, ExitClass::SupervisionIndeterminate);
    assert!(!interim.reaped);
    assert!(!interim.diagnostic_counts_complete);
    let final_receipt = monitor.join().expect("outer monitor remains alive");
    drop(peer);
    assert_eq!(
        final_receipt.exit_class,
        ExitClass::SupervisionIndeterminate
    );
    assert!(final_receipt.diagnostic_counts_complete);
    assert_cleaned(&final_receipt, &root);
}

#[test]
fn diagnostic_capture_retains_exact_binary_tail_with_hard_bound_and_zero_capacity() {
    let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(70_000).collect();
    for requested in [0, 7, 1024, usize::MAX] {
        let output = spawn_drain(
            "kinetra-tail-test",
            std::io::Cursor::new(bytes.clone()),
            requested,
        )
        .expect("thread")
        .join()
        .expect("healthy drain");
        let retained = requested.min(64 * 1024);
        assert_eq!(output.tail, bytes[bytes.len() - retained..]);
        assert_eq!(output.truncated, (bytes.len() - retained) as u64);
        assert_eq!(output.read_error, None);
    }
}

#[test]
fn diagnostic_capture_retries_interrupted_reads_and_preserves_tail_on_failure() {
    struct InterruptedThenBroken(u8);
    impl Read for InterruptedThenBroken {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0 += 1;
            match self.0 {
                1 => Err(io::ErrorKind::Interrupted.into()),
                2 => {
                    buffer[..4].copy_from_slice(&[0, 255, 1, 128]);
                    Ok(4)
                }
                _ => Err(io::ErrorKind::BrokenPipe.into()),
            }
        }
    }
    let output = spawn_drain("kinetra-read-error-test", InterruptedThenBroken(0), 3)
        .expect("thread")
        .join()
        .expect("healthy drain");
    assert_eq!(output.tail, [255, 1, 128]);
    assert_eq!(output.truncated, 1);
    assert_eq!(output.read_error, Some(io::ErrorKind::BrokenPipe));
}

#[test]
fn exited_child_does_not_discard_a_pending_valid_shutdown_drain() {
    let MonitorFixture {
        mut bundle,
        mut peer,
        root,
        ..
    } = monitor_fixture("pending-shutdown-drain", MonitorCommand::Shutdown);
    bundle.child.kill().expect("stop inert fixture child");
    bundle.child.wait().expect("reap inert fixture child");
    bundle.child = Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .spawn()
        .expect("inert successful child");
    assert!(
        bundle
            .child
            .wait()
            .expect("already reaped successful child")
            .success()
    );
    bundle.shutdown_timeout = Duration::from_secs(1);
    let correlation = CorrelationId::new(2).expect("shutdown correlation");
    let mut writer = FrameWriter::new(bundle.identity.runtime_id, bundle.identity.generation_id);
    // Prime the real bounded decoder through two frames so the late drain is
    // the exact next global frame, not a manually populated channel entry.
    for cycles in 1..=2 {
        writer
            .write(
                &mut peer,
                MessageKind::WorkerHeartbeat,
                correlation,
                &wire::WorkerHeartbeat {
                    completed_control_cycles: cycles,
                },
            )
            .expect("prime decoder");
        assert!(matches!(
            bundle
                .inbound
                .receive(Duration::from_secs(1))
                .expect("validated frame"),
            Some(ParentInbound::Heartbeat(_))
        ));
    }
    let (signal, polled) = mpsc::sync_channel(1);
    bundle.shutdown_poll_signal = Some(signal);
    let sender = thread::spawn(move || {
        // Release only after the monitor's first empty poll. The child has
        // already exited, independently of when this decoded frame is delivered.
        polled
            .recv_timeout(Duration::from_secs(2))
            .expect("observed empty poll");
        writer
            .write(
                &mut peer,
                MessageKind::WorkerDraining,
                correlation,
                &wire::WorkerDraining {
                    reason: wire::DrainReason::Requested as i32,
                },
            )
            .expect("delayed exact drain frame");
    });
    let outcome = await_shutdown_worker(
        &mut bundle,
        MonitorProgress::initial(),
        correlation,
        correlation,
        ExpectedDrain::Requested,
        false,
    );
    sender.join().expect("bounded producer reaped");
    assert!(bundle.inbound.stop(&bundle.stream));
    assert_eq!(bundle.endpoint.cleanup(), CleanupDiagnostics::default());
    fs::remove_dir(root).expect("remove owned fixture root");
    assert_eq!(outcome.exit_class, ExitClass::Clean);
    assert_eq!(
        outcome.progress.inbound, 3,
        "successful child exit cannot replace its pending drain evidence"
    );
    assert!(outcome.status.expect("reaped child status").success());
}

#[test]
fn successful_exit_without_valid_drain_is_not_a_clean_protocol_shutdown() {
    let MonitorFixture {
        mut bundle,
        peer,
        root,
        ..
    } = monitor_fixture("missing-shutdown-drain", MonitorCommand::Shutdown);
    bundle.child.kill().expect("stop inert fixture child");
    bundle.child.wait().expect("reap inert fixture child");
    bundle.child = Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .spawn()
        .expect("inert successful child");
    assert!(bundle.child.wait().expect("reaped child").success());
    bundle.shutdown_timeout = Duration::from_millis(20);
    let correlation = CorrelationId::new(2).expect("shutdown correlation");
    let outcome = await_shutdown_worker(
        &mut bundle,
        MonitorProgress::initial(),
        correlation,
        correlation,
        ExpectedDrain::Requested,
        false,
    );
    assert!(bundle.inbound.stop(&bundle.stream));
    drop(peer);
    assert_eq!(bundle.endpoint.cleanup(), CleanupDiagnostics::default());
    fs::remove_dir(root).expect("remove owned fixture root");
    assert_eq!(outcome.exit_class, ExitClass::ProtocolFailure);
    assert_eq!(outcome.progress.inbound, 2, "no fabricated drain sequence");
    assert!(
        outcome
            .status
            .expect("actual reaped child status")
            .success()
    );
}
