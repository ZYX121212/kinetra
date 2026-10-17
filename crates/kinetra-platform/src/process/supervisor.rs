use std::{
    fs::{self, DirBuilder},
    io::{self, Read},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    panic::{self, AssertUnwindSafe},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use kinetra_core::{
    ClockId, CorrelationId, GripperIntent, PlanarPose, RuntimeGenerationId, SessionId,
};
use kinetra_protocol::{
    CapabilityDigest, CapabilityManifestSnapshot, FrameIoError, FrameReader, FrameWriter,
    MessageKind, decode_discovery_snapshot, wire,
};

mod invocation;
mod world;

use invocation::{CompletedInvocation, InvocationResolution, parent_invoke, parent_invoke_gripper};

use super::evidence::{MonitorOutcome, MonitorProgress, classify_status};
use super::reader::ParentReader;
use super::reaper::{ensure_reaped, retain_until_reaped, terminate_and_reap};
use super::session::{CancellationSignal, InvocationSlot, MonitorCommand};
use super::validation::ParentInbound;
use super::{
    CapabilitySnapshot, CleanupDiagnostics, CleanupStatus, DiagnosticMode, ExitClass,
    FreshProcessIdentity, IdentitySource, InvocationError, ProcessConfig, RetainedExecutionEvent,
    SocketPath, SpawnError, WorkerArguments, WorkerLossReceipt, WorkerSession,
};

const ACCEPT_POLL: Duration = Duration::from_millis(2);
const MONITOR_POLL: Duration = Duration::from_millis(5);
const INVOCATION_POLL: Duration = Duration::from_millis(1);
const CHILD_EXIT_OBSERVATION_GRACE: Duration = Duration::from_millis(50);
const INVOCATION_ACCEPT_TIMEOUT: Duration = Duration::from_secs(1);

/// Stateless parent-side factory for exactly one supervised worker generation.
#[derive(Debug, Default)]
pub struct Supervisor;

impl Supervisor {
    /// Validates, spawns, handshakes, and discovers one worker generation.
    ///
    /// # Errors
    ///
    /// Returns only after the child has completed the exact V1 handshake and
    /// capability-discovery barrier, or after a failed child has been
    /// terminated and reaped.
    pub fn spawn(
        config: ProcessConfig,
        identities: &mut impl IdentitySource,
    ) -> Result<WorkerSession, SpawnError> {
        Self::spawn_with_arguments(config, &WorkerArguments::default(), identities)
    }

    /// Starts a worker with bounded explicit bootstrap arguments.
    ///
    /// Session identifiers remain supervisor-owned. The expected manifest and
    /// discovery digest are still checked exactly; arguments do not weaken that
    /// barrier or make a model available to an actuator.
    ///
    /// # Errors
    /// Uses the same validated, terminated-and-reaped failure contract as
    /// [`Self::spawn`], including a bounded handshake/discovery timeout.
    pub fn spawn_with_arguments(
        config: ProcessConfig,
        arguments: &WorkerArguments,
        identities: &mut impl IdentitySource,
    ) -> Result<WorkerSession, SpawnError> {
        Self::spawn_configured(config, arguments, None, identities)
    }

    /// Spawns the explicit finite visual simulation role and independently checks
    /// durable World/calibration preparation before exposing the session. Only
    /// the launch-selected entity/public World mode is enabled; model ownership remains in the child.
    /// # Errors
    /// All failed children are terminated and reaped. Original archive files are
    /// preserved. The pinned manifest/digest barrier is unchanged.
    pub fn spawn_visual(
        config: ProcessConfig,
        launch: &super::VisualSimulationLaunch,
        identities: &mut impl IdentitySource,
    ) -> Result<WorkerSession, SpawnError> {
        Self::spawn_configured(
            config,
            &WorkerArguments::default(),
            Some(launch),
            identities,
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "all startup ownership and cleanup branches remain explicit"
    )]
    fn spawn_configured(
        config: ProcessConfig,
        arguments: &WorkerArguments,
        visual: Option<&super::VisualSimulationLaunch>,
        identities: &mut impl IdentitySource,
    ) -> Result<WorkerSession, SpawnError> {
        let config = config.validate()?;
        let identity = FreshProcessIdentity::sample(config.runtime_id, identities)?;
        if let Some(launch) = visual {
            launch.validate_scope(&config, identity.generation_id)?;
        }
        let mut endpoint = PrivateEndpoint::create(&config, identity.generation_id)?;
        let mut command = isolated_command(&config, &endpoint.socket, identity.generation_id);
        if let Some(launch) = visual {
            command = isolated_base_command(&config);
            launch.configure(
                &mut command,
                endpoint.socket.as_path(),
                identity.generation_id,
            );
        } else {
            command.args(arguments.values());
        }
        let mut child = command
            .spawn()
            .map_err(|error| endpoint.finish_failure(SpawnError::Spawn(error)))?;
        let diagnostics = match DiagnosticDrains::start(&mut child, config.diagnostics) {
            Ok(diagnostics) => diagnostics,
            Err(error) => {
                ensure_reaped(&mut child);
                return Err(endpoint.finish_failure(error));
            }
        };

        let handshake = parent_handshake(&config, &endpoint.listener, &mut child, identity);
        let ParentHandshake {
            mut stream,
            mut reader,
            mut writer,
            worker_control_clock_id,
            worker_simulation_clock_id,
            worker_session_id,
            capabilities,
            capability_manifest,
        } = match handshake {
            Ok(value) => value,
            Err(error) => {
                ensure_reaped(&mut child);
                let _ = diagnostics.join();
                return Err(endpoint.finish_failure(error));
            }
        };
        endpoint.unlink_socket();
        let mut prepared_visual = match visual
            .map(|launch| launch.prepare(worker_control_clock_id, identity.generation_id))
            .transpose()
        {
            Ok(value) => value,
            Err(error) => {
                ensure_reaped(&mut child);
                let _ = diagnostics.join();
                return Err(endpoint.finish_failure(error));
            }
        };

        if let (Some(launch), Some(prepared)) = (visual, prepared_visual.as_mut()) {
            if let Err(error) = launch.commission_agent(
                prepared,
                &mut stream,
                &mut reader,
                &mut writer,
                worker_session_id,
                worker_control_clock_id,
                &capability_manifest,
            ) {
                ensure_reaped(&mut child);
                let _ = diagnostics.join();
                return Err(endpoint.finish_failure(error));
            }
        }
        let visual_agent = prepared_visual.as_ref().and_then(|v| v.agent.clone());

        let reader_stream = match stream.try_clone() {
            Ok(stream) => stream,
            Err(error) => {
                ensure_reaped(&mut child);
                let _ = diagnostics.join();
                return Err(endpoint.finish_failure(SpawnError::Accept(error)));
            }
        };
        let mut inbound = match ParentReader::start(reader_stream, reader) {
            Ok(inbound) => inbound,
            Err(error) => {
                ensure_reaped(&mut child);
                let _ = diagnostics.join();
                return Err(endpoint.finish_failure(error));
            }
        };

        // One queued invocation plus one concurrent shutdown request. The
        // monitor remains the sole socket writer and consumes both boundedly.
        let (commands, receiver) = mpsc::sync_channel(2);
        let (reports, report_receiver) = mpsc::sync_channel(1);
        let invocation_slot = Arc::new(InvocationSlot::new());
        let runtime_id = identity.runtime_id;
        let generation_id = identity.generation_id;
        let parent_clock_id = identity.parent_clock_id;
        let shutdown_timeout = config.shutdown_timeout;
        let (handoff, monitor_input) = mpsc::sync_channel(1);
        let monitor = match thread::Builder::new()
            .name("kinetra-worker-monitor".into())
            .spawn(move || monitor_input.recv().ok().map(monitor_guard))
        {
            Ok(monitor) => monitor,
            Err(error) => {
                ensure_reaped(&mut child);
                let _ = inbound.stop(&stream);
                diagnostics.join();
                return Err(endpoint.finish_failure(SpawnError::MonitorThread(error)));
            }
        };
        let bundle = MonitorBundle {
            child,
            stream,
            inbound,
            writer,
            commands: receiver,
            reports,
            diagnostics,
            endpoint,
            identity,
            worker_control_clock_id,
            worker_simulation_clock_id,
            worker_session_id,
            shutdown_timeout,
            visual: prepared_visual,
            invocation_slot: Arc::clone(&invocation_slot),
            #[cfg(test)]
            shutdown_poll_signal: None,
        };
        if let Err(error) = handoff.send(bundle) {
            let mut bundle = error.0;
            ensure_reaped(&mut bundle.child);
            let _ = bundle.inbound.stop(&bundle.stream);
            let _ = bundle.diagnostics.join();
            let failure = bundle.endpoint.finish_failure(SpawnError::MonitorPanicked);
            let _ = monitor.join();
            return Err(failure);
        }

        Ok(WorkerSession {
            runtime_id,
            generation_id,
            parent_clock_id,
            worker_control_clock_id,
            capabilities,
            capability_manifest: Some(capability_manifest),
            commands: Some(commands),
            reports: std::sync::Mutex::new(report_receiver),
            monitor: Some(monitor),
            operation_timeout: config.handshake_timeout,
            visual: visual.is_some(),
            visual_agent,
            invocation_slot,
        })
    }
}

#[derive(Debug)]
struct PrivateEndpoint {
    directory: std::path::PathBuf,
    socket: SocketPath,
    listener: UnixListener,
    cleanup: CleanupDiagnostics,
}

impl PrivateEndpoint {
    fn create(config: &ProcessConfig, generation: RuntimeGenerationId) -> Result<Self, SpawnError> {
        let directory = config
            .runtime_root
            .join(format!("ktr-{:032x}", generation.as_u128()));
        let mut builder = DirBuilder::new();
        builder.mode(0o700);
        builder
            .create(&directory)
            .map_err(SpawnError::RuntimeDirectory)?;
        let socket = match SocketPath::new(directory.join("w.sock")) {
            Ok(socket) => socket,
            Err(error) => {
                let diagnostics = cleanup_endpoint_paths(&directory, None);
                return Err(wrap_cleanup_failure(SpawnError::Config(error), diagnostics));
            }
        };
        let listener = match UnixListener::bind(socket.as_path()) {
            Ok(listener) => listener,
            Err(error) => {
                let diagnostics = cleanup_endpoint_paths(&directory, Some(socket.as_path()));
                return Err(wrap_cleanup_failure(SpawnError::Bind(error), diagnostics));
            }
        };
        if let Err(error) = fs::set_permissions(socket.as_path(), fs::Permissions::from_mode(0o600))
        {
            let diagnostics = cleanup_endpoint_paths(&directory, Some(socket.as_path()));
            return Err(wrap_cleanup_failure(
                SpawnError::SocketPermissions(error),
                diagnostics,
            ));
        }
        if let Err(error) = listener.set_nonblocking(true) {
            let diagnostics = cleanup_endpoint_paths(&directory, Some(socket.as_path()));
            return Err(wrap_cleanup_failure(SpawnError::Bind(error), diagnostics));
        }
        Ok(Self {
            directory,
            socket,
            listener,
            cleanup: CleanupDiagnostics::default(),
        })
    }

    fn unlink_socket(&mut self) {
        if let Err(error) = fs::remove_file(self.socket.as_path()) {
            if error.kind() != io::ErrorKind::NotFound {
                self.cleanup.socket_remove_failed = true;
            }
        }
    }

    fn cleanup(&mut self) -> CleanupDiagnostics {
        let observed = cleanup_endpoint_paths(&self.directory, Some(self.socket.as_path()));
        self.cleanup.socket_remove_failed |= observed.socket_remove_failed;
        self.cleanup.runtime_directory_remove_failed |= observed.runtime_directory_remove_failed;
        self.cleanup
    }

    fn finish_failure(&mut self, primary: SpawnError) -> SpawnError {
        let diagnostics = self.cleanup();
        wrap_cleanup_failure(primary, diagnostics)
    }
}

fn cleanup_endpoint_paths(
    directory: &std::path::Path,
    socket: Option<&std::path::Path>,
) -> CleanupDiagnostics {
    let socket_remove_failed = socket.is_some_and(|path| {
        fs::remove_file(path).is_err_and(|error| error.kind() != io::ErrorKind::NotFound)
    });
    let runtime_directory_remove_failed =
        fs::remove_dir(directory).is_err_and(|error| error.kind() != io::ErrorKind::NotFound);
    CleanupDiagnostics {
        socket_remove_failed,
        runtime_directory_remove_failed,
    }
}

fn wrap_cleanup_failure(primary: SpawnError, diagnostics: CleanupDiagnostics) -> SpawnError {
    if diagnostics == CleanupDiagnostics::default() {
        primary
    } else {
        SpawnError::Cleanup {
            primary: Box::new(primary),
            diagnostics,
        }
    }
}

fn isolated_command(
    config: &ProcessConfig,
    socket: &SocketPath,
    generation: RuntimeGenerationId,
) -> Command {
    let mut command = isolated_base_command(config);
    command
        .arg("--socket")
        .arg(socket.as_path())
        .arg("--runtime-id")
        .arg(format!("{:032x}", config.runtime_id.as_u128()))
        .arg("--generation-id")
        .arg(format!("{:032x}", generation.as_u128()));
    command
}
fn isolated_base_command(config: &ProcessConfig) -> Command {
    let mut command = Command::new(&config.executable);
    command
        .env_clear()
        .current_dir(&config.working_directory)
        .stdin(Stdio::null());
    match config.diagnostics {
        DiagnosticMode::Null => {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
        DiagnosticMode::Bounded { .. } => {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
        }
    }
    command
}

struct ParentHandshake {
    stream: UnixStream,
    reader: FrameReader,
    writer: FrameWriter,
    worker_control_clock_id: ClockId,
    worker_simulation_clock_id: ClockId,
    worker_session_id: SessionId,
    capabilities: CapabilitySnapshot,
    capability_manifest: CapabilityManifestSnapshot,
}

struct AcceptedWorker {
    control_clock_id: ClockId,
    simulation_clock_id: ClockId,
    session_id: SessionId,
    capability_digest: CapabilityDigest,
}

fn discovery_correlation() -> CorrelationId {
    CorrelationId::new(u128::MAX).expect("maximum correlation is non-zero")
}

fn parent_handshake(
    config: &ProcessConfig,
    listener: &UnixListener,
    child: &mut Child,
    identity: FreshProcessIdentity,
) -> Result<ParentHandshake, SpawnError> {
    let deadline = Instant::now() + config.handshake_timeout;
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if let Some(status) = child.try_wait().map_err(SpawnError::Wait)? {
                    return Err(SpawnError::EarlyExit(status));
                }
                if Instant::now() >= deadline {
                    return Err(SpawnError::HandshakeTimeout);
                }
                thread::sleep(ACCEPT_POLL);
            }
            Err(error) => return Err(SpawnError::Accept(error)),
        }
    };
    stream.set_nonblocking(false).map_err(SpawnError::Accept)?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(SpawnError::HandshakeTimeout);
    }
    stream
        .set_read_timeout(Some(remaining))
        .map_err(SpawnError::Accept)?;
    stream
        .set_write_timeout(Some(remaining))
        .map_err(SpawnError::Accept)?;
    let correlation = CorrelationId::new(1).expect("one is non-zero");
    let mut writer = FrameWriter::new(identity.runtime_id, identity.generation_id);
    writer
        .write(
            &mut stream,
            MessageKind::Hello,
            correlation,
            &wire::Hello {
                challenge: identity.challenge.to_vec(),
                role: config.manifest.role().into(),
                configuration_digest: config.manifest.digest().to_vec(),
            },
        )
        .map_err(map_handshake_frame_error)?;
    let mut reader = FrameReader::new(identity.runtime_id, identity.generation_id);
    let accepted = reader
        .read::<wire::HelloAccepted>(&mut stream, MessageKind::HelloAccepted)
        .map_err(map_handshake_frame_error)?;
    let accepted = validate_accepted_worker(
        config,
        identity,
        correlation,
        accepted.header.correlation_id(),
        &accepted.body,
    )?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(SpawnError::HandshakeTimeout);
    }
    stream
        .set_read_timeout(Some(remaining))
        .map_err(SpawnError::Accept)?;
    stream
        .set_write_timeout(Some(remaining))
        .map_err(SpawnError::Accept)?;
    let discovery_correlation = discovery_correlation();
    writer
        .write(
            &mut stream,
            MessageKind::DiscoveryRequest,
            discovery_correlation,
            &wire::DiscoveryRequest {},
        )
        .map_err(map_handshake_frame_error)?;
    let discovered = reader
        .read::<wire::DiscoverySnapshot>(&mut stream, MessageKind::DiscoverySnapshot)
        .map_err(map_handshake_frame_error)?;
    if discovered.header.correlation_id() != discovery_correlation {
        return Err(SpawnError::HandshakeMismatch);
    }
    let discovered_snapshot =
        decode_discovery_snapshot(&discovered.body).map_err(|_| SpawnError::HandshakeMismatch)?;
    if discovered_snapshot.digest() != accepted.capability_digest {
        return Err(SpawnError::HandshakeMismatch);
    }
    stream.set_read_timeout(None).map_err(SpawnError::Accept)?;
    stream
        .set_write_timeout(Some(MONITOR_POLL))
        .map_err(SpawnError::Accept)?;
    Ok(ParentHandshake {
        stream,
        reader,
        writer,
        worker_control_clock_id: accepted.control_clock_id,
        worker_simulation_clock_id: accepted.simulation_clock_id,
        worker_session_id: accepted.session_id,
        capabilities: CapabilitySnapshot::from_digest(accepted.capability_digest),
        capability_manifest: discovered_snapshot,
    })
}

