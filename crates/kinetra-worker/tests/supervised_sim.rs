//! Cross-process contract tests for the deterministic worker entrypoint.

use std::{
    fs,
    io::Read,
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use kinetra_core::{
    CancellationReason, CancellationSupport, CapabilityDescriptor, CapabilityId, ClockId,
    CorrelationId, DeviceId, ExecutionEventKind, ExecutionEventPayload, ExecutionFailureReason,
    ExecutionId, ExecutionStage, ExecutionTermination, FallbackTrigger, FrameId, GripperIntent,
    LifecycleState, OperatingMode, PlanarPose, RuntimeGenerationId, RuntimeId, SessionId,
    SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision, VerificationConclusion,
};
use kinetra_platform::process::{
    CancellationRequestError, CleanupDiagnostics, CleanupStatus, DiagnosticMode, ExitClass,
    IdentityError, IdentitySource, InvocationError, ProcessConfig, SpawnError,
    SupervisedInvocationOutcome, Supervisor, WorkerEndpointConfig, WorkerEndpointError,
    WorkerLossReceipt, run_worker_endpoint,
};
use kinetra_protocol::{
    CapabilityDigest, CapabilityManifest, FrameIoError, FrameReader, FrameWriter,
    HandshakeManifest, HeaderError, MessageKind, PROTOCOL_MINOR, ReceivedFrame, decode_body,
    decode_execution_event, decode_terminal_receipt, wire,
};
use kinetra_runtime::{CausalReplay, ReplayError};

const FIXTURE_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn workspace_clamping_retains_terminal_evidence_across_the_process_boundary() {
    assert_target_termination(100.0, "workspace-clamped");
}

#[test]
fn unreached_target_retains_terminal_evidence_across_the_process_boundary() {
    assert_target_termination(1.0, "target-unreached");
}

fn assert_target_termination(target_x: f64, label: &str) {
    let root = runtime_root(label);
    let mut configuration = config(root.clone());
    configuration.diagnostics = DiagnosticMode::Bounded {
        bytes_per_stream: 4096,
    };
    let session = Supervisor::spawn(configuration, &mut identities()).unwrap();
    let target = PlanarPose::new(FrameId::from_u128(2), target_x, 0.0, 0.0).unwrap();
    let result = session
        .start_move(target, 2_000_000_000)
        .and_then(kinetra_platform::process::PendingMove::wait);
    let loss = session.shutdown().unwrap();
    assert!(
        result.is_ok(),
        "result={result:?}; exit={:?}; stderr={:?}; last evidence={:?}",
        loss.exit_class,
        String::from_utf8_lossy(&loss.stderr_tail),
        loss.retained_events
            .iter()
            .rev()
            .take(64)
            .map(|event| event.event.payload())
            .collect::<Vec<_>>()
    );
    let SupervisedInvocationOutcome::Terminated(terminal) = result.unwrap() else {
        panic!("rejected or unreached target must not report success");
    };
    assert!(terminal.stream_complete);
    assert_episode_archive_roundtrip(
        terminal.runtime_id,
        terminal.generation_id,
        &terminal.events,
    );
    if target_x > 5.0 {
        assert!(
            terminal
                .events
                .iter()
                .any(|event| event.event.kind() == ExecutionEventKind::IntentClamped)
        );
    }
    assert!(loss.reaped);
    assert!(loss.event_stream_complete);
    fs::remove_dir(root).unwrap();
}

fn assert_episode_archive_roundtrip(
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    events: &[kinetra_platform::process::RetainedExecutionEvent],
) {
    type Archive = kinetra_protocol::EpisodeArchive<64, 8>;
    let archive = Archive::new(
        runtime,
        generation,
        events.iter().map(|entry| entry.event).collect(),
        events.len() as u64,
        None,
    )
    .expect("complete source envelope");
    let encoded = archive.encode().expect("bounded archive encoding");
    let reopened =
        Archive::read_from(&mut std::io::Cursor::new(encoded)).expect("offline archive read");
    assert_eq!(reopened.events(), archive.events());
    assert_eq!(reopened.generation(), generation);
    let replay = CausalReplay::replay(reopened.execution_id(), reopened.events(), None)
        .expect("actual physical replay");
    assert!(matches!(
        replay.phase(),
        kinetra_runtime::ReplayPhase::Completed | kinetra_runtime::ReplayPhase::Terminal
    ));
}

enum ExecutionInbound {
    Evidence(Box<ReceivedFrame<wire::ExecutionEventBatch>>),
    Heartbeat(ReceivedFrame<wire::WorkerHeartbeat>),
}

fn read_execution_inbound(
    reader: &mut FrameReader,
    stream: &mut impl std::io::Read,
) -> Result<ExecutionInbound, FrameIoError> {
    reader.read_with(stream, |header, bytes| match header.kind() {
        MessageKind::ExecutionEventBatch => {
            Ok(ExecutionInbound::Evidence(Box::new(ReceivedFrame {
                header,
                body: decode_body(bytes)?,
            })))
        }
        MessageKind::WorkerHeartbeat => Ok(ExecutionInbound::Heartbeat(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        actual => Err(FrameIoError::UnexpectedKind {
            expected: MessageKind::ExecutionEventBatch,
            actual,
        }),
    })
}

struct FixedIdentity([u8; 64]);

struct FailingIdentity;

impl IdentitySource for FixedIdentity {
    fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
        destination.copy_from_slice(&self.0[..destination.len()]);
        Ok(())
    }
}

impl IdentitySource for FailingIdentity {
    fn fill(&mut self, _destination: &mut [u8]) -> Result<(), IdentityError> {
        Err(IdentityError::Entropy)
    }
}

fn identities() -> FixedIdentity {
    identities_with(2, 3, 7)
}

fn bootstrap_arguments(
    library: &str,
    artifact: &std::path::Path,
    recording: &std::path::Path,
) -> kinetra_platform::process::WorkerArguments {
    kinetra_platform::process::WorkerArguments::new(&[
        ("--model-runtime", library),
        (
            "--model-artifact",
            artifact.to_str().expect("fixture artifact path"),
        ),
        (
            "--model-recording",
            recording.to_str().expect("fixture recording path"),
        ),
    ])
    .expect("bounded bootstrap arguments")
}

fn read_bootstrap(path: &std::path::Path) -> kinetra_protocol::DeploymentStreamRecovery<4> {
    kinetra_protocol::DeploymentStreamRecovery::read_from(
        &mut fs::File::open(path).expect("model recording"),
    )
    .expect("valid model evidence")
}

#[test]
fn native_model_bootstrap_is_durable_before_discovery_and_unloads_after_control() {
    let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native bootstrap skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let root = runtime_root("native-bootstrap");
    let recording = root.join("deployment.stream");
    let artifact = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kinetra-onnx/resources/motion_delta_v1.onnx");
    let arguments = bootstrap_arguments(&library, &artifact, &recording);
    let mut configuration = config(root.clone());
    configuration.handshake_timeout = Duration::from_secs(10);
    configuration.diagnostics = DiagnosticMode::Bounded {
        bytes_per_stream: 4096,
    };
    let session = Supervisor::spawn_with_arguments(configuration, &arguments, &mut identities())
        .expect("native residency before discovery");
    let started = read_bootstrap(&recording);
    assert_eq!(
        started.status(),
        kinetra_protocol::DeploymentStreamStatus::Unfinished
    );
    assert_eq!(started.history().receipts().len(), 1);
    assert_eq!(started.generation(), session.generation_id());
    let control_clock = session.worker_control_clock_id();
    assert_eq!(
        started.history().receipts()[0].started_at().domain(),
        kinetra_core::ClockDomain::new(kinetra_core::ClockKind::Monotonic, control_clock)
    );
    assert!(started.history().snapshot().active().is_some());
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("target");
    let outcome = session
        .start_move(target, 2_000_000_000)
        .and_then(kinetra_platform::process::PendingMove::wait);
    let loss = session.shutdown().expect("reaped native owner");
    assert_eq!(
        loss.exit_class,
        ExitClass::Clean,
        "outcome={outcome:?}; stderr={:?}",
        String::from_utf8_lossy(&loss.stderr_tail)
    );
    let SupervisedInvocationOutcome::Verified(execution) =
        outcome.expect("rule execution with resident model")
    else {
        panic!("expected verified rule execution");
    };
    assert_episode_archive_roundtrip(
        execution.runtime_id,
        execution.generation_id,
        &execution.events,
    );
    let journal = read_bootstrap(&recording)
        .into_journal()
        .expect("sealed explicit shutdown");
    assert_eq!(journal.history().receipts().len(), 2);
    assert!(
        journal
            .history()
            .receipts()
            .iter()
            .all(|receipt| receipt.started_at().domain()
                == kinetra_core::ClockDomain::new(
                    kinetra_core::ClockKind::Monotonic,
                    control_clock
                )
                && receipt.completed_at().domain() == receipt.started_at().domain())
    );
    assert_eq!(
        journal.history().snapshot(),
        kinetra_core::ModelDeploymentSnapshot::default()
    );
    assert_eq!(
        journal.history().receipts()[0],
        started.history().receipts()[0]
    );
    assert!(matches!(
        journal.history().receipts()[1].action(),
        kinetra_core::ModelDeploymentAction::UnloadActive { .. }
    ));
    fs::remove_file(recording).expect("remove own test log");
    fs::remove_dir(root).expect("remove own empty test root");
}

#[test]
fn native_model_bootstrap_failure_never_completes_discovery_and_preserves_rejection() {
    let root = runtime_root("failed-bootstrap");
    let recording = root.join("deployment.stream");
    let artifact = root.join("absent.onnx");
    let arguments = bootstrap_arguments("/absent-kinetra-runtime.dylib", &artifact, &recording);
    let mut configuration = config(root.clone());
    configuration.handshake_timeout = Duration::from_secs(5);
    match Supervisor::spawn_with_arguments(configuration, &arguments, &mut identities()) {
        Err(_) => {}
        Ok(session) => {
            let _ = session.shutdown();
            panic!("failed model became ready");
        }
    }
    let journal = read_bootstrap(&recording)
        .into_journal()
        .expect("sealed failed deployment");
    assert_eq!(journal.history().receipts().len(), 1);
    assert!(matches!(
        journal.history().receipts()[0].outcome(),
        kinetra_core::ModelDeploymentOutcome::Rejected(_)
    ));
    assert_eq!(
        journal.history().snapshot(),
        kinetra_core::ModelDeploymentSnapshot::default()
    );
    fs::remove_file(recording).expect("remove own rejected log");
    fs::remove_dir(root).expect("failed child reaped and endpoint cleaned");
}

#[test]
fn bootstrap_refuses_to_overwrite_a_previous_recording() {
    use std::io::Write;
    let root = runtime_root("bootstrap-no-overwrite");
    let recording = root.join("deployment.stream");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&recording)
        .expect("sentinel");
    file.write_all(b"existing evidence")
        .expect("sentinel bytes");
    drop(file);
    let artifact = root.join("absent.onnx");
    let arguments = bootstrap_arguments("/absent-kinetra-runtime.dylib", &artifact, &recording);
    match Supervisor::spawn_with_arguments(config(root.clone()), &arguments, &mut identities()) {
        Err(_) => {}
        Ok(session) => {
            let _ = session.shutdown();
            panic!("existing journal overwritten");
        }
    }
    assert_eq!(
        fs::read(&recording).expect("retained evidence"),
        b"existing evidence"
    );
    fs::remove_file(recording).expect("remove own sentinel");
    fs::remove_dir(root).expect("empty root");
}

fn identities_with(generation: u128, parent_clock: u128, challenge_byte: u8) -> FixedIdentity {
    let mut bytes = [challenge_byte; 64];
    bytes[0..16].copy_from_slice(&generation.to_be_bytes());
    bytes[16..32].copy_from_slice(&parent_clock.to_be_bytes());
    FixedIdentity(bytes)
}

fn runtime_root(label: &str) -> PathBuf {
    let root = PathBuf::from("/tmp").join(format!("kinetra-v040-{label}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove prior explicit test root");
    }
    fs::create_dir(&root).expect("create test root");
    root
}

fn config(root: PathBuf) -> ProcessConfig {
    ProcessConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_kinetra-worker")),
        working_directory: std::env::current_dir().expect("working directory"),
        runtime_root: root,
        runtime_id: RuntimeId::new(1).expect("non-zero"),
        manifest: HandshakeManifest::new(
            "deterministic-sim-worker",
            env!("CARGO_PKG_VERSION"),
            1,
            64,
            64,
        )
        .expect("manifest"),
        expected_capability_digest: expected_capability_digest(),
        handshake_timeout: Duration::from_secs(2),
        shutdown_timeout: Duration::from_secs(5),
        diagnostics: DiagnosticMode::Null,
    }
}

