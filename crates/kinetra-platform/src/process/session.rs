use std::{
    error::Error,
    fmt, io,
    process::ExitStatus,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::JoinHandle,
    time::Duration,
};

use kinetra_core::{ClockId, GripperIntent, PlanarPose, RuntimeGenerationId, RuntimeId};
use kinetra_protocol::{CapabilityDigest, CapabilityManifestSnapshot, FrameIoError};

use super::{
    CleanupDiagnostics, IdentityError, ProcessConfigError, SupervisedExecutionReceipt,
    SupervisedGripperExecutionReceipt, SupervisedInvocationOutcome, SupervisedTerminationReceipt,
    WorkerLossReceipt,
};

const MONITOR_REPORT_POLL: Duration = Duration::from_millis(5);

#[path = "session_agent.rs"]
mod agent;
pub use agent::{PendingAgentWorld, SupervisedAgentWorldOutcome};

pub(super) enum MonitorCommand {
    InvokeAgentWorld {
        request: Box<kinetra_protocol::AgentInvocationRequest>,
        cancellation: Receiver<CancellationSignal>,
        reply: SyncSender<Result<SupervisedInvocationOutcome, InvocationError>>,
        public: SyncSender<(
            kinetra_protocol::AgentInvocationAccepted,
            kinetra_protocol::AgentInvocationReceipt,
        )>,
    },
    Invoke {
        target: PlanarPose,
        max_duration_nanos: u64,
        cancellation: Receiver<CancellationSignal>,
        reply: SyncSender<Result<SupervisedInvocationOutcome, InvocationError>>,
    },
    InvokeGripper {
        intent: GripperIntent,
        max_duration_nanos: u64,
        cancellation: Receiver<CancellationSignal>,
        reply: SyncSender<Result<SupervisedInvocationOutcome, InvocationError>>,
    },
    InvokeWorld {
        request: kinetra_protocol::WorldMoveToInvocationRequest,
        cancellation: Receiver<CancellationSignal>,
        reply: SyncSender<Result<SupervisedInvocationOutcome, InvocationError>>,
    },
    Shutdown,
    #[cfg(test)]
    InjectPanic,
    #[cfg(test)]
    InjectIndeterminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum InvocationSlotState {
    Available = 0,
    Pending = 1,
    Exhausted = 2,
}

/// Shared state for the generation's single invocation slot.
pub(super) struct InvocationSlot {
    state: AtomicU8,
}

impl InvocationSlot {
    pub(super) const fn new() -> Self {
        Self {
            state: AtomicU8::new(InvocationSlotState::Available as u8),
        }
    }

    fn claim(&self) -> Result<(), InvocationError> {
        match self.state.compare_exchange(
            InvocationSlotState::Available as u8,
            InvocationSlotState::Pending as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => Ok(()),
            Err(value) if value == InvocationSlotState::Pending as u8 => Err(InvocationError::Busy),
            Err(_) => Err(InvocationError::BudgetExhausted),
        }
    }