fn validate_accepted_worker(
    config: &ProcessConfig,
    identity: FreshProcessIdentity,
    expected_correlation: CorrelationId,
    actual_correlation: CorrelationId,
    accepted: &wire::HelloAccepted,
) -> Result<AcceptedWorker, SpawnError> {
    if actual_correlation != expected_correlation
        || accepted.challenge.as_slice() != identity.challenge
        || accepted.role != config.manifest.role()
        || accepted.build != config.manifest.build()
        || accepted.invocation_budget != u32::from(config.manifest.invocation_budget())
        || accepted.event_capacity != u32::from(config.manifest.event_capacity())
        || accepted.capability_digest.len() != 32
        || accepted.session_id.len() != 16
        || accepted.clock_ids.len() != 2
        || accepted.clock_ids[0].len() != 16
        || accepted.clock_ids[1].len() != 16
    {
        return Err(SpawnError::HandshakeMismatch);
    }
    let control_clock_bytes: [u8; 16] = accepted.clock_ids[0]
        .as_slice()
        .try_into()
        .map_err(|_| SpawnError::HandshakeMismatch)?;
    let control_clock_id = ClockId::new(u128::from_be_bytes(control_clock_bytes))
        .ok_or(SpawnError::HandshakeMismatch)?;
    let simulation_clock_bytes: [u8; 16] = accepted.clock_ids[1]
        .as_slice()
        .try_into()
        .map_err(|_| SpawnError::HandshakeMismatch)?;
    let simulation_clock_id = ClockId::new(u128::from_be_bytes(simulation_clock_bytes))
        .ok_or(SpawnError::HandshakeMismatch)?;
    if control_clock_id == simulation_clock_id {
        return Err(SpawnError::HandshakeMismatch);
    }
    let session_bytes: [u8; 16] = accepted
        .session_id
        .as_slice()
        .try_into()
        .map_err(|_| SpawnError::HandshakeMismatch)?;
    let session = u128::from_be_bytes(session_bytes);
    if session == 0 {
        return Err(SpawnError::HandshakeMismatch);
    }
    let capability_digest = CapabilityDigest::from_bytes(
        accepted
            .capability_digest
            .as_slice()
            .try_into()
            .map_err(|_| SpawnError::HandshakeMismatch)?,
    );
    if capability_digest != config.expected_capability_digest {
        return Err(SpawnError::HandshakeMismatch);
    }
    Ok(AcceptedWorker {
        control_clock_id,
        simulation_clock_id,
        session_id: SessionId::from_u128(session),
        capability_digest,
    })
}