fn expected_capability_digest() -> CapabilityDigest {
    let capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(4),
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let skill = SkillDescriptor::new(
        SkillId::from_u128(5),
        SkillRevision::new(1).expect("non-zero skill revision"),
        &[capability.capability_id()],
        SkillRequirementLimit::new(1).expect("non-zero requirement limit"),
        CancellationSupport::Supported,
    )
    .expect("bounded deterministic worker skill");
    let gripper_capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(13),
        DeviceId::from_u128(12),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let gripper_skill = SkillDescriptor::new(
        SkillId::from_u128(14),
        SkillRevision::new(1).expect("non-zero gripper skill revision"),
        &[gripper_capability.capability_id()],
        SkillRequirementLimit::new(1).expect("non-zero gripper requirement limit"),
        CancellationSupport::Supported,
    )
    .expect("bounded deterministic gripper skill");
    CapabilityManifest::new(&[capability, gripper_capability], &[skill, gripper_skill])
        .expect("bounded deterministic worker capability manifest")
        .digest()
}

fn assert_capability_digest_is_independent(config: &ProcessConfig) {
    assert_ne!(
        config.manifest.digest(),
        config.expected_capability_digest.into_bytes()
    );
}

fn discover_capabilities(
    writer: &mut FrameWriter,
    reader: &mut FrameReader,
    stream: &mut UnixStream,
    expected_digest: CapabilityDigest,
) {
    let correlation = CorrelationId::new(u128::MAX).expect("maximum correlation is non-zero");
    writer
        .write(
            stream,
            MessageKind::DiscoveryRequest,
            correlation,
            &wire::DiscoveryRequest {},
        )
        .expect("bounded capability discovery request");
    let snapshot = reader
        .read::<wire::DiscoverySnapshot>(stream, MessageKind::DiscoverySnapshot)
        .expect("capability discovery snapshot");
    assert_eq!(snapshot.header.correlation_id(), correlation);
    assert_eq!(
        snapshot.body.capability_digest,
        expected_digest.into_bytes()
    );
}

fn assert_worker_manifest(
    session: &kinetra_platform::process::WorkerSession,
    expected: CapabilityDigest,
) {
    let manifest = session
        .capability_manifest()
        .expect("worker must expose the validated semantic manifest");
    assert_eq!(manifest.digest(), expected);
    assert_eq!(manifest.capabilities().len(), 2);
    assert_eq!(manifest.skills().len(), 2);
    assert_eq!(
        manifest.skills()[0].required_capabilities(),
        &[CapabilityId::from_u128(4)]
    );
    assert_eq!(
        manifest.skills()[1].required_capabilities(),
        &[CapabilityId::from_u128(13)]
    );
}