    fn release_unqueued(&self) {
        let _ = self.state.compare_exchange(
            InvocationSlotState::Pending as u8,
            InvocationSlotState::Available as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    pub(super) fn exhaust(&self) {
        self.state
            .store(InvocationSlotState::Exhausted as u8, Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CancellationSignal {
    CallerRequested,
}

/// Immutable parent-expected capability identity proven during generation readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapabilitySnapshot {
    digest: CapabilityDigest,
}

impl CapabilitySnapshot {
    pub(super) const fn from_digest(digest: CapabilityDigest) -> Self {
        Self { digest }
    }

    /// Returns the exact parent-expected and worker-proven capability digest.
    #[must_use]
    pub const fn digest(self) -> CapabilityDigest {
        self.digest
    }
}

/// One pending supervised move whose result can be awaited outside control paths.
pub struct PendingMove {
    cancellation: MoveCancellationHandle,
    response: Receiver<Result<SupervisedInvocationOutcome, InvocationError>>,
    timeout: Duration,
}

/// One finite entity-only World call, with no device or model access.
pub struct PendingWorld(PendingMove);
impl PendingWorld {
    /// Returns the bounded World motion cancellation handle. Queue acceptance
    /// does not confirm application or physical stopping.
    #[must_use]
    pub fn cancellation_handle(&self) -> MoveCancellationHandle {
        self.0.cancellation_handle()
    }
    /// Waits outside control for independently verified World success evidence.
    /// # Errors
    /// Returns a typed error on interruption, or `InvocationError::Terminated`
    /// carrying the complete independently validated non-success receipt.
    pub fn wait(self) -> Result<SupervisedExecutionReceipt, InvocationError> {
        match self.wait_outcome()? {
            SupervisedInvocationOutcome::Verified(receipt) => Ok(*receipt),
            SupervisedInvocationOutcome::Terminated(receipt) => {
                Err(InvocationError::Terminated(receipt))
            }
            SupervisedInvocationOutcome::VerifiedGripper(_) => {
                Err(InvocationError::InvalidEvidence)
            }
        }
    }
    /// Waits outside control for complete independently validated World success
    /// or a permitted non-success controlled Stop. Sending cancellation alone
    /// does not determine the result; actual completion can win the race.
    /// # Errors
    /// Returns a typed protocol/evidence/monitor error for incomplete or unknown
    /// profiles. A gripper result cannot be accepted by this World call.
    pub fn wait_outcome(self) -> Result<SupervisedInvocationOutcome, InvocationError> {
        match self.0.wait()? {
            SupervisedInvocationOutcome::VerifiedGripper(_) => {
                Err(InvocationError::InvalidEvidence)
            }
            outcome => Ok(outcome),
        }
    }
}

/// One pending supervised gripper invocation.
pub struct PendingGripper {
    cancellation: GripperCancellationHandle,
    response: Receiver<Result<SupervisedInvocationOutcome, InvocationError>>,
    timeout: Duration,
}

impl PendingGripper {
    /// Returns a bounded cancellation handle for this invocation.
    #[must_use]
    pub fn cancellation_handle(&self) -> GripperCancellationHandle {
        self.cancellation.clone()
    }

    /// Waits for verified gripper success or a recorded terminal outcome.
    ///
    /// # Errors
    ///
    /// Returns a typed monitor-disconnect error when the supervisor cannot
    /// deliver a result before the bounded operation timeout.
    pub fn wait(self) -> Result<SupervisedInvocationOutcome, InvocationError> {
        self.response
            .recv_timeout(self.timeout)
            .map_err(|_| InvocationError::MonitorDisconnected)?
    }
}

impl PendingMove {
    /// Returns a bounded handle that may be moved to another caller thread.
    #[must_use]
    pub fn cancellation_handle(&self) -> MoveCancellationHandle {
        self.cancellation.clone()
    }

    /// Waits for verified success or a recorded non-success terminal result.
    ///
    /// # Errors
    ///
    /// Returns a typed monitor, liveness, protocol, or evidence failure. A
    /// properly recorded cancellation is returned as
    /// [`SupervisedInvocationOutcome::Terminated`], not as transport failure.
    pub fn wait(self) -> Result<SupervisedInvocationOutcome, InvocationError> {
        self.response
            .recv_timeout(self.timeout)
            .map_err(|_| InvocationError::MonitorDisconnected)?
    }
}

/// Capability-limited handle that can only request cancellation of its one move.
#[derive(Clone)]
pub struct MoveCancellationHandle {
    requested: Arc<AtomicBool>,
    sender: SyncSender<CancellationSignal>,
}

/// Capability-limited cancellation token for one gripper invocation.
#[derive(Clone)]
pub struct GripperCancellationHandle {
    requested: Arc<AtomicBool>,
    sender: SyncSender<CancellationSignal>,
}

impl GripperCancellationHandle {
    /// Queues cancellation without blocking on the worker or device.
    ///
    /// Queue acceptance is not a physical cancellation acknowledgement. If
    /// execution completes before the worker applies this request, the retained
    /// outcome may still be verified completion; inspect its causal evidence.
    ///
    /// # Errors
    ///
    /// Returns [`CancellationRequestError`] when cancellation was already
    /// requested or the invocation has finished.
    pub fn cancel(&self) -> Result<(), CancellationRequestError> {
        if self
            .requested
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(CancellationRequestError::AlreadyRequested);
        }
        self.sender
            .try_send(CancellationSignal::CallerRequested)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => CancellationRequestError::AlreadyRequested,
                mpsc::TrySendError::Disconnected(_) => CancellationRequestError::InvocationFinished,
            })
    }
}

impl MoveCancellationHandle {
    /// Queues caller cancellation without blocking on worker or network I/O.
    ///
    /// The trusted monitor binds the request to the exact worker-created
    /// `InvocationId` after `InvocationAccepted`; possessing this handle exposes
    /// no device, policy, permit, or actuator capability.
    ///
    /// Queue acceptance is not a physical cancellation acknowledgement. If
    /// execution completes before the worker applies this request, the retained
    /// outcome may still be verified completion; inspect its causal evidence.
    ///
    /// # Errors
    ///
    /// Returns a typed error when this handle set already requested cancellation
    /// or the invocation monitor has already finished.
    pub fn cancel(&self) -> Result<(), CancellationRequestError> {
        if self
            .requested
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(CancellationRequestError::AlreadyRequested);
        }
        self.sender
            .try_send(CancellationSignal::CallerRequested)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => CancellationRequestError::AlreadyRequested,
                mpsc::TrySendError::Disconnected(_) => CancellationRequestError::InvocationFinished,
            })
    }
}