pub(super) fn map_handshake_frame_error(error: FrameIoError) -> SpawnError {
    match error {
        FrameIoError::Io(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            SpawnError::HandshakeTimeout
        }
        error => SpawnError::Protocol(error),
    }
}

struct MonitorBundle {
    child: Child,
    stream: UnixStream,
    inbound: ParentReader,
    writer: FrameWriter,
    commands: Receiver<MonitorCommand>,
    reports: SyncSender<WorkerLossReceipt>,
    diagnostics: DiagnosticDrains,
    endpoint: PrivateEndpoint,
    identity: FreshProcessIdentity,
    worker_control_clock_id: ClockId,
    worker_simulation_clock_id: ClockId,
    worker_session_id: SessionId,
    shutdown_timeout: Duration,
    visual: Option<super::visual::PreparedVisualLaunch>,
    invocation_slot: Arc<InvocationSlot>,
    #[cfg(test)]
    shutdown_poll_signal: Option<SyncSender<()>>,
}

fn monitor_guard(mut bundle: MonitorBundle) -> WorkerLossReceipt {
    let origin = Instant::now();
    let result = panic::catch_unwind(AssertUnwindSafe(|| monitor_inner(&mut bundle)));
    let mut outcome = result.unwrap_or_else(|_| {
        let status = terminate_and_reap(&mut bundle.child);
        let exit_class = if status.is_some() {
            ExitClass::ForcedTermination
        } else {
            ExitClass::SupervisionIndeterminate
        };
        MonitorProgress::initial().outcome(exit_class, status)
    });
    bundle.invocation_slot.exhaust();
    if outcome.exit_class == ExitClass::SupervisionIndeterminate && outcome.status.is_none() {
        let interim = make_worker_loss_receipt(&bundle, origin, &outcome, 0, 0);
        let _ = bundle.reports.try_send(interim);
        outcome.status = Some(retain_until_reaped(&mut bundle.child));
    }
    if !bundle.inbound.stop(&bundle.stream) && outcome.exit_class == ExitClass::Clean {
        outcome.exit_class = ExitClass::ProtocolFailure;
    }
    let mut receipt = make_worker_loss_receipt(&bundle, origin, &outcome, 0, 0);
    let (stdout, stderr) = bundle.diagnostics.join();
    receipt.cleanup = CleanupStatus::Complete(bundle.endpoint.cleanup());
    receipt.stdout_truncated = stdout.truncated;
    receipt.stderr_truncated = stderr.truncated;
    receipt.stdout_tail = stdout.tail;
    receipt.stderr_tail = stderr.tail;
    receipt.stdout_read_error = stdout.read_error;
    receipt.stderr_read_error = stderr.read_error;
    receipt.diagnostic_counts_complete = stdout.read_error.is_none() && stderr.read_error.is_none();
    receipt
}