fn digest_hex(digest: CapabilityDigest) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(64);
    for byte in digest.into_bytes() {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

fn compile_stalled_worker_fixture(label: &str, mode: &str) -> PathBuf {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stalled_worker.rs");
    let executable = PathBuf::from("/tmp").join(format!(
        "kinetra-v040-{label}-fixture-{}",
        std::process::id()
    ));
    if executable.exists() {
        fs::remove_file(&executable).expect("remove prior explicit fixture executable");
    }
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc)
        .arg("--edition=2021")
        .arg("--crate-name=kinetra_stalled_worker_fixture")
        .arg("-Dwarnings")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .env("KINETRA_FIXTURE_BUILD", env!("CARGO_PKG_VERSION"))
        .env("KINETRA_FIXTURE_MODE", mode)
        .env("KINETRA_FIXTURE_PROTOCOL_MINOR", PROTOCOL_MINOR.to_string())
        .env(
            "KINETRA_FIXTURE_CAPABILITY_DIGEST",
            digest_hex(expected_capability_digest()),
        )
        .output()
        .expect("launch rustc for the explicit stalled-worker fixture");
    assert!(
        output.status.success(),
        "stalled-worker fixture did not compile: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    executable
}

fn run_process_fault_fixture(label: &str, mode: &str) -> (InvocationError, WorkerLossReceipt) {
    let root = runtime_root(label);
    let fixture = compile_stalled_worker_fixture(label, mode);
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    let session =
        Supervisor::spawn(process_config, &mut identities()).expect("ready process-fault fixture");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    let error = session
        .invoke_move(target, 2_000_000_000)
        .expect_err("process fault cannot produce a verified execution");
    let receipt = session.shutdown().expect("process-fault receipt");

    assert!(receipt.reaped);
    assert_eq!(
        receipt.cleanup,
        CleanupStatus::Complete(CleanupDiagnostics::default())
    );
    assert!(!receipt.event_stream_complete);
    assert_eq!(receipt.active_execution_id, Some(ExecutionId::from_u128(2)));
    assert_eq!(receipt.last_inbound_sequence, Some(4));
    assert_eq!(receipt.last_outbound_sequence, Some(4));
    assert_eq!(receipt.last_correlation_id, CorrelationId::new(2));
    assert_eq!(receipt.last_worker_heartbeat_cycles, Some(4));
    assert_eq!(receipt.last_event_sequence, None);
    assert_eq!(receipt.last_acknowledged_event_sequence, None);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
    (error, receipt)
}

fn run_idle_process_fixture(
    label: &str,
    mode: &str,
    diagnostics: DiagnosticMode,
    shutdown_timeout: Duration,
) -> WorkerLossReceipt {
    let root = runtime_root(label);
    let fixture = compile_stalled_worker_fixture(label, mode);
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.diagnostics = diagnostics;
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    process_config.shutdown_timeout = shutdown_timeout;
    let session =
        Supervisor::spawn(process_config, &mut identities()).expect("ready idle-fault fixture");
    let receipt = session.shutdown().expect("idle process receipt");

    assert_eq!(
        receipt.cleanup,
        CleanupStatus::Complete(CleanupDiagnostics::default())
    );
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
    receipt
}

fn run_handshake_rejection_fixture(
    label: &str,
    mode: &str,
    handshake_timeout: Duration,
) -> SpawnError {
    let root = runtime_root(label);
    let fixture = compile_stalled_worker_fixture(label, mode);
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = handshake_timeout;

    let error = match Supervisor::spawn(process_config, &mut identities()) {
        Ok(session) => {
            drop(session);
            panic!("invalid handshake fixture unexpectedly became ready")
        }
        Err(error) => error,
    };

    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
    error
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the supervised motion fixture keeps the full evidence spine visible"
)]
fn supervised_worker_handshakes_and_is_reaped() {
    let root = runtime_root("shutdown");
    let process_config = config(root.clone());
    let expected_capability_digest = process_config.expected_capability_digest;
    assert_capability_digest_is_independent(&process_config);
    let session =
        Supervisor::spawn(process_config, &mut identities()).expect("discovered ready worker");
    assert_eq!(session.runtime_id(), RuntimeId::new(1).expect("non-zero"));
    assert_eq!(session.capabilities().digest(), expected_capability_digest);
    assert_worker_manifest(&session, expected_capability_digest);
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    let pending = session
        .start_move(target, 2_000_000_000)
        .expect("first invocation reserves the one available slot");
    assert!(matches!(
        session.start_move(target, 2_000_000_000),
        Err(InvocationError::Busy)
    ));
    let outcome = match pending.wait() {
        Ok(outcome) => outcome,
        Err(error) => {
            let loss = session.shutdown().expect("reap rejected worker");
            panic!(
                "verified supervised execution rejected: {error:?}; evidence={:?}",
                loss.retained_events
                    .iter()
                    .map(|retained| (
                        retained.event.sequence(),
                        retained.event.event_id(),
                        retained.event.kind(),
                        retained.event.evidence_at(),
                    ))
                    .collect::<Vec<_>>()
            )
        }
    };
    let SupervisedInvocationOutcome::Verified(execution) = outcome else {
        panic!("normal invocation unexpectedly terminated")
    };
    assert!(execution.stream_complete);
    assert_verified_evidence_diagnostics(&execution, target);
    let final_event_sequence = execution
        .events
        .last()
        .expect("terminal evidence")
        .event
        .sequence()
        .get();
    assert_episode_archive_roundtrip(
        execution.runtime_id,
        execution.generation_id,
        &execution.events,
    );
    let issued_resource_lease =
        execution
            .events
            .iter()
            .find_map(|retained| match retained.event.payload() {
                ExecutionEventPayload::PermitIssued { resource_lease, .. } => resource_lease,
                _ => None,
            });
    let used_resource_lease =
        execution
            .events
            .iter()
            .find_map(|retained| match retained.event.payload() {
                ExecutionEventPayload::PermitUsed { evidence, .. } => evidence.resource_lease(),
                _ => None,
            });
    assert!(issued_resource_lease.is_some());
    assert_eq!(issued_resource_lease, used_resource_lease);
    let kinds: Vec<_> = execution
        .events
        .iter()
        .map(|retained| retained.event.kind())
        .collect();
    assert!(
        kinds
            .iter()
            .filter(|kind| **kind == ExecutionEventKind::WatchdogHeartbeat)
            .count()
            > 0
    );
    let execution_spine: Vec<_> = kinds
        .iter()
        .copied()
        .filter(|kind| *kind != ExecutionEventKind::WatchdogHeartbeat)
        .collect();
    assert_eq!(execution_spine.len(), 45);
    assert_eq!(
        &execution_spine[..8],
        [
            ExecutionEventKind::SkillInvoked,
            ExecutionEventKind::CapabilityEvaluated,
            ExecutionEventKind::IntentProposed,
            ExecutionEventKind::Requested,
            ExecutionEventKind::AuthorityAllowed,
            ExecutionEventKind::IntentAllowed,
            ExecutionEventKind::PermitIssued,
            ExecutionEventKind::WatchdogArmed,
        ]
    );
    for cycle in execution_spine[8..44].chunks_exact(6) {
        assert_eq!(
            cycle,
            [
                ExecutionEventKind::PolicyProduced,
                ExecutionEventKind::CommandAllowed,
                ExecutionEventKind::PermitUsed,
                ExecutionEventKind::Dispatched,
                ExecutionEventKind::Acknowledged,
                ExecutionEventKind::Observed,
            ]
        );
    }
    assert_eq!(
        execution_spine[44],
        ExecutionEventKind::VerificationCompleted
    );
    assert!(
        execution
            .events
            .iter()
            .enumerate()
            .all(|(index, retained)| {
                retained.event.sequence().get() == u64::try_from(index).expect("bounded index")
            })
    );
    assert_eq!(
        execution.receipt.conclusion(),
        VerificationConclusion::Verified
    );
    assert_eq!(execution.receipt.verification().target(), target);
    assert!(matches!(
        session.invoke_move(target, 2_000_000_000),
        Err(kinetra_platform::process::InvocationError::BudgetExhausted)
    ));
    let receipt = session.shutdown().expect("monitor receipt");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert!(receipt.event_stream_complete);
    assert!(receipt.last_inbound_sequence.is_some());
    assert!(receipt.last_outbound_sequence.is_some());
    assert_eq!(receipt.last_event_sequence, Some(final_event_sequence));
    assert_eq!(
        receipt.last_acknowledged_event_sequence,
        Some(final_event_sequence)
    );
    assert!(
        receipt
            .last_worker_heartbeat_cycles
            .is_some_and(|cycles| cycles >= 6)
    );
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn supervised_gripper_invocation_retains_typed_observation_and_receipt() {
    let root = runtime_root("gripper");
    let session = Supervisor::spawn(config(root.clone()), &mut identities())
        .expect("ready worker with gripper capability");
    let SupervisedInvocationOutcome::VerifiedGripper(execution) = session
        .start_gripper(GripperIntent::Open, 1_000_000_000)
        .expect("gripper invocation is queued")
        .wait()
        .expect("gripper execution is verified")
    else {
        panic!("gripper invocation unexpectedly terminated")
    };
    assert!(execution.stream_complete);
    assert_eq!(execution.events.len(), 12);
    assert_episode_archive_roundtrip(
        execution.runtime_id,
        execution.generation_id,
        &execution.events,
    );
    let issued_resource_lease =
        execution
            .events
            .iter()
            .find_map(|retained| match retained.event.payload() {
                ExecutionEventPayload::PermitIssued { resource_lease, .. } => resource_lease,
                _ => None,
            });
    let used_resource_lease =
        execution
            .events
            .iter()
            .find_map(|retained| match retained.event.payload() {
                ExecutionEventPayload::PermitUsed { evidence, .. } => evidence.resource_lease(),
                _ => None,
            });
    assert!(issued_resource_lease.is_some());
    assert_eq!(issued_resource_lease, used_resource_lease);
    let kinds: Vec<_> = execution
        .events
        .iter()
        .map(|retained| retained.event.kind())
        .collect();
    assert_eq!(
        kinds,
        vec![
            ExecutionEventKind::Requested,
            ExecutionEventKind::AuthorityAllowed,
            ExecutionEventKind::IntentAllowed,
            ExecutionEventKind::PermitIssued,
            ExecutionEventKind::WatchdogArmed,
            ExecutionEventKind::PolicyProduced,
            ExecutionEventKind::CommandAllowed,
            ExecutionEventKind::PermitUsed,
            ExecutionEventKind::Dispatched,
            ExecutionEventKind::Acknowledged,
            ExecutionEventKind::GripperObserved,
            ExecutionEventKind::VerificationCompleted,
        ]
    );
    assert_eq!(
        execution.receipt.conclusion(),
        VerificationConclusion::Verified
    );
    assert_eq!(
        execution.receipt.observation().device_id(),
        DeviceId::from_u128(12)
    );
    assert_eq!(
        execution.receipt.verification().observed(),
        *execution.receipt.observation()
    );
    let receipt = session.shutdown().expect("gripper worker receipt");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.event_stream_complete);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn gripper_cancellation_race_retains_completion_or_recorded_controlled_stop() {
    let root = runtime_root("gripper-cancellation");
    let session = Supervisor::spawn(config(root.clone()), &mut identities())
        .expect("ready worker with gripper capability");
    let pending = session
        .start_gripper(GripperIntent::Open, 1_000_000_000)
        .expect("gripper invocation is queued");
    let cancellation = pending.cancellation_handle();
    let waiter = thread::spawn(move || pending.wait());
    cancellation
        .cancel()
        .expect("gripper cancellation is queued");
    let outcome = waiter
        .join()
        .expect("gripper waiter does not panic")
        .expect("gripper cancellation race retains terminal evidence");
    // Queue acceptance cannot prove the child applied cancellation before its
    // deterministic execution completed. Both legal outcomes retain evidence.
    match outcome {
        SupervisedInvocationOutcome::VerifiedGripper(execution) => {
            assert!(execution.stream_complete);
            assert_episode_archive_roundtrip(
                execution.runtime_id,
                execution.generation_id,
                &execution.events,
            );
            assert_eq!(
                execution.receipt.conclusion(),
                VerificationConclusion::Verified
            );
            assert!(!execution.events.iter().any(|event| matches!(
                event.event.payload(),
                ExecutionEventPayload::CancellationRequested { .. }
                    | ExecutionEventPayload::FallbackStarted { .. }
            )));
        }
        SupervisedInvocationOutcome::Terminated(termination) => {
            assert!(termination.stream_complete);
            assert_episode_archive_roundtrip(
                termination.runtime_id,
                termination.generation_id,
                &termination.events,
            );
            assert!(termination.events.iter().any(|event| matches!(
                event.event.payload(),
                ExecutionEventPayload::CancellationRequested {
                    reason: CancellationReason::CallerRequested,
                    ..
                }
            )));
            assert!(termination.events.iter().any(|event| matches!(
                event.event.payload(),
                ExecutionEventPayload::FallbackStarted {
                    trigger: FallbackTrigger::Cancellation,
                    ..
                }
            )));
        }
        SupervisedInvocationOutcome::Verified(_) => {
            panic!("gripper invocation returned another device's outcome");
        }
    }
    let receipt = session
        .shutdown()
        .expect("gripper cancellation worker receipt");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.event_stream_complete);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn public_cancellation_race_retains_verified_completion_or_recorded_controlled_stop() {
    let root = runtime_root("public-cancellation");
    let session = Supervisor::spawn(config(root.clone()), &mut identities()).expect("ready worker");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    let pending = session
        .start_move(target, 2_000_000_000)
        .expect("move is queued without blocking for completion");
    let cancellation = pending.cancellation_handle();
    let duplicate = cancellation.clone();
    let waiter = thread::spawn(move || pending.wait());
    cancellation
        .cancel()
        .expect("capability-limited cancellation is queued");
    assert_eq!(
        duplicate.cancel(),
        Err(CancellationRequestError::AlreadyRequested)
    );

    let outcome = waiter
        .join()
        .expect("waiting caller thread does not panic")
        .expect("cancellation race has complete terminal evidence");
    let (runtime_id, generation_id) = (session.runtime_id(), session.generation_id());
    let receipt = session.shutdown().expect("cancelled generation receipt");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert!(receipt.event_stream_complete);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
    assert_move_cancellation_race(&outcome, runtime_id, generation_id, target);
}

fn assert_move_cancellation_race(
    outcome: &SupervisedInvocationOutcome,
    runtime_id: RuntimeId,
    generation_id: RuntimeGenerationId,
    target: PlanarPose,
) {
    // Queuing cancellation does not establish that the worker applied it before
    // completion. Each legal outcome must carry its own complete causal proof.
    match outcome {
        SupervisedInvocationOutcome::Verified(execution) => {
            eprintln!(
                "public_move_cancellation_race outcome=verified complete_causal_evidence=true"
            );
            assert_eq!(execution.runtime_id, runtime_id);
            assert_eq!(execution.generation_id, generation_id);
            assert_eq!(
                execution.receipt.acknowledgement().execution_id(),
                execution.execution_id
            );
            assert!(execution.stream_complete);
            assert_eq!(
                execution.receipt.conclusion(),
                VerificationConclusion::Verified
            );
            assert_eq!(execution.receipt.verification().target(), target);
            assert!(execution.receipt.observation().velocity().is_stationary());
            assert!(!execution.events.iter().any(|event| matches!(
                event.event.payload(),
                ExecutionEventPayload::CancellationRequested { .. }
                    | ExecutionEventPayload::FallbackStarted { .. }
            )));
            assert_episode_archive_roundtrip(
                execution.runtime_id,
                execution.generation_id,
                &execution.events,
            );
        }
        SupervisedInvocationOutcome::Terminated(termination) => {
            eprintln!(
                "public_move_cancellation_race outcome=cancelled complete_causal_evidence=true"
            );
            assert_eq!(termination.runtime_id, runtime_id);
            assert_eq!(termination.generation_id, generation_id);
            assert_eq!(termination.receipt.execution_id(), termination.execution_id);
            assert!(termination.stream_complete);
            assert!(matches!(
                termination.receipt.termination(),
                ExecutionTermination::Cancelled {
                    reason: CancellationReason::CallerRequested,
                    ..
                }
            ));
            assert!(termination.events.iter().any(|retained| matches!(
                retained.event.payload(),
                ExecutionEventPayload::CancellationRequested {
                    reason: CancellationReason::CallerRequested,
                    ..
                }
            )));
            CausalReplay::replay(
                termination.execution_id,
                termination.events.iter().map(|retained| &retained.event),
                None,
            )
            .expect("public cancellation evidence causally replays");

            assert!(termination.events.iter().any(|event| matches!(
                event.event.payload(),
                ExecutionEventPayload::FallbackStarted {
                    trigger: FallbackTrigger::Cancellation,
                    ..
                }
            )));
            assert_episode_archive_roundtrip(
                termination.runtime_id,
                termination.generation_id,
                &termination.events,
            );
        }
        SupervisedInvocationOutcome::VerifiedGripper(_) => {
            panic!("move cannot return gripper success")
        }
    }
}

#[test]
fn control_owner_early_error_fails_the_generation_instead_of_remaining_ready() {
    let root = runtime_root("control-owner-error");
    let session = Supervisor::spawn(config(root.clone()), &mut identities()).expect("ready worker");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");

    let error = session
        .invoke_move(target, 100_000_000)
        .expect_err("invalid deterministic deadline terminates the control owner");
    assert!(matches!(
        error,
        InvocationError::Protocol(FrameIoError::Io(ref io_error))
            if matches!(
                io_error.kind(),
                std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::BrokenPipe
            )
    ));

    let receipt = session.shutdown().expect("failed generation receipt");
    assert_eq!(receipt.exit_class, ExitClass::ExitCode(2));
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
    assert!(receipt.active_execution_id.is_none());
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn shutdown_overtakes_pending_invocation_without_allocating_execution_identity() {
    let root = runtime_root("pending-shutdown");
    let fixture = compile_stalled_worker_fixture("pending-shutdown", "pending_shutdown");
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    let session =
        Supervisor::spawn(process_config, &mut identities()).expect("ready pending fixture");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    let pending = session
        .start_move(target, 2_000_000_000)
        .expect("move is queued before acceptance");
    let waiter = thread::spawn(move || pending.wait());

    let receipt = session
        .shutdown()
        .expect("pending generation drains cleanly");
    let invocation_error = waiter
        .join()
        .expect("pending waiter does not panic")
        .expect_err("drained invocation has no execution result");

    assert!(matches!(invocation_error, InvocationError::Draining));
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert_eq!(receipt.active_execution_id, None);
    assert_eq!(receipt.last_event_sequence, None);
    assert_eq!(receipt.last_acknowledged_event_sequence, None);
    assert!(receipt.retained_events.is_empty());
    assert!(!receipt.event_stream_complete);
    assert_eq!(receipt.last_inbound_sequence, Some(3));
    assert_eq!(receipt.last_outbound_sequence, Some(4));
    assert_eq!(receipt.last_correlation_id, CorrelationId::new(3));
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn stalled_child_times_out_after_last_real_progress_and_is_reaped() {
    let (error, receipt) = run_process_fault_fixture("stalled-heartbeat", "stall");
    assert!(matches!(error, InvocationError::WorkerHeartbeatTimeout));
    assert_eq!(receipt.exit_class, ExitClass::HeartbeatTimeout);
}

#[test]
fn child_abort_and_panic_are_distinct_from_protocol_failure_and_are_reaped() {
    for (label, mode, expected_exit) in [
        ("child-abort", "abort", ExitClass::Abnormal),
        ("child-panic", "panic", ExitClass::ExitCode(101)),
    ] {
        let (error, receipt) = run_process_fault_fixture(label, mode);
        assert!(matches!(
            error,
            InvocationError::Protocol(FrameIoError::Io(ref error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof
        ));
        assert_eq!(receipt.exit_class, expected_exit);
    }
}

#[test]
fn acknowledged_partial_evidence_keeps_generation_provenance_and_replays_as_indeterminate() {
    let root = runtime_root("partial-evidence-abort");
    let fixture = compile_stalled_worker_fixture("partial-evidence-abort", "partial_abort");
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    let session = Supervisor::spawn(process_config, &mut identities())
        .expect("ready partial-evidence fixture");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    let error = session
        .invoke_move(target, 2_000_000_000)
        .expect_err("partial evidence cannot become a verified execution");
    assert!(matches!(
        error,
        InvocationError::Protocol(FrameIoError::Io(ref error))
            if error.kind() == std::io::ErrorKind::UnexpectedEof
    ));

    let receipt = session.shutdown().expect("partial worker-loss receipt");
    assert_eq!(receipt.runtime_id, RuntimeId::new(1).expect("runtime id"));
    assert_eq!(
        receipt.generation_id,
        RuntimeGenerationId::new(2).expect("generation id")
    );
    assert_eq!(receipt.exit_class, ExitClass::Abnormal);
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
    assert_eq!(receipt.active_execution_id, Some(ExecutionId::from_u128(2)));
    assert_eq!(receipt.last_inbound_sequence, Some(5));
    assert_eq!(receipt.last_outbound_sequence, Some(5));
    assert_eq!(receipt.last_event_sequence, Some(0));
    assert_eq!(receipt.last_acknowledged_event_sequence, Some(0));
    assert_eq!(receipt.retained_events.len(), 1);
    assert_eq!(
        receipt.retained_events[0].event.kind(),
        ExecutionEventKind::SkillInvoked
    );
    assert_eq!(
        CausalReplay::replay_interrupted_by_worker_loss(
            ExecutionId::from_u128(2),
            receipt
                .retained_events
                .iter()
                .map(|retained| &retained.event),
            None,
        ),
        Err(ReplayError::EvidenceInterruptedByWorkerLoss)
    );

    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn invalid_unacknowledged_partial_batch_is_not_exposed_as_trusted_evidence() {
    let root = runtime_root("invalid-partial-evidence");
    let fixture = compile_stalled_worker_fixture("invalid-partial-evidence", "invalid_partial");
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    let session = Supervisor::spawn(process_config, &mut identities())
        .expect("ready invalid-partial-evidence fixture");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    assert!(matches!(
        session.invoke_move(target, 2_000_000_000),
        Err(InvocationError::InvalidEvidence)
    ));

    let receipt = session.shutdown().expect("invalid evidence loss receipt");
    assert_eq!(receipt.exit_class, ExitClass::ProtocolFailure);
    assert!(receipt.reaped);
    assert_eq!(receipt.last_inbound_sequence, Some(5));
    assert_eq!(receipt.last_outbound_sequence, Some(4));
    assert_eq!(receipt.last_event_sequence, None);
    assert_eq!(receipt.last_acknowledged_event_sequence, None);
    assert!(receipt.retained_events.is_empty());

    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn malformed_live_child_is_a_protocol_failure_and_is_forcibly_reaped() {
    let (error, receipt) = run_process_fault_fixture("malformed-protocol", "malformed");
    assert!(matches!(
        error,
        InvocationError::Protocol(FrameIoError::Header(HeaderError::Flags(1)))
    ));
    assert_eq!(receipt.exit_class, ExitClass::ProtocolFailure);
}

#[test]
fn child_ignoring_graceful_shutdown_is_killed_and_reaped_at_deadline() {
    let receipt = run_idle_process_fixture(
        "ignored-shutdown",
        "ignore_shutdown",
        DiagnosticMode::Null,
        Duration::from_millis(50),
    );

    assert_eq!(receipt.exit_class, ExitClass::ForcedTermination);
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
    assert_eq!(receipt.active_execution_id, None);
    assert_eq!(receipt.last_inbound_sequence, Some(2));
    assert_eq!(receipt.last_outbound_sequence, Some(3));
    assert_eq!(receipt.last_correlation_id, CorrelationId::new(2));
}

#[test]
fn development_diagnostics_are_drained_and_truncated_at_exact_limits() {
    let receipt = run_idle_process_fixture(
        "diagnostic-flood",
        "diagnostic_flood",
        DiagnosticMode::Bounded {
            bytes_per_stream: 128,
        },
        Duration::from_secs(1),
    );

    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert_eq!(receipt.last_inbound_sequence, Some(3));
    assert_eq!(receipt.last_outbound_sequence, Some(3));
    assert_eq!(receipt.stdout_truncated, 4096 - 128);
    assert_eq!(receipt.stderr_truncated, 4096 - 128);
    assert_eq!(receipt.stdout_tail, vec![b'o'; 128]);
    assert_eq!(receipt.stderr_tail, vec![b'e'; 128]);
    assert_eq!(receipt.stdout_read_error, None);
    assert_eq!(receipt.stderr_read_error, None);
    assert!(receipt.diagnostic_counts_complete);
}

#[test]
fn unknown_worker_drain_reason_is_a_reaped_protocol_failure() {
    let receipt = run_idle_process_fixture(
        "invalid-drain-reason",
        "invalid_drain_reason",
        DiagnosticMode::Null,
        Duration::from_secs(1),
    );

    assert_eq!(receipt.exit_class, ExitClass::ProtocolFailure);
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
}

#[test]
fn explicit_restart_uses_fresh_generation_clocks_and_session_without_replay() {
    let root = runtime_root("explicit-restart");
    let fixture = compile_stalled_worker_fixture("explicit-restart", "abort");
    let mut failed_config = config(root.clone());
    failed_config.executable.clone_from(&fixture);
    failed_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;
    let failed_session = Supervisor::spawn(failed_config, &mut identities_with(2, 3, 7))
        .expect("first generation reaches readiness");
    let target = PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("typed target");
    assert!(matches!(
        failed_session.invoke_move(target, 2_000_000_000),
        Err(InvocationError::Protocol(FrameIoError::Io(ref error)))
            if error.kind() == std::io::ErrorKind::UnexpectedEof
    ));
    let failed_receipt = failed_session
        .shutdown()
        .expect("failed generation receipt");
    assert_eq!(failed_receipt.exit_class, ExitClass::Abnormal);
    assert_eq!(
        failed_receipt.generation_id,
        RuntimeGenerationId::new(2).expect("non-zero failed generation")
    );
    assert_eq!(
        failed_receipt.active_execution_id,
        Some(ExecutionId::from_u128(2))
    );
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);

    let restarted = Supervisor::spawn(config(root.clone()), &mut identities_with(9, 10, 11))
        .expect("explicit second generation reaches readiness");
    let handshake_control_clock = restarted.worker_control_clock_id();
    assert_eq!(
        restarted.generation_id(),
        RuntimeGenerationId::new(9).expect("non-zero restarted generation")
    );
    assert_eq!(
        restarted.parent_clock_id(),
        ClockId::new(10).expect("non-zero parent clock")
    );
    let execution = restarted
        .invoke_move(target, 2_000_000_000)
        .expect("caller explicitly invokes the fresh generation");
    assert_eq!(
        execution.generation_id,
        RuntimeGenerationId::new(9).expect("non-zero restarted generation")
    );
    assert_eq!(execution.execution_id, ExecutionId::from_u128(2));
    let (session_id, control_clock_id, simulation_clock_id) = execution
        .events
        .iter()
        .find_map(|retained| match retained.event.payload() {
            ExecutionEventPayload::WatchdogArmed {
                session_id,
                heartbeat_at,
                armed_at,
                ..
            } => Some((
                session_id,
                heartbeat_at.domain().id(),
                armed_at.domain().id(),
            )),
            _ => None,
        })
        .expect("fresh execution contains watchdog provenance");
    assert_ne!(session_id, SessionId::from_u128(3));
    assert_ne!(
        control_clock_id,
        ClockId::new(4).expect("fixture control clock")
    );
    assert_ne!(
        simulation_clock_id,
        ClockId::new(5).expect("fixture simulation clock")
    );
    assert_ne!(control_clock_id, simulation_clock_id);
    assert_eq!(handshake_control_clock, control_clock_id);
    let restarted_receipt = restarted.shutdown().expect("fresh generation receipt");
    assert_eq!(restarted_receipt.exit_class, ExitClass::Clean);
    assert!(restarted_receipt.reaped);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn dropping_public_session_still_cleans_generation_directory() {
    let root = runtime_root("drop");
    let session = Supervisor::spawn(config(root.clone()), &mut identities()).expect("ready worker");
    drop(session);
    let deadline = Instant::now() + Duration::from_secs(2);
    while fs::read_dir(&root).expect("runtime root").next().is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn zero_generation_is_a_typed_pre_spawn_failure() {
    let root = runtime_root("zero");
    let mut zero = FixedIdentity([0; 64]);
    let error = match Supervisor::spawn(config(root.clone()), &mut zero) {
        Ok(session) => {
            drop(session);
            panic!("zero identity unexpectedly spawned")
        }
        Err(error) => error,
    };
    assert!(matches!(
        error,
        kinetra_platform::process::SpawnError::Identity(IdentityError::ZeroGeneration)
    ));
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn supervisor_entropy_failure_is_typed_before_directory_or_child_creation() {
    let root = runtime_root("entropy-failure");
    let error = match Supervisor::spawn(config(root.clone()), &mut FailingIdentity) {
        Ok(session) => {
            drop(session);
            panic!("failed entropy source unexpectedly spawned a worker")
        }
        Err(error) => error,
    };

    assert!(matches!(
        error,
        SpawnError::Identity(IdentityError::Entropy)
    ));
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn worker_entropy_failure_child_probe() {
    if std::env::var_os("KINETRA_TEST_WORKER_ENTROPY_CHILD").is_none() {
        return;
    }
    let Err(error) = run_worker_endpoint(
        &WorkerEndpointConfig {
            socket: PathBuf::from("/tmp/kinetra-worker-entropy-probe-must-not-connect.sock"),
            runtime_id: RuntimeId::new(1).expect("non-zero runtime"),
            generation_id: RuntimeGenerationId::new(2).expect("non-zero generation"),
            role: "entropy-probe".into(),
            build: env!("CARGO_PKG_VERSION").into(),
            invocation_budget: 1,
            event_capacity: 64,
            configuration_digest: [3; 32],
            capability_digest: CapabilityDigest::from_bytes([4; 32]),
            io_timeout: Duration::from_secs(1),
        },
        &mut FailingIdentity,
    ) else {
        panic!("failed worker entropy unexpectedly reached socket connection")
    };
    assert!(matches!(
        error,
        WorkerEndpointError::Identity(IdentityError::Entropy)
    ));
}

#[test]
fn worker_entropy_failure_is_typed_inside_a_reaped_child() {
    let output = Command::new(std::env::current_exe().expect("current integration-test binary"))
        .arg("--exact")
        .arg("worker_entropy_failure_child_probe")
        .arg("--test-threads=1")
        .env("KINETRA_TEST_WORKER_ENTROPY_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .expect("spawn and reap worker entropy child probe");

    assert!(
        output.status.success(),
        "worker entropy child failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn failed_handshake_preserves_primary_error_and_bounded_cleanup_diagnostic() {
    let root = runtime_root("hs-cleanup");
    let fixture =
        compile_stalled_worker_fixture("handshake-cleanup-failure", "handshake_cleanup_failure");
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;

    let error = match Supervisor::spawn(process_config, &mut identities()) {
        Ok(session) => {
            drop(session);
            panic!("mismatched fixture unexpectedly became ready")
        }
        Err(error) => error,
    };
    let (primary, diagnostics) = match error {
        SpawnError::Cleanup {
            primary,
            diagnostics,
        } => (primary, diagnostics),
        other => panic!("cleanup failure did not preserve diagnostics: {other:?}"),
    };

    assert!(matches!(*primary, SpawnError::HandshakeMismatch));
    assert!(!diagnostics.socket_remove_failed);
    assert!(diagnostics.runtime_directory_remove_failed);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 1);
    fs::remove_dir_all(&root).expect("remove explicit blocked-cleanup root");
    fs::remove_file(fixture).expect("remove explicit fixture executable");
}

#[test]
fn child_exit_before_handshake_is_typed_reaped_and_cleaned() {
    let root = runtime_root("pre-handshake-exit");
    let fixture = compile_stalled_worker_fixture("pre-handshake-exit", "exit_before_handshake");
    let mut process_config = config(root.clone());
    process_config.executable.clone_from(&fixture);
    process_config.handshake_timeout = FIXTURE_HANDSHAKE_TIMEOUT;

    let error = match Supervisor::spawn(process_config, &mut identities()) {
        Ok(session) => {
            drop(session);
            panic!("pre-handshake exit unexpectedly became ready")
        }
        Err(error) => error,
    };

    assert!(matches!(
        error,
        SpawnError::Protocol(FrameIoError::Io(ref error))
            if error.kind() == std::io::ErrorKind::UnexpectedEof
    ));
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_file(fixture).expect("remove explicit fixture executable");
    fs::remove_dir(root).expect("remove explicit test root");
}

#[test]
fn child_exit_before_connect_is_typed_reaped_and_cleaned() {
    let error = run_handshake_rejection_fixture(
        "pre-connect-exit",
        "exit_before_connect",
        FIXTURE_HANDSHAKE_TIMEOUT,
    );

    match error {
        SpawnError::EarlyExit(status) => assert!(status.success()),
        other => panic!("pre-connect child exit returned {other:?}"),
    }
}

#[test]
fn challenge_runtime_role_build_and_session_mismatches_never_become_ready() {
    for (label, mode) in [
        ("wrong-challenge", "wrong_challenge"),
        ("wrong-role", "wrong_role"),
        ("wrong-build", "wrong_build"),
        ("zero-session", "zero_session"),
    ] {
        let error = run_handshake_rejection_fixture(label, mode, FIXTURE_HANDSHAKE_TIMEOUT);
        assert!(
            matches!(error, SpawnError::HandshakeMismatch),
            "{label} returned {error:?}"
        );
    }

    assert!(matches!(
        run_handshake_rejection_fixture(
            "wrong-runtime",
            "wrong_runtime",
            FIXTURE_HANDSHAKE_TIMEOUT,
        ),
        SpawnError::Protocol(FrameIoError::Header(HeaderError::RuntimeMismatch))
    ));
}

#[test]
fn stalled_handshake_expires_as_typed_timeout_and_is_reaped() {
    assert!(matches!(
        run_handshake_rejection_fixture(
            "stalled-handshake",
            "stall_before_handshake",
            Duration::from_millis(50)
        ),
        SpawnError::HandshakeTimeout
    ));
}

#[test]
fn invalid_or_missing_discovery_snapshot_never_becomes_ready() {
    assert!(matches!(
        run_handshake_rejection_fixture(
            "wrong-discovery-digest",
            "wrong_discovery_digest",
            FIXTURE_HANDSHAKE_TIMEOUT,
        ),
        SpawnError::HandshakeMismatch
    ));
    assert!(matches!(
        run_handshake_rejection_fixture(
            "stalled-discovery",
            "stall_after_handshake",
            Duration::from_millis(50),
        ),
        SpawnError::HandshakeTimeout
    ));
}

#[test]
fn self_consistent_but_unexpected_capability_manifest_never_becomes_ready() {
    let error = run_handshake_rejection_fixture(
        "capability-mismatch",
        "wrong_capability_manifest",
        FIXTURE_HANDSHAKE_TIMEOUT,
    );
    assert!(
        matches!(error, SpawnError::HandshakeMismatch),
        "unexpected capability manifest returned {error:?}"
    );
}

#[test]
fn active_worker_settles_and_exits_after_parent_socket_loss() {
    let root = runtime_root("active-parent-loss");
    let socket = root.join("worker.sock");
    let listener = UnixListener::bind(&socket).expect("private test listener");
    let runtime_id = RuntimeId::new(1).expect("runtime id");
    let generation_id = RuntimeGenerationId::new(2).expect("generation id");
    let manifest = HandshakeManifest::new(
        "deterministic-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        64,
        64,
    )
    .expect("manifest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--socket")
        .arg(&socket)
        .arg("--runtime-id")
        .arg(format!("{:032x}", runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation_id.as_u128()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn worker");
    let (mut stream, _) = listener.accept().expect("worker connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("write timeout");
    let mut writer = FrameWriter::new(runtime_id, generation_id);
    let handshake_correlation = CorrelationId::new(1).expect("correlation");
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            handshake_correlation,
            &wire::Hello {
                challenge: vec![7; 32],
                role: "deterministic-sim-worker".into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("hello");
    let mut reader = FrameReader::new(runtime_id, generation_id);
    let hello = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .expect("accepted handshake");
    assert_eq!(hello.body.clock_ids.len(), 2);
    discover_capabilities(
        &mut writer,
        &mut reader,
        &mut stream,
        expected_capability_digest(),
    );

    let invocation_correlation = CorrelationId::new(2).expect("correlation");
    writer
        .write(
            &mut stream,
            MessageKind::MoveToSkillInvocation,
            invocation_correlation,
            &wire::MoveToSkillInvocation {
                x_meters: 0.25,
                y_meters: 0.0,
                yaw_radians: 0.0,
                max_duration_nanos: 2_000_000_000,
                frame_id: FrameId::from_u128(2).as_u128().to_be_bytes().to_vec(),
            },
        )
        .expect("move invocation");
    let accepted = reader
        .read::<wire::InvocationAccepted>(&mut stream, MessageKind::InvocationAccepted)
        .expect("accepted invocation");
    assert_eq!(accepted.header.correlation_id(), invocation_correlation);
    drop(stream);

    let deadline = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll worker") {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "worker did not settle after parent loss"
        );
        thread::sleep(Duration::from_millis(5));
    };
    let mut diagnostics = String::new();
    child
        .stderr
        .take()
        .expect("captured worker diagnostics")
        .read_to_string(&mut diagnostics)
        .expect("read worker diagnostics");
    assert!(
        status.success(),
        "worker parent-loss exit was {status}: {diagnostics}"
    );
    fs::remove_dir_all(root).expect("remove explicit test root");
}

#[test]
fn idle_worker_exits_cleanly_when_its_parent_connection_disappears() {
    let root = runtime_root("idle-parent-loss");
    let socket = root.join("worker.sock");
    let listener = UnixListener::bind(&socket).expect("private test listener");
    let runtime_id = RuntimeId::new(1).expect("runtime id");
    let generation_id = RuntimeGenerationId::new(2).expect("generation id");
    let manifest = HandshakeManifest::new(
        "deterministic-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        64,
        64,
    )
    .expect("manifest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--socket")
        .arg(&socket)
        .arg("--runtime-id")
        .arg(format!("{:032x}", runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation_id.as_u128()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn worker");
    let (mut stream, _) = listener.accept().expect("worker connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("write timeout");
    let mut writer = FrameWriter::new(runtime_id, generation_id);
    let mut reader = FrameReader::new(runtime_id, generation_id);
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            CorrelationId::new(1).expect("correlation"),
            &wire::Hello {
                challenge: vec![7; 32],
                role: "deterministic-sim-worker".into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("hello");
    let accepted = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .expect("accepted handshake");
    assert_eq!(
        accepted.body.capability_digest,
        expected_capability_digest().into_bytes()
    );
    discover_capabilities(
        &mut writer,
        &mut reader,
        &mut stream,
        expected_capability_digest(),
    );
    drop(stream);

    let deadline = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll idle worker") {
            break status;
        }
        assert!(Instant::now() < deadline, "idle worker became orphaned");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(status.success(), "idle parent-loss exit was {status}");
    fs::remove_dir_all(root).expect("remove explicit test root");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the accepted-shutdown proof keeps the complete wire and retention exchange visible"
)]
fn accepted_shutdown_returns_contiguous_terminal_evidence_before_drain() {
    let root = runtime_root("accepted-shutdown");
    let socket = root.join("worker.sock");
    let listener = UnixListener::bind(&socket).expect("private test listener");
    let runtime_id = RuntimeId::new(1).expect("runtime id");
    let generation_id = RuntimeGenerationId::new(2).expect("generation id");
    let manifest = HandshakeManifest::new(
        "deterministic-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        64,
        64,
    )
    .expect("manifest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--socket")
        .arg(&socket)
        .arg("--runtime-id")
        .arg(format!("{:032x}", runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation_id.as_u128()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn worker");
    let (mut stream, _) = listener.accept().expect("worker connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("write timeout");
    let mut writer = FrameWriter::new(runtime_id, generation_id);
    let mut reader = FrameReader::new(runtime_id, generation_id);
    let handshake_correlation = CorrelationId::new(1).expect("correlation");
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            handshake_correlation,
            &wire::Hello {
                challenge: vec![7; 32],
                role: "deterministic-sim-worker".into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("hello");
    let accepted = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .expect("accepted handshake");
    assert_eq!(
        accepted.body.capability_digest,
        expected_capability_digest().into_bytes()
    );
    discover_capabilities(
        &mut writer,
        &mut reader,
        &mut stream,
        expected_capability_digest(),
    );

    let invocation_correlation = CorrelationId::new(2).expect("correlation");
    writer
        .write(
            &mut stream,
            MessageKind::MoveToSkillInvocation,
            invocation_correlation,
            &wire::MoveToSkillInvocation {
                x_meters: 0.25,
                y_meters: 0.0,
                yaw_radians: 0.0,
                max_duration_nanos: 2_000_000_000,
                frame_id: FrameId::from_u128(2).as_u128().to_be_bytes().to_vec(),
            },
        )
        .expect("move invocation");
    reader
        .read::<wire::InvocationAccepted>(&mut stream, MessageKind::InvocationAccepted)
        .expect("accepted invocation");
    writer
        .write(
            &mut stream,
            MessageKind::GracefulShutdown,
            CorrelationId::new(3).expect("shutdown correlation"),
            &wire::GracefulShutdown {},
        )
        .expect("shutdown after accepted invocation");

    let mut events = Vec::new();
    let mut expected_sequence = 0_u64;
    let mut completed_control_cycles = 0_u64;
    let terminal =
        loop {
            let batch = match read_execution_inbound(&mut reader, &mut stream)
                .expect("incremental evidence or worker heartbeat")
            {
                ExecutionInbound::Evidence(batch) => *batch,
                ExecutionInbound::Heartbeat(heartbeat) => {
                    assert_eq!(heartbeat.header.correlation_id(), invocation_correlation);
                    assert!(heartbeat.body.completed_control_cycles > completed_control_cycles);
                    completed_control_cycles = heartbeat.body.completed_control_cycles;
                    continue;
                }
            };
            assert_eq!(batch.header.correlation_id(), invocation_correlation);
            assert_eq!(batch.body.first_sequence, expected_sequence);
            assert!(batch.body.terminal_receipt.is_none());
            let completion = batch.body.non_success_receipt;
            for wire_event in batch.body.events {
                assert_eq!(wire_event.sequence, expected_sequence);
                events.push(decode_execution_event(wire_event).unwrap_or_else(|error| {
                    panic!("validated event {expected_sequence}: {error:?}")
                }));
                expected_sequence += 1;
            }
            let episode_id = events[0].episode_id();
            writer
                .write(
                    &mut stream,
                    MessageKind::EvidenceAck,
                    invocation_correlation,
                    &wire::EvidenceAck {
                        contiguous_sequence: expected_sequence - 1,
                        episode_id: episode_id.as_u128().to_be_bytes().to_vec(),
                    },
                )
                .expect("evidence acknowledgement");
            if let Some(receipt) = completion {
                break decode_terminal_receipt(receipt).expect("validated terminal receipt");
            }
        };
    assert!(
        matches!(
            terminal.termination(),
            ExecutionTermination::Cancelled {
                reason: CancellationReason::Shutdown,
                ..
            }
        ),
        "unexpected terminal outcome: {:?}",
        terminal.termination()
    );
    assert_eq!(
        events.last().map(|event| event.kind()),
        Some(ExecutionEventKind::Terminal)
    );
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::FallbackVerified)
    );
    assert!(events.iter().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::CancellationRequested {
            reason: CancellationReason::Shutdown,
            ..
        }
    )));
    CausalReplay::replay(terminal.execution_id(), events.iter(), None)
        .expect("accepted shutdown evidence causally replays");
    let draining = reader
        .read::<wire::WorkerDraining>(&mut stream, MessageKind::WorkerDraining)
        .expect("worker drain");
    assert_eq!(
        draining.header.correlation_id(),
        CorrelationId::new(3).expect("shutdown correlation")
    );
    assert_eq!(
        wire::DrainReason::try_from(draining.body.reason).ok(),
        Some(wire::DrainReason::Requested)
    );
    let status = child.wait().expect("reap worker");
    assert!(status.success(), "shutdown worker exit was {status}");
    fs::remove_dir_all(root).expect("remove explicit test root");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the blocked-ACK proof keeps the complete cross-process wire and retention exchange visible"
)]
fn blocked_ack_crosses_watermark_and_retains_recording_failure_tail() {
    let root = runtime_root("blocked-evidence-ack");
    let socket = root.join("worker.sock");
    let listener = UnixListener::bind(&socket).expect("private test listener");
    let runtime_id = RuntimeId::new(1).expect("runtime id");
    let generation_id = RuntimeGenerationId::new(2).expect("generation id");
    let manifest = HandshakeManifest::new(
        "deterministic-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        64,
        64,
    )
    .expect("manifest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--socket")
        .arg(&socket)
        .arg("--runtime-id")
        .arg(format!("{:032x}", runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation_id.as_u128()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn worker");
    let (mut stream, _) = listener.accept().expect("worker connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("write timeout");
    let mut writer = FrameWriter::new(runtime_id, generation_id);
    let mut reader = FrameReader::new(runtime_id, generation_id);
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            CorrelationId::new(1).expect("correlation"),
            &wire::Hello {
                challenge: vec![7; 32],
                role: "deterministic-sim-worker".into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("hello");
    let accepted = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .expect("accepted handshake");
    assert_eq!(
        accepted.body.capability_digest,
        expected_capability_digest().into_bytes()
    );
    discover_capabilities(
        &mut writer,
        &mut reader,
        &mut stream,
        expected_capability_digest(),
    );

    let correlation = CorrelationId::new(2).expect("correlation");
    writer
        .write(
            &mut stream,
            MessageKind::MoveToSkillInvocation,
            correlation,
            &wire::MoveToSkillInvocation {
                x_meters: 0.5,
                y_meters: 0.0,
                yaw_radians: 0.0,
                max_duration_nanos: 2_900_000_000,
                frame_id: FrameId::from_u128(2).as_u128().to_be_bytes().to_vec(),
            },
        )
        .expect("long move invocation");
    reader
        .read::<wire::InvocationAccepted>(&mut stream, MessageKind::InvocationAccepted)
        .expect("accepted invocation");

    let mut events = Vec::with_capacity(64);
    let mut acknowledgement_boundaries = Vec::with_capacity(64);
    let mut expected_sequence = 0_u64;
    let mut completed_control_cycles = 0_u64;
    let terminal = loop {
        let batch = match read_execution_inbound(&mut reader, &mut stream)
            .expect("worker must finish without waiting for ACK")
        {
            ExecutionInbound::Evidence(batch) => *batch,
            ExecutionInbound::Heartbeat(heartbeat) => {
                assert_eq!(heartbeat.header.correlation_id(), correlation);
                assert!(heartbeat.body.completed_control_cycles > completed_control_cycles);
                completed_control_cycles = heartbeat.body.completed_control_cycles;
                continue;
            }
        };
        assert_eq!(batch.header.correlation_id(), correlation);
        assert_eq!(batch.body.first_sequence, expected_sequence);
        assert!(batch.body.terminal_receipt.is_none());
        let completion = batch.body.non_success_receipt;
        for wire_event in batch.body.events {
            assert_eq!(wire_event.sequence, expected_sequence);
            events.push(decode_execution_event(wire_event).expect("validated event"));
            expected_sequence += 1;
        }
        acknowledgement_boundaries.push(expected_sequence - 1);
        if let Some(receipt) = completion {
            break decode_terminal_receipt(receipt).expect("recording terminal receipt");
        }
    };

    assert!(events.len() <= 64);
    assert!(completed_control_cycles > 0);
    let recording_marker = events
        .iter()
        .position(|event| event.kind() == ExecutionEventKind::RecordingDegraded)
        .expect("recording degradation marker");
    assert!(recording_marker > 45);
    assert!(events[recording_marker..].iter().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::FallbackStarted {
                trigger: FallbackTrigger::RecordingDegraded,
                ..
            }
        )
    }));
    assert_eq!(
        events.last().map(|event| event.kind()),
        Some(ExecutionEventKind::Terminal)
    );
    assert!(matches!(
        terminal.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Recording,
            reason: ExecutionFailureReason::RecordingDegraded,
            ..
        }
    ));

    let episode_id = events[0].episode_id();
    for contiguous_sequence in acknowledgement_boundaries {
        writer
            .write(
                &mut stream,
                MessageKind::EvidenceAck,
                correlation,
                &wire::EvidenceAck {
                    contiguous_sequence,
                    episode_id: episode_id.as_u128().to_be_bytes().to_vec(),
                },
            )
            .expect("deferred cumulative acknowledgement");
    }
    let draining = reader
        .read::<wire::WorkerDraining>(&mut stream, MessageKind::WorkerDraining)
        .expect("evidence-pressure drain");
    assert_eq!(
        wire::DrainReason::try_from(draining.body.reason).ok(),
        Some(wire::DrainReason::EvidencePressure)
    );
    let status = child.wait().expect("reap worker");
    assert!(
        status.success(),
        "evidence-pressure worker exit was {status}"
    );
    fs::remove_dir_all(root).expect("remove explicit test root");
}

#[derive(Clone, Copy)]
enum EarlyMessage {
    Heartbeat,
    Cancellation,
}

#[test]
fn heartbeat_and_cancellation_before_acceptance_fail_the_generation() {
    assert_early_message_fails(EarlyMessage::Heartbeat, "early-heartbeat");
    assert_early_message_fails(EarlyMessage::Cancellation, "early-cancel");
}

fn assert_early_message_fails(message: EarlyMessage, label: &str) {
    let root = runtime_root(label);
    let socket = root.join("worker.sock");
    let listener = UnixListener::bind(&socket).expect("private test listener");
    let runtime_id = RuntimeId::new(1).expect("runtime id");
    let generation_id = RuntimeGenerationId::new(2).expect("generation id");
    let manifest = HandshakeManifest::new(
        "deterministic-sim-worker",
        env!("CARGO_PKG_VERSION"),
        1,
        64,
        64,
    )
    .expect("manifest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--socket")
        .arg(&socket)
        .arg("--runtime-id")
        .arg(format!("{:032x}", runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation_id.as_u128()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn worker");
    let (mut stream, _) = listener.accept().expect("worker connection");
    let mut writer = FrameWriter::new(runtime_id, generation_id);
    let mut reader = FrameReader::new(runtime_id, generation_id);
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            CorrelationId::new(1).expect("correlation"),
            &wire::Hello {
                challenge: vec![7; 32],
                role: "deterministic-sim-worker".into(),
                configuration_digest: manifest.digest().to_vec(),
            },
        )
        .expect("hello");
    let accepted = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .expect("accepted handshake");
    assert_eq!(
        accepted.body.capability_digest,
        expected_capability_digest().into_bytes()
    );
    discover_capabilities(
        &mut writer,
        &mut reader,
        &mut stream,
        expected_capability_digest(),
    );
    let correlation = CorrelationId::new(2).expect("correlation");
    match message {
        EarlyMessage::Heartbeat => writer
            .write(
                &mut stream,
                MessageKind::SessionHeartbeat,
                correlation,
                &wire::SessionHeartbeat {
                    session_id: accepted.body.session_id,
                },
            )
            .expect("early heartbeat"),
        EarlyMessage::Cancellation => writer
            .write(
                &mut stream,
                MessageKind::CancellationRequest,
                correlation,
                &wire::CancellationRequest {
                    invocation_id: 9_u128.to_be_bytes().to_vec(),
                },
            )
            .expect("early cancellation"),
    };
    let status = child.wait().expect("reap failed generation");
    assert!(!status.success(), "pre-accepted message was not rejected");
    fs::remove_dir_all(root).expect("remove explicit test root");
}

#[test]
fn gripper_short_budget_preserves_moving_observation_and_verified_deadline_stop() {
    let root = runtime_root("gripper-budget-stop");
    let session = Supervisor::spawn(config(root.clone()), &mut identities()).expect("ready worker");
    let SupervisedInvocationOutcome::Terminated(termination) = session
        .start_gripper(GripperIntent::Open, 100_000_000)
        .expect("request")
        .wait()
        .expect("deadline evidence")
    else {
        panic!("short budget cannot reach open target");
    };
    assert!(termination.stream_complete);
    let observations: Vec<_> = termination
        .events
        .iter()
        .filter_map(|retained| {
            if let ExecutionEventPayload::GripperObserved { observation } = retained.event.payload()
            {
                Some(observation)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(observations.len(), 2);
    assert!(observations[0].width().millimetres() > 40.0);
    assert!(observations[0].width().millimetres() < 80.0);
    assert!(observations[0].velocity().millimetres_per_second() > 0.0);
    assert_eq!(
        observations[1].velocity(),
        kinetra_core::GripperVelocity::ZERO
    );
    assert!(termination.events.iter().any(|retained| matches!(retained.event.payload(),
        ExecutionEventPayload::DeadlineExceeded { stage: ExecutionStage::Policy, deadline_at, detected_at }
            if deadline_at.as_nanos() == 100_000_000 && deadline_at == detected_at)));
    let replay = CausalReplay::replay(
        termination.events[0].event.execution_id(),
        termination.events.iter().map(|retained| &retained.event),
        None,
    )
    .expect("full causal replay");
    assert!(matches!(
        replay.termination(),
        Some(ExecutionTermination::Failed {
            stage: ExecutionStage::Policy,
            reason: ExecutionFailureReason::DeadlineExceeded,
            ..
        })
    ));
    assert_episode_archive_roundtrip(
        termination.runtime_id,
        termination.generation_id,
        &termination.events,
    );
    let receipt = session.shutdown().expect("clean shutdown");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.event_stream_complete);
    assert_eq!(fs::read_dir(&root).expect("runtime root").count(), 0);
    fs::remove_dir(root).expect("remove root");
}

#[test]
fn supervised_close_and_hold_preserve_requested_target_and_budget() {
    for (label, intent, target, budget) in [
        (
            "gripper-close",
            GripperIntent::CloseToWidth {
                width: kinetra_core::GripperWidth::new(0.0).expect("width"),
            },
            0.0,
            1_000_000_000,
        ),
        (
            "gripper-hold",
            GripperIntent::Hold {
                force: kinetra_core::GripperForce::new(2.0).expect("force"),
            },
            40.0,
            100_000_000,
        ),
    ] {
        let root = runtime_root(label);
        let session = Supervisor::spawn(config(root.clone()), &mut identities()).expect("worker");
        let SupervisedInvocationOutcome::VerifiedGripper(execution) = session
            .start_gripper(intent, budget)
            .expect("invoke")
            .wait()
            .expect("verified result")
        else {
            panic!("expected success");
        };
        assert_eq!(
            execution.receipt.observation().width(),
            kinetra_core::GripperWidth::new(target).expect("target")
        );
        assert_eq!(
            execution.receipt.observation().velocity(),
            kinetra_core::GripperVelocity::ZERO
        );
        assert_eq!(
            execution.receipt.conclusion(),
            VerificationConclusion::Verified
        );
        assert!(execution.receipt.recorded_at().as_nanos() < budget);
        assert_episode_archive_roundtrip(
            execution.runtime_id,
            execution.generation_id,
            &execution.events,
        );
        assert_eq!(
            session.shutdown().expect("shutdown").exit_class,
            ExitClass::Clean
        );
        assert_eq!(fs::read_dir(&root).expect("root").count(), 0);
        fs::remove_dir(root).expect("remove root");
    }
}

// Corrupt only retained copies of actual worker evidence; never alter live commands.
fn assert_verified_evidence_diagnostics(
    execution: &kinetra_platform::process::SupervisedExecutionReceipt,
    target: PlanarPose,
) {
    use kinetra_platform::process::{
        VerifiedEvidenceRejection as Rejection, validate_verified_motion_evidence,
    };
    let check = |events: &[kinetra_platform::process::RetainedExecutionEvent],
                 receipt: &kinetra_protocol::VerifiedMotionReceipt| {
        validate_verified_motion_evidence(
            events,
            execution.invocation_id,
            execution.execution_id,
            target,
            receipt,
        )
    };
    assert_eq!(check(&execution.events, &execution.receipt), Ok(()));
    assert_eq!(check(&[], &execution.receipt), Err(Rejection::Stream));
    let mut duplicated = execution.events.clone();
    duplicated[1] = duplicated[0];
    assert_eq!(
        check(&duplicated, &execution.receipt),
        Err(Rejection::Stream)
    );
    let shortened = truncated_verified_evidence(execution);
    assert_eq!(check(&shortened, &execution.receipt), Err(Rejection::Shape));
    assert_eq!(
        validate_verified_motion_evidence(
            &execution.events,
            kinetra_core::InvocationId::from_u128(999),
            execution.execution_id,
            target,
            &execution.receipt
        ),
        Err(Rejection::Semantic)
    );
    let changed =
        changed_verified_evidence(execution, ExecutionEventKind::WatchdogHeartbeat, |event| {
            let Some(wire::execution_event::Payload::WatchdogHeartbeat(value)) =
                event.payload.as_mut()
            else {
                panic!("heartbeat");
            };
            value.session_id = 999u128.to_be_bytes().to_vec();
        });
    assert_eq!(
        check(&changed, &execution.receipt),
        Err(Rejection::Watchdog)
    );
    let changed =
        changed_verified_evidence(execution, ExecutionEventKind::AuthorityAllowed, |event| {
            let Some(wire::execution_event::Payload::AuthorityAllowed(value)) =
                event.payload.as_mut()
            else {
                panic!("authority");
            };
            value.evaluation.as_mut().expect("evaluation").principal_id =
                999u128.to_be_bytes().to_vec();
        });
    assert_eq!(
        check(&changed, &execution.receipt),
        Err(Rejection::Admission)
    );
    let changed =
        changed_verified_evidence(execution, ExecutionEventKind::PolicyProduced, |event| {
            let Some(wire::execution_event::Payload::PolicyProduced(value)) =
                event.payload.as_mut()
            else {
                panic!("policy");
            };
            value.action_id = 999u128.to_be_bytes().to_vec();
        });
    assert_eq!(
        check(&changed, &execution.receipt),
        Err(Rejection::ControlCycle { index: 0 })
    );
    let mut receipt = kinetra_protocol::encode_verified_motion_receipt(&execution.receipt);
    receipt
        .verified_at
        .as_mut()
        .expect("verification time")
        .nanos += 1;
    receipt.recorded_at.as_mut().expect("receipt time").nanos += 1;
    let receipt = kinetra_protocol::decode_verified_motion_receipt(receipt)
        .expect("independently valid later receipt");
    assert_eq!(
        check(&execution.events, &receipt),
        Err(Rejection::Completion)
    );
    let error = InvocationError::VerifiedEvidenceRejected(Rejection::Watchdog);
    assert!(std::error::Error::source(&error).is_some());
    assert!(error.to_string().contains("Watchdog"));
}

fn truncated_verified_evidence(
    execution: &kinetra_platform::process::SupervisedExecutionReceipt,
) -> Vec<kinetra_platform::process::RetainedExecutionEvent> {
    execution
        .events
        .iter()
        .skip(1)
        .enumerate()
        .map(
            |(i, retained)| kinetra_platform::process::RetainedExecutionEvent {
                event: kinetra_core::ExecutionEvent::new(
                    retained.event.event_id(),
                    retained.event.episode_id(),
                    retained.event.execution_id(),
                    kinetra_core::EventSequence::new(i as u64),
                    retained.event.recorded_at(),
                    retained.event.payload(),
                )
                .expect("typed truncated prefix"),
            },
        )
        .collect()
}
fn changed_verified_evidence(
    execution: &kinetra_platform::process::SupervisedExecutionReceipt,
    kind: ExecutionEventKind,
    mutate: fn(&mut wire::ExecutionEvent),
) -> Vec<kinetra_platform::process::RetainedExecutionEvent> {
    let mut events = execution.events.clone();
    let event = events
        .iter_mut()
        .find(|event| event.event.kind() == kind)
        .expect("actual evidence kind");
    let mut encoded = kinetra_protocol::encode_execution_event(&event.event).expect("encode");
    mutate(&mut encoded);
    event.event = decode_execution_event(encoded).expect("independently typed changed evidence");
    events
}