/// Public supervision token that never exposes or owns the OS child handle.
pub struct WorkerSession {
    pub(super) runtime_id: RuntimeId,
    pub(super) generation_id: RuntimeGenerationId,
    pub(super) parent_clock_id: ClockId,
    pub(super) worker_control_clock_id: ClockId,
    pub(super) capabilities: CapabilitySnapshot,
    pub(super) capability_manifest: Option<CapabilityManifestSnapshot>,
    pub(super) commands: Option<SyncSender<MonitorCommand>>,
    pub(super) reports: Mutex<Receiver<WorkerLossReceipt>>,
    pub(super) monitor: Option<JoinHandle<Option<WorkerLossReceipt>>>,
    pub(super) operation_timeout: Duration,
    pub(super) visual: bool,
    pub(super) visual_agent: Option<Arc<super::VisualAgentDiscovery>>,
    pub(super) invocation_slot: Arc<InvocationSlot>,
}

impl WorkerSession {
    /// Returns the stable runtime identity.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime_id
    }

    /// Returns this spawn's equality-only generation identity.
    #[must_use]
    pub const fn generation_id(&self) -> RuntimeGenerationId {
        self.generation_id
    }

    /// Returns the parent's lifecycle clock identity.
    #[must_use]
    pub const fn parent_clock_id(&self) -> ClockId {
        self.parent_clock_id
    }

    /// Returns the worker's monotonic control clock accepted by this handshake.
    ///
    /// This immutable identity is distinct from the parent's lifecycle clock
    /// and the worker's simulation clock. Compare timestamps only within the
    /// same domain; the identity does not synchronize their numeric values.
    #[must_use]
    pub const fn worker_control_clock_id(&self) -> ClockId {
        self.worker_control_clock_id
    }

    /// Returns the immutable capability snapshot proven before readiness.
    #[must_use]
    pub const fn capabilities(&self) -> CapabilitySnapshot {
        self.capabilities
    }

    /// Returns the explicit semantic capabilities and skills proven during
    /// post-handshake discovery, when this session was created by a worker
    /// endpoint that supports the V1 manifest surface.
    #[must_use]
    pub fn capability_manifest(&self) -> Option<&CapabilityManifestSnapshot> {
        self.capability_manifest.as_ref()
    }

    /// Sends one typed `MoveTo` Skill invocation and waits for retained evidence.
    ///
    /// This agent-facing wait is outside the worker's actuator-owning control
    /// path. The bounded command channel permits one outstanding operation.
    ///
    /// # Errors
    ///
    /// Returns a typed busy, liveness, protocol, or evidence failure without
    /// inventing a terminal physical result.
    pub fn invoke_move(
        &self,
        target: PlanarPose,
        max_duration_nanos: u64,
    ) -> Result<SupervisedExecutionReceipt, InvocationError> {
        match self.start_move(target, max_duration_nanos)?.wait()? {
            SupervisedInvocationOutcome::Verified(receipt) => Ok(*receipt),
            SupervisedInvocationOutcome::Terminated(receipt) => {
                Err(InvocationError::Terminated(receipt))
            }
            SupervisedInvocationOutcome::VerifiedGripper(_) => {
                Err(InvocationError::InvalidEvidence)
            }
        }
    }

    /// Starts one typed move and returns before worker acceptance or execution.
    ///
    /// The returned [`PendingMove`] supplies a separate cancellation handle so a
    /// different caller thread can request cancellation while another waits.
    ///
    /// # Errors
    ///
    /// Returns a typed finite-budget, busy, or disconnected-monitor failure.
    pub fn start_move(
        &self,
        target: PlanarPose,
        max_duration_nanos: u64,
    ) -> Result<PendingMove, InvocationError> {
        if self.visual {
            return Err(InvocationError::InvalidRequest);
        }
        self.invocation_slot.claim()?;
        let (reply, response) = mpsc::sync_channel(1);
        let (cancellation, cancellation_receiver) = mpsc::sync_channel(1);
        let cancellation = MoveCancellationHandle {
            requested: Arc::new(AtomicBool::new(false)),
            sender: cancellation,
        };
        let Some(commands) = self.commands.as_ref() else {
            self.invocation_slot.release_unqueued();
            return Err(InvocationError::MonitorDisconnected);
        };
        if let Err(error) = commands.try_send(MonitorCommand::Invoke {
            target,
            max_duration_nanos,
            cancellation: cancellation_receiver,
            reply,
        }) {
            self.invocation_slot.release_unqueued();
            return Err(match error {
                mpsc::TrySendError::Full(_) => InvocationError::Busy,
                mpsc::TrySendError::Disconnected(_) => InvocationError::MonitorDisconnected,
            });
        }
        Ok(PendingMove {
            cancellation,
            response,
            timeout: self.operation_timeout,
        })
    }

    /// Starts the reviewed entity-only visual simulation call. The bounded
    /// cancellation handle never conveys a device or confirms physical stopping.
    /// # Errors
    /// Rejects other session roles, unavailable entities, exhausted slots or a
    /// disconnected monitor. Waiting through `wait_outcome` returns only a
    /// complete independently checked success or permitted terminal receipt;
    /// incomplete interrupted calls remain errors.
    pub fn start_world(
        &self,
        request: kinetra_protocol::WorldMoveToInvocationRequest,
    ) -> Result<PendingWorld, InvocationError> {
        if !self.visual || self.visual_agent.is_some() {
            return Err(InvocationError::InvalidRequest);
        }
        self.invocation_slot.claim()?;
        let (reply, response) = mpsc::sync_channel(1);
        let (sender, cancellation) = mpsc::sync_channel(1);
        let handle = MoveCancellationHandle {
            requested: Arc::new(AtomicBool::new(false)),
            sender,
        };
        let Some(commands) = self.commands.as_ref() else {
            self.invocation_slot.release_unqueued();
            return Err(InvocationError::MonitorDisconnected);
        };
        if let Err(error) = commands.try_send(MonitorCommand::InvokeWorld {
            request,
            cancellation,
            reply,
        }) {
            self.invocation_slot.release_unqueued();
            return Err(match error {
                mpsc::TrySendError::Full(_) => InvocationError::Busy,
                mpsc::TrySendError::Disconnected(_) => InvocationError::MonitorDisconnected,
            });
        }
        Ok(PendingWorld(PendingMove {
            cancellation: handle,
            response,
            timeout: Duration::from_secs(12),
        }))
    }

    /// Waits outside control for independently validated World success evidence.
    /// # Errors
    /// Returns a typed request, protocol or evidence error; queue acceptance and
    /// cancellation do not imply a physical outcome.
    pub fn invoke_world(
        &self,
        request: kinetra_protocol::WorldMoveToInvocationRequest,
    ) -> Result<SupervisedExecutionReceipt, InvocationError> {
        self.start_world(request)?.wait()
    }

    /// Invokes one entity-only World Skill and returns its independently checked
    /// complete success or permitted terminal outcome, without device access.
    /// # Errors
    /// Returns a named request, protocol, evidence or monitor error on incomplete
    /// history; queue acceptance is not a physical completion or cancellation.
    pub fn invoke_world_outcome(
        &self,
        request: kinetra_protocol::WorldMoveToInvocationRequest,
    ) -> Result<SupervisedInvocationOutcome, InvocationError> {
        self.start_world(request)?.wait_outcome()
    }

    /// Sends one typed gripper Skill invocation and waits for retained evidence.
    ///
    /// # Errors
    ///
    /// Returns a typed busy, liveness, protocol, evidence, or terminal result.
    pub fn invoke_gripper(
        &self,
        intent: GripperIntent,
        max_duration_nanos: u64,
    ) -> Result<SupervisedGripperExecutionReceipt, InvocationError> {
        match self.start_gripper(intent, max_duration_nanos)?.wait()? {
            SupervisedInvocationOutcome::VerifiedGripper(receipt) => Ok(*receipt),
            SupervisedInvocationOutcome::Terminated(receipt) => {
                Err(InvocationError::Terminated(receipt))
            }
            SupervisedInvocationOutcome::Verified(_) => Err(InvocationError::InvalidEvidence),
        }
    }

    /// Starts one typed gripper invocation and returns before acceptance.
    ///
    /// # Errors
    ///
    /// Returns a typed busy or disconnected-monitor error when the bounded
    /// invocation slot cannot be claimed or queued.
    pub fn start_gripper(
        &self,
        intent: GripperIntent,
        max_duration_nanos: u64,
    ) -> Result<PendingGripper, InvocationError> {
        if self.visual {
            return Err(InvocationError::InvalidRequest);
        }
        self.invocation_slot.claim()?;
        let (reply, response) = mpsc::sync_channel(1);
        let (cancellation, cancellation_receiver) = mpsc::sync_channel(1);
        let cancellation = GripperCancellationHandle {
            requested: Arc::new(AtomicBool::new(false)),
            sender: cancellation,
        };
        let Some(commands) = self.commands.as_ref() else {
            self.invocation_slot.release_unqueued();
            return Err(InvocationError::MonitorDisconnected);
        };
        if let Err(error) = commands.try_send(MonitorCommand::InvokeGripper {
            intent,
            max_duration_nanos,
            cancellation: cancellation_receiver,
            reply,
        }) {
            self.invocation_slot.release_unqueued();
            return Err(match error {
                mpsc::TrySendError::Full(_) => InvocationError::Busy,
                mpsc::TrySendError::Disconnected(_) => InvocationError::MonitorDisconnected,
            });
        }
        Ok(PendingGripper {
            cancellation,
            response,
            timeout: self.operation_timeout,
        })
    }

    /// Requests bounded graceful shutdown and awaits a final or indeterminate report.
    ///
    /// If an OS termination or wait operation fails, this returns an interim
    /// `SupervisionIndeterminate` receipt while the detached private monitor
    /// keeps exclusive `Child` ownership and continues bounded-rate reaping.
    ///
    /// # Errors
    ///
    /// Returns [`SpawnError::MonitorPanicked`] only if the outer reaping guard
    /// itself could not return a receipt.
    pub fn shutdown(mut self) -> Result<WorkerLossReceipt, SpawnError> {
        if let Some(commands) = self.commands.take() {
            let _ = commands.try_send(MonitorCommand::Shutdown);
        }
        self.join_monitor()
    }

    fn join_monitor(&mut self) -> Result<WorkerLossReceipt, SpawnError> {
        let reports = self
            .reports
            .get_mut()
            .map_err(|_| SpawnError::MonitorPanicked)?;
        loop {
            if self
                .monitor
                .as_ref()
                .expect("worker session monitor exists")
                .is_finished()
            {
                return self
                    .monitor
                    .take()
                    .expect("finished worker session monitor exists")
                    .join()
                    .map_err(|_| SpawnError::MonitorPanicked)
                    .and_then(|receipt| receipt.ok_or(SpawnError::MonitorPanicked));
            }
            match reports.recv_timeout(MONITOR_REPORT_POLL) {
                Ok(receipt) => {
                    let _ = self.monitor.take();
                    return Ok(receipt);
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
            }
        }
    }
}