fn make_worker_loss_receipt(
    bundle: &MonitorBundle,
    origin: Instant,
    outcome: &MonitorOutcome,
    stdout_truncated: u64,
    stderr_truncated: u64,
) -> WorkerLossReceipt {
    WorkerLossReceipt {
        runtime_id: bundle.identity.runtime_id,
        generation_id: bundle.identity.generation_id,
        parent_clock_id: bundle.identity.parent_clock_id,
        observed_at_nanos: u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX),
        exit_class: outcome.exit_class,
        last_inbound_sequence: Some(outcome.progress.inbound),
        last_outbound_sequence: Some(outcome.progress.outbound),
        last_correlation_id: Some(outcome.progress.last_correlation),
        active_execution_id: outcome.progress.active,
        last_event_sequence: outcome.progress.last_event,
        last_acknowledged_event_sequence: outcome.progress.last_ack,
        retained_events: outcome.progress.retained_events.clone(),
        last_worker_heartbeat_cycles: outcome.progress.last_worker_heartbeat_cycles,
        event_stream_complete: outcome.progress.complete,
        reaped: outcome.status.is_some(),
        stdout_truncated,
        stderr_truncated,
        stdout_tail: Vec::new(),
        stderr_tail: Vec::new(),
        stdout_read_error: None,
        stderr_read_error: None,
        diagnostic_counts_complete: false,
        cleanup: CleanupStatus::Pending,
    }
}