impl Drop for WorkerSession {
    fn drop(&mut self) {
        if let Some(commands) = self.commands.take() {
            let _ = commands.try_send(MonitorCommand::Shutdown);
        }
        let _ = self.monitor.take();
    }
}

/// Failure before a ready public worker session can be returned.
#[derive(Debug)]
pub enum SpawnError {
    /// Frozen visual paths or independent launch scope were invalid.
    VisualConfiguration,
    /// Ordinary pre-control visual file reading failed.
    VisualIo(io::Error),
    /// Independent prepared World/calibration evidence failed validation.
    VisualEvidence(super::WorldEvidenceRejection),
    /// Configuration validation failed.
    Config(ProcessConfigError),
    /// Fresh generation identity could not be sampled.
    Identity(IdentityError),
    /// Private generation directory could not be created exactly once.
    RuntimeDirectory(io::Error),
    /// Private socket bind failed.
    Bind(io::Error),
    /// Private socket mode could not be restricted.
    SocketPermissions(io::Error),
    /// Child process could not be created.
    Spawn(io::Error),
    /// Accepting the one private connection failed.
    Accept(io::Error),
    /// Child wait observation failed.
    Wait(io::Error),
    /// Child exited before handshake completed.
    EarlyExit(ExitStatus),
    /// Handshake deadline expired.
    HandshakeTimeout,
    /// Exact protocol framing failed.
    Protocol(FrameIoError),
    /// Handshake body did not bind the configured generation.
    HandshakeMismatch,
    /// Private monitor/drain thread could not be created.
    MonitorThread(io::Error),
    /// Outer child-reaping monitor did not return normally.
    MonitorPanicked,
    /// Primary startup failure plus bounded endpoint-cleanup diagnostics.
    Cleanup {
        /// The startup failure observed before cleanup was attempted.
        primary: Box<SpawnError>,
        /// Failures removing only the exact generation paths.
        diagnostics: CleanupDiagnostics,
    },
}