impl MonitorProgress {
    fn initial() -> Self {
        Self {
            outbound: 2,
            inbound: 2,
            active: None,
            last_event: None,
            last_ack: None,
            retained_events: Vec::with_capacity(64),
            last_worker_heartbeat_cycles: None,
            complete: false,
            last_correlation: discovery_correlation(),
        }
    }

    fn retained(&mut self, completed: &CompletedInvocation) {
        self.active = Some(completed.outcome.execution_id());
        self.last_event = completed
            .outcome
            .events()
            .last()
            .map(|event| event.event.sequence().get());
        self.last_ack = self.last_event;
        self.retained_events.clear();
        self.retained_events
            .extend_from_slice(completed.outcome.events());
        self.complete = completed.outcome.stream_complete();
    }

    fn record_inbound(&mut self) -> Result<(), InvocationError> {
        self.inbound = self
            .inbound
            .checked_add(1)
            .ok_or(InvocationError::InvalidEvidence)?;
        Ok(())
    }

    fn record_outbound(&mut self) -> Result<(), InvocationError> {
        self.outbound = self
            .outbound
            .checked_add(1)
            .ok_or(InvocationError::InvalidEvidence)?;
        Ok(())
    }

    fn retain_acknowledged(&mut self, retained: &[RetainedExecutionEvent], final_sequence: u64) {
        self.retained_events.clear();
        self.retained_events.extend_from_slice(retained);
        self.last_ack = Some(final_sequence);
    }

    fn outcome(self, exit_class: ExitClass, status: Option<ExitStatus>) -> MonitorOutcome {
        MonitorOutcome {
            exit_class,
            status,
            progress: self,
        }
    }
}

fn monitor_inner(bundle: &mut MonitorBundle) -> MonitorOutcome {
    let mut progress = MonitorProgress::initial();
    if bundle.visual.as_ref().is_some_and(|v| v.agent.is_some()) {
        progress.inbound = 5;
        progress.outbound = 4;
    }
    loop {
        match bundle.child.try_wait() {
            Ok(Some(status)) => return progress.outcome(classify_status(status), Some(status)),
            Ok(None) => {}
            Err(_) => return progress.outcome(ExitClass::SupervisionIndeterminate, None),
        }
        let correlation = CorrelationId::new(2).expect("one invocation follows handshake");
        let (result, reply, visual) = match bundle.commands.recv_timeout(MONITOR_POLL) {
            Ok(MonitorCommand::Invoke {
                target,
                max_duration_nanos,
                cancellation,
                reply,
            }) => {
                let result = invoke_from_monitor(
                    bundle,
                    &mut progress,
                    correlation,
                    &PendingInvocationRequest {
                        target,
                        max_duration_nanos,
                        cancellation,
                    },
                );
                (result, reply, false)
            }
            Ok(MonitorCommand::InvokeAgentWorld {
                request,
                cancellation,
                reply,
                public,
            }) => {
                let result =
                    world::invoke_agent(bundle, &mut progress, &request, &cancellation, &public);
                (result, reply, true)
            }
            Ok(MonitorCommand::InvokeWorld {
                request,
                cancellation,
                reply,
            }) => {
                let result =
                    world::invoke(bundle, &mut progress, correlation, request, &cancellation);
                (result, reply, true)
            }
            Ok(MonitorCommand::InvokeGripper {
                intent,
                max_duration_nanos,
                cancellation,
                reply,
            }) => {
                let result = invoke_from_monitor_gripper(
                    bundle,
                    &mut progress,
                    correlation,
                    intent,
                    max_duration_nanos,
                    &cancellation,
                );
                (result, reply, false)
            }
            Ok(MonitorCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                return shutdown_worker(bundle, progress);
            }
            #[cfg(test)]
            Ok(MonitorCommand::InjectPanic) => panic!("injected monitor panic"),
            #[cfg(test)]
            Ok(MonitorCommand::InjectIndeterminate) => {
                return progress.outcome(ExitClass::SupervisionIndeterminate, None);
            }
            Err(RecvTimeoutError::Timeout) => continue,
        };
        bundle.invocation_slot.exhaust();
        return finish_invocation(bundle, progress, correlation, result, &reply, visual);
    }
}

fn finish_invocation(
    bundle: &mut MonitorBundle,
    mut progress: MonitorProgress,
    correlation: CorrelationId,
    result: Result<InvocationResolution, InvocationError>,
    reply: &SyncSender<Result<super::SupervisedInvocationOutcome, InvocationError>>,
    visual: bool,
) -> MonitorOutcome {
    match result {
        Ok(InvocationResolution::Completed {
            completed,
            shutdown_correlation,
        }) => {
            progress.retained(&completed);
            let _ = reply.try_send(Ok(completed.outcome));
            let (drain_correlation, expected_drain) = shutdown_correlation
                .map_or((correlation, ExpectedDrain::Automatic), |shutdown| {
                    (shutdown, ExpectedDrain::Requested)
                });
            await_shutdown_worker(
                bundle,
                progress,
                correlation,
                drain_correlation,
                expected_drain,
                false,
            )
        }
        Ok(InvocationResolution::DrainedBeforeAcceptance {
            shutdown_correlation,
        }) => {
            let _ = reply.try_send(Err(InvocationError::Draining));
            await_shutdown_worker(
                bundle,
                progress,
                correlation,
                shutdown_correlation,
                ExpectedDrain::Requested,
                true,
            )
        }
        Err(error) => {
            let heartbeat_timed_out = matches!(error, InvocationError::WorkerHeartbeatTimeout);
            let peer_closed = matches!(
                &error,
                InvocationError::Protocol(FrameIoError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::BrokenPipe
                    )
            );
            let _ = reply.try_send(Err(error));
            let (exit_class, status) = if heartbeat_timed_out {
                let status = terminate_and_reap(&mut bundle.child);
                let exit_class = if status.is_some() {
                    ExitClass::HeartbeatTimeout
                } else {
                    ExitClass::SupervisionIndeterminate
                };
                (exit_class, status)
            } else {
                classify_invocation_failure(&mut bundle.child, peer_closed || visual)
            };
            let exit_class = if visual && exit_class == ExitClass::Clean {
                ExitClass::ProtocolFailure
            } else {
                exit_class
            };
            progress.outcome(exit_class, status)
        }
    }
}