impl fmt::Display for SpawnError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "worker spawn failed: {self:?}")
    }
}
impl Error for SpawnError {}
impl From<ProcessConfigError> for SpawnError {
    fn from(value: ProcessConfigError) -> Self {
        Self::Config(value)
    }
}
impl From<IdentityError> for SpawnError {
    fn from(value: IdentityError) -> Self {
        Self::Identity(value)
    }
}

/// Failure to obtain an evidence-complete supervised Skill result.
#[derive(Debug)]
pub enum InvocationError {
    /// Public protocol domain decoding rejected original metadata.
    AgentProtocol(kinetra_protocol::AgentProtocolError),
    /// Public terminal metadata does not match the independently proven physical result.
    AgentReceiptMismatch,
    /// The original bounded World transaction did not complete in time.
    WorldTimeout,
    /// Persisted original pre-admission metadata could not be bound.
    WorldPreparation,
    /// The scope-bound World receiver rejected evidence before ACK.
    WorldEvidence(super::WorldSessionReceiverRejection),
    /// One invocation is already pending or active.
    Busy,
    /// This finite generation already consumed its one invocation budget.
    BudgetExhausted,
    /// The monitor owner exited or did not respond within the bounded wait.
    MonitorDisconnected,
    /// The worker did not prove another completed control cycle before expiry.
    WorkerHeartbeatTimeout,
    /// The worker did not accept or reject the queued invocation before expiry.
    AcceptanceTimeout,
    /// Shutdown drained the queued invocation before identities were allocated.
    Draining,
    /// Target or deadline failed pre-send validation.
    InvalidRequest,
    /// Private frame I/O or fixed/body validation failed.
    Protocol(FrameIoError),
    /// Worker evidence was non-contiguous, mismatched, or unknown.
    InvalidEvidence,
    /// Verified simulator motion evidence failed at a named validation stage.
    VerifiedEvidenceRejected(super::VerifiedEvidenceRejection),
    /// Non-success simulator motion evidence failed a named preflight or profile join.
    /// The diagnostic's claimed termination remains untrusted.
    TerminalEvidenceRejected(Box<super::TerminalEvidenceRejection>),
    /// Worker did not provide accepted gripper terminal evidence.
    EvidenceInterrupted,
    /// The invocation produced a trusted non-success terminal receipt.
    Terminated(Box<SupervisedTerminationReceipt>),
}