fn classify_invocation_failure(
    child: &mut Child,
    observe_child_exit: bool,
) -> (ExitClass, Option<ExitStatus>) {
    let deadline = Instant::now() + CHILD_EXIT_OBSERVATION_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (classify_status(status), Some(status)),
            Ok(None) if observe_child_exit && Instant::now() < deadline => {
                thread::sleep(MONITOR_POLL);
            }
            Ok(None) => {
                let status = terminate_and_reap(child);
                let exit_class = if status.is_some() {
                    ExitClass::ProtocolFailure
                } else {
                    ExitClass::SupervisionIndeterminate
                };
                return (exit_class, status);
            }
            Err(_) => return (ExitClass::SupervisionIndeterminate, None),
        }
    }
}

fn invoke_from_monitor(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
    request: &PendingInvocationRequest,
) -> Result<InvocationResolution, InvocationError> {
    if bundle.visual.is_some() {
        return Err(InvocationError::InvalidRequest);
    }
    parent_invoke(
        &mut bundle.stream,
        &bundle.inbound,
        &mut bundle.writer,
        &bundle.commands,
        progress,
        InvocationContext {
            identity: bundle.identity,
            worker_control_clock_id: bundle.worker_control_clock_id,
            worker_simulation_clock_id: bundle.worker_simulation_clock_id,
            worker_session_id: bundle.worker_session_id,
            correlation,
        },
        request,
    )
}

fn invoke_from_monitor_gripper(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
    intent: GripperIntent,
    max_duration_nanos: u64,
    cancellation: &Receiver<CancellationSignal>,
) -> Result<InvocationResolution, InvocationError> {
    if bundle.visual.is_some() {
        return Err(InvocationError::InvalidRequest);
    }
    parent_invoke_gripper(
        &mut bundle.stream,
        &bundle.inbound,
        &mut bundle.writer,
        &bundle.commands,
        progress,
        InvocationContext {
            identity: bundle.identity,
            worker_control_clock_id: bundle.worker_control_clock_id,
            worker_simulation_clock_id: bundle.worker_simulation_clock_id,
            worker_session_id: bundle.worker_session_id,
            correlation,
        },
        intent,
        max_duration_nanos,
        cancellation,
    )
}

struct PendingInvocationRequest {
    target: PlanarPose,
    max_duration_nanos: u64,
    cancellation: Receiver<CancellationSignal>,
}

#[derive(Clone, Copy)]
struct InvocationContext {
    identity: FreshProcessIdentity,
    worker_control_clock_id: ClockId,
    worker_simulation_clock_id: ClockId,
    worker_session_id: SessionId,
    correlation: CorrelationId,
}

fn shutdown_worker(bundle: &mut MonitorBundle, mut progress: MonitorProgress) -> MonitorOutcome {
    let invocation_correlation = progress.last_correlation;
    let shutdown_correlation = CorrelationId::new(if progress.active.is_some() { 3 } else { 2 })
        .expect("shutdown correlation is non-zero");
    if send_shutdown_request(
        &mut bundle.stream,
        &mut bundle.writer,
        &mut progress,
        shutdown_correlation,
    )
    .is_err()
    {
        let status = terminate_and_reap(&mut bundle.child);
        let exit_class = if status.is_some() {
            ExitClass::ProtocolFailure
        } else {
            ExitClass::SupervisionIndeterminate
        };
        return progress.outcome(exit_class, status);
    }
    await_shutdown_worker(
        bundle,
        progress,
        invocation_correlation,
        shutdown_correlation,
        ExpectedDrain::Requested,
        false,
    )
}

#[derive(Clone, Copy)]
enum ExpectedDrain {
    Requested,
    Automatic,
}

impl ExpectedDrain {
    fn matches(self, reason: i32) -> bool {
        let Ok(reason) = wire::DrainReason::try_from(reason) else {
            return false;
        };
        match self {
            Self::Requested => reason == wire::DrainReason::Requested,
            Self::Automatic => matches!(
                reason,
                wire::DrainReason::BudgetExhausted | wire::DrainReason::EvidencePressure
            ),
        }
    }
}