/// Failure to queue one capability-limited cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancellationRequestError {
    /// This move's shared cancellation handle set already emitted its one request.
    AlreadyRequested,
    /// The invocation monitor completed before the request could be queued.
    InvocationFinished,
}

impl fmt::Display for CancellationRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "move cancellation request failed: {self:?}")
    }
}
impl Error for CancellationRequestError {}

impl fmt::Display for InvocationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "supervised invocation failed: {self:?}")
    }
}
impl Error for InvocationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::AgentProtocol(error) => Some(error),
            Self::VerifiedEvidenceRejected(error) => Some(error),
            Self::TerminalEvidenceRejected(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::WorldEvidence(error) => Some(error),
            _ => None,
        }
    }
}
impl From<FrameIoError> for InvocationError {
    fn from(value: FrameIoError) -> Self {
        Self::Protocol(value)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use kinetra_core::{CorrelationId, RuntimeGenerationId};

    use super::*;
    use crate::process::{CleanupStatus, ExitClass};

    fn indeterminate_receipt() -> WorkerLossReceipt {
        WorkerLossReceipt {
            runtime_id: RuntimeId::new(1).expect("runtime id"),
            generation_id: RuntimeGenerationId::new(2).expect("generation id"),
            parent_clock_id: ClockId::new(3).expect("parent clock"),
            observed_at_nanos: 4,
            exit_class: ExitClass::SupervisionIndeterminate,
            last_inbound_sequence: Some(1),
            last_outbound_sequence: Some(1),
            last_correlation_id: CorrelationId::new(1),
            active_execution_id: None,
            last_event_sequence: None,
            last_acknowledged_event_sequence: None,
            retained_events: Vec::new(),
            last_worker_heartbeat_cycles: None,
            event_stream_complete: false,
            reaped: false,
            stdout_truncated: 0,
            stderr_truncated: 0,
            stdout_tail: Vec::new(),
            stderr_tail: Vec::new(),
            stdout_read_error: None,
            stderr_read_error: None,
            diagnostic_counts_complete: false,
            cleanup: CleanupStatus::Pending,
        }
    }

    #[test]
    fn shutdown_returns_interim_report_without_joining_the_owning_monitor() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<WorkerSession>();

        let (commands, command_receiver) = mpsc::sync_channel(1);
        let (reports, report_receiver) = mpsc::sync_channel(1);
        let expected = indeterminate_receipt();
        reports
            .send(expected.clone())
            .expect("queue indeterminate report");
        let monitor = thread::spawn(|| {
            thread::sleep(Duration::from_millis(50));
            None
        });
        let session = WorkerSession {
            runtime_id: expected.runtime_id,
            generation_id: expected.generation_id,
            parent_clock_id: expected.parent_clock_id,
            worker_control_clock_id: ClockId::new(4).expect("worker control clock"),
            capabilities: CapabilitySnapshot::from_digest(CapabilityDigest::from_bytes([5; 32])),
            capability_manifest: None,
            commands: Some(commands),
            reports: Mutex::new(report_receiver),
            monitor: Some(monitor),
            operation_timeout: Duration::from_secs(1),
            visual: false,
            visual_agent: None,
            invocation_slot: Arc::new(InvocationSlot::new()),
        };

        assert!(matches!(
            session.start_world(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    kinetra_core::WorldEntityId::from_u128(7),
                    100_000_000
                )
                .expect("bounded entity request")
            ),
            Err(InvocationError::InvalidRequest)
        ));
        let actual = session.shutdown().expect("interim report is public");

        assert_eq!(actual, expected);
        assert!(matches!(
            command_receiver.try_recv(),
            Ok(MonitorCommand::Shutdown)
        ));
    }

    #[test]
    fn cancellation_handle_reports_finished_receiver_without_blocking() {
        let (sender, receiver) = mpsc::sync_channel(1);
        drop(receiver);
        let cancellation = MoveCancellationHandle {
            requested: Arc::new(AtomicBool::new(false)),
            sender,
        };

        assert_eq!(
            cancellation.cancel(),
            Err(CancellationRequestError::InvocationFinished)
        );
    }

    #[test]
    fn invocation_slot_distinguishes_pending_from_consumed_budget() {
        let slot = InvocationSlot::new();

        slot.claim().expect("available slot can be claimed");
        assert!(matches!(slot.claim(), Err(InvocationError::Busy)));
        slot.release_unqueued();
        slot.claim().expect("unqueued claim is released atomically");
        slot.exhaust();
        assert!(matches!(
            slot.claim(),
            Err(InvocationError::BudgetExhausted)
        ));
    }
}