fn await_shutdown_worker(
    bundle: &mut MonitorBundle,
    mut progress: MonitorProgress,
    invocation_correlation: CorrelationId,
    shutdown_correlation: CorrelationId,
    expected_drain: ExpectedDrain,
    mut draining_received: bool,
) -> MonitorOutcome {
    let deadline = Instant::now() + bundle.shutdown_timeout;
    loop {
        if !draining_received {
            match bundle.inbound.receive(MONITOR_POLL) {
                Ok(Some(ParentInbound::WorkerDraining(received)))
                    if received.header.correlation_id() == shutdown_correlation
                        && expected_drain.matches(received.body.reason) =>
                {
                    progress.inbound += 1;
                    draining_received = true;
                }
                Ok(Some(ParentInbound::Heartbeat(received)))
                    if progress.active.is_some()
                        && received.header.correlation_id() == invocation_correlation
                        && progress
                            .last_worker_heartbeat_cycles
                            .is_none_or(|previous| {
                                received.body.completed_control_cycles > previous
                            }) =>
                {
                    progress.inbound += 1;
                    progress.last_worker_heartbeat_cycles =
                        Some(received.body.completed_control_cycles);
                }
                Ok(None) =>
                {
                    #[cfg(test)]
                    if let Some(signal) = bundle.shutdown_poll_signal.take() {
                        let _ = signal.try_send(());
                    }
                }
                Ok(Some(_)) | Err(_) => {
                    let status = terminate_and_reap(&mut bundle.child);
                    let exit_class = if status.is_some() {
                        ExitClass::ProtocolFailure
                    } else {
                        ExitClass::SupervisionIndeterminate
                    };
                    return progress.outcome(exit_class, status);
                }
            }
        }
        match bundle.child.try_wait() {
            // OS exit can precede the bounded reader handing over the final
            // validated frame. Preserve its evidence within the original deadline.
            Ok(Some(_)) if !draining_received && Instant::now() < deadline => {}
            Ok(Some(status)) => {
                let exit_class = if status.success() && !draining_received {
                    ExitClass::ProtocolFailure
                } else {
                    classify_status(status)
                };
                return progress.outcome(exit_class, Some(status));
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(MONITOR_POLL),
            Ok(None) => {
                let status = terminate_and_reap(&mut bundle.child);
                let exit_class = if status.is_some() {
                    ExitClass::ForcedTermination
                } else {
                    ExitClass::SupervisionIndeterminate
                };
                return progress.outcome(exit_class, status);
            }
            Err(_) => return progress.outcome(ExitClass::SupervisionIndeterminate, None),
        }
    }
}

fn send_shutdown_request(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
) -> Result<(), InvocationError> {
    writer.write(
        stream,
        MessageKind::GracefulShutdown,
        correlation,
        &wire::GracefulShutdown {},
    )?;
    progress.record_outbound()?;
    progress.last_correlation = correlation;
    Ok(())
}

struct DiagnosticDrains {
    stdout: Option<JoinHandle<DiagnosticDrainResult>>,
    stderr: Option<JoinHandle<DiagnosticDrainResult>>,
}

impl DiagnosticDrains {
    fn start(child: &mut Child, mode: DiagnosticMode) -> Result<Self, SpawnError> {
        let mut stdout_thread = None;
        let mut stderr_thread = None;
        if let DiagnosticMode::Bounded { bytes_per_stream } = mode {
            if let Some(stdout) = child.stdout.take() {
                stdout_thread = Some(spawn_drain(
                    "kinetra-stdout-drain",
                    stdout,
                    bytes_per_stream,
                )?);
            }
            if let Some(stderr) = child.stderr.take() {
                stderr_thread = match spawn_drain("kinetra-stderr-drain", stderr, bytes_per_stream)
                {
                    Ok(thread) => Some(thread),
                    Err(error) => {
                        ensure_reaped(child);
                        if let Some(thread) = stdout_thread {
                            let _ = thread.join();
                        }
                        return Err(error);
                    }
                };
            }
        }
        Ok(Self {
            stdout: stdout_thread,
            stderr: stderr_thread,
        })
    }
    fn join(self) -> (DiagnosticDrainResult, DiagnosticDrainResult) {
        let collect = |thread: Option<JoinHandle<DiagnosticDrainResult>>| {
            thread.map_or_else(DiagnosticDrainResult::default, |thread| {
                thread.join().unwrap_or_else(|_| DiagnosticDrainResult {
                    tail: Vec::new(),
                    truncated: u64::MAX,
                    read_error: Some(io::ErrorKind::Other),
                })
            })
        };
        (collect(self.stdout), collect(self.stderr))
    }
}

#[derive(Debug, Default)]
struct DiagnosticDrainResult {
    tail: Vec<u8>,
    truncated: u64,
    read_error: Option<io::ErrorKind>,
}

fn spawn_drain(
    name: &str,
    mut source: impl Read + Send + 'static,
    capacity: usize,
) -> Result<JoinHandle<DiagnosticDrainResult>, SpawnError> {
    // Development diagnostics never allocate from an untrusted/huge requested cap.
    let capacity = capacity.min(64 * 1024);
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let mut tail = std::collections::VecDeque::with_capacity(capacity);
            let mut truncated = 0_u64;
            let mut buffer = [0_u8; 1024];
            let read_error = loop {
                let count = match source.read(&mut buffer) {
                    Ok(0) => break None,
                    Ok(count) => count,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => break Some(error.kind()),
                };
                for byte in &buffer[..count] {
                    if tail.len() == capacity {
                        truncated = truncated.saturating_add(1);
                        if capacity == 0 {
                            continue;
                        }
                        tail.pop_front();
                    }
                    tail.push_back(*byte);
                }
            };
            DiagnosticDrainResult {
                tail: tail.into(),
                truncated,
                read_error,
            }
        })
        .map_err(SpawnError::MonitorThread)
}

#[cfg(test)]
mod monitor_tests;
